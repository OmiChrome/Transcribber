//! Kept dictations, when the "keep recordings" setting is on: the audio of each dictation as a
//! 16 kHz mono PCM16 WAV (the same samples the route gets) and its recognised text, one pair of
//! files per dictation in the recordings folder. Only the newest KEEP dictations stay; older ones
//! are deleted. Each dictation is recorded on its own thread, so neither the route nor the start of
//! a dictation, its typing, Enter or copy waits for the disk. A file error is logged; the end of
//! the dictation then waits at most SAVED_WAIT for the result and reports a recording not saved.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc as std_mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tokio::sync::{mpsc, oneshot};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

use crate::audio::{self, TARGET_RATE};
use crate::i18n;
use crate::providers::AudioRx;

/// Dictations kept in the folder, the current one included; the files of older ones are deleted.
pub const KEEP: usize = 20;
/// The folder, under the app's local data directory.
const FOLDER: &str = "recordings";
/// Samples between two updates of the WAV header (10 s of audio), so a crash leaves a file that
/// plays up to the last update.
const PATCH_EVERY: u64 = 10 * TARGET_RATE as u64;
/// A dictation with no recognised text and less audio than this (half a second) leaves no file, so
/// it takes no place among the KEEP.
const MIN_SAMPLES: u64 = TARGET_RATE as u64 / 2;
/// How long the end of a dictation waits to learn whether its recording was saved.
const SAVED_WAIT: Duration = Duration::from_secs(2);
/// The highest collision number tried for one second (name-2, name-3, …).
const MAX_SUFFIX: u32 = 999;
/// The shape of the time in a file name: 0 stands for an ASCII digit, every other character for
/// itself (YYYY-MM-DD_HH-MM-SS).
const TIME_SHAPE: &str = "0000-00-00_00-00-00";

/// Where the kept dictations go; nothing is created.
fn folder_path(app: &AppHandle) -> io::Result<PathBuf> {
    let dir = app.path().app_local_data_dir().map_err(io::Error::other)?;
    Ok(dir.join(FOLDER))
}

/// Opens the folder in Explorer, creating it first. Does not wait for Explorer; a thread of its own
/// does, so the finished process is cleaned up.
pub fn open_folder(app: &AppHandle) -> Result<(), String> {
    let started = folder_path(app).and_then(|dir| {
        fs::create_dir_all(&dir)?;
        std::process::Command::new("explorer.exe").arg(dir).spawn()
    });
    match started {
        Ok(mut explorer) => {
            // Explorer's exit code says nothing about whether the folder opened.
            let waiter = std::thread::Builder::new()
                .name("explorer-wait".to_owned())
                .spawn(move || {
                    let _ = explorer.wait();
                });
            if let Err(err) = waiter {
                eprintln!("Explorer not waited for: {err}");
            }
            Ok(())
        }
        Err(err) => {
            eprintln!("recordings folder not opened: {err}");
            Err(i18n::text("recordings.openFailed"))
        }
    }
}

/// Starts keeping a dictation that started at `base` (see `local_stem`): returns the audio for the route,
/// unchanged, and the recording that takes the recognised text at the end. The folder and the files
/// are made on the recording's own thread.
pub fn keep(app: &AppHandle, audio: AudioRx, base: String) -> (AudioRx, Recording) {
    let app = app.clone();
    match spawn(move || folder_path(&app), base) {
        Ok((samples, recording, _thread)) => (tee(audio, samples), recording),
        Err(err) => {
            eprintln!("dictation not recorded: {err}");
            (audio, Recording::failed())
        }
    }
}

/// A kept dictation, seen from its end: takes the recognised text and tells whether everything was
/// saved.
pub struct Recording {
    text: std_mpsc::Sender<String>,
    saved: oneshot::Receiver<bool>,
}

impl Recording {
    /// A recording whose thread never started.
    fn failed() -> Self {
        let (text, _) = std_mpsc::channel();
        let (_, saved) = oneshot::channel();
        Self { text, saved }
    }

    /// Hands over the whole recognised text (empty if there is none), without waiting for the disk.
    pub fn save_transcript(self, text: String) -> Saving {
        // A recording that has already failed no longer takes it; `saved` says so.
        let _ = self.text.send(text);
        Saving(self.saved)
    }
}

/// A recording whose text has been handed over.
pub struct Saving(oneshot::Receiver<bool>);

impl Saving {
    /// Whether the recording was saved. Waits at most SAVED_WAIT, so a slow disk does not hold up the
    /// end of the dictation; a recording still being written then counts as saved.
    pub async fn saved(self) -> bool {
        match tokio::time::timeout(SAVED_WAIT, self.0).await {
            Ok(Ok(saved)) => saved,
            // The thread ended without a result: it never ran.
            Ok(Err(_)) => false,
            Err(_) => {
                eprintln!("recording still being written at the end of the dictation");
                true
            }
        }
    }
}

/// Starts the thread of one kept dictation (see `record`). Returns the channel for its samples, the
/// recording for its text, and the thread, which ends once the text has been handled.
fn spawn(
    folder: impl FnOnce() -> io::Result<PathBuf> + Send + 'static,
    base: String,
) -> io::Result<(std_mpsc::Sender<Vec<i16>>, Recording, JoinHandle<()>)> {
    let (samples_tx, samples_rx) = std_mpsc::channel();
    let (text_tx, text_rx) = std_mpsc::channel();
    let (saved_tx, saved_rx) = oneshot::channel();
    let thread = std::thread::Builder::new()
        .name("recording".to_owned())
        .spawn(move || {
            let saved = match folder() {
                Ok(dir) => record(&dir, &base, samples_rx, &text_rx),
                Err(err) => {
                    eprintln!("recordings folder unknown: {err}");
                    false
                }
            };
            let _ = saved_tx.send(saved);
        })?;
    let recording = Recording {
        text: text_tx,
        saved: saved_rx,
    };
    Ok((samples_tx, recording, thread))
}

/// The life of one kept dictation: creates the folder if needed and the WAV under the first free
/// name for `base`, writes the samples until the audio ends and completes the file, then waits for
/// the recognised text and writes it next to the audio. A dictation without text and with less
/// than MIN_SAMPLES of audio leaves no file. Then deletes the dictations beyond the newest KEEP,
/// never this one. Returns whether everything there was to keep was saved.
fn record(
    dir: &Path,
    base: &str,
    samples: std_mpsc::Receiver<Vec<i16>>,
    text: &std_mpsc::Receiver<String>,
) -> bool {
    let created = fs::create_dir_all(dir).and_then(|()| create(dir, base));
    let (stem, file) = match created {
        Ok(created) => created,
        Err(err) => {
            eprintln!("dictation not recorded: {err}");
            return false;
        }
    };
    let written = write_wav(BufWriter::new(file), samples);
    if let Err(err) = &written {
        eprintln!("recording {stem}.wav incomplete: {err}");
    }
    let mut saved = written.is_ok();
    // Empty when nothing was recognised, also when the dictation ended without handing it over.
    let text = text.recv().unwrap_or_default();
    if !text.is_empty() {
        if let Err(err) = fs::write(path(dir, &stem, "txt"), &text) {
            eprintln!("transcript {stem}.txt not saved: {err}");
            saved = false;
        }
    } else if written.as_ref().is_ok_and(|&count| count < MIN_SAMPLES) {
        // Nothing said and nothing recognised: no dictation to keep.
        if let Err(err) = fs::remove_file(path(dir, &stem, "wav")) {
            eprintln!("empty recording {stem}.wav not deleted: {err}");
        }
    }
    prune(dir, KEEP, &stem);
    saved
}

/// Takes the first free name for a dictation that started at `base` (base, base-2, base-3, …) by
/// creating its WAV file; a name that already has a transcript counts as taken.
fn create(dir: &Path, base: &str) -> io::Result<(String, File)> {
    for number in 1..=MAX_SUFFIX {
        let stem = if number == 1 {
            base.to_owned()
        } else {
            format!("{base}-{number}")
        };
        if path(dir, &stem, "txt").exists() {
            continue;
        }
        let created = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path(dir, &stem, "wav"));
        match created {
            Ok(file) => return Ok((stem, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("no free name for {base}"),
    ))
}

fn path(dir: &Path, stem: &str, extension: &str) -> PathBuf {
    dir.join(format!("{stem}.{extension}"))
}

/// Hands every chunk of `input` on, unchanged and in order: to the returned receiver (the route)
/// and a copy to `wav`. Neither waits for the other: a route that has stopped listening still gets
/// the rest recorded, and a writer that failed is sent nothing more. When the input closes, both
/// outputs close.
pub fn tee(mut input: AudioRx, wav: std_mpsc::Sender<Vec<i16>>) -> AudioRx {
    let (route_tx, route_rx) = mpsc::unbounded_channel();
    // On the app's runtime: this is called from the thread that starts a dictation, outside any.
    tauri::async_runtime::spawn(async move {
        let mut wav = Some(wav);
        while let Some(chunk) = input.recv().await {
            let copy = wav.as_ref().map(|_| chunk.clone());
            // A closed route only means it ended early (an error); the recording goes on.
            let _ = route_tx.send(chunk);
            if let (Some(writer), Some(copy)) = (&wav, copy) {
                if writer.send(copy).is_err() {
                    wav = None;
                }
            }
        }
    });
    route_rx
}

/// Writes the samples that arrive until the channel closes, then completes the header. Returns
/// the number of samples written. The channel is dropped on an error, so no more are sent.
fn write_wav<W: Write + Seek>(out: W, samples: std_mpsc::Receiver<Vec<i16>>) -> io::Result<u64> {
    let mut wav = WavWriter::new(out)?;
    for chunk in samples {
        wav.append(&chunk)?;
    }
    let count = wav.samples;
    wav.finish()?;
    Ok(count)
}

/// A WAV file written while the samples come: the header first, with the sizes updated every
/// PATCH_EVERY samples and at the end.
struct WavWriter<W: Write + Seek> {
    out: W,
    samples: u64,
    since_patch: u64,
    bytes: Vec<u8>,
}

impl<W: Write + Seek> WavWriter<W> {
    fn new(mut out: W) -> io::Result<Self> {
        out.write_all(&audio::wav_header(TARGET_RATE, 0))?;
        Ok(Self {
            out,
            samples: 0,
            since_patch: 0,
            bytes: Vec::new(),
        })
    }

    fn append(&mut self, samples: &[i16]) -> io::Result<()> {
        self.bytes.clear();
        audio::extend_pcm(&mut self.bytes, samples);
        self.out.write_all(&self.bytes)?;
        self.samples += samples.len() as u64;
        self.since_patch += samples.len() as u64;
        if self.since_patch >= PATCH_EVERY {
            self.patch()?;
        }
        Ok(())
    }

    /// Writes the sizes so far into the header; the samples before it are written out first.
    fn patch(&mut self) -> io::Result<()> {
        let data_len = u32::try_from(self.samples * 2).unwrap_or(u32::MAX);
        self.out.seek(SeekFrom::Start(0))?;
        self.out
            .write_all(&audio::wav_header(TARGET_RATE, data_len))?;
        self.out.seek(SeekFrom::End(0))?;
        self.out.flush()?;
        self.since_patch = 0;
        Ok(())
    }

    fn finish(mut self) -> io::Result<W> {
        self.patch()?;
        Ok(self.out)
    }
}

/// The name for a dictation that starts now: the local time.
pub fn local_stem() -> String {
    let mut time = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: GetLocalTime only writes the struct it is given, which lives for the call.
    unsafe { GetLocalTime(&mut time) };
    stem_at(&time)
}

/// YYYY-MM-DD_HH-MM-SS: sorts like the time it names, and is valid in a Windows file name.
fn stem_at(time: &SYSTEMTIME) -> String {
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
    )
}

/// The stem of a file this module writes (the time, an optional -N, then .wav or .txt), or None
/// for any other name.
fn stem_of(name: &str) -> Option<&str> {
    let stem = name
        .strip_suffix(".wav")
        .or_else(|| name.strip_suffix(".txt"))?;
    let time = stem.get(..TIME_SHAPE.len())?;
    let suffix = &stem[TIME_SHAPE.len()..];
    let time_fits = time.bytes().zip(TIME_SHAPE.bytes()).all(|(byte, shape)| {
        if shape == b'0' {
            byte.is_ascii_digit()
        } else {
            byte == shape
        }
    });
    let suffix_fits = suffix.is_empty()
        || suffix
            .strip_prefix('-')
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()));
    (time_fits && suffix_fits).then_some(stem)
}

/// Sorts stems by time, then by collision number: none counts as 1, so name-2 follows name and
/// name-10 follows name-9. The stem itself breaks a tie (name-2 and name-02).
fn order(stem: &str) -> (&str, u64, &str) {
    let (time, suffix) = stem.split_at(TIME_SHAPE.len());
    let number = suffix
        .strip_prefix('-')
        .map_or(1, |number| number.parse().unwrap_or(u64::MAX));
    (time, number, stem)
}

/// The files to delete so that only the newest `keep` dictations stay. The dictation `current` is
/// always kept, as one of them, even if its name sorts older (the clock was set back). Only names
/// this module writes count (see `stem_of`); no other file is ever returned.
fn stale_files<'a>(names: &[&'a str], keep: usize, current: &str) -> Vec<&'a str> {
    let mut stems: Vec<&str> = names.iter().filter_map(|name| stem_of(name)).collect();
    stems.sort_by(|a, b| order(b).cmp(&order(a)));
    stems.dedup();
    let mut kept: HashSet<&str> = HashSet::new();
    if stems.contains(&current) {
        kept.insert(current);
    }
    for stem in stems {
        if kept.len() >= keep {
            break;
        }
        kept.insert(stem);
    }
    names
        .iter()
        .copied()
        .filter(|name| stem_of(name).is_some_and(|stem| !kept.contains(stem)))
        .collect()
}

/// Deletes the files of every dictation in `dir` but the newest `keep`, with `current` always among
/// them. A file that is already gone is fine.
fn prune(dir: &Path, keep: usize, current: &str) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            eprintln!("recordings folder not read: {err}");
            return;
        }
    };
    let names: Vec<String> = entries
        // A read error ends the listing: on Windows a failing ReadDir can keep returning errors.
        .map_while(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    for name in stale_files(&names, keep, current) {
        match fs::remove_file(dir.join(name)) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => eprintln!("old recording {name} not deleted: {err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Instant;

    use crate::i18n::Language;

    const BASE: &str = "2026-12-13_10-00-00";

    /// A fresh, empty folder for one test.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "transcribber-test-recordings-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The RIFF size, the data size and the samples of a 16 kHz mono PCM16 WAV.
    fn read_wav(bytes: &[u8]) -> (u32, u32, Vec<i16>) {
        assert!(bytes.len() >= 44, "no header: {} bytes", bytes.len());
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(
            u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
            TARGET_RATE
        );
        assert_eq!(&bytes[36..40], b"data");
        let riff = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let data = u32::from_le_bytes(bytes[40..44].try_into().unwrap());
        let (pairs, _) = bytes[44..].as_chunks::<2>();
        let samples = pairs.iter().map(|&pair| i16::from_le_bytes(pair)).collect();
        (riff, data, samples)
    }

    /// Chunks of distinct samples, so a lost, doubled or swapped chunk shows.
    fn chunks(count: usize, len: usize) -> Vec<Vec<i16>> {
        (0..count)
            .map(|chunk| {
                (0..len)
                    .map(|i| ((chunk * len + i) % 30_000) as i16 - 15_000)
                    .collect()
            })
            .collect()
    }

    /// The WAV and the transcript of each stem.
    fn files_of(stems: &[String]) -> Vec<String> {
        stems
            .iter()
            .flat_map(|stem| [format!("{stem}.wav"), format!("{stem}.txt")])
            .collect()
    }

    fn as_strs(names: &[String]) -> Vec<&str> {
        names.iter().map(String::as_str).collect()
    }

    fn sorted(mut names: Vec<&str>) -> Vec<&str> {
        names.sort_unstable();
        names
    }

    /// Stems one second apart within one minute.
    fn seconds(from: u32, count: u32) -> Vec<String> {
        (from..from + count)
            .map(|second| format!("2026-12-13_10-00-{second:02}"))
            .collect()
    }

    /// The files in a folder, sorted.
    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        names.sort_unstable();
        names
    }

    /// Runs one whole kept dictation that started at BASE: the audio, then the text (None: the
    /// dictation ended without handing it over).
    fn run_record(dir: &Path, audio: &[Vec<i16>], text: Option<&str>) -> bool {
        let (samples_tx, samples_rx) = std_mpsc::channel();
        for chunk in audio {
            samples_tx.send(chunk.clone()).unwrap();
        }
        drop(samples_tx);
        let (text_tx, text_rx) = std_mpsc::channel();
        if let Some(text) = text {
            text_tx.send(text.to_owned()).unwrap();
        }
        drop(text_tx);
        record(dir, BASE, samples_rx, &text_rx)
    }

    fn wav_name() -> String {
        format!("{BASE}.wav")
    }

    fn txt_name() -> String {
        format!("{BASE}.txt")
    }

    #[test]
    fn a_dictation_is_named_after_its_local_start_time() {
        let time = SYSTEMTIME {
            wYear: 2026,
            wMonth: 3,
            wDayOfWeek: 6,
            wDay: 7,
            wHour: 9,
            wMinute: 5,
            wSecond: 4,
            wMilliseconds: 999,
        };
        assert_eq!(stem_at(&time), "2026-03-07_09-05-04");
        let now = local_stem();
        assert_eq!(
            stem_of(&format!("{now}.wav")),
            Some(now.as_str()),
            "pruning must know the name of a new dictation"
        );
    }

    #[test]
    fn the_wav_names_its_sizes_and_holds_the_samples_unchanged() {
        let input = chunks(5, 160);
        let mut wav = WavWriter::new(Cursor::new(Vec::new())).unwrap();
        for chunk in &input {
            wav.append(chunk).unwrap();
        }
        let bytes = wav.finish().unwrap().into_inner();
        let (riff, data, samples) = read_wav(&bytes);
        assert_eq!(data, 5 * 160 * 2);
        assert_eq!(riff, 36 + data);
        assert_eq!(bytes.len(), 44 + data as usize);
        assert_eq!(samples, input.concat());
    }

    #[test]
    fn the_header_is_updated_every_ten_seconds_of_audio() {
        let chunk = vec![7_i16; 160];
        let per_update = (PATCH_EVERY / 160) as usize;
        let mut wav = WavWriter::new(Cursor::new(Vec::new())).unwrap();
        for _ in 0..per_update - 1 {
            wav.append(&chunk).unwrap();
        }
        let (_, data, _) = read_wav(wav.out.get_ref());
        assert_eq!(data, 0, "updated before ten seconds of audio");
        wav.append(&chunk).unwrap();
        let (riff, data, samples) = read_wav(wav.out.get_ref());
        assert_eq!(u64::from(data), PATCH_EVERY * 2);
        assert_eq!(riff, 36 + data);
        assert_eq!(samples.len() as u64, PATCH_EVERY);
    }

    /// The app dies after the update without completing the file: what is on disk still plays up
    /// to the update.
    #[test]
    fn a_crash_after_an_update_leaves_a_playable_file() {
        let dir = temp_dir("crash");
        let path = dir.join("crash.wav");
        let chunk = vec![7_i16; 160];
        let per_update = (PATCH_EVERY / 160) as usize;
        let mut wav = WavWriter::new(BufWriter::new(File::create(&path).unwrap())).unwrap();
        for _ in 0..per_update + 3 {
            wav.append(&chunk).unwrap();
        }
        let on_disk = fs::read(&path).unwrap();
        let (riff, data, samples) = read_wav(&on_disk);
        assert_eq!(u64::from(data), PATCH_EVERY * 2);
        assert_eq!(riff, 36 + data);
        assert!(
            samples.len() as u64 >= PATCH_EVERY,
            "the samples the header names are not on disk: {}",
            samples.len()
        );
        drop(wav);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_dictation_in_the_same_second_gets_the_next_free_number() {
        let dir = temp_dir("collision");
        let (first, _) = create(&dir, BASE).unwrap();
        let (second, _) = create(&dir, BASE).unwrap();
        // A transcript whose audio is gone still holds its name.
        fs::write(dir.join(format!("{BASE}-3.txt")), "older").unwrap();
        let (third, _) = create(&dir, BASE).unwrap();
        assert_eq!(first, BASE);
        assert_eq!(second, format!("{BASE}-2"));
        assert_eq!(third, format!("{BASE}-4"));
        assert!(path(&dir, &third, "wav").exists());
        assert_eq!(
            fs::read_to_string(dir.join(format!("{BASE}-3.txt"))).unwrap(),
            "older",
            "an existing file must not be overwritten"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Called outside any runtime, as the thread that starts a dictation does.
    #[test]
    fn the_route_gets_every_chunk_unchanged_and_the_wav_holds_exactly_those_samples() {
        let dir = temp_dir("tee");
        let folder = dir.clone();
        let (wav, recording, thread) = spawn(move || Ok(folder), BASE.to_owned()).unwrap();
        let (audio_tx, audio_rx) = mpsc::unbounded_channel();
        let mut route = tee(audio_rx, wav);
        let input = chunks(50, 160);
        for chunk in &input {
            audio_tx.send(chunk.clone()).unwrap();
        }
        drop(audio_tx);
        let mut routed = Vec::new();
        while let Some(chunk) = route.blocking_recv() {
            routed.push(chunk);
        }
        assert_eq!(routed, input, "the route must get every chunk in order");
        let saving = recording.save_transcript("Hallo Welt.".to_owned());
        thread.join().unwrap();
        assert!(tauri::async_runtime::block_on(saving.saved()));
        let (riff, data, samples) = read_wav(&fs::read(dir.join(wav_name())).unwrap());
        assert_eq!(samples, input.concat());
        assert_eq!(data as usize, samples.len() * 2);
        assert_eq!(riff, 36 + data);
        assert_eq!(
            fs::read_to_string(dir.join(txt_name())).unwrap(),
            "Hallo Welt."
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_route_that_ended_early_still_gets_the_whole_dictation_recorded() {
        let dir = temp_dir("routegone");
        let folder = dir.clone();
        let (wav, recording, thread) = spawn(move || Ok(folder), BASE.to_owned()).unwrap();
        let (audio_tx, audio_rx) = mpsc::unbounded_channel();
        drop(tee(audio_rx, wav));
        let input = chunks(60, 160);
        for chunk in &input {
            audio_tx.send(chunk.clone()).unwrap();
        }
        drop(audio_tx);
        // The route failed before it recognised anything.
        let saving = recording.save_transcript(String::new());
        thread.join().unwrap();
        assert!(tauri::async_runtime::block_on(saving.saved()));
        let (_, data, samples) = read_wav(&fs::read(dir.join(wav_name())).unwrap());
        assert_eq!(samples, input.concat());
        assert_eq!(data as usize, samples.len() * 2);
        assert_eq!(names_in(&dir), [wav_name()], "no transcript without text");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_transcript_is_the_whole_text_as_utf8_next_to_its_audio() {
        let dir = temp_dir("transcript");
        let text = "Grüße aus Köln. Zweiter Satz.";
        assert!(run_record(&dir, &chunks(60, 160), Some(text)));
        assert_eq!(fs::read(dir.join(txt_name())).unwrap(), text.as_bytes());
        assert_eq!(names_in(&dir), [txt_name(), wav_name()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn half_a_second_of_audio_without_text_is_kept_without_a_transcript() {
        let dir = temp_dir("notext");
        let half_second = (MIN_SAMPLES / 160) as usize;
        assert!(run_record(&dir, &chunks(half_second, 160), Some("")));
        assert_eq!(names_in(&dir), [wav_name()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_or_aborted_dictation_leaves_no_file() {
        let just_short = (MIN_SAMPLES / 160) as usize - 1;
        for (name, audio) in [("silent", Vec::new()), ("short", chunks(just_short, 160))] {
            let dir = temp_dir(name);
            // An empty text and a text never handed over (the session ended) are the same.
            for text in [None, Some("")] {
                assert!(run_record(&dir, &audio, text), "{name} {text:?}");
                assert!(
                    names_in(&dir).is_empty(),
                    "{name} {text:?}: {:?}",
                    names_in(&dir)
                );
            }
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_short_dictation_with_text_is_kept() {
        let dir = temp_dir("shorttext");
        assert!(run_record(&dir, &chunks(3, 160), Some("Ja.")));
        assert_eq!(names_in(&dir), [txt_name(), wav_name()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_recording_makes_its_folder_itself() {
        let dir = temp_dir("nofolder");
        let folder = dir.join("recordings");
        assert!(run_record(&folder, &chunks(60, 160), Some("Hallo.")));
        assert_eq!(names_in(&folder), [txt_name(), wav_name()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_that_cannot_be_made_counts_as_not_saved() {
        let dir = temp_dir("blocked");
        let blocker = dir.join("file");
        fs::write(&blocker, "x").unwrap();
        let inside = blocker.join("recordings");
        assert!(!run_record(&inside, &chunks(60, 160), Some("Hallo.")));
        // Through the thread, the end of the dictation learns it.
        let (samples, recording, thread) = spawn(move || Ok(inside), BASE.to_owned()).unwrap();
        drop(samples);
        let saving = recording.save_transcript("Hallo.".to_owned());
        thread.join().unwrap();
        assert!(!tauri::async_runtime::block_on(saving.saved()));
        let unknown = spawn(|| Err(io::Error::other("no folder")), BASE.to_owned());
        let (_, recording, thread) = unknown.unwrap();
        let saving = recording.save_transcript("Hallo.".to_owned());
        thread.join().unwrap();
        assert!(!tauri::async_runtime::block_on(saving.saved()));
        let never_started = Recording::failed().save_transcript("Hallo.".to_owned());
        assert!(!tauri::async_runtime::block_on(never_started.saved()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_transcript_that_cannot_be_written_counts_as_not_saved() {
        let dir = temp_dir("txtblocked");
        let folder = dir.clone();
        let (samples, recording, thread) = spawn(move || Ok(folder), BASE.to_owned()).unwrap();
        // Once the WAV has its name, a folder takes the transcript's.
        let wav = dir.join(wav_name());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !wav.exists() {
            assert!(Instant::now() < deadline, "the WAV was not created");
            std::thread::sleep(Duration::from_millis(5));
        }
        fs::create_dir(dir.join(txt_name())).unwrap();
        for chunk in chunks(60, 160) {
            samples.send(chunk).unwrap();
        }
        drop(samples);
        let saving = recording.save_transcript("Hallo.".to_owned());
        thread.join().unwrap();
        assert!(!tauri::async_runtime::block_on(saving.saved()));
        assert!(wav.exists(), "the audio must stay");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn up_to_twenty_dictations_are_all_kept() {
        let names = files_of(&seconds(0, KEEP as u32));
        assert!(stale_files(&as_strs(&names), KEEP, "").is_empty());
        assert!(stale_files(&[], KEEP, "").is_empty());
    }

    #[test]
    fn beyond_twenty_the_oldest_dictations_go_with_both_their_files() {
        let mut stems: Vec<String> = (0..KEEP)
            .map(|second| format!("2027-01-01_00-00-{second:02}"))
            .collect();
        // Older by the date, though they come later in the list.
        stems.push("2026-12-31_23-59-58".to_owned());
        stems.push("2026-12-31_23-59-59".to_owned());
        let mut names = files_of(&stems);
        // A dictation without a transcript is still one dictation.
        names.push("2026-12-31_23-59-57.wav".to_owned());
        assert_eq!(
            sorted(stale_files(&as_strs(&names), KEEP, &stems[KEEP - 1])),
            [
                "2026-12-31_23-59-57.wav",
                "2026-12-31_23-59-58.txt",
                "2026-12-31_23-59-58.wav",
                "2026-12-31_23-59-59.txt",
                "2026-12-31_23-59-59.wav",
            ]
        );
    }

    #[test]
    fn the_current_dictation_is_kept_even_if_the_clock_was_set_back() {
        // Twenty dictations from before the clock was set back, and the current one after it.
        let current = "2026-12-13_10-00-00";
        let mut names = files_of(&seconds(10, KEEP as u32));
        names.extend(files_of(&[current.to_owned()]));
        // It is one of the twenty: the oldest of the others goes instead.
        assert_eq!(
            sorted(stale_files(&as_strs(&names), KEEP, current)),
            ["2026-12-13_10-00-10.txt", "2026-12-13_10-00-10.wav"]
        );
        // A current dictation that left no file takes no place.
        let others = files_of(&seconds(10, KEEP as u32));
        assert!(stale_files(&as_strs(&others), KEEP, current).is_empty());
    }

    #[test]
    fn a_new_dictation_survives_pruning_even_if_the_clock_was_set_back() {
        let dir = temp_dir("clockback");
        for name in files_of(&seconds(10, KEEP as u32)) {
            fs::write(dir.join(name), "x").unwrap();
        }
        // BASE (10:00:00) sorts before all twenty.
        assert!(run_record(&dir, &chunks(60, 160), Some("Neu.")));
        let left = names_in(&dir);
        assert!(left.contains(&wav_name()), "{left:?}");
        assert!(left.contains(&txt_name()), "{left:?}");
        assert!(
            !left.contains(&"2026-12-13_10-00-10.wav".to_owned()),
            "{left:?}"
        );
        assert_eq!(left.len(), KEEP * 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn collision_numbers_sort_as_numbers_after_the_plain_name() {
        let names = [
            format!("{BASE}-10.wav"),
            format!("{BASE}.wav"),
            format!("{BASE}-9.wav"),
            format!("{BASE}-2.wav"),
        ];
        assert_eq!(
            sorted(stale_files(&as_strs(&names), 2, "")),
            [format!("{BASE}-2.wav"), format!("{BASE}.wav")]
        );
    }

    #[test]
    fn files_of_other_names_are_never_deleted() {
        let foreign = [
            "notes.txt",
            "desktop.ini",
            "2026-12-13_10-00-00.WAV",
            "2026-12-13_10-00-00.mp3",
            "2026-12-13_10-00-00.wav.bak",
            "2026-12-13_10-00-00",
            "2026-12-13_10-00-00-.wav",
            "2026-12-13_10-00-00-x.wav",
            "2026-12-13_10-00-001.wav",
            "2026-12-13_10-00-0.wav",
            "2026-12-13 10-00-00.wav",
            "x2026-12-13_10-00-00.wav",
            "\u{ff12}026-12-13_10-00-00.wav",
        ];
        let ours = ["2026-12-13_10-00-00.wav", "2026-12-13_10-00-00-2.txt"];
        let mut names: Vec<&str> = foreign.to_vec();
        names.extend(ours);
        assert_eq!(sorted(stale_files(&names, 0, "")), sorted(ours.to_vec()));
    }

    #[test]
    fn pruning_the_folder_deletes_old_dictations_and_nothing_else() {
        let dir = temp_dir("prune");
        let stems = seconds(0, KEEP as u32 + 1);
        for name in files_of(&stems) {
            fs::write(dir.join(name), "x").unwrap();
        }
        fs::write(dir.join("notes.txt"), "mine").unwrap();
        // A folder with a dictation's name is no dictation.
        fs::create_dir(dir.join("2026-01-01_00-00-00.wav")).unwrap();
        prune(&dir, KEEP, &stems[KEEP]);
        let mut left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        left.sort_unstable();
        let mut expected = files_of(&stems[1..]);
        expected.push("notes.txt".to_owned());
        expected.push("2026-01-01_00-00-00.wav".to_owned());
        expected.sort_unstable();
        assert_eq!(left, expected);
        // Pruning again changes nothing.
        prune(&dir, KEEP, &stems[KEEP]);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), expected.len());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_hint_names_the_number_of_dictations_kept() {
        for language in [Language::En, Language::De] {
            let hint = i18n::table(language)
                .get("recordings.keepHint")
                .cloned()
                .unwrap_or_default();
            assert!(hint.contains(&KEEP.to_string()), "{language:?}: {hint}");
        }
    }
}
