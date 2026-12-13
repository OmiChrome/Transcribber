//! The Claude Code voice stream: one WebSocket per stream, the protocol Claude Code itself uses.
//! Protocol taken from Claude Code 2.1.336, see docs/research/2026-12-03-transcription-endpoints.md
//! and, for one stream per sentence, docs/research/2026-12-08-claude-sentence-streams.md.

use std::time::Duration;

use futures_util::{Sink, SinkExt, StreamExt};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{interval_at, timeout, Instant};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::Request;
use tokio_tungstenite::tungstenite::http::{header, HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

use super::segments::StreamId;
use super::streams::{StreamEvent, StreamEvents, StreamInput, Transport, CONNECT_TIMEOUT};
use crate::auth;
use crate::i18n::{text, text_with};

const ENDPOINT: &str = "wss://api.anthropic.com/api/ws/speech_to_text/voice_stream";
const USER_AGENT: &str = concat!("transcribber/", env!("CARGO_PKG_VERSION"));
const KEEP_ALIVE: &str = r#"{"type":"KeepAlive"}"#;
const CLOSE_STREAM: &str = r#"{"type":"CloseStream"}"#;
const KEEP_ALIVE_EVERY: Duration = Duration::from_secs(8);
/// No step may hang a stream: a stuck handshake (CONNECT_TIMEOUT) or send ends it with an error.
const SEND_TIMEOUT: Duration = Duration::from_secs(5);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, PartialEq)]
enum ServerMessage {
    /// `TranscriptInterim` or, after CloseStream, `TranscriptText` (`is_final`).
    Text {
        text: String,
        is_final: bool,
    },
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
        Some(kind @ ("TranscriptInterim" | "TranscriptText")) => ServerMessage::Text {
            text: field("data").unwrap_or_default(),
            is_final: kind == "TranscriptText",
        },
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

/// The stream event one stored server text frame gives, as a stream reports it (tests replay
/// recorded streams with it).
#[cfg(test)]
pub fn stream_event(raw: &str) -> Option<StreamEvent> {
    match parse(raw) {
        ServerMessage::Text { text, is_final } => Some(StreamEvent::Text { text, is_final }),
        ServerMessage::Endpoint => Some(StreamEvent::Endpoint),
        ServerMessage::Error(_) | ServerMessage::Other => None,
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
            eprintln!(
                "Claude voice stream rejected the login: {}",
                response.status()
            );
            text("auth.claude.rejected")
        }
        WsError::Http(response) => {
            eprintln!("Claude voice stream answered {}", response.status());
            text_with(
                "claude.httpError",
                &[("status", &response.status().as_u16().to_string())],
            )
        }
        other => {
            eprintln!("Claude voice stream not reachable: {other}");
            text("claude.unreachable")
        }
    }
}

/// What the user sees when the server ends the stream with an error.
fn service_error(detail: &str) -> String {
    eprintln!("Claude voice stream ended with a server error: {detail:?}");
    if detail.is_empty() {
        text("claude.serviceErrorPlain")
    } else {
        text_with("claude.serviceError", &[("detail", detail)])
    }
}

/// The next input for the server; `None` once the dictation dropped the stream.
async fn next_input(input: &mut UnboundedReceiver<StreamInput>) -> Option<StreamInput> {
    let next = input.recv().await;
    // Input still queued when the dictation dropped the stream (a discarded spare, a closing stream
    // ended by its timer) is not sent.
    if input.is_closed() {
        None
    } else {
        next
    }
}

/// Opens Claude Code voice streams with the login of this machine.
pub struct VoiceSocket {
    token: String,
    language: String,
}

impl VoiceSocket {
    /// Reads the Claude Code login once for the whole dictation. `language` is validated against
    /// settings::LANGUAGES, so it is safe inside the query string.
    pub fn new(language: String) -> Result<Self, String> {
        let token = auth::claude_token()?;
        Ok(Self { token, language })
    }

    fn request(&self) -> Result<Request, String> {
        let language = &self.language;
        let url = format!(
            "{ENDPOINT}?encoding=linear16&sample_rate=16000&channels=1&endpointing_ms=300&utterance_end_ms=1000&language={language}&use_conversation_engine=true&forward_interims=typed"
        );
        let mut request = url.into_client_request().map_err(|err| {
            eprintln!("Claude request not built: {err}");
            text("error.unexpected")
        })?;
        let bearer = HeaderValue::from_str(&format!("Bearer {}", self.token))
            .map_err(|_| text("auth.claude.invalid"))?;
        let headers = request.headers_mut();
        headers.insert(header::AUTHORIZATION, bearer);
        headers.insert(header::USER_AGENT, HeaderValue::from_static(USER_AGENT));
        Ok(request)
    }
}

impl Transport for VoiceSocket {
    fn open(&self, id: StreamId, input: UnboundedReceiver<StreamInput>, events: StreamEvents) {
        let request = self.request();
        tauri::async_runtime::spawn(async move {
            let report = |event: StreamEvent| {
                let _ = events.send((id, event));
            };
            match request {
                Ok(request) => stream(request, input, report).await,
                Err(message) => report(StreamEvent::Failed(message)),
            }
        });
    }
}

/// Runs one stream until the server closes it, it fails, or the dictation drops it.
async fn stream(
    request: Request,
    mut input: UnboundedReceiver<StreamInput>,
    report: impl Fn(StreamEvent),
) {
    // Audio keeps queueing in the input channel while the connection is set up, so nothing is lost.
    let socket = match timeout(CONNECT_TIMEOUT, tokio_tungstenite::connect_async(request)).await {
        Ok(Ok((socket, _))) => socket,
        Ok(Err(err)) => return report(StreamEvent::Failed(connect_error(err))),
        Err(_) => {
            eprintln!("Claude voice stream: no connection within {CONNECT_TIMEOUT:?}");
            return report(StreamEvent::Failed(text("claude.timeout")));
        }
    };
    if input.is_closed() {
        // Dropped while connecting: nothing goes out.
        let mut socket = socket;
        let _ = timeout(CLOSE_TIMEOUT, socket.close(None)).await;
        return;
    }
    let (mut sink, mut source) = socket.split();
    if !send(&mut sink, Message::Text(KEEP_ALIVE.to_owned())).await {
        eprintln!("Claude voice stream: the first message could not be sent");
        return report(StreamEvent::Failed(text("claude.connectionLost")));
    }
    report(StreamEvent::Connected);

    let mut keep_alive = interval_at(Instant::now() + KEEP_ALIVE_EVERY, KEEP_ALIVE_EVERY);
    let mut finished = false;
    loop {
        tokio::select! {
            next = next_input(&mut input) => match next {
                Some(StreamInput::Audio(samples)) if !finished => {
                    if !send(&mut sink, Message::Binary(pcm_bytes(&samples))).await {
                        eprintln!("Claude voice stream: audio could not be sent");
                        report(StreamEvent::Failed(text("claude.connectionLost")));
                        break;
                    }
                }
                Some(StreamInput::Audio(_)) => {}
                Some(StreamInput::Finish) => {
                    if !finished {
                        finished = true;
                        let _ = send(&mut sink, Message::Text(CLOSE_STREAM.to_owned())).await;
                        report(StreamEvent::FinishSent);
                    }
                }
                // Dropped by the dictation: close without waiting for a result.
                None => break,
            },
            message = source.next() => match message {
                Some(Ok(Message::Text(raw))) => match parse(&raw) {
                    ServerMessage::Text { text, is_final } => {
                        report(StreamEvent::Text { text, is_final });
                    }
                    ServerMessage::Endpoint => report(StreamEvent::Endpoint),
                    ServerMessage::Error(detail) => {
                        report(StreamEvent::Failed(service_error(&detail)));
                        break;
                    }
                    ServerMessage::Other => {}
                },
                Some(Ok(Message::Close(_))) | None => {
                    if finished {
                        report(StreamEvent::Closed);
                    } else {
                        eprintln!("Claude voice stream closed by the server before CloseStream");
                        report(StreamEvent::Failed(text("claude.connectionLost")));
                    }
                    break;
                }
                Some(Ok(_)) => {}
                Some(Err(err)) => {
                    eprintln!("Claude voice stream failed: {err}");
                    report(StreamEvent::Failed(text("claude.connectionLost")));
                    break;
                }
            },
            _ = keep_alive.tick(), if !finished => {
                let _ = send(&mut sink, Message::Text(KEEP_ALIVE.to_owned())).await;
            },
        }
    }
    let _ = timeout(CLOSE_TIMEOUT, sink.close()).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_itself_as_transcribber_not_as_claude_code() {
        let socket = VoiceSocket {
            token: "token".to_owned(),
            language: "en".to_owned(),
        };
        let request = socket.request().expect("request");
        let headers = request.headers();
        assert_eq!(
            headers[header::USER_AGENT],
            concat!("transcribber/", env!("CARGO_PKG_VERSION"))
        );
        assert!(
            headers.get("x-app").is_none(),
            "no Claude Code client header"
        );
    }

    #[test]
    fn parses_server_messages() {
        assert_eq!(
            parse(r#"{"type": "TranscriptInterim", "data": "Hallo"}"#),
            ServerMessage::Text {
                text: "Hallo".to_owned(),
                is_final: false
            }
        );
        assert_eq!(
            parse(r#"{"type": "TranscriptText", "data": "Hallo Welt."}"#),
            ServerMessage::Text {
                text: "Hallo Welt.".to_owned(),
                is_final: true
            }
        );
        assert_eq!(
            parse(r#"{"type": "TranscriptEndpoint"}"#),
            ServerMessage::Endpoint
        );
        assert_eq!(
            parse(r#"{"type": "TranscriptStreamEnd", "outcome": "ok"}"#),
            ServerMessage::Other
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

    #[tokio::test]
    async fn a_dropped_stream_sends_none_of_its_queued_input() {
        let (dictation, mut input) = tokio::sync::mpsc::unbounded_channel();
        dictation.send(StreamInput::Audio(vec![1])).unwrap();
        dictation.send(StreamInput::Audio(vec![2])).unwrap();
        dictation.send(StreamInput::Finish).unwrap();
        assert_eq!(
            next_input(&mut input).await,
            Some(StreamInput::Audio(vec![1])),
            "queued input goes out while the dictation holds the stream"
        );
        // The dictation drops the stream, for example when its timer ended the wait.
        drop(dictation);
        assert_eq!(
            next_input(&mut input).await,
            None,
            "nothing queued goes out after the drop, neither audio nor CloseStream"
        );
    }

    #[test]
    fn encodes_pcm_little_endian() {
        assert_eq!(pcm_bytes(&[1, -2]), vec![1, 0, 0xFE, 0xFF]);
    }
}
