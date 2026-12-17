//! The tray icon shows the dictation state, and Windows is asked once to keep the icon in the
//! visible part of the notification area instead of behind the "^" arrow. A switch in the settings
//! hides the icon.

#[cfg_attr(not(windows), allow(unused_imports))]
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use tauri::image::Image;
use tauri::{AppHandle, Manager};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
#[cfg(windows)]
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};

#[cfg(windows)]
use crate::autostart::wide;
use crate::i18n::text;
use crate::session::Phase;
use crate::{lock, AppState, TRAY_ID};

/// What the tray icon shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Ready = 0,
    Recording = 1,
    Finishing = 2,
}

impl Look {
    fn tooltip(self) -> String {
        text(match self {
            Look::Ready => "tray.ready",
            Look::Recording => "tray.recording",
            Look::Finishing => "tray.finishing",
        })
    }
}

type Rgb = [u8; 3];

/// The two colours of the app icon (`src-tauri/icons/icon.ico`, measured 2026-12-07): the dark
/// tile and the bars. A new app icon needs both measured again.
const ICON_TILE: Rgb = [22, 22, 24];
const ICON_BARS: Rgb = [255, 106, 61];
/// DESIGN.md, "Tray icon": dimmed bars while idle; a red tile with white bars while recording.
/// Finishing shows the app icon unchanged.
const READY_BARS: Rgb = [0x8a, 0x89, 0x90];
const RECORDING_TILE: Rgb = [0xc4, 0x2b, 0x1c];
const RECORDING_BARS: Rgb = [0xf7, 0xf7, 0xf8];

/// The microphone counts as on from the key press, like the overlay's "listening" while it opens.
fn look_of(phase: &Phase) -> Look {
    match phase {
        Phase::Idle => Look::Ready,
        Phase::Starting { .. } | Phase::Recording { .. } => Look::Recording,
        Phase::Finishing => Look::Finishing,
    }
}

/// Paints the app icon in two new colours. Each pixel keeps its share of the bar colour (where it
/// lies between tile and bar colour), so the anti-aliased edges stay smooth; alpha is unchanged.
fn recolor(rgba: &[u8], tile: Rgb, bars: Rgb) -> Vec<u8> {
    let axis = [0, 1, 2].map(|i| f32::from(ICON_BARS[i]) - f32::from(ICON_TILE[i]));
    let length = axis.iter().map(|a| a * a).sum::<f32>();
    let (pixels, _) = rgba.as_chunks::<4>();
    pixels
        .iter()
        .flat_map(|pixel| {
            let share = (0..3)
                .map(|i| (f32::from(pixel[i]) - f32::from(ICON_TILE[i])) * axis[i])
                .sum::<f32>()
                / length;
            let share = share.clamp(0.0, 1.0);
            let mix = |i: usize| {
                let (from, to) = (f32::from(tile[i]), f32::from(bars[i]));
                (from + (to - from) * share).round() as u8
            };
            [mix(0), mix(1), mix(2), pixel[3]]
        })
        .collect()
}

struct Icons {
    ready: Image<'static>,
    recording: Image<'static>,
    finishing: Image<'static>,
}

impl Icons {
    fn new(base: &Image<'_>) -> Self {
        let paint = |tile, bars| {
            Image::new_owned(
                recolor(base.rgba(), tile, bars),
                base.width(),
                base.height(),
            )
        };
        Self {
            ready: paint(ICON_TILE, READY_BARS),
            recording: paint(RECORDING_TILE, RECORDING_BARS),
            finishing: base.clone().to_owned(),
        }
    }

    fn get(&self, look: Look) -> Image<'static> {
        match look {
            Look::Ready => self.ready.clone(),
            Look::Recording => self.recording.clone(),
            Look::Finishing => self.finishing.clone(),
        }
    }
}

/// Painted once, from the icon built into the executable; `None` if it has none.
static ICONS: OnceLock<Option<Icons>> = OnceLock::new();
/// The look the tray shows now, or `NOTHING_SHOWN` when the next update must set it.
static SHOWN: AtomicU8 = AtomicU8::new(NOTHING_SHOWN);
const NOTHING_SHOWN: u8 = u8::MAX;
/// Failed updates in a row. A failed update is tried again a few times, because while Explorer
/// restarts nothing else would replace a red icon on an idle app.
static FAILED: AtomicU8 = AtomicU8::new(0);
const RETRIES: u8 = 5;
const RETRY_AFTER: Duration = Duration::from_secs(2);

fn icons(app: &AppHandle) -> Option<&'static Icons> {
    ICONS
        .get_or_init(|| app.default_window_icon().map(Icons::new))
        .as_ref()
}

/// The icon and tooltip the tray is built with; the app starts idle.
pub fn first_look(app: &AppHandle) -> (Option<Image<'static>>, String) {
    SHOWN.store(Look::Ready as u8, Ordering::SeqCst);
    (
        icons(app).map(|icons| icons.get(Look::Ready)),
        Look::Ready.tooltip(),
    )
}

/// Shows the current phase in the tray. The update runs on the main thread and reads the phase
/// there, so the latest phase wins when updates from several threads cross. Never call it while
/// holding the phase lock: on the main thread the update runs at once and takes that lock.
pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    if let Err(err) = app.run_on_main_thread(move || show(&handle)) {
        eprintln!("tray icon not updated: {err}");
    }
}

/// After a language change: the tooltip again, in the new language.
pub fn refresh_text(app: &AppHandle) {
    SHOWN.store(NOTHING_SHOWN, Ordering::SeqCst);
    refresh(app);
}

/// Shows or hides the icon, at the start and when its switch changes. Windows keeps a hidden icon
/// registered, so it still follows the phase and is right when it comes back; showing it asks
/// Windows again to keep it next to the clock.
pub fn set_shown(app: &AppHandle, shown: bool) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        eprintln!("tray icon not found");
        return;
    };
    // tray-icon 0.27 always answers Ok here (it ignores what Windows returns), so a failed hide
    // goes unnoticed; the check is for versions that report it.
    if let Err(err) = tray.set_visible(shown) {
        eprintln!("tray icon not shown or hidden: {err}");
        return;
    }
    if shown {
        keep_visible();
    }
}

fn show(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let look = look_of(&lock(&app.state::<AppState>().phase));
    if SHOWN.swap(look as u8, Ordering::SeqCst) == look as u8 {
        return;
    }
    let icon = icons(app).map(|icons| icons.get(look));
    let shown = icon
        .map_or(Ok(()), |icon| tray.set_icon(Some(icon)))
        .and_then(|()| tray.set_tooltip(Some(look.tooltip())));
    match shown {
        Ok(()) => FAILED.store(0, Ordering::SeqCst),
        Err(err) => {
            SHOWN.store(NOTHING_SHOWN, Ordering::SeqCst);
            eprintln!("tray icon not updated: {err}");
            if FAILED.fetch_add(1, Ordering::SeqCst) < RETRIES {
                let app = app.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(RETRY_AFTER);
                    refresh(&app);
                });
            }
        }
    }
}

/// Where Windows keeps one entry per tray icon; `IsPromoted` 1 shows the icon next to the clock,
/// 0 hides it behind the arrow, no value leaves it hidden
/// (docs/research/2026-12-07-tray-icon-visibility.md).
#[cfg_attr(not(windows), allow(dead_code))]
const NOTIFY_ICON_SETTINGS: &str = r"Control Panel\NotifyIconSettings";
/// Windows writes the entry of a new icon shortly after the icon first appears (662 ms measured),
/// so the entries are read every half second for 10 s.
#[cfg_attr(not(windows), allow(dead_code))]
const ENTRY_TRIES: u32 = 20;
#[cfg_attr(not(windows), allow(dead_code))]
const ENTRY_EVERY: Duration = Duration::from_millis(500);

/// One tray icon Windows remembers under HKCU\Control Panel\NotifyIconSettings.
#[cfg_attr(not(windows), allow(dead_code))]
struct Entry {
    key: String,
    executable: String,
    promoted: Option<u32>,
}

/// Paths are compared without case, as Windows does.
#[cfg_attr(not(windows), allow(dead_code))]
fn belongs_to(entry: &Entry, exe: &Path) -> bool {
    entry.executable.to_lowercase() == exe.to_string_lossy().to_lowercase()
}

/// The entries of this executable that Windows has not decided on yet. A 0 is the user's own
/// choice in the Windows settings and stays.
#[cfg_attr(not(windows), allow(dead_code))]
fn to_promote<'a>(entries: &'a [Entry], exe: &Path) -> Vec<&'a str> {
    entries
        .iter()
        .filter(|entry| entry.promoted.is_none() && belongs_to(entry, exe))
        .map(|entry| entry.key.as_str())
        .collect()
}

#[cfg(windows)]
/// At every start with the icon switched on, and when it is switched on again, asks Windows to
/// show the icon next to the clock. Runs in the background for
/// 10 s, because Windows writes the entry of a new icon only after the icon appears.
pub fn keep_visible() {
    std::thread::spawn(|| {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(err) => {
                eprintln!("tray icon not pinned, executable path unknown: {err}");
                return;
            }
        };
        let mut found = false;
        for _ in 0..ENTRY_TRIES {
            match read_entries() {
                Ok(entries) => {
                    found |= entries.iter().any(|entry| belongs_to(entry, &exe));
                    for key in to_promote(&entries, &exe) {
                        if let Err(status) = promote(key) {
                            eprintln!("tray icon not pinned, Windows error {status}");
                            return;
                        }
                    }
                }
                // No tray icon has an entry yet.
                Err(ERROR_FILE_NOT_FOUND) => {}
                Err(status) => {
                    eprintln!("tray icon not pinned, Windows error {status} reading the entries");
                    return;
                }
            }
            std::thread::sleep(ENTRY_EVERY);
        }
        if !found {
            eprintln!("tray icon not pinned: no readable entry for it");
        }
    });
}

#[cfg(windows)]
/// Every entry with a readable executable path; entries whose `IsPromoted` cannot be read are left
/// out, so nothing is written over a value that is there.
fn read_entries() -> Result<Vec<Entry>, u32> {
    let path = wide(NOTIFY_ICON_SETTINGS);
    let mut root: HKEY = std::ptr::null_mut();
    // SAFETY: path is a live, NUL-terminated UTF-16 buffer; root receives the opened key.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut root) };
    if status != ERROR_SUCCESS {
        return Err(status);
    }
    let mut entries = Vec::new();
    for index in 0.. {
        // Registry key names have at most 255 characters.
        let mut name = [0u16; 256];
        let mut length = name.len() as u32;
        // SAFETY: root is open; name and length describe a live buffer of that many characters.
        let status = unsafe {
            RegEnumKeyExW(
                root,
                index,
                name.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if status != ERROR_SUCCESS {
            eprintln!("tray entries not all read, Windows error {status}");
            break;
        }
        let key = String::from_utf16_lossy(&name[..length as usize]);
        let subkey = wide(&key);
        let Some(executable) = read_string(root, &subkey, "ExecutablePath") else {
            continue;
        };
        let Ok(promoted) = read_dword(root, &subkey, "IsPromoted") else {
            continue;
        };
        entries.push(Entry {
            key,
            executable,
            promoted,
        });
    }
    // SAFETY: root was opened above and is closed once.
    unsafe { RegCloseKey(root) };
    Ok(entries)
}

#[cfg(windows)]
fn read_string(root: HKEY, subkey: &[u16], value: &str) -> Option<String> {
    let value = wide(value);
    let mut bytes = 0u32;
    // SAFETY: root is open, subkey and value are NUL-terminated; a null buffer asks for the size.
    let status = unsafe {
        RegGetValueW(
            root,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS || bytes == 0 {
        return None;
    }
    let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
    // SAFETY: buffer holds at least `bytes` bytes; RegGetValueW NUL-terminates the string.
    let status = unsafe {
        RegGetValueW(
            root,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = buffer
        .iter()
        .position(|&ch| ch == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}

#[cfg(windows)]
/// `Ok(None)` when the value does not exist.
fn read_dword(root: HKEY, subkey: &[u16], value: &str) -> Result<Option<u32>, u32> {
    let value = wide(value);
    let mut data = 0u32;
    let mut bytes = std::mem::size_of::<u32>() as u32;
    // SAFETY: root is open, subkey and value are NUL-terminated; data holds `bytes` bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut bytes,
        )
    };
    match status {
        ERROR_SUCCESS => Ok(Some(data)),
        ERROR_FILE_NOT_FOUND => Ok(None),
        status => Err(status),
    }
}

#[cfg(windows)]
/// Writes into the existing entry only, so an entry removed in the meantime is not created anew.
fn promote(key: &str) -> Result<(), u32> {
    let path = wide(format!(r"{NOTIFY_ICON_SETTINGS}\{key}"));
    let mut entry: HKEY = std::ptr::null_mut();
    // SAFETY: path is a live, NUL-terminated UTF-16 buffer; entry receives the opened key.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut entry,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(status);
    }
    let name = wide("IsPromoted");
    let one: u32 = 1;
    // SAFETY: entry is open; name is NUL-terminated; the data is one DWORD of that many bytes.
    let status = unsafe {
        RegSetValueExW(
            entry,
            name.as_ptr(),
            0,
            REG_DWORD,
            (&one as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    // SAFETY: entry was opened above and is closed once.
    unsafe { RegCloseKey(entry) };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(status)
    }
}

/// Linux trays need no pinning.
#[cfg(not(windows))]
pub fn keep_visible() {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::Capture;
    use crate::settings::Provider;

    #[test]
    fn the_icon_follows_the_phase() {
        assert_eq!(look_of(&Phase::Idle), Look::Ready);
        // From the key press on, as the overlay's "listening": the microphone is being opened.
        assert_eq!(
            look_of(&Phase::Starting {
                stop_requested: false
            }),
            Look::Recording
        );
        assert_eq!(
            look_of(&Phase::Starting {
                stop_requested: true
            }),
            Look::Recording
        );
        let recording = Phase::Recording {
            capture: Capture::idle(),
            provider: Provider::Codex,
        };
        assert_eq!(look_of(&recording), Look::Recording);
        assert_eq!(look_of(&Phase::Finishing), Look::Finishing);
    }

    fn pixel(rgb: Rgb, alpha: u8) -> [u8; 4] {
        [rgb[0], rgb[1], rgb[2], alpha]
    }

    #[test]
    fn recolouring_swaps_tile_and_bars_and_keeps_alpha() {
        let source = [
            pixel(ICON_TILE, 255),
            pixel(ICON_BARS, 255),
            pixel(ICON_TILE, 128),
            [0, 0, 0, 0],
        ]
        .concat();
        let painted = recolor(&source, RECORDING_TILE, RECORDING_BARS);
        assert_eq!(
            painted,
            [
                pixel(RECORDING_TILE, 255),
                pixel(RECORDING_BARS, 255),
                pixel(RECORDING_TILE, 128),
                pixel(RECORDING_TILE, 0),
            ]
            .concat()
        );
    }

    #[test]
    fn recolouring_keeps_the_smooth_edge_of_the_bars() {
        // An edge pixel halfway between tile and bar colour stays halfway between the new ones.
        let half: Rgb = [
            ((ICON_TILE[0] as u16 + ICON_BARS[0] as u16) / 2) as u8,
            ((ICON_TILE[1] as u16 + ICON_BARS[1] as u16) / 2) as u8,
            ((ICON_TILE[2] as u16 + ICON_BARS[2] as u16) / 2) as u8,
        ];
        let painted = recolor(&pixel(half, 255), ICON_TILE, READY_BARS);
        for channel in 0..3 {
            let expected = (ICON_TILE[channel] as f32 + READY_BARS[channel] as f32) / 2.0;
            assert!(
                (painted[channel] as f32 - expected).abs() <= 1.5,
                "channel {channel}: {} instead of about {expected}",
                painted[channel]
            );
        }
        assert_eq!(painted[3], 255);
    }

    fn entry(key: &str, executable: &str, promoted: Option<u32>) -> Entry {
        Entry {
            key: key.into(),
            executable: executable.into(),
            promoted,
        }
    }

    #[test]
    fn only_undecided_entries_of_this_executable_are_promoted() {
        let exe = Path::new(r"C:\Users\someone\AppData\Local\Transcribber\transcribber.exe");
        let entries = [
            // Windows has not decided yet: the icon would sit behind the arrow.
            entry(
                "1",
                r"C:\Users\someone\AppData\Local\Transcribber\transcribber.exe",
                None,
            ),
            // Paths are compared without case, as Windows does.
            entry(
                "2",
                r"c:\users\someone\appdata\local\TRANSCRIBBER\Transcribber.exe",
                None,
            ),
            // The user hid it in the Windows settings (writes 0): that choice stays.
            entry(
                "3",
                r"C:\Users\someone\AppData\Local\Transcribber\transcribber.exe",
                Some(0),
            ),
            // Already visible.
            entry(
                "4",
                r"C:\Users\someone\AppData\Local\Transcribber\transcribber.exe",
                Some(1),
            ),
            // Another program, or another copy of Transcribber.
            entry("5", r"C:\Program Files\Other\other.exe", None),
            entry(
                "6",
                r"C:\DevTools\Transcribber\src-tauri\target\release\transcribber.exe",
                None,
            ),
        ];
        assert_eq!(to_promote(&entries, exe), vec!["1", "2"]);
    }
}
