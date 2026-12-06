//! Claude Code route: the voice-mode WebSocket Claude Code itself uses (live, word by word).
//! Protocol taken from Claude Code 2.1.336, see docs/research/2026-12-03-transcription-endpoints.md.

use std::time::Duration;

use futures_util::{Sink, SinkExt, StreamExt};
use serde_json::Value;
use tokio::time::{interval_at, sleep, timeout, Instant};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{header, HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

use super::{AudioRx, Event, EventTx};
use crate::auth;
use crate::i18n::{text, text_with};

const ENDPOINT: &str = "wss://api.anthropic.com/api/ws/speech_to_text/voice_stream";
const USER_AGENT: &str = "claude-cli/2.1.336 (external, cli)";
const KEEP_ALIVE: &str = r#"{"type":"KeepAlive"}"#;
const CLOSE_STREAM: &str = r#"{"type":"CloseStream"}"#;
const KEEP_ALIVE_EVERY: Duration = Duration::from_secs(8);
/// No step may hang the session: a stuck handshake or send ends it with an error.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const SEND_TIMEOUT: Duration = Duration::from_secs(5);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// After CloseStream: give up waiting for the last result after this long in total …
const FINALIZE_SAFETY: Duration = Duration::from_secs(5);
/// … or once the server has been silent for this long.
const FINALIZE_IDLE: Duration = Duration::from_millis(1_500);

#[derive(Debug, PartialEq)]
enum ServerMessage {
    Text(String),
    Endpoint,
    /// The server's own description of the error; empty when it sent none.
    Error(String),
    Other,
}

fn parse(raw: &str) -> ServerMessage {
    let Ok(json) = serde_json::from_str::<Value>(raw) else {
        return ServerMessage::Other;
    };
    let field = |name: &str| json.get(name).and_then(Value::as_str).map(str::to_owned);
    match json.get("type").and_then(Value::as_str) {
        Some("TranscriptInterim" | "TranscriptText") => {
            ServerMessage::Text(field("data").unwrap_or_default())
        }
        Some("TranscriptEndpoint") => ServerMessage::Endpoint,
        Some("TranscriptError") => ServerMessage::Error(
            field("description")
                .or_else(|| field("error_code"))
                .unwrap_or_default(),
        ),
        Some("error") => ServerMessage::Error(field("message").unwrap_or_default()),
        _ => ServerMessage::Other,
    }
}

/// The utterance being recognised: every text the server sends is an interim, and an endpoint (or
/// the end of the stream) makes the latest text final.
#[derive(Default)]
pub(crate) struct Utterance {
    pending: String,
}

impl Utterance {
    fn text(&mut self, text: String) -> Option<Event> {
        if text.is_empty() {
            return None;
        }
        self.pending.clone_from(&text);
        Some(Event::Interim(text))
    }

    /// The final result, if anything was recognised since the last one.
    pub(crate) fn endpoint(&mut self) -> Option<Event> {
        (!self.pending.is_empty()).then(|| Event::Final(std::mem::take(&mut self.pending)))
    }

    /// The event one stored server text frame gives, as `run` handles it (tests replay recorded
    /// streams with it).
    #[cfg(test)]
    pub(crate) fn server_text(&mut self, raw: &str) -> Option<Event> {
        match parse(raw) {
            ServerMessage::Text(text) => self.text(text),
            ServerMessage::Endpoint => self.endpoint(),
            ServerMessage::Error(_) | ServerMessage::Other => None,
        }
    }
}

/// Sends one frame; false if it failed or did not complete within SEND_TIMEOUT.
async fn send<S: Sink<Message> + Unpin>(sink: &mut S, message: Message) -> bool {
    matches!(timeout(SEND_TIMEOUT, sink.send(message)).await, Ok(Ok(())))
}

fn pcm_bytes(samples: &[i16]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

fn connect_error(err: WsError) -> String {
    match err {
        WsError::Http(response)
            if matches!(
                response.status(),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) =>
        {
            text("auth.claude.rejected")
        }
        WsError::Http(response) => text_with(
            "claude.httpError",
            &[("status", &response.status().as_u16().to_string())],
        ),
        other => {
            eprintln!("Claude voice stream not reachable: {other}");
            text("claude.unreachable")
        }
    }
}

/// What the user sees when the server ends the stream with an error.
fn service_error(detail: &str) -> String {
    if detail.is_empty() {
        text("claude.serviceErrorPlain")
    } else {
        text_with("claude.serviceError", &[("detail", detail)])
    }
}

pub async fn run(mut audio: AudioRx, events: EventTx, language: String) {
    let token = match auth::claude_token() {
        Ok(token) => token,
        Err(message) => {
            let _ = events.send(Event::Error(message));
            return;
        }
    };
    // `language` is validated against settings::LANGUAGES, so it is safe inside the query string.
    let url = format!(
        "{ENDPOINT}?encoding=linear16&sample_rate=16000&channels=1&endpointing_ms=300&utterance_end_ms=1000&language={language}&use_conversation_engine=true&forward_interims=typed"
    );
    let mut request = match url.into_client_request() {
        Ok(request) => request,
        Err(err) => {
            eprintln!("Claude request not built: {err}");
            let _ = events.send(Event::Error(text("error.unexpected")));
            return;
        }
    };
    let Ok(bearer) = HeaderValue::from_str(&format!("Bearer {token}")) else {
        let _ = events.send(Event::Error(text("auth.claude.invalid")));
        return;
    };
    let headers = request.headers_mut();
    headers.insert(header::AUTHORIZATION, bearer);
    headers.insert(header::USER_AGENT, HeaderValue::from_static(USER_AGENT));
    headers.insert("x-app", HeaderValue::from_static("cli"));

    // Audio keeps queueing in the channel while the connection is set up, so nothing is lost.
    let socket = match timeout(CONNECT_TIMEOUT, tokio_tungstenite::connect_async(request)).await {
        Ok(Ok((socket, _))) => socket,
        Ok(Err(err)) => {
            let _ = events.send(Event::Error(connect_error(err)));
            return;
        }
        Err(_) => {
            let _ = events.send(Event::Error(text("claude.timeout")));
            return;
        }
    };
    let (mut sink, mut stream) = socket.split();
    if !send(&mut sink, Message::Text(KEEP_ALIVE.to_owned())).await {
        let _ = events.send(Event::Error(text("claude.connectionLost")));
        return;
    }

    let mut keep_alive = interval_at(Instant::now() + KEEP_ALIVE_EVERY, KEEP_ALIVE_EVERY);
    let safety = sleep(Duration::from_secs(24 * 60 * 60));
    let idle = sleep(Duration::from_secs(24 * 60 * 60));
    tokio::pin!(safety, idle);
    let mut utterance = Utterance::default();
    let mut closing = false;

    loop {
        tokio::select! {
            chunk = audio.recv(), if !closing => match chunk {
                Some(samples) => {
                    if !send(&mut sink, Message::Binary(pcm_bytes(&samples))).await {
                        let _ = events.send(Event::Error(text("claude.connectionLost")));
                        break;
                    }
                }
                None => {
                    // Recording stopped: ask the server for the last result.
                    closing = true;
                    let _ = send(&mut sink, Message::Text(CLOSE_STREAM.to_owned())).await;
                    safety.as_mut().reset(Instant::now() + FINALIZE_SAFETY);
                    idle.as_mut().reset(Instant::now() + FINALIZE_IDLE);
                }
            },
            message = stream.next() => {
                if closing {
                    idle.as_mut().reset(Instant::now() + FINALIZE_IDLE);
                }
                match message {
                    Some(Ok(Message::Text(raw))) => match parse(&raw) {
                        ServerMessage::Text(text) => {
                            if let Some(event) = utterance.text(text) {
                                let _ = events.send(event);
                            }
                        }
                        // After CloseStream, backlogged audio can still produce several utterances,
                        // so the loop ends on the server's close or the finalize timers, not here.
                        ServerMessage::Endpoint => {
                            if let Some(event) = utterance.endpoint() {
                                let _ = events.send(event);
                            }
                        }
                        ServerMessage::Error(message) => {
                            if !closing {
                                let _ = events.send(Event::Error(service_error(&message)));
                            }
                            break;
                        }
                        ServerMessage::Other => {}
                    },
                    Some(Ok(Message::Close(_))) | None => {
                        if !closing {
                            let _ = events.send(Event::Error(text("claude.connectionLost")));
                        }
                        break;
                    }
                    Some(Ok(_)) => {}
                    Some(Err(err)) => {
                        if !closing {
                            eprintln!("Claude voice stream failed: {err}");
                            let _ = events.send(Event::Error(text("claude.connectionLost")));
                        }
                        break;
                    }
                }
            },
            _ = keep_alive.tick(), if !closing => {
                let _ = send(&mut sink, Message::Text(KEEP_ALIVE.to_owned())).await;
            },
            _ = &mut safety, if closing => break,
            _ = &mut idle, if closing => break,
        }
    }

    // Whatever was recognised but not yet confirmed is still the best result we have.
    if let Some(event) = utterance.endpoint() {
        let _ = events.send(event);
    }
    let _ = timeout(CLOSE_TIMEOUT, sink.close()).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_server_messages() {
        assert_eq!(
            parse(r#"{"type": "TranscriptInterim", "data": "Hallo"}"#),
            ServerMessage::Text("Hallo".to_owned())
        );
        assert_eq!(
            parse(r#"{"type": "TranscriptText", "data": "Hallo Welt."}"#),
            ServerMessage::Text("Hallo Welt.".to_owned())
        );
        assert_eq!(
            parse(r#"{"type": "TranscriptEndpoint"}"#),
            ServerMessage::Endpoint
        );
        assert_eq!(
            parse(r#"{"type": "TranscriptError", "error_code": "quota"}"#),
            ServerMessage::Error("quota".to_owned())
        );
        assert_eq!(
            parse(r#"{"type": "error", "message": "boom"}"#),
            ServerMessage::Error("boom".to_owned())
        );
        assert_eq!(parse("not json"), ServerMessage::Other);
    }

    #[test]
    fn encodes_pcm_little_endian() {
        assert_eq!(pcm_bytes(&[1, -2]), vec![1, 0, 0xFE, 0xFF]);
    }
}
