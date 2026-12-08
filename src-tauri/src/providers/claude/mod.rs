//! Claude Code route: the voice-mode WebSocket Claude Code itself uses (live, word by word). With
//! live typing on, each sentence gets its own stream, so Claude rewrites it about a second after it
//! ends (`streams`); with live typing off the dictation is one stream, rewritten at the stop.

mod cut;
pub(crate) mod segments;
mod sentences;
mod socket;
pub(crate) mod streams;

use super::{AudioRx, Event, EventTx};

#[cfg(test)]
pub(crate) use socket::{stream_event, VoiceSocket};

/// Runs one dictation; `segmenting`: one stream per sentence instead of one for the whole dictation.
pub async fn run(audio: AudioRx, events: EventTx, language: String, segmenting: bool) {
    let transport = match socket::VoiceSocket::new(language) {
        Ok(transport) => transport,
        Err(message) => {
            let _ = events.send(Event::Error(message));
            return;
        }
    };
    streams::run(transport, audio, events, segmenting).await;
}
