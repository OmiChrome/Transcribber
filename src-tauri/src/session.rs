//! One dictation: hotkey → capture → route → typing → optional Enter.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tokio::sync::mpsc::{self, UnboundedReceiver};

use crate::audio::{self, Capture};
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
    // The end gets TARGET_GRACE in total to find its window, also if it is lost while typing.
    let deadline = Instant::now() + TARGET_GRACE;
    // Text that was recognised before a route error is still typed; Enter is not pressed then.
    while !out.typing_blocked {
        match out.flush().await {
            Ok(Flush::Done) => break,
            Ok(Flush::Waiting) => {
                show_waiting(&app, provider, &out);
                if !out.wait_for_target(deadline).await {
                    out.error.get_or_insert(i18n::text(TARGET_LOST));
                    break;
                }
            }
            Err(message) => {
                out.error.get_or_insert(message);
                break;
            }
        }
    }
    if settings.press_enter && out.error.is_none() && !out.committed.is_empty() {
        if out.active_target().is_none() {
            show_waiting(&app, provider, &out);
            out.wait_for_target(deadline).await;
        }
        if let Err(message) = out.press_enter().await {
            out.error = Some(message);
        }
    }
    let error = out
        .error
        .take()
        .map(|message| (message, out.untyped_line()));
    finish(
        app,
        session,
        provider,
        error,
        tail(&out.committed, OVERLAY_TAIL),
    )
    .await;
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
/// text, if any.
async fn finish(
    app: AppHandle,
    session: u64,
    provider: Provider,
    error: Option<(String, Option<String>)>,
    text: String,
) {
    let (view, linger) = match error {
        Some((message, untyped)) => (
            View::error(provider, message, untyped),
            Duration::from_millis(6_000),
        ),
        None => (
            View::new("done", provider).with_text(text, String::new()),
            Duration::from_millis(700),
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
