//! Volume, mute and the sound level for the music bars, from the default
//! speakers. Runs on its own thread.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::core::{implement, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub enum Cmd {
    Nudge(f32),
    ToggleMute,
    DeviceChanged,
    /// The music bars started or stopped wanting the sound level.
    Wake,
}

#[derive(Default)]
pub struct Meter {
    pub want: AtomicBool,
    pub level: AtomicU32,
}

/// lParam bits sent with the volume message.
pub const ANNOUNCE: isize = 1;
pub const MUTED: isize = 2;

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCb {
    hwnd: isize,
    msg: u32,
}

impl IAudioEndpointVolumeCallback_Impl for VolumeCb_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if let Some(d) = unsafe { data.as_ref() } {
            post(self.hwnd, self.msg, d.fMasterVolume, d.bMuted.as_bool(), true);
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceCb {
    tx: Sender<Cmd>,
}

impl IMMNotificationClient_Impl for DeviceCb_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> windows::core::Result<()> {
        if flow == eRender && role == eConsole {
            let _ = self.tx.send(Cmd::DeviceChanged);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

fn post(hwnd: isize, msg: u32, level: f32, muted: bool, announce: bool) {
    let lp = if announce { ANNOUNCE } else { 0 } | if muted { MUTED } else { 0 };
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as _)), msg, WPARAM((level.clamp(0.0, 1.0) * 10000.0) as usize), LPARAM(lp));
    }
}

pub fn run(hwnd: isize, msg: u32, rx: Receiver<Cmd>, tx: Sender<Cmd>, meter: Arc<Meter>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let Ok(enumerator) = (unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }) else {
        return;
    };
    let device_cb: IMMNotificationClient = DeviceCb { tx }.into();
    unsafe {
        let _ = enumerator.RegisterEndpointNotificationCallback(&device_cb);
    }
    let vol_cb: IAudioEndpointVolumeCallback = VolumeCb { hwnd, msg }.into();
    loop {
        // (Re)connect to the default speakers.
        let dev = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) };
        let parts = dev.ok().and_then(|d| unsafe {
            let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).ok()?;
            let m: Option<IAudioMeterInformation> = d.Activate(CLSCTX_ALL, None).ok();
            Some((v, m))
        });
        let Some((vol, met)) = parts else {
            // No speakers right now; wait for a device change.
            match rx.recv() {
                Ok(_) => continue,
                Err(_) => return,
            }
        };
        unsafe {
            let _ = vol.RegisterControlChangeNotify(&vol_cb);
            let level = vol.GetMasterVolumeLevelScalar().unwrap_or(0.0);
            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            post(hwnd, msg, level, muted, false);
        }
        let reconnect = loop {
            let want = meter.want.load(Ordering::Relaxed);
            let wait = if want { Duration::from_millis(30) } else { Duration::from_secs(5) };
            match rx.recv_timeout(wait) {
                Ok(Cmd::DeviceChanged) => break true,
                Ok(Cmd::Wake) => {}
                Ok(Cmd::Nudge(d)) => unsafe {
                    let v = vol.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                    let nv = ((v + d) * 50.0).round() / 50.0;
                    let _ = vol.SetMasterVolumeLevelScalar(nv.clamp(0.0, 1.0), std::ptr::null());
                    if d > 0.0 && vol.GetMute().map(|b| b.as_bool()).unwrap_or(false) {
                        let _ = vol.SetMute(false, std::ptr::null());
                    }
                },
                Ok(Cmd::ToggleMute) => unsafe {
                    let m = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    let _ = vol.SetMute(!m, std::ptr::null());
                },
                Err(RecvTimeoutError::Timeout) => {
                    if want {
                        let peak = met.as_ref().and_then(|m| unsafe { m.GetPeakValue().ok() }).unwrap_or(0.0);
                        meter.level.store(peak.to_bits(), Ordering::Relaxed);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break false,
            }
        };
        unsafe {
            let _ = vol.UnregisterControlChangeNotify(&vol_cb);
        }
        if !reconnect {
            unsafe {
                let _ = enumerator.UnregisterEndpointNotificationCallback(&device_cb);
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}
