//! One dictation on the Claude route as a series of voice streams, one per sentence (spec D1 to D9):
//! routes the audio, keeps a warm spare, cuts with `CutRule` and passes the segments on in order.
//! With segmenting off, the dictation is one stream from start to stop.

use std::time::Duration;

use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::{sleep_until, Instant};

use super::cut::{CutRule, Decision};
use super::segments::{Segments, StreamId};
use crate::i18n::text;
use crate::providers::{AudioRx, Event, EventTx};

/// From the moment CloseStream went out: give up waiting for a stream's last result after this long
/// in total …
pub const FINALIZE_SAFETY: Duration = Duration::from_secs(5);
/// … or once that stream has been silent for this long.
pub const FINALIZE_IDLE: Duration = Duration::from_millis(1_500);
/// A stream's handshake gives up after this long.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Wait before a new spare is opened after one failed.
pub const SPARE_RETRY_WAIT: Duration = Duration::from_secs(1);
/// Spares failing in a row after which the dictation stays on its current stream.
pub const SPARE_ATTEMPTS: u32 = 5;

/// What a voice stream reports.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// The connection is up.
    Connected,
    /// A text of the server: an interim, or the final text after CloseStream.
    Text { text: String, is_final: bool },
    /// The server ended an utterance.
    Endpoint,
    /// CloseStream went out to the server: the wait for the stream's last result starts.
    FinishSent,
    /// The server closed the stream after CloseStream.
    Closed,
    /// The stream failed; the message is for the user, its cause is logged where it happened.
    Failed(String),
}

/// What the dictation sends to a voice stream.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamInput {
    /// 16 kHz mono PCM16 samples.
    Audio(Vec<i16>),
    /// No more audio: ask for the final result (CloseStream).
    Finish,
}

pub type StreamEvents = UnboundedSender<(StreamId, StreamEvent)>;

/// Opens voice streams. The dictation logic knows only this contract, so its tests run with fake
/// streams and without network; the real streams are the WebSocket in `socket.rs`.
pub trait Transport {
    /// Opens stream `id`. It sends what arrives on `input` (`Finish`: CloseStream; the sender
    /// dropped: close the connection without waiting for a result) and reports on `events`.
    fn open(&self, id: StreamId, input: UnboundedReceiver<StreamInput>, events: StreamEvents);
}

/// The dictation's end of one stream.
struct Lane {
    id: StreamId,
    input: UnboundedSender<StreamInput>,
}

impl Lane {
    fn send(&self, input: StreamInput) {
        // Fails only once the stream's task has ended; its Failed or Closed event says why.
        let _ = self.input.send(input);
    }
}

struct Spare {
    lane: Lane,
    connected: bool,
}

/// Ends the wait for a closing stream that never sends CloseStream because it does not connect:
/// its handshake gives up after CONNECT_TIMEOUT at the latest, then the finalize timers.
const CLOSING_BOUND: Duration = CONNECT_TIMEOUT.saturating_add(FINALIZE_SAFETY);

/// A stream that was told to finish and has not ended yet.
struct Closing {
    lane: Lane,
    /// The latest end of the wait, also if CloseStream never goes out.
    bound: Instant,
    /// Set once CloseStream went out (the stream may still be connecting when it is told to finish).
    finalize: Option<Finalize>,
}

/// The finalize timers of a stream whose CloseStream went out.
struct Finalize {
    safety: Instant,
    idle: Instant,
}

impl Closing {
    fn new(lane: Lane) -> Self {
        Self {
            lane,
            bound: Instant::now() + CLOSING_BOUND,
            finalize: None,
        }
    }

    /// The stream reported `event` at `now`: CloseStream starts the finalize timers, anything after
    /// it restarts the idle timer.
    fn heard(&mut self, event: &StreamEvent, now: Instant) {
        if let Some(finalize) = self.finalize.as_mut() {
            finalize.idle = now + FINALIZE_IDLE;
        } else if *event == StreamEvent::FinishSent {
            self.finalize = Some(Finalize {
                safety: now + FINALIZE_SAFETY,
                idle: now + FINALIZE_IDLE,
            });
        }
    }

    fn deadline(&self) -> Instant {
        self.finalize
            .as_ref()
            .map_or(self.bound, |finalize| finalize.safety.min(finalize.idle))
    }
}

struct Dictation<T> {
    transport: T,
    events: EventTx,
    stream_events: StreamEvents,
    next_id: StreamId,
    segments: Segments,
    /// The stream the audio goes to; `None` after the stop or a failure.
    current: Option<Lane>,
    spare: Option<Spare>,
    /// When the next spare is opened after a failed one.
    spare_retry: Option<Instant>,
    spare_failures: u32,
    closing: Vec<Closing>,
    /// `None` when segmenting is off.
    rule: Option<CutRule>,
}

/// Runs one dictation until the audio ends and every stream has given its last result.
pub async fn run<T: Transport>(
    transport: T,
    mut audio: AudioRx,
    events: EventTx,
    segmenting: bool,
) {
    let (stream_events, mut stream_rx) = unbounded_channel();
    let mut dictation = Dictation {
        transport,
        events,
        stream_events,
        next_id: 0,
        segments: Segments::default(),
        current: None,
        spare: None,
        spare_retry: None,
        spare_failures: 0,
        closing: Vec::new(),
        rule: segmenting.then(CutRule::default),
    };
    dictation.start();
    let mut recording = true;
    loop {
        let deadline = dictation.next_deadline();
        // A fixed order among inputs that are ready together: what the streams reported first (a
        // final beats its timer, a failed spare is known before the next chunk could cut onto it),
        // then the timers, then the audio.
        tokio::select! {
            biased;
            Some((id, event)) = stream_rx.recv() => dictation.on_stream(id, event),
            () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                dictation.on_timers(Instant::now());
            }
            chunk = audio.recv(), if recording && dictation.current.is_some() => match chunk {
                Some(samples) => dictation.hear(samples),
                None => {
                    recording = false;
                    dictation.stop();
                }
            },
        }
        if dictation.current.is_none() && dictation.closing.is_empty() {
            break;
        }
    }
    let rest = dictation.segments.end_all();
    dictation.forward(rest);
}

impl<T: Transport> Dictation<T> {
    fn start(&mut self) {
        let current = self.open();
        let events = self.segments.begin(current.id);
        self.current = Some(current);
        self.forward(events);
        if self.rule.is_some() {
            self.open_spare();
        }
    }

    fn open(&mut self) -> Lane {
        let id = self.next_id;
        self.next_id += 1;
        let (input, receiver) = unbounded_channel();
        self.transport
            .open(id, receiver, self.stream_events.clone());
        Lane { id, input }
    }

    fn open_spare(&mut self) {
        self.spare_retry = None;
        let lane = self.open();
        self.segments.watch(lane.id);
        self.spare = Some(Spare {
            lane,
            connected: false,
        });
    }

    /// Drops the spare: its connection closes without a result.
    fn discard_spare(&mut self) {
        if let Some(spare) = self.spare.take() {
            self.segments.forget(spare.lane.id);
        }
    }

    fn forward(&self, events: Vec<Event>) {
        for event in events {
            let _ = self.events.send(event);
        }
    }

    /// One chunk of audio: to the current stream, and during a tee to the spare too, from the chunk
    /// that started the tee on.
    fn hear(&mut self, samples: Vec<i16>) {
        let Some(current) = &self.current else {
            return;
        };
        let Some(rule) = self.rule.as_mut() else {
            current.send(StreamInput::Audio(samples));
            return;
        };
        if let Some(spare) = self.spare.as_ref().filter(|_| rule.teeing()) {
            spare.lane.send(StreamInput::Audio(samples.clone()));
        }
        let spare_ready = self.spare.as_ref().is_some_and(|spare| spare.connected);
        let decision = rule.push(&samples, &self.segments.latest(current.id), spare_ready);
        if decision == Some(Decision::StartTee) {
            // The chunk that completed the pause goes to the spare too: the next sentence may
            // already begin in it.
            if let Some(spare) = &self.spare {
                spare.lane.send(StreamInput::Audio(samples.clone()));
            }
        }
        current.send(StreamInput::Audio(samples));
        match decision {
            None | Some(Decision::StartTee) => {}
            Some(Decision::Cut { tee }) => self.cut(tee),
            Some(Decision::EndTee) => {
                self.discard_spare();
                self.open_spare();
            }
        }
    }

    /// The current stream gets CloseStream; the spare becomes the current stream.
    fn cut(&mut self, tee: bool) {
        let Some(spare) = self.spare.take() else {
            return;
        };
        let Some(old) = self.current.replace(spare.lane) else {
            return;
        };
        old.send(StreamInput::Finish);
        self.segments.cut(old.id, tee);
        self.closing.push(Closing::new(old));
        if let Some(current) = &self.current {
            let events = self.segments.begin(current.id);
            self.forward(events);
        }
        self.open_spare();
    }

    /// The recording stopped: the spare is closed without audio, the current stream gets
    /// CloseStream, and the dictation waits for every closing stream.
    fn stop(&mut self) {
        self.discard_spare();
        self.spare_retry = None;
        if let Some(rule) = self.rule.as_mut() {
            rule.spare_lost();
        }
        if let Some(current) = self.current.take() {
            current.send(StreamInput::Finish);
            self.segments.cut(current.id, false);
            self.closing.push(Closing::new(current));
        }
    }

    fn on_stream(&mut self, id: StreamId, event: StreamEvent) {
        if let Some(closing) = self
            .closing
            .iter_mut()
            .find(|closing| closing.lane.id == id)
        {
            closing.heard(&event, Instant::now());
        }
        match event {
            StreamEvent::Connected => {
                if let Some(spare) = self.spare.as_mut().filter(|spare| spare.lane.id == id) {
                    spare.connected = true;
                    self.spare_failures = 0;
                }
            }
            StreamEvent::Text { text, is_final } => {
                let events = self.segments.text(id, text, is_final);
                self.forward(events);
            }
            StreamEvent::Endpoint => self.segments.endpoint(id),
            StreamEvent::FinishSent => {}
            StreamEvent::Closed => self.ended(id, None),
            StreamEvent::Failed(message) => self.ended(id, Some(message)),
        }
    }

    /// Stream `id` sends nothing more. What that means depends on its role.
    fn ended(&mut self, id: StreamId, failure: Option<String>) {
        if let Some(index) = self
            .closing
            .iter()
            .position(|closing| closing.lane.id == id)
        {
            // After CloseStream an error is not an error of the dictation (D8): the stream's
            // last interim, trimmed, is its final.
            if let Some(message) = failure {
                eprintln!("Claude voice stream {id} failed after CloseStream: {message}");
            }
            self.closing.remove(index);
            let events = self.segments.end(id);
            self.forward(events);
        } else if self.spare.as_ref().is_some_and(|spare| spare.lane.id == id) {
            self.spare_failed(failure.unwrap_or_else(|| text("claude.connectionLost")));
        } else if self
            .current
            .as_ref()
            .is_some_and(|current| current.id == id)
        {
            self.fail(failure.unwrap_or_else(|| text("claude.connectionLost")));
        }
        // Otherwise a discarded spare closed: nothing to do.
    }

    /// A spare that fails is not an error of the dictation (D5): it goes on on its current stream
    /// and tries a new spare after a short wait, a bounded number of times.
    fn spare_failed(&mut self, message: String) {
        if let Some(rule) = self.rule.as_mut() {
            rule.spare_lost();
        }
        self.discard_spare();
        self.spare_failures += 1;
        if self.spare_failures < SPARE_ATTEMPTS {
            eprintln!("Claude spare stream failed: {message}; trying a new one");
            self.spare_retry = Some(Instant::now() + SPARE_RETRY_WAIT);
        } else {
            eprintln!(
                "Claude spare stream failed {SPARE_ATTEMPTS} times in a row: {message}; this dictation stays on one stream"
            );
        }
    }

    /// The current stream failed: the dictation ends with the error, as with a single stream.
    /// Streams that are closing still give their results.
    fn fail(&mut self, message: String) {
        let _ = self.events.send(Event::Error(message));
        self.discard_spare();
        self.spare_retry = None;
        if let Some(current) = self.current.take() {
            let events = self.segments.end(current.id);
            self.forward(events);
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        self.closing
            .iter()
            .map(Closing::deadline)
            .chain(self.spare_retry)
            .min()
    }

    fn on_timers(&mut self, now: Instant) {
        let (expired, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.closing)
            .into_iter()
            .partition(|closing| closing.deadline() <= now);
        self.closing = waiting;
        for closing in expired {
            // Dropping the lane closes the connection; the segment's final is its last interim.
            let events = self.segments.end(closing.lane.id);
            self.forward(events);
        }
        if self.spare_retry.is_some_and(|at| at <= now) && self.current.is_some() {
            self.open_spare();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ops::Range;
    use std::sync::{Arc, Mutex};

    use tokio::sync::mpsc::error::TryRecvError;

    use crate::providers::claude::cut::{PAUSE_MS, TEE_WINDOW_MS};

    /// 10 ms chunks of 16 kHz audio.
    const CHUNK: usize = 160;

    fn speech(ms: usize) -> Vec<Vec<i16>> {
        let samples: Vec<i16> = (0..ms * 16)
            .map(|i| if (i / 8) % 2 == 0 { 3_000 } else { -3_000 })
            .collect();
        samples.chunks(CHUNK).map(<[i16]>::to_vec).collect()
    }

    fn silence(ms: usize) -> Vec<Vec<i16>> {
        vec![vec![0; CHUNK]; ms / 10]
    }

    /// Every chunk the harness feeds carries its number in its first two samples (a few units, far
    /// below what counts as speech), so a stream's record is the exact numbers it received and a
    /// chunk replaced by a copy of another shows.
    fn tagged(mut chunk: Vec<i16>, tag: usize) -> Vec<i16> {
        assert!(tag < 1 << 12, "too many chunks to number");
        chunk[0] += (tag & 63) as i16;
        chunk[1] += (tag >> 6) as i16;
        chunk
    }

    /// The number of a chunk made by `tagged`; its third sample is the unchanged level.
    fn tag_of(chunk: &[i16]) -> usize {
        let level = chunk[2];
        (chunk[0] - level) as usize + (((chunk[1] - level) as usize) << 6)
    }

    fn chunks(range: Range<usize>) -> Vec<usize> {
        range.collect()
    }

    /// A stream the dictation opened, as the fake transport keeps it; nothing goes to a network.
    struct Opened {
        id: StreamId,
        input: UnboundedReceiver<StreamInput>,
        events: StreamEvents,
        /// The numbers of the chunks the stream received before CloseStream, in order.
        received: Vec<usize>,
        finished: bool,
        /// The dictation dropped its end: the connection would be closed without a result.
        dropped: bool,
        /// Chunks received after CloseStream; there must be none.
        after_finish: Vec<usize>,
        /// The handshake is still running: CloseStream is not sent yet. Otherwise the fake reports
        /// at once that it went out.
        handshaking: bool,
    }

    #[derive(Clone, Default)]
    struct FakeTransport {
        opened: Arc<Mutex<Vec<Opened>>>,
    }

    impl Transport for FakeTransport {
        fn open(&self, id: StreamId, input: UnboundedReceiver<StreamInput>, events: StreamEvents) {
            self.opened.lock().unwrap().push(Opened {
                id,
                input,
                events,
                received: Vec::new(),
                finished: false,
                dropped: false,
                after_finish: Vec::new(),
                handshaking: false,
            });
        }
    }

    struct Harness {
        transport: FakeTransport,
        audio: Option<UnboundedSender<Vec<i16>>>,
        events: UnboundedReceiver<Event>,
        task: tokio::task::JoinHandle<()>,
        fed: usize,
    }

    /// Lets the dictation task handle everything that is queued.
    async fn settle() {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    impl Harness {
        async fn start(segmenting: bool) -> Self {
            let transport = FakeTransport::default();
            let (audio, audio_rx) = unbounded_channel();
            let (event_tx, events) = unbounded_channel();
            let task = tokio::spawn(run(transport.clone(), audio_rx, event_tx, segmenting));
            settle().await;
            Self {
                transport,
                audio: Some(audio),
                events,
                task,
                fed: 0,
            }
        }

        /// Queues the next chunk, numbered, without letting the dictation handle it yet.
        fn push(&mut self, chunk: Vec<i16>) {
            if let Some(audio) = &self.audio {
                audio.send(tagged(chunk, self.fed)).unwrap();
                self.fed += 1;
            }
        }

        async fn feed(&mut self, chunks: Vec<Vec<i16>>) {
            for chunk in chunks {
                self.push(chunk);
                settle().await;
            }
            self.collect();
        }

        async fn stop(&mut self) {
            self.audio = None;
            settle().await;
            self.collect();
        }

        /// Queues an event of stream `id` without letting the dictation handle it yet.
        fn queue(&self, id: StreamId, event: StreamEvent) {
            let opened = self.transport.opened.lock().unwrap();
            let stream = opened.iter().find(|stream| stream.id == id).unwrap();
            stream.events.send((id, event)).unwrap();
        }

        async fn report(&mut self, id: StreamId, event: StreamEvent) {
            self.queue(id, event);
            settle().await;
            self.collect();
        }

        async fn interim(&mut self, id: StreamId, text: &str) {
            let text = text.to_owned();
            self.report(
                id,
                StreamEvent::Text {
                    text,
                    is_final: false,
                },
            )
            .await;
        }

        /// Takes what every stream received so far into its record.
        fn collect(&self) {
            for stream in self.transport.opened.lock().unwrap().iter_mut() {
                loop {
                    match stream.input.try_recv() {
                        Ok(StreamInput::Audio(chunk)) if stream.finished => {
                            stream.after_finish.push(tag_of(&chunk));
                        }
                        Ok(StreamInput::Audio(chunk)) => stream.received.push(tag_of(&chunk)),
                        Ok(StreamInput::Finish) => {
                            stream.finished = true;
                            if !stream.handshaking {
                                let _ = stream.events.send((stream.id, StreamEvent::FinishSent));
                            }
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            stream.dropped = true;
                            break;
                        }
                    }
                }
            }
        }

        fn opened(&self) -> Vec<StreamId> {
            self.transport
                .opened
                .lock()
                .unwrap()
                .iter()
                .map(|stream| stream.id)
                .collect()
        }

        /// Stream `id` is still connecting: what it is sent waits, CloseStream does not go out.
        fn handshaking(&self, id: StreamId) {
            let mut opened = self.transport.opened.lock().unwrap();
            let stream = opened.iter_mut().find(|stream| stream.id == id).unwrap();
            stream.handshaking = true;
        }

        /// The numbers of the chunks stream `id` received, in order.
        fn received(&self, id: StreamId) -> Vec<usize> {
            let opened = self.transport.opened.lock().unwrap();
            let stream = opened.iter().find(|stream| stream.id == id).unwrap();
            assert_eq!(
                stream.after_finish,
                Vec::<usize>::new(),
                "stream {id} got audio after CloseStream"
            );
            stream.received.clone()
        }

        /// (finished, dropped) of a stream.
        fn state(&self, id: StreamId) -> (bool, bool) {
            let opened = self.transport.opened.lock().unwrap();
            let stream = opened.iter().find(|stream| stream.id == id).unwrap();
            (stream.finished, stream.dropped)
        }

        fn events(&mut self) -> Vec<Event> {
            let mut events = Vec::new();
            while let Ok(event) = self.events.try_recv() {
                events.push(event);
            }
            events
        }

        /// Calibration and a first sentence on stream `id` (chunks 0 to 119), with the spare
        /// `spare` connected.
        async fn first_sentence(&mut self, id: StreamId, spare: StreamId, latest: &str) {
            self.report(spare, StreamEvent::Connected).await;
            self.feed(silence(200)).await;
            self.feed(speech(1_000)).await;
            self.interim(id, latest).await;
        }
    }

    fn final_(text: &str) -> Event {
        Event::Final(text.to_owned())
    }

    fn interim(text: &str) -> Event {
        Event::Interim(text.to_owned())
    }

    fn text_final(text: &str) -> StreamEvent {
        StreamEvent::Text {
            text: text.to_owned(),
            is_final: true,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_spare_is_opened_at_the_start_and_after_each_cut_and_each_ended_tee() {
        let mut dictation = Harness::start(true).await;
        assert_eq!(dictation.opened(), [0, 1], "the current stream and a spare");
        dictation.first_sentence(0, 1, "Hallo Welt.").await;
        dictation.feed(silence(PAUSE_MS as usize)).await;
        assert!(dictation.state(0).0, "the pause cut the first stream");
        assert_eq!(dictation.opened(), [0, 1, 2], "a new spare after the cut");
        dictation.report(2, StreamEvent::Connected).await;
        dictation.feed(speech(1_000)).await;
        dictation.interim(1, "Wie geht").await;
        dictation
            .feed(silence((PAUSE_MS + TEE_WINDOW_MS) as usize))
            .await;
        assert_eq!(
            dictation.state(2),
            (false, true),
            "the ended tee discarded the spare"
        );
        assert_eq!(
            dictation.opened(),
            [0, 1, 2, 3],
            "a new spare after the ended tee"
        );
        assert!(!dictation.state(1).0, "the current stream goes on");
    }

    #[tokio::test(start_paused = true)]
    async fn every_chunk_goes_to_one_current_stream_and_to_the_spare_during_a_tee() {
        let mut dictation = Harness::start(true).await;
        dictation.first_sentence(0, 1, "Hallo Welt").await;
        // Chunks 120 to 149: the pause; the tee starts with chunk 149.
        dictation.feed(silence(PAUSE_MS as usize)).await;
        assert_eq!(
            dictation.received(1),
            [149],
            "no audio to the spare before the tee, the chunk that started it included"
        );
        // The tee: the speaker goes on (150 to 169), then the first stream marks the sentence end,
        // and chunk 170 cuts.
        dictation.feed(speech(200)).await;
        assert_eq!(
            dictation.received(1),
            chunks(149..170),
            "the tee sends every chunk to the spare too"
        );
        dictation.interim(0, "Hallo Welt.").await;
        dictation.feed(speech(10)).await;
        assert!(
            dictation.state(0).0,
            "the sentence end in the tee cut the first stream"
        );
        dictation.feed(speech(500)).await;
        assert_eq!(
            dictation.received(0),
            chunks(0..171),
            "the first stream got everything up to the cut, each chunk once and in order"
        );
        assert_eq!(
            dictation.received(1),
            chunks(149..221),
            "the second stream got the tee and everything after it"
        );
        assert_eq!(
            dictation.received(2),
            chunks(0..0),
            "the new spare gets nothing outside a tee"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_chunk_that_starts_the_tee_goes_to_the_spare_too() {
        let mut dictation = Harness::start(true).await;
        dictation.first_sentence(0, 1, "Hallo Welt").await;
        dictation.feed(silence(PAUSE_MS as usize)).await;
        assert_eq!(
            dictation.received(1),
            [149],
            "chunk 149 completed 300 ms of silence and started the tee; the next sentence may begin in it"
        );
        assert_eq!(dictation.received(0), chunks(0..150));
    }

    #[tokio::test(start_paused = true)]
    async fn a_discarded_spare_got_only_the_tee_and_the_current_stream_everything() {
        let mut dictation = Harness::start(true).await;
        dictation.first_sentence(0, 1, "Also,").await;
        dictation
            .feed(silence((PAUSE_MS + TEE_WINDOW_MS) as usize))
            .await;
        assert!(dictation.state(1).1, "the spare was discarded");
        assert_eq!(
            dictation.received(1),
            chunks(149..150 + (TEE_WINDOW_MS / 10) as usize),
            "the chunk that started the tee and the window after it"
        );
        assert_eq!(dictation.received(0), chunks(0..dictation.fed));
    }

    #[tokio::test(start_paused = true)]
    async fn at_the_stop_the_spare_is_closed_and_the_end_waits_for_every_closing_stream() {
        let mut dictation = Harness::start(true).await;
        dictation.first_sentence(0, 1, "Eins.").await;
        dictation.feed(silence(PAUSE_MS as usize)).await;
        dictation.report(2, StreamEvent::Connected).await;
        dictation.feed(speech(500)).await;
        dictation.interim(1, "Zwei.").await;
        dictation.stop().await;
        assert_eq!(dictation.received(2), chunks(0..0));
        assert_eq!(
            dictation.state(2),
            (false, true),
            "the spare is closed without audio and without CloseStream"
        );
        assert_eq!(
            dictation.received(0),
            chunks(0..150),
            "the first stream, cut at chunk 149"
        );
        assert_eq!(
            dictation.received(1),
            chunks(150..200),
            "the second stream, up to the stop"
        );
        assert!(
            dictation.state(0).0 && dictation.state(1).0,
            "both got CloseStream"
        );
        // The second stream answers first; the end still waits for the first.
        dictation.report(1, text_final("Zwei.")).await;
        dictation.report(1, StreamEvent::Closed).await;
        assert!(
            !dictation.task.is_finished(),
            "the first stream has not ended yet"
        );
        dictation.report(0, text_final("Eins.")).await;
        dictation.report(0, StreamEvent::Closed).await;
        settle().await;
        assert!(dictation.task.is_finished());
        assert_eq!(
            dictation.events(),
            [interim("Eins."), final_("Eins."), final_("Zwei.")],
            "the second segment, held back while the first was open, comes as its final"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_spare_that_fails_leaves_the_dictation_running_and_cutting_resumes_once_one_connects()
    {
        let mut dictation = Harness::start(true).await;
        dictation
            .report(1, StreamEvent::Failed("Connection lost.".to_owned()))
            .await;
        dictation.feed(silence(200)).await;
        dictation.feed(speech(1_000)).await;
        dictation.interim(0, "Hallo Welt.").await;
        assert_eq!(
            dictation.opened(),
            [0, 1],
            "a short wait before the next try"
        );
        tokio::time::sleep(SPARE_RETRY_WAIT).await;
        settle().await;
        // The new spare is not connected yet: no cut.
        assert_eq!(dictation.opened(), [0, 1, 2]);
        dictation.feed(silence(600)).await;
        assert!(!dictation.state(0).0, "no cut without a connected spare");
        dictation.feed(speech(500)).await;
        dictation.interim(0, "Hallo Welt. Wie geht's?").await;
        dictation.report(2, StreamEvent::Connected).await;
        dictation.feed(silence(PAUSE_MS as usize)).await;
        assert!(
            dictation.state(0).0,
            "the connected spare made the cut possible again"
        );
        assert_eq!(dictation.received(0), chunks(0..260), "cut at chunk 259");
        assert_eq!(
            dictation.received(1),
            chunks(0..0),
            "the failed spare got nothing"
        );
        assert_eq!(dictation.received(2), chunks(0..0), "no tee before the cut");
        assert!(
            !dictation
                .events()
                .iter()
                .any(|event| matches!(event, Event::Error(_))),
            "a failed spare is no error of the dictation"
        );
        assert!(!dictation.task.is_finished());
    }

    #[tokio::test(start_paused = true)]
    async fn an_error_on_a_closing_stream_does_not_end_the_dictation_one_on_the_current_does() {
        let mut dictation = Harness::start(true).await;
        dictation.first_sentence(0, 1, "Hallo Welt.").await;
        dictation.feed(silence(PAUSE_MS as usize)).await;
        dictation
            .report(0, StreamEvent::Failed("Server error.".to_owned()))
            .await;
        assert_eq!(
            dictation.events(),
            [interim("Hallo Welt."), final_("Hallo Welt.")]
        );
        dictation.feed(speech(100)).await;
        assert_eq!(dictation.received(0), chunks(0..150));
        assert_eq!(
            dictation.received(1),
            chunks(150..160),
            "the dictation goes on on the next stream"
        );
        dictation.interim(1, "Wie").await;
        dictation
            .report(1, StreamEvent::Failed("Connection lost.".to_owned()))
            .await;
        settle().await;
        assert_eq!(
            dictation.events(),
            [
                interim("Wie"),
                Event::Error("Connection lost.".to_owned()),
                final_("Wie")
            ]
        );
        assert!(
            dictation.task.is_finished(),
            "the error on the current stream ended it"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_closing_stream_without_a_final_gives_its_trimmed_last_interim_after_the_timers() {
        let mut dictation = Harness::start(true).await;
        dictation.first_sentence(0, 1, "Hallo Welt").await;
        dictation.feed(silence(PAUSE_MS as usize)).await;
        dictation.feed(speech(100)).await;
        dictation.interim(0, "Hallo Welt.").await;
        dictation.feed(speech(10)).await;
        assert!(dictation.state(0).0, "cut during the tee");
        assert_eq!(dictation.received(0), chunks(0..161));
        assert_eq!(dictation.received(1), chunks(149..161));
        dictation.interim(0, "Hallo Welt. Schau").await;
        dictation.interim(1, "Schau").await;
        assert_eq!(
            dictation.events(),
            [interim("Hallo Welt"), interim("Hallo Welt.")]
        );
        // No final and no close: the idle timer ends the wait.
        tokio::time::sleep(FINALIZE_IDLE).await;
        settle().await;
        dictation.collect();
        assert_eq!(
            dictation.events(),
            [final_("Hallo Welt."), interim("Schau")]
        );
        assert!(dictation.state(0).1, "the stream that timed out is closed");
    }

    #[tokio::test(start_paused = true)]
    async fn the_closing_timers_start_when_close_stream_goes_out_not_at_the_stop() {
        let mut dictation = Harness::start(true).await;
        // A short dictation, stopped while the first stream's handshake still runs.
        dictation.handshaking(0);
        dictation.feed(speech(500)).await;
        dictation.stop().await;
        assert!(dictation.state(0).0, "CloseStream is queued for the stream");
        tokio::time::sleep(FINALIZE_SAFETY).await;
        settle().await;
        assert!(
            !dictation.task.is_finished(),
            "longer than both finalize timers, but CloseStream has not gone out: still waiting"
        );
        // The handshake completes and CloseStream goes out; the timers count from here.
        dictation.report(0, StreamEvent::FinishSent).await;
        tokio::time::sleep(FINALIZE_IDLE - Duration::from_millis(10)).await;
        settle().await;
        assert!(!dictation.task.is_finished());
        dictation.interim(0, "Hallo Welt").await;
        dictation.report(0, text_final("Hallo Welt.")).await;
        dictation.report(0, StreamEvent::Closed).await;
        settle().await;
        assert!(dictation.task.is_finished());
        assert_eq!(
            dictation.events(),
            [
                interim("Hallo Welt"),
                interim("Hallo Welt."),
                final_("Hallo Welt.")
            ],
            "the segment ends with its result"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_closing_stream_that_never_connects_ends_after_the_connect_timeout_and_the_finalize_timers(
    ) {
        let mut dictation = Harness::start(true).await;
        dictation.handshaking(0);
        dictation.feed(speech(500)).await;
        dictation.stop().await;
        let bound = CONNECT_TIMEOUT + FINALIZE_SAFETY;
        tokio::time::sleep(bound - Duration::from_millis(10)).await;
        settle().await;
        assert!(
            !dictation.task.is_finished(),
            "the connect may still succeed"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
        settle().await;
        dictation.collect();
        assert!(
            dictation.task.is_finished(),
            "the overall bound ended the wait"
        );
        assert!(
            dictation.state(0).1,
            "the stream was dropped, so it sends nothing once it connects"
        );
        assert_eq!(dictation.events(), Vec::<Event>::new());
    }

    /// Which of several ready inputs the dictation takes first is what the next two tests check; each
    /// runs its case many times so that a random order would show.
    const ORDER_RUNS: usize = 16;

    #[tokio::test(start_paused = true)]
    async fn a_final_queued_when_the_deadline_fires_wins_over_the_timer() {
        for run in 0..ORDER_RUNS {
            let mut dictation = Harness::start(true).await;
            dictation.first_sentence(0, 1, "Hallo Welt.").await;
            // Chunk 149 cuts; CloseStream goes out and the idle timer of stream 0 starts.
            dictation.feed(silence(PAUSE_MS as usize)).await;
            settle().await;
            // The idle deadline passes, and the final arrives at the same moment.
            tokio::time::advance(FINALIZE_IDLE).await;
            dictation.queue(0, text_final("Hallo, Welt."));
            dictation.queue(0, StreamEvent::Closed);
            settle().await;
            let events = dictation.events();
            assert_eq!(
                events.last(),
                Some(&final_("Hallo, Welt.")),
                "run {run}: the final, not the last interim: {events:?}"
            );
            assert!(
                !events.contains(&final_("Hallo Welt.")),
                "run {run}: the timer ended the segment first: {events:?}"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_spare_failure_queued_with_the_cutting_chunk_is_handled_before_the_cut() {
        for run in 0..ORDER_RUNS {
            let mut dictation = Harness::start(true).await;
            dictation.first_sentence(0, 1, "Hallo Welt.").await;
            // 290 ms of the pause; the next chunk would complete 300 ms and cut.
            dictation.feed(silence(PAUSE_MS as usize - 10)).await;
            dictation.queue(1, StreamEvent::Failed("Connection lost.".to_owned()));
            dictation.push(silence(10).remove(0));
            settle().await;
            dictation.collect();
            assert!(
                !dictation.state(0).0,
                "run {run}: no cut onto the failed spare"
            );
            assert_eq!(
                dictation.received(0),
                chunks(0..150),
                "run {run}: the first stream goes on"
            );
            assert_eq!(dictation.received(1), chunks(0..0), "run {run}");
            assert!(
                !dictation
                    .events()
                    .iter()
                    .any(|event| matches!(event, Event::Error(_))),
                "run {run}: the failed spare was promoted and ended the dictation"
            );
            assert!(!dictation.task.is_finished(), "run {run}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn with_segmenting_off_the_dictation_is_one_stream_without_a_spare() {
        let mut dictation = Harness::start(false).await;
        assert_eq!(dictation.opened(), [0], "one stream, no spare");
        dictation.feed(silence(200)).await;
        dictation.feed(speech(1_000)).await;
        dictation.interim(0, "Hallo Welt.").await;
        dictation.feed(silence(1_500)).await;
        dictation.feed(speech(500)).await;
        dictation.interim(0, "Hallo Welt. Wie geht's").await;
        assert_eq!(dictation.opened(), [0], "no cut");
        assert!(!dictation.state(0).0);
        dictation.stop().await;
        assert_eq!(dictation.received(0), chunks(0..dictation.fed));
        assert_eq!(dictation.state(0), (true, false));
        dictation
            .report(0, text_final("Hallo Welt. Wie geht's?"))
            .await;
        dictation.report(0, StreamEvent::Closed).await;
        settle().await;
        assert!(dictation.task.is_finished());
        assert_eq!(
            dictation.events(),
            [
                interim("Hallo Welt."),
                interim("Hallo Welt. Wie geht's"),
                interim("Hallo Welt. Wie geht's?"),
                final_("Hallo Welt. Wie geht's?")
            ]
        );
    }
}
