//! Settings, saved as a small JSON file (on Windows: %APPDATA%\GlassIslandPC\settings.json).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Medium,
    Large,
}

/// Where the island lives.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Place {
    /// Hanging from the top of the screen.
    #[default]
    Top,
    /// Sitting on the taskbar, opening upwards.
    Taskbar,
}

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Medium => 1.0,
            Size::Large => 1.18,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub show_music: bool,
    pub show_track_changes: bool,
    pub show_volume: bool,
    pub show_battery: bool,
    pub low_battery_percent: u8,
    pub show_caps_lock: bool,
    /// Experimental: Windows may not allow an app that isn't from the Store to read notifications.
    pub show_notifications: bool,
    pub show_clock: bool,
    /// None follows the Windows clock setting.
    pub clock_24h: Option<bool>,
    pub show_date: bool,
    pub glow: bool,
    pub glow_from_album_art: bool,
    pub music_bars_follow_sound: bool,
    pub hide_in_full_screen: bool,
    pub scroll_changes_volume: bool,
    pub expand_on_hover: bool,
    pub hover_delay_ms: u32,
    pub collapse_delay_ms: u32,
    pub size: Size,
    /// Gap between the top of the screen and the pill, in pixels at 100% scaling.
    pub top_gap: f32,
    /// Where along the top the island sits: 0 is the left edge, 1 the right,
    /// nothing means the centre.
    pub position: Option<f32>,
    /// Keep a list of copied text in the island.
    pub clipboard: bool,
    /// Save that list to disk so it's still there after a restart. Off: it
    /// lives in memory only.
    pub clipboard_remember: bool,
    /// Clicking a clip also pastes it into the app you're typing in.
    pub clipboard_click_pastes: bool,
    pub place: Place,
    /// Where along the taskbar it sits (0 left, 1 right); nothing picks a
    /// free spot by itself.
    pub taskbar_position: Option<f32>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_music: true,
            show_track_changes: true,
            show_volume: true,
            show_battery: true,
            low_battery_percent: 20,
            show_caps_lock: true,
            show_notifications: false,
            show_clock: true,
            clock_24h: None,
            show_date: false,
            glow: true,
            glow_from_album_art: true,
            music_bars_follow_sound: true,
            hide_in_full_screen: true,
            scroll_changes_volume: true,
            expand_on_hover: true,
            hover_delay_ms: 180,
            collapse_delay_ms: 450,
            size: Size::Medium,
            top_gap: 8.0,
            position: None,
            clipboard: true,
            clipboard_remember: false,
            clipboard_click_pastes: false,
            place: Place::Top,
            taskbar_position: None,
        }
    }
}

impl Settings {
    /// Reads settings, keeping defaults for anything missing or unreadable.
    pub fn parse(text: &str) -> Settings {
        let mut s: Settings = serde_json::from_str(text).unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn sanitize(&mut self) {
        self.low_battery_percent = self.low_battery_percent.clamp(5, 50);
        self.hover_delay_ms = self.hover_delay_ms.min(3000);
        self.collapse_delay_ms = self.collapse_delay_ms.clamp(100, 5000);
        if !self.top_gap.is_finite() {
            self.top_gap = 8.0;
        }
        self.top_gap = self.top_gap.clamp(0.0, 60.0);
        self.position = self.position.filter(|p| p.is_finite()).map(|p| p.clamp(0.0, 1.0));
        self.taskbar_position = self.taskbar_position.filter(|p| p.is_finite()).map(|p| p.clamp(0.0, 1.0));
        // Close to the middle counts as the middle.
        if self.position.is_some_and(|p| (p - 0.5).abs() < 0.002) {
            self.position = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Settings::default();
        s.size = Size::Large;
        s.clock_24h = Some(true);
        let back = Settings::parse(&s.to_json());
        assert_eq!(s, back);
    }

    #[test]
    fn missing_fields_keep_defaults() {
        let s = Settings::parse(r#"{ "glow": false }"#);
        assert!(!s.glow);
        assert!(s.show_music);
        assert_eq!(s.size, Size::Medium);
    }

    #[test]
    fn broken_file_gives_defaults() {
        assert_eq!(Settings::parse("not json {"), Settings::default());
        assert_eq!(Settings::parse(""), Settings::default());
    }

    #[test]
    fn silly_values_are_clamped() {
        let s = Settings::parse(r#"{ "low_battery_percent": 99, "top_gap": 500, "collapse_delay_ms": 1 }"#);
        assert_eq!(s.low_battery_percent, 50);
        assert_eq!(s.top_gap, 60.0);
        assert_eq!(s.collapse_delay_ms, 100);
    }

    #[test]
    fn position_and_clipboard_settings() {
        let d = Settings::default();
        assert!(d.clipboard && !d.clipboard_remember && !d.clipboard_click_pastes);
        assert_eq!(d.position, None);
        assert_eq!(Settings::parse(r#"{ "position": 2.5 }"#).position, Some(1.0));
        assert_eq!(Settings::parse(r#"{ "position": 0.5001 }"#).position, None);
        assert_eq!(Settings::parse(r#"{ "position": 0.2 }"#).position, Some(0.2));
        let mut s = Settings::default();
        s.position = Some(0.8);
        s.clipboard_remember = true;
        assert_eq!(Settings::parse(&s.to_json()), s);
    }

    #[test]
    fn place_round_trips() {
        let mut s = Settings::default();
        assert_eq!(s.place, Place::Top);
        s.place = Place::Taskbar;
        s.taskbar_position = Some(0.3);
        assert_eq!(Settings::parse(&s.to_json()), s);
        assert_eq!(Settings::parse(r#"{ "place": "Taskbar", "taskbar_position": -3 }"#).taskbar_position, Some(0.0));
        assert_eq!(Settings::parse(r#"{ "place": "Sideways" }"#), Settings::default());
    }
}
