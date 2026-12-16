//! Kept dictations, when "Keep recordings" is not Off: the audio of each dictation as a 16 kHz mono
//! PCM16 WAV (the same samples the route gets, copied in the capture, audio.rs) and its recognised
//! text, one pair of files per dictation in the recordings folder. Only the newest N dictations stay,
//! N being the setting when the dictation started; older ones are deleted. Each dictation is
//! recorded on its own thread, so neither the capture, the route nor the start of a dictation, its
//! typing, Enter or copy waits for the disk. A file error is logged; the end of the dictation then
//! waits at most SAVED_WAIT for the result and reports a recording not saved. At app start, the WAV
//! files a crash left unfinished get their header matched to their length (`repair`).

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc as std_mpsc;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;
#[cfg(windows)]
use windows_sys::Win32::Foundation::SYSTEMTIME;
#[cfg(windows)]
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// The fields of the Win32 SYSTEMTIME that the file names use.
#[cfg(not(windows))]
#[allow(non_snake_case, dead_code, clippy::upper_case_acronyms)]
struct SYSTEMTIME {
    wYear: u16,
    wMonth: u16,
    wDayOfWeek: u16,
    wDay: u16,
    wHour: u16,
    wMinute: u16,
    wSecond: u16,
    wMilliseconds: u16,
}

/// The local time from libc.
#[cfg(not(windows))]
#[allow(non_snake_case)]
unsafe fn GetLocalTime(out: &mut SYSTEMTIME) {
    let now = libc::time(std::ptr::null_mut());
    let mut tm: libc::tm = std::mem::zeroed();
    if libc::localtime_r(&now, &mut tm).is_null() {
        return;
    }
    out.wYear = (tm.tm_year + 1900) as u16;
    out.wMonth = (tm.tm_mon + 1) as u16;
    out.wDay = tm.tm_mday as u16;
    out.wHour = tm.tm_hour as u16;
    out.wMinute = tm.tm_min as u16;
    out.wSecond = tm.tm_sec as u16;
}

use crate::audio::{self, TARGET_RATE};
use crate::i18n;

/// The size of the header `audio::wav_header` writes; the samples follow it.
const HEADER_LEN: usize = 44;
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

/// Opens the folder in Explorer, creating it first. The error is the message for the settings
/// window's status line, with the next step.
pub fn open_folder(app: &AppHandle) -> Result<(), String> {
    match folder_path(app) {
        Ok(dir) => open_with(&dir, open_in_explorer),
        Err(err) => {
            eprintln!("recordings folder unknown: {err}");
            Err(i18n::text("error.unexpected"))
        }
    }
}

/// Creates `dir` if it is missing, then opens it with `open`. The error names the folder and what
/// to do.
fn open_with(dir: &Path, open: impl FnOnce(&Path) -> io::Result<()>) -> Result<(), String> {
    let path = dir.display().to_string();
    if let Err(err) = fs::create_dir_all(dir) {
        eprintln!("recordings folder {path} not created: {err}");
        return Err(i18n::text_with(
            "recordings.folderFailed",
            &[("path", &path)],
        ));
    }
    open(dir).map_err(|err| {
        eprintln!("recordings folder {path} not opened: {err}");
        i18n::text_with("recordings.openFailed", &[("path", &path)])
    })
}

/// Starts Windows Explorer on `dir`. Does not wait for Explorer; a thread of its own does, so the
/// finished process is cleaned up.
#[cfg(not(windows))]
fn open_in_explorer(dir: &Path) -> io::Result<()> {
    let mut child = std::process::Command::new("xdg-open").arg(dir).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(windows)]
fn open_in_explorer(dir: &Path) -> io::Result<()> {
    let windows =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut explorer = std::process::Command::new(windows.join("explorer.exe"))
        .arg(dir)
        .spawn()?;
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

/// Starts keeping a dictation that started at `base` (see `local_stem`): its audio comes on
/// `samples`, the copy the capture sends (audio.rs), and the newest `newest` dictations stay, this
/// one included. Returns the recording that takes the recognised text at the end. The folder and
/// the files are made on the recording's own thread.
pub fn keep(
    app: &AppHandle,
    samples: std_mpsc::Receiver<Vec<i16>>,
    base: String,
    newest: usize,
) -> Recording {
    let app = app.clone();
    match spawn(move || folder_path(&app), samples, base, newest) {
        Ok((recording, _thread)) => recording,
        Err(err) => {
            // The samples channel is gone with the thread, so the capture stops copying.
            eprintln!("dictation not recorded: {err}");
            Recording::failed()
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

/// Starts the thread of one kept dictation (see `record`), which writes the samples that come on
/// `samples`. Returns the recording for its text, and the thread, which ends once the text has been
/// handled.
pub fn spawn(
    folder: impl FnOnce() -> io::Result<PathBuf> + Send + 'static,
    samples: std_mpsc::Receiver<Vec<i16>>,
    base: String,
    newest: usize,
) -> io::Result<(Recording, JoinHandle<()>)> {
    spawn_after(&REPAIR, folder, samples, base, newest)
}

/// `spawn`, with the recording waiting for `repair` before it makes its file.
fn spawn_after(
    repair: &'static RepairGate,
    folder: impl FnOnce() -> io::Result<PathBuf> + Send + 'static,
    samples: std_mpsc::Receiver<Vec<i16>>,
    base: String,
    newest: usize,
) -> io::Result<(Recording, JoinHandle<()>)> {
    let (text_tx, text_rx) = std_mpsc::channel();
    let (saved_tx, saved_rx) = oneshot::channel();
    let thread = std::thread::Builder::new()
        .name("recording".to_owned())
        .spawn(move || {
            // The startup repair must never meet the file of a running recording; the chunks wait
            // in their channel meanwhile.
            repair.wait();
            let saved = match folder() {
                Ok(dir) => record(&dir, &base, newest, samples, &text_rx),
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
    Ok((recording, thread))
}

/// The life of one kept dictation: creates the folder if needed and the WAV under the first free
/// name for `base`, writes the samples until the audio ends and completes the file, then waits for
/// the recognised text and writes it next to the audio. A dictation without text and with less
/// than MIN_SAMPLES of audio leaves no file. Only when this dictation was kept and fully saved does
/// it then delete the dictations beyond the newest `newest`, never this one and never one named
/// after it. Returns whether everything there was to keep was saved.
fn record(
    dir: &Path,
    base: &str,
    newest: usize,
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
    let mut kept = true;
    if !text.is_empty() {
        if let Err(err) = write_new(&path(dir, &stem, "txt"), &text) {
            eprintln!("transcript {stem}.txt not saved: {err}");
            saved = false;
        }
    } else if written.as_ref().is_ok_and(|&count| count < MIN_SAMPLES) {
        // Nothing said and nothing recognised: no dictation to keep.
        kept = false;
        if let Err(err) = fs::remove_file(path(dir, &stem, "wav")) {
            eprintln!("empty recording {stem}.wav not deleted: {err}");
        }
    }
    // A dictation that left nothing, or failed, takes no older one's place.
    if kept && saved {
        prune(dir, newest, &stem);
    }
    saved
}

/// Writes `text` to a new file at `path`; an existing file is never overwritten.
fn write_new(path: &Path, text: &str) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(text.as_bytes())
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
        out.write_all(&header_for(0))?;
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
        self.out.seek(SeekFrom::Start(0))?;
        self.out.write_all(&header_for(self.samples * 2))?;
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

/// The header of an own WAV with `data_bytes` bytes of samples; a size beyond what the header can
/// name is capped.
fn header_for(data_bytes: u64) -> Vec<u8> {
    audio::wav_header(TARGET_RATE, u32::try_from(data_bytes).unwrap_or(u32::MAX))
}

/// Held closed while the startup repair runs; a recording makes its file only once it is open, so
/// the repair can never touch the file of a running recording.
static REPAIR: RepairGate = RepairGate::new();

/// A gate that is open unless a repair runs.
struct RepairGate {
    running: Mutex<bool>,
    finished: Condvar,
}

impl RepairGate {
    const fn new() -> Self {
        Self {
            running: Mutex::new(false),
            finished: Condvar::new(),
        }
    }

    fn running(&self) -> MutexGuard<'_, bool> {
        crate::lock(&self.running)
    }

    fn close(&self) {
        *self.running() = true;
    }

    fn open(&self) {
        *self.running() = false;
        self.finished.notify_all();
    }

    #[cfg(test)]
    fn is_closed(&self) -> bool {
        *self.running()
    }

    /// Returns once no repair runs.
    fn wait(&self) {
        let mut running = self.running();
        while *running {
            running = self
                .finished
                .wait(running)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }
}

/// Opens the gate when the repair ends, also when it panics.
struct Reopen(&'static RepairGate);

impl Drop for Reopen {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// Starts the crash repair of the recordings folder (see `repair`) on a thread of its own, for the
/// files last modified before now. Not in a dry run, which changes no file. Recordings started
/// meanwhile make their files once it has finished.
pub fn repair_at_start(app: &AppHandle, dry_run: bool) {
    let started = SystemTime::now();
    let app = app.clone();
    if let Some(Err(err)) = spawn_repair(&REPAIR, move || folder_path(&app), started, dry_run) {
        eprintln!("recordings not checked for repair: {err}");
    }
}

/// The thread of `repair_at_start`; None in a dry run. `gate` is closed before this returns and
/// opened when the repair has finished.
fn spawn_repair(
    gate: &'static RepairGate,
    folder: impl FnOnce() -> io::Result<PathBuf> + Send + 'static,
    started: SystemTime,
    dry_run: bool,
) -> Option<io::Result<JoinHandle<()>>> {
    if dry_run {
        return None;
    }
    gate.close();
    let reopen = Reopen(gate);
    let thread = std::thread::Builder::new()
        .name("recordings-repair".to_owned())
        .spawn(move || {
            let _reopen = reopen;
            match folder() {
                Ok(dir) => repair(&dir, started),
                Err(err) => eprintln!("recordings folder unknown, not repaired: {err}"),
            }
        });
    // A thread that did not start dropped `reopen` with its closure, which opened the gate.
    Some(thread)
}

/// Matches the header of every own WAV in `dir` that was last modified before `started` to the
/// file's length (see `repair_file`): a dictation cut off by a crash, a kill or a power loss then
/// plays to its last sample. Failures are logged only; a missing folder has nothing to repair.
fn repair(dir: &Path, started: SystemTime) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return,
        Err(err) => {
            eprintln!("recordings folder not read for repair: {err}");
            return;
        }
    };
    // A read error ends the listing: on Windows a failing ReadDir can keep returning errors.
    for entry in entries.map_while(Result::ok) {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        // Only regular files: a link is never followed.
        let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if !is_file || !name.ends_with(".wav") || stem_of(&name).is_none() {
            continue;
        }
        match repair_file(&entry.path(), started) {
            Ok(true) => eprintln!("recording {name} completed after an unfinished dictation"),
            Ok(false) => {}
            Err(err) => eprintln!("recording {name} not repaired: {err}"),
        }
    }
}

/// Writes the sizes that match its length into the header of the WAV at `path`, if it was last
/// modified before `started`, has the app's own header and names other sizes. One handle serves
/// the length, the header and the write. Returns whether it changed the file.
fn repair_file(path: &Path, started: SystemTime) -> io::Result<bool> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.modified()? >= started {
        return Ok(false);
    }
    let mut header = [0; HEADER_LEN];
    match file.read_exact(&mut header) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
        Err(err) => return Err(err),
    }
    let Some(repaired) = repaired_header(&header, metadata.len()) else {
        return Ok(false);
    };
    // Only the header is written; the samples after it stay as they are.
    file.seek(SeekFrom::Start(0))?;
    file.write_all(&repaired)?;
    Ok(true)
}

/// The header an own WAV of `length` bytes must have: its samples are everything after the header,
/// less an odd trailing byte (half a sample). None if `header` is not the app's own (16 kHz mono
/// PCM16, 44 bytes) or already names those sizes.
fn repaired_header(header: &[u8; HEADER_LEN], length: u64) -> Option<Vec<u8>> {
    let own = header_for(0);
    // Everything but the two sizes: RIFF, WAVE, the format chunk and the data tag.
    let is_own = header[..4] == own[..4] && header[8..40] == own[8..40];
    let data_bytes = length.checked_sub(HEADER_LEN as u64)? & !1;
    let repaired = header_for(data_bytes);
    (is_own && repaired[..] != header[..]).then_some(repaired)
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
    let suffix_fits =
        suffix.is_empty() || suffix.strip_prefix('-').is_some_and(is_collision_number);
    (time_fits && suffix_fits).then_some(stem)
}

/// A collision number as `create` writes it: 2 to MAX_SUFFIX, in digits without a leading zero.
fn is_collision_number(number: &str) -> bool {
    let digits = !number.is_empty()
        && !number.starts_with('0')
        && number.bytes().all(|byte| byte.is_ascii_digit());
    digits
        && number
            .parse::<u32>()
            .is_ok_and(|n| (2..=MAX_SUFFIX).contains(&n))
}

/// Sorts stems by time, then by collision number: none counts as 1, so name-2 follows name and
/// name-10 follows name-9. The stem itself breaks a tie.
fn order(stem: &str) -> (&str, u64, &str) {
    let (time, suffix) = stem.split_at(TIME_SHAPE.len());
    let number = suffix
        .strip_prefix('-')
        .map_or(1, |number| number.parse().unwrap_or(u64::MAX));
    (time, number, stem)
}

/// The files to delete so that only the newest `keep` dictations stay. The dictation `current` is
/// always kept, as one of them, even if its name sorts older (the clock was set back), and so is
/// every dictation named after it (one that ended while this one's writing stalled). Only names
/// this module writes count (see `stem_of`); no other file is ever returned.
fn stale_files<'a>(names: &[&'a str], keep: usize, current: &str) -> Vec<&'a str> {
    let mut stems: Vec<&str> = names.iter().filter_map(|name| stem_of(name)).collect();
    stems.sort_by(|a, b| order(b).cmp(&order(a)));
    stems.dedup();
    let mut kept: HashSet<&str> = HashSet::new();
    if stems.contains(&current) {
        kept.insert(current);
    }
    // None when `current` is no name of this module (no current dictation).
    let current_order = stem_of(&format!("{current}.wav"))
        .is_some()
        .then(|| order(current));
    for stem in stems {
        let after_current = current_order.is_some_and(|current| order(stem) > current);
        if kept.len() >= keep && !after_current {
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
    /// The largest choice of "Keep recordings"; the number the first build always kept.
    const KEEP: usize = 20;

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
        record(dir, BASE, KEEP, samples_rx, &text_rx)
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

    /// The capture sends its copy on a channel (audio.rs); the WAV holds exactly those samples, in
    /// order, and the transcript the whole text.
    #[test]
    fn the_wav_holds_exactly_the_samples_the_capture_sent() {
        let dir = temp_dir("copy");
        let folder = dir.clone();
        let (copy_tx, copy_rx) = std_mpsc::channel();
        let (recording, thread) =
            spawn(move || Ok(folder), copy_rx, BASE.to_owned(), KEEP).unwrap();
        let input = chunks(50, 160);
        for chunk in &input {
            copy_tx.send(chunk.clone()).unwrap();
        }
        drop(copy_tx);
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
        let (samples, samples_rx) = std_mpsc::channel();
        let (recording, thread) =
            spawn(move || Ok(inside), samples_rx, BASE.to_owned(), KEEP).unwrap();
        drop(samples);
        let saving = recording.save_transcript("Hallo.".to_owned());
        thread.join().unwrap();
        assert!(!tauri::async_runtime::block_on(saving.saved()));
        let (_samples, samples_rx) = std_mpsc::channel();
        let unknown = spawn(
            || Err(io::Error::other("no folder")),
            samples_rx,
            BASE.to_owned(),
            KEEP,
        );
        let (recording, thread) = unknown.unwrap();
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
        let (samples, samples_rx) = std_mpsc::channel();
        let (recording, thread) =
            spawn(move || Ok(folder), samples_rx, BASE.to_owned(), KEEP).unwrap();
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
        // It is one of the twenty, and the others are named after it, so none of them goes
        // (review fix R1: a dictation named after the current one is never deleted).
        assert!(stale_files(&as_strs(&names), KEEP, current).is_empty());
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
        // All twenty are named after it, so none of them goes (review fix R1): after a clock set
        // back the folder keeps too much rather than losing a dictation.
        assert!(
            left.contains(&"2026-12-13_10-00-10.wav".to_owned()),
            "{left:?}"
        );
        assert_eq!(left.len(), KEEP * 2 + 2);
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

    /// The number is the choice next to it, so the hint names none (merged spec M8).
    #[test]
    fn the_hint_names_audio_and_text_and_no_number() {
        for (language, audio, text) in [
            (Language::En, "audio", "text"),
            (Language::De, "Audio", "Text"),
        ] {
            let hint = i18n::table(language)
                .get("recordings.keepHint")
                .cloned()
                .unwrap_or_default();
            assert!(
                hint.contains(audio) && hint.contains(text),
                "{language:?}: {hint}"
            );
            assert!(
                !hint.chars().any(|ch| ch.is_ascii_digit()),
                "{language:?} names a number: {hint}"
            );
        }
    }
    // Merged spec 2026-12-13 (M3, M7, AC-07, AC-09, AC-11, AC-13, AC-14).

    /// Runs one whole kept dictation that started at `base` with text, keeping the newest `newest`.
    fn run_record_keeping(dir: &Path, base: &str, newest: usize) -> bool {
        let (samples_tx, samples_rx) = std_mpsc::channel();
        for chunk in chunks(60, 160) {
            samples_tx.send(chunk).unwrap();
        }
        drop(samples_tx);
        let (text_tx, text_rx) = std_mpsc::channel();
        text_tx.send("Text.".to_owned()).unwrap();
        record(dir, base, newest, samples_rx, &text_rx)
    }

    #[test]
    fn each_choice_keeps_the_newest_dictations_with_both_files_and_nothing_else() {
        for newest in [1, 5, 10, 20] {
            let dir = temp_dir(&format!("newest{newest}"));
            // Twenty-two earlier dictations, one without a transcript, and files of others.
            let earlier = seconds(10, 22);
            for name in files_of(&earlier) {
                fs::write(dir.join(name), "x").unwrap();
            }
            fs::remove_file(dir.join(format!("{}.txt", earlier[21]))).unwrap();
            fs::write(dir.join("notes.txt"), "mine").unwrap();
            fs::write(dir.join("2026-12-13_10-00-59.mp3"), "mine").unwrap();
            let current = "2026-12-13_10-00-40";
            assert!(run_record_keeping(&dir, current, newest), "{newest}");
            let mut expected = files_of(&[current.to_owned()]);
            // The current one and the newest others up to the number.
            let mut others = earlier.clone();
            others.reverse();
            for stem in others.iter().take(newest - 1) {
                expected.push(format!("{stem}.wav"));
                if stem != &earlier[21] {
                    expected.push(format!("{stem}.txt"));
                }
            }
            expected.push("notes.txt".to_owned());
            expected.push("2026-12-13_10-00-59.mp3".to_owned());
            expected.sort_unstable();
            assert_eq!(names_in(&dir), expected, "keeping {newest}");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn keeping_one_keeps_only_the_current_dictation() {
        let dir = temp_dir("keepone");
        let earlier: Vec<String> = (0..3)
            .map(|second| format!("2026-12-13_09-00-{second:02}"))
            .collect();
        for name in files_of(&earlier) {
            fs::write(dir.join(name), "x").unwrap();
        }
        assert!(run_record_keeping(&dir, BASE, 1));
        assert_eq!(names_in(&dir), [txt_name(), wav_name()]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A slow disk does not hold up the end of the dictation: after SAVED_WAIT it ends, and a
    /// recording still being written counts as saved.
    #[tokio::test(start_paused = true)]
    async fn the_end_waits_at_most_two_seconds_for_the_recording() {
        let (saved_tx, saved_rx) = oneshot::channel::<bool>();
        let started = tokio::time::Instant::now();
        assert!(Saving(saved_rx).saved().await);
        assert_eq!(started.elapsed(), SAVED_WAIT);
        assert_eq!(SAVED_WAIT, Duration::from_secs(2));
        drop(saved_tx);
    }

    /// The bytes of an own WAV: the header naming `data_bytes`, then `samples` and `tail`.
    fn own_wav(data_bytes: u64, samples: &[i16], tail: &[u8]) -> Vec<u8> {
        let mut bytes = header_for(data_bytes);
        audio::extend_pcm(&mut bytes, samples);
        bytes.extend_from_slice(tail);
        bytes
    }

    fn set_modified(path: &Path, time: SystemTime) {
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    #[test]
    fn a_crash_left_wav_is_completed_at_start_and_nothing_else_is_touched() {
        let dir = temp_dir("repair");
        let started = SystemTime::now();
        let before = started - Duration::from_secs(3_600);
        let samples: Vec<i16> = (0..4_000).map(|i| (i * 7) as i16).collect();
        let full = (samples.len() * 2) as u64;
        // name, bytes, whether the repair changes it
        let files: Vec<(&str, Vec<u8>, bool)> = vec![
            // Cut off before the first update: the header names no samples.
            ("2026-12-13_09-00-00.wav", own_wav(0, &samples, &[]), true),
            // Cut off after an update, with more samples since.
            (
                "2026-12-13_09-00-01.wav",
                own_wav(1_000, &samples, &[]),
                true,
            ),
            // Cut off in the middle of a sample: the odd byte stays out of the data size.
            (
                "2026-12-13_09-00-02-2.wav",
                own_wav(0, &samples, &[0x55]),
                true,
            ),
            // The header was written, the samples it names were not (power loss).
            (
                "2026-12-13_09-00-03.wav",
                own_wav(full + 400, &samples, &[]),
                true,
            ),
            // A complete one.
            (
                "2026-12-13_09-00-04.wav",
                own_wav(full, &samples, &[]),
                false,
            ),
            // The own name, but not a WAV.
            (
                "2026-12-13_09-00-05.wav",
                b"not a recording at all, but long enough for a header".to_vec(),
                false,
            ),
            // The own name, a WAV, but not the app's format (8 kHz).
            (
                "2026-12-13_09-00-06.wav",
                {
                    let mut other = own_wav(0, &samples, &[]);
                    other[24..28].copy_from_slice(&8_000u32.to_le_bytes());
                    other
                },
                false,
            ),
            // The own name, shorter than a header.
            ("2026-12-13_09-00-07.wav", b"RIFF".to_vec(), false),
            // A short WAV under another name.
            ("notes.wav", own_wav(0, &samples, &[]), false),
            // The transcript of an own name.
            ("2026-12-13_09-00-00.txt", b"Text.".to_vec(), false),
        ];
        for (name, bytes, _) in &files {
            fs::write(dir.join(name), bytes).unwrap();
            set_modified(&dir.join(name), before);
        }
        // A dictation of this start, still being written.
        let current = "2026-12-13_11-00-00.wav";
        let current_bytes = own_wav(0, &samples, &[]);
        fs::write(dir.join(current), &current_bytes).unwrap();
        set_modified(&dir.join(current), started + Duration::from_secs(1));

        repair(&dir, started);

        for (name, bytes, repaired) in &files {
            let now = fs::read(dir.join(name)).unwrap();
            if *repaired {
                let (riff, data, read) = read_wav(&now);
                let expected = (bytes.len() as u32 - 44) & !1;
                assert_eq!(data, expected, "{name}: data size");
                assert_eq!(riff, 36 + expected, "{name}: RIFF size");
                assert_eq!(read, samples, "{name}: samples changed");
                assert_eq!(
                    now[44..],
                    bytes[44..],
                    "{name}: bytes after the header changed"
                );
                assert_eq!(now[8..40], bytes[8..40], "{name}: format changed");
            } else {
                assert_eq!(&now, bytes, "{name} must stay byte for byte");
            }
        }
        assert_eq!(
            fs::read(dir.join(current)).unwrap(),
            current_bytes,
            "a file modified after the start must not be touched"
        );
        // A second start finds nothing more to do.
        let repaired: Vec<Vec<u8>> = files
            .iter()
            .map(|(name, ..)| fs::read(dir.join(name)).unwrap())
            .collect();
        repair(&dir, SystemTime::now() + Duration::from_secs(60));
        let again: Vec<Vec<u8>> = files
            .iter()
            .map(|(name, ..)| fs::read(dir.join(name)).unwrap())
            .collect();
        assert_eq!(again, repaired);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_folder_has_nothing_to_repair() {
        let dir = temp_dir("repairnone");
        repair(&dir.join("recordings"), SystemTime::now());
        assert!(
            !dir.join("recordings").exists(),
            "the repair must not make the folder"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dry_run_repairs_nothing_at_start() {
        let dir = temp_dir("repairdry");
        let name = dir.join("2026-12-13_09-00-00.wav");
        let short = own_wav(0, &[1, 2, 3], &[]);
        fs::write(&name, &short).unwrap();
        set_modified(&name, SystemTime::now() - Duration::from_secs(60));
        let folder = dir.clone();
        static GATE: RepairGate = RepairGate::new();
        assert!(spawn_repair(&GATE, move || Ok(folder), SystemTime::now(), true).is_none());
        assert!(!GATE.is_closed(), "a dry run must not hold recordings back");
        assert_eq!(
            fs::read(&name).unwrap(),
            short,
            "a dry run changed the file"
        );
        // Without the dry run, the same start repairs it.
        let folder = dir.clone();
        spawn_repair(&GATE, move || Ok(folder), SystemTime::now(), false)
            .unwrap()
            .unwrap()
            .join()
            .unwrap();
        let (_, data, _) = read_wav(&fs::read(&name).unwrap());
        assert_eq!(data, 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_creates_a_missing_folder_then_opens_it() {
        let dir = temp_dir("open");
        let folder = dir.join("recordings");
        let mut opened = Vec::new();
        let result = open_with(&folder, |path| {
            opened.push((path.to_path_buf(), path.is_dir()));
            Ok(())
        });
        assert_eq!(result, Ok(()));
        assert_eq!(
            opened,
            [(folder.clone(), true)],
            "opened once, after it was created"
        );
        // An existing folder is opened as it is.
        fs::write(folder.join("keep.txt"), b"x").unwrap();
        assert_eq!(open_with(&folder, |_| Ok(())), Ok(()));
        assert_eq!(fs::read(folder.join("keep.txt")).unwrap(), b"x");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_that_does_not_open_gives_the_message_with_its_path() {
        let dir = temp_dir("openfail");
        let folder = dir.join("recordings");
        let result = open_with(&folder, |_| Err(io::Error::other("no explorer")));
        let path = folder.display().to_string();
        assert_eq!(
            result,
            Err(i18n::text_with("recordings.openFailed", &[("path", &path)]))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_that_cannot_be_created_is_not_opened_and_says_so() {
        let dir = temp_dir("openblocked");
        let blocker = dir.join("local");
        fs::write(&blocker, b"not a folder").unwrap();
        let folder = blocker.join("recordings");
        let mut opened = false;
        let result = open_with(&folder, |_| {
            opened = true;
            Ok(())
        });
        let path = folder.display().to_string();
        assert_eq!(
            result,
            Err(i18n::text_with(
                "recordings.folderFailed",
                &[("path", &path)]
            ))
        );
        assert!(!opened, "a folder that is not there must not be opened");
        let _ = fs::remove_dir_all(&dir);
    }
    // Review fixes 2026-12-13 (R1 to R5).

    /// Runs one kept dictation that started at BASE with `audio` and `text`, keeping the newest one.
    fn run_record_one(dir: &Path, audio: &[Vec<i16>], text: &str) -> bool {
        let (samples_tx, samples_rx) = std_mpsc::channel();
        for chunk in audio {
            samples_tx.send(chunk.clone()).unwrap();
        }
        drop(samples_tx);
        let (text_tx, text_rx) = std_mpsc::channel();
        text_tx.send(text.to_owned()).unwrap();
        record(dir, BASE, 1, samples_rx, &text_rx)
    }

    /// Writes both files of each stem.
    fn put(dir: &Path, stems: &[&str]) {
        for stem in stems {
            fs::write(dir.join(format!("{stem}.wav")), "x").unwrap();
            fs::write(dir.join(format!("{stem}.txt")), "x").unwrap();
        }
    }

    /// R1: a recording whose writing stalled ends after a newer dictation; it must not delete it.
    #[test]
    fn a_dictation_named_after_the_current_one_is_never_pruned() {
        let dir = temp_dir("newer");
        put(&dir, &["2026-12-13_09-00-00", "2026-12-13_10-00-30"]);
        assert!(run_record_keeping(&dir, BASE, 1));
        assert_eq!(
            names_in(&dir),
            [
                txt_name(),
                wav_name(),
                "2026-12-13_10-00-30.txt".to_owned(),
                "2026-12-13_10-00-30.wav".to_owned(),
            ],
            "the newer dictation must stay and the older one go"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// R2: a dictation that leaves nothing takes no older dictation's place.
    #[test]
    fn a_dictation_that_leaves_nothing_prunes_nothing() {
        let just_short = (MIN_SAMPLES / 160) as usize - 1;
        for (name, audio) in [
            ("nothing-silent", Vec::new()),
            ("nothing-short", chunks(just_short, 160)),
        ] {
            let dir = temp_dir(name);
            put(&dir, &["2026-12-13_09-00-00", "2026-12-13_09-00-01"]);
            let before = names_in(&dir);
            assert!(run_record_one(&dir, &audio, ""), "{name}");
            assert_eq!(names_in(&dir), before, "{name}: nothing may be deleted");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// Starts a recording at BASE in `dir` keeping `newest`, and waits until its WAV exists.
    fn started_recording(
        dir: &Path,
        newest: usize,
    ) -> (std_mpsc::Sender<Vec<i16>>, Recording, JoinHandle<()>) {
        let folder = dir.to_path_buf();
        let (samples, samples_rx) = std_mpsc::channel();
        let (recording, thread) =
            spawn(move || Ok(folder), samples_rx, BASE.to_owned(), newest).unwrap();
        let wav = dir.join(wav_name());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !wav.exists() {
            assert!(Instant::now() < deadline, "the WAV was not created");
            std::thread::sleep(Duration::from_millis(5));
        }
        (samples, recording, thread)
    }

    /// R2: a dictation whose transcript failed prunes nothing.
    #[test]
    fn a_dictation_that_was_not_fully_saved_prunes_nothing() {
        let dir = temp_dir("failedprune");
        put(&dir, &["2026-12-13_09-00-00", "2026-12-13_09-00-01"]);
        let (samples, recording, thread) = started_recording(&dir, 1);
        // A folder takes the transcript's name, so it cannot be written.
        fs::create_dir(dir.join(txt_name())).unwrap();
        for chunk in chunks(60, 160) {
            samples.send(chunk).unwrap();
        }
        drop(samples);
        let saving = recording.save_transcript("Hallo.".to_owned());
        thread.join().unwrap();
        assert!(!tauri::async_runtime::block_on(saving.saved()));
        for stem in ["2026-12-13_09-00-00", "2026-12-13_09-00-01"] {
            assert!(
                dir.join(format!("{stem}.wav")).exists(),
                "{stem} was deleted"
            );
            assert!(
                dir.join(format!("{stem}.txt")).exists(),
                "{stem} was deleted"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// R4: a file that appeared under the transcript's name is never overwritten.
    #[test]
    fn an_existing_transcript_is_never_overwritten() {
        let dir = temp_dir("txtexists");
        let (samples, recording, thread) = started_recording(&dir, KEEP);
        fs::write(dir.join(txt_name()), "older").unwrap();
        for chunk in chunks(60, 160) {
            samples.send(chunk).unwrap();
        }
        drop(samples);
        let saving = recording.save_transcript("Neu.".to_owned());
        thread.join().unwrap();
        assert!(
            !tauri::async_runtime::block_on(saving.saved()),
            "a transcript that could not be written counts as not saved"
        );
        assert_eq!(fs::read_to_string(dir.join(txt_name())).unwrap(), "older");
        let _ = fs::remove_dir_all(&dir);
    }

    /// R3: only the collision numbers `create` writes (2 to 999, no leading zero) are own names.
    #[test]
    fn only_the_collision_numbers_the_app_writes_are_its_own() {
        for number in ["2", "9", "10", "999"] {
            let name = format!("{BASE}-{number}.wav");
            assert_eq!(stem_of(&name), name.strip_suffix(".wav"), "{name}");
        }
        let foreign: Vec<String> = ["0", "1", "02", "002", "1000", "+2", "2 "]
            .iter()
            .flat_map(|number| {
                [
                    format!("{BASE}-{number}.wav"),
                    format!("{BASE}-{number}.txt"),
                ]
            })
            .collect();
        for name in &foreign {
            assert_eq!(stem_of(name), None, "{name}");
        }
        assert!(stale_files(&as_strs(&foreign), 0, "").is_empty());
        // Nor are they repaired.
        let dir = temp_dir("foreignrepair");
        let short = own_wav(0, &[1, 2, 3], &[]);
        for number in ["0", "1", "02", "1000"] {
            let path = dir.join(format!("{BASE}-{number}.wav"));
            fs::write(&path, &short).unwrap();
            set_modified(&path, SystemTime::now() - Duration::from_secs(60));
        }
        repair(&dir, SystemTime::now());
        for number in ["0", "1", "02", "1000"] {
            assert_eq!(
                fs::read(dir.join(format!("{BASE}-{number}.wav"))).unwrap(),
                short,
                "-{number}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// R5: a recording started while the startup repair runs makes its file only once the repair
    /// has finished; its chunks wait meanwhile and all reach the file.
    #[test]
    fn a_recording_started_during_the_repair_waits_for_it() {
        static GATE: RepairGate = RepairGate::new();
        let dir = temp_dir("repairwait");
        // A repair that runs until the test lets it finish.
        let (finish, finished) = std_mpsc::channel::<()>();
        let folder = dir.clone();
        let repair_thread = spawn_repair(
            &GATE,
            move || {
                let _ = finished.recv();
                Ok(folder)
            },
            SystemTime::now(),
            false,
        )
        .unwrap()
        .unwrap();
        assert!(
            GATE.is_closed(),
            "the gate must be closed before the repair thread runs"
        );
        let folder = dir.clone();
        let (samples, samples_rx) = std_mpsc::channel();
        let (recording, thread) =
            spawn_after(&GATE, move || Ok(folder), samples_rx, BASE.to_owned(), KEEP).unwrap();
        let input = chunks(60, 160);
        for chunk in &input {
            samples.send(chunk.clone()).unwrap();
        }
        drop(samples);
        // Not a fixed proof, but a window in which a recording that does not wait makes its file.
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            !dir.join(wav_name()).exists(),
            "the recording made its file while the repair ran"
        );
        finish.send(()).unwrap();
        repair_thread.join().unwrap();
        assert!(!GATE.is_closed(), "the gate must open when the repair ends");
        let saving = recording.save_transcript("Hallo.".to_owned());
        thread.join().unwrap();
        assert!(tauri::async_runtime::block_on(saving.saved()));
        let (_, _, samples) = read_wav(&fs::read(dir.join(wav_name())).unwrap());
        assert_eq!(samples, input.concat());
        let _ = fs::remove_dir_all(&dir);
    }
}
