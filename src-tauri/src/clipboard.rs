//! Puts the whole text of a dictation into the Windows clipboard, for the setting "Copy to
//! clipboard". Nothing else: typing never goes through the clipboard (inject.rs), the previous
//! content is not restored, and nothing is ever read from the clipboard.

#[cfg(windows)]
use std::io;
#[cfg(windows)]
use std::ptr;
use std::time::{Duration, Instant};

#[cfg(windows)]
use windows_sys::Win32::Foundation::GlobalFree;
#[cfg(windows)]
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
#[cfg(windows)]
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
#[cfg(windows)]
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

/// Another app may hold the clipboard open for a moment, so a failed copy is tried again, `PAUSE`
/// apart, until `BUDGET` has passed since the first attempt (spec AC-05: at most 500 ms in total).
/// No attempt starts and no pause is asked to run past that point.
pub const BUDGET: Duration = Duration::from_millis(500);
pub const PAUSE: Duration = Duration::from_millis(50);

/// One attempt to put text into the clipboard. A trait so tests use a fake and never touch the
/// real clipboard.
pub trait Writer {
    /// Puts `text` into the clipboard as Unicode text; the error names the cause.
    fn write_text(&self, text: &str) -> Result<(), String>;
}

/// Writes `text`, trying again while the writer fails until `BUDGET` has passed since the first
/// attempt; returns the cause of the last failure. `now` reads the clock and `pause` waits (the
/// real ones are `Instant::now` and `std::thread::sleep`), so tests run on a fake clock. A pause
/// that takes longer than asked (a loaded system) shortens the retries, never lengthens them.
pub fn write_with_retry(
    writer: &impl Writer,
    text: &str,
    mut now: impl FnMut() -> Instant,
    mut pause: impl FnMut(Duration),
) -> Result<(), String> {
    let deadline = now() + BUDGET;
    loop {
        let cause = match writer.write_text(text) {
            Ok(()) => return Ok(()),
            Err(cause) => cause,
        };
        let left = deadline.saturating_duration_since(now());
        if left.is_zero() {
            return Err(cause);
        }
        pause(PAUSE.min(left));
        if now() >= deadline {
            return Err(cause);
        }
    }
}

/// `text` with every line feed that does not follow a carriage return turned into CR LF, as
/// CF_UNICODETEXT expects; existing CR LF pairs stay as they are.
#[cfg_attr(not(windows), allow(dead_code))]
fn crlf(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.matches('\n').count());
    let mut previous = None;
    for ch in text.chars() {
        if ch == '\n' && previous != Some('\r') {
            out.push('\r');
        }
        out.push(ch);
        previous = Some(ch);
    }
    out
}

/// The real Windows clipboard.
#[cfg(windows)]
#[derive(Clone, Copy)]
pub struct WindowsClipboard;
#[cfg(windows)]
pub use WindowsClipboard as SystemClipboard;

/// The Linux clipboard: wl-copy (Wayland), else xclip (X11).
#[cfg(not(windows))]
#[derive(Clone, Copy)]
pub struct SystemClipboard;

#[cfg(not(windows))]
impl Writer for SystemClipboard {
    fn write_text(&self, text: &str) -> Result<(), String> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let tools: [(&str, &[&str]); 2] =
            [("wl-copy", &[]), ("xclip", &["-selection", "clipboard"])];
        for (program, args) in tools {
            let Ok(mut child) = Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            else {
                continue;
            };
            if let Some(mut pipe) = child.stdin.take() {
                let _ = pipe.write_all(text.as_bytes());
            }
            if child.wait().is_ok_and(|status| status.success()) {
                return Ok(());
            }
        }
        Err("clipboard not set: install wl-clipboard or xclip".to_owned())
    }
}

#[cfg(windows)]
impl Writer for WindowsClipboard {
    fn write_text(&self, text: &str) -> Result<(), String> {
        let wide: Vec<u16> = crlf(text).encode_utf16().chain(Some(0)).collect();
        // The memory is filled before the clipboard is opened, so the clipboard is held only for
        // the three calls that need it, and a failed allocation leaves it as it was.
        let memory = unicode_block(&wide)?;
        // SAFETY: plain Win32 calls. A null owner window is allowed. Every path that opens the
        // clipboard closes it again; `memory` is a movable global block that is unlocked, and it
        // belongs to Windows once SetClipboardData succeeds, so it is freed only on failure.
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                let cause = io::Error::last_os_error();
                GlobalFree(memory);
                return Err(format!(
                    "clipboard not opened, another app may hold it: {cause}"
                ));
            }
            let result = if EmptyClipboard() == 0 {
                Err(format!(
                    "clipboard not emptied: {}",
                    io::Error::last_os_error()
                ))
            } else if SetClipboardData(u32::from(CF_UNICODETEXT), memory).is_null() {
                Err(format!("text not set: {}", io::Error::last_os_error()))
            } else {
                Ok(())
            };
            CloseClipboard();
            if result.is_err() {
                GlobalFree(memory);
            }
            result
        }
    }
}

/// A movable global memory block holding `wide` (UTF-16 with its closing zero), as
/// CF_UNICODETEXT requires.
#[cfg(windows)]
fn unicode_block(wide: &[u16]) -> Result<*mut core::ffi::c_void, String> {
    let bytes = std::mem::size_of_val(wide);
    // SAFETY: the block is allocated with `bytes` bytes, locked before it is written and written
    // with exactly `wide.len()` u16 values; it is freed again if it cannot be locked.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if memory.is_null() {
            return Err(format!(
                "no memory for the text: {}",
                io::Error::last_os_error()
            ));
        }
        let target = GlobalLock(memory).cast::<u16>();
        if target.is_null() {
            let cause = io::Error::last_os_error();
            GlobalFree(memory);
            return Err(format!("memory for the text not locked: {cause}"));
        }
        ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
        // Returns 0 once the block is unlocked, which is the expected outcome here.
        GlobalUnlock(memory);
        Ok(memory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A fake clock: a pause of d moves it on by d times `slowdown` (1 is exact, 3 is a loaded
    /// system where every sleep takes three times as long as asked).
    struct Clock {
        start: Instant,
        elapsed: Cell<Duration>,
        slowdown: u32,
        /// Each pause as (when it started, how long it was asked to be).
        pauses: RefCell<Vec<(Duration, Duration)>>,
    }

    impl Clock {
        fn new(slowdown: u32) -> Self {
            Self {
                start: Instant::now(),
                elapsed: Cell::new(Duration::ZERO),
                slowdown,
                pauses: RefCell::new(Vec::new()),
            }
        }

        fn now(&self) -> Instant {
            self.start + self.elapsed.get()
        }

        fn pause(&self, asked: Duration) {
            self.pauses.borrow_mut().push((self.elapsed.get(), asked));
            self.elapsed.set(self.elapsed.get() + asked * self.slowdown);
        }

        fn asked(&self) -> Vec<Duration> {
            self.pauses
                .borrow()
                .iter()
                .map(|&(_, asked)| asked)
                .collect()
        }
    }

    /// Fails the first `failures` attempts as if another app held the clipboard, then succeeds;
    /// records the text and the clock time of every attempt. Never touches the real clipboard.
    struct Fake<'a> {
        failures: u32,
        clock: &'a Clock,
        attempts: RefCell<Vec<(String, Duration)>>,
    }

    impl<'a> Fake<'a> {
        fn failing(failures: u32, clock: &'a Clock) -> Self {
            Self {
                failures,
                clock,
                attempts: RefCell::new(Vec::new()),
            }
        }

        fn texts(&self) -> Vec<String> {
            self.attempts
                .borrow()
                .iter()
                .map(|(text, _)| text.clone())
                .collect()
        }

        fn starts(&self) -> Vec<Duration> {
            self.attempts.borrow().iter().map(|&(_, at)| at).collect()
        }
    }

    impl Writer for Fake<'_> {
        fn write_text(&self, text: &str) -> Result<(), String> {
            let mut attempts = self.attempts.borrow_mut();
            attempts.push((text.to_owned(), self.clock.elapsed.get()));
            if attempts.len() as u32 <= self.failures {
                Err(format!("held by another app (attempt {})", attempts.len()))
            } else {
                Ok(())
            }
        }
    }

    fn write(fake: &Fake, text: &str) -> Result<(), String> {
        let clock = fake.clock;
        write_with_retry(fake, text, || clock.now(), |asked| clock.pause(asked))
    }

    #[test]
    fn a_busy_clipboard_is_tried_again_until_it_takes_the_text() {
        let clock = Clock::new(1);
        let fake = Fake::failing(2, &clock);
        assert_eq!(write(&fake, "Hallo Welt. Zweiter Satz."), Ok(()));
        assert_eq!(
            fake.texts(),
            vec!["Hallo Welt. Zweiter Satz."; 3],
            "expected two failed attempts and a third that succeeds"
        );
        assert_eq!(clock.asked(), vec![PAUSE; 2]);
    }

    #[test]
    fn a_clipboard_that_stays_busy_is_given_up_within_500_ms_with_the_cause() {
        let clock = Clock::new(1);
        let fake = Fake::failing(u32::MAX, &clock);
        let result = write(&fake, "Text");
        let attempts = fake.starts().len();
        assert_eq!(
            result,
            Err(format!("held by another app (attempt {attempts})")),
            "the cause of the last attempt must be reported"
        );
        assert!(
            fake.starts().iter().all(|&at| at < BUDGET),
            "an attempt started at or after 500 ms: {:?}",
            fake.starts()
        );
        assert!(
            clock.elapsed.get() <= BUDGET,
            "took {:?} in total",
            clock.elapsed.get()
        );
        assert!(
            attempts >= 9,
            "gave up after {attempts} attempts, too early for an app that holds the clipboard briefly"
        );
    }

    /// Under load every sleep lasts longer than asked; the copy must still end at 500 ms: no
    /// attempt starts after that point and no pause is asked to run past it.
    #[test]
    fn a_slow_clock_still_ends_the_retries_at_500_ms() {
        let clock = Clock::new(3);
        let fake = Fake::failing(u32::MAX, &clock);
        assert!(write(&fake, "Text").is_err());
        let late: Vec<_> = fake
            .starts()
            .into_iter()
            .filter(|&at| at >= BUDGET)
            .collect();
        assert!(
            late.is_empty(),
            "attempts started after 500 ms at {late:?} (all: {:?})",
            fake.starts()
        );
        let past: Vec<_> = clock
            .pauses
            .borrow()
            .iter()
            .filter(|&&(at, asked)| at + asked > BUDGET)
            .copied()
            .collect();
        assert!(past.is_empty(), "pauses asked to run past 500 ms: {past:?}");
        assert!(
            fake.starts().len() > 1,
            "a slow clock must still allow a retry"
        );
    }

    #[test]
    fn a_working_clipboard_is_written_once_without_a_pause() {
        let clock = Clock::new(1);
        let fake = Fake::failing(0, &clock);
        // The writer gets the text exactly as given; only the real writer converts line ends.
        assert_eq!(write(&fake, "äöü ß\nzwei"), Ok(()));
        assert_eq!(fake.texts(), vec!["äöü ß\nzwei"]);
        assert!(clock.asked().is_empty());
    }

    #[test]
    fn lone_line_feeds_become_cr_lf_and_existing_pairs_stay() {
        assert_eq!(crlf("eins\nzwei\r\ndrei\n"), "eins\r\nzwei\r\ndrei\r\n");
        assert_eq!(crlf("\n\n"), "\r\n\r\n");
        assert_eq!(crlf("\r\n\r\n"), "\r\n\r\n");
        assert_eq!(crlf("ohne Umbruch äöü"), "ohne Umbruch äöü");
        assert_eq!(crlf("nur\rCR"), "nur\rCR");
        assert_eq!(crlf(""), "");
    }
}
