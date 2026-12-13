//! Microphone capture (cpal/WASAPI) converted to 16 kHz mono PCM16, the format both routes expect.

use std::sync::mpsc as std_mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use tokio::sync::mpsc::UnboundedSender;

use crate::i18n::{text, text_with};

pub const TARGET_RATE: u32 = 16_000;

pub type LevelCallback = Box<dyn FnMut(f32) + Send>;
/// Called when the stream fails while running (device unplugged, driver error).
pub type ErrorCallback = Box<dyn FnMut(String) + Send>;

/// Names of all input devices, in the order Windows reports them.
pub fn input_devices() -> Vec<String> {
    cpal::default_host()
        .input_devices()
        .map(|devices| devices.filter_map(|device| device.name().ok()).collect())
        .unwrap_or_default()
}

/// A running capture. Dropping it (or calling `stop`) ends the stream; the audio channel then closes.
pub struct Capture {
    stop_tx: std_mpsc::Sender<()>,
    _thread: JoinHandle<()>,
}

impl Capture {
    pub fn stop(self) {
        drop(self.stop_tx);
    }

    /// A capture without a device, for tests of the session's state changes.
    #[cfg(test)]
    pub fn idle() -> Self {
        let (stop_tx, _stop_rx) = std_mpsc::channel();
        Self {
            stop_tx,
            _thread: std::thread::spawn(|| {}),
        }
    }
}

/// Starts capturing on its own thread (cpal streams are not `Send`). Returns once the stream runs.
pub fn start(
    device_name: Option<&str>,
    audio_tx: UnboundedSender<Vec<i16>>,
    on_level: LevelCallback,
    on_error: ErrorCallback,
) -> Result<Capture, String> {
    let device_name = device_name.map(str::to_owned);
    let (stop_tx, stop_rx) = std_mpsc::channel::<()>();
    let (ready_tx, ready_rx) = std_mpsc::channel::<Result<(), String>>();
    let thread = std::thread::Builder::new()
        .name("audio-capture".to_owned())
        .spawn(move || {
            let stream = match build_stream(device_name.as_deref(), audio_tx, on_level, on_error) {
                Ok(stream) => stream,
                Err(err) => {
                    let _ = ready_tx.send(Err(err));
                    return;
                }
            };
            if let Err(err) = stream.play() {
                eprintln!("microphone did not start: {err}");
                let _ = ready_tx.send(Err(text("mic.openFailed")));
                return;
            }
            let _ = ready_tx.send(Ok(()));
            // Blocks until the Capture is dropped; dropping the stream closes the audio channel.
            let _ = stop_rx.recv();
            drop(stream);
        })
        .map_err(|err| {
            eprintln!("audio thread did not start: {err}");
            text("error.unexpected")
        })?;

    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(Capture {
            stop_tx,
            _thread: thread,
        }),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(text("mic.noResponse")),
    }
}

fn find_device(name: Option<&str>) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    match name {
        Some(name) => host
            .input_devices()
            .map_err(|err| {
                eprintln!("input devices not readable: {err}");
                text("mic.unreadable")
            })?
            .find(|device| device.name().map(|n| n == name).unwrap_or(false))
            .ok_or_else(|| text_with("mic.notFound", &[("name", name)])),
        None => host
            .default_input_device()
            .ok_or_else(|| text("mic.noDefault")),
    }
}

fn build_stream(
    name: Option<&str>,
    audio_tx: UnboundedSender<Vec<i16>>,
    on_level: LevelCallback,
    mut on_error: ErrorCallback,
) -> Result<cpal::Stream, String> {
    let device = find_device(name)?;
    let config = device.default_input_config().map_err(|err| {
        eprintln!("input format not readable: {err}");
        text("mic.unsupported")
    })?;
    let format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.into();
    let mut pipeline = Pipeline {
        channels: usize::from(stream_config.channels.max(1)),
        resampler: Resampler::new(stream_config.sample_rate.0, TARGET_RATE),
        audio_tx,
        on_level,
        mono: Vec::new(),
    };
    let on_error = move |err: cpal::StreamError| on_error(err.to_string());
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], _: &_| pipeline.push(data.iter().copied()),
            on_error,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            &stream_config,
            move |data: &[i16], _: &_| pipeline.push(data.iter().map(|&s| f32::from(s) / 32_768.0)),
            on_error,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            &stream_config,
            move |data: &[u16], _: &_| {
                pipeline.push(data.iter().map(|&s| (f32::from(s) - 32_768.0) / 32_768.0))
            },
            on_error,
            None,
        ),
        other => {
            eprintln!("unsupported sample format: {other}");
            return Err(text("mic.unsupported"));
        }
    };
    stream.map_err(|err| {
        eprintln!("input stream not opened: {err}");
        text("mic.openFailed")
    })
}

/// Downmix, level metering and resampling inside the audio callback.
struct Pipeline {
    channels: usize,
    resampler: Resampler,
    audio_tx: UnboundedSender<Vec<i16>>,
    on_level: LevelCallback,
    mono: Vec<f32>,
}

impl Pipeline {
    fn push(&mut self, interleaved: impl Iterator<Item = f32>) {
        downmix(interleaved, self.channels, &mut self.mono);
        if self.mono.is_empty() {
            return;
        }
        let energy: f32 = self.mono.iter().map(|s| s * s).sum();
        (self.on_level)((energy / self.mono.len() as f32).sqrt());
        let mut out = Vec::with_capacity(self.mono.len() / 2 + 2);
        self.resampler.process(&self.mono, &mut out);
        if !out.is_empty() {
            // A closed receiver only means the session is ending.
            let _ = self.audio_tx.send(out);
        }
    }
}

fn downmix(interleaved: impl Iterator<Item = f32>, channels: usize, out: &mut Vec<f32>) {
    out.clear();
    let mut sum = 0.0;
    let mut count = 0;
    for sample in interleaved {
        sum += sample;
        count += 1;
        if count == channels {
            out.push(sum / channels as f32);
            sum = 0.0;
            count = 0;
        }
    }
}

/// Streaming resampler. Downsampling averages each output's input window (a cheap anti-alias filter),
/// upsampling picks the nearest earlier sample. Good enough for speech recognition.
pub struct Resampler {
    step: f64,
    pos: f64,
    pending: Vec<f32>,
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        Self {
            step: f64::from(in_rate) / f64::from(out_rate),
            pos: 0.0,
            pending: Vec::new(),
        }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<i16>) {
        self.pending.extend_from_slice(input);
        loop {
            let start = self.pos as usize;
            let end = ((self.pos + self.step) as usize).max(start + 1);
            if end > self.pending.len() {
                break;
            }
            let window = &self.pending[start..end];
            let mean = window.iter().sum::<f32>() / window.len() as f32;
            out.push(to_i16(mean));
            self.pos += self.step;
        }
        let consumed = (self.pos as usize).min(self.pending.len());
        self.pending.drain(..consumed);
        self.pos -= consumed as f64;
    }
}

fn to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16
}

/// The 44-byte header of a 16-bit mono PCM WAV file with `data_len` bytes of samples after it.
pub fn wav_header(sample_rate: u32, data_len: u32) -> Vec<u8> {
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&data_len.saturating_add(36).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    header.extend_from_slice(&1u16.to_le_bytes()); // PCM
    header.extend_from_slice(&1u16.to_le_bytes()); // mono
    header.extend_from_slice(&sample_rate.to_le_bytes());
    header.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    header.extend_from_slice(&2u16.to_le_bytes()); // block align
    header.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    header.extend_from_slice(b"data");
    header.extend_from_slice(&data_len.to_le_bytes());
    header
}

/// Appends samples as 16-bit PCM in the byte order of WAV (little-endian).
pub fn extend_pcm(bytes: &mut Vec<u8>, samples: &[i16]) {
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resample_all(in_rate: u32, input: &[f32], chunk: usize) -> Vec<i16> {
        let mut resampler = Resampler::new(in_rate, TARGET_RATE);
        let mut out = Vec::new();
        for part in input.chunks(chunk) {
            resampler.process(part, &mut out);
        }
        out
    }

    #[test]
    fn downsamples_48k_by_three_across_chunk_borders() {
        let input = vec![0.5f32; 48_000];
        let out = resample_all(48_000, &input, 441);
        assert_eq!(out.len(), 16_000);
        assert!(out.iter().all(|&s| (s - 16_383).abs() <= 1));
    }

    #[test]
    fn downsamples_44k1_to_expected_length() {
        let input = vec![0.0f32; 44_100];
        let out = resample_all(44_100, &input, 480);
        assert!((15_999..=16_000).contains(&out.len()), "got {}", out.len());
    }

    #[test]
    fn passes_16k_through_unchanged() {
        let input: Vec<f32> = (0..1_600).map(|i| (i as f32 / 1_600.0) - 0.5).collect();
        let out = resample_all(16_000, &input, 100);
        assert_eq!(out.len(), 1_600);
        assert_eq!(out[0], to_i16(input[0]));
    }

    #[test]
    fn downmixes_stereo_to_mono() {
        let mut out = Vec::new();
        downmix([1.0, 0.0, 0.5, 0.5].into_iter(), 2, &mut out);
        assert_eq!(out, vec![0.5, 0.5]);
    }

    #[test]
    fn clamps_out_of_range_samples() {
        assert_eq!(to_i16(2.0), i16::MAX);
        assert_eq!(to_i16(-2.0), -i16::MAX);
    }
}
