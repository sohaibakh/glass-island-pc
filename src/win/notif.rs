//! New notifications (experimental). Windows only lets apps read
//! notifications after the user allows it, and may refuse an app that
//! isn't installed from the Store. If it refuses, the island says so and
//! the option switches itself off.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub struct Note {
    pub app: String,
    pub title: String,
    pub body: String,
}

/// Messages to the window: wParam 1 = new notes waiting, 2 = not allowed.
pub const NEW: usize = 1;
pub const DENIED: usize = 2;

pub fn run(hwnd: isize, msg: u32, stop: Arc<AtomicBool>, out: Arc<Mutex<Vec<Note>>>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let post = |w: usize| unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as _)), msg, WPARAM(w), LPARAM(0));
    };
    let listener = match UserNotificationListener::Current() {
        Ok(l) => l,
        Err(_) => return post(DENIED),
    };
    let mut status = listener.GetAccessStatus().unwrap_or(UserNotificationListenerAccessStatus::Denied);
    if status == UserNotificationListenerAccessStatus::Unspecified {
        status = listener
            .RequestAccessAsync()
            .and_then(|op| op.join())
            .unwrap_or(UserNotificationListenerAccessStatus::Denied);
    }
    if status != UserNotificationListenerAccessStatus::Allowed {
        return post(DENIED);
    }
    let mut seen: HashSet<u32> = HashSet::new();
    let mut first = true;
    while !stop.load(Ordering::Relaxed) {
        if let Ok(list) = listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|op| op.join()) {
            let mut fresh = Vec::new();
            let mut now_ids = HashSet::new();
            for n in list {
                let Ok(id) = n.Id() else { continue };
                now_ids.insert(id);
                if seen.contains(&id) || first {
                    continue;
                }
                let app = n
                    .AppInfo()
                    .and_then(|a| a.DisplayInfo())
                    .and_then(|d| d.DisplayName())
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_default();
                let mut texts = Vec::new();
                if let Ok(binding) = n
                    .Notification()
                    .and_then(|x| x.Visual())
                    .and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?))
                {
                    if let Ok(els) = binding.GetTextElements() {
                        for e in els {
                            if let Ok(t) = e.Text() {
                                texts.push(t.to_string_lossy());
                            }
                        }
                    }
                }
                let title = texts.first().cloned().unwrap_or_default();
                let body = texts.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");
                fresh.push(Note { app, title, body });
            }
            seen = now_ids;
            first = false;
            if !fresh.is_empty() {
                if let Ok(mut g) = out.lock() {
                    g.extend(fresh);
                }
                post(NEW);
            }
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
}
