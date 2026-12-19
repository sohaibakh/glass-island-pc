//! The island's state: what it shows, how big it is, and its animations.
//! The Windows shell feeds events in and asks for frames; the preview tool
//! does the same with made-up events.

use crate::anim::{approach, Spring};
use crate::geom::R;
use crate::settings::Settings;
use crate::text::{TextEngine, Weight};
use std::sync::Arc;
use tiny_skia::Pixmap;

/// The window is this size (logical pixels, before DPI scaling); the pill
/// sits at the top centre of it and everything else stays transparent.
pub const WIN_W: f32 = 480.0;
pub const WIN_H: f32 = 262.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clock {
    pub time: String,
    pub suffix: String,
    pub date: String,
    pub long_date: String,
}

#[derive(Clone)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    /// Seconds. `duration` is 0 when the app doesn't share a timeline.
    pub position: f32,
    pub duration: f32,
    /// Island time (seconds) when `position` was read.
    pub position_at: f64,
    pub art: Option<Arc<Pixmap>>,
    pub accent: Option<[u8; 3]>,
    pub can_prev: bool,
    pub can_next: bool,
}

impl MediaInfo {
    pub fn position_now(&self, now: f64) -> f32 {
        let p = if self.playing { self.position + (now - self.position_at) as f32 } else { self.position };
        if self.duration > 0.0 {
            p.clamp(0.0, self.duration)
        } else {
            p.max(0.0)
        }
    }
    fn same_track(&self, other: &MediaInfo) -> bool {
        self.title == other.title && self.artist == other.artist
    }
}

/// Something copied, kept in the island's clipboard list.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub text: String,
    /// One line, spaces tidied, for showing.
    pub display: String,
    pub pinned: bool,
}

impl Clip {
    pub fn new(text: &str, pinned: bool) -> Clip {
        let mut display = String::new();
        for word in text.split_whitespace() {
            if display.len() > 240 {
                break;
            }
            if !display.is_empty() {
                display.push(' ');
            }
            display.push_str(word);
        }
        Clip { text: text.to_string(), display, pinned }
    }
}

pub const CLIP_MAX_RECENT: usize = 25;
pub const CLIP_MAX_PINNED: usize = 10;
/// Longer copies (a whole document) aren't kept.
pub const CLIP_MAX_CHARS: usize = 20_000;
/// Height of the clipboard strip under the open island.
pub const STRIP_H: f32 = 40.0;
pub const CLIP_HEAD: f32 = 42.0;
pub const CLIP_ROW: f32 = 30.0;
pub const CLIP_ROWS: usize = 5;

/// A clip shown as a chip in the strip: where, which clip, and its text cut to fit.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub rect: R,
    pub clip: usize,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatteryInfo {
    pub percent: u8,
    pub plugged_in: bool,
    pub saver: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PeekData {
    Volume { level: f32, muted: bool },
    Caps(bool),
    Power { percent: u8, plugged_in: bool },
    LowBattery(u8),
    Track,
    Notification { app: String, title: String, body: String },
    Message { title: String, detail: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeekKind {
    Volume,
    Caps,
    Power,
    LowBattery,
    Track,
    Notification,
    Message,
}

impl PeekData {
    pub fn kind(&self) -> PeekKind {
        match self {
            PeekData::Volume { .. } => PeekKind::Volume,
            PeekData::Caps(_) => PeekKind::Caps,
            PeekData::Power { .. } => PeekKind::Power,
            PeekData::LowBattery(_) => PeekKind::LowBattery,
            PeekData::Track => PeekKind::Track,
            PeekData::Notification { .. } => PeekKind::Notification,
            PeekData::Message { .. } => PeekKind::Message,
        }
    }
    fn priority(&self) -> u8 {
        match self.kind() {
            PeekKind::Track => 1,
            PeekKind::Volume | PeekKind::Caps => 2,
            PeekKind::Power | PeekKind::Message => 3,
            PeekKind::LowBattery | PeekKind::Notification => 4,
        }
    }
    fn seconds(&self) -> f64 {
        match self.kind() {
            PeekKind::Volume => 1.6,
            PeekKind::Caps => 1.5,
            PeekKind::Power => 3.0,
            PeekKind::LowBattery => 5.0,
            PeekKind::Track => 3.2,
            PeekKind::Notification => 5.5,
            PeekKind::Message => 3.5,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Peek {
    pub data: PeekData,
    pub until: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Idle,
    Music,
    Peek(PeekKind),
    ExpandedMusic,
    ExpandedHome,
    ExpandedClips,
}

impl View {
    pub fn is_expanded(self) -> bool {
        matches!(self, View::ExpandedMusic | View::ExpandedHome | View::ExpandedClips)
    }
}

/// Something the user clicked on the expanded island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    PlayPause,
    Next,
    Prev,
    /// Seek to this fraction of the track.
    Seek(f32),
    ToggleMute,
    /// Put this clip (index into `clips`) back on the clipboard.
    CopyClip(usize),
    PinClip(usize),
    ClearClips,
    OpenClips,
    CloseClips,
}

pub struct Layer {
    pub view: View,
    pub alpha: Spring,
}

/// What the shell should do about frames after an update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameNeed {
    /// Something is moving: draw again soon (about 60 fps).
    pub animating: bool,
    /// Music bars or a progress bar are live: draw at about 30 fps.
    pub live: bool,
    /// Nothing moving until this island time (a peek ends, etc.).
    pub wake_at: Option<f64>,
}

pub struct Island {
    pub settings: Settings,
    pub clock: Clock,
    pub media: Option<MediaInfo>,
    pub battery: Option<BatteryInfo>,
    pub volume: Option<(f32, bool)>,
    pub caps: Option<bool>,
    pub peek: Option<Peek>,
    pub expanded: bool,
    pub visible: bool,
    pub now: f64,
    pub w: Spring,
    pub h: Spring,
    pub r: Spring,
    pub presence: Spring,
    pub glow: Spring,
    pub glow_rgb: [f32; 3],
    pub layers: Vec<Layer>,
    pub bars: [f32; 4],
    meter: Option<f32>,
    paused_at: Option<f64>,
    hover_since: Option<f64>,
    leave_since: Option<f64>,
    last_user_action: f64,
    idle_w: f32,
    idle_key: String,
    /// Clipboard list, newest first.
    pub clips: Vec<Clip>,
    /// Changes whenever the list changes (for saving and layout).
    pub clips_rev: u64,
    pub clip_page: bool,
    pub clip_scroll: usize,
    /// The clip just copied, and until when it says "Copied".
    pub clip_flash: Option<(usize, f64)>,
    pub chips: Vec<Chip>,
    chips_key: String,
    wait_leave: bool,
    /// Grows upwards from the bottom of the window (sitting on the taskbar)
    /// instead of downwards from the top.
    pub dock_bottom: bool,
    /// Space between the pill and the window's top (or bottom) edge.
    pub gap: f32,
    /// Where the mouse is over the open island, and whether it's pressed.
    pub hover: Option<(f32, f32)>,
    pub pressed: bool,
}

const MUSIC_LINGER: f64 = 20.0;
pub const DEFAULT_ACCENT: [u8; 3] = [120, 160, 255];

impl Island {
    pub fn new(settings: Settings, now: f64) -> Island {
        let mut s = Island {
            settings,
            clock: Clock::default(),
            media: None,
            battery: None,
            volume: None,
            caps: None,
            peek: None,
            expanded: false,
            visible: true,
            now,
            w: Spring::new(96.0, 0.42, 0.72, 0.05),
            h: Spring::new(30.0, 0.42, 0.78, 0.05),
            r: Spring::new(15.0, 0.42, 0.85, 0.05),
            presence: Spring::new(0.0, 0.45, 0.75, 0.002),
            glow: Spring::new(0.0, 0.5, 1.0, 0.004),
            glow_rgb: [DEFAULT_ACCENT[0] as f32, DEFAULT_ACCENT[1] as f32, DEFAULT_ACCENT[2] as f32],
            layers: vec![Layer { view: View::Idle, alpha: Spring::new(1.0, 0.3, 1.0, 0.004) }],
            bars: [0.2; 4],
            meter: None,
            paused_at: None,
            hover_since: None,
            leave_since: None,
            last_user_action: -100.0,
            idle_w: 96.0,
            idle_key: String::new(),
            clips: Vec::new(),
            clips_rev: 0,
            clip_page: false,
            clip_scroll: 0,
            clip_flash: None,
            chips: Vec::new(),
            chips_key: String::new(),
            wait_leave: false,
            dock_bottom: false,
            gap: 8.0,
            hover: None,
            pressed: false,
        };
        s.gap = s.settings.top_gap;
        s.presence.set_target(1.0);
        s
    }

    // ----- inputs -----

    pub fn set_clock(&mut self, c: Clock) {
        self.clock = c;
    }

    pub fn set_media(&mut self, m: Option<MediaInfo>) {
        let now = self.now;
        if let Some(new) = &m {
            let was_playing = self.media.as_ref().map(|o| o.playing).unwrap_or(false);
            let new_track = self.media.as_ref().map(|o| !o.same_track(new)).unwrap_or(true);
            if new.playing {
                self.paused_at = None;
            } else if was_playing || self.paused_at.is_none() {
                self.paused_at = Some(if was_playing { now } else { now - MUSIC_LINGER });
            }
            if new_track
                && new.playing
                && !new.title.is_empty()
                && self.settings.show_music
                && self.settings.show_track_changes
                && !self.expanded
                && now - self.last_user_action > 3.0
            {
                self.show_peek(PeekData::Track);
            }
        } else {
            self.paused_at = None;
            if matches!(self.peek.as_ref().map(|p| p.data.kind()), Some(PeekKind::Track)) {
                self.peek = None;
            }
        }
        self.media = m;
    }

    /// `announce` is false for the first reading at start-up.
    pub fn set_volume(&mut self, level: f32, muted: bool, announce: bool) {
        let level = level.clamp(0.0, 1.0);
        let changed = match self.volume {
            Some((l, m)) => (l - level).abs() > 0.004 || m != muted,
            None => true,
        };
        self.volume = Some((level, muted));
        if announce && changed && self.settings.show_volume && !self.expanded {
            self.show_peek(PeekData::Volume { level, muted });
        }
    }

    pub fn set_battery(&mut self, b: Option<BatteryInfo>, announce: bool) {
        let old = self.battery;
        self.battery = b;
        let (Some(b), true) = (b, announce && self.settings.show_battery) else { return };
        if let Some(o) = old {
            if o.plugged_in != b.plugged_in {
                self.show_peek(PeekData::Power { percent: b.percent, plugged_in: b.plugged_in });
                return;
            }
            let lim = self.settings.low_battery_percent;
            let crossed = |x: u8| o.percent > x && b.percent <= x;
            if !b.plugged_in && (crossed(lim) || crossed(10) || crossed(5)) {
                self.show_peek(PeekData::LowBattery(b.percent));
            }
        }
    }

    pub fn set_caps(&mut self, on: bool, announce: bool) {
        let changed = self.caps != Some(on);
        self.caps = Some(on);
        if announce && changed && self.settings.show_caps_lock && !self.expanded {
            self.show_peek(PeekData::Caps(on));
        }
    }

    pub fn notify(&mut self, app: &str, title: &str, body: &str) {
        if self.settings.show_notifications {
            self.show_peek(PeekData::Notification { app: app.into(), title: title.into(), body: body.into() });
        }
    }

    /// A short message from the app itself, like "Island paused".
    pub fn message(&mut self, title: &str, detail: &str) {
        self.show_peek(PeekData::Message { title: title.into(), detail: detail.into() });
    }

    fn show_peek(&mut self, data: PeekData) {
        let now = self.now;
        if let Some(p) = &self.peek {
            if p.until > now && p.data.priority() > data.priority() {
                return;
            }
        }
        let until = now + data.seconds();
        self.peek = Some(Peek { data, until });
    }

    pub fn set_meter(&mut self, level: Option<f32>) {
        self.meter = level;
    }

    pub fn set_visible(&mut self, v: bool) {
        self.visible = v;
        if !v {
            self.expanded = false;
            self.hover_since = None;
            self.leave_since = None;
        }
    }

    pub fn user_acted(&mut self) {
        self.last_user_action = self.now;
    }

    // ----- clipboard list -----

    /// Adds copied text to the top of the list. Returns false when it
    /// isn't kept (empty, too long, or the list is switched off).
    pub fn add_clip(&mut self, text: &str) -> bool {
        if !self.settings.clipboard || text.trim().is_empty() || text.chars().count() > CLIP_MAX_CHARS {
            return false;
        }
        let pinned = match self.clips.iter().position(|c| c.text == text) {
            Some(i) => self.clips.remove(i).pinned,
            None => false,
        };
        self.clips.insert(0, Clip::new(text, pinned));
        self.trim_clips();
        self.clip_flash = None;
        self.clips_rev += 1;
        true
    }

    /// Puts back a list saved earlier (newest first).
    pub fn restore_clips(&mut self, saved: Vec<(String, bool)>) {
        self.clips = saved
            .into_iter()
            .filter(|(t, _)| !t.trim().is_empty() && t.chars().count() <= CLIP_MAX_CHARS)
            .map(|(t, p)| Clip::new(&t, p))
            .collect();
        let mut pins = 0;
        for c in &mut self.clips {
            if c.pinned {
                pins += 1;
                c.pinned = pins <= CLIP_MAX_PINNED;
            }
        }
        self.trim_clips();
        self.clips_rev += 1;
    }

    /// Forgets every clip, pinned ones too.
    pub fn forget_clips(&mut self) {
        self.clips.clear();
        self.clip_page = false;
        self.clip_scroll = 0;
        self.clip_flash = None;
        self.clips_rev += 1;
    }

    fn trim_clips(&mut self) {
        let mut recent = 0;
        self.clips.retain(|c| {
            if c.pinned {
                true
            } else {
                recent += 1;
                recent <= CLIP_MAX_RECENT
            }
        });
    }

    /// Clips in the order they're shown: pinned first, then newest first.
    pub fn clip_order(&self) -> Vec<usize> {
        let pinned = (0..self.clips.len()).filter(|&i| self.clips[i].pinned);
        let rest = (0..self.clips.len()).filter(|&i| !self.clips[i].pinned);
        pinned.chain(rest).collect()
    }

    pub fn toggle_pin(&mut self, i: usize) -> bool {
        let pinned_now = self.clips.iter().filter(|c| c.pinned).count();
        let Some(c) = self.clips.get_mut(i) else { return false };
        if !c.pinned && pinned_now >= CLIP_MAX_PINNED {
            return false;
        }
        c.pinned = !c.pinned;
        self.trim_clips();
        self.clip_flash = None;
        self.clips_rev += 1;
        true
    }

    /// Removes everything that isn't pinned.
    pub fn clear_clips(&mut self) {
        self.clips.retain(|c| c.pinned);
        self.clip_scroll = 0;
        self.clip_flash = None;
        self.clips_rev += 1;
    }

    /// A clip was put back on the clipboard: show "Copied" on it.
    pub fn clip_copied(&mut self, i: usize) {
        if i < self.clips.len() {
            self.clip_flash = Some((i, self.now + 1.2));
            self.clips_rev += 1;
        }
        self.user_acted();
    }

    pub fn open_clips(&mut self, open: bool) {
        self.clip_page = open;
        self.clip_scroll = 0;
        self.user_acted();
    }

    pub fn scroll_clips(&mut self, rows: i32) {
        let max = self.clips.len().saturating_sub(CLIP_ROWS);
        self.clip_scroll = (self.clip_scroll as i32 + rows).clamp(0, max as i32) as usize;
    }

    /// True when a view has the clipboard strip along its bottom.
    pub fn has_strip(&self, v: View) -> bool {
        self.settings.clipboard && !self.clips.is_empty() && matches!(v, View::ExpandedMusic | View::ExpandedHome)
    }

    pub fn strip_rect(&self, v: View) -> R {
        let c = self.content_rect(v);
        R::new(c.x, c.bottom() - STRIP_H, c.w, STRIP_H)
    }

    pub fn flashing(&self, i: usize) -> bool {
        matches!(self.clip_flash, Some((f, t)) if f == i && t > self.now)
    }

    /// Lays out the chips in the strip (needs text sizes, so it runs in update).
    fn layout_chips(&mut self, view: View, text: &TextEngine) {
        if !self.has_strip(view) {
            self.chips.clear();
            self.chips_key.clear();
            return;
        }
        let strip = self.strip_rect(view);
        let key = format!("{}|{:?}|{}|{}", self.clips_rev, strip, self.clips.len(), self.flashing(0));
        if key == self.chips_key {
            return;
        }
        self.chips_key = key;
        self.chips.clear();
        let mut x = strip.x + 52.0;
        let limit = strip.right() - 64.0;
        for i in self.clip_order() {
            let label = if self.flashing(i) {
                "Copied".to_string()
            } else {
                text.fit(&self.clips[i].display, 12.5, Weight::Regular, 96.0)
            };
            let w = text.measure(&label, 12.5, Weight::Regular) + 24.0 + if self.clips[i].pinned { 10.0 } else { 0.0 };
            if x + w > limit {
                break;
            }
            self.chips.push(Chip { rect: R::new(x, strip.y + 7.0, w, 26.0), clip: i, label });
            x += w + 6.0;
        }
    }

    /// Closes the island; it opens again on hover only after the mouse has
    /// moved away first (used after pasting a clip).
    pub fn close_until_left(&mut self) {
        self.set_expanded(false);
        self.wait_leave = true;
    }

    pub fn set_expanded(&mut self, e: bool) {
        if e != self.expanded {
            self.expanded = e;
            self.clip_page = false;
            self.hover_since = None;
            self.leave_since = None;
            if e {
                // A peek isn't needed while the full view is open.
                if !matches!(self.peek.as_ref().map(|p| p.data.kind()), Some(PeekKind::Notification)) {
                    self.peek = None;
                }
            }
        }
    }

    /// Feeds the mouse position (window coordinates, logical pixels; None when
    /// the pointer isn't near). Returns true while a hover is pending, so the
    /// shell keeps checking quickly.
    pub fn pointer(&mut self, pos: Option<(f32, f32)>, button_down: bool) -> bool {
        let now = self.now;
        let pill = self.pill_rect();
        let inside = |m: f32| pos.map(|(x, y)| pill.inflate(m).contains(x, y)).unwrap_or(false);
        if !self.visible {
            return false;
        }
        if !self.expanded {
            if self.wait_leave {
                // Closed on purpose: don't reopen until the mouse has left.
                if !inside(3.0) {
                    self.wait_leave = false;
                }
                self.hover_since = None;
                return false;
            }
            if self.settings.expand_on_hover && inside(3.0) && !button_down {
                let since = *self.hover_since.get_or_insert(now);
                if now - since >= self.settings.hover_delay_ms as f64 / 1000.0 {
                    self.set_expanded(true);
                    return false;
                }
                return true;
            }
            self.hover_since = None;
            false
        } else {
            if inside(14.0) {
                self.leave_since = None;
                return false;
            }
            let since = *self.leave_since.get_or_insert(now);
            if now - since >= self.settings.collapse_delay_ms as f64 / 1000.0 {
                self.set_expanded(false);
                return false;
            }
            true
        }
    }

    // ----- what to show -----

    pub fn music_active(&self) -> bool {
        match (&self.media, self.settings.show_music) {
            (Some(m), true) => {
                !m.title.is_empty()
                    && (m.playing || self.paused_at.map(|t| self.now - t < MUSIC_LINGER).unwrap_or(false))
            }
            _ => false,
        }
    }

    pub fn view(&self) -> View {
        if self.expanded {
            if self.clip_page && self.settings.clipboard {
                return View::ExpandedClips;
            }
            let has_music = self.settings.show_music && self.media.as_ref().map(|m| !m.title.is_empty()).unwrap_or(false);
            return if has_music { View::ExpandedMusic } else { View::ExpandedHome };
        }
        if let Some(p) = &self.peek {
            if p.until > self.now {
                return View::Peek(p.data.kind());
            }
        }
        if self.music_active() {
            View::Music
        } else {
            View::Idle
        }
    }

    pub fn has_timeline(&self) -> bool {
        self.media.as_ref().map(|m| m.duration > 1.0).unwrap_or(false)
    }

    /// Target size (w, h, corner radius) of a view, logical pixels.
    pub fn size_of(&self, v: View) -> (f32, f32, f32) {
        match v {
            View::Idle => (self.idle_w, 30.0, 15.0),
            View::Music => (290.0, 34.0, 17.0),
            View::Peek(k) => match k {
                PeekKind::Volume => (280.0, 34.0, 17.0),
                PeekKind::Caps => (230.0, 34.0, 17.0),
                PeekKind::Power | PeekKind::LowBattery => (270.0, 34.0, 17.0),
                PeekKind::Track => (350.0, 58.0, 24.0),
                PeekKind::Notification => (390.0, 66.0, 26.0),
                PeekKind::Message => (300.0, 50.0, 22.0),
            },
            View::ExpandedMusic => {
                let h = if self.has_timeline() { 162.0 } else { 134.0 };
                (410.0, h + if self.has_strip(v) { STRIP_H } else { 0.0 }, 32.0)
            }
            View::ExpandedHome => (if self.has_strip(v) { 400.0 } else { 350.0 }, 108.0 + if self.has_strip(v) { STRIP_H } else { 0.0 }, 30.0),
            View::ExpandedClips => {
                let rows = self.clips.len().clamp(1, CLIP_ROWS) as f32;
                (410.0, CLIP_HEAD + rows * CLIP_ROW + 10.0, 30.0)
            }
        }
    }

    pub fn idle_text(&self) -> String {
        let mut s = String::new();
        if self.settings.show_date && !self.clock.date.is_empty() {
            s.push_str(&self.clock.date);
            s.push_str("  ");
        }
        s.push_str(&self.clock.time);
        s
    }

    fn update_idle_width(&mut self, text: &TextEngine) {
        let key = format!("{}|{}|{}|{}", self.idle_text(), self.clock.suffix, self.settings.show_clock, self.settings.show_date);
        if key == self.idle_key {
            return;
        }
        self.idle_key = key;
        self.idle_w = if self.settings.show_clock && !self.clock.time.is_empty() {
            let mut w = text.measure(&self.idle_text(), 13.5, Weight::Semibold);
            if !self.clock.suffix.is_empty() {
                w += 4.0 + text.measure(&self.clock.suffix, 10.5, Weight::Semibold);
            }
            (w + 40.0).max(96.0)
        } else {
            86.0
        };
    }

    /// The pill as drawn right now, in window coordinates (logical pixels).
    pub fn pill_rect(&self) -> R {
        let p = self.presence.value.clamp(0.0, 1.2);
        let s = 0.55 + 0.45 * p;
        let w = self.w.value * s;
        let h = self.h.value * s;
        R::new(WIN_W / 2.0 - w / 2.0, self.anchor_y(h), w, h)
    }

    /// Top edge of something h tall, sitting against the island's anchor.
    pub fn anchor_y(&self, h: f32) -> f32 {
        if self.dock_bottom {
            WIN_H - self.gap - h
        } else {
            self.gap
        }
    }

    /// The edge the island grows from (window y, logical pixels).
    pub fn anchor_edge(&self) -> f32 {
        if self.dock_bottom {
            WIN_H - self.gap
        } else {
            self.gap
        }
    }

    /// Where a view's content sits when the pill has its target size.
    pub fn content_rect(&self, v: View) -> R {
        let (w, h, _) = self.size_of(v);
        R::new(WIN_W / 2.0 - w / 2.0, self.anchor_y(h), w, h)
    }

    /// The content rect without the clipboard strip along the bottom.
    pub fn main_rect(&self, v: View) -> R {
        let mut c = self.content_rect(v);
        if self.has_strip(v) {
            c.h -= STRIP_H;
        }
        c
    }

    pub fn fully_hidden(&self) -> bool {
        !self.visible && self.presence.value <= 0.01 && self.presence.settled()
    }

    pub fn glow_target(&self, v: View) -> (f32, [u8; 3]) {
        let accent = self
            .media
            .as_ref()
            .and_then(|m| m.accent)
            .filter(|_| self.settings.glow_from_album_art)
            .unwrap_or(DEFAULT_ACCENT);
        let (a, c) = match v {
            View::Idle => (0.0, DEFAULT_ACCENT),
            View::Music => (0.5, accent),
            View::ExpandedMusic => (0.75, accent),
            View::ExpandedHome | View::ExpandedClips => (0.4, DEFAULT_ACCENT),
            View::Peek(k) => match k {
                PeekKind::Track => (0.65, accent),
                PeekKind::Volume | PeekKind::Message => (0.5, DEFAULT_ACCENT),
                PeekKind::Caps => (0.45, [210, 215, 255]),
                PeekKind::Power => {
                    let plugged = matches!(self.peek.as_ref().map(|p| &p.data), Some(PeekData::Power { plugged_in: true, .. }));
                    (0.6, if plugged { [60, 220, 110] } else { [255, 255, 255] })
                }
                PeekKind::LowBattery => (0.75, [255, 70, 60]),
                PeekKind::Notification => (0.55, [255, 180, 70]),
            },
        };
        (if self.settings.glow { a } else { 0.0 }, c)
    }

    // ----- animation -----

    /// Moves time forward and steps every animation.
    pub fn update(&mut self, now: f64, text: &TextEngine) -> FrameNeed {
        let dt = ((now - self.now) as f32).clamp(0.0, 0.1);
        self.now = now;
        if let Some(p) = &self.peek {
            if p.until <= now {
                self.peek = None;
            }
        }
        self.update_idle_width(text);
        if matches!(self.clip_flash, Some((_, t)) if t <= now) {
            self.clip_flash = None;
            self.clips_rev += 1;
        }
        let view = if self.visible { self.view() } else { self.layers.last().map(|l| l.view).unwrap_or(View::Idle) };
        self.layout_chips(view, text);

        // Cross-fade content layers.
        let top = self.layers.last().map(|l| l.view);
        if top != Some(view) {
            for l in &mut self.layers {
                l.alpha.set_target(0.0);
            }
            if let Some(i) = self.layers.iter().position(|l| l.view == view) {
                let mut l = self.layers.remove(i);
                l.alpha.set_target(1.0);
                self.layers.push(l);
            } else {
                let mut a = Spring::new(0.0, 0.32, 1.0, 0.004);
                a.set_target(1.0);
                self.layers.push(Layer { view, alpha: a });
            }
        }
        let n = self.layers.len();
        self.layers.retain(|l| !(l.alpha.target == 0.0 && l.alpha.value <= 0.005));
        if self.layers.len() != n && self.layers.is_empty() {
            self.layers.push(Layer { view, alpha: Spring::new(1.0, 0.3, 1.0, 0.004) });
        }

        let (w, h, r) = self.size_of(view);
        self.w.set_target(w);
        self.h.set_target(h);
        self.r.set_target(r);
        self.presence.set_target(if self.visible { 1.0 } else { 0.0 });
        let (ga, gc) = self.glow_target(view);
        self.glow.set_target(ga);

        for s in [&mut self.w, &mut self.h, &mut self.r, &mut self.presence, &mut self.glow] {
            s.step(dt);
        }
        // Content fades out quickly and in a little later than the pill moves.
        for l in &mut self.layers {
            let speed = if l.alpha.target == 0.0 { 2.2 } else { 1.0 };
            l.alpha.step(dt * speed);
        }
        let mut colour_moving = false;
        for i in 0..3 {
            let before = self.glow_rgb[i];
            self.glow_rgb[i] = approach(before, gc[i] as f32, 6.0, dt);
            if (self.glow_rgb[i] - gc[i] as f32).abs() < 0.5 {
                self.glow_rgb[i] = gc[i] as f32;
            } else {
                colour_moving = true;
            }
        }

        // Music bars.
        let playing = self.media.as_ref().map(|m| m.playing).unwrap_or(false);
        let bars_shown = playing && matches!(view, View::Music | View::ExpandedMusic | View::Peek(PeekKind::Track));
        let t = now as f32;
        for i in 0..4 {
            let fi = i as f32;
            let target = if !playing {
                0.18
            } else if let (Some(m), true) = (self.meter, self.settings.music_bars_follow_sound) {
                let wobble = 0.55 + 0.45 * ((t * (7.0 + fi * 2.3) + fi * 1.7).sin() * 0.5 + 0.5);
                (0.15 + m.powf(0.6) * 1.1 * wobble).clamp(0.12, 1.0)
            } else {
                let a = (t * (5.1 + fi * 1.9) + fi * 2.1).sin() * 0.5 + 0.5;
                let b = (t * (2.3 + fi * 0.7) + fi).sin() * 0.5 + 0.5;
                0.2 + 0.75 * (a * 0.6 + b * 0.4)
            };
            self.bars[i] = approach(self.bars[i], target, 16.0, dt);
        }

        let animating = !(self.w.settled()
            && self.h.settled()
            && self.r.settled()
            && self.presence.settled()
            && self.glow.settled()
            && self.layers.iter().all(|l| l.alpha.settled())
            && !colour_moving);
        let progress_live = view == View::ExpandedMusic && playing && self.has_timeline();
        let live = self.visible && (bars_shown || progress_live);
        let mut wake_at = self.peek.as_ref().map(|p| p.until);
        if let (Some(p), false) = (self.paused_at, playing) {
            if self.media.is_some() && now - p < MUSIC_LINGER {
                let t = p + MUSIC_LINGER;
                wake_at = Some(wake_at.map_or(t, |w| w.min(t)));
            }
        }
        if let Some((_, t)) = self.clip_flash {
            wake_at = Some(wake_at.map_or(t, |w| w.min(t)));
        }
        FrameNeed { animating, live, wake_at }
    }

    /// Runs the animation forward until it rests (for previews and tests).
    pub fn settle(&mut self, text: &TextEngine) {
        let mut t = self.now;
        for _ in 0..400 {
            t += 1.0 / 60.0;
            if !self.update(t, text).animating {
                break;
            }
        }
    }

    /// Where things sit on the clipboard page.
    pub fn clip_page_layout(&self) -> ClipPage {
        let c = self.content_rect(View::ExpandedClips);
        let order = self.clip_order();
        let rows = order
            .iter()
            .skip(self.clip_scroll)
            .take(CLIP_ROWS)
            .enumerate()
            .map(|(k, &i)| {
                let y = c.y + CLIP_HEAD + k as f32 * CLIP_ROW;
                (R::new(c.x + 10.0, y, c.w - 56.0, CLIP_ROW), R::new(c.right() - 44.0, y, 30.0, CLIP_ROW), i)
            })
            .collect();
        ClipPage {
            back: R::new(c.x + 10.0, c.y + 8.0, 30.0, 30.0),
            title: (c.x + 44.0, c.y + 28.0),
            clear: R::new(c.right() - 74.0, c.y + 8.0, 60.0, 30.0),
            rows,
            more_above: self.clip_scroll > 0,
            more_below: self.clip_scroll + CLIP_ROWS < order.len(),
        }
    }

    /// The clipboard strip's button that opens the full list.
    pub fn strip_buttons(&self, v: View) -> (R, R) {
        let st = self.strip_rect(v);
        (R::new(st.x + 14.0, st.y + 5.0, 30.0, 30.0), R::new(st.right() - 60.0, st.y + 5.0, 48.0, 30.0))
    }

    /// True when a point is on the pill itself.
    pub fn on_pill(&self, x: f32, y: f32) -> bool {
        self.pill_rect().contains(x, y)
    }

    /// What the user clicked, if anything (window coordinates, logical px).
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.target_at(x, y).map(|t| t.0)
    }

    /// The control under the mouse, with the shape to light up behind it
    /// (rect and corner radius; an empty rect means no highlight).
    pub fn target_at(&self, x: f32, y: f32) -> Option<(Action, R, f32)> {
        if !self.expanded {
            return None;
        }
        let view = self.view();
        if self.has_strip(view) && self.strip_rect(view).contains(x, y) {
            for chip in &self.chips {
                if chip.rect.inflate(2.0).contains(x, y) {
                    return Some((Action::CopyClip(chip.clip), chip.rect, 13.0));
                }
            }
            let (icon, all) = self.strip_buttons(view);
            if icon.contains(x, y) {
                return Some((Action::OpenClips, icon, 15.0));
            }
            if all.contains(x, y) {
                return Some((Action::OpenClips, all, 15.0));
            }
            return None;
        }
        match view {
            View::ExpandedClips => {
                let l = self.clip_page_layout();
                if l.back.contains(x, y) {
                    return Some((Action::CloseClips, l.back, 15.0));
                }
                if l.clear.contains(x, y) && self.clips.iter().any(|c| !c.pinned) {
                    return Some((Action::ClearClips, l.clear, 15.0));
                }
                for (row, pin, i) in &l.rows {
                    if pin.contains(x, y) {
                        return Some((Action::PinClip(*i), R::new(pin.x, pin.y + 1.0, pin.w, pin.h - 2.0), 15.0));
                    }
                    if row.contains(x, y) {
                        return Some((Action::CopyClip(*i), R::new(row.x, row.y + 1.0, row.w, row.h - 2.0), 9.0));
                    }
                }
                None
            }
            View::ExpandedMusic => {
                let l = crate::render::music_layout(self.main_rect(View::ExpandedMusic), self.has_timeline());
                let near = |c: (f32, f32), r: f32| (x - c.0).powi(2) + (y - c.1).powi(2) <= r * r;
                let circle = |c: (f32, f32), r: f32| R::new(c.0 - r, c.1 - r, r * 2.0, r * 2.0);
                if near(l.play, 22.0) {
                    return Some((Action::PlayPause, circle(l.play, 21.0), 21.0));
                }
                if near(l.next, 20.0) {
                    return Some((Action::Next, circle(l.next, 19.0), 19.0));
                }
                if near(l.prev, 20.0) {
                    return Some((Action::Prev, circle(l.prev, 19.0), 19.0));
                }
                if let Some(bar) = l.progress {
                    if bar.inflate(8.0).contains(x, y) {
                        return Some((Action::Seek(((x - bar.x) / bar.w).clamp(0.0, 1.0)), R::new(0.0, 0.0, 0.0, 0.0), 0.0));
                    }
                }
                None
            }
            View::ExpandedHome => {
                let l = crate::render::home_layout(self.main_rect(View::ExpandedHome));
                if l.volume.inflate(6.0).contains(x, y) {
                    Some((Action::ToggleMute, l.volume.inflate(4.0), 15.0))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// The highlight behind the control under the mouse: rect, radius and strength.
    pub fn highlight(&self) -> Option<(R, f32, f32)> {
        let (x, y) = self.hover?;
        let (_, r, rad) = self.target_at(x, y)?;
        if r.w <= 0.0 {
            return None;
        }
        Some((r, rad, if self.pressed { 0.2 } else { 0.11 }))
    }

    /// Tells the island where the mouse is. Returns true when the lit-up
    /// control changed, so the island needs drawing again.
    pub fn set_hover(&mut self, pos: Option<(f32, f32)>, pressed: bool) -> bool {
        let pos = if self.expanded { pos } else { None };
        let before = self.highlight().map(|h| (h.0, h.2));
        self.hover = pos;
        self.pressed = pressed && pos.is_some();
        let after = self.highlight().map(|h| (h.0, h.2));
        before.map(|(r, a)| (r.x, r.y, r.w, a)) != after.map(|(r, a)| (r.x, r.y, r.w, a))
    }
}

pub struct ClipPage {
    pub back: R,
    pub title: (f32, f32),
    pub clear: R,
    /// Each shown row: the row, its pin button, and which clip.
    pub rows: Vec<(R, R, usize)>,
    pub more_above: bool,
    pub more_below: bool,
}

/// A readable app name from a media session's app id, for example
/// "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" or "chrome.exe".
pub fn pretty_app_name(id: &str) -> String {
    let mut s = id.rsplit('!').next().unwrap_or(id).trim();
    s = s.rsplit(['\\', '/']).next().unwrap_or(s);
    let lower = s.to_ascii_lowercase();
    let lower = lower.strip_suffix(".exe").unwrap_or(&lower).to_string();
    let known = [
        ("spotify", "Spotify"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("microsoftedge", "Edge"),
        ("firefox", "Firefox"),
        ("308046b0af4a39cb", "Firefox"),
        ("brave", "Brave"),
        ("opera", "Opera"),
        ("vlc", "VLC"),
        ("microsoft.zunemusic", "Media Player"),
        ("microsoft.zunevideo", "Films & TV"),
        ("music.ui", "Media Player"),
        ("applemusic", "Apple Music"),
        ("itunes", "iTunes"),
        ("foobar2000", "foobar2000"),
        ("aimp", "AIMP"),
        ("discord", "Discord"),
    ];
    for (k, v) in known {
        if lower == k || lower.starts_with(&format!("{k}.")) {
            return v.to_string();
        }
    }
    let base = s.strip_suffix(".exe").or_else(|| s.strip_suffix(".EXE")).unwrap_or(s);
    let base = base.rsplit('.').next().unwrap_or(base);
    let mut c = base.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// "3:07" from seconds.
pub fn fmt_time(secs: f32) -> String {
    let s = secs.max(0.0).round() as u32;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A lively colour from album art, for the glow and the music bars:
/// the average of the more colourful pixels, brightened.
pub fn accent_from_rgba(premul_rgba: &[u8]) -> Option<[u8; 3]> {
    let (mut r, mut g, mut b, mut wsum) = (0f32, 0f32, 0f32, 0f32);
    for px in premul_rgba.chunks_exact(4).step_by(3) {
        let a = px[3] as f32;
        if a < 128.0 {
            continue;
        }
        let (pr, pg, pb) = (px[0] as f32 * 255.0 / a, px[1] as f32 * 255.0 / a, px[2] as f32 * 255.0 / a);
        let mx = pr.max(pg).max(pb);
        let mn = pr.min(pg).min(pb);
        let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
        let w = 0.05 + sat * sat * (mx / 255.0);
        r += pr * w;
        g += pg * w;
        b += pb * w;
        wsum += w;
    }
    if wsum <= 0.0 {
        return None;
    }
    let (r, g, b) = (r / wsum, g / wsum, b / wsum);
    let mx = r.max(g).max(b).max(1.0);
    let k = (235.0 / mx).min(3.0);
    let mix = |c: f32| (c * k * 0.85 + 255.0 * 0.15).clamp(0.0, 255.0) as u8;
    Some([mix(r), mix(g), mix(b)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::tests::test_fonts;
    use crate::text::FontSet;

    fn engine() -> TextEngine {
        TextEngine::new(test_fonts().unwrap_or_else(|| FontSet::new(vec![], vec![])))
    }

    fn song(title: &str, playing: bool) -> MediaInfo {
        MediaInfo {
            title: title.into(),
            artist: "Artist".into(),
            app: "Spotify".into(),
            playing,
            position: 30.0,
            duration: 200.0,
            position_at: 0.0,
            art: None,
            accent: None,
            can_prev: true,
            can_next: true,
        }
    }

    fn island() -> (Island, TextEngine) {
        let t = engine();
        let mut i = Island::new(Settings::default(), 0.0);
        i.set_clock(Clock { time: "4:52".into(), suffix: "PM".into(), date: "Sun 13 Dec".into(), long_date: String::new() });
        i.settle(&t);
        (i, t)
    }

    fn advance(i: &mut Island, t: &TextEngine, secs: f64) {
        let end = i.now + secs;
        while i.now < end {
            let n = i.now + 1.0 / 60.0;
            i.update(n, t);
        }
    }

    #[test]
    fn starts_idle_and_settles() {
        let (i, _) = island();
        assert_eq!(i.view(), View::Idle);
        assert!((i.h.value - 30.0).abs() < 0.01);
        assert!(i.presence.value > 0.99);
    }

    #[test]
    fn volume_change_peeks_then_returns() {
        let (mut i, t) = island();
        i.set_volume(0.5, false, false);
        assert_eq!(i.view(), View::Idle, "first reading is silent");
        i.set_volume(0.6, false, true);
        assert_eq!(i.view(), View::Peek(PeekKind::Volume));
        advance(&mut i, &t, 2.0);
        assert_eq!(i.view(), View::Idle);
    }

    #[test]
    fn same_volume_does_not_peek() {
        let (mut i, _) = island();
        i.set_volume(0.5, false, false);
        i.set_volume(0.5, false, true);
        assert_eq!(i.view(), View::Idle);
    }

    #[test]
    fn music_shows_and_lingers_after_pause() {
        let (mut i, t) = island();
        i.set_media(Some(song("Song", true)));
        assert_eq!(i.view(), View::Peek(PeekKind::Track));
        advance(&mut i, &t, 4.0);
        assert_eq!(i.view(), View::Music);
        i.set_media(Some(song("Song", false)));
        advance(&mut i, &t, 5.0);
        assert_eq!(i.view(), View::Music, "paused music stays a while");
        advance(&mut i, &t, 20.0);
        assert_eq!(i.view(), View::Idle);
    }

    #[test]
    fn paused_session_at_start_is_idle() {
        let (mut i, _) = island();
        i.set_media(Some(song("Old", false)));
        assert_eq!(i.view(), View::Idle);
    }

    #[test]
    fn track_peek_is_quiet_after_user_skips() {
        let (mut i, t) = island();
        i.set_media(Some(song("A", true)));
        advance(&mut i, &t, 4.0);
        i.user_acted();
        i.set_media(Some(song("B", true)));
        assert_eq!(i.view(), View::Music);
    }

    #[test]
    fn higher_priority_peek_wins() {
        let (mut i, _) = island();
        i.set_battery(Some(BatteryInfo { percent: 50, plugged_in: false, saver: false }), false);
        i.set_battery(Some(BatteryInfo { percent: 50, plugged_in: true, saver: false }), true);
        assert_eq!(i.view(), View::Peek(PeekKind::Power));
        i.set_volume(0.3, false, true);
        assert_eq!(i.view(), View::Peek(PeekKind::Power), "volume doesn't push charging away");
    }

    #[test]
    fn low_battery_only_when_crossing() {
        let (mut i, _) = island();
        let b = |p| Some(BatteryInfo { percent: p, plugged_in: false, saver: false });
        i.set_battery(b(25), false);
        i.set_battery(b(21), true);
        assert_eq!(i.view(), View::Idle);
        i.set_battery(b(20), true);
        assert_eq!(i.view(), View::Peek(PeekKind::LowBattery));
    }

    #[test]
    fn hover_expands_after_delay_and_collapses_after_leaving() {
        let (mut i, t) = island();
        let p = i.pill_rect();
        let inside = Some((p.cx(), p.cy()));
        assert!(i.pointer(inside, false));
        assert!(!i.expanded);
        advance(&mut i, &t, 0.25);
        i.pointer(inside, false);
        assert!(i.expanded);
        assert_eq!(i.view(), View::ExpandedHome);
        i.settle(&t);
        i.pointer(Some((5.0, 200.0)), false);
        advance(&mut i, &t, 0.3);
        i.pointer(Some((5.0, 200.0)), false);
        assert!(i.expanded, "waits before collapsing");
        advance(&mut i, &t, 0.3);
        i.pointer(Some((5.0, 200.0)), false);
        assert!(!i.expanded);
    }

    #[test]
    fn no_expand_while_dragging() {
        let (mut i, t) = island();
        let p = i.pill_rect();
        i.pointer(Some((p.cx(), p.cy())), true);
        advance(&mut i, &t, 0.5);
        i.pointer(Some((p.cx(), p.cy())), true);
        assert!(!i.expanded);
    }

    #[test]
    fn expanded_music_buttons_hit() {
        let (mut i, t) = island();
        i.set_media(Some(song("Song", true)));
        i.set_expanded(true);
        i.settle(&t);
        let l = crate::render::music_layout(i.main_rect(View::ExpandedMusic), true);
        assert_eq!(i.hit(l.play.0, l.play.1), Some(Action::PlayPause));
        assert_eq!(i.hit(l.next.0, l.next.1), Some(Action::Next));
        assert_eq!(i.hit(l.prev.0, l.prev.1), Some(Action::Prev));
        let bar = l.progress.unwrap();
        match i.hit(bar.x + bar.w * 0.5, bar.cy()) {
            Some(Action::Seek(f)) => assert!((f - 0.5).abs() < 0.01),
            other => panic!("{other:?}"),
        }
        assert_eq!(i.hit(1.0, 1.0), None);
    }

    #[test]
    fn hiding_fades_out_completely() {
        let (mut i, t) = island();
        i.set_visible(false);
        i.settle(&t);
        assert!(i.fully_hidden());
        i.set_visible(true);
        i.settle(&t);
        assert!(i.presence.value > 0.99);
    }

    #[test]
    fn settles_so_cpu_can_rest() {
        let (mut i, t) = island();
        i.set_volume(0.5, false, false);
        i.set_volume(0.9, true, true);
        advance(&mut i, &t, 3.0);
        let need = i.update(i.now + 0.016, &t);
        assert!(!need.animating && !need.live, "{need:?}");
    }

    #[test]
    fn position_moves_only_while_playing() {
        let mut m = song("x", true);
        m.position_at = 10.0;
        assert_eq!(m.position_now(15.0), 35.0);
        m.playing = false;
        assert_eq!(m.position_now(15.0), 30.0);
        m.playing = true;
        assert_eq!(m.position_now(1000.0), 200.0);
    }

    #[test]
    fn app_names() {
        assert_eq!(pretty_app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(pretty_app_name("Spotify.exe"), "Spotify");
        assert_eq!(pretty_app_name("chrome"), "Chrome");
        assert_eq!(pretty_app_name("MSEdge"), "Edge");
        assert_eq!(pretty_app_name("308046B0AF4A39CB"), "Firefox");
        assert_eq!(pretty_app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(pretty_app_name("C:\\Apps\\musicbee.exe"), "Musicbee");
        assert_eq!(pretty_app_name(""), "");
    }

    #[test]
    fn time_format() {
        assert_eq!(fmt_time(0.0), "0:00");
        assert_eq!(fmt_time(187.4), "3:07");
        assert_eq!(fmt_time(3725.0), "1:02:05");
    }

    #[test]
    fn accent_prefers_colour() {
        // Half grey, half strong red: accent should lean red.
        let mut px = Vec::new();
        for i in 0..100 {
            if i % 2 == 0 {
                px.extend_from_slice(&[128, 128, 128, 255]);
            } else {
                px.extend_from_slice(&[220, 30, 30, 255]);
            }
        }
        let a = accent_from_rgba(&px).unwrap();
        assert!(a[0] > a[1] + 60 && a[0] > a[2] + 60, "{a:?}");
        assert_eq!(accent_from_rgba(&[0, 0, 0, 0]), None);
    }

    #[test]
    fn clips_dedupe_cap_and_pin() {
        let (mut i, _t) = island();
        assert!(!i.add_clip("   "));
        for n in 0..40 {
            assert!(i.add_clip(&format!("clip {n}")));
        }
        assert_eq!(i.clips.len(), CLIP_MAX_RECENT);
        assert_eq!(i.clips[0].text, "clip 39");
        // Copying something already there moves it to the top, no duplicate.
        i.add_clip("clip 20");
        assert_eq!(i.clips[0].text, "clip 20");
        assert_eq!(i.clips.iter().filter(|c| c.text == "clip 20").count(), 1);
        // Pinned clips stay when the list is cleared and survive the cap.
        let last = i.clips.len() - 1;
        let old = i.clips[last].text.clone();
        assert!(i.toggle_pin(last));
        for n in 100..140 {
            i.add_clip(&format!("clip {n}"));
        }
        assert!(i.clips.iter().any(|c| c.text == old && c.pinned));
        assert_eq!(i.clip_order().first().map(|&k| i.clips[k].text.clone()), Some(old.clone()));
        i.clear_clips();
        assert_eq!(i.clips.len(), 1);
        assert_eq!(i.clips[0].text, old);
        // Re-copying a pinned clip keeps it pinned.
        i.add_clip(&old);
        assert!(i.clips[0].pinned);
    }

    #[test]
    fn clips_off_keeps_nothing() {
        let (mut i, _t) = island();
        i.settings.clipboard = false;
        assert!(!i.add_clip("secret"));
        assert!(i.clips.is_empty());
        assert!(!i.has_strip(View::ExpandedHome));
    }

    #[test]
    fn strip_chip_copies_and_page_hits() {
        let (mut i, t) = island();
        i.add_clip("first");
        i.add_clip("second");
        i.set_expanded(true);
        i.settle(&t);
        assert_eq!(i.view(), View::ExpandedHome);
        assert!(!i.chips.is_empty());
        let chip = i.chips[0].rect;
        assert_eq!(i.hit(chip.cx(), chip.cy()), Some(Action::CopyClip(0)));
        let (icon, all) = i.strip_buttons(View::ExpandedHome);
        assert_eq!(i.hit(icon.cx(), icon.cy()), Some(Action::OpenClips));
        assert_eq!(i.hit(all.cx(), all.cy()), Some(Action::OpenClips));
        // The volume control above the strip still works.
        let l = crate::render::home_layout(i.main_rect(View::ExpandedHome));
        assert_eq!(i.hit(l.volume.cx(), l.volume.cy()), Some(Action::ToggleMute));

        i.open_clips(true);
        i.settle(&t);
        assert_eq!(i.view(), View::ExpandedClips);
        let l = i.clip_page_layout();
        assert_eq!(l.rows.len(), 2);
        let (row, pin, idx) = l.rows[1];
        assert_eq!(i.hit(row.cx(), row.cy()), Some(Action::CopyClip(idx)));
        assert_eq!(i.hit(pin.cx(), pin.cy()), Some(Action::PinClip(idx)));
        assert_eq!(i.hit(l.back.cx(), l.back.cy()), Some(Action::CloseClips));
        assert_eq!(i.hit(l.clear.cx(), l.clear.cy()), Some(Action::ClearClips));
        // Collapsing closes the page.
        i.set_expanded(false);
        assert!(!i.clip_page);
    }

    #[test]
    fn clip_page_scrolls() {
        let (mut i, t) = island();
        for n in 0..12 {
            i.add_clip(&format!("item {n}"));
        }
        i.set_expanded(true);
        i.open_clips(true);
        i.settle(&t);
        let l = i.clip_page_layout();
        assert_eq!(l.rows.len(), CLIP_ROWS);
        assert!(l.more_below && !l.more_above);
        i.scroll_clips(100);
        let l = i.clip_page_layout();
        assert!(l.more_above && !l.more_below);
        assert_eq!(l.rows.last().unwrap().2, i.clip_order()[11]);
    }

    #[test]
    fn copied_flash_expires() {
        let (mut i, t) = island();
        i.add_clip("hello");
        i.clip_copied(0);
        assert!(i.flashing(0));
        advance(&mut i, &t, 1.5);
        assert!(!i.flashing(0));
    }

    #[test]
    fn clip_display_is_one_line() {
        let c = Clip::new("  line one\n\n   line\ttwo  ", false);
        assert_eq!(c.display, "line one line two");
        assert_eq!(c.text, "  line one\n\n   line\ttwo  ");
    }

    #[test]
    fn stays_closed_after_paste_until_mouse_leaves() {
        let (mut i, t) = island();
        i.add_clip("x");
        i.set_expanded(true);
        i.settle(&t);
        i.close_until_left();
        i.settle(&t);
        let p = i.pill_rect();
        let inside = Some((p.cx(), p.cy()));
        i.pointer(inside, false);
        advance(&mut i, &t, 0.6);
        i.pointer(inside, false);
        assert!(!i.expanded);
        i.pointer(Some((2.0, 200.0)), false);
        i.pointer(inside, false);
        advance(&mut i, &t, 0.6);
        i.pointer(inside, false);
        assert!(i.expanded);
    }

    #[test]
    fn docked_on_taskbar_grows_upwards() {
        let (mut i, t) = island();
        i.dock_bottom = true;
        i.gap = 9.0;
        i.settle(&t);
        let small = i.pill_rect();
        assert!((small.bottom() - (WIN_H - 9.0)).abs() < 0.01);
        i.add_clip("x");
        i.set_expanded(true);
        i.settle(&t);
        let big = i.pill_rect();
        assert!((big.bottom() - small.bottom()).abs() < 0.01, "same bottom edge");
        assert!(big.y < small.y && big.y >= 0.0, "opens upwards and fits the window");
        // Buttons still line up with what's drawn.
        let l = crate::render::home_layout(i.main_rect(View::ExpandedHome));
        assert_eq!(i.hit(l.volume.cx(), l.volume.cy()), Some(Action::ToggleMute));
        let (icon, _) = i.strip_buttons(View::ExpandedHome);
        assert!(big.contains(icon.cx(), icon.cy()));
    }

    #[test]
    fn biggest_views_fit_when_docked() {
        let (mut i, t) = island();
        i.dock_bottom = true;
        i.gap = 24.0;
        i.set_media(Some(song("Song", true)));
        for n in 0..10 {
            i.add_clip(&format!("{n}"));
        }
        for v in [View::ExpandedMusic, View::ExpandedHome, View::ExpandedClips] {
            let r = i.content_rect(v);
            assert!(r.y >= 0.0 && r.x >= 0.0 && r.right() <= WIN_W, "{v:?} {r:?}");
        }
        let _ = t;
    }

    #[test]
    fn hover_lights_up_buttons_only_when_open() {
        let (mut i, t) = island();
        i.set_media(Some(song("Song", true)));
        let l = crate::render::music_layout(i.main_rect(View::ExpandedMusic), true);
        assert!(!i.set_hover(Some(l.play), false), "closed island has nothing to light");
        i.set_expanded(true);
        i.settle(&t);
        let l = crate::render::music_layout(i.main_rect(View::ExpandedMusic), true);
        assert!(i.set_hover(Some(l.play), false));
        assert!(i.highlight().is_some());
        assert!(!i.set_hover(Some((l.play.0 + 1.0, l.play.1)), false), "same button, no redraw");
        assert!(i.set_hover(Some(l.play), true), "pressing changes it");
        assert!(i.set_hover(Some((1.0, 1.0)), false));
        assert!(i.highlight().is_none());
    }

    #[test]
    fn empty_clipboard_hides_the_strip() {
        let (mut i, t) = island();
        i.set_expanded(true);
        i.settle(&t);
        assert!(!i.has_strip(View::ExpandedHome));
        i.add_clip("hello");
        assert!(i.has_strip(View::ExpandedHome));
    }
}
