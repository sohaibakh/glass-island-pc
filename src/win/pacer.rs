//! Frame timing. A small thread waits for the screen's refresh (vblank)
//! and tells the window to draw the next frame right after it, so every
//! animation frame lands on its own refresh instead of whenever a Windows
//! timer happens to fire (those only tick every 15.6 ms, which turned a
//! 16 ms timer into about 32 frames a second). When nothing moves, the
//! thread sleeps and uses no CPU.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::OnceLock;
use std::thread::Thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

static WANTED: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicBool = AtomicBool::new(false);
static RESCAN: AtomicBool = AtomicBool::new(true);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static THREAD: OnceLock<Thread> = OnceLock::new();

/// Starts the timing thread; it posts `msg` to `hwnd` once per refresh
/// while frames are wanted.
pub fn start(hwnd: HWND, msg: u32) {
    TARGET.store(hwnd.0 as isize, Ordering::Relaxed);
    let t = std::thread::Builder::new()
        .name("frame pacer".into())
        .spawn(move || run(msg))
        .expect("pacer thread");
    let _ = THREAD.set(t.thread().clone());
}

/// Ask for frames to keep coming.
pub fn want(on: bool) {
    let was = WANTED.swap(on, Ordering::AcqRel);
    if on && !was {
        if let Some(t) = THREAD.get() {
            t.unpark();
        }
    }
}

/// Call at the start of handling a tick, so the next one can be sent.
pub fn tick_taken() {
    PENDING.store(false, Ordering::Release);
}

/// The screens changed; find the main screen's output again.
pub fn screens_changed() {
    RESCAN.store(true, Ordering::Relaxed);
}

/// The DXGI output for the main screen, to wait on its refresh.
fn primary_output() -> Option<IDXGIOutput> {
    unsafe {
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut first = None;
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0;
            while let Ok(out) = adapter.EnumOutputs(o) {
                if let Ok(d) = out.GetDesc() {
                    if d.Monitor == primary {
                        return Some(out);
                    }
                }
                if first.is_none() {
                    first = Some(out);
                }
                o += 1;
            }
            a += 1;
        }
        first
    }
}

fn run(msg: u32) {
    let mut output: Option<IDXGIOutput> = None;
    let mut last = Instant::now();
    let mut quick = 0u32;
    loop {
        while !WANTED.load(Ordering::Acquire) {
            std::thread::park();
        }
        if RESCAN.swap(false, Ordering::Relaxed) {
            output = primary_output();
        }
        let waited = match &output {
            Some(o) => unsafe { o.WaitForVBlank() }.is_ok(),
            None => false,
        };
        let now = Instant::now();
        // If the refresh wait fails or returns at once (screen asleep,
        // remote desktop), fall back to a plain 60 Hz clock.
        if !waited || now.duration_since(last) < Duration::from_micros(2500) {
            quick += 1;
            if !waited || quick > 2 {
                let next = last + Duration::from_micros(16_667);
                if next > now {
                    std::thread::sleep(next - now);
                }
                if !waited {
                    output = None;
                    RESCAN.store(quick % 120 == 0, Ordering::Relaxed);
                }
            }
        } else {
            quick = 0;
        }
        last = Instant::now();
        if !PENDING.swap(true, Ordering::AcqRel) {
            let h = TARGET.load(Ordering::Relaxed);
            unsafe {
                let _ = PostMessageW(Some(HWND(h as _)), msg, WPARAM(0), LPARAM(0));
            }
        }
    }
}
