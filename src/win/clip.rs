//! The Windows clipboard: Windows tells the island when something is copied
//! (no polling), the island reads plain text, and puts text back when a
//! clip is clicked. Nothing here goes over the network.

use super::sys;
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const CF_UNICODETEXT: u32 = 13;

pub enum Read {
    /// Plain text that may be kept.
    Text(String),
    /// Nothing to keep: not text, or an app (like a password manager)
    /// asked for it to stay out of clipboard history.
    Skip,
    /// Another app has the clipboard open; try again in a moment.
    Busy,
}

pub fn listen(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            let _ = AddClipboardFormatListener(hwnd);
        } else {
            let _ = RemoveClipboardFormatListener(hwnd);
        }
    }
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

fn format(name: &str) -> u32 {
    let w = sys::wide(name);
    unsafe { RegisterClipboardFormatW(PCWSTR(w.as_ptr())) }
}

/// Reads a small DWORD flag some apps attach to what they copy.
unsafe fn dword_flag(fmt: u32) -> Option<u32> {
    if fmt == 0 || IsClipboardFormatAvailable(fmt).is_err() {
        return None;
    }
    let h = GetClipboardData(fmt).ok()?;
    let g = HGLOBAL(h.0);
    if GlobalSize(g) < 4 {
        return None;
    }
    let p = GlobalLock(g) as *const u32;
    if p.is_null() {
        return None;
    }
    let v = p.read_unaligned();
    let _ = GlobalUnlock(g);
    Some(v)
}

/// True when the app that copied asked clipboard tools to leave it alone.
/// Password managers such as KeePass, Bitwarden and 1Password do this.
unsafe fn marked_private() -> bool {
    for name in ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"] {
        let f = format(name);
        if f != 0 && IsClipboardFormatAvailable(f).is_ok() {
            return true;
        }
    }
    for name in ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
        if dword_flag(format(name)) == Some(0) {
            return true;
        }
    }
    false
}

pub fn read(hwnd: HWND) -> Read {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return Read::Busy;
        }
        let out = read_open();
        let _ = CloseClipboard();
        out
    }
}

unsafe fn read_open() -> Read {
    if marked_private() || IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
        return Read::Skip;
    }
    let Ok(h) = GetClipboardData(CF_UNICODETEXT) else { return Read::Skip };
    let g = HGLOBAL(h.0);
    let max = GlobalSize(g) / 2;
    let p = GlobalLock(g) as *const u16;
    if p.is_null() {
        return Read::Skip;
    }
    let units = std::slice::from_raw_parts(p, max);
    let len = units.iter().position(|&c| c == 0).unwrap_or(max);
    // Very long copies (whole documents) aren't kept.
    let text = if len <= glass_island_pc::island::CLIP_MAX_CHARS * 2 { Some(String::from_utf16_lossy(&units[..len])) } else { None };
    let _ = GlobalUnlock(g);
    match text {
        Some(t) => Read::Text(t),
        None => Read::Skip,
    }
}

/// Puts text on the clipboard. Returns false if Windows didn't allow it.
pub fn write(hwnd: HWND, text: &str) -> bool {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    unsafe {
        let mut opened = false;
        for _ in 0..8 {
            if OpenClipboard(Some(hwnd)).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        if !opened {
            return false;
        }
        let mut ok = false;
        if EmptyClipboard().is_ok() {
            if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
                let p = GlobalLock(g) as *mut u16;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    let _ = GlobalUnlock(g);
                    ok = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(g.0))).is_ok();
                }
                if !ok {
                    let _ = GlobalFree(Some(g));
                }
            }
        }
        let _ = CloseClipboard();
        ok
    }
}

/// Presses Ctrl+V in whatever app has the keyboard.
pub fn paste() {
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 },
        },
    };
    let inputs = [key(VK_CONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_CONTROL, true)];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

// ----- remembering the list after a restart (only when switched on) -----

fn path() -> PathBuf {
    sys::settings_dir().join("clipboard.json")
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    text: String,
    pinned: bool,
}

pub fn load() -> Vec<(String, bool)> {
    let Ok(s) = std::fs::read_to_string(path()) else { return Vec::new() };
    let list: Vec<Saved> = serde_json::from_str(&s).unwrap_or_default();
    list.into_iter().map(|c| (c.text, c.pinned)).collect()
}

pub fn save(clips: &[glass_island_pc::island::Clip]) {
    let list: Vec<Saved> = clips.iter().map(|c| Saved { text: c.text.clone(), pinned: c.pinned }).collect();
    let _ = std::fs::create_dir_all(sys::settings_dir());
    let _ = std::fs::write(path(), serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()));
}

pub fn forget() {
    let _ = std::fs::remove_file(path());
}
