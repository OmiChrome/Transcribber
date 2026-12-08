//! The two transcription routes. Each reads 16 kHz mono PCM16 chunks until the channel closes,
//! sends events, and returns when everything spoken so far has been delivered.

pub mod claude;
pub mod codex;
mod voice_activity;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Text of the current utterance that may still change (shown in the overlay only).
    Interim(String),
    /// Text that will not change any more (typed into the focused window).
    Final(String),
    /// The route failed; the session ends.
    Error(String),
}

pub type AudioRx = UnboundedReceiver<Vec<i16>>;
pub type EventTx = UnboundedSender<Event>;

/// End-to-end checks against the real services, with the logins on this machine.
/// Run with: TRANSCRIBBER_TEST_WAV=<16 kHz mono PCM16 wav> cargo test -- --ignored live_
#[cfg(test)]
mod live_tests {
    use std::time::Duration;

    use super::*;
    use tokio::sync::mpsc::unbounded_channel;

    fn load_wav() -> Vec<i16> {
        let path = std::env::var("TRANSCRIBBER_TEST_WAV").expect("TRANSCRIBBER_TEST_WAV not set");
        let bytes = std::fs::read(path).expect("wav not readable");
        let data = bytes
            .windows(4)
            .position(|w| w == b"data")
            .expect("no data chunk")
            + 8;
        let (pairs, _) = bytes[data..].as_chunks::<2>();
        pairs.iter().map(|&pair| i16::from_le_bytes(pair)).collect()
    }

    /// Feeds the file at 5x real time, then closes the audio channel like a stopped recording.
    fn run_route(
        route: fn(AudioRx, EventTx) -> tauri::async_runtime::JoinHandle<()>,
    ) -> Vec<Event> {
        let samples = load_wav();
        tauri::async_runtime::block_on(async move {
            let (audio_tx, audio_rx) = unbounded_channel();
            let (event_tx, mut event_rx) = unbounded_channel();
            let handle = route(audio_rx, event_tx);
            for chunk in samples.chunks(1_600) {
                let _ = audio_tx.send(chunk.to_vec());
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            drop(audio_tx);
            let _ = handle.await;
            let mut events = Vec::new();
            while let Ok(event) = event_rx.try_recv() {
                events.push(event);
            }
            events
        })
    }

    fn final_text(events: &[Event]) -> String {
        assert!(
            !events.iter().any(|e| matches!(e, Event::Error(_))),
            "route failed: {events:?}"
        );
        events
            .iter()
            .filter_map(|e| {
                if let Event::Final(text) = e {
                    Some(text.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    #[ignore]
    fn live_claude_transcribes_the_sample() {
        let events = run_route(|audio, events| {
            tauri::async_runtime::spawn(claude::run(audio, events, "en".to_owned(), false))
        });
        let text = final_text(&events);
        println!("claude: {text}");
        assert!(
            text.to_lowercase().contains("weather"),
            "unexpected text: {text}"
        );
    }

    #[test]
    #[ignore]
    fn live_codex_transcribes_the_sample() {
        let events =
            run_route(|audio, events| tauri::async_runtime::spawn(codex::run(audio, events)));
        let text = final_text(&events);
        println!("codex: {text}");
        assert!(
            text.to_lowercase().contains("weather"),
            "unexpected text: {text}"
        );
    }
}
