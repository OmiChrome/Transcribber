//! Joins the voice streams of one dictation into the session's events (spec D3, D4): segment finals
//! in the order of their streams, and no interim of a segment before the final of the one before.

use std::collections::{HashMap, VecDeque};

use super::sentences::Trim;
use crate::providers::Event;
use crate::session::join_piece;

/// Identifies one voice stream of a dictation.
pub type StreamId = usize;

/// What one stream has recognised.
#[derive(Debug, Default)]
struct Recognised {
    /// Utterances the server already closed with an endpoint, joined.
    closed: String,
    /// The latest text of the utterance in progress.
    open: String,
    /// The two latest interims (whole stream text), the newest last.
    interims: [String; 2],
    /// The final text (`TranscriptText`, whole stream text) and the interim before the rewrite.
    final_text: Option<(String, String)>,
}

impl Recognised {
    fn text(&self) -> String {
        let mut text = self.closed.clone();
        text.push_str(&join_piece(&self.closed, &self.open));
        text
    }

    fn update(&mut self, text: String, is_final: bool) {
        self.open = text;
        let whole = self.text();
        if is_final {
            // The server sends its rewrite as an interim right before the final; the interim that
            // came before the rewrite is the stream's last interim (D3).
            let [previous, latest] = &self.interims;
            let last_interim = if *latest == whole { previous } else { latest };
            self.final_text = Some((whole, last_interim.clone()));
        } else {
            let [previous, latest] = &mut self.interims;
            *previous = std::mem::replace(latest, whole);
        }
    }

    fn endpoint(&mut self) {
        let open = std::mem::take(&mut self.open);
        let piece = join_piece(&self.closed, &open);
        self.closed.push_str(&piece);
    }
}

/// One stream in speaking order.
#[derive(Debug)]
struct Segment {
    id: StreamId,
    recognised: Recognised,
    /// Set once the stream was cut during a tee: what it keeps of its text.
    trim: Option<Trim>,
    /// The stream will send nothing more (closed, timed out or failed).
    done: bool,
    /// The interim the session was last given for this segment.
    shown: String,
}

impl Segment {
    /// The interim to show: the stream's text, without the next sentence's words after a tee cut.
    fn visible(&self) -> Option<String> {
        let text = self.recognised.text();
        match &self.trim {
            Some(trim) => trim.interim(&text).map(str::to_owned),
            None => Some(text),
        }
    }

    /// The segment's final: the stream's final text, trimmed after a tee cut; without a final, the
    /// last interim, trimmed the same way.
    fn final_text(&self) -> String {
        let text = self.recognised.text();
        let Some(trim) = &self.trim else {
            return text;
        };
        match &self.recognised.final_text {
            Some((final_text, last_interim)) => trim.final_text(final_text, last_interim),
            None => trim.without_final(&text),
        }
        .to_owned()
    }
}

#[derive(Default)]
pub struct Segments {
    /// Segments in speaking order; only the first one is passed on to the session.
    order: VecDeque<Segment>,
    /// Streams that are not segments yet: the spare, which hears audio during a tee.
    watched: HashMap<StreamId, Recognised>,
}

impl Segments {
    /// Keeps what `id` recognises before it becomes a segment (the spare).
    pub fn watch(&mut self, id: StreamId) {
        self.watched.entry(id).or_default();
    }

    /// Drops a watched stream that will never become a segment (a discarded spare).
    pub fn forget(&mut self, id: StreamId) {
        self.watched.remove(&id);
    }

    /// `id` becomes the newest segment: the stream the audio goes to now.
    pub fn begin(&mut self, id: StreamId) -> Vec<Event> {
        let recognised = self.watched.remove(&id).unwrap_or_default();
        self.order.push_back(Segment {
            id,
            recognised,
            trim: None,
            done: false,
            shown: String::new(),
        });
        self.release()
    }

    /// The stream was cut. During a tee its latest interim decided the cut, and everything it
    /// recognises after that interim's sentence ends belongs to the next stream (D3).
    pub fn cut(&mut self, id: StreamId, tee: bool) {
        if let Some(segment) = self.segment(id) {
            if tee {
                segment.trim = Some(Trim::new(&segment.recognised.text()));
            }
        }
    }

    /// The latest text of a stream (empty if it is not known).
    pub fn latest(&self, id: StreamId) -> String {
        self.order
            .iter()
            .find(|segment| segment.id == id)
            .map(|segment| &segment.recognised)
            .or_else(|| self.watched.get(&id))
            .map(Recognised::text)
            .unwrap_or_default()
    }

    /// A text of a stream: an interim, or its final after CloseStream.
    pub fn text(&mut self, id: StreamId, text: String, is_final: bool) -> Vec<Event> {
        if text.is_empty() {
            return Vec::new();
        }
        if let Some(recognised) = self.recognised(id) {
            recognised.update(text, is_final);
        }
        self.release()
    }

    /// The server ended an utterance of the stream.
    pub fn endpoint(&mut self, id: StreamId) {
        if let Some(recognised) = self.recognised(id) {
            recognised.endpoint();
        }
    }

    /// The stream sends nothing more: its segment is final.
    pub fn end(&mut self, id: StreamId) -> Vec<Event> {
        if let Some(segment) = self.segment(id) {
            segment.done = true;
        }
        self.release()
    }

    /// Ends every segment (the dictation is over); returns what is left to pass on.
    pub fn end_all(&mut self) -> Vec<Event> {
        for segment in &mut self.order {
            segment.done = true;
        }
        self.release()
    }

    fn segment(&mut self, id: StreamId) -> Option<&mut Segment> {
        self.order.iter_mut().find(|segment| segment.id == id)
    }

    fn recognised(&mut self, id: StreamId) -> Option<&mut Recognised> {
        match self.order.iter_mut().find(|segment| segment.id == id) {
            Some(segment) => Some(&mut segment.recognised),
            None => self.watched.get_mut(&id),
        }
    }

    /// Passes on what the first segment has: its final once it is done (then the same for the next
    /// one), otherwise its interim if that changed.
    fn release(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        while let Some(front) = self.order.front_mut() {
            if front.done {
                let final_text = front.final_text();
                if !final_text.is_empty() || !front.shown.is_empty() {
                    events.push(Event::Final(final_text));
                }
                self.order.pop_front();
                continue;
            }
            if let Some(visible) = front.visible() {
                if !visible.is_empty() && visible != front.shown {
                    front.shown.clone_from(&visible);
                    events.push(Event::Interim(visible));
                }
            }
            break;
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interim(text: &str) -> Event {
        Event::Interim(text.to_owned())
    }

    fn final_(text: &str) -> Event {
        Event::Final(text.to_owned())
    }

    fn text(segments: &mut Segments, id: StreamId, text: &str) -> Vec<Event> {
        segments.text(id, text.to_owned(), false)
    }

    fn final_text(segments: &mut Segments, id: StreamId, text: &str) -> Vec<Event> {
        segments.text(id, text.to_owned(), true)
    }

    #[test]
    fn the_final_of_a_segment_comes_before_any_interim_of_the_next_one() {
        let mut segments = Segments::default();
        assert_eq!(segments.begin(0), []);
        assert_eq!(
            text(&mut segments, 0, "Hallo Welt."),
            [interim("Hallo Welt.")]
        );
        segments.watch(1);
        segments.cut(0, false);
        assert_eq!(segments.begin(1), []);
        // The next stream's first interim comes before the old stream's final: it waits.
        assert_eq!(text(&mut segments, 1, "Wie"), []);
        assert_eq!(text(&mut segments, 1, "Wie geht"), []);
        assert_eq!(
            final_text(&mut segments, 0, "Hallo, Welt."),
            [interim("Hallo, Welt.")]
        );
        assert_eq!(
            segments.end(0),
            [final_("Hallo, Welt."), interim("Wie geht")]
        );
        assert_eq!(
            text(&mut segments, 1, "Wie geht's?"),
            [interim("Wie geht's?")]
        );
    }

    #[test]
    fn a_tee_cut_keeps_the_next_sentence_words_out_of_the_old_segment() {
        let mut segments = Segments::default();
        segments.begin(0);
        segments.watch(1);
        assert_eq!(
            text(&mut segments, 0, "Hallo Welt"),
            [interim("Hallo Welt")]
        );
        // The tee: the spare hears the start of the next sentence too.
        assert_eq!(text(&mut segments, 1, "Schau"), []);
        assert_eq!(
            text(&mut segments, 0, "Hallo Welt."),
            [interim("Hallo Welt.")]
        );
        segments.cut(0, true);
        segments.begin(1);
        assert_eq!(text(&mut segments, 0, "Hallo Welt. Schau"), []);
        assert_eq!(
            final_text(&mut segments, 0, "Hallo, Welt. Schau"),
            [interim("Hallo, Welt.")]
        );
        assert_eq!(segments.end(0), [final_("Hallo, Welt."), interim("Schau")]);
    }

    #[test]
    fn a_segment_without_a_final_gives_its_trimmed_last_interim() {
        let mut segments = Segments::default();
        segments.begin(0);
        segments.watch(1);
        text(&mut segments, 0, "Hallo Welt.");
        segments.cut(0, true);
        segments.begin(1);
        text(&mut segments, 0, "Hallo Welt. Schau");
        text(&mut segments, 1, "Schau dir");
        assert_eq!(
            segments.end(0),
            [final_("Hallo Welt."), interim("Schau dir")]
        );
    }

    #[test]
    fn a_rewrite_that_moves_a_sentence_end_keeps_the_words_of_the_last_interim() {
        let mut segments = Segments::default();
        segments.begin(0);
        text(&mut segments, 0, "Ich komme morgen, wenn es geht.");
        segments.cut(0, true);
        segments.begin(1);
        text(&mut segments, 0, "Ich komme morgen, wenn es geht. Schau");
        // The server sends its rewrite as an interim, then as the final text.
        text(&mut segments, 0, "Ich komme morgen. Wenn es geht. Schau");
        final_text(&mut segments, 0, "Ich komme morgen. Wenn es geht. Schau");
        assert_eq!(
            segments.end(0),
            [final_("Ich komme morgen, wenn es geht.")],
            "trimming the rewrite after its first sentence end would lose \"Wenn es geht.\""
        );
    }

    #[test]
    fn finals_come_in_stream_order_when_two_streams_close_at_once() {
        let mut segments = Segments::default();
        segments.begin(0);
        text(&mut segments, 0, "Eins.");
        segments.cut(0, false);
        segments.begin(1);
        text(&mut segments, 1, "Zwei.");
        segments.cut(1, false);
        segments.begin(2);
        text(&mut segments, 2, "Drei");
        // The second stream finishes first.
        assert_eq!(final_text(&mut segments, 1, "Zwei."), []);
        assert_eq!(segments.end(1), []);
        assert_eq!(final_text(&mut segments, 0, "Eins."), []);
        assert_eq!(
            segments.end(0),
            [final_("Eins."), final_("Zwei."), interim("Drei")]
        );
        assert_eq!(segments.end_all(), [final_("Drei")]);
    }

    #[test]
    fn a_discarded_spare_never_reaches_the_session() {
        let mut segments = Segments::default();
        segments.begin(0);
        segments.watch(1);
        text(&mut segments, 0, "Also,");
        assert_eq!(text(&mut segments, 1, "wir"), []);
        segments.forget(1);
        segments.watch(2);
        assert_eq!(
            text(&mut segments, 0, "Also, wir gehen."),
            [interim("Also, wir gehen.")]
        );
        assert_eq!(segments.end_all(), [final_("Also, wir gehen.")]);
    }

    #[test]
    fn an_empty_segment_passes_nothing_on() {
        let mut segments = Segments::default();
        segments.begin(0);
        segments.cut(0, false);
        segments.begin(1);
        assert_eq!(segments.end(0), []);
    }

    #[test]
    fn empty_server_texts_are_ignored() {
        let mut segments = Segments::default();
        segments.begin(0);
        text(&mut segments, 0, "Ähm");
        assert_eq!(segments.end_all(), [final_("Ähm")]);
        let mut segments = Segments::default();
        segments.begin(0);
        text(&mut segments, 0, "Ähm");
        // An empty final text is ignored like every empty server text: the last interim stays.
        assert_eq!(final_text(&mut segments, 0, ""), []);
        assert_eq!(segments.end_all(), [final_("Ähm")]);
    }
}
