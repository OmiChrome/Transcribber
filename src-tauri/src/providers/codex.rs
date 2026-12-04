//! Codex route: the ChatGPT transcription endpoint Codex uses, one HTTP request per utterance.
//! It has no streaming, so audio is cut at speech pauses and each sentence is transcribed as soon as
//! it ends; results are delivered in speaking order. See docs/research/2026-12-03-transcription-endpoints.md.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use reqwest::multipart::{Form, Part};
use reqwest::StatusCode;
use serde::Deserialize;
use tauri::async_runtime::JoinHandle;
use tokio::sync::mpsc::{self, UnboundedSender};

use super::{AudioRx, Event, EventTx};
use crate::audio::TARGET_RATE;
use crate::auth::{self, CodexAuth};
use crate::i18n::{text, text_with};

const ENDPOINT: &str = "https://chatgpt.com/backend-api/transcribe";
const USER_AGENT: &str = "codex_cli_rs/0.1 (Windows)";

/// 20 ms analysis frames.
const FRAME: usize = (TARGET_RATE as usize) / 50;
const FRAME_MS: u32 = 20;
/// Frame RMS below this (about -44 dBFS) never counts as speech.
const MIN_THRESHOLD: f32 = 200.0;
/// A segment needs at least this much speech, otherwise it is dropped (avoids hallucinated text).
const MIN_SPEECH_MS: u32 = 250;
/// Silence that ends a sentence.
const PAUSE_MS: u32 = 700;
/// Hard cut for people who never pause.
const MAX_SEGMENT_MS: u32 = 25_000;
/// Audio kept before the first speech frame, so the first syllable is not clipped.
const PRE_ROLL_MS: u32 = 300;
/// The first frames (200 ms) only measure the room noise.
const CALIBRATION_FRAMES: u32 = 10;
/// Upper bound for the measured noise floor, in case the user was already speaking.
const MAX_CALIBRATED_FLOOR: f32 = 600.0;

/// Energy-based sentence segmenter with an adaptive noise floor.
pub struct Segmenter {
    buffer: Vec<i16>,
    frame: Vec<i16>,
    speech_ms: u32,
    silence_ms: u32,
    noise_floor: f32,
    calibration_frames: u32,
    calibration_sum: f32,
}

impl Default for Segmenter {
    fn default() -> Self {
        Self {
            buffer: Vec::new(),
            frame: Vec::with_capacity(FRAME),
            speech_ms: 0,
            silence_ms: 0,
            noise_floor: 100.0,
            calibration_frames: 0,
            calibration_sum: 0.0,
        }
    }
}

impl Segmenter {
    /// Feeds samples; returns every segment that ended inside them.
    pub fn push(&mut self, samples: &[i16]) -> Vec<Vec<i16>> {
        let mut segments = Vec::new();
        for &sample in samples {
            self.frame.push(sample);
            if self.frame.len() == FRAME {
                if let Some(segment) = self.end_frame() {
                    segments.push(segment);
                }
            }
        }
        segments
    }

    /// Flushes the rest at the end of the recording.
    pub fn finish(&mut self) -> Option<Vec<i16>> {
        self.buffer.append(&mut self.frame);
        self.take()
    }

    fn end_frame(&mut self) -> Option<Vec<i16>> {
        let energy: f64 = self
            .frame
            .iter()
            .map(|&s| f64::from(s) * f64::from(s))
            .sum();
        let rms = (energy / self.frame.len() as f64).sqrt() as f32;
        let calibrating = self.calibration_frames < CALIBRATION_FRAMES;
        if calibrating {
            self.calibration_frames += 1;
            self.calibration_sum += rms;
            if self.calibration_frames == CALIBRATION_FRAMES {
                let measured = self.calibration_sum / CALIBRATION_FRAMES as f32;
                self.noise_floor = measured.min(MAX_CALIBRATED_FLOOR);
            }
        }
        let is_speech = !calibrating && rms > (self.noise_floor * 3.0).max(MIN_THRESHOLD);
        self.buffer.append(&mut self.frame);
        if is_speech {
            self.speech_ms += FRAME_MS;
            self.silence_ms = 0;
        } else {
            if !calibrating {
                // Follows the room quickly when it gets quieter, slowly when it gets louder.
                let rate = if rms < self.noise_floor { 0.1 } else { 0.01 };
                self.noise_floor += (rms - self.noise_floor) * rate;
            }
            self.silence_ms += FRAME_MS;
        }

        if self.speech_ms == 0 {
            // Only silence so far: keep just the pre-roll.
            let keep = (PRE_ROLL_MS * TARGET_RATE / 1_000) as usize;
            if self.buffer.len() > 2 * keep {
                let excess = self.buffer.len() - keep;
                self.buffer.drain(..excess);
            }
            return None;
        }
        let length_ms = (self.buffer.len() as u64 * 1_000 / u64::from(TARGET_RATE)) as u32;
        let sentence_ended = self.speech_ms >= MIN_SPEECH_MS && self.silence_ms >= PAUSE_MS;
        if sentence_ended || length_ms >= MAX_SEGMENT_MS {
            return self.take();
        }
        None
    }

    fn take(&mut self) -> Option<Vec<i16>> {
        let speech_ms = self.speech_ms;
        self.speech_ms = 0;
        self.silence_ms = 0;
        let segment = std::mem::take(&mut self.buffer);
        (speech_ms >= MIN_SPEECH_MS).then_some(segment)
    }
}

/// 16-bit mono PCM WAV file in memory.
pub fn wav_bytes(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + samples.len() * 2);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_default()
    })
}

#[derive(Deserialize)]
struct TranscribeResponse {
    text: String,
}

async fn transcribe(auth: Arc<CodexAuth>, samples: Vec<i16>) -> Result<String, String> {
    let file = Part::bytes(wav_bytes(&samples, TARGET_RATE))
        .file_name("audio.wav")
        .mime_str("audio/wav")
        .map_err(|err| {
            eprintln!("Codex upload not built: {err}");
            text("error.unexpected")
        })?;
    let mut request = client()
        .post(ENDPOINT)
        .bearer_auth(&auth.access_token)
        .header("originator", "codex_cli_rs")
        .multipart(Form::new().part("file", file));
    if let Some(account_id) = &auth.account_id {
        request = request.header("chatgpt-account-id", account_id);
    }
    let response = request.send().await.map_err(|err| {
        eprintln!("Codex not reachable: {err}");
        text("codex.unreachable")
    })?;
    match response.status() {
        status if status.is_success() => {}
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            return Err(text("auth.codex.rejected"))
        }
        status => {
            return Err(text_with(
                "codex.httpError",
                &[("status", &status.as_u16().to_string())],
            ))
        }
    }
    let body: TranscribeResponse = response.json().await.map_err(|err| {
        eprintln!("unexpected Codex response: {err}");
        text("codex.badResponse")
    })?;
    Ok(body.text)
}

type Job = JoinHandle<Result<String, String>>;

fn submit(jobs: &UnboundedSender<Job>, auth: &Arc<CodexAuth>, segment: Vec<i16>) {
    let _ = jobs.send(tauri::async_runtime::spawn(transcribe(
        Arc::clone(auth),
        segment,
    )));
}

pub async fn run(mut audio: AudioRx, events: EventTx) {
    let auth = match auth::codex_auth() {
        Ok(auth) => Arc::new(auth),
        Err(message) => {
            let _ = events.send(Event::Error(message));
            return;
        }
    };

    // Requests run in parallel; this task hands their results on strictly in speaking order.
    let (jobs_tx, mut jobs_rx) = mpsc::unbounded_channel::<Job>();
    let ordered_events = events.clone();
    let deliver = tauri::async_runtime::spawn(async move {
        while let Some(job) = jobs_rx.recv().await {
            let event = match job.await {
                Ok(Ok(text)) => Event::Final(text),
                Ok(Err(message)) => Event::Error(message),
                Err(err) => {
                    eprintln!("Codex request task failed: {err}");
                    Event::Error(text("error.unexpected"))
                }
            };
            let _ = ordered_events.send(event);
        }
    });

    let mut segmenter = Segmenter::default();
    while let Some(chunk) = audio.recv().await {
        for segment in segmenter.push(&chunk) {
            submit(&jobs_tx, &auth, segment);
        }
    }
    if let Some(segment) = segmenter.finish() {
        submit(&jobs_tx, &auth, segment);
    }
    drop(jobs_tx);
    let _ = deliver.await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(ms: u32, amplitude: i16) -> Vec<i16> {
        (0..(ms * 16))
            .map(|i| {
                if (i / 8) % 2 == 0 {
                    amplitude
                } else {
                    -amplitude
                }
            })
            .collect()
    }

    fn tone(ms: u32) -> Vec<i16> {
        square(ms, 3_000)
    }

    #[test]
    fn steady_room_noise_is_not_speech() {
        let mut segmenter = Segmenter::default();
        let mut audio = square(1_000, 500);
        audio.extend(tone(1_000));
        audio.extend(square(1_000, 500));
        let segments = segmenter.push(&audio);
        assert_eq!(
            segments.len(),
            1,
            "speech between noise must give exactly one segment"
        );
        let mut noise_only = Segmenter::default();
        assert!(noise_only.push(&square(5_000, 500)).is_empty());
        assert!(noise_only.finish().is_none());
    }

    fn silence(ms: u32) -> Vec<i16> {
        vec![0; (ms * 16) as usize]
    }

    #[test]
    fn silence_produces_no_segment() {
        let mut segmenter = Segmenter::default();
        assert!(segmenter.push(&silence(5_000)).is_empty());
        assert!(segmenter.finish().is_none());
    }

    #[test]
    fn pause_after_speech_ends_a_segment() {
        let mut segmenter = Segmenter::default();
        let mut audio = silence(2_000);
        audio.extend(tone(1_000));
        audio.extend(silence(1_000));
        let segments = segmenter.push(&audio);
        assert_eq!(segments.len(), 1);
        // leading silence trimmed to at most twice the pre-roll
        let max_len = (600 + 1_000 + PAUSE_MS) as usize * 16;
        assert!(
            segments[0].len() <= max_len,
            "segment too long: {}",
            segments[0].len()
        );
        assert!(segmenter.finish().is_none());
    }

    #[test]
    fn two_sentences_give_two_segments() {
        let mut segmenter = Segmenter::default();
        let mut audio = tone(800);
        audio.extend(silence(900));
        audio.extend(tone(800));
        let mut segments = segmenter.push(&audio);
        segments.extend(segmenter.finish());
        assert_eq!(segments.len(), 2);
    }

    #[test]
    fn continuous_speech_is_cut_at_the_maximum() {
        let mut segmenter = Segmenter::default();
        let segments = segmenter.push(&tone(30_000));
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].len(), (MAX_SEGMENT_MS * 16) as usize);
        assert!(segmenter.finish().is_some());
    }

    #[test]
    fn short_click_is_dropped() {
        let mut segmenter = Segmenter::default();
        let mut audio = tone(100);
        audio.extend(silence(1_000));
        assert!(segmenter.push(&audio).is_empty());
        assert!(segmenter.finish().is_none());
    }

    #[test]
    fn wav_header_is_valid() {
        let wav = wav_bytes(&[1, 2, 3], 16_000);
        assert_eq!(wav.len(), 44 + 6);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 6);
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 6);
    }
}
