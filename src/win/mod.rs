//! The Windows app: a layered, always-on-top window at the top centre of
//! the main screen, a tray icon with settings, and background threads for
//! music, volume and notifications.

mod audio;
mod clip;
mod media;
mod notif;
mod pacer;
mod sys;

use glass_island_pc::render::{Hud, Renderer};
use glass_island_pc::settings::{Place, Settings, Size};
use glass_island_pc::text::TextEngine;
use glass_island_pc::*;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};
use tiny_skia::Pixmap;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, ReleaseCapture, SetCapture, VK_CAPITAL, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Input::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("GlassIslandPC.Island");
const TRAY_CLASS: PCWSTR = w!("GlassIslandPC.Tray");

const WM_MEDIA: u32 = WM_APP + 1;
const WM_VOLUME: u32 = WM_APP + 2;
const WM_TRAY: u32 = WM_APP + 3;
const WM_NOTIF: u32 = WM_APP + 4;
const WM_SHOW_AGAIN: u32 = WM_APP + 5;
const WM_FOREGROUND: u32 = WM_APP + 6;
const WM_TICK: u32 = WM_APP + 7;

const T_POLL: usize = 2;
const T_SLOW: usize = 3;
const T_WAKE: usize = 4;
const T_CLIP: usize = 5;
const T_PASTE: usize = 6;
const T_TRIM: usize = 7;

// Menu commands.
const C_PAUSE: u32 = 100;
const C_AUTOSTART: u32 = 101;
const C_OPEN_SETTINGS: u32 = 102;
const C_RESET: u32 = 103;
const C_REMOVE: u32 = 104;
const C_QUIT: u32 = 105;
const C_ABOUT: u32 = 106;
const C_FPS: u32 = 107;
const C_CENTRE: u32 = 108;
const C_CLIP_ON: u32 = 109;
const C_CLIP_REMEMBER: u32 = 110;
const C_CLIP_PASTE: u32 = 111;
const C_CLIP_CLEAR: u32 = 112;
const C_TOGGLE: u32 = 200; // + index into TOGGLES
const C_SIZE: u32 = 300; // + 0..3
const C_CLOCK: u32 = 310; // + 0 auto, 1 12h, 2 24h
const C_PLACE: u32 = 320; // + 0 top, 1 taskbar

static ISLAND_HWND: AtomicIsize = AtomicIsize::new(0);

/// On/off settings in the menu: label and the field they flip.
type Flag = fn(&mut Settings) -> &mut bool;
const TOGGLES: &[(&str, Flag)] = &[
    ("Show music", |s| &mut s.show_music),
    ("Show new songs", |s| &mut s.show_track_changes),
    ("Show volume changes", |s| &mut s.show_volume),
    ("Show battery and charging", |s| &mut s.show_battery),
    ("Show Caps Lock", |s| &mut s.show_caps_lock),
    ("Show notifications (experimental)", |s| &mut s.show_notifications),
    ("Clock in the small island", |s| &mut s.show_clock),
    ("Date in the small island", |s| &mut s.show_date),
    ("Glow", |s| &mut s.glow),
    ("Glow takes album art colour", |s| &mut s.glow_from_album_art),
    ("Music bars follow the sound", |s| &mut s.music_bars_follow_sound),
    ("Hide during full-screen apps and games", |s| &mut s.hide_in_full_screen),
    ("Scroll on the island to change volume", |s| &mut s.scroll_changes_volume),
    ("Open when the mouse rests on it", |s| &mut s.expand_on_hover),
];

/// Caps Lock: Windows doesn't tell background apps reliably, so the app
/// watches the key itself and checks the light's state when it can.
#[derive(Default)]
struct Caps {
    down: bool,
    pending: Option<(bool, f64)>,
    keystate_reliable: Option<bool>,
}

/// A press on the island that may turn into sliding it along the top.
struct Drag {
    cursor0: i32,
    x0: i32,
    moved: bool,
    min: i32,
    max: i32,
}

struct App {
    hwnd: HWND,
    tray: HWND,
    island: Island,
    text: TextEngine,
    renderer: Renderer,
    start: Instant,
    scale: f32,
    pos: POINT,
    size: SIZE,
    mem_dc: HDC,
    dib: HBITMAP,
    old_bmp: HGDIOBJ,
    bits: *mut u8,
    pix: Pixmap,
    last_render: f64,
    hud: bool,
    /// Recent animation frames: when, and how long each took to draw (ms).
    frames: std::collections::VecDeque<(f64, f64)>,
    click_through: bool,
    shown: bool,
    media_tx: Sender<media::Cmd>,
    media_shared: media::Shared,
    art_cache: Option<(Arc<Vec<u8>>, Arc<Pixmap>, Option<[u8; 3]>)>,
    audio_tx: Sender<audio::Cmd>,
    meter: Arc<audio::Meter>,
    notif_stop: Option<Arc<AtomicBool>>,
    notif_out: Arc<Mutex<Vec<notif::Note>>>,
    paused: bool,
    fullscreen: bool,
    minute: u16,
    settings_mtime: Option<SystemTime>,
    slow_ticks: u32,
    caps: Caps,
    taskbar_created: u32,
    tray_added: bool,
    drag: Option<Drag>,
    /// Gliding back to the centre: from x, to x, start time.
    slide: Option<(i32, i32, f64)>,
    skip_up: bool,
    own_seq: u32,
    clip_tries: u32,
    clips_dirty: bool,
    listening: bool,
    poll_ms: u32,
    meter_on: bool,
    /// Sitting on the taskbar right now (the setting may ask for it while
    /// the taskbar is on a side of the screen, where it can't).
    on_taskbar: bool,
    /// The screen the island is on.
    mon_rect: RECT,
    trimmed: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|c| c.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn load_settings() -> (Settings, bool) {
    match std::fs::read_to_string(sys::settings_path()) {
        Ok(t) => (Settings::parse(&t), true),
        Err(_) => (Settings::default(), false),
    }
}

fn mtime() -> Option<SystemTime> {
    std::fs::metadata(sys::settings_path()).and_then(|m| m.modified()).ok()
}

pub fn run() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // One island at a time: a second start just wakes the first one.
        let _mutex = CreateMutexW(None, true, w!("Local\\GlassIslandPC.Running"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(CLASS, PCWSTR::null()) {
                let _ = PostMessageW(Some(h), WM_SHOW_AGAIN, WPARAM(0), LPARAM(0));
            }
            return;
        }
        let hinst: HINSTANCE = GetModuleHandleW(None).map(|m| m.into()).unwrap_or_default();
        let icon = LoadImageW(Some(hinst), PCWSTR(1 as _), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED)
            .map(|h| HICON(h.0))
            .unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: icon,
            style: CS_DBLCLKS,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let wc2 = WNDCLASSW { lpszClassName: TRAY_CLASS, ..wc };
        RegisterClassW(&wc2);

        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        let Ok(hwnd) = CreateWindowExW(ex, CLASS, w!("Glass Island"), WS_POPUP, 0, 0, 10, 10, None, None, Some(hinst), None) else {
            return;
        };
        let tray = CreateWindowExW(WS_EX_TOOLWINDOW, TRAY_CLASS, w!("Glass Island tray"), WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst), None)
            .unwrap_or(hwnd);
        ISLAND_HWND.store(hwnd.0 as isize, Ordering::Relaxed);

        let (settings, existed) = load_settings();
        let text = TextEngine::new(sys::system_fonts());
        let start = Instant::now();
        let mut island = Island::new(settings.clone(), 0.0);
        if settings.clipboard && settings.clipboard_remember {
            island.restore_clips(clip::load());
        }
        island.set_battery(sys::battery(), false);
        island.set_caps(GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0, false);

        let (media_tx, media_rx) = channel();
        let media_shared: media::Shared = Arc::new(Mutex::new(None));
        {
            let (tx, sh) = (media_tx.clone(), media_shared.clone());
            let h = hwnd.0 as isize;
            std::thread::spawn(move || media::run(h, WM_MEDIA, media_rx, tx, sh));
        }
        let (audio_tx, audio_rx) = channel();
        let meter = Arc::new(audio::Meter::default());
        {
            let (tx, m) = (audio_tx.clone(), meter.clone());
            let h = hwnd.0 as isize;
            std::thread::spawn(move || audio::run(h, WM_VOLUME, audio_rx, tx, m));
        }

        // Keyboard input for Caps Lock, without a keyboard hook.
        let rid = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        let _ = RegisterRawInputDevices(&[rid], std::mem::size_of::<RAWINPUTDEVICE>() as u32);

        let _ = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);

        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        let mut app = App {
            hwnd,
            tray,
            island,
            text,
            renderer: Renderer::new(),
            start,
            scale: 1.0,
            pos: POINT::default(),
            size: SIZE::default(),
            mem_dc: HDC::default(),
            dib: HBITMAP::default(),
            old_bmp: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
            pix: Pixmap::new(1, 1).unwrap(),
            last_render: -1.0,
            hud: false,
            frames: std::collections::VecDeque::new(),
            click_through: true,
            shown: false,
            media_tx,
            media_shared,
            art_cache: None,
            audio_tx,
            meter,
            notif_stop: None,
            notif_out: Arc::new(Mutex::new(Vec::new())),
            paused: false,
            fullscreen: false,
            minute: 99,
            settings_mtime: mtime(),
            slow_ticks: 0,
            caps: Caps::default(),
            taskbar_created,
            tray_added: false,
            drag: None,
            slide: None,
            skip_up: false,
            own_seq: 0,
            clip_tries: 0,
            clips_dirty: false,
            listening: false,
            poll_ms: 25,
            meter_on: false,
            on_taskbar: false,
            mon_rect: RECT::default(),
            trimmed: false,
        };
        if app.island.settings.clipboard {
            clip::listen(hwnd, true);
            app.listening = true;
        }
        app.layout();
        app.tick_clock();
        app.add_tray(icon);
        app.start_notifications();
        if !existed {
            app.save();
            app.island.message("Glass Island is on", "Right-click it or the tray icon for settings");
        }
        app.check_fullscreen();
        // Windows timers tick every 15.6 ms, so this checks the mouse
        // about 30 times a second while it's near the island (10 times a
        // second otherwise); frames themselves follow the screen.
        SetTimer(Some(hwnd), T_POLL, 25, None);
        pacer::start(hwnd, WM_TICK);
        SetTimer(Some(hwnd), T_SLOW, 2000, None);
        APP.with(|c| *c.borrow_mut() = Some(app));
        with(|a| a.kick());

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        with(|a| a.shutdown());
    }
}

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let h = ISLAND_HWND.load(Ordering::Relaxed);
    if h != 0 {
        let _ = PostMessageW(Some(HWND(h as _)), WM_FOREGROUND, WPARAM(0), LPARAM(0));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            let ev = (lp.0 as u32) & 0xFFFF;
            if ev == WM_RBUTTONUP || ev == WM_LBUTTONUP || ev == WM_CONTEXTMENU {
                show_menu();
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            show_menu();
            return LRESULT(0);
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE => return LRESULT(0),
        WM_ENDSESSION => {
            with(|a| a.shutdown());
            return LRESULT(0);
        }
        _ => {}
    }
    if let Some(Some(r)) = with(|a| a.handle(hwnd, msg, wp, lp)) {
        return r;
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn show_menu() {
    let Some((tray, settings, paused, auto, hud, has_clips, on_bar)) = with(|a| {
        (a.tray, a.island.settings.clone(), a.paused, sys::autostart_enabled(), a.hud, a.island.clips.iter().any(|c| !c.pinned), a.on_taskbar)
    }) else {
        return;
    };
    unsafe {
        let menu = CreatePopupMenu().unwrap();
        let sub = CreatePopupMenu().unwrap();
        let size = CreatePopupMenu().unwrap();
        let clock = CreatePopupMenu().unwrap();
        let clips = CreatePopupMenu().unwrap();
        let place = CreatePopupMenu().unwrap();
        let add = |m: HMENU, id: u32, label: &str, checked: bool| {
            let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(m, flags, id as usize, &HSTRING::from(label));
        };
        let sep = |m: HMENU| {
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        };
        let mut s = settings.clone();
        for (i, (label, f)) in TOGGLES.iter().enumerate() {
            add(sub, C_TOGGLE + i as u32, label, *f(&mut s));
            if matches!(i, 5 | 7 | 10) {
                sep(sub);
            }
        }
        for (i, (label, v)) in [("Small", Size::Small), ("Medium", Size::Medium), ("Large", Size::Large)].iter().enumerate() {
            add(size, C_SIZE + i as u32, label, settings.size == *v);
        }
        for (i, (label, v)) in [("Same as Windows", None), ("12-hour", Some(false)), ("24-hour", Some(true))].iter().enumerate() {
            add(clock, C_CLOCK + i as u32, label, settings.clock_24h == *v);
        }
        sep(sub);
        let _ = AppendMenuW(sub, MF_POPUP, size.0 as usize, w!("Size"));
        let _ = AppendMenuW(sub, MF_POPUP, clock.0 as usize, w!("Clock"));
        sep(sub);
        add(sub, C_OPEN_SETTINGS, "Open settings file", false);
        add(sub, C_FPS, "Show frame rate", hud);

        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Glass Island"));
        sep(menu);
        let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("Settings"));
        add(clips, C_CLIP_ON, "Keep a list of copied text", settings.clipboard);
        if settings.clipboard {
            add(clips, C_CLIP_REMEMBER, "Remember the list after a restart", settings.clipboard_remember);
            add(clips, C_CLIP_PASTE, "Clicking a clip also pastes it", settings.clipboard_click_pastes);
            sep(clips);
            let flags = MF_STRING | if has_clips { MF_ENABLED } else { MF_GRAYED };
            let _ = AppendMenuW(clips, flags, C_CLIP_CLEAR as usize, w!("Clear the list (keeps pinned)"));
        }
        let _ = AppendMenuW(menu, MF_POPUP, clips.0 as usize, w!("Clipboard"));
        add(place, C_PLACE, "Top of the screen", settings.place == Place::Top);
        add(place, C_PLACE + 1, "On the taskbar", settings.place == Place::Taskbar);
        if settings.place == Place::Taskbar && !on_bar {
            let _ = AppendMenuW(place, MF_STRING | MF_GRAYED, 0, w!("(Your taskbar is on a side, so it stays at the top)"));
        }
        let _ = AppendMenuW(menu, MF_POPUP, place.0 as usize, w!("Where it sits"));
        sep(menu);
        let off_centre = if on_bar { settings.taskbar_position != Some(0.5) } else { settings.position.is_some() };
        let flags = MF_STRING | if off_centre { MF_ENABLED } else { MF_GRAYED };
        let _ = AppendMenuW(menu, flags, C_CENTRE as usize, w!("Move back to the centre"));
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Drag the open island to move it"));
        sep(menu);
        add(menu, C_PAUSE, if paused { "Show the island" } else { "Hide the island" }, false);
        add(menu, C_AUTOSTART, "Start with Windows", auto);
        sep(menu);
        add(menu, C_RESET, "Reset to defaults…", false);
        add(menu, C_REMOVE, "Remove from this PC…", false);
        add(menu, C_ABOUT, "About", false);
        sep(menu);
        add(menu, C_QUIT, "Quit", false);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(tray);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, Some(0), tray, None);
        let _ = PostMessageW(Some(tray), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        run_command(cmd.0 as u32, tray);
    }
}

fn run_command(cmd: u32, owner: HWND) {
    match cmd {
        0 => {}
        C_QUIT => unsafe { PostQuitMessage(0) },
        C_RESET => {
            if sys::ask(owner, "Glass Island", "Reset all Glass Island settings to how they started?\n\nThis also turns off Start with Windows.") {
                sys::set_autostart(false);
                with(|a| {
                    a.island.settings = Settings::default();
                    a.settings_changed();
                    a.island.message("Settings reset", "Everything is back to how it started");
                    a.kick();
                });
            }
        }
        C_REMOVE => {
            let text = "Remove Glass Island from this PC?\n\nThis turns off Start with Windows, deletes its settings folder and closes it. \
                        File Explorer then opens with GlassIslandPC.exe selected, so you can delete it to finish.";
            if sys::ask(owner, "Glass Island", text) {
                sys::set_autostart(false);
                with(|a| a.shutdown());
                let _ = std::fs::remove_dir_all(sys::settings_dir());
                if let Ok(exe) = std::env::current_exe() {
                    sys::open_path(&exe.display().to_string(), true);
                }
                unsafe { PostQuitMessage(0) };
            }
        }
        C_FPS => {
            with(|a| {
                a.hud = !a.hud;
                a.frames.clear();
                a.kick();
            });
        }
        C_ABOUT => sys::tell(
            owner,
            "Glass Island",
            &format!(
                "Glass Island for PC 1.3\n\nA dynamic island for Windows, written in Rust.\nIt works offline and doesn't use the internet. The clipboard list stays on this PC.\n\nSettings file:\n{}\n\nTo remove it: choose Remove from this PC in this menu, then delete GlassIslandPC.exe.",
                sys::settings_path().display()
            ),
        ),
        C_CENTRE => {
            with(|a| a.centre());
        }
        C_CLIP_ON => {
            with(|a| {
                a.island.settings.clipboard = !a.island.settings.clipboard;
                a.settings_changed();
            });
        }
        C_CLIP_REMEMBER => {
            with(|a| {
                let on = !a.island.settings.clipboard_remember;
                a.island.settings.clipboard_remember = on;
                if on {
                    clip::save(&a.island.clips);
                }
                a.settings_changed();
            });
        }
        C_CLIP_PASTE => {
            with(|a| {
                a.island.settings.clipboard_click_pastes = !a.island.settings.clipboard_click_pastes;
                a.settings_changed();
            });
        }
        C_CLIP_CLEAR => {
            with(|a| {
                a.island.clear_clips();
                a.clips_dirty = true;
                a.kick();
            });
        }
        C_OPEN_SETTINGS => {
            with(|a| a.save());
            sys::open_path(&sys::settings_path().display().to_string(), false);
        }
        C_AUTOSTART => {
            let on = !sys::autostart_enabled();
            if !sys::set_autostart(on) {
                sys::tell(owner, "Glass Island", "Windows didn't let Glass Island change Start with Windows.");
            }
        }
        C_PAUSE => {
            with(|a| {
                a.paused = !a.paused;
                a.update_visibility();
            });
        }
        c if (C_TOGGLE..C_TOGGLE + TOGGLES.len() as u32).contains(&c) => {
            with(|a| {
                let f = TOGGLES[(c - C_TOGGLE) as usize].1;
                let v = f(&mut a.island.settings);
                *v = !*v;
                a.settings_changed();
            });
        }
        c if (C_SIZE..C_SIZE + 3).contains(&c) => {
            with(|a| {
                a.island.settings.size = [Size::Small, Size::Medium, Size::Large][(c - C_SIZE) as usize];
                a.settings_changed();
            });
        }
        c if (C_PLACE..C_PLACE + 2).contains(&c) => {
            with(|a| {
                a.island.settings.place = [Place::Top, Place::Taskbar][(c - C_PLACE) as usize];
                a.settings_changed();
            });
        }
        c if (C_CLOCK..C_CLOCK + 3).contains(&c) => {
            with(|a| {
                a.island.settings.clock_24h = [None, Some(false), Some(true)][(c - C_CLOCK) as usize];
                a.settings_changed();
            });
        }
        _ => {}
    }
}

impl App {
    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn handle(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if msg == self.taskbar_created && self.taskbar_created != 0 && hwnd == self.hwnd {
            self.tray_added = false;
            let icon = unsafe { HICON(GetClassLongPtrW(self.hwnd, GCLP_HICON) as _) };
            self.add_tray(icon);
            return Some(LRESULT(0));
        }
        if hwnd != self.hwnd && !matches!(msg, WM_POWERBROADCAST | WM_DISPLAYCHANGE | WM_SETTINGCHANGE) {
            return None;
        }
        match msg {
            WM_TIMER => {
                match wp.0 {
                    T_POLL => self.poll(),
                    T_SLOW => self.slow(),
                    T_CLIP => {
                        unsafe {
                            let _ = KillTimer(Some(self.hwnd), T_CLIP);
                        }
                        self.read_clip();
                    }
                    T_TRIM => {
                        unsafe {
                            let _ = KillTimer(Some(self.hwnd), T_TRIM);
                        }
                        self.trimmed = true;
                        sys::trim_memory();
                    }
                    T_PASTE => {
                        unsafe {
                            let _ = KillTimer(Some(self.hwnd), T_PASTE);
                        }
                        clip::paste();
                    }
                    T_WAKE => {
                        unsafe {
                            let _ = KillTimer(Some(self.hwnd), T_WAKE);
                        }
                        self.kick();
                    }
                    _ => {}
                }
                Some(LRESULT(0))
            }
            WM_TICK => {
                pacer::tick_taken();
                self.frame();
                Some(LRESULT(0))
            }
            WM_MEDIA => {
                self.take_media();
                Some(LRESULT(0))
            }
            WM_VOLUME => {
                let level = wp.0 as f32 / 10000.0;
                self.island.set_volume(level, lp.0 & audio::MUTED != 0, lp.0 & audio::ANNOUNCE != 0);
                self.kick();
                Some(LRESULT(0))
            }
            WM_NOTIF => {
                if wp.0 == notif::DENIED {
                    self.island.settings.show_notifications = false;
                    self.settings_changed();
                    self.island.message("Notifications aren't available", "Windows didn't let Glass Island read them");
                } else {
                    let notes: Vec<notif::Note> = self.notif_out.lock().map(|mut g| g.drain(..).collect()).unwrap_or_default();
                    if let Some(n) = notes.last() {
                        self.island.notify(&n.app, &n.title, &n.body);
                    }
                }
                self.kick();
                Some(LRESULT(0))
            }
            WM_SHOW_AGAIN => {
                self.paused = false;
                self.update_visibility();
                self.island.message("Glass Island is already running", "Right-click it or the tray icon for settings");
                self.kick();
                Some(LRESULT(0))
            }
            WM_FOREGROUND => {
                self.check_fullscreen();
                if self.shown {
                    // Clicking the taskbar lifts it above other windows; stay on top of it.
                    unsafe {
                        let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
                    }
                }
                Some(LRESULT(0))
            }
            WM_POWERBROADCAST => {
                if wp.0 as u32 == PBT_APMPOWERSTATUSCHANGE || wp.0 as u32 == PBT_APMRESUMEAUTOMATIC {
                    self.island.set_battery(sys::battery(), wp.0 as u32 == PBT_APMPOWERSTATUSCHANGE);
                    if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC {
                        let _ = self.media_tx.send(media::Cmd::Refresh);
                    }
                    self.kick();
                }
                Some(LRESULT(1))
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
                pacer::screens_changed();
                self.renderer.invalidate();
                self.minute = 99;
                self.tick_clock();
                self.layout();
                self.kick();
                Some(LRESULT(0))
            }
            WM_INPUT => {
                self.raw_input(lp);
                None
            }
            WM_CLIPBOARDUPDATE => {
                self.clip_tries = 0;
                self.read_clip();
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                let (x, y) = self.local(lp);
                self.press(x, y);
                if self.island.set_hover(Some((x, y)), true) {
                    self.kick();
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONDBLCLK => {
                let (x, y) = self.local(lp);
                if self.island.expanded && self.island.hit(x, y).is_some() {
                    // A quick second click on a button is just another click.
                    self.press(x, y);
                } else if self.island.on_pill(x, y) {
                    self.skip_up = true;
                    self.centre();
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                self.drag_to_cursor();
                if self.drag.as_ref().is_none_or(|d| !d.moved) {
                    let (x, y) = self.local(lp);
                    let down = wp.0 & 1 != 0;
                    if self.island.set_hover(Some((x, y)), down) {
                        self.kick();
                    }
                }
                Some(LRESULT(0))
            }
            WM_CAPTURECHANGED => {
                if let Some(d) = self.drag.take() {
                    if d.moved {
                        self.save_position(d.min, d.max);
                    }
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                let (x, y) = self.local(lp);
                self.island.set_hover(Some((x, y)), false);
                let drag = self.drag.take();
                unsafe {
                    let _ = ReleaseCapture();
                }
                if std::mem::take(&mut self.skip_up) {
                    return Some(LRESULT(0));
                }
                if let Some(d) = drag {
                    if d.moved {
                        self.save_position(d.min, d.max);
                        return Some(LRESULT(0));
                    }
                }
                if !self.island.expanded {
                    self.island.set_expanded(true);
                } else if let Some(act) = self.island.hit(x, y) {
                    self.act(act);
                }
                self.kick();
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32 / 120.0;
                if self.island.view() == View::ExpandedClips {
                    let rows = -delta.round() as i32;
                    self.island.scroll_clips(if rows == 0 { -delta.signum() as i32 } else { rows });
                    self.island.user_acted();
                    self.kick();
                } else if self.island.settings.scroll_changes_volume {
                    let _ = self.audio_tx.send(audio::Cmd::Nudge(delta * 0.02));
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn act(&mut self, a: Action) {
        self.island.user_acted();
        let cmd = match a {
            Action::CopyClip(i) => {
                let Some(text) = self.island.clips.get(i).map(|c| c.text.clone()) else { return };
                if clip::write(self.hwnd, &text) {
                    self.own_seq = clip::sequence();
                    self.island.clip_copied(i);
                    if self.island.settings.clipboard_click_pastes {
                        // Close the island and paste into the app you were typing in.
                        self.island.close_until_left();
                        unsafe {
                            SetTimer(Some(self.hwnd), T_PASTE, 60, None);
                        }
                    }
                } else {
                    self.island.message("Couldn't copy that", "Another app is using the clipboard. Try again.");
                }
                return;
            }
            Action::PinClip(i) => {
                if !self.island.toggle_pin(i) {
                    self.island.message("Pinned list is full", "Unpin a clip to pin another one");
                }
                self.clips_dirty = true;
                return;
            }
            Action::ClearClips => {
                self.island.clear_clips();
                self.clips_dirty = true;
                return;
            }
            Action::OpenClips => {
                self.island.open_clips(true);
                return;
            }
            Action::CloseClips => {
                self.island.open_clips(false);
                return;
            }
            Action::PlayPause => {
                if let Some(m) = self.island.media.as_mut() {
                    // Answer the click straight away; Windows confirms a moment later.
                    let now = self.start.elapsed().as_secs_f64();
                    m.position = m.position_now(now);
                    m.position_at = now;
                    m.playing = !m.playing;
                }
                media::Cmd::PlayPause
            }
            Action::Next => media::Cmd::Next,
            Action::Prev => media::Cmd::Prev,
            Action::Seek(f) => {
                if let Some(m) = self.island.media.as_mut() {
                    m.position = m.duration * f;
                    m.position_at = self.start.elapsed().as_secs_f64();
                }
                media::Cmd::Seek(f)
            }
            Action::ToggleMute => {
                let _ = self.audio_tx.send(audio::Cmd::ToggleMute);
                return;
            }
        };
        let _ = self.media_tx.send(cmd);
    }

    /// Window coordinates (logical pixels) from a mouse message.
    fn local(&self, lp: LPARAM) -> (f32, f32) {
        let x = (lp.0 & 0xFFFF) as i16 as f32 / self.scale;
        let y = ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / self.scale;
        (x, y)
    }

    /// Where the window's left edge may go so the widest island stays on screen.
    fn x_bounds(&self) -> (i32, i32) {
        let mon = self.mon_rect;
        let margin = ((WIN_W - 410.0) / 2.0 * self.scale).floor() as i32;
        let min = mon.left - margin;
        let max = (mon.right - self.size.cx + margin).max(min);
        (min, max)
    }

    fn press(&mut self, x: f32, y: f32) {
        if !self.island.visible || !self.island.on_pill(x, y) {
            return;
        }
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
            SetCapture(self.hwnd);
        }
        self.slide = None;
        let (min, max) = self.x_bounds();
        self.drag = Some(Drag { cursor0: pt.x, x0: self.pos.x, moved: false, min, max });
    }

    fn drag_to_cursor(&mut self) {
        let Some(d) = self.drag.as_mut() else { return };
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let dx = pt.x - d.cursor0;
        if !d.moved && (dx.abs() as f32) < 5.0 * self.scale {
            return;
        }
        d.moved = true;
        let mut x = (d.x0 + dx).clamp(d.min, d.max);
        // A little pull towards the middle makes the centre easy to hit.
        let centre = (d.min + d.max) / 2;
        if ((x - centre).abs() as f32) < 14.0 * self.scale {
            x = centre;
        }
        self.island.user_acted();
        self.move_to(x);
    }

    fn move_to(&mut self, x: i32) {
        if x == self.pos.x {
            return;
        }
        self.pos.x = x;
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, self.pos.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    fn save_position(&mut self, min: i32, max: i32) {
        let f = if max > min { (self.pos.x - min) as f32 / (max - min) as f32 } else { 0.5 };
        if self.on_taskbar {
            self.island.settings.taskbar_position = Some(f);
        } else {
            self.island.settings.position = Some(f);
        }
        self.island.settings.sanitize();
        self.save();
    }

    /// Glides the island back to the middle of the top of the screen.
    fn centre(&mut self) {
        self.drag = None;
        if self.on_taskbar {
            self.island.settings.taskbar_position = Some(0.5);
        } else {
            self.island.settings.position = None;
        }
        self.save();
        let (min, max) = self.x_bounds();
        let to = (min + max) / 2;
        if to != self.pos.x {
            self.slide = Some((self.pos.x, to, self.now()));
        }
        self.kick();
    }

    fn read_clip(&mut self) {
        if !self.island.settings.clipboard {
            return;
        }
        let seq = clip::sequence();
        if seq != 0 && seq == self.own_seq {
            return; // the island put this there itself
        }
        match clip::read(self.hwnd) {
            clip::Read::Busy => {
                if self.clip_tries < 6 {
                    self.clip_tries += 1;
                    unsafe {
                        SetTimer(Some(self.hwnd), T_CLIP, 50, None);
                    }
                }
            }
            clip::Read::Text(t) => {
                self.island.now = self.now();
                if self.island.add_clip(&t) {
                    self.clips_dirty = true;
                    self.kick();
                }
            }
            clip::Read::Skip => {}
        }
    }

    /// How often to check the mouse; 0 stops checking.
    fn set_poll(&mut self, ms: u32) {
        if ms != self.poll_ms {
            self.poll_ms = ms;
            unsafe {
                if ms == 0 {
                    let _ = KillTimer(Some(self.hwnd), T_POLL);
                } else {
                    SetTimer(Some(self.hwnd), T_POLL, ms, None);
                }
            }
        }
    }

    fn take_media(&mut self) {
        let snap = self.media_shared.lock().ok().and_then(|mut g| g.take());
        let Some(snap) = snap else { return };
        let now = self.now();
        let info = snap.map(|s| {
            let (art, accent) = match &s.art {
                Some(bytes) => {
                    let cached = self.art_cache.as_ref().filter(|(b, _, _)| Arc::ptr_eq(b, bytes));
                    match cached {
                        Some((_, p, acc)) => (Some(p.clone()), *acc),
                        None => {
                            let size = tiny_skia::IntSize::from_wh(media::ART, media::ART).unwrap();
                            match Pixmap::from_vec(bytes.to_vec(), size) {
                                Some(p) => {
                                    let acc = accent_from_rgba(p.data());
                                    let p = Arc::new(p);
                                    self.art_cache = Some((bytes.clone(), p.clone(), acc));
                                    (Some(p), acc)
                                }
                                None => (None, None),
                            }
                        }
                    }
                }
                None => (None, None),
            };
            MediaInfo {
                title: s.title,
                artist: s.artist,
                app: s.app,
                playing: s.playing,
                position: s.position,
                duration: s.duration,
                position_at: now,
                art,
                accent,
                can_prev: s.can_prev,
                can_next: s.can_next,
            }
        });
        self.island.now = now;
        self.island.set_media(info);
        self.kick();
    }

    fn raw_input(&mut self, lp: LPARAM) {
        unsafe {
            let mut data = RAWINPUT::default();
            let mut size = std::mem::size_of::<RAWINPUT>() as u32;
            let got = GetRawInputData(HRAWINPUT(lp.0 as _), RID_INPUT, Some(&mut data as *mut _ as *mut _), &mut size, std::mem::size_of::<RAWINPUTHEADER>() as u32);
            if got == u32::MAX || data.header.dwType != RIM_TYPEKEYBOARD.0 {
                return;
            }
            let kb = data.data.keyboard;
            if kb.VKey != VK_CAPITAL.0 {
                return;
            }
            let up = kb.Flags as u32 & RI_KEY_BREAK != 0;
            if up {
                self.caps.down = false;
            } else if !self.caps.down {
                self.caps.down = true;
                let predicted = !self.island.caps.unwrap_or(false);
                self.caps.pending = Some((predicted, self.now()));
                self.set_poll(25);
            }
        }
    }

    fn check_caps(&mut self) {
        let real = unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0;
        let now = self.now();
        if let Some((predicted, at)) = self.caps.pending {
            if real == predicted {
                self.caps.keystate_reliable = Some(true);
                self.caps.pending = None;
                self.island.set_caps(real, true);
                self.kick();
            } else if now - at > 0.25 {
                // Windows didn't update the light state for this app; trust the key press.
                if self.caps.keystate_reliable.is_none() {
                    self.caps.keystate_reliable = Some(false);
                }
                self.caps.pending = None;
                self.island.set_caps(predicted, true);
                self.kick();
            }
        } else if self.caps.keystate_reliable != Some(false) && Some(real) != self.island.caps {
            self.island.set_caps(real, self.caps.keystate_reliable == Some(true));
            self.kick();
        }
    }

    /// Fast timer: mouse hover and Caps Lock.
    fn poll(&mut self) {
        self.check_caps();
        if !self.island.visible {
            // Nothing to hover over; Caps Lock key presses still arrive.
            self.set_poll(if self.caps.pending.is_some() { 25 } else { 0 });
            return;
        }
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let lx = (pt.x - self.pos.x) as f32 / self.scale;
        let ly = (pt.y - self.pos.y) as f32 / self.scale;
        let buttons = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0 };
        let was = self.island.expanded;
        self.island.now = self.now();
        self.island.pointer(Some((lx, ly)), buttons);
        if was != self.island.expanded {
            self.kick();
        }
        // Check often only while the mouse is near the island.
        let near = (-60.0..WIN_W + 60.0).contains(&lx) && (-60.0..WIN_H + 60.0).contains(&ly);
        let busy = near || self.island.expanded || self.drag.is_some() || self.caps.pending.is_some();
        let needed = self.island.settings.expand_on_hover || self.island.expanded;
        self.set_poll(if busy { 25 } else if needed { 100 } else { 0 });
        if self.island.set_hover(if self.drag.is_none() { Some((lx, ly)) } else { None }, buttons && self.drag.is_none()) {
            self.kick();
        }
    }

    /// Every two seconds: clock, full screen, settings file, battery, staying on top.
    fn slow(&mut self) {
        self.slow_ticks += 1;
        if self.hud {
            self.kick();
        }
        self.tick_clock();
        self.check_fullscreen();
        if self.clips_dirty {
            self.clips_dirty = false;
            if self.island.settings.clipboard_remember {
                clip::save(&self.island.clips);
            }
        }
        let m = mtime();
        if m.is_some() && m != self.settings_mtime {
            self.settings_mtime = m;
            let (s, _) = load_settings();
            if s != self.island.settings {
                self.island.settings = s;
                self.apply_settings();
            }
        }
        if self.slow_ticks % 15 == 0 {
            self.island.set_battery(sys::battery(), true);
            self.kick();
        }
        if self.slow_ticks % 3 == 0 && self.shown {
            unsafe {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
        }
    }

    fn tick_clock(&mut self) {
        let (clock, minute) = sys::now_clock(self.island.settings.clock_24h);
        if minute != self.minute || clock != self.island.clock {
            self.minute = minute;
            self.island.set_clock(clock);
            self.kick();
        }
    }

    fn check_fullscreen(&mut self) {
        let fs = sys::fullscreen_in_front(&[self.hwnd, self.tray]);
        if fs != self.fullscreen {
            self.fullscreen = fs;
            self.update_visibility();
        }
    }

    fn update_visibility(&mut self) {
        let hide = self.paused || (self.fullscreen && self.island.settings.hide_in_full_screen);
        if self.island.visible == hide {
            self.island.set_visible(!hide);
            self.kick();
        }
    }

    fn save(&mut self) {
        let _ = std::fs::create_dir_all(sys::settings_dir());
        let _ = std::fs::write(sys::settings_path(), self.island.settings.to_json());
        self.settings_mtime = mtime();
    }

    fn settings_changed(&mut self) {
        self.island.settings.sanitize();
        self.save();
        self.apply_settings();
    }

    fn apply_settings(&mut self) {
        let on = self.island.settings.clipboard;
        if on != self.listening {
            clip::listen(self.hwnd, on);
            self.listening = on;
        }
        if !on {
            self.island.forget_clips();
        }
        if !on || !self.island.settings.clipboard_remember {
            clip::forget();
        }
        self.minute = 99;
        self.tick_clock();
        self.layout();
        self.update_visibility();
        self.start_notifications();
        self.kick();
    }

    fn start_notifications(&mut self) {
        let want = self.island.settings.show_notifications;
        match (&self.notif_stop, want) {
            (None, true) => {
                let stop = Arc::new(AtomicBool::new(false));
                let (s, out, h) = (stop.clone(), self.notif_out.clone(), self.hwnd.0 as isize);
                std::thread::spawn(move || notif::run(h, WM_NOTIF, s, out));
                self.notif_stop = Some(stop);
            }
            (Some(stop), false) => {
                stop.store(true, Ordering::Relaxed);
                self.notif_stop = None;
            }
            _ => {}
        }
    }

    /// Sizes and places the window for the main screen's scaling.
    fn layout(&mut self) {
        // On the taskbar when asked and the taskbar runs along the top or
        // bottom; otherwise along the top of the main screen, below a
        // taskbar that sits up there.
        let bar = if self.island.settings.place == Place::Taskbar { sys::taskbar() } else { None };
        let bar = bar.filter(|b| !matches!(b.edge, sys::TaskbarEdge::Side));
        let mon = match &bar {
            Some(b) => sys::monitor_info(b.monitor.handle),
            None => sys::primary_monitor(),
        };
        let scale = mon.dpi as f32 / 96.0 * self.island.settings.size.factor();
        let w = (WIN_W * scale).ceil() as i32;
        let h = (WIN_H * scale).ceil() as i32;
        self.scale = scale;
        self.mon_rect = mon.rect;
        // The window may hang a little past the screen's edges, as long as
        // the widest island stays on it.
        let margin = ((WIN_W - 410.0) / 2.0 * scale).floor() as i32;
        let (min, max) = (mon.rect.left - margin, (mon.rect.right - w + margin).max(mon.rect.left - margin));
        self.on_taskbar = bar.is_some();
        let frac = if self.on_taskbar {
            // Left of the middle when the app icons sit in the middle.
            Some(self.island.settings.taskbar_position.unwrap_or(if sys::taskbar_icons_centred() { 0.2 } else { 0.5 }))
        } else {
            self.island.settings.position
        };
        let x = match frac {
            Some(f) => min + ((max - min) as f32 * f).round() as i32,
            None => (min + max) / 2,
        };
        let y = match &bar {
            Some(b) => {
                // Centre the small island in the taskbar's height.
                let bar_h = (b.rect.bottom - b.rect.top) as f32 / scale;
                self.island.gap = ((bar_h - 30.0) / 2.0).clamp(1.0, 24.0);
                if matches!(b.edge, sys::TaskbarEdge::Bottom) {
                    self.island.dock_bottom = true;
                    b.rect.bottom - h
                } else {
                    self.island.dock_bottom = false;
                    b.rect.top
                }
            }
            None => {
                self.island.gap = self.island.settings.top_gap;
                self.island.dock_bottom = false;
                mon.work.top
            }
        };
        self.renderer.invalidate();
        self.slide = None;
        let moved = self.pos.x != x || self.pos.y != y;
        self.pos = POINT { x, y };
        if moved && self.shown {
            unsafe {
                let _ = SetWindowPos(self.hwnd, None, x, self.pos.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        if self.size.cx != w || self.size.cy != h {
            self.size = SIZE { cx: w, cy: h };
            unsafe {
                if !self.mem_dc.is_invalid() {
                    SelectObject(self.mem_dc, self.old_bmp);
                    let _ = DeleteObject(self.dib.into());
                    let _ = DeleteDC(self.mem_dc);
                }
                let screen = GetDC(None);
                self.mem_dc = CreateCompatibleDC(Some(screen));
                ReleaseDC(None, screen);
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
                self.dib = CreateDIBSection(Some(self.mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
                self.bits = bits as *mut u8;
                self.old_bmp = SelectObject(self.mem_dc, self.dib.into());
            }
            self.pix = Pixmap::new(w as u32, h as u32).unwrap_or_else(|| Pixmap::new(1, 1).unwrap());
            self.renderer = Renderer::new();
        }
    }

    fn add_tray(&mut self, icon: HICON) {
        if self.tray_added {
            return;
        }
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.tray,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: icon,
            ..Default::default()
        };
        let tip = sys::wide("Glass Island");
        nid.szTip[..tip.len()].copy_from_slice(&tip);
        self.tray_added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
    }

    fn remove_tray(&mut self) {
        let nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.tray, uID: 1, ..Default::default() };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.tray_added = false;
    }

    fn shutdown(&mut self) {
        self.remove_tray();
        if self.clips_dirty && self.island.settings.clipboard_remember {
            clip::save(&self.island.clips);
            self.clips_dirty = false;
        }
        if let Some(s) = &self.notif_stop {
            s.store(true, Ordering::Relaxed);
        }
    }

    /// Something changed: draw it on the next screen refresh.
    fn kick(&mut self) {
        pacer::want(true);
        if self.poll_ms == 0 {
            self.set_poll(100);
        }
        self.trimmed = false;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), T_TRIM);
        }
    }

    fn sync_click_through(&mut self) {
        // Clicks pass through the small island to whatever is under it,
        // unless hover-to-open is off (then a click opens it).
        let want = !self.island.expanded && self.island.settings.expand_on_hover || !self.island.visible;
        if want != self.click_through {
            self.click_through = want;
            unsafe {
                let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                let ex = if want { ex | WS_EX_TRANSPARENT.0 as isize } else { ex & !(WS_EX_TRANSPARENT.0 as isize) };
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
            }
        }
    }

    /// Called once per screen refresh while anything moves.
    fn frame(&mut self) {
        let now = self.now();
        let view = self.island.view();
        let bars_visible = matches!(view, View::Music | View::ExpandedMusic | View::Peek(PeekKind::Track));
        let playing = self.island.media.as_ref().map(|m| m.playing).unwrap_or(false);
        let want_meter = self.island.visible && playing && bars_visible && self.island.settings.music_bars_follow_sound;
        self.meter.want.store(want_meter, Ordering::Relaxed);
        if want_meter != self.meter_on {
            self.meter_on = want_meter;
            let _ = self.audio_tx.send(audio::Cmd::Wake);
        }
        let sliding = if let Some((from, to, t0)) = self.slide {
            let k = ((now - t0) / 0.34).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - k).powi(3);
            self.move_to(from + ((to - from) as f64 * e).round() as i32);
            if k >= 1.0 {
                self.slide = None;
            }
            self.slide.is_some()
        } else {
            false
        };
        self.island.set_meter(if want_meter { Some(f32::from_bits(self.meter.level.load(Ordering::Relaxed))) } else { None });
        let need = self.island.update(now, &self.text);
        self.sync_click_through();

        if self.island.fully_hidden() {
            if self.shown {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.shown = false;
            }
        } else {
            // Shape changes draw on every refresh. When only the music bars
            // and progress move, 60 a second is plenty, even on a 144 Hz screen.
            let live_only = !need.animating && need.live;
            let early = live_only && self.shown && now - self.last_render < 1.0 / 60.0 - 0.004;
            if !early {
                let t0 = Instant::now();
                self.present();
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                self.last_render = now;
                if need.animating || need.live {
                    self.frames.push_back((now, ms));
                }
                while self.frames.front().is_some_and(|f| now - f.0 > 1.0) {
                    self.frames.pop_front();
                }
            }
            if !self.shown {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                self.shown = true;
            }
        }
        let busy = need.animating || need.live || sliding;
        pacer::want(busy);
        if !busy && !self.trimmed {
            // Quiet for a while: hand unused memory back to Windows.
            unsafe {
                SetTimer(Some(self.hwnd), T_TRIM, 20_000, None);
            }
        }
        if let Some(t) = need.wake_at {
            let wait = ((t - now) * 1000.0).max(5.0) as u32 + 5;
            unsafe {
                SetTimer(Some(self.hwnd), T_WAKE, wait, None);
            }
        }
    }

    fn hud_text(&self) -> String {
        let now = self.now();
        match self.frames.back() {
            Some(&(t, _)) if now - t < 0.6 => {
                let n = self.frames.len();
                let worst = self.frames.iter().map(|f| f.1).fold(0.0, f64::max);
                format!("{n} fps · slowest {worst:.1} ms")
            }
            _ => "idle".to_string(),
        }
    }

    fn present(&mut self) {
        if self.bits.is_null() {
            return;
        }
        let hud = if self.hud { Some(self.hud_text()) } else { None };
        self.renderer.draw_with(&self.island, &mut self.pix, self.scale, &mut self.text, hud.as_deref().map(|text| Hud { text }));
        let (w, h) = (self.size.cx, self.size.cy);
        let d = self.renderer.dirty.clamp(w, h);
        if d.is_empty() {
            return;
        }
        let n = (w * h * 4) as usize;
        let src = self.pix.data();
        if src.len() != n {
            return;
        }
        // tiny-skia gives premultiplied RGBA; Windows wants premultiplied
        // BGRA. Only the changed rows and columns are converted.
        let dst = unsafe { std::slice::from_raw_parts_mut(self.bits as *mut u32, (w * h) as usize) };
        for y in d.t..d.b {
            let row = (y * w) as usize;
            for x in d.l as usize..d.r as usize {
                let o = (row + x) * 4;
                let p = u32::from_le_bytes([src[o], src[o + 1], src[o + 2], src[o + 3]]);
                dst[row + x] = (p & 0xFF00_FF00) | ((p >> 16) & 0xFF) | ((p & 0xFF) << 16);
            }
        }
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let zero = POINT::default();
        let dirty = RECT { left: d.l, top: d.t, right: d.r, bottom: d.b };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: HDC::default(),
            pptDst: &self.pos,
            psize: &self.size,
            hdcSrc: self.mem_dc,
            pptSrc: &zero,
            crKey: COLORREF(0),
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &dirty,
        };
        unsafe {
            if !UpdateLayeredWindowIndirect(self.hwnd, &info).as_bool() {
                // Some setups refuse a partial update; send the whole image.
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    None,
                    Some(&self.pos),
                    Some(&self.size),
                    Some(self.mem_dc),
                    Some(&zero),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }
        }
    }
}
