use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn next_unique_id(prefix: &str) -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{prefix}-{ms}")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomThemePreset {
    pub id: String,
    pub name: String,
    #[serde(default = "default_bg_color")]
    pub bg_color: String,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_radius")]
    pub radius: u8,
    #[serde(default = "default_distance")]
    pub distance: u8,
    #[serde(default = "default_light_intensity")]
    pub light_intensity: u8,
    #[serde(default = "default_dark_intensity")]
    pub dark_intensity: u8,
    #[serde(default = "default_blur")]
    pub blur: u8,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeConfig {
    #[serde(default = "default_bg_color")]
    pub bg_color: String,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_radius")]
    pub radius: u8,
    #[serde(default = "default_distance")]
    pub distance: u8,
    #[serde(default = "default_light_intensity")]
    pub light_intensity: u8,
    #[serde(default = "default_dark_intensity")]
    pub dark_intensity: u8,
    #[serde(default = "default_intensity")]
    pub intensity: u8,
    #[serde(default = "default_blur")]
    pub blur: u8,
    #[serde(default)]
    pub custom_presets: Vec<CustomThemePreset>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            bg_color: default_bg_color(),
            accent_color: default_accent_color(),
            radius: default_radius(),
            distance: default_distance(),
            light_intensity: default_light_intensity(),
            dark_intensity: default_dark_intensity(),
            intensity: default_intensity(),
            blur: default_blur(),
            custom_presets: Vec::new(),
            extra: Map::new(),
        }
    }
}

fn default_bg_color() -> String {
    "#e8dfd5".to_string()
}
fn default_accent_color() -> String {
    "#d97706".to_string()
}
fn default_radius() -> u8 {
    5
}
fn default_distance() -> u8 {
    4
}
fn default_light_intensity() -> u8 {
    39
}
fn default_dark_intensity() -> u8 {
    5
}
fn default_intensity() -> u8 {
    22
}
fn default_blur() -> u8 {
    9
}
fn default_one() -> u8 {
    1
}
fn default_profile() -> String {
    "Default".to_string()
}
fn default_tab() -> String {
    "textExpander".to_string()
}
fn default_enabled_val() -> Value {
    Value::from(1)
}
fn default_zero_val() -> Value {
    Value::from(0)
}
fn default_string_type() -> String {
    "string".to_string()
}
fn default_active_explorer() -> String {
    "activeExplorer".to_string()
}
fn default_ac_hotkey() -> String {
    "F8".to_string()
}
fn default_ac_button() -> String {
    "Left".to_string()
}
fn default_ac_click_type() -> String {
    "Single".to_string()
}
fn default_ac_cps() -> u8 {
    20
}
fn default_ac_mode() -> String {
    "clicker".to_string()
}
fn default_playback_mode() -> String {
    "NoRepeat".to_string()
}
fn default_repeat_interval() -> u32 {
    50
}
fn default_macro_delay() -> u32 {
    50
}
fn default_wm_aot_hk() -> String {
    "^SPACE".to_string()
}
fn default_wm_center_hk() -> String {
    "^!c".to_string()
}
fn default_wm_hide_hk() -> String {
    "^!h".to_string()
}
fn default_wm_opacity() -> u8 {
    210
}
fn default_wm_ghost_hk() -> String {
    "^!g".to_string()
}
fn default_wm_app_mute_hk() -> String {
    "!m".to_string()
}
fn default_wm_master_mute_hk() -> String {
    "^!m".to_string()
}
fn default_wm_shade_hk() -> String {
    "^!r".to_string()
}
fn default_wm_borderless_hk() -> String {
    "^!Enter".to_string()
}
fn default_wm_upper_hk() -> String {
    "^!u".to_string()
}
fn default_wm_lower_hk() -> String {
    "^!l".to_string()
}
fn default_wm_title_hk() -> String {
    "^!t".to_string()
}
fn default_wm_clean_hk() -> String {
    "^!k".to_string()
}
fn default_wm_ocr_hk() -> String {
    "^!o".to_string()
}
fn default_wm_cp_hk() -> String {
    "^!p".to_string()
}
fn default_wm_color_fmt() -> String {
    "HEX".to_string()
}
fn default_wm_sleep_hk() -> String {
    "#s".to_string()
}
fn default_wm_sleep_mode() -> String {
    "hibernate".to_string()
}
fn default_mg_dwell() -> u32 {
    250
}
fn default_mg_corner_size() -> u8 {
    14
}
fn default_mg_mon_mode() -> String {
    "all".to_string()
}
fn default_mg_trigger() -> String {
    "RButton".to_string()
}
fn default_mg_timeout() -> u32 {
    700
}
fn default_mg_threshold() -> u32 {
    45
}
fn default_mg_wheel_mode() -> String {
    "volume".to_string()
}
fn default_rm_trigger() -> String {
    "^SPACE".to_string()
}
fn default_rm_radius() -> u32 {
    180
}
fn default_rm_slice_count() -> u8 {
    8
}
fn default_rm_slices() -> Vec<String> {
    vec![
        "ScreenOcr".into(),
        "NextDesktop".into(),
        "ColorPicker".into(),
        "AlwaysOnTop".into(),
        "MuteVolume".into(),
        "CleanText".into(),
        "PrevDesktop".into(),
        "TaskView".into(),
    ]
}
fn default_ss_scan_rate() -> u32 {
    150
}
fn default_ss_mode() -> String {
    "pixel".to_string()
}
fn default_ss_region() -> String {
    "fullscreen".to_string()
}
fn default_ss_pixel_color() -> String {
    "#FF0000".to_string()
}
fn default_ss_point_color() -> String {
    "#00FF00".to_string()
}
fn default_ss_pixel_var() -> u8 {
    15
}
fn default_ss_image_var() -> u8 {
    30
}
fn default_ss_condition() -> String {
    "appear".to_string()
}
fn default_ss_repeat() -> String {
    "debounce".to_string()
}
fn default_ss_debounce() -> u32 {
    2000
}
fn default_ss_action_type() -> String {
    "click".to_string()
}
fn default_ss_click_btn() -> String {
    "Left".to_string()
}
fn default_ss_sys_action() -> String {
    "beep".to_string()
}

pub fn value_to_bool(v: &Value, fallback: bool) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_i64().map(|x| x != 0).unwrap_or(fallback),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => fallback,
        },
        _ => fallback,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextExpanderItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub input: String,
    #[serde(default)]
    pub output: String,
    #[serde(default = "default_zero_val")]
    pub multiline: Value,
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_zero_val")]
    pub forced_all_profiles: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl TextExpanderItem {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = Value::from(if on { 1 } else { 0 });
    }
    pub fn is_multiline(&self) -> bool {
        value_to_bool(&self.multiline, false)
    }
    pub fn set_multiline(&mut self, on: bool) {
        self.multiline = Value::from(if on { 1 } else { 0 });
    }
    pub fn is_forced(&self) -> bool {
        value_to_bool(&self.forced_all_profiles, false)
            || self
                .extra
                .get("allProfiles")
                .map(|v| value_to_bool(v, false))
                .unwrap_or(false)
    }
    pub fn set_forced(&mut self, on: bool) {
        self.forced_all_profiles = Value::from(if on { 1 } else { 0 });
        self.extra.remove("allProfiles");
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextExpanderSection {
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default)]
    pub items: Vec<TextExpanderItem>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for TextExpanderSection {
    fn default() -> Self {
        Self {
            enabled: default_enabled_val(),
            items: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl TextExpanderSection {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyRemapItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_zero_val")]
    pub forced_all_profiles: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl KeyRemapItem {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = Value::from(if on { 1 } else { 0 });
    }
    pub fn is_forced(&self) -> bool {
        value_to_bool(&self.forced_all_profiles, false)
            || self
                .extra
                .get("allProfiles")
                .map(|v| value_to_bool(v, false))
                .unwrap_or(false)
    }
    pub fn set_forced(&mut self, on: bool) {
        self.forced_all_profiles = Value::from(if on { 1 } else { 0 });
        self.extra.remove("allProfiles");
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyRemapperSection {
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default)]
    pub items: Vec<KeyRemapItem>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for KeyRemapperSection {
    fn default() -> Self {
        Self {
            enabled: default_enabled_val(),
            items: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl KeyRemapperSection {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLauncherItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default = "default_string_type")]
    pub trigger_type: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_zero_val")]
    pub forced_all_profiles: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl AppLauncherItem {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = Value::from(if on { 1 } else { 0 });
    }
    pub fn is_forced(&self) -> bool {
        value_to_bool(&self.forced_all_profiles, false)
            || self
                .extra
                .get("allProfiles")
                .map(|v| value_to_bool(v, false))
                .unwrap_or(false)
    }
    pub fn set_forced(&mut self, on: bool) {
        self.forced_all_profiles = Value::from(if on { 1 } else { 0 });
        self.extra.remove("allProfiles");
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLauncherSection {
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default)]
    pub items: Vec<AppLauncherItem>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for AppLauncherSection {
    fn default() -> Self {
        Self {
            enabled: default_enabled_val(),
            items: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl AppLauncherSection {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderCreatorItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default = "default_string_type")]
    pub trigger_type: String,
    #[serde(default = "default_active_explorer")]
    pub target_location: String,
    #[serde(default)]
    pub custom_path: String,
    #[serde(default)]
    pub folder_paths: String,
    #[serde(default)]
    pub seed_files: String,
    #[serde(default = "default_zero_val")]
    pub auto_open: Value,
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_zero_val")]
    pub forced_all_profiles: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl FolderCreatorItem {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = Value::from(if on { 1 } else { 0 });
    }
    pub fn is_auto_open(&self) -> bool {
        value_to_bool(&self.auto_open, false)
    }
    pub fn set_auto_open(&mut self, on: bool) {
        self.auto_open = Value::from(if on { 1 } else { 0 });
    }
    pub fn is_forced(&self) -> bool {
        value_to_bool(&self.forced_all_profiles, false)
            || self
                .extra
                .get("allProfiles")
                .map(|v| value_to_bool(v, false))
                .unwrap_or(false)
    }
    pub fn set_forced(&mut self, on: bool) {
        self.forced_all_profiles = Value::from(if on { 1 } else { 0 });
        self.extra.remove("allProfiles");
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderCreatorSection {
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default)]
    pub items: Vec<FolderCreatorItem>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for FolderCreatorSection {
    fn default() -> Self {
        Self {
            enabled: default_enabled_val(),
            items: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl FolderCreatorSection {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoClickerConfig {
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_ac_hotkey")]
    pub hotkey: String,
    #[serde(default = "default_ac_button")]
    pub button: String,
    #[serde(default = "default_ac_click_type")]
    pub click_type: String,
    #[serde(default = "default_ac_cps")]
    pub cps: u8,
    #[serde(default)]
    pub limit: u32,
    #[serde(default = "default_ac_mode")]
    pub mode: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for AutoClickerConfig {
    fn default() -> Self {
        Self {
            enabled: default_enabled_val(),
            hotkey: default_ac_hotkey(),
            button: default_ac_button(),
            click_type: default_ac_click_type(),
            cps: default_ac_cps(),
            limit: 0,
            mode: default_ac_mode(),
            extra: Map::new(),
        }
    }
}

impl AutoClickerConfig {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = Value::from(if on { 1 } else { 0 });
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroStep {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub key: String,
    #[serde(default = "default_macro_delay")]
    pub delay: u32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl MacroStep {
    pub fn new(action: impl Into<String>, key: impl Into<String>, delay: u32) -> Self {
        Self {
            action: action.into(),
            key: key.into(),
            delay,
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default = "default_playback_mode")]
    pub playback_mode: String,
    #[serde(default = "default_repeat_interval")]
    pub repeat_interval: u32,
    #[serde(default)]
    pub steps: Vec<MacroStep>,
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_zero_val")]
    pub forced_all_profiles: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl MacroItem {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = Value::from(if on { 1 } else { 0 });
    }
    pub fn is_forced(&self) -> bool {
        value_to_bool(&self.forced_all_profiles, false)
            || self
                .extra
                .get("allProfiles")
                .map(|v| value_to_bool(v, false))
                .unwrap_or(false)
    }
    pub fn set_forced(&mut self, on: bool) {
        self.forced_all_profiles = Value::from(if on { 1 } else { 0 });
        self.extra.remove("allProfiles");
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroRecorderSection {
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_enabled_val")]
    pub use_standard_delays: Value,
    #[serde(default)]
    pub items: Vec<MacroItem>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for MacroRecorderSection {
    fn default() -> Self {
        Self {
            enabled: default_enabled_val(),
            use_standard_delays: default_enabled_val(),
            items: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl MacroRecorderSection {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn uses_standard_delays(&self) -> bool {
        value_to_bool(&self.use_standard_delays, true)
    }
    pub fn set_standard_delays(&mut self, on: bool) {
        self.use_standard_delays = Value::from(if on { 1 } else { 0 });
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowManagerConfig {
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_enabled_val")]
    pub always_on_top_enabled: Value,
    #[serde(default = "default_wm_aot_hk")]
    pub always_on_top_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub center_window_enabled: Value,
    #[serde(default = "default_wm_center_hk")]
    pub center_window_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub hide_window_enabled: Value,
    #[serde(default = "default_wm_hide_hk")]
    pub hide_window_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub transparency_wheel: Value,
    #[serde(default = "default_wm_opacity")]
    pub opacity: u8,
    #[serde(default = "default_zero_val")]
    pub click_through_ghost: Value,
    #[serde(default = "default_wm_ghost_hk")]
    pub click_through_ghost_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub app_volume_wheel: Value,
    #[serde(default = "default_enabled_val")]
    pub app_volume_mute_enabled: Value,
    #[serde(default = "default_wm_app_mute_hk")]
    pub app_volume_mute_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub master_audio_mute_enabled: Value,
    #[serde(default = "default_wm_master_mute_hk")]
    pub master_audio_mute_hotkey: String,
    #[serde(default = "default_zero_val")]
    pub window_shade_enabled: Value,
    #[serde(default = "default_wm_shade_hk")]
    pub window_shade_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub borderless_enabled: Value,
    #[serde(default = "default_wm_borderless_hk")]
    pub borderless_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub text_transform_enabled: Value,
    #[serde(default = "default_wm_upper_hk")]
    pub text_transform_upper_hotkey: String,
    #[serde(default = "default_wm_lower_hk")]
    pub text_transform_lower_hotkey: String,
    #[serde(default = "default_wm_title_hk")]
    pub text_transform_title_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub text_transform_clean_enabled: Value,
    #[serde(default = "default_wm_clean_hk")]
    pub text_transform_clean_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub screen_ocr_enabled: Value,
    #[serde(default = "default_wm_ocr_hk")]
    pub screen_ocr_hotkey: String,
    #[serde(default = "default_enabled_val")]
    pub color_picker_enabled: Value,
    #[serde(default = "default_wm_cp_hk")]
    pub color_picker_hotkey: String,
    #[serde(default = "default_wm_color_fmt")]
    pub color_format: String,
    #[serde(default = "default_enabled_val")]
    pub virtual_desktops_enabled: Value,
    #[serde(default = "default_enabled_val")]
    pub taskbar_scroll_enabled: Value,
    #[serde(default = "default_enabled_val")]
    pub sleep_enabled: Value,
    #[serde(default = "default_wm_sleep_hk")]
    pub sleep_hotkey: String,
    #[serde(default = "default_wm_sleep_mode")]
    pub sleep_mode: String,
    #[serde(default = "default_enabled_val")]
    pub sleep_mode_hibernate: Value,
    #[serde(default)]
    pub sleep_timer: u32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for WindowManagerConfig {
    fn default() -> Self {
        Self {
            enabled: default_enabled_val(),
            always_on_top_enabled: default_enabled_val(),
            always_on_top_hotkey: default_wm_aot_hk(),
            center_window_enabled: default_enabled_val(),
            center_window_hotkey: default_wm_center_hk(),
            hide_window_enabled: default_enabled_val(),
            hide_window_hotkey: default_wm_hide_hk(),
            transparency_wheel: default_enabled_val(),
            opacity: default_wm_opacity(),
            click_through_ghost: default_zero_val(),
            click_through_ghost_hotkey: default_wm_ghost_hk(),
            app_volume_wheel: default_enabled_val(),
            app_volume_mute_enabled: default_enabled_val(),
            app_volume_mute_hotkey: default_wm_app_mute_hk(),
            master_audio_mute_enabled: default_enabled_val(),
            master_audio_mute_hotkey: default_wm_master_mute_hk(),
            window_shade_enabled: default_zero_val(),
            window_shade_hotkey: default_wm_shade_hk(),
            borderless_enabled: default_enabled_val(),
            borderless_hotkey: default_wm_borderless_hk(),
            text_transform_enabled: default_enabled_val(),
            text_transform_upper_hotkey: default_wm_upper_hk(),
            text_transform_lower_hotkey: default_wm_lower_hk(),
            text_transform_title_hotkey: default_wm_title_hk(),
            text_transform_clean_enabled: default_enabled_val(),
            text_transform_clean_hotkey: default_wm_clean_hk(),
            screen_ocr_enabled: default_enabled_val(),
            screen_ocr_hotkey: default_wm_ocr_hk(),
            color_picker_enabled: default_enabled_val(),
            color_picker_hotkey: default_wm_cp_hk(),
            color_format: default_wm_color_fmt(),
            virtual_desktops_enabled: default_enabled_val(),
            taskbar_scroll_enabled: default_enabled_val(),
            sleep_enabled: default_enabled_val(),
            sleep_hotkey: default_wm_sleep_hk(),
            sleep_mode: default_wm_sleep_mode(),
            sleep_mode_hibernate: default_enabled_val(),
            sleep_timer: 0,
            extra: Map::new(),
        }
    }
}

impl WindowManagerConfig {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn reset_shortcuts(&mut self) {
        self.always_on_top_hotkey = default_wm_aot_hk();
        self.center_window_hotkey = default_wm_center_hk();
        self.hide_window_hotkey = default_wm_hide_hk();
        self.click_through_ghost_hotkey = default_wm_ghost_hk();
        self.app_volume_mute_hotkey = default_wm_app_mute_hk();
        self.master_audio_mute_hotkey = default_wm_master_mute_hk();
        self.window_shade_hotkey = default_wm_shade_hk();
        self.borderless_hotkey = default_wm_borderless_hk();
        self.text_transform_upper_hotkey = default_wm_upper_hk();
        self.text_transform_lower_hotkey = default_wm_lower_hk();
        self.text_transform_title_hotkey = default_wm_title_hk();
        self.text_transform_clean_hotkey = default_wm_clean_hk();
        self.screen_ocr_hotkey = default_wm_ocr_hk();
        self.color_picker_hotkey = default_wm_cp_hk();
        self.sleep_hotkey = default_wm_sleep_hk();
    }
    pub fn is_hibernate(&self) -> bool {
        self.sleep_mode.eq_ignore_ascii_case("hibernate")
            || value_to_bool(&self.sleep_mode_hibernate, true)
    }
    pub fn set_hibernate(&mut self, hib: bool) {
        self.sleep_mode = if hib { "hibernate" } else { "sleep" }.to_string();
        self.sleep_mode_hibernate = Value::from(if hib { 1 } else { 0 });
    }
    pub fn active_feature_count(&self) -> usize {
        if !self.is_enabled() {
            return 0;
        }
        [
            value_to_bool(&self.always_on_top_enabled, true),
            value_to_bool(&self.center_window_enabled, true),
            value_to_bool(&self.hide_window_enabled, true),
            value_to_bool(&self.transparency_wheel, true),
            value_to_bool(&self.app_volume_wheel, true),
            value_to_bool(&self.app_volume_mute_enabled, true),
            value_to_bool(&self.master_audio_mute_enabled, true),
            value_to_bool(&self.window_shade_enabled, false),
            value_to_bool(&self.borderless_enabled, true),
            value_to_bool(&self.text_transform_enabled, true),
            value_to_bool(&self.text_transform_clean_enabled, true),
            value_to_bool(&self.screen_ocr_enabled, true),
            value_to_bool(&self.color_picker_enabled, true),
            value_to_bool(&self.virtual_desktops_enabled, true),
            value_to_bool(&self.sleep_enabled, true),
        ]
        .into_iter()
        .filter(|&b| b)
        .count()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MouseGesturesConfig {
    #[serde(default = "default_zero_val")]
    pub corners_enabled: Value,
    #[serde(default = "default_mg_dwell")]
    pub dwell_duration: u32,
    #[serde(default = "default_mg_corner_size")]
    pub corner_size: u8,
    #[serde(default = "default_mg_mon_mode")]
    pub monitor_mode: String,
    #[serde(default)]
    pub corner_top_left: String,
    #[serde(default)]
    pub corner_top_right: String,
    #[serde(default)]
    pub corner_bottom_left: String,
    #[serde(default)]
    pub corner_bottom_right: String,
    #[serde(default = "default_zero_val")]
    pub gestures_enabled: Value,
    #[serde(default = "default_mg_trigger")]
    pub trigger_button: String,
    #[serde(default = "default_mg_timeout")]
    pub gesture_timeout: u32,
    #[serde(default = "default_mg_threshold")]
    pub stroke_threshold: u32,
    #[serde(default)]
    pub action_left: String,
    #[serde(default)]
    pub action_right: String,
    #[serde(default)]
    pub action_up: String,
    #[serde(default)]
    pub action_down: String,
    #[serde(default)]
    pub action_up_left: String,
    #[serde(default)]
    pub action_up_right: String,
    #[serde(default)]
    pub action_down_left: String,
    #[serde(default)]
    pub action_down_right: String,
    #[serde(default = "default_zero_val")]
    pub wheel_gesture_enabled: Value,
    #[serde(default = "default_mg_wheel_mode")]
    pub wheel_mode: String,
    #[serde(default = "default_zero_val")]
    pub rocker_enabled: Value,
    #[serde(default)]
    pub action_rocker_left: String,
    #[serde(default)]
    pub action_rocker_right: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for MouseGesturesConfig {
    fn default() -> Self {
        Self {
            corners_enabled: default_zero_val(),
            dwell_duration: default_mg_dwell(),
            corner_size: default_mg_corner_size(),
            monitor_mode: default_mg_mon_mode(),
            corner_top_left: "TaskView".into(),
            corner_top_right: "ActionCenter".into(),
            corner_bottom_left: "StartMenu".into(),
            corner_bottom_right: "ShowDesktop".into(),
            gestures_enabled: default_zero_val(),
            trigger_button: default_mg_trigger(),
            gesture_timeout: default_mg_timeout(),
            stroke_threshold: default_mg_threshold(),
            action_left: "Back".into(),
            action_right: "Forward".into(),
            action_up: "MaximizeWindow".into(),
            action_down: "MinimizeWindow".into(),
            action_up_left: "None".into(),
            action_up_right: "None".into(),
            action_down_left: "None".into(),
            action_down_right: "CloseWindow".into(),
            wheel_gesture_enabled: default_zero_val(),
            wheel_mode: default_mg_wheel_mode(),
            rocker_enabled: default_zero_val(),
            action_rocker_left: "Back".into(),
            action_rocker_right: "Forward".into(),
            extra: Map::new(),
        }
    }
}

impl MouseGesturesConfig {
    pub fn are_corners_enabled(&self) -> bool {
        value_to_bool(&self.corners_enabled, false)
    }
    pub fn are_gestures_enabled(&self) -> bool {
        value_to_bool(&self.gestures_enabled, false)
    }
    pub fn is_wheel_enabled(&self) -> bool {
        value_to_bool(&self.wheel_gesture_enabled, false)
            || self
                .extra
                .get("wheelGesturesEnabled")
                .map(|v| value_to_bool(v, false))
                .unwrap_or(false)
    }
    pub fn is_rocker_enabled(&self) -> bool {
        value_to_bool(&self.rocker_enabled, false)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadialMenuConfig {
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_rm_trigger")]
    pub trigger_button: String,
    #[serde(default = "default_rm_radius")]
    pub wheel_radius: u32,
    #[serde(default = "default_rm_slice_count")]
    pub slice_count: u8,
    #[serde(default)]
    pub center_action: String,
    #[serde(default = "default_rm_slices")]
    pub slices: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for RadialMenuConfig {
    fn default() -> Self {
        Self {
            enabled: default_enabled_val(),
            trigger_button: default_rm_trigger(),
            wheel_radius: default_rm_radius(),
            slice_count: default_rm_slice_count(),
            center_action: String::new(),
            slices: default_rm_slices(),
            extra: Map::new(),
        }
    }
}

impl RadialMenuConfig {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn normalized_slices(&self) -> [String; 8] {
        let defs = default_rm_slices();
        std::array::from_fn(|i| self.slices.get(i).cloned().unwrap_or_else(|| defs[i].clone()))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenScannerRegionBox {
    #[serde(default)]
    pub x1: i32,
    #[serde(default)]
    pub y1: i32,
    #[serde(default = "default_rb_x2")]
    pub x2: i32,
    #[serde(default = "default_rb_y2")]
    pub y2: i32,
}

fn default_rb_x2() -> i32 {
    1920
}
fn default_rb_y2() -> i32 {
    1080
}

impl Default for ScreenScannerRegionBox {
    fn default() -> Self {
        Self {
            x1: 0,
            y1: 0,
            x2: 1920,
            y2: 1080,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenScannerItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_ss_mode")]
    pub mode: String,
    #[serde(default = "default_ss_region")]
    pub region: String,
    #[serde(default)]
    pub region_box: ScreenScannerRegionBox,
    #[serde(default = "default_ss_pixel_color")]
    pub pixel_color: String,
    #[serde(default = "default_ss_pixel_var")]
    pub pixel_variation: u8,
    #[serde(default)]
    pub point_x: i32,
    #[serde(default)]
    pub point_y: i32,
    #[serde(default = "default_ss_point_color")]
    pub point_color: String,
    #[serde(default)]
    pub image_path: String,
    #[serde(default = "default_ss_image_var")]
    pub image_variation: u8,
    #[serde(default = "default_ss_condition")]
    pub condition: String,
    #[serde(default = "default_ss_repeat")]
    pub repeat_rule: String,
    #[serde(default = "default_ss_debounce")]
    pub debounce_ms: u32,
    #[serde(default = "default_ss_action_type")]
    pub action_type: String,
    #[serde(default = "default_ss_click_btn")]
    pub click_button: String,
    #[serde(default)]
    pub click_offset_x: i32,
    #[serde(default)]
    pub click_offset_y: i32,
    #[serde(default)]
    pub key_to_send: String,
    #[serde(default)]
    pub macro_id: String,
    #[serde(default)]
    pub app_launcher_id: String,
    #[serde(default = "default_ss_sys_action")]
    pub system_action: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default = "default_enabled_val")]
    pub osd_alert: Value,
    #[serde(default = "default_enabled_val")]
    pub sound_alert: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ScreenScannerItem {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = Value::from(if on { 1 } else { 0 });
    }
    pub fn wants_osd(&self) -> bool {
        value_to_bool(&self.osd_alert, true)
    }
    pub fn wants_sound(&self) -> bool {
        value_to_bool(&self.sound_alert, true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenScannerSection {
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_ss_scan_rate")]
    pub scan_rate: u32,
    #[serde(default)]
    pub items: Vec<ScreenScannerItem>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ScreenScannerSection {
    fn default() -> Self {
        Self {
            enabled: default_enabled_val(),
            scan_rate: default_ss_scan_rate(),
            items: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl ScreenScannerSection {
    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }
}

#[derive(Debug, Clone)]
pub struct ProfileSettings {
    pub name: String,
    pub target_exe: String,
    pub switch_trigger_enabled: bool,
    pub switch_on_focus: bool,
    pub switch_on_hover: bool,
    pub show_osd_icon: bool,
    pub osd_mode: String,
}

impl Default for ProfileSettings {
    fn default() -> Self {
        Self {
            name: String::new(),
            target_exe: String::new(),
            switch_trigger_enabled: true,
            switch_on_focus: true,
            switch_on_hover: false,
            show_osd_icon: true,
            osd_mode: "icon_text".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProfileSummary {
    pub key: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub is_default: bool,
    pub target_exe: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default = "default_profile")]
    pub active_profile: String,
    #[serde(default = "default_tab")]
    pub active_tab: String,
    #[serde(default = "default_enabled_val")]
    pub enabled: Value,
    #[serde(default = "default_zero_val")]
    pub profile_locked: Value,
    #[serde(default = "default_zero_val")]
    pub switch_on_hover_all: Value,
    #[serde(default)]
    pub hidden_modules: Vec<String>,
    #[serde(default)]
    pub profiles: BTreeMap<String, Value>,
    #[serde(default)]
    pub theme: ThemeConfig,
    #[serde(default)]
    pub text_expander: TextExpanderSection,
    #[serde(default)]
    pub key_remapper: KeyRemapperSection,
    #[serde(default)]
    pub app_launcher: AppLauncherSection,
    #[serde(default)]
    pub folder_creator: FolderCreatorSection,
    #[serde(default)]
    pub auto_clicker: AutoClickerConfig,
    #[serde(default)]
    pub macro_recorder: MacroRecorderSection,
    #[serde(default)]
    pub window_manager: WindowManagerConfig,
    #[serde(default)]
    pub mouse_gestures: MouseGesturesConfig,
    #[serde(default)]
    pub radial_menu: RadialMenuConfig,
    #[serde(default)]
    pub screen_scanner: ScreenScannerSection,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut profiles = BTreeMap::new();
        profiles.insert(
            "Default".to_string(),
            serde_json::json!({
                "id": "default",
                "name": "Default",
                "icon": "monitor",
                "color": "#d97706",
                "enabled": 1,
                "showOsdIcon": 1,
                "switchTriggerEnabled": 1,
                "switchOnFocus": 1,
                "switchOnHover": 0
            }),
        );
        Self {
            active_profile: default_profile(),
            active_tab: default_tab(),
            enabled: Value::from(default_one()),
            profile_locked: Value::from(0),
            switch_on_hover_all: Value::from(0),
            hidden_modules: Vec::new(),
            profiles,
            theme: ThemeConfig::default(),
            text_expander: TextExpanderSection::default(),
            key_remapper: KeyRemapperSection::default(),
            app_launcher: AppLauncherSection::default(),
            folder_creator: FolderCreatorSection::default(),
            auto_clicker: AutoClickerConfig::default(),
            macro_recorder: MacroRecorderSection::default(),
            window_manager: WindowManagerConfig::default(),
            mouse_gestures: MouseGesturesConfig::default(),
            radial_menu: RadialMenuConfig::default(),
            screen_scanner: ScreenScannerSection::default(),
            extra: Map::new(),
        }
    }
}

impl AppConfig {
    pub fn find_config_path() -> (Option<PathBuf>, PathBuf) {
        let mut roots = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for anc in dir.ancestors().take(5) {
                    roots.push(anc.to_path_buf());
                }
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            for anc in cwd.ancestors().take(5) {
                if !roots.contains(&anc.to_path_buf()) {
                    roots.push(anc.to_path_buf());
                }
            }
        }

        for r in &roots {
            let p = r.join("config.json");
            if p.exists() {
                return (Some(r.clone()), p);
            }
        }
        for r in &roots {
            let ex = r.join("config.example.json");
            if ex.exists() {
                let target = r.join("config.json");
                let _ = std::fs::copy(&ex, &target);
                if target.exists() {
                    return (Some(r.clone()), target);
                }
                return (Some(r.clone()), ex);
            }
        }
        let root = roots.into_iter().next();
        (root, PathBuf::from("config.json"))
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
        let mut cfg: Self = serde_json::from_str(&raw)
            .map_err(|e| format!("Failed to parse '{}': {e}", path.display()))?;
        if !cfg.profiles.contains_key(&cfg.active_profile) {
            if cfg.profiles.contains_key("Default") {
                cfg.active_profile = "Default".to_string();
            } else if let Some(first) = cfg.profiles.keys().next().cloned() {
                cfg.active_profile = first;
            }
        }
        cfg.sync_active_profile_from_map();
        Ok(cfg)
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        self.save_active_profile_to_map();
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        std::fs::write(path, json)
            .map_err(|e| format!("Failed to write '{}': {e}", path.display()))
    }

    pub fn is_enabled(&self) -> bool {
        value_to_bool(&self.enabled, true)
    }

    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = Value::from(if on { 1 } else { 0 });
    }

    pub fn is_profile_locked(&self) -> bool {
        value_to_bool(&self.profile_locked, false)
    }

    pub fn set_profile_locked(&mut self, locked: bool) {
        self.profile_locked = Value::from(if locked { 1 } else { 0 });
    }

    pub fn is_switch_on_hover_all(&self) -> bool {
        value_to_bool(&self.switch_on_hover_all, false)
    }

    pub fn set_switch_on_hover_all(&mut self, on: bool) {
        self.switch_on_hover_all = Value::from(if on { 1 } else { 0 });
    }

    pub fn is_module_hidden(&self, id: &str) -> bool {
        self.hidden_modules.iter().any(|m| m == id)
    }

    pub fn show_all_modules(&mut self) {
        self.hidden_modules.clear();
    }

    pub fn set_module_hidden(&mut self, id: &str, hidden: bool) {
        if hidden {
            if !self.is_module_hidden(id) {
                self.hidden_modules.push(id.to_string());
            }
            self.disable_module(id);
            if self.active_tab == id {
                const ORDER: &[&str] = &[
                    "textExpander",
                    "keyRemapper",
                    "systemTools",
                    "mouseGestures",
                    "radialMenu",
                    "appLauncher",
                    "folderCreator",
                    "autoClicker",
                    "macroRecorder",
                    "screenScanner",
                ];
                if let Some(next) = ORDER.iter().find(|m| !self.is_module_hidden(m)) {
                    self.active_tab = (*next).to_string();
                }
            }
        } else {
            self.hidden_modules.retain(|m| m != id);
        }
    }

    fn disable_module(&mut self, id: &str) {
        let zero = Value::from(0);
        match id {
            "textExpander" => self.text_expander.enabled = zero,
            "keyRemapper" => self.key_remapper.enabled = zero,
            "systemTools" => self.window_manager.enabled = zero,
            "mouseGestures" => {
                self.mouse_gestures.corners_enabled = Value::from(0);
                self.mouse_gestures.gestures_enabled = Value::from(0);
                self.mouse_gestures.wheel_gesture_enabled = Value::from(0);
                self.mouse_gestures.rocker_enabled = Value::from(0);
            }
            "radialMenu" => self.radial_menu.enabled = zero,
            "appLauncher" => self.app_launcher.enabled = zero,
            "folderCreator" => self.folder_creator.enabled = zero,
            "autoClicker" => self.auto_clicker.enabled = zero,
            "macroRecorder" => self.macro_recorder.enabled = zero,
            "screenScanner" => self.screen_scanner.enabled = zero,
            _ => {}
        }
    }

    pub fn sync_active_profile_from_map(&mut self) {
        let Some(prof) = self.profiles.get(&self.active_profile) else {
            return;
        };
        if let Some(v) = prof.get("textExpander") {
            if let Ok(sec) = serde_json::from_value::<TextExpanderSection>(v.clone()) {
                self.text_expander = sec;
            }
        }
        if let Some(v) = prof.get("keyRemapper") {
            if let Ok(sec) = serde_json::from_value::<KeyRemapperSection>(v.clone()) {
                self.key_remapper = sec;
            }
        }
        if let Some(v) = prof.get("appLauncher") {
            if let Ok(sec) = serde_json::from_value::<AppLauncherSection>(v.clone()) {
                self.app_launcher = sec;
            }
        }
        if let Some(v) = prof.get("folderCreator") {
            if let Ok(sec) = serde_json::from_value::<FolderCreatorSection>(v.clone()) {
                self.folder_creator = sec;
            }
        }
        if let Some(v) = prof.get("autoClicker") {
            if let Ok(sec) = serde_json::from_value::<AutoClickerConfig>(v.clone()) {
                self.auto_clicker = sec;
            }
        }
        if let Some(v) = prof.get("macroRecorder") {
            if let Ok(sec) = serde_json::from_value::<MacroRecorderSection>(v.clone()) {
                self.macro_recorder = sec;
            }
        }
        if let Some(v) = prof.get("windowManager") {
            if let Ok(sec) = serde_json::from_value::<WindowManagerConfig>(v.clone()) {
                self.window_manager = sec;
            }
        }
        if let Some(v) = prof.get("mouseGestures") {
            if let Ok(sec) = serde_json::from_value::<MouseGesturesConfig>(v.clone()) {
                self.mouse_gestures = sec;
            }
        }
        if let Some(v) = prof.get("radialMenu") {
            if let Ok(sec) = serde_json::from_value::<RadialMenuConfig>(v.clone()) {
                self.radial_menu = sec;
            }
        }
        if let Some(v) = prof.get("screenScanner") {
            if let Ok(sec) = serde_json::from_value::<ScreenScannerSection>(v.clone()) {
                self.screen_scanner = sec;
            }
        }
    }

    pub fn save_active_profile_to_map(&mut self) {
        let active = self.active_profile.clone();
        if let Some(prof_val) = self.profiles.get_mut(&active) {
            if let Some(obj) = prof_val.as_object_mut() {
                if let Ok(v) = serde_json::to_value(&self.text_expander) {
                    obj.insert("textExpander".to_string(), v);
                }
                if let Ok(v) = serde_json::to_value(&self.key_remapper) {
                    obj.insert("keyRemapper".to_string(), v);
                }
                if let Ok(v) = serde_json::to_value(&self.app_launcher) {
                    obj.insert("appLauncher".to_string(), v);
                }
                if let Ok(v) = serde_json::to_value(&self.folder_creator) {
                    obj.insert("folderCreator".to_string(), v);
                }
                if let Ok(v) = serde_json::to_value(&self.auto_clicker) {
                    obj.insert("autoClicker".to_string(), v);
                }
                if let Ok(v) = serde_json::to_value(&self.macro_recorder) {
                    obj.insert("macroRecorder".to_string(), v);
                }
                if let Ok(v) = serde_json::to_value(&self.window_manager) {
                    obj.insert("windowManager".to_string(), v);
                }
                if let Ok(v) = serde_json::to_value(&self.mouse_gestures) {
                    obj.insert("mouseGestures".to_string(), v);
                }
                if let Ok(v) = serde_json::to_value(&self.radial_menu) {
                    obj.insert("radialMenu".to_string(), v);
                }
                if let Ok(v) = serde_json::to_value(&self.screen_scanner) {
                    obj.insert("screenScanner".to_string(), v);
                }
            }
        }
        self.propagate_forced_items();
    }

    /// Propagates any item marked `forcedAllProfiles` from the active profile across all profiles.
    fn propagate_forced_items(&mut self) {
        let forced_te: Vec<TextExpanderItem> = self
            .text_expander
            .items
            .iter()
            .filter(|i| i.is_forced() && !i.id.is_empty())
            .cloned()
            .collect();
        let forced_kr: Vec<KeyRemapItem> = self
            .key_remapper
            .items
            .iter()
            .filter(|i| i.is_forced() && !i.id.is_empty())
            .cloned()
            .collect();
        let forced_al: Vec<AppLauncherItem> = self
            .app_launcher
            .items
            .iter()
            .filter(|i| i.is_forced() && !i.id.is_empty())
            .cloned()
            .collect();
        let forced_fc: Vec<FolderCreatorItem> = self
            .folder_creator
            .items
            .iter()
            .filter(|i| i.is_forced() && !i.id.is_empty())
            .cloned()
            .collect();
        let forced_mr: Vec<MacroItem> = self
            .macro_recorder
            .items
            .iter()
            .filter(|i| i.is_forced() && !i.id.is_empty())
            .cloned()
            .collect();

        let active = self.active_profile.clone();
        for (p_key, p_val) in &mut self.profiles {
            if p_key == &active {
                continue;
            }
            let Some(obj) = p_val.as_object_mut() else {
                continue;
            };
            sync_forced_vec_in_profile(obj, "textExpander", &forced_te, |i| &i.id);
            sync_forced_vec_in_profile(obj, "keyRemapper", &forced_kr, |i| &i.id);
            sync_forced_vec_in_profile(obj, "appLauncher", &forced_al, |i| &i.id);
            sync_forced_vec_in_profile(obj, "folderCreator", &forced_fc, |i| &i.id);
            sync_forced_vec_in_profile(obj, "macroRecorder", &forced_mr, |i| &i.id);
        }
    }

    pub fn switch_profile(&mut self, target: &str) -> bool {
        if !self.profiles.contains_key(target) {
            return false;
        }
        if self.active_profile == target {
            return false;
        }
        self.save_active_profile_to_map();
        self.active_profile = target.to_string();
        self.sync_active_profile_from_map();
        true
    }

    pub fn profile_settings(&self, key: &str) -> ProfileSettings {
        let Some(p) = self.profiles.get(key) else {
            return ProfileSettings {
                name: key.to_string(),
                ..Default::default()
            };
        };
        let name = p
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(key)
            .to_string();
        let target_exe = p
            .get("targetExe")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let switch_trigger_enabled = p
            .get("switchTriggerEnabled")
            .map(|v| value_to_bool(v, true))
            .unwrap_or(true);
        let switch_on_focus = p
            .get("switchOnFocus")
            .map(|v| value_to_bool(v, true))
            .unwrap_or(true);
        let switch_on_hover = p
            .get("switchOnHover")
            .map(|v| value_to_bool(v, false))
            .unwrap_or(false);
        let show_osd_icon = p
            .get("showOsdIcon")
            .map(|v| value_to_bool(v, true))
            .unwrap_or(true);
        let osd_mode = p
            .get("osdMode")
            .and_then(|v| v.as_str())
            .unwrap_or("icon_text")
            .to_string();
        ProfileSettings {
            name,
            target_exe,
            switch_trigger_enabled,
            switch_on_focus,
            switch_on_hover,
            show_osd_icon,
            osd_mode,
        }
    }

    pub fn update_profile_settings(&mut self, key: &str, settings: &ProfileSettings) {
        if let Some(p) = self.profiles.get_mut(key) {
            if let Some(obj) = p.as_object_mut() {
                if !settings.name.trim().is_empty() {
                    obj.insert("name".to_string(), Value::from(settings.name.trim()));
                }
                obj.insert(
                    "targetExe".to_string(),
                    Value::from(settings.target_exe.trim()),
                );
                obj.insert(
                    "switchTriggerEnabled".to_string(),
                    Value::from(if settings.switch_trigger_enabled { 1 } else { 0 }),
                );
                obj.insert(
                    "switchOnFocus".to_string(),
                    Value::from(if settings.switch_on_focus { 1 } else { 0 }),
                );
                obj.insert(
                    "switchOnHover".to_string(),
                    Value::from(if settings.switch_on_hover { 1 } else { 0 }),
                );
                obj.insert(
                    "showOsdIcon".to_string(),
                    Value::from(if settings.show_osd_icon { 1 } else { 0 }),
                );
                obj.insert("osdMode".to_string(), Value::from(settings.osd_mode.as_str()));
            }
        }
    }

    pub fn create_profile(
        &mut self,
        name: &str,
        target_exe: &str,
        switch_on_hover: bool,
        switch_on_focus: bool,
        show_osd_icon: bool,
    ) -> Result<String, String> {
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Err("Profile name cannot be empty.".to_string());
        }
        if self.profiles.contains_key(clean_name) {
            return Err(format!("Profile '{clean_name}' already exists."));
        }

        self.save_active_profile_to_map();

        let mut base = self
            .profiles
            .get("Default")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));

        // Disable non-forced items in the newly created profile so user starts clean
        if let Some(obj) = base.as_object_mut() {
            for mod_key in [
                "textExpander",
                "keyRemapper",
                "appLauncher",
                "folderCreator",
                "macroRecorder",
                "screenScanner",
            ] {
                if let Some(sec) = obj.get_mut(mod_key).and_then(|v| v.as_object_mut()) {
                    if let Some(items) = sec.get_mut("items").and_then(|v| v.as_array_mut()) {
                        for it in items {
                            if let Some(io) = it.as_object_mut() {
                                let forced = io
                                    .get("forcedAllProfiles")
                                    .map(|v| value_to_bool(v, false))
                                    .unwrap_or(false)
                                    || io
                                        .get("allProfiles")
                                        .map(|v| value_to_bool(v, false))
                                        .unwrap_or(false);
                                if !forced {
                                    io.insert("enabled".to_string(), Value::from(0));
                                }
                            }
                        }
                    }
                }
            }
            if let Some(ac) = obj.get_mut("autoClicker").and_then(|v| v.as_object_mut()) {
                ac.insert("enabled".to_string(), Value::from(0));
            }
            obj.insert("name".to_string(), Value::from(clean_name));
            obj.insert("targetExe".to_string(), Value::from(target_exe.trim()));
            obj.insert("switchTriggerEnabled".to_string(), Value::from(1));
            obj.insert(
                "switchOnHover".to_string(),
                Value::from(if switch_on_hover { 1 } else { 0 }),
            );
            obj.insert(
                "switchOnFocus".to_string(),
                Value::from(if switch_on_focus { 1 } else { 0 }),
            );
            obj.insert(
                "showOsdIcon".to_string(),
                Value::from(if show_osd_icon { 1 } else { 0 }),
            );
        }

        let key = clean_name.to_string();
        self.profiles.insert(key.clone(), base);
        self.active_profile = key.clone();
        self.sync_active_profile_from_map();
        Ok(key)
    }

    pub fn duplicate_profile(&mut self, source_key: &str, new_name: &str) -> Result<String, String> {
        let clean_name = new_name.trim();
        if clean_name.is_empty() {
            return Err("Profile name cannot be empty.".to_string());
        }
        if self.profiles.contains_key(clean_name) {
            return Err(format!("Profile '{clean_name}' already exists."));
        }
        self.save_active_profile_to_map();
        let mut cloned = self
            .profiles
            .get(source_key)
            .cloned()
            .ok_or_else(|| format!("Source profile '{source_key}' not found."))?;
        if let Some(obj) = cloned.as_object_mut() {
            obj.insert("name".to_string(), Value::from(clean_name));
            obj.insert("id".to_string(), Value::from(next_unique_id("prof")));
        }
        let key = clean_name.to_string();
        self.profiles.insert(key.clone(), cloned);
        self.active_profile = key.clone();
        self.sync_active_profile_from_map();
        Ok(key)
    }

    pub fn delete_profile(&mut self, key: &str) -> bool {
        if key.eq_ignore_ascii_case("Default") || !self.profiles.contains_key(key) {
            return false;
        }
        self.profiles.remove(key);
        if self.active_profile == key {
            self.active_profile = if self.profiles.contains_key("Default") {
                "Default".to_string()
            } else {
                self.profiles
                    .keys()
                    .next()
                    .cloned()
                    .unwrap_or_else(|| "Default".to_string())
            };
            self.sync_active_profile_from_map();
        }
        true
    }

    pub fn profile_summaries(&self) -> Vec<ProfileSummary> {
        let mut out = Vec::new();
        for (key, val) in &self.profiles {
            let name = val
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(key)
                .to_string();
            let icon = val
                .get("icon")
                .and_then(|v| v.as_str())
                .unwrap_or("monitor")
                .to_string();
            let color = val
                .get("color")
                .and_then(|v| v.as_str())
                .unwrap_or("#d97706")
                .to_string();
            let target_exe = val
                .get("targetExe")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let is_default = key.eq_ignore_ascii_case("Default")
                || val
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.eq_ignore_ascii_case("default"))
                    .unwrap_or(false);
            out.push(ProfileSummary {
                key: key.clone(),
                name,
                icon,
                color,
                is_default,
                target_exe,
            });
        }
        out.sort_by(|a, b| match (a.is_default, b.is_default) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
        });
        out
    }

    pub fn total_active_count(&self) -> usize {
        let te = if self.text_expander.is_enabled() {
            self.text_expander
                .items
                .iter()
                .filter(|i| i.is_enabled())
                .count()
        } else {
            0
        };
        let kr = if self.key_remapper.is_enabled() {
            self.key_remapper
                .items
                .iter()
                .filter(|i| i.is_enabled())
                .count()
        } else {
            0
        };
        let al = if self.app_launcher.is_enabled() {
            self.app_launcher
                .items
                .iter()
                .filter(|i| i.is_enabled())
                .count()
        } else {
            0
        };
        let fc = if self.folder_creator.is_enabled() {
            self.folder_creator
                .items
                .iter()
                .filter(|i| i.is_enabled())
                .count()
        } else {
            0
        };
        let mr = if self.macro_recorder.is_enabled() {
            self.macro_recorder
                .items
                .iter()
                .filter(|i| i.is_enabled())
                .count()
        } else {
            0
        };
        let ac = usize::from(self.auto_clicker.is_enabled());
        let wm = self.window_manager.active_feature_count();
        let mg = usize::from(self.mouse_gestures.are_corners_enabled())
            + usize::from(self.mouse_gestures.are_gestures_enabled());
        let rm = usize::from(self.radial_menu.is_enabled());
        let ss = if self.screen_scanner.is_enabled() {
            self.screen_scanner
                .items
                .iter()
                .filter(|i| i.is_enabled())
                .count()
        } else {
            0
        };
        te + kr + al + fc + mr + ac + wm + mg + rm + ss
    }
}

fn sync_forced_vec_in_profile<T: Serialize>(
    prof_obj: &mut Map<String, Value>,
    mod_key: &str,
    forced: &[T],
    id_of: impl Fn(&T) -> &str,
) {
    if forced.is_empty() {
        return;
    }
    let entry = prof_obj
        .entry(mod_key.to_string())
        .or_insert_with(|| serde_json::json!({ "enabled": 1, "items": [] }));
    let Some(sec) = entry.as_object_mut() else {
        return;
    };
    let items_val = sec
        .entry("items".to_string())
        .or_insert_with(|| Value::Array(Vec::new()));
    let Some(arr) = items_val.as_array_mut() else {
        return;
    };
    for item in forced {
        let id = id_of(item);
        let Ok(val) = serde_json::to_value(item) else {
            continue;
        };
        if let Some(pos) = arr
            .iter()
            .position(|v| v.get("id").and_then(|x| x.as_str()) == Some(id))
        {
            arr[pos] = val;
        } else {
            arr.push(val);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_real_config_json_losslessly() {
        let p = Path::new(r"e:\Auto-Keyboard\config.json");
        if !p.exists() {
            return;
        }
        let orig_raw = std::fs::read_to_string(p).expect("read config.json");
        let orig_val: Value = serde_json::from_str(&orig_raw).expect("parse raw json");
        let cfg = AppConfig::load(p).expect("load AppConfig");

        assert!(cfg.profiles.contains_key("Default"));
        assert!(!cfg.theme.bg_color.is_empty());
        assert!(!cfg.theme.accent_color.is_empty());

        let rt_str = serde_json::to_string(&cfg).expect("serialize");
        let rt_val: Value = serde_json::from_str(&rt_str).expect("reparse");
        let orig_obj = orig_val.as_object().unwrap();
        let rt_obj = rt_val.as_object().unwrap();
        for key in orig_obj.keys() {
            assert!(rt_obj.contains_key(key), "lost top-level key: {key}");
        }
    }

    #[test]
    fn profile_switch_and_forced_item_sync() {
        let mut cfg = AppConfig::default();
        cfg.text_expander.items.push(TextExpanderItem {
            id: "te-forced".into(),
            input: "@@all".into(),
            output: "shared@example.com".into(),
            multiline: Value::from(0),
            enabled: Value::from(1),
            forced_all_profiles: Value::from(1),
            extra: Map::new(),
        });
        cfg.text_expander.items.push(TextExpanderItem {
            id: "te-local".into(),
            input: "@@def".into(),
            output: "default-only".into(),
            multiline: Value::from(0),
            enabled: Value::from(1),
            forced_all_profiles: Value::from(0),
            extra: Map::new(),
        });
        cfg.save_active_profile_to_map();

        let key = cfg
            .create_profile("Editor", "code.exe", true, true, true)
            .expect("create profile");
        assert_eq!(cfg.active_profile, key);

        // Forced item stays enabled, non-forced item disabled in new profile
        let forced = cfg
            .text_expander
            .items
            .iter()
            .find(|i| i.id == "te-forced")
            .unwrap();
        let local = cfg
            .text_expander
            .items
            .iter()
            .find(|i| i.id == "te-local")
            .unwrap();
        assert!(forced.is_enabled());
        assert!(!local.is_enabled());

        // Toggling forced item in Editor propagates back to Default
        cfg.text_expander
            .items
            .iter_mut()
            .find(|i| i.id == "te-forced")
            .unwrap()
            .set_enabled(false);
        assert!(cfg.switch_profile("Default"));
        let def_forced = cfg
            .text_expander
            .items
            .iter()
            .find(|i| i.id == "te-forced")
            .unwrap();
        assert!(!def_forced.is_enabled());
    }

    #[test]
    fn hiding_module_disables_it_and_moves_active_tab() {
        let mut cfg = AppConfig::default();
        cfg.active_tab = "radialMenu".into();
        cfg.radial_menu.enabled = Value::from(1);
        cfg.folder_creator.enabled = Value::from(1);
        cfg.mouse_gestures.corners_enabled = Value::from(1);
        cfg.mouse_gestures.gestures_enabled = Value::from(1);

        cfg.set_module_hidden("radialMenu", true);
        assert!(cfg.is_module_hidden("radialMenu"));
        assert!(!cfg.radial_menu.is_enabled());
        assert_ne!(cfg.active_tab, "radialMenu");

        cfg.set_module_hidden("folderCreator", true);
        assert!(cfg.is_module_hidden("folderCreator"));
        assert!(!cfg.folder_creator.is_enabled());

        cfg.set_module_hidden("mouseGestures", true);
        assert!(cfg.is_module_hidden("mouseGestures"));
        assert!(!cfg.mouse_gestures.are_corners_enabled());
        assert!(!cfg.mouse_gestures.are_gestures_enabled());

        cfg.set_module_hidden("radialMenu", false);
        assert!(!cfg.is_module_hidden("radialMenu"));
        // Stays disabled until user explicitly re-enables it
        assert!(!cfg.radial_menu.is_enabled());

        cfg.show_all_modules();
        assert!(cfg.hidden_modules.is_empty());
    }
}
