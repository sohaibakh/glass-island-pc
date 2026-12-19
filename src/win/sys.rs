//! Small Windows helpers: clock, battery, full-screen check, start with
//! Windows, settings file location and system fonts.

use glass_island_pc::geom::{covers_monitor, IRect};
use glass_island_pc::{BatteryInfo, Clock};
use std::path::PathBuf;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

// ----- clock -----

fn locale_info(kind: u32) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), kind, Some(&mut buf)) };
    if n > 0 {
        from_wide(&buf)
    } else {
        String::new()
    }
}

pub fn windows_uses_24h() -> bool {
    locale_info(LOCALE_STIMEFORMAT).contains('H')
}

fn date_text(st: &SYSTEMTIME, format: PCWSTR) -> String {
    let mut buf = [0u16; 96];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(st), format, Some(&mut buf), PCWSTR::null()) };
    if n > 0 {
        from_wide(&buf)
    } else {
        String::new()
    }
}

pub fn now_clock(h24: Option<bool>) -> (Clock, u16) {
    let st = unsafe { GetLocalTime() };
    let use24 = h24.unwrap_or_else(windows_uses_24h);
    let (time, suffix) = if use24 {
        (format!("{}:{:02}", st.wHour, st.wMinute), String::new())
    } else {
        let h = match st.wHour % 12 {
            0 => 12,
            h => h,
        };
        let am = st.wHour < 12;
        let mut sfx = locale_info(if am { LOCALE_S1159 } else { LOCALE_S2359 });
        if sfx.is_empty() {
            sfx = if am { "AM".into() } else { "PM".into() };
        }
        (format!("{}:{:02}", h, st.wMinute), sfx)
    };
    let date = date_text(&st, w!("ddd d MMM"));
    let long_date = date_text(&st, w!("dddd, d MMMM"));
    (Clock { time, suffix, date, long_date }, st.wMinute)
}

// ----- battery -----

pub fn battery() -> Option<BatteryInfo> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    if s.BatteryFlag == 255 || s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some(BatteryInfo { percent: s.BatteryLifePercent, plugged_in: s.ACLineStatus == 1, saver: s.SystemStatusFlag == 1 })
}

// ----- monitors and full screen -----

pub struct Monitor {
    pub handle: HMONITOR,
    pub rect: RECT,
    pub work: RECT,
    pub dpi: u32,
}

pub fn primary_monitor() -> Monitor {
    unsafe {
        let handle = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(handle, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        if windows::Win32::UI::HiDpi::GetDpiForMonitor(handle, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
            dx = 96;
        }
        Monitor { handle, rect: mi.rcMonitor, work: mi.rcWork, dpi: dx.max(48) }
    }
}

pub fn monitor_info(handle: HMONITOR) -> Monitor {
    unsafe {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(handle, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        if windows::Win32::UI::HiDpi::GetDpiForMonitor(handle, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
            dx = 96;
        }
        Monitor { handle, rect: mi.rcMonitor, work: mi.rcWork, dpi: dx.max(48) }
    }
}

pub enum TaskbarEdge {
    Bottom,
    Top,
    Side,
}

pub struct Taskbar {
    pub rect: RECT,
    pub edge: TaskbarEdge,
    pub monitor: Monitor,
}

/// The main taskbar: where it is, which edge it's on, and its screen.
pub fn taskbar() -> Option<Taskbar> {
    unsafe {
        let mut abd = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
        if SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd) == 0 {
            return None;
        }
        let r = abd.rc;
        if r.right <= r.left || r.bottom <= r.top {
            return None;
        }
        let edge = match abd.uEdge {
            ABE_BOTTOM => TaskbarEdge::Bottom,
            ABE_TOP => TaskbarEdge::Top,
            _ => TaskbarEdge::Side,
        };
        let monitor = monitor_info(MonitorFromRect(&r, MONITOR_DEFAULTTOPRIMARY));
        Some(Taskbar { rect: r, edge, monitor })
    }
}

fn reg_dword(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut v = 0u32;
    let mut len = 4u32;
    unsafe { RegGetValueW(root, key, value, RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut len)) }
        .is_ok()
        .then_some(v)
}

/// True when the taskbar's app icons sit in the middle (Windows 11's default).
pub fn taskbar_icons_centred() -> bool {
    let mut buf = [0u16; 32];
    let mut len = (buf.len() * 2) as u32;
    let build = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut len),
        )
    }
    .is_ok()
    .then(|| from_wide(&buf).trim().parse::<u32>().ok())
    .flatten()
    .unwrap_or(0);
    if build < 22000 {
        return false; // Windows 10 keeps them on the left
    }
    reg_dword(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"), w!("TaskbarAl")) != Some(0)
}

/// Makes Windows take back memory the island isn't using right now. It
/// comes back by itself the next time the island animates.
pub fn trim_memory() {
    unsafe {
        let _ = windows::Win32::System::Threading::SetProcessWorkingSetSize(windows::Win32::System::Threading::GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

/// True when a full-screen game, video or slideshow is in front on the
/// primary monitor.
pub fn fullscreen_in_front(own: &[HWND]) -> bool {
    unsafe {
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE || state == QUNS_BUSY {
                return true;
            }
        }
        let fg = GetForegroundWindow();
        if fg.is_invalid() || own.contains(&fg) {
            return false;
        }
        let cls = class_name(fg);
        if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow") {
            return false;
        }
        let mon = primary_monitor();
        if MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) != mon.handle {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let ir = |r: RECT| IRect { l: r.left, t: r.top, r: r.right, b: r.bottom };
        covers_monitor(ir(r), ir(mon.rect))
    }
}

// ----- files -----

pub fn settings_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("GlassIslandPC")
}

pub fn settings_path() -> PathBuf {
    settings_dir().join("settings.json")
}

/// Maps a font file into memory for the life of the app.
fn map_file(path: &str) -> Option<&'static [u8]> {
    unsafe {
        let h = CreateFileW(
            &HSTRING::from(path),
            FILE_GENERIC_READ.0,
            FILE_SHARE_READ,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .ok()?;
        let mut size = 0i64;
        let ok = GetFileSizeEx(h, &mut size).is_ok() && size > 0;
        let map = if ok { CreateFileMappingW(h, None, PAGE_READONLY, 0, 0, PCWSTR::null()).ok() } else { None };
        let _ = CloseHandle(h);
        let map = map?;
        let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
        let _ = CloseHandle(map);
        if view.Value.is_null() {
            return None;
        }
        Some(std::slice::from_raw_parts(view.Value as *const u8, size as usize))
    }
}

pub fn system_fonts() -> glass_island_pc::text::FontSet {
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts\\";
    let load = |names: &[&str]| -> Vec<(&'static [u8], u32)> {
        let mut out = Vec::new();
        for n in names {
            // A name can list alternatives with '|' (file names differ between Windows versions).
            for alt in n.split('|') {
                if let Some(d) = map_file(&(dir.clone() + alt)) {
                    out.push((d, 0));
                    break;
                }
            }
        }
        out
    };
    let regular = load(&[
        "segoeui.ttf",
        "seguisym.ttf",
        "Nirmala.ttc|Nirmala.ttf",
        "msyh.ttc",
        "YuGothM.ttc|msgothic.ttc",
        "malgun.ttf",
        "tahoma.ttf",
        "ebrima.ttf",
        "seguiemj.ttf",
        "arial.ttf",
    ]);
    let semibold = load(&["seguisb.ttf|segoeuib.ttf"]);
    glass_island_pc::text::FontSet::from_static(regular, semibold)
}

// ----- start with Windows -----

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Glass Island");

fn exe_command() -> String {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    format!("\"{exe}\"")
}

pub fn autostart_enabled() -> bool {
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
    };
    r.is_ok() && from_wide(&buf).eq_ignore_ascii_case(&exe_command())
}

pub fn set_autostart(on: bool) -> bool {
    unsafe {
        let mut key = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut key, None).is_err() {
            return false;
        }
        let ok = if on {
            let v = wide(&exe_command());
            let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
            RegSetValueExW(key, RUN_VALUE, None, REG_SZ, Some(bytes)).is_ok()
        } else {
            let r = RegDeleteValueW(key, RUN_VALUE);
            r.is_ok() || r == ERROR_FILE_NOT_FOUND
        };
        let _ = RegCloseKey(key);
        ok
    }
}

pub fn open_path(path: &str, select: bool) {
    unsafe {
        if select {
            let args = HSTRING::from(format!("/select,\"{path}\""));
            ShellExecuteW(None, w!("open"), w!("explorer.exe"), &args, PCWSTR::null(), SW_SHOWNORMAL);
        } else {
            ShellExecuteW(None, w!("open"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        }
    }
}

pub fn ask(owner: HWND, title: &str, text: &str) -> bool {
    unsafe {
        MessageBoxW(Some(owner), &HSTRING::from(text), &HSTRING::from(title), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) == IDYES
    }
}

pub fn tell(owner: HWND, title: &str, text: &str) {
    unsafe {
        MessageBoxW(Some(owner), &HSTRING::from(text), &HSTRING::from(title), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND);
    }
}

#[allow(dead_code)]
pub fn screen_dc() -> HDC {
    unsafe { GetDC(None) }
}
