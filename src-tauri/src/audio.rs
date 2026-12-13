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
/// Where the capture sends the recording's copy of each chunk: an unbounded channel, so sending
/// never waits.
pub type CopyTx = std_mpsc::Sender<Vec<i16>>;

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
/// Each chunk goes to the route on `audio_tx`, and a copy of it on `copy_tx` when the dictation is
/// kept (recordings.rs). Both channels close when the capture ends.
pub fn start(
    device_name: Option<&str>,
    audio_tx: UnboundedSender<Vec<i16>>,
    copy_tx: Option<CopyTx>,
    on_level: LevelCallback,
    on_error: ErrorCallback,
) -> Result<Capture, String> {
    let device_name = device_name.map(str::to_owned);
    let (stop_tx, stop_rx) = std_mpsc::channel::<()>();
    let (ready_tx, ready_rx) = std_mpsc::channel::<Result<(), String>>();
    let thread = std::thread::Builder::new()
        .name("audio-capture".to_owned())
        .spawn(move || {
            let stream = match build_stream(
                device_name.as_deref(),
                audio_tx,
                copy_tx,
                on_level,
                on_error,
            ) {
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
    copy_tx: Option<CopyTx>,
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
        copy_tx,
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
    /// The recording's copy of each chunk, when the dictation is kept. The callback only clones the
    /// chunk and hands it on without waiting; the file is written on the recording's own thread.
    copy_tx: Option<CopyTx>,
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
            let copy = self.copy_tx.as_ref().map(|copy_tx| (copy_tx, out.clone()));
            // A closed receiver only means the session is ending.
            let _ = self.audio_tx.send(out);
            // A closed recording (it failed) is sent nothing more.
            if let Some((copy_tx, copy)) = copy {
                if copy_tx.send(copy).is_err() {
                    self.copy_tx = None;
                }
            }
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

    // Keep recordings (merged spec 2026-12-13, M5, AC-03, AC-05, AC-12): the capture copies each
    // chunk for the recording; the route gets its chunks directly and the same with or without it.

    /// A changing 48 kHz stereo signal: one second, so the resampler produces many chunks.
    fn stereo_second() -> Vec<f32> {
        (0..96_000)
            .map(|i| ((i as f32) * 0.013).sin() * 0.6)
            .collect()
    }

    fn pipeline(audio_tx: UnboundedSender<Vec<i16>>, copy_tx: Option<CopyTx>) -> Pipeline {
        Pipeline {
            channels: 2,
            resampler: Resampler::new(48_000, TARGET_RATE),
            audio_tx,
            copy_tx,
            on_level: Box::new(|_| {}),
            mono: Vec::new(),
        }
    }

    /// Feeds `input` through a pipeline in callback-sized pieces (882 values: a 9 ms callback at
    /// 48 kHz stereo); returns the chunks the route received and those the copy received.
    fn run_pipeline(record: bool, input: &[f32]) -> (Vec<Vec<i16>>, Option<Vec<Vec<i16>>>) {
        let (audio_tx, mut audio_rx) = tokio::sync::mpsc::unbounded_channel();
        let (copy_tx, copy_rx) = std_mpsc::channel();
        let mut pipeline = pipeline(audio_tx, record.then_some(copy_tx));
        for piece in input.chunks(882) {
            pipeline.push(piece.iter().copied());
        }
        drop(pipeline);
        let mut route = Vec::new();
        while let Ok(chunk) = audio_rx.try_recv() {
            route.push(chunk);
        }
        let copy = record.then(|| copy_rx.try_iter().collect());
        (route, copy)
    }

    #[test]
    fn a_kept_dictation_gets_a_copy_of_every_chunk_and_the_route_gets_the_same_chunks() {
        let input = stereo_second();
        let (route_without, copy_without) = run_pipeline(false, &input);
        let (route_with, copy_with) = run_pipeline(true, &input);
        assert!(copy_without.is_none());
        assert!(route_without.len() > 100, "{} chunks", route_without.len());
        assert_eq!(
            route_with, route_without,
            "the route must receive the same chunks in the same order with a recording"
        );
        assert_eq!(
            copy_with.as_ref(),
            Some(&route_with),
            "the copy must hold exactly the chunks the route received, in order"
        );
    }

    /// The capture's copy goes through the recording's thread into the WAV (recordings.rs): the
    /// file holds every sample the capture delivered, also when the route stopped listening early
    /// (a route error), and the route gets the same chunks either way.
    #[test]
    fn the_wav_holds_every_sample_the_capture_delivered_also_after_the_route_ended_early() {
        // Two seconds, so the part before the route's end is a dictation worth keeping by itself.
        let input = stereo_second().repeat(2);
        let (route_without, _) = run_pipeline(false, &input);
        for route_ends_early in [false, true] {
            let dir = std::env::temp_dir().join(format!(
                "transcribber-test-audio-copy-{route_ends_early}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            let (audio_tx, mut audio_rx) = tokio::sync::mpsc::unbounded_channel();
            let (copy_tx, copy_rx) = std_mpsc::channel();
            let folder = dir.clone();
            let (recording, thread) = crate::recordings::spawn(
                move || Ok(folder),
                copy_rx,
                "2026-12-13_10-00-00".to_owned(),
                5,
            )
            .unwrap();
            let mut pipeline = pipeline(audio_tx, Some(copy_tx));
            let pieces: Vec<&[f32]> = input.chunks(882).collect();
            let mut route = Vec::new();
            for (index, piece) in pieces.iter().enumerate() {
                if route_ends_early && index == pieces.len() / 2 {
                    audio_rx.close();
                }
                pipeline.push(piece.iter().copied());
            }
            // The capture ends: both channels close.
            drop(pipeline);
            while let Ok(chunk) = audio_rx.try_recv() {
                route.push(chunk);
            }
            let saving = recording.save_transcript(String::new());
            thread.join().unwrap();
            assert!(tauri::async_runtime::block_on(saving.saved()));
            let wav = std::fs::read(dir.join("2026-12-13_10-00-00.wav"))
                .expect("the WAV of a dictation with a second of audio must exist");
            let data = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
            let samples: Vec<i16> = wav[44..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| i16::from_le_bytes(*pair))
                .collect();
            assert_eq!(
                samples,
                route_without.concat(),
                "the WAV must hold every sample the capture delivered, in order (route ended early: {route_ends_early})"
            );
            assert_eq!(data, samples.len() * 2);
            if route_ends_early {
                assert!(route.len() < route_without.len());
                assert_eq!(route[..], route_without[..route.len()]);
            } else {
                assert_eq!(route, route_without);
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A recording that has failed (its thread is gone) is sent nothing more, and the route goes on.
    #[test]
    fn a_failed_recording_is_sent_nothing_more_and_the_route_goes_on() {
        let input = stereo_second();
        let (route_without, _) = run_pipeline(false, &input);
        let (audio_tx, mut audio_rx) = tokio::sync::mpsc::unbounded_channel();
        let (copy_tx, copy_rx) = std_mpsc::channel();
        drop(copy_rx);
        let mut pipeline = pipeline(audio_tx, Some(copy_tx));
        for piece in input.chunks(882) {
            pipeline.push(piece.iter().copied());
        }
        assert!(
            pipeline.copy_tx.is_none(),
            "the copy must stop once nobody takes it"
        );
        drop(pipeline);
        let mut route = Vec::new();
        while let Ok(chunk) = audio_rx.try_recv() {
            route.push(chunk);
        }
        assert_eq!(route, route_without);
    }

    /// AC-12 measurement, run explicitly in release:
    /// cargo test --release --manifest-path src-tauri/Cargo.toml measure_the_cost_of_the_copy -- --ignored --nocapture
    /// Times `Pipeline::push` per 10 ms callback (48 kHz stereo f32, 960 values) without and with the
    /// copy, alternating, while other threads drain both channels as the route and the writer do.
    #[test]
    #[ignore = "a measurement, run explicitly in release"]
    fn measure_the_cost_of_the_copy() {
        const CALLBACKS: usize = 20_000;
        let input: Vec<f32> = (0..960).map(|i| ((i as f32) * 0.013).sin() * 0.6).collect();
        let mut timings: [Vec<u128>; 2] = [Vec::new(), Vec::new()];
        let (route_tx, mut route_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<i16>>();
        let (copy_tx, copy_rx) = std_mpsc::channel::<Vec<i16>>();
        let route = std::thread::spawn(move || while route_rx.blocking_recv().is_some() {});
        let writer = std::thread::spawn(move || for _ in copy_rx {});
        let mut without = pipeline(route_tx.clone(), None);
        let mut with = pipeline(route_tx, Some(copy_tx));
        for round in 0..CALLBACKS * 2 {
            let (pipeline, slot) = if round % 2 == 0 {
                (&mut without, 0)
            } else {
                (&mut with, 1)
            };
            let start = std::time::Instant::now();
            pipeline.push(input.iter().copied());
            timings[slot].push(start.elapsed().as_nanos());
            // Callbacks come every 10 ms; a short pause lets the receivers run between them.
            if round % 64 == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        drop((without, with));
        route.join().unwrap();
        writer.join().unwrap();
        let stats = |times: &mut Vec<u128>| {
            times.sort_unstable();
            let mean = times.iter().sum::<u128>() as f64 / times.len() as f64;
            let at = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
            (mean, at(0.5), at(0.99), at(0.999), *times.last().unwrap())
        };
        let [mut a, mut b] = timings;
        let (mean_a, p50_a, p99_a, p999_a, max_a) = stats(&mut a);
        let (mean_b, p50_b, p99_b, p999_b, max_b) = stats(&mut b);
        println!("callbacks per variant: {CALLBACKS}, 960 values (10 ms of 48 kHz stereo) each");
        println!("without copy: mean {mean_a:.0} ns, p50 {p50_a} ns, p99 {p99_a} ns, p99.9 {p999_a} ns, max {max_a} ns");
        println!("with copy:    mean {mean_b:.0} ns, p50 {p50_b} ns, p99 {p99_b} ns, p99.9 {p999_b} ns, max {max_b} ns");
        println!(
            "added by the copy: mean {:.0} ns, p50 {} ns, p99 {} ns per callback (budget: 10 ms = 10000000 ns)",
            mean_b - mean_a,
            p50_b as i128 - p50_a as i128,
            p99_b as i128 - p99_a as i128
        );
    }
}
