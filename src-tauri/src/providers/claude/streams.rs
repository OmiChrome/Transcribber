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

/// After CloseStream: give up waiting for a stream's last result after this long in total …
pub const FINALIZE_SAFETY: Duration = Duration::from_secs(5);
/// … or once that stream has been silent for this long.
pub const FINALIZE_IDLE: Duration = Duration::from_millis(1_500);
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

/// A stream that got CloseStream and has not ended yet.
struct Closing {
    lane: Lane,
    safety: Instant,
    idle: Instant,
}

impl Closing {
    fn new(lane: Lane) -> Self {
        let now = Instant::now();
        Self {
            lane,
            safety: now + FINALIZE_SAFETY,
            idle: now + FINALIZE_IDLE,
        }
    }

    fn deadline(&self) -> Instant {
        self.safety.min(self.idle)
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
        tokio::select! {
            chunk = audio.recv(), if recording && dictation.current.is_some() => match chunk {
                Some(samples) => dictation.hear(samples),
                None => {
                    recording = false;
                    dictation.stop();
                }
            },
            Some((id, event)) = stream_rx.recv() => dictation.on_stream(id, event),
            () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                dictation.on_timers(Instant::now());
            }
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

    /// One chunk of audio: to the current stream, during a tee to the spare too, then the cut rule.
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
            closing.idle = Instant::now() + FINALIZE_IDLE;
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
