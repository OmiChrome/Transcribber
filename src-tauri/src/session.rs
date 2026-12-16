//! One dictation: hotkey → capture → route → typing → optional Enter → optional copy to the
//! clipboard. Optionally kept as audio and text (recordings.rs).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tokio::sync::mpsc::{self, UnboundedReceiver};

use crate::audio::{self, Capture};
use crate::clipboard;
use crate::diff::{self, Edit};
use crate::i18n;
#[cfg(windows)]
use crate::inject::SendInputKeyboard;
use crate::inject::{self, Keyboard, Stop, WindowId};
#[cfg(not(windows))]
use crate::inject_linux::SendInputKeyboard;
use crate::overlay::{self, View};
use crate::providers::{claude, codex, Event};
use crate::recordings::{self, Recording};
use crate::settings::{Hotkey, LiveMode, Provider, Settings};
use crate::tray;
use crate::{lock, AppState};

/// Characters of committed text the overlay shows.
const OVERLAY_TAIL: usize = 240;
/// How long modifier keys may still be held before typing starts anyway.
const MODIFIER_WAIT: Duration = Duration::from_millis(1_500);
/// How long the end of a dictation waits for the target window to come back.
const TARGET_GRACE: Duration = Duration::from_secs(10);
/// Characters of untyped text an error shows; with the message it stays within the four lines
/// of the overlay's error view.
const UNTYPED_TAIL: usize = 60;
/// Message keys (i18n tables). The overlay translates the two notices itself, so they follow a
/// language change while they are shown.
const TARGET_LOST: &str = "typing.windowLost";
const ENTER_TARGET_LOST: &str = "typing.enterSkipped";
const BLOCKED: &str = "typing.blocked";
const KEYS_HELD: &str = "typing.keysHeld";
const WAITING_FOR_TARGET: &str = "overlay.switchBack";
const PICK_TARGET: &str = "overlay.pickTarget";
const NOT_COPIED: &str = "overlay.notCopied";
const RECORDING_NOT_SAVED: &str = "overlay.recordingNotSaved";
/// How long the overlay stays after a dictation that ended with a notice instead of an error, so
/// the notice can be read.
const NOTICE_LINGER: Duration = Duration::from_millis(4_000);
/// How often live text that is held back is tried again while no route event arrives.
const RECHECK: Duration = Duration::from_millis(100);

/// Number of the latest session; a finished session only hides the overlay if no newer one started.
static SESSION: AtomicU64 = AtomicU64::new(0);
/// Set by the hotkey while a finishing session waits for its target window: stop waiting.
static GIVE_UP_WAITING: AtomicBool = AtomicBool::new(false);

pub enum Phase {
    Idle,
    /// Microphone is being opened; a toggle now stops the session as soon as it runs.
    Starting {
        stop_requested: bool,
    },
    Recording {
        capture: Capture,
        provider: Provider,
    },
    /// Recording stopped, last results are being typed.
    Finishing,
}

/// What a press of either hotkey (or the tray menu's toggle) does besides changing the phase.
enum Press {
    /// Start a dictation that records from the microphone of this key.
    Start(Hotkey),
    /// Stop the recording; the routes finish what they have.
    Stop(Capture, Provider),
    /// End the wait of a finishing dictation for its window.
    EndWait,
    /// The risk notice is not accepted yet: open the settings window with it instead of starting.
    ShowNotice,
    Nothing,
}

/// Hotkey logic: start when idle, stop when starting or recording, end the wait while finishing.
/// Either key stops a running dictation; only a start depends on the key.
fn press(phase: Phase, key: Hotkey) -> (Phase, Press) {
    match phase {
        Phase::Idle => (
            Phase::Starting {
                stop_requested: false,
            },
            Press::Start(key),
        ),
        Phase::Starting { .. } => (
            Phase::Starting {
                stop_requested: true,
            },
            Press::Nothing,
        ),
        Phase::Recording { capture, provider } => {
            (Phase::Finishing, Press::Stop(capture, provider))
        }
        Phase::Finishing => (Phase::Finishing, Press::EndWait),
    }
}

/// A dictation request from either key or the tray menu's toggle (spec 2026-12-13c, D4): until the
/// risk notice is accepted nothing starts (no microphone, no route) and the settings window with
/// the notice is asked for instead; after that, `press` decides.
fn request(phase: Phase, key: Hotkey, notice_accepted: bool) -> (Phase, Press) {
    match phase {
        Phase::Idle if !notice_accepted => (Phase::Idle, Press::ShowNotice),
        phase => press(phase, key),
    }
}

/// Hotkey handler. `key` is the key that was pressed; the tray menu's toggle is the first key.
pub fn toggle(app: &AppHandle, key: Hotkey) {
    let state = app.state::<AppState>();
    let notice_accepted = lock(&state.settings).has_accepted_notice();
    let mut phase = lock(&state.phase);
    let (next, action) = request(
        std::mem::replace(&mut *phase, Phase::Finishing),
        key,
        notice_accepted,
    );
    *phase = next;
    drop(phase);
    match action {
        Press::Start(key) => {
            // Text only ever goes into the window that was active when the dictation started.
            let target = Some(inject::foreground_window());
            let app = app.clone();
            // Opening the microphone can take a moment; keep the event loop free.
            std::thread::spawn(move || start(app, target, key));
        }
        Press::Stop(capture, provider) => {
            capture.stop();
            overlay::emit(app, View::new("finishing", provider));
        }
        // Pressing the hotkey while the end of a dictation waits for its window ends the wait.
        Press::EndWait => GIVE_UP_WAITING.store(true, Ordering::SeqCst),
        // The settings page shows the notice whenever it is not accepted.
        Press::ShowNotice => crate::show_settings(app),
        Press::Nothing => {}
    }
    tray::refresh(app);
}

fn start(app: AppHandle, target: Option<WindowId>, key: Hotkey) {
    // A kept recording is named after the key press, not after the microphone has opened.
    let started_at = recordings::local_stem();
    let session = SESSION.fetch_add(1, Ordering::SeqCst) + 1;
    GIVE_UP_WAITING.store(false, Ordering::SeqCst);
    let state = app.state::<AppState>();
    let settings = lock(&state.settings).clone();
    let dry_run = state.dry_run;
    let provider = settings.provider;
    let listening = View::new("listening", provider).with_text(String::new(), String::new());
    match pill_at_start(settings.show_pill, overlay::is_shown()) {
        PillAtStart::Show => {
            overlay::emit(&app, listening);
            overlay::show(&app);
        }
        // Hidden first, so the last error does not turn into an empty pill before it goes.
        PillAtStart::Hide => {
            overlay::hide(&app);
            overlay::emit(&app, listening);
        }
        PillAtStart::Leave => overlay::emit(&app, listening),
    }

    let (audio_tx, audio_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    // The capture sends the route its chunks directly and, for a kept dictation, a copy of each to
    // the recording. N is the setting now, at the start.
    let newest = kept_recordings(&settings, dry_run);
    let (copy_tx, copy_rx) = std_mpsc::channel();
    let copy_tx = newest.map(|_| copy_tx);
    let level_app = app.clone();
    let mut last_level = Instant::now();
    let on_level = Box::new(move |level: f32| {
        if last_level.elapsed() >= Duration::from_millis(40) {
            last_level = Instant::now();
            overlay::emit_level(&level_app, level);
        }
    });
    let mic_errors = event_tx.clone();
    let on_error = Box::new(move |message: String| {
        eprintln!("microphone stream failed: {message}");
        let _ = mic_errors.send(Event::Error(i18n::text("mic.stopped")));
    });
    let microphone = settings.microphone_for(key);
    let capture = match audio::start(microphone, audio_tx, copy_tx, on_level, on_error) {
        Ok(capture) => capture,
        // The microphone did not start: the copy's receiver is dropped unread and no file is made.
        Err(message) => {
            tauri::async_runtime::spawn(finish(
                app.clone(),
                session,
                provider,
                Some((message, None)),
                None,
                String::new(),
            ));
            return;
        }
    };
    {
        let mut phase = lock(&state.phase);
        if matches!(
            *phase,
            Phase::Starting {
                stop_requested: true
            }
        ) {
            // Stopped while the microphone was opening: the routes still run and simply finish.
            *phase = Phase::Finishing;
            drop(phase);
            capture.stop();
            overlay::emit(&app, View::new("finishing", provider));
        } else {
            *phase = Phase::Recording { capture, provider };
        }
    }
    tray::refresh(&app);

    // Only once the microphone runs, so a failed start leaves no file; the copies wait in their
    // channel meanwhile. The folder and the files are made on the recording's own thread.
    let recording = newest.map(|newest| recordings::keep(&app, copy_rx, started_at, newest));

    match provider {
        Provider::Claude => {
            // With live typing on, one stream per sentence; off, one stream typed at the stop.
            tauri::async_runtime::spawn(claude::run(
                audio_rx,
                event_tx,
                settings.language.clone(),
                settings.live_typing,
            ));
        }
        Provider::Codex => {
            tauri::async_runtime::spawn(codex::run(audio_rx, event_tx));
        }
    }
    let output = Output::new(target, dry_run, settings.live_typing)
        .on_route(provider)
        .in_mode(settings.live_mode);
    tauri::async_runtime::spawn(consume(
        app.clone(),
        session,
        event_rx,
        settings,
        output,
        recording,
    ));
}

/// How many dictations the recordings folder keeps when this one is kept: `None` with the setting
/// Off, and always in a dry run, which writes and deletes nothing.
fn kept_recordings(settings: &Settings, dry_run: bool) -> Option<usize> {
    let newest = usize::try_from(settings.keep_recordings).ok()?;
    (newest > 0 && !dry_run).then_some(newest)
}

/// Stops the microphone if it is still running (route failed or ended early).
fn stop_capture(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut phase = lock(&state.phase);
    match std::mem::replace(&mut *phase, Phase::Finishing) {
        Phase::Recording { capture, .. } => capture.stop(),
        other => *phase = other,
    }
    drop(phase);
    tray::refresh(app);
}

fn phase_name(app: &AppHandle) -> &'static str {
    match *lock(&app.state::<AppState>().phase) {
        Phase::Finishing => "finishing",
        _ => "listening",
    }
}

/// Where recognised text goes: typed into the target window, or held back while that window is
/// not active (and reported if it does not become active again).
///
/// The session keeps the text it wants in the window (`desired`) and the text it has actually
/// typed there (`typed`); a flush makes the window go from one to the other, with Backspace where
/// the wanted text changed something already typed.
struct Output {
    keyboard: Arc<dyn Keyboard>,
    /// The window the dictation belongs to. `None` until a window that can take text is active:
    /// a dictation started from the tray menu or the settings window starts in one of our own
    /// windows, and the first other window the user picks becomes the target.
    target: Option<WindowId>,
    dry_run: bool,
    live: bool,
    /// Live typing word by word (the Claude route): the latest interim is part of the wanted text
    /// and is typed at once; changes to it are corrected with Backspace.
    words: bool,
    /// Every final result so far, joined.
    committed: String,
    /// The latest interim of the current utterance when typing word by word, otherwise empty.
    pending: String,
    /// The interim the overlay shows (empty after a final).
    interim: String,
    /// What this dictation has typed into the target window so far.
    typed: String,
    error: Option<String>,
    /// Windows rejected the input once; further attempts would fail the same way.
    typing_blocked: bool,
}

/// Result of an attempt to bring the window to the wanted text.
#[derive(Debug, PartialEq, Eq)]
enum Flush {
    Done,
    /// The target window is not active; the rest stays held.
    Waiting,
    /// A correction needs Backspace but a modifier key is still held (Ctrl+Backspace would delete
    /// a whole word); nothing was sent.
    KeysHeld,
}

/// How far an edit got in the window before it stopped.
struct Applied {
    /// Backspaces sent.
    deleted: usize,
    /// Bytes of the edit's text typed.
    typed: usize,
    stop: Option<Halt>,
}

enum Halt {
    KeysHeld,
    TargetLost,
    Blocked,
}

/// Sends one edit to `target`: Backspace only once no modifier key is held, then the text.
fn apply(keyboard: &dyn Keyboard, target: WindowId, edit: &Edit) -> Applied {
    let mut applied = Applied {
        deleted: 0,
        typed: 0,
        stop: None,
    };
    if edit.backspaces > 0 {
        // A held Ctrl turns Backspace into a word deletion: never delete while a modifier is held.
        if !inject::wait_for_modifiers_released(keyboard, MODIFIER_WAIT) {
            applied.stop = Some(Halt::KeysHeld);
            return applied;
        }
        if let Err(stop) = inject::backspace(keyboard, edit.backspaces, target) {
            (applied.deleted, applied.stop) = halted(stop);
            return applied;
        }
        applied.deleted = edit.backspaces;
    } else {
        // Typing starts after the wait even if a key is still held, as it always has.
        inject::wait_for_modifiers_released(keyboard, MODIFIER_WAIT);
    }
    // The foreground window is checked again before every batch: Alt+Tab or a click may have
    // brought another window to the front in the meantime.
    match inject::type_text(keyboard, &edit.text, target) {
        Ok(()) => applied.typed = edit.text.len(),
        Err(stop) => (applied.typed, applied.stop) = halted(stop),
    }
    applied
}

fn halted(stop: Stop) -> (usize, Option<Halt>) {
    match stop {
        Stop::TargetLost { typed } => (typed, Some(Halt::TargetLost)),
        Stop::Blocked { typed } => (typed, Some(Halt::Blocked)),
        Stop::KeysHeld { typed } => (typed, Some(Halt::KeysHeld)),
    }
}

impl Output {
    fn new(target: Option<WindowId>, dry_run: bool, live: bool) -> Self {
        Self::create(Arc::new(SendInputKeyboard), target, dry_run, live)
    }

    fn create(
        keyboard: Arc<dyn Keyboard>,
        target: Option<WindowId>,
        dry_run: bool,
        live: bool,
    ) -> Self {
        Self {
            target: target.filter(|&window| keyboard.is_typing_target(window)),
            keyboard,
            dry_run,
            live,
            words: false,
            committed: String::new(),
            pending: String::new(),
            interim: String::new(),
            typed: String::new(),
            error: None,
            typing_blocked: false,
        }
    }

    /// Live typing on the Claude route goes word by word; Codex and live typing off stay as they
    /// are (whole finals, or everything at the end).
    fn on_route(mut self, provider: Provider) -> Self {
        self.words = self.live && provider == Provider::Claude;
        self
    }

    /// The sentences mode types each final in one piece, as the Codex route does, instead of word
    /// by word.
    fn in_mode(mut self, mode: LiveMode) -> Self {
        self.words &= mode == LiveMode::Words;
        self
    }

    /// Adds a final result; returns false if it added nothing.
    fn add(&mut self, text: &str) -> bool {
        self.pending.clear();
        let piece = join_piece(&self.committed, text);
        if piece.is_empty() {
            return false;
        }
        self.committed.push_str(&piece);
        true
    }

    /// The route is done: an interim no final followed is the best result there is.
    fn close(&mut self) {
        if !self.pending.is_empty() {
            let pending = std::mem::take(&mut self.pending);
            self.add(&pending);
        }
    }

    /// The text this dictation wants in the window: the finals, then the current interim when
    /// typing word by word.
    fn desired(&self) -> String {
        let mut desired = self.committed.clone();
        desired.push_str(&join_piece(&self.committed, &self.pending));
        desired
    }

    /// Wanted but not typed: the wanted text after what it has in common with the typed text.
    fn untyped(&self) -> String {
        diff::edit(&self.typed, &self.desired()).text
    }

    /// One event of the route, on the live path: records it and types what live typing allows.
    /// Returns false when the overlay needs no update.
    async fn take(&mut self, event: Event) -> bool {
        match event {
            Event::Interim(text) => {
                if self.words {
                    self.pending.clone_from(&text);
                }
                self.interim = text;
            }
            Event::Final(text) => {
                if !self.add(&text) {
                    return false;
                }
                self.interim.clear();
            }
            Event::Error(message) => {
                self.error.get_or_insert(message);
                return false;
            }
        }
        self.type_live().await;
        true
    }

    /// True while live typing has text it could not type yet.
    fn holds_live_text(&self) -> bool {
        self.live && !self.typing_blocked && self.error.is_none() && self.typed != self.desired()
    }

    /// Live typing pauses while the target window is not active and catches up here.
    async fn type_live(&mut self) {
        if self.live && !self.typing_blocked && self.error.is_none() {
            if let Err(message) = self.flush().await {
                self.error.get_or_insert(message);
            }
        }
    }

    /// The target window if it is active right now; picks the target first if there is none yet.
    fn active_target(&mut self) -> Option<WindowId> {
        let foreground = self.keyboard.foreground();
        if self.target.is_none() && self.keyboard.is_typing_target(foreground) {
            self.target = Some(foreground);
        }
        self.target.filter(|&target| target == foreground)
    }

    /// Brings the target window from the typed to the wanted text while it stays active.
    async fn flush(&mut self) -> Result<Flush, String> {
        let desired = self.desired();
        if self.typed == desired {
            return Ok(Flush::Done);
        }
        let Some(target) = self.active_target() else {
            return Ok(Flush::Waiting);
        };
        let edit = diff::edit(&self.typed, &desired);
        if self.dry_run {
            self.typed = desired;
            return Ok(Flush::Done);
        }
        let keyboard = Arc::clone(&self.keyboard);
        let job = edit.clone();
        let applied = blocking(move || apply(keyboard.as_ref(), target, &job)).await?;
        diff::delete_back(&mut self.typed, applied.deleted);
        self.typed.push_str(&edit.text[..applied.typed]);
        match applied.stop {
            None => Ok(Flush::Done),
            Some(Halt::KeysHeld) => Ok(Flush::KeysHeld),
            Some(Halt::TargetLost) => Ok(Flush::Waiting),
            Some(Halt::Blocked) => {
                self.typing_blocked = true;
                Err(i18n::text(BLOCKED))
            }
        }
    }

    async fn press_enter(&mut self) -> Result<(), String> {
        let Some(target) = self.active_target() else {
            return Err(i18n::text(ENTER_TARGET_LOST));
        };
        let dry_run = self.dry_run;
        let keyboard = Arc::clone(&self.keyboard);
        let result = blocking(move || {
            if dry_run {
                return Ok(());
            }
            inject::wait_for_modifiers_released(keyboard.as_ref(), MODIFIER_WAIT);
            inject::press_enter(keyboard.as_ref(), target)
        })
        .await?;
        result.map_err(|stop| match stop {
            Stop::Blocked { .. } => i18n::text(BLOCKED),
            Stop::TargetLost { .. } => i18n::text(ENTER_TARGET_LOST),
            Stop::KeysHeld { .. } => i18n::text(KEYS_HELD),
        })
    }

    /// Waits until the target window is active, the deadline passes or the user presses the
    /// hotkey; returns true if the target is active.
    async fn wait_for_target(&mut self, deadline: Instant) -> bool {
        loop {
            if self.active_target().is_some() {
                return true;
            }
            if Instant::now() >= deadline || GIVE_UP_WAITING.load(Ordering::SeqCst) {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The overlay hint (a message key) while text waits for its window.
    fn waiting_notice(&self) -> &'static str {
        if self.target.is_some() {
            WAITING_FOR_TARGET
        } else {
            PICK_TARGET
        }
    }

    fn notice(&mut self) -> Option<&'static str> {
        let waiting = self.live && self.typed != self.desired() && self.active_target().is_none();
        waiting.then(|| self.waiting_notice())
    }

    /// The line the overlay shows under an error: the end of what was recognised but not typed.
    fn untyped_line(&self) -> Option<String> {
        let untyped = self.untyped();
        if untyped.is_empty() {
            return None;
        }
        let shown = tail(&untyped, UNTYPED_TAIL);
        let cut = if shown.len() < untyped.len() {
            "…"
        } else {
            ""
        };
        Some(i18n::text_with(
            "typing.notTyped",
            &[("text", &format!("{cut}{shown}"))],
        ))
    }
}

async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    // On the runtime the caller runs on (tauri's in the app), so a test's paused clock waits for it.
    tokio::task::spawn_blocking(job).await.map_err(|err| {
        eprintln!("typing task failed: {err}");
        i18n::text("error.unexpected")
    })
}

/// Waits for the next event of the route and handles it on the live path. While live text is held
/// back (the window inactive, or a correction waiting for modifier keys), it tries again every
/// RECHECK, so the text goes out as soon as it can, also in a pause without events. Returns
/// `None` once the route is done, otherwise whether the overlay needs an update.
async fn next_step(out: &mut Output, events: &mut UnboundedReceiver<Event>) -> Option<bool> {
    if !out.holds_live_text() {
        let event = events.recv().await?;
        return Some(out.take(event).await);
    }
    match tokio::time::timeout(RECHECK, events.recv()).await {
        Ok(event) => Some(out.take(event?).await),
        Err(_) => {
            let before = out.typed.clone();
            out.type_live().await;
            Some(out.typed != before || out.error.is_some())
        }
    }
}

async fn consume(
    app: AppHandle,
    session: u64,
    mut events: UnboundedReceiver<Event>,
    settings: Settings,
    mut out: Output,
    recording: Option<Recording>,
) {
    let provider = settings.provider;
    while let Some(update) = next_step(&mut out, &mut events).await {
        if out.error.is_some() {
            stop_capture(&app);
        }
        if !update {
            continue;
        }
        let notice = out.notice();
        let view = View::new(phase_name(&app), provider)
            .with_text(tail(&out.committed, OVERLAY_TAIL), out.interim.clone())
            .with_notice(notice);
        present(&app, view);
    }

    stop_capture(&app);
    out.close();
    // The whole text, as the clipboard gets it, also after a route error. Handed to the
    // recording's thread before the end waits for the window; whether it was saved is asked last.
    let saving = recording.map(|recording| recording.save_transcript(out.committed.clone()));
    let mut steps = Live {
        out: &mut out,
        deadline: Instant::now() + TARGET_GRACE,
        show_waiting: |out: &Output| show_waiting(&app, provider, out),
    };
    let notice = end(&mut steps, &settings, clipboard::SystemClipboard).await;
    let recording_saved = match saving {
        Some(saving) => saving.saved().await,
        None => true,
    };
    let notice = end_notice(notice, recording_saved);
    let error = out
        .error
        .take()
        .map(|message| (message, out.untyped_line()));
    finish(
        app,
        session,
        provider,
        error,
        notice,
        tail(&out.committed, OVERLAY_TAIL),
    )
    .await;
}

/// The steps that end a dictation once the route is done. A trait so tests can check their order
/// and conditions without typing into a real window.
trait Ending {
    /// The whole text, what is still held and any error so far.
    fn output(&self) -> &Output;
    /// Brings the window to the final text (typing what is still held, correcting with Backspace
    /// where needed), waiting for the target window if needed; records any error.
    async fn type_rest(&mut self);
    /// Presses Enter in the target window; records any error.
    async fn press_enter(&mut self);
}

/// Ends a dictation in this order: brings the window to the final text, presses Enter if that
/// setting is on, then puts the whole text into the clipboard once if that setting is on. Returns the overlay
/// notice (a message key) when the copy failed; what was typed and any error stay as they are.
async fn end(
    steps: &mut impl Ending,
    settings: &Settings,
    writer: impl clipboard::Writer + Send + 'static,
) -> Option<&'static str> {
    // Text recognised before a route error is still typed; Enter is not pressed then.
    steps.type_rest().await;
    let out = steps.output();
    if settings.press_enter && out.error.is_none() && !out.committed.is_empty() {
        steps.press_enter().await;
    }
    // The whole text as typed or meant to be typed, including text an error kept from being
    // typed. A dry run never touches the clipboard.
    let out = steps.output();
    if !settings.copy_to_clipboard || out.dry_run || out.committed.is_empty() {
        return None;
    }
    let text = out.committed.clone();
    let copied = blocking(move || {
        clipboard::write_with_retry(&writer, &text, Instant::now, std::thread::sleep)
    })
    .await
    .and_then(|result| result);
    match copied {
        Ok(()) => None,
        Err(cause) => {
            eprintln!("dictation not copied to the clipboard: {cause}");
            Some(NOT_COPIED)
        }
    }
}

/// The notice at the end of a dictation (a message key): a failed copy, otherwise a recording that
/// was not saved. The pill shows one notice; the copy concerns the text the user is about to paste.
fn end_notice(copy: Option<&'static str>, recording_saved: bool) -> Option<&'static str> {
    copy.or((!recording_saved).then_some(RECORDING_NOT_SAVED))
}

/// The real end of a dictation: types into the target window and tells the user (in the overlay,
/// through `show_waiting`) while it waits for that window.
struct Live<'a, W: Fn(&Output)> {
    out: &'a mut Output,
    /// The end gets TARGET_GRACE in total to find its window, also if it is lost while typing.
    deadline: Instant,
    show_waiting: W,
}

impl<W: Fn(&Output)> Ending for Live<'_, W> {
    fn output(&self) -> &Output {
        self.out
    }

    async fn type_rest(&mut self) {
        while !self.out.typing_blocked {
            match self.out.flush().await {
                Ok(Flush::Done) => break,
                Ok(Flush::Waiting) => {
                    (self.show_waiting)(self.out);
                    if !self.out.wait_for_target(self.deadline).await {
                        self.out.error.get_or_insert(i18n::text(TARGET_LOST));
                        break;
                    }
                }
                // The flush already waited for the keys; try again until the deadline or the
                // hotkey ends the wait.
                Ok(Flush::KeysHeld) => {
                    if Instant::now() >= self.deadline || GIVE_UP_WAITING.load(Ordering::SeqCst) {
                        self.out.error.get_or_insert(i18n::text(KEYS_HELD));
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                Err(message) => {
                    self.out.error.get_or_insert(message);
                    break;
                }
            }
        }
    }

    async fn press_enter(&mut self) {
        if self.out.active_target().is_none() {
            (self.show_waiting)(self.out);
            self.out.wait_for_target(self.deadline).await;
        }
        if let Err(message) = self.out.press_enter().await {
            self.out.error = Some(message);
        }
    }
}

/// Tells the user in the overlay that the end of the dictation waits for the target window.
fn show_waiting(app: &AppHandle, provider: Provider, out: &Output) {
    let view = View::new("finishing", provider)
        .with_text(tail(&out.committed, OVERLAY_TAIL), String::new())
        .with_notice(Some(out.waiting_notice()));
    present(app, view);
}

/// What the pill does when a dictation starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PillAtStart {
    Show,
    /// Switched off, but the error of the last dictation is still up.
    Hide,
    Leave,
}

fn pill_at_start(show_pill: bool, shown: bool) -> PillAtStart {
    if show_pill {
        PillAtStart::Show
    } else if shown {
        PillAtStart::Hide
    } else {
        PillAtStart::Leave
    }
}

/// Whether a view brings the pill up: one the user has to see, while the pill is not up.
fn brings_up(view: &View, shown: bool) -> bool {
    view.needs_user() && !shown
}

/// Sends a view to the pill. A view the user has to see (an error or a notice) brings the pill up
/// when it is switched off; it then stays up until the dictation ends.
fn present(app: &AppHandle, view: View) {
    let bring_up = brings_up(&view, overlay::is_shown());
    overlay::emit(app, view);
    if bring_up {
        overlay::show(app);
    }
}

/// Ends the session, shows the result or the error briefly, then hides the overlay
/// unless a new dictation has started in the meantime. An error comes with the line of untyped
/// text, if any; a notice (a failed copy) replaces the state label and keeps the rest as it is.
async fn finish(
    app: AppHandle,
    session: u64,
    provider: Provider,
    error: Option<(String, Option<String>)>,
    notice: Option<&'static str>,
    text: String,
) {
    let (view, linger) = match error {
        Some((message, untyped)) => (
            View::error(provider, message, untyped).with_notice(notice),
            Duration::from_millis(6_000),
        ),
        None => (
            View::new("done", provider)
                .with_text(text, String::new())
                .with_notice(notice),
            if notice.is_some() {
                NOTICE_LINGER
            } else {
                Duration::from_millis(700)
            },
        ),
    };
    // Emit before going idle, so a new session's first view always arrives after this one.
    present(&app, view);
    *lock(&app.state::<AppState>().phase) = Phase::Idle;
    tray::refresh(&app);
    tokio::time::sleep(linger).await;
    let idle = matches!(*lock(&app.state::<AppState>().phase), Phase::Idle);
    if idle && SESSION.load(Ordering::SeqCst) == session {
        overlay::hide(&app);
    }
}

/// The text to type for a new final result, with a separating space when needed.
pub fn join_piece(committed: &str, text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    if committed.is_empty() || committed.ends_with(char::is_whitespace) {
        text.to_owned()
    } else {
        format!(" {text}")
    }
}

/// The last `max_chars` characters (not bytes) of `text`.
pub fn tail(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    text.chars().skip(count.saturating_sub(max_chars)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pill_shows_at_the_start_only_when_switched_on() {
        assert_eq!(pill_at_start(true, false), PillAtStart::Show);
        assert_eq!(pill_at_start(true, true), PillAtStart::Show);
        // The error of the last dictation is still up: it goes, this dictation runs without it.
        assert_eq!(pill_at_start(false, true), PillAtStart::Hide);
        assert_eq!(pill_at_start(false, false), PillAtStart::Leave);
    }

    #[test]
    fn an_error_or_a_notice_brings_a_hidden_pill_up_and_nothing_else_does() {
        let error = View::error(Provider::Claude, "Keine Verbindung".to_owned(), None);
        assert!(brings_up(&error, false));
        assert!(!brings_up(&error, true));
        let waiting =
            View::new("finishing", Provider::Codex).with_notice(Some("overlay.switchBack"));
        assert!(brings_up(&waiting, false));
        let live =
            View::new("listening", Provider::Claude).with_text("Hallo".to_owned(), String::new());
        assert!(!brings_up(&live, false));
    }
    use std::sync::{Arc, Mutex};

    type Log = Arc<Mutex<Vec<String>>>;

    /// Records the end steps instead of typing; never calls into inject.rs.
    struct FakeEnding {
        out: Output,
        log: Log,
        /// Typing fails with this error and leaves the text held, as when the window was lost.
        typing_error: Option<String>,
    }

    impl Ending for FakeEnding {
        fn output(&self) -> &Output {
            &self.out
        }

        async fn type_rest(&mut self) {
            self.log.lock().unwrap().push("type".to_owned());
            match self.typing_error.take() {
                Some(message) => {
                    self.out.error.get_or_insert(message);
                }
                None => self.out.typed = self.out.desired(),
            }
        }

        async fn press_enter(&mut self) {
            self.log.lock().unwrap().push("enter".to_owned());
        }
    }

    /// A clipboard writer that records each attempt in the same log; never touches the real
    /// clipboard. A busy one fails every attempt, as if another app held the clipboard.
    #[derive(Clone)]
    struct FakeClipboard {
        log: Log,
        busy: bool,
    }

    impl clipboard::Writer for FakeClipboard {
        fn write_text(&self, text: &str) -> Result<(), String> {
            self.log.lock().unwrap().push(format!("copy {text}"));
            if self.busy {
                Err("held by another app".to_owned())
            } else {
                Ok(())
            }
        }
    }

    /// Runs the end of a dictation over `pieces` with the fakes; returns the log, the notice and
    /// the output afterwards.
    fn run_end(
        pieces: &[&str],
        settings: Settings,
        dry_run: bool,
        typing_error: Option<&str>,
        busy: bool,
    ) -> (Vec<String>, Option<&'static str>, Output) {
        let log = Log::default();
        let mut out = Output::new(None, dry_run, true);
        for piece in pieces {
            out.add(piece);
        }
        let mut steps = FakeEnding {
            out,
            log: log.clone(),
            typing_error: typing_error.map(str::to_owned),
        };
        let writer = FakeClipboard {
            log: log.clone(),
            busy,
        };
        let notice = tauri::async_runtime::block_on(end(&mut steps, &settings, writer));
        let entries = log.lock().unwrap().clone();
        (entries, notice, steps.out)
    }

    fn with(copy_to_clipboard: bool, press_enter: bool) -> Settings {
        Settings {
            copy_to_clipboard,
            press_enter,
            ..Settings::default()
        }
    }

    const PIECES: [&str; 2] = ["Hallo Welt.", "Zweiter Satz."];

    #[test]
    fn the_whole_text_is_copied_once_after_typing_and_enter() {
        let (log, notice, _) = run_end(&PIECES, with(true, true), false, None, false);
        assert_eq!(log, ["type", "enter", "copy Hallo Welt. Zweiter Satz."]);
        assert_eq!(notice, None);
    }

    #[test]
    fn without_enter_the_copy_follows_typing() {
        let (log, notice, _) = run_end(&PIECES, with(true, false), false, None, false);
        assert_eq!(log, ["type", "copy Hallo Welt. Zweiter Satz."]);
        assert_eq!(notice, None);
    }

    #[test]
    fn an_empty_dictation_is_not_copied() {
        let (log, notice, _) = run_end(&["  "], with(true, true), false, None, false);
        assert!(
            !log.iter().any(|entry| entry.starts_with("copy")),
            "the clipboard writer was called: {log:?}"
        );
        assert_eq!(notice, None);
    }

    #[test]
    fn nothing_is_copied_when_the_setting_is_off() {
        let (log, notice, _) = run_end(&PIECES, with(false, true), false, None, false);
        assert_eq!(log, ["type", "enter"]);
        assert_eq!(notice, None);
    }

    #[test]
    fn a_dry_run_never_copies() {
        let (log, notice, _) = run_end(&PIECES, with(true, true), true, None, false);
        assert_eq!(log, ["type", "enter"]);
        assert_eq!(notice, None);
    }

    #[test]
    fn text_an_error_kept_from_being_typed_is_copied_too() {
        let (log, notice, out) = run_end(
            &PIECES,
            with(true, true),
            false,
            Some("Window no longer active."),
            false,
        );
        // No Enter after an error, but the copy still holds the whole text.
        assert_eq!(log, ["type", "copy Hallo Welt. Zweiter Satz."]);
        assert_eq!(notice, None);
        assert_eq!(out.error.as_deref(), Some("Window no longer active."));
    }

    #[test]
    fn a_failed_copy_gives_the_notice_and_keeps_text_and_error() {
        let (log, notice, out) = run_end(
            &PIECES,
            with(true, false),
            false,
            Some("Window no longer active."),
            true,
        );
        assert_eq!(notice, Some(NOT_COPIED));
        let copies = log.iter().filter(|entry| entry.starts_with("copy")).count();
        // Real time here: how many attempts fit into the 500 ms depends on the system.
        assert!(
            copies > 1,
            "a busy clipboard is tried again before the notice: {log:?}"
        );
        assert_eq!(out.error.as_deref(), Some("Window no longer active."));
        assert_eq!(out.committed, "Hallo Welt. Zweiter Satz.");
        assert_eq!(out.untyped(), "Hallo Welt. Zweiter Satz.");
    }

    #[test]
    fn only_a_dictation_outside_a_dry_run_with_a_number_is_kept() {
        for (keep, expected) in [
            (0, None),
            (1, Some(1)),
            (5, Some(5)),
            (10, Some(10)),
            (20, Some(20)),
        ] {
            let settings = Settings {
                keep_recordings: keep,
                ..Settings::default()
            };
            assert_eq!(kept_recordings(&settings, false), expected, "{keep}");
            assert_eq!(
                kept_recordings(&settings, true),
                None,
                "{keep} in a dry run"
            );
        }
    }

    #[test]
    fn a_recording_that_was_not_saved_gives_a_notice_and_a_failed_copy_comes_first() {
        assert_eq!(end_notice(None, true), None);
        assert_eq!(end_notice(None, false), Some(RECORDING_NOT_SAVED));
        assert_eq!(end_notice(Some(NOT_COPIED), false), Some(NOT_COPIED));
        assert_eq!(end_notice(Some(NOT_COPIED), true), Some(NOT_COPIED));
    }

    #[test]
    fn first_piece_has_no_leading_space() {
        assert_eq!(join_piece("", "  Hallo Welt. "), "Hallo Welt.");
    }

    #[test]
    fn later_pieces_are_separated_by_one_space() {
        assert_eq!(join_piece("Hallo Welt.", "Wie geht's?"), " Wie geht's?");
        assert_eq!(join_piece("Hallo ", "Welt"), "Welt");
    }

    #[test]
    fn empty_results_type_nothing() {
        assert_eq!(join_piece("Hallo", "   "), "");
    }

    #[test]
    fn tail_counts_characters_not_bytes() {
        assert_eq!(tail("äöü", 2), "öü");
        assert_eq!(tail("ab", 5), "ab");
    }

    #[test]
    fn null_window_is_never_a_target() {
        assert_eq!(Output::new(Some(0), true, true).target, None);
    }

    #[test]
    fn long_untyped_text_is_shown_with_its_end() {
        let mut out = Output::new(None, true, true);
        out.add(&"a".repeat(UNTYPED_TAIL + 20));
        let described = out.untyped_line().unwrap_or_default();
        // Tests run in English: no test changes the app language.
        assert!(described.starts_with("Not typed: \"…a"));
        assert_eq!(described.matches('a').count(), UNTYPED_TAIL);
    }

    #[test]
    fn output_collects_and_reports_untyped_text() {
        let mut out = Output::new(None, true, true);
        assert!(out.add("Hallo Welt."));
        assert!(out.add("Zweiter Satz."));
        assert!(!out.add("  "));
        assert_eq!(out.committed, "Hallo Welt. Zweiter Satz.");
        assert_eq!(out.untyped(), "Hallo Welt. Zweiter Satz.");
        assert_eq!(
            out.untyped_line().as_deref(),
            Some("Not typed: \"Hallo Welt. Zweiter Satz.\"")
        );
        assert_eq!(Output::new(None, true, true).untyped_line(), None);
    }

    // Part A (2026-12-05): either key toggles; only a start depends on the key.

    #[test]
    fn the_second_key_while_idle_starts_with_its_own_microphone() {
        let (phase, action) = press(Phase::Idle, Hotkey::Second);
        assert!(matches!(
            phase,
            Phase::Starting {
                stop_requested: false
            }
        ));
        assert!(
            matches!(action, Press::Start(Hotkey::Second)),
            "the second key must start a dictation with the second microphone"
        );
        let (_, action) = press(Phase::Idle, Hotkey::First);
        assert!(matches!(action, Press::Start(Hotkey::First)));
    }

    #[test]
    fn either_key_stops_a_running_dictation() {
        for key in [Hotkey::First, Hotkey::Second] {
            let recording = Phase::Recording {
                capture: Capture::idle(),
                provider: Provider::Claude,
            };
            let (phase, action) = press(recording, key);
            assert!(matches!(phase, Phase::Finishing), "{key:?}");
            assert!(
                matches!(action, Press::Stop(_, Provider::Claude)),
                "{key:?}"
            );
            // Pressed while the microphone opens, the dictation stops as soon as it runs.
            let starting = Phase::Starting {
                stop_requested: false,
            };
            let (phase, action) = press(starting, key);
            assert!(
                matches!(
                    phase,
                    Phase::Starting {
                        stop_requested: true
                    }
                ),
                "{key:?}"
            );
            assert!(matches!(action, Press::Nothing), "{key:?}");
            let (phase, action) = press(Phase::Finishing, key);
            assert!(matches!(phase, Phase::Finishing), "{key:?}");
            assert!(matches!(action, Press::EndWait), "{key:?}");
        }
    }

    #[test]
    fn the_key_that_started_chooses_the_microphone_passed_to_capture() {
        let settings = Settings {
            microphone: Some("Desk (USB)".to_owned()),
            second_hotkey: "F9".to_owned(),
            second_microphone: Some("Headset (USB)".to_owned()),
            ..Settings::default()
        };
        let (_, action) = press(Phase::Idle, Hotkey::Second);
        let Press::Start(key) = action else {
            panic!("the second key did not start a dictation");
        };
        assert_eq!(settings.microphone_for(key), Some("Headset (USB)"));
    }

    // 2026-12-13 (spec c, D4): no dictation before the risk notice is accepted. The tray menu's
    // start item asks with the first key, so both keys cover all three ways in.

    /// AC-05: with the notice not accepted, neither key starts a dictation (the phase stays idle, so
    /// no microphone opens and no route runs); the settings window with the notice is asked for.
    #[test]
    fn before_the_notice_is_accepted_no_request_starts_a_dictation() {
        let settings = Settings::default();
        for key in [Hotkey::First, Hotkey::Second] {
            let (phase, action) = request(Phase::Idle, key, settings.has_accepted_notice());
            assert!(
                matches!(phase, Phase::Idle),
                "{key:?} started a dictation before the notice was accepted"
            );
            assert!(
                matches!(action, Press::ShowNotice),
                "{key:?} must ask for the settings window with the notice"
            );
        }
    }

    /// AC-08: once the notice is accepted, the next request starts a dictation, without a restart.
    #[test]
    fn once_the_notice_is_accepted_a_request_starts_a_dictation() {
        let accepted = Settings {
            notice_accepted: crate::settings::NOTICE_VERSION,
            ..Settings::default()
        };
        for key in [Hotkey::First, Hotkey::Second] {
            let (phase, action) = request(Phase::Idle, key, accepted.has_accepted_notice());
            assert!(
                matches!(
                    phase,
                    Phase::Starting {
                        stop_requested: false
                    }
                ),
                "{key:?} did not start after the notice was accepted"
            );
            assert!(
                matches!(action, Press::Start(started) if started == key),
                "{key:?} did not start a dictation"
            );
        }
    }
    // Part B (2026-12-05): word-by-word live typing on the Claude route, corrected with Backspace.

    use crate::inject::{INPUT, KEYEVENTF_UNICODE, VK_BACK, VK_RETURN};
    use crate::providers::claude;
    use crate::providers::claude::segments::{Segments, StreamId};
    use crate::providers::claude::streams::{
        self, StreamEvent, StreamEvents, StreamInput, Transport,
    };

    const TARGET: WindowId = 7;
    const OTHER: WindowId = 9;

    /// The target window's state as a fake keyboard sees it; it never sends real input.
    struct Window {
        text: String,
        foreground: WindowId,
        keys_held: bool,
        backspaces: usize,
        /// The next send accepts only this many events.
        accept_next: Option<usize>,
        /// After this many more sends, a modifier key goes down.
        keys_down_after: Option<usize>,
    }

    /// A keyboard that applies the events it is sent to a string, as a window would, and records
    /// every batch in the log ("type …", "bs N", "enter"). Backspace removes one scalar value, as
    /// the session assumes. Only whole key presses take effect.
    struct FakeKeyboard {
        window: Mutex<Window>,
        log: Log,
    }

    impl FakeKeyboard {
        fn new(log: &Log) -> Arc<Self> {
            Arc::new(Self {
                window: Mutex::new(Window {
                    text: String::new(),
                    foreground: TARGET,
                    keys_held: false,
                    backspaces: 0,
                    accept_next: None,
                    keys_down_after: None,
                }),
                log: log.clone(),
            })
        }

        fn text(&self) -> String {
            self.window.lock().unwrap().text.clone()
        }

        fn backspaces(&self) -> usize {
            self.window.lock().unwrap().backspaces
        }

        fn focus(&self, window: WindowId) {
            self.window.lock().unwrap().foreground = window;
        }

        fn hold_keys(&self, held: bool) {
            self.window.lock().unwrap().keys_held = held;
        }

        fn accept_next(&self, events: usize) {
            self.window.lock().unwrap().accept_next = Some(events);
        }

        fn keys_down_after(&self, sends: usize) {
            self.window.lock().unwrap().keys_down_after = Some(sends);
        }
    }

    impl Keyboard for FakeKeyboard {
        fn foreground(&self) -> WindowId {
            self.window.lock().unwrap().foreground
        }

        fn is_typing_target(&self, window: WindowId) -> bool {
            window != 0
        }

        fn modifiers_held(&self) -> bool {
            self.window.lock().unwrap().keys_held
        }

        fn send(&self, inputs: &[INPUT]) -> usize {
            let mut window = self.window.lock().unwrap();
            let accepted = window
                .accept_next
                .take()
                .unwrap_or(inputs.len())
                .min(inputs.len());
            // Whole key presses only: a key down counts once its key up landed too.
            let landed = &inputs[..accepted - accepted % 2];
            let mut units = Vec::new();
            let mut deleted = 0;
            let mut enter = false;
            for input in landed.chunks(2) {
                // SAFETY: the session only sends keyboard inputs.
                let ki = unsafe { input[0].Anonymous.ki };
                if ki.dwFlags & KEYEVENTF_UNICODE != 0 {
                    units.push(ki.wScan);
                } else if ki.wVk == VK_BACK {
                    deleted += 1;
                } else if ki.wVk == VK_RETURN {
                    enter = true;
                }
            }
            let typed: String = char::decode_utf16(units.iter().copied())
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect();
            diff::delete_back(&mut window.text, deleted);
            window.backspaces += deleted;
            window.text.push_str(&typed);
            let mut log = self.log.lock().unwrap();
            if deleted > 0 {
                log.push(format!("bs {deleted}"));
            }
            if !typed.is_empty() {
                log.push(format!("type {typed}"));
            }
            if enter {
                log.push("enter".to_owned());
            }
            drop(log);
            if let Some(sends) = window.keys_down_after.as_mut() {
                *sends = sends.saturating_sub(1);
                if *sends == 0 {
                    window.keys_held = true;
                    window.keys_down_after = None;
                }
            }
            accepted
        }

        fn pause(&self, _duration: Duration) {}
    }

    fn output(
        keyboard: &Arc<FakeKeyboard>,
        live: bool,
        provider: Provider,
        dry_run: bool,
    ) -> Output {
        let keyboard: Arc<dyn Keyboard> = keyboard.clone();
        Output::create(keyboard, Some(TARGET), dry_run, live).on_route(provider)
    }

    fn take(out: &mut Output, event: Event) {
        tauri::async_runtime::block_on(out.take(event));
    }

    fn interim(out: &mut Output, text: &str) {
        take(out, Event::Interim(text.to_owned()));
    }

    /// The end of the dictation as `consume` runs it, with the fakes and a deadline `grace`
    /// from now; returns the copy notice.
    fn finish_with(
        out: &mut Output,
        settings: &Settings,
        log: &Log,
        grace: Duration,
    ) -> Option<&'static str> {
        out.close();
        let mut steps = Live {
            out,
            deadline: Instant::now() + grace,
            show_waiting: |_: &Output| {},
        };
        let writer = FakeClipboard {
            log: log.clone(),
            busy: false,
        };
        tauri::async_runtime::block_on(end(&mut steps, settings, writer))
    }

    /// Stored server messages of the S1 probe (synthetic speech, invented text) and the
    /// Backspaces the S1 report counts for each when it is typed live and corrected (table
    /// "Backspaces to apply the rewrite (P0)", run 1).
    const STREAMS: [(&str, &str, usize); 4] = [
        (
            "de01_plain",
            include_str!("../tests/fixtures/claude-live/de01_plain.jsonl"),
            0,
        ),
        (
            "de02_agent",
            include_str!("../tests/fixtures/claude-live/de02_agent.jsonl"),
            410,
        ),
        (
            "de03_numbers",
            include_str!("../tests/fixtures/claude-live/de03_numbers.jsonl"),
            278,
        ),
        (
            "de07_agent_mixed",
            include_str!("../tests/fixtures/claude-live/de07_agent_mixed.jsonl"),
            401,
        ),
    ];

    /// The events one stored server text frame of stream `id` gives, as the dictation handles it.
    fn server_text(segments: &mut Segments, id: StreamId, raw: &str) -> Vec<Event> {
        match claude::stream_event(raw) {
            Some(StreamEvent::Text { text, is_final }) => segments.text(id, text, is_final),
            Some(StreamEvent::Endpoint) => {
                segments.endpoint(id);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// What a replay saw.
    struct Replay {
        /// The window text and the Backspaces sent when the client sent CloseStream.
        at_stop: (String, usize),
        /// The last interim before CloseStream, as the session joins it (trimmed).
        last_interim_before_stop: String,
        /// The text of the stream's last TranscriptText message: Claude's final transcript.
        final_text: String,
    }

    /// Feeds a stored stream through the Claude client's message handling and the session's live
    /// path, checking after every event that the window holds exactly what the session counts as
    /// typed. Ends the dictation as `consume` does.
    fn replay(
        name: &str,
        stream: &str,
        out: &mut Output,
        keyboard: &FakeKeyboard,
        log: &Log,
    ) -> Replay {
        let mut segments = Segments::default();
        segments.begin(0);
        let mut at_stop = None;
        let mut last_interim = String::new();
        let mut last_interim_before_stop = String::new();
        let mut final_text = String::new();
        for line in stream.lines() {
            let entry: serde_json::Value = serde_json::from_str(line).unwrap();
            if entry.get("close_stream").is_some() {
                at_stop = Some((keyboard.text(), keyboard.backspaces()));
                last_interim_before_stop = last_interim.trim().to_owned();
                continue;
            }
            let raw = entry["raw"].as_str().unwrap();
            let message: serde_json::Value = serde_json::from_str(raw).unwrap();
            if message["type"] == "TranscriptText" {
                final_text = message["data"].as_str().unwrap().to_owned();
            }
            for event in server_text(&mut segments, 0, raw) {
                if let Event::Interim(text) = &event {
                    last_interim.clone_from(text);
                }
                take(out, event);
            }
            // A dry run counts the text as typed without sending it.
            if !out.dry_run {
                assert_eq!(
                    keyboard.text(),
                    out.typed,
                    "{name}: window and typed text differ"
                );
            }
        }
        for event in segments.end_all() {
            take(out, event);
        }
        finish_with(out, &Settings::default(), log, TARGET_GRACE);
        // A dry run counts the text as typed without sending it.
        if !out.dry_run {
            assert_eq!(
                keyboard.text(),
                out.typed,
                "{name}: window and typed text differ at the end"
            );
        }
        Replay {
            at_stop: at_stop.expect("the stream has a CloseStream marker"),
            last_interim_before_stop,
            final_text,
        }
    }

    #[test]
    fn stored_claude_streams_are_typed_word_by_word_and_end_on_the_final_text() {
        for (name, stream, s1_backspaces) in STREAMS {
            let log = Log::default();
            let keyboard = FakeKeyboard::new(&log);
            let mut out = output(&keyboard, true, Provider::Claude, false);
            let replay = replay(name, stream, &mut out, &keyboard, &log);
            let (text_at_stop, backspaces_at_stop) = replay.at_stop;
            assert_eq!(
                backspaces_at_stop, 0,
                "{name}: no Backspace before CloseStream"
            );
            assert_eq!(
                text_at_stop, replay.last_interim_before_stop,
                "{name}: every word recognised before the stop is typed by then"
            );
            assert_eq!(
                keyboard.text(),
                replay.final_text,
                "{name}: the window ends on the final text"
            );
            assert_eq!(
                keyboard.backspaces(),
                s1_backspaces,
                "{name}: Backspaces as counted in S1"
            );
        }
    }

    #[test]
    fn a_dry_run_replay_sends_nothing() {
        let (name, stream, _) = STREAMS[1];
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, true, Provider::Claude, true);
        let replay = replay(name, stream, &mut out, &keyboard, &log);
        assert!(
            log.lock().unwrap().is_empty(),
            "a dry run typed: {:?}",
            log.lock().unwrap()
        );
        assert_eq!(keyboard.text(), "");
        assert_eq!(keyboard.backspaces(), 0);
        assert!(!replay.final_text.is_empty());
    }

    /// Types "Für den Test" live, as interims arrive.
    fn typed_live(keyboard: &Arc<FakeKeyboard>) -> Output {
        let mut out = output(keyboard, true, Provider::Claude, false);
        for text in ["Für", "Für den", "Für den Test"] {
            interim(&mut out, text);
        }
        assert_eq!(keyboard.text(), "Für den Test");
        out
    }

    fn entries(log: &Log) -> Vec<String> {
        log.lock().unwrap().clone()
    }

    #[test]
    fn an_inactive_window_gets_nothing_and_one_flush_catches_up() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, true, Provider::Claude, false);
        interim(&mut out, "Für");
        interim(&mut out, "Für den");
        keyboard.focus(OTHER);
        interim(&mut out, "Für den Test");
        interim(&mut out, "Führ den Test.");
        assert_eq!(
            entries(&log),
            ["type Für", "type  den"],
            "nothing while inactive"
        );
        keyboard.focus(TARGET);
        take(&mut out, Event::Final("Führ den Test.".to_owned()));
        assert_eq!(
            entries(&log),
            ["type Für", "type  den", "bs 5", "type hr den Test."],
            "one flush applies the whole difference"
        );
        assert_eq!(keyboard.text(), "Führ den Test.");
    }

    #[test]
    fn held_modifier_keys_hold_back_backspace() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = typed_live(&keyboard);
        keyboard.hold_keys(true);
        interim(&mut out, "Führ den Test.");
        assert!(
            !entries(&log).iter().any(|entry| entry.starts_with("bs")),
            "Backspace sent while a modifier key was held: {:?}",
            entries(&log)
        );
        assert_eq!(
            keyboard.text(),
            "Für den Test",
            "nothing typed before the correction"
        );
        keyboard.hold_keys(false);
        take(&mut out, Event::Final("Führ den Test.".to_owned()));
        assert_eq!(entries(&log)[3..], ["bs 10", "type hr den Test."]);
        assert_eq!(keyboard.text(), "Führ den Test.");
    }

    #[test]
    fn keys_still_held_at_the_end_send_no_backspace_and_report_it() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = typed_live(&keyboard);
        keyboard.hold_keys(true);
        take(&mut out, Event::Final("Führ den Test.".to_owned()));
        finish_with(&mut out, &with(false, true), &log, Duration::ZERO);
        assert_eq!(entries(&log), ["type Für", "type  den", "type  Test"]);
        assert_eq!(out.error.as_deref(), Some(i18n::text(KEYS_HELD).as_str()));
    }

    #[test]
    fn a_window_lost_for_good_gets_no_backspace_and_the_untyped_tail_is_reported() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = typed_live(&keyboard);
        keyboard.focus(OTHER);
        interim(&mut out, "Führ den Test.");
        take(&mut out, Event::Final("Führ den Test.".to_owned()));
        finish_with(&mut out, &with(false, true), &log, Duration::ZERO);
        assert_eq!(
            entries(&log),
            ["type Für", "type  den", "type  Test"],
            "no Backspace, no Enter"
        );
        assert_eq!(out.error.as_deref(), Some(i18n::text(TARGET_LOST).as_str()));
        // Tests run in English: no test changes the app language.
        assert_eq!(
            out.untyped_line().as_deref(),
            Some("Not typed: \"hr den Test.\"")
        );
    }

    #[test]
    fn the_end_corrects_to_the_final_text_then_presses_enter_then_copies() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = typed_live(&keyboard);
        // The rewrite after the stop arrives while another window is in front.
        keyboard.focus(OTHER);
        interim(&mut out, "Führ den Test.");
        take(&mut out, Event::Final("Führ den Test.".to_owned()));
        keyboard.focus(TARGET);
        let notice = finish_with(&mut out, &with(true, true), &log, TARGET_GRACE);
        assert_eq!(
            entries(&log),
            [
                "type Für",
                "type  den",
                "type  Test",
                "bs 10",
                "type hr den Test.",
                "enter",
                "copy Führ den Test."
            ]
        );
        assert_eq!(notice, None);
    }

    #[test]
    fn no_enter_after_a_route_error_and_the_recognised_text_stays() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, true, Provider::Claude, false);
        interim(&mut out, "Hallo");
        interim(&mut out, "Hallo Welt");
        // claude::run sends the error, then the text recognised so far as the final.
        take(&mut out, Event::Error("Connection lost.".to_owned()));
        take(&mut out, Event::Final("Hallo Welt".to_owned()));
        finish_with(&mut out, &with(true, true), &log, TARGET_GRACE);
        assert_eq!(
            entries(&log),
            ["type Hallo", "type  Welt", "copy Hallo Welt"]
        );
        assert_eq!(keyboard.text(), "Hallo Welt");
        assert_eq!(out.error.as_deref(), Some("Connection lost."));
    }

    #[test]
    fn the_codex_route_still_types_whole_finals() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, true, Provider::Codex, false);
        interim(&mut out, "Hallo");
        assert!(
            entries(&log).is_empty(),
            "an interim was typed: {:?}",
            entries(&log)
        );
        take(&mut out, Event::Final("Hallo Welt.".to_owned()));
        interim(&mut out, "Zweiter");
        take(&mut out, Event::Final("Zweiter Satz.".to_owned()));
        finish_with(&mut out, &with(false, true), &log, TARGET_GRACE);
        assert_eq!(
            entries(&log),
            ["type Hallo Welt.", "type  Zweiter Satz.", "enter"]
        );
    }

    #[test]
    fn with_live_typing_off_claude_types_once_at_the_end() {
        let (name, stream, _) = STREAMS[1];
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, false, Provider::Claude, false);
        let replay = replay(name, stream, &mut out, &keyboard, &log);
        assert_eq!(
            replay.at_stop,
            (String::new(), 0),
            "nothing typed while speaking"
        );
        // One flush at the end: only typing (in batches of 32 characters), no Backspace, and
        // together exactly the final text.
        let log = entries(&log);
        assert!(
            log.iter().all(|entry| entry.starts_with("type ")),
            "{log:?}"
        );
        let typed: String = log.iter().map(|entry| &entry["type ".len()..]).collect();
        assert_eq!(typed, replay.final_text);
    }
    // N4b (2026-12-05): modifier keys between Backspace batches, partly accepted batches, held
    // text typed in a pause.

    /// Types a sentence of more than 32 characters live, so a correction from its start needs
    /// two Backspace batches.
    fn long_sentence_typed_live(keyboard: &Arc<FakeKeyboard>) -> Output {
        let mut out = output(keyboard, true, Provider::Claude, false);
        for text in [
            "Für",
            "Für zuerst",
            "Für zuerst npm-install",
            "Für zuerst npm-install aus und danach npm-run-test.",
        ] {
            interim(&mut out, text);
        }
        out
    }

    const REWRITE: &str = "Führ zuerst npm install aus und danach npm run test.";

    #[test]
    fn a_modifier_key_going_down_mid_correction_stops_backspace_and_keeps_typed_exact() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = long_sentence_typed_live(&keyboard);
        let before = entries(&log).len();
        keyboard.keys_down_after(1);
        interim(&mut out, REWRITE);
        assert_eq!(
            entries(&log)[before..],
            ["bs 32"],
            "nothing more after the key went down"
        );
        assert_eq!(keyboard.text(), out.typed);
        // Released: the next flush continues from what is really in the window.
        keyboard.hold_keys(false);
        take(&mut out, Event::Final(REWRITE.to_owned()));
        assert_eq!(keyboard.text(), REWRITE);
        assert_eq!(keyboard.text(), out.typed);
        assert_eq!(
            keyboard.backspaces(),
            49,
            "each typed character deleted once"
        );
    }

    #[test]
    fn a_partly_accepted_typing_batch_is_counted_exactly() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, true, Provider::Claude, false);
        keyboard.accept_next(6);
        interim(&mut out, "Hallo Welt");
        assert_eq!(keyboard.text(), "Hal");
        assert_eq!(out.typed, "Hal", "typed holds what landed");
        assert_eq!(out.error.as_deref(), Some(i18n::text(BLOCKED).as_str()));
        assert_eq!(out.untyped(), "lo Welt");
    }

    #[test]
    fn a_partly_accepted_backspace_batch_is_counted_exactly() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = typed_live(&keyboard);
        keyboard.accept_next(8);
        interim(&mut out, "Führ den Test.");
        assert_eq!(keyboard.text(), "Für den ", "4 of 10 Backspaces landed");
        assert_eq!(out.typed, keyboard.text());
    }

    /// Runs one step of the dictation loop, or gives up after a second of (paused) time.
    async fn step_within_a_second(out: &mut Output, events: &mut UnboundedReceiver<Event>) {
        let _ = tokio::time::timeout(Duration::from_secs(1), next_step(out, events)).await;
    }

    #[tokio::test(start_paused = true)]
    async fn held_text_is_typed_in_a_pause_once_the_window_is_back() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, true, Provider::Claude, false);
        let (events_tx, mut events) = mpsc::unbounded_channel();
        keyboard.focus(OTHER);
        events_tx
            .send(Event::Interim("Hallo Welt".to_owned()))
            .unwrap();
        assert_eq!(next_step(&mut out, &mut events).await, Some(true));
        assert_eq!(
            keyboard.text(),
            "",
            "nothing while another window is in front"
        );
        keyboard.focus(TARGET);
        // A pause: no event arrives and the route is still running.
        let started = tokio::time::Instant::now();
        step_within_a_second(&mut out, &mut events).await;
        assert_eq!(keyboard.text(), "Hallo Welt");
        assert!(started.elapsed() <= RECHECK, "typed within one re-check");
        drop(events_tx);
    }

    #[tokio::test(start_paused = true)]
    async fn a_correction_held_by_modifier_keys_goes_out_in_a_pause_once_they_are_released() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, true, Provider::Claude, false);
        let (events_tx, mut events) = mpsc::unbounded_channel();
        for text in ["Für", "Für den", "Für den Test"] {
            events_tx.send(Event::Interim(text.to_owned())).unwrap();
            next_step(&mut out, &mut events).await;
        }
        assert_eq!(keyboard.text(), "Für den Test");
        keyboard.hold_keys(true);
        events_tx
            .send(Event::Interim("Führ den Test.".to_owned()))
            .unwrap();
        assert_eq!(next_step(&mut out, &mut events).await, Some(true));
        assert_eq!(
            keyboard.text(),
            "Für den Test",
            "no Backspace while a key is held"
        );
        keyboard.hold_keys(false);
        step_within_a_second(&mut out, &mut events).await;
        assert_eq!(keyboard.text(), "Führ den Test.");
        assert_eq!(out.typed, keyboard.text());
        drop(events_tx);
    }

    // N1 (2026-12-08): one stream per sentence on the Claude route, replayed from the S2 logs.

    /// Stored tee runs of the S2 probe (synthetic speech, invented text), the Backspaces the S2
    /// report counts for each in the word-by-word mode, and S2's segment finals (trimmed).
    const SEGMENT_RUNS: [(&str, &str, usize, &[&str]); 2] = [
        (
            "de11_dictation_agent",
            include_str!("../tests/fixtures/claude-segments/de11_dictation_agent.jsonl"),
            99,
            &[
                "Also, ich möchte, dass du dir quasi die Einstellungsseite nochmal anschaust, weil da halt der Speichernknopf manchmal nicht reagiert, und zwar vor allem dann, wenn man vorher die Sprache umgestellt hat.",
                "Schau dir bitte zuerst an, wo der Zustand gespeichert wird, also sozusagen die Stelle, an der das Formular seine Werte hält.",
                "Ich glaube, da wird irgendwas doppelt gesetzt, aber sicher bin ich mir halt nicht.",
                "Wenn du die Ursache gefunden hast, dann schreib erstmal einen Test, der rot ist, und dann machst du ihn grün, und bitte nicht einfach irgendwo eine Verzögerung einbauen, das ist quasi keine Lösung.",
                "Und dann, also wenn das läuft.",
                "Prüf bitte noch, ob das Fenster beim Schließen die Werte behält, weil das hatten wir sozusagen schon mal kaputt.",
                "Kannst du mir am Ende kurz sagen, welche Dateien du geändert hast?",
                "Und halt keine neuen Abhängigkeiten, das ist mir wichtig.",
            ],
        ),
        (
            "de12_dictation_note",
            include_str!("../tests/fixtures/claude-segments/de12_dictation_note.jsonl"),
            0,
            &[
                "Also, kurze Info zum Umzug der Abteilung, das wird jetzt doch erst im Frühjahr passieren, weil die neuen Räume halt noch nicht fertig sind und der Boden quasi nochmal gemacht werden muss.",
                "Wir müssen bis Ende des Monats wissen, wer welche Möbel mitnehmen will, und zwar am besten in einer einfachen Liste.",
                "Die Liste liegt sozusagen schon im gemeinsamen Ordner, ihr müsst halt nur eure Namen und die Sachen eintragen.",
                "Ach so, und die Drucker bleiben hier, die werden nicht mitgenommen.",
                "Wer braucht eigentlich noch einen zweiten Bildschirm?",
                "Wenn jemand Fragen hat, dann einfach bei mir melden oder halt direkt bei der Hausverwaltung anrufen, die wissen da quasi besser Bescheid als ich, weil die das ja auch planen.",
                "Ich schreibe nächste Woche nochmal eine Erinnerung, und dann sehen wir weiter.",
            ],
        ),
    ];

    /// Feeds a stored per-sentence run through the segment joining and the session's live path,
    /// checking after every event that the window holds exactly what the session counts as typed,
    /// and with `finals_only` that it holds exactly the finals so far (each sentence typed at its
    /// final, nothing of the next one before). Ends the dictation as `consume` does; returns the
    /// finals the session was given.
    fn replay_segments(
        name: &str,
        run: &str,
        out: &mut Output,
        keyboard: &FakeKeyboard,
        log: &Log,
        finals_only: bool,
    ) -> Vec<String> {
        let mut segments = Segments::default();
        let mut current: StreamId = 0;
        let mut finals = Vec::new();
        let mut pass_on = |out: &mut Output, events: Vec<Event>| {
            for event in events {
                if let Event::Final(text) = &event {
                    finals.push(text.clone());
                }
                let is_final = matches!(event, Event::Final(_));
                take(out, event);
                assert_eq!(
                    keyboard.text(),
                    out.typed,
                    "{name}: window and typed text differ"
                );
                if finals_only {
                    let so_far: Vec<&str> = finals.iter().map(String::as_str).collect();
                    assert_eq!(
                        keyboard.text(),
                        joined(&so_far),
                        "{name}: after {} final(s) and a {} event the window holds exactly the finals so far",
                        so_far.len(),
                        if is_final { "final" } else { "non-final" }
                    );
                }
            }
        };
        pass_on(out, segments.begin(current));
        for line in run.lines() {
            let entry: serde_json::Value = serde_json::from_str(line).unwrap();
            let stream = || entry["stream"].as_u64().unwrap() as StreamId;
            if let Some(spare) = entry["spare"].as_u64() {
                segments.watch(spare as StreamId);
            } else if let Some(discarded) = entry["discard"].as_u64() {
                segments.forget(discarded as StreamId);
            } else if let Some(raw) = entry["raw"].as_str() {
                let events = server_text(&mut segments, stream(), raw);
                pass_on(out, events);
            } else if entry["closed"] == true {
                let events = segments.end(stream());
                pass_on(out, events);
            } else if let Some(cut) = entry.get("cut") {
                let from = cut["from"].as_u64().unwrap() as StreamId;
                current = cut["to"].as_u64().unwrap() as StreamId;
                segments.cut(from, cut["tee"] == true);
                let events = segments.begin(current);
                pass_on(out, events);
            } else if entry["stop"] == true {
                segments.cut(current, false);
            }
        }
        pass_on(out, segments.end_all());
        finish_with(out, &Settings::default(), log, TARGET_GRACE);
        assert_eq!(
            keyboard.text(),
            out.typed,
            "{name}: window and typed text differ at the end"
        );
        finals
    }

    fn joined(pieces: &[&str]) -> String {
        pieces.iter().fold(String::new(), |mut text, piece| {
            text.push_str(&join_piece(&text, piece));
            text
        })
    }

    #[test]
    fn stored_sentence_streams_are_typed_word_by_word_and_each_sentence_corrected_once() {
        for (name, run, s2_backspaces, s2_finals) in SEGMENT_RUNS {
            let log = Log::default();
            let keyboard = FakeKeyboard::new(&log);
            let mut out = output(&keyboard, true, Provider::Claude, false).in_mode(LiveMode::Words);
            let finals = replay_segments(name, run, &mut out, &keyboard, &log, false);
            assert_eq!(
                finals, s2_finals,
                "{name}: the trimmed segment finals, in order"
            );
            assert_eq!(
                keyboard.text(),
                joined(s2_finals),
                "{name}: the window ends on the joined segment finals"
            );
            assert_eq!(
                keyboard.backspaces(),
                s2_backspaces,
                "{name}: Backspaces as counted in S2"
            );
        }
    }

    #[test]
    fn stored_sentence_streams_in_the_sentences_mode_type_each_final_once_without_backspace() {
        for (name, run, _, s2_finals) in SEGMENT_RUNS {
            let log = Log::default();
            let keyboard = FakeKeyboard::new(&log);
            let mut out =
                output(&keyboard, true, Provider::Claude, false).in_mode(LiveMode::Sentences);
            let finals = replay_segments(name, run, &mut out, &keyboard, &log, true);
            assert_eq!(finals, s2_finals, "{name}: every segment final, in order");
            assert_eq!(keyboard.backspaces(), 0, "{name}: no Backspace");
            let entries = entries(&log);
            assert!(
                entries.iter().all(|entry| entry.starts_with("type ")),
                "{name}: only typing: {entries:?}"
            );
            // Typing goes out in batches of 32 characters; together the batches are the finals,
            // each once and in order.
            let typed: String = entries
                .iter()
                .map(|entry| &entry["type ".len()..])
                .collect();
            assert_eq!(typed, joined(s2_finals), "{name}");
            assert_eq!(keyboard.text(), joined(s2_finals), "{name}");
        }
    }

    #[test]
    fn the_sentences_mode_types_no_interim() {
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, true, Provider::Claude, false).in_mode(LiveMode::Sentences);
        interim(&mut out, "Hallo");
        interim(&mut out, "Hallo Welt");
        assert!(
            entries(&log).is_empty(),
            "an interim was typed: {:?}",
            entries(&log)
        );
        assert_eq!(
            out.interim, "Hallo Welt",
            "the overlay still shows the interim"
        );
        take(&mut out, Event::Final("Hallo Welt.".to_owned()));
        assert_eq!(entries(&log), ["type Hallo Welt."]);
    }

    // N1 (2026-12-08): live check of the per-sentence streams (AC-08), synthetic speech only.

    /// A transport that passes everything through to the real one and records it with times.
    struct Recording<T> {
        inner: T,
        log: Arc<Mutex<Vec<serde_json::Value>>>,
        start: Instant,
    }

    fn ms_since(start: Instant) -> f64 {
        let now = Instant::now();
        let ms = if now >= start {
            now.duration_since(start).as_secs_f64()
        } else {
            -start.duration_since(now).as_secs_f64()
        };
        (ms * 10_000.0).round() / 10.0
    }

    impl<T: Transport> Transport for Recording<T> {
        fn open(
            &self,
            id: StreamId,
            mut input: UnboundedReceiver<StreamInput>,
            events: StreamEvents,
        ) {
            let (start, log) = (self.start, Arc::clone(&self.log));
            let record = move |kind: &str, data: serde_json::Value| {
                log.lock().unwrap().push(serde_json::json!({
                    "t_ms": ms_since(start), "stream": id, "kind": kind, "data": data
                }));
            };
            record("open", serde_json::Value::Null);
            let (input_tx, input_rx) = mpsc::unbounded_channel();
            let (events_tx, mut events_rx) = mpsc::unbounded_channel();
            self.inner.open(id, input_rx, events_tx);
            let record_input = record.clone();
            tauri::async_runtime::spawn(async move {
                let mut chunks = 0;
                while let Some(next) = input.recv().await {
                    match &next {
                        StreamInput::Audio(_) => {
                            chunks += 1;
                            if chunks == 1 {
                                record_input("first_audio", serde_json::Value::Null);
                            }
                        }
                        StreamInput::Finish => record_input("finish", chunks.into()),
                    }
                    let _ = input_tx.send(next);
                }
                record_input("dropped", chunks.into());
            });
            tauri::async_runtime::spawn(async move {
                while let Some((id, event)) = events_rx.recv().await {
                    record("event", serde_json::Value::String(format!("{event:?}")));
                    let _ = events.send((id, event));
                }
            });
        }
    }

    fn wav_samples(path: &str) -> Vec<i16> {
        let bytes = std::fs::read(path).expect("wav not readable");
        let data = bytes
            .windows(4)
            .position(|w| w == b"data")
            .expect("no data chunk")
            + 8;
        let (pairs, _) = bytes[data..].as_chunks::<2>();
        pairs.iter().map(|&pair| i16::from_le_bytes(pair)).collect()
    }

    /// Streams a 16 kHz mono WAV at real-time pace in 10 ms chunks through the real Claude streams
    /// (one per sentence) and the session's word-by-word path with the fake keyboard, and writes
    /// every stream and session event with its time to a JSONL file.
    /// Run with: TRANSCRIBBER_TEST_WAV=<wav> TRANSCRIBBER_LIVE_LOG=<jsonl>
    /// cargo test -- --ignored live_claude_sentence_streams
    #[test]
    #[ignore]
    fn live_claude_sentence_streams() {
        let wav = std::env::var("TRANSCRIBBER_TEST_WAV").expect("TRANSCRIBBER_TEST_WAV not set");
        let path = std::env::var("TRANSCRIBBER_LIVE_LOG").expect("TRANSCRIBBER_LIVE_LOG not set");
        let samples = wav_samples(&wav);
        let log = Log::default();
        let keyboard = FakeKeyboard::new(&log);
        let mut out = output(&keyboard, true, Provider::Claude, false).in_mode(LiveMode::Words);
        let records = Arc::new(Mutex::new(Vec::new()));
        let transport = claude::VoiceSocket::new("de".to_owned()).expect("Claude login");
        let start = Instant::now() + Duration::from_millis(1_000);
        let recording = Recording {
            inner: transport,
            log: Arc::clone(&records),
            start,
        };
        let session_records = Arc::clone(&records);
        let session = |out: &Output, event: &Event| {
            let (kind, text) = match event {
                Event::Interim(text) => ("interim", text),
                Event::Final(text) => ("final", text),
                Event::Error(text) => ("error", text),
            };
            session_records.lock().unwrap().push(serde_json::json!({
                "t_ms": ms_since(start), "kind": kind, "text": text, "typed": out.typed
            }));
        };
        tauri::async_runtime::block_on(async {
            let (audio_tx, audio_rx) = mpsc::unbounded_channel();
            let (event_tx, mut events) = mpsc::unbounded_channel();
            let dictation =
                tauri::async_runtime::spawn(streams::run(recording, audio_rx, event_tx, true));
            // The streams connect during the first second, as the app's do while the overlay opens.
            let start = tokio::time::Instant::from_std(start);
            for (index, chunk) in samples.chunks(160).enumerate() {
                tokio::time::sleep_until(start + Duration::from_millis(index as u64 * 10)).await;
                let _ = audio_tx.send(chunk.to_vec());
                while let Ok(event) = events.try_recv() {
                    out.take(event.clone()).await;
                    session(&out, &event);
                }
            }
            drop(audio_tx);
            while let Some(event) = events.recv().await {
                out.take(event.clone()).await;
                session(&out, &event);
            }
            let _ = dictation.await;
        });
        finish_with(&mut out, &Settings::default(), &log, TARGET_GRACE);
        let summary = serde_json::json!({
            "kind": "summary", "wav": wav, "audio_ms": samples.len() as f64 / 16.0,
            "window": keyboard.text(), "backspaces": keyboard.backspaces(),
            "window_equals_typed": keyboard.text() == out.typed, "error": out.error,
        });
        let mut lines: Vec<String> = records
            .lock()
            .unwrap()
            .iter()
            .map(serde_json::Value::to_string)
            .collect();
        lines.push(summary.to_string());
        std::fs::write(&path, lines.join("\n") + "\n").expect("log not written");
        println!("{summary}");
        assert!(out.error.is_none(), "the dictation failed: {:?}", out.error);
    }
}
