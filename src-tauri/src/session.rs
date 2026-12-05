//! One dictation: hotkey → capture → route → typing → optional Enter → optional copy to the
//! clipboard.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tokio::sync::mpsc::{self, UnboundedReceiver};

use crate::audio::{self, Capture};
use crate::clipboard;
use crate::i18n;
use crate::inject::{self, Stop, WindowId};
use crate::overlay::{self, View};
use crate::providers::{claude, codex, Event};
use crate::settings::{Provider, Settings};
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
const WAITING_FOR_TARGET: &str = "overlay.switchBack";
const PICK_TARGET: &str = "overlay.pickTarget";
const NOT_COPIED: &str = "overlay.notCopied";
/// How long the overlay stays after a dictation that ended with a notice instead of an error, so
/// the notice can be read.
const NOTICE_LINGER: Duration = Duration::from_millis(4_000);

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

/// Hotkey handler: start when idle, stop when starting or recording, ignore while finishing.
pub fn toggle(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut phase = lock(&state.phase);
    match std::mem::replace(&mut *phase, Phase::Finishing) {
        Phase::Idle => {
            *phase = Phase::Starting {
                stop_requested: false,
            };
            drop(phase);
            // Text only ever goes into the window that was active when the dictation started.
            let target = Some(inject::foreground_window());
            let app = app.clone();
            // Opening the microphone can take a moment; keep the event loop free.
            std::thread::spawn(move || start(app, target));
        }
        Phase::Starting { .. } => {
            *phase = Phase::Starting {
                stop_requested: true,
            }
        }
        Phase::Recording { capture, provider } => {
            drop(phase);
            capture.stop();
            overlay::emit(app, View::new("finishing", provider));
        }
        // Pressing the hotkey while the end of a dictation waits for its window ends the wait.
        Phase::Finishing => GIVE_UP_WAITING.store(true, Ordering::SeqCst),
    }
}

fn start(app: AppHandle, target: Option<WindowId>) {
    let session = SESSION.fetch_add(1, Ordering::SeqCst) + 1;
    GIVE_UP_WAITING.store(false, Ordering::SeqCst);
    let state = app.state::<AppState>();
    let settings = lock(&state.settings).clone();
    let dry_run = state.dry_run;
    let provider = settings.provider;
    overlay::emit(
        &app,
        View::new("listening", provider).with_text(String::new(), String::new()),
    );
    overlay::show(&app);

    let (audio_tx, audio_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = mpsc::unbounded_channel();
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
    let capture = match audio::start(settings.microphone.as_deref(), audio_tx, on_level, on_error) {
        Ok(capture) => capture,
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

    match provider {
        Provider::Claude => {
            tauri::async_runtime::spawn(claude::run(audio_rx, event_tx, settings.language.clone()));
        }
        Provider::Codex => {
            tauri::async_runtime::spawn(codex::run(audio_rx, event_tx));
        }
    }
    let output = Output::new(target, dry_run, settings.live_typing);
    tauri::async_runtime::spawn(consume(app.clone(), session, event_rx, settings, output));
}

/// Stops the microphone if it is still running (route failed or ended early).
fn stop_capture(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut phase = lock(&state.phase);
    match std::mem::replace(&mut *phase, Phase::Finishing) {
        Phase::Recording { capture, .. } => capture.stop(),
        other => *phase = other,
    }
}

fn phase_name(app: &AppHandle) -> &'static str {
    match *lock(&app.state::<AppState>().phase) {
        Phase::Finishing => "finishing",
        _ => "listening",
    }
}

/// Where recognised text goes: typed into the target window, or held back while that window is
/// not active (and reported if it does not become active again).
struct Output {
    /// The window the dictation belongs to. `None` until a window that can take text is active:
    /// a dictation started from the tray menu or the settings window starts in one of our own
    /// windows, and the first other window the user picks becomes the target.
    target: Option<WindowId>,
    dry_run: bool,
    live: bool,
    /// Everything recognised so far, as typed or to be typed.
    committed: String,
    /// Recognised but not typed yet.
    held: String,
    error: Option<String>,
    /// Windows rejected the input once; further attempts would fail the same way.
    typing_blocked: bool,
}

/// Result of an attempt to type the held text.
#[derive(Debug, PartialEq, Eq)]
enum Flush {
    Done,
    /// The target window is not active; the rest stays held.
    Waiting,
}

impl Output {
    fn new(target: Option<WindowId>, dry_run: bool, live: bool) -> Self {
        Self {
            target: target.filter(|&window| inject::is_typing_target(window)),
            dry_run,
            live,
            committed: String::new(),
            held: String::new(),
            error: None,
            typing_blocked: false,
        }
    }

    /// Adds a final result; returns false if it added nothing.
    fn add(&mut self, text: &str) -> bool {
        let piece = join_piece(&self.committed, text);
        if piece.is_empty() {
            return false;
        }
        self.committed.push_str(&piece);
        self.held.push_str(&piece);
        true
    }

    /// The target window if it is active right now; picks the target first if there is none yet.
    fn active_target(&mut self) -> Option<WindowId> {
        let foreground = inject::foreground_window();
        if self.target.is_none() && inject::is_typing_target(foreground) {
            self.target = Some(foreground);
        }
        self.target.filter(|&target| target == foreground)
    }

    /// Types everything held back while the target window stays active.
    async fn flush(&mut self) -> Result<Flush, String> {
        if self.held.is_empty() {
            return Ok(Flush::Done);
        }
        let Some(target) = self.active_target() else {
            return Ok(Flush::Waiting);
        };
        let text = self.held.clone();
        let dry_run = self.dry_run;
        let result = blocking(move || {
            if dry_run {
                return Ok(());
            }
            inject::wait_for_modifiers_released(MODIFIER_WAIT);
            // Checked again after the wait and before every batch: Alt+Tab or a click may have
            // brought another window to the front in the meantime.
            inject::type_text(&text, || inject::foreground_window() == target)
        })
        .await?;
        match result {
            Ok(()) => {
                self.held.clear();
                Ok(Flush::Done)
            }
            Err(Stop::TargetLost { typed }) => {
                self.held.drain(..typed);
                Ok(Flush::Waiting)
            }
            Err(Stop::Blocked { typed }) => {
                self.held.drain(..typed);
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
        let result = blocking(move || {
            if dry_run {
                return Ok(());
            }
            inject::wait_for_modifiers_released(MODIFIER_WAIT);
            inject::press_enter(|| inject::foreground_window() == target)
        })
        .await?;
        result.map_err(|stop| match stop {
            Stop::Blocked { .. } => i18n::text(BLOCKED),
            Stop::TargetLost { .. } => i18n::text(ENTER_TARGET_LOST),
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
        let waiting = self.live && !self.held.is_empty() && self.active_target().is_none();
        waiting.then(|| self.waiting_notice())
    }

    /// The line the overlay shows under an error: the end of what was recognised but not typed.
    fn untyped_line(&self) -> Option<String> {
        if self.held.is_empty() {
            return None;
        }
        let shown = tail(&self.held, UNTYPED_TAIL);
        let cut = if shown.len() < self.held.len() {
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
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|err| {
            eprintln!("typing task failed: {err}");
            i18n::text("error.unexpected")
        })
}

async fn consume(
    app: AppHandle,
    session: u64,
    mut events: UnboundedReceiver<Event>,
    settings: Settings,
    mut out: Output,
) {
    let provider = settings.provider;
    while let Some(event) = events.recv().await {
        let interim = match event {
            Event::Interim(text) => text,
            Event::Final(text) => {
                if !out.add(&text) {
                    continue;
                }
                String::new()
            }
            Event::Error(message) => {
                out.error.get_or_insert(message);
                stop_capture(&app);
                continue;
            }
        };
        // Live typing pauses while the target window is not active and catches up here.
        if out.live && !out.typing_blocked && out.error.is_none() && !out.held.is_empty() {
            if let Err(message) = out.flush().await {
                out.error.get_or_insert(message);
                stop_capture(&app);
            }
        }
        let notice = out.notice();
        let view = View::new(phase_name(&app), provider)
            .with_text(tail(&out.committed, OVERLAY_TAIL), interim)
            .with_notice(notice);
        overlay::emit(&app, view);
    }

    stop_capture(&app);
    let mut steps = Live {
        app: &app,
        provider,
        out: &mut out,
        deadline: Instant::now() + TARGET_GRACE,
    };
    let notice = end(&mut steps, &settings, clipboard::WindowsClipboard).await;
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
    /// Types what is still held, waiting for the target window if needed; records any error.
    async fn type_rest(&mut self);
    /// Presses Enter in the target window; records any error.
    async fn press_enter(&mut self);
}

/// Ends a dictation in this order: types what is still held, presses Enter if that setting is on,
/// then puts the whole text into the clipboard once if that setting is on. Returns the overlay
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

/// The real end of a dictation: types into the target window and tells the user in the overlay
/// while it waits for that window.
struct Live<'a> {
    app: &'a AppHandle,
    provider: Provider,
    out: &'a mut Output,
    /// The end gets TARGET_GRACE in total to find its window, also if it is lost while typing.
    deadline: Instant,
}

impl Ending for Live<'_> {
    fn output(&self) -> &Output {
        self.out
    }

    async fn type_rest(&mut self) {
        while !self.out.typing_blocked {
            match self.out.flush().await {
                Ok(Flush::Done) => break,
                Ok(Flush::Waiting) => {
                    show_waiting(self.app, self.provider, self.out);
                    if !self.out.wait_for_target(self.deadline).await {
                        self.out.error.get_or_insert(i18n::text(TARGET_LOST));
                        break;
                    }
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
            show_waiting(self.app, self.provider, self.out);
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
    overlay::emit(app, view);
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
    overlay::emit(&app, view);
    *lock(&app.state::<AppState>().phase) = Phase::Idle;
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
                None => self.out.held.clear(),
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
        assert_eq!(out.held, "Hallo Welt. Zweiter Satz.");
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
        assert_eq!(out.held, "Hallo Welt. Zweiter Satz.");
        assert_eq!(
            out.untyped_line().as_deref(),
            Some("Not typed: \"Hallo Welt. Zweiter Satz.\"")
        );
        assert_eq!(Output::new(None, true, true).untyped_line(), None);
    }
}
