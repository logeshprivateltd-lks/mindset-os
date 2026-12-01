//! System preferences, theme models, global scales, and toast notifications for MindSet OS.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    AlpineGlass,
    DarkSpace,
    VioletNebula,
    SolarAmber,
    ObsidianHighContrast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AccentColor {
    #[default]
    Blue,
    Purple,
    Teal,
    Green,
    Orange,
    Rose,
}

impl AccentColor {
    pub const ALL: [Self; 6] = [
        Self::Blue,
        Self::Purple,
        Self::Teal,
        Self::Green,
        Self::Orange,
        Self::Rose,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Teal => "Teal",
            Self::Green => "Green",
            Self::Orange => "Orange",
            Self::Rose => "Rose",
        }
    }

    pub fn rgb(self) -> (f32, f32, f32) {
        match self {
            Self::Blue => (0.21, 0.52, 0.89),   // GNOME Adwaita Blue
            Self::Purple => (0.57, 0.35, 0.90), // Violet Accent
            Self::Teal => (0.09, 0.69, 0.67),   // Calm Teal
            Self::Green => (0.18, 0.76, 0.49),  // Emerald Focus
            Self::Orange => (0.90, 0.49, 0.13), // Warm Amber-Orange
            Self::Rose => (0.88, 0.30, 0.45),   // Coral Rose
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WallpaperPreset {
    #[default]
    GradientSunset,
    MidnightAurora,
    OceanGlass,
    MinimalDarkGrid,
    SoftDawn,
    FocusSlate,
    Custom,
}

impl WallpaperPreset {
    pub const BUILTINS: [Self; 6] = [
        Self::GradientSunset,
        Self::MidnightAurora,
        Self::OceanGlass,
        Self::MinimalDarkGrid,
        Self::SoftDawn,
        Self::FocusSlate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::GradientSunset => "Gradient Sunset",
            Self::MidnightAurora => "Midnight Aurora",
            Self::OceanGlass => "Ocean Glass",
            Self::MinimalDarkGrid => "Minimal Dark Grid",
            Self::SoftDawn => "Soft Dawn",
            Self::FocusSlate => "Focus Slate",
            Self::Custom => "Custom Image",
        }
    }

    pub fn colors(self) -> ((f32, f32, f32), (f32, f32, f32)) {
        match self {
            Self::GradientSunset => ((0.16, 0.10, 0.24), (0.48, 0.20, 0.28)),
            Self::MidnightAurora => ((0.05, 0.09, 0.16), (0.08, 0.24, 0.28)),
            Self::OceanGlass => ((0.06, 0.14, 0.26), (0.11, 0.32, 0.46)),
            Self::MinimalDarkGrid => ((0.09, 0.10, 0.12), (0.14, 0.15, 0.18)),
            Self::SoftDawn => ((0.20, 0.24, 0.34), (0.34, 0.32, 0.42)),
            Self::FocusSlate | Self::Custom => ((0.10, 0.12, 0.16), (0.16, 0.19, 0.25)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DockPosition {
    #[default]
    Bottom,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CornerStyle {
    Sharp,
    #[default]
    Rounded,
    Pill,
}

impl CornerStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sharp => "Sharp",
            Self::Rounded => "Rounded",
            Self::Pill => "Pill",
        }
    }

    pub fn radius_px(self) -> f32 {
        match self {
            Self::Sharp => 4.0,
            Self::Rounded => 12.0,
            Self::Pill => 20.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PreferencesTab {
    #[default]
    Appearance,
    FocusShields,
    AudioRadios,
    LanguageRegion,
    MaindyAiKeys,
    HardwarePower,
    Sound,
    Displays,
    MouseTouchpad,
}

impl PreferencesTab {
    pub fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::Appearance,
            1 => Self::FocusShields,
            2 => Self::AudioRadios,
            3 => Self::LanguageRegion,
            4 => Self::MaindyAiKeys,
            5 => Self::HardwarePower,
            6 => Self::Sound,
            7 => Self::Displays,
            8 => Self::MouseTouchpad,
            _ => Self::Appearance,
        }
    }

    pub fn to_index(self) -> usize {
        match self {
            Self::Appearance => 0,
            Self::FocusShields => 1,
            Self::AudioRadios => 2,
            Self::LanguageRegion => 3,
            Self::MaindyAiKeys => 4,
            Self::HardwarePower => 5,
            Self::Sound => 6,
            Self::Displays => 7,
            Self::MouseTouchpad => 8,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => "🎨 Appearance",
            Self::FocusShields => "🎯 Focus Guard",
            Self::AudioRadios => "📶 Wi-Fi & Network",
            Self::LanguageRegion => "🌐 Language & Region",
            Self::MaindyAiKeys => "🧠 Maindy AI & Keys",
            Self::HardwarePower => "💻 About & System",
            Self::Sound => "🔊 Sound",
            Self::Displays => "🖥️ Displays",
            Self::MouseTouchpad => "🖱️ Mouse & Touchpad",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemPreferences {
    pub theme: ThemeMode,
    pub ui_scale: f32,
    pub brightness: f32,
    pub volume: f32,
    pub wifi_enabled: bool,
    pub bluetooth_enabled: bool,
    pub focus_dnd: bool,
    pub show_desktop: bool,
    #[serde(default)]
    pub active_tab: PreferencesTab,
    #[serde(default)]
    pub airplane_mode: bool,
    #[serde(default = "default_true")]
    pub prev_wifi: bool,
    #[serde(default = "default_true")]
    pub prev_bluetooth: bool,
    #[serde(default)]
    pub accent_color: AccentColor,
    #[serde(default)]
    pub wallpaper_preset: WallpaperPreset,
    #[serde(default)]
    pub custom_wallpaper_path: Option<String>,
    #[serde(default)]
    pub dock_position: DockPosition,
    #[serde(default = "default_dock_icon_size")]
    pub dock_icon_size: f32,
    #[serde(default)]
    pub auto_hide_dock: bool,
    #[serde(default = "default_true")]
    pub show_desktop_icons: bool,
    #[serde(default)]
    pub corner_style: CornerStyle,
    #[serde(default = "default_true")]
    pub smooth_animations: bool,
    #[serde(default)]
    pub sound_muted: bool,
    #[serde(default)]
    pub night_light_warmth: f32,
    #[serde(default = "default_true")]
    pub natural_scrolling: bool,
    #[serde(default = "default_one")]
    pub pointer_speed: f32,
    #[serde(default)]
    pub primary_button_right: bool,
}

fn default_true() -> bool {
    true
}

fn default_dock_icon_size() -> f32 {
    36.0
}

fn default_one() -> f32 {
    1.0
}

impl Default for SystemPreferences {
    fn default() -> Self {
        Self {
            theme: ThemeMode::AlpineGlass,
            ui_scale: 1.0,
            brightness: 1.0,
            volume: 0.8,
            wifi_enabled: true,
            bluetooth_enabled: true,
            focus_dnd: false,
            show_desktop: true,
            active_tab: PreferencesTab::Appearance,
            airplane_mode: false,
            prev_wifi: true,
            prev_bluetooth: true,
            accent_color: AccentColor::Blue,
            wallpaper_preset: WallpaperPreset::GradientSunset,
            custom_wallpaper_path: None,
            dock_position: DockPosition::Bottom,
            dock_icon_size: 36.0,
            auto_hide_dock: false,
            show_desktop_icons: true,
            corner_style: CornerStyle::Rounded,
            smooth_animations: true,
            sound_muted: false,
            night_light_warmth: 0.0,
            natural_scrolling: true,
            pointer_speed: 1.0,
            primary_button_right: false,
        }
    }
}

impl SystemPreferences {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_active_tab(&mut self, tab: PreferencesTab) {
        self.active_tab = tab;
    }

    pub fn set_active_tab_index(&mut self, idx: usize) {
        self.active_tab = PreferencesTab::from_index(idx);
    }

    pub fn set_ui_scale(&mut self, scale: f32) {
        // Enforce strict scaling clamp between 0.80 and 1.45
        self.ui_scale = scale.clamp(0.80, 1.45);
    }

    pub fn set_brightness(&mut self, brightness: f32) {
        self.brightness = brightness.clamp(0.20, 1.0);
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
    }

    pub fn toggle_wifi(&mut self) {
        if !self.airplane_mode {
            self.wifi_enabled = !self.wifi_enabled;
        }
    }

    pub fn toggle_bluetooth(&mut self) {
        if !self.airplane_mode {
            self.bluetooth_enabled = !self.bluetooth_enabled;
        }
    }

    pub fn toggle_airplane_mode(&mut self) {
        if !self.airplane_mode {
            // Turning ON: save previous states and disable radios
            self.prev_wifi = self.wifi_enabled;
            self.prev_bluetooth = self.bluetooth_enabled;
            self.wifi_enabled = false;
            self.bluetooth_enabled = false;
            self.airplane_mode = true;
        } else {
            // Turning OFF: restore prior states
            self.wifi_enabled = self.prev_wifi;
            self.bluetooth_enabled = self.prev_bluetooth;
            self.airplane_mode = false;
        }
    }

    pub fn toggle_dnd(&mut self) {
        self.focus_dnd = !self.focus_dnd;
    }

    pub fn toggle_desktop(&mut self) {
        self.show_desktop = !self.show_desktop;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NotificationSeverity {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationAction {
    OpenVaultFolder,
    RetryOllama,
    OpenSettings,
    OpenCapsule(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToastMessage {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub icon: String,
    pub remaining_secs: f32,
    #[serde(default)]
    pub severity: NotificationSeverity,
    #[serde(default)]
    pub action_label: Option<String>,
    #[serde(default)]
    pub action: Option<NotificationAction>,
}

pub type OsNotificationBus = ToastQueue;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToastQueue {
    pub toasts: Vec<ToastMessage>,
    pub next_id: u64,
}

impl ToastQueue {
    pub fn new() -> Self {
        Self {
            toasts: Vec::new(),
            next_id: 1,
        }
    }

    pub fn push(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        icon: impl Into<String>,
    ) {
        self.push_with_action(
            NotificationSeverity::Info,
            title,
            body,
            icon,
            None::<String>,
            None,
        );
    }

    pub fn info(&mut self, title: impl Into<String>, body: impl Into<String>) {
        self.push_with_action(
            NotificationSeverity::Info,
            title,
            body,
            "ℹ️",
            None::<String>,
            None,
        );
    }

    pub fn success(&mut self, title: impl Into<String>, body: impl Into<String>) {
        self.push_with_action(
            NotificationSeverity::Success,
            title,
            body,
            "✅",
            None::<String>,
            None,
        );
    }

    pub fn warning(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        action_label: Option<&str>,
        action: Option<NotificationAction>,
    ) {
        self.push_with_action(
            NotificationSeverity::Warning,
            title,
            body,
            "⚠️",
            action_label.map(|s| s.to_string()),
            action,
        );
    }

    pub fn error(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        action_label: Option<&str>,
        action: Option<NotificationAction>,
    ) {
        self.push_with_action(
            NotificationSeverity::Error,
            title,
            body,
            "⛔",
            action_label.map(|s| s.to_string()),
            action,
        );
    }

    pub fn push_with_action(
        &mut self,
        severity: NotificationSeverity,
        title: impl Into<String>,
        body: impl Into<String>,
        icon: impl Into<String>,
        action_label: Option<impl Into<String>>,
        action: Option<NotificationAction>,
    ) {
        let id = self.next_id;
        self.next_id += 1;
        let duration = match severity {
            NotificationSeverity::Warning | NotificationSeverity::Error => 8.0,
            NotificationSeverity::Info | NotificationSeverity::Success => 4.5,
        };
        self.toasts.push(ToastMessage {
            id,
            title: title.into(),
            body: body.into(),
            icon: icon.into(),
            remaining_secs: duration,
            severity,
            action_label: action_label.map(Into::into),
            action,
        });
    }

    pub fn tick(&mut self, dt: f32) {
        for toast in self.toasts.iter_mut() {
            toast.remaining_secs -= dt;
        }
        self.toasts.retain(|t| t.remaining_secs > 0.0);
    }

    pub fn dismiss(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_preferences_clamping() {
        let mut prefs = SystemPreferences::new();
        prefs.set_ui_scale(0.5);
        assert!((prefs.ui_scale - 0.80).abs() < f32::EPSILON);

        prefs.set_ui_scale(2.0);
        assert!((prefs.ui_scale - 1.45).abs() < f32::EPSILON);

        prefs.set_ui_scale(1.15);
        assert!((prefs.ui_scale - 1.15).abs() < f32::EPSILON);
    }

    #[test]
    fn test_airplane_mode_interlock() {
        let mut prefs = SystemPreferences::new();
        assert!(prefs.wifi_enabled);
        assert!(prefs.bluetooth_enabled);
        assert!(!prefs.airplane_mode);

        // Turn on Airplane mode: radios disable, state preserved
        prefs.toggle_airplane_mode();
        assert!(prefs.airplane_mode);
        assert!(!prefs.wifi_enabled);
        assert!(!prefs.bluetooth_enabled);

        // While in airplane mode, direct toggles are locked
        prefs.toggle_wifi();
        assert!(!prefs.wifi_enabled);
        prefs.toggle_bluetooth();
        assert!(!prefs.bluetooth_enabled);

        // Turn off Airplane mode: radios restore to previous states
        prefs.toggle_airplane_mode();
        assert!(!prefs.airplane_mode);
        assert!(prefs.wifi_enabled);
        assert!(prefs.bluetooth_enabled);
    }

    #[test]
    fn test_toast_queue_lifecycle() {
        let mut queue = ToastQueue::new();
        queue.push("Focus Started", "25m deep study session initiated", "🎯");
        assert_eq!(queue.toasts.len(), 1);

        queue.tick(2.0);
        assert_eq!(queue.toasts.len(), 1);

        queue.tick(2.5);
        assert_eq!(queue.toasts.len(), 0);
    }
}
