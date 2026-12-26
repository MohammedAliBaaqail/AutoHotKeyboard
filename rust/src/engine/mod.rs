pub mod folder_creator;
pub mod gestures_corners;
pub mod icons;
pub mod keys;
pub mod radial_menu;
pub mod screen_scanner;
pub mod sender;
pub mod system_tools;
pub mod tray_osd;
pub mod window_monitor;

use crate::config::{
    value_to_bool, AppConfig, FolderCreatorItem, MacroStep, MouseGesturesConfig, RadialMenuConfig,
};
use crate::engine::folder_creator::{execute_folder_creation, needs_name_prompt};
use crate::engine::gestures_corners::{
    classify_stroke_octant, gesture_action_for_octant, spawn_hot_corners_thread, HotCornerState,
};
use crate::engine::keys::{
    is_modifier_vk, is_shortcut_trigger, name_from_vk, parse_hotkey, parse_remap_modifier_target,
    HotkeySpec,
};
use crate::engine::radial_menu::{show_radial_menu, RadialThemeColors};
use crate::engine::screen_scanner::ScreenScannerController;
use crate::engine::sender::{
    launch_target, play_beep_async, send_backspaces, send_hotkey_combo, send_mouse_action,
    send_unicode_text, send_vk_down, send_vk_tap, send_vk_up, toggle_master_mute,
    MouseClickAction, AHK_INJECTED_TAG,
};
use crate::engine::system_tools::{
    adjust_active_app_volume, adjust_window_transparency, cancel_sleep_timer, center_active_window,
    execute_system_action, hide_active_window, is_sleep_timer_active, select_screen_region_blocking,
    start_color_picker, start_screen_ocr, switch_virtual_desktop, toggle_active_app_mute,
    toggle_always_on_top, toggle_borderless_fullscreen, toggle_ghost_mode, toggle_window_shade,
    transform_selected_text, trigger_sleep_or_hibernate, SystemActionContext,
};
use crate::engine::tray_osd::{spawn_tray_and_osd, OsdRequest, TrayOsdHandle};
use crate::engine::window_monitor::{
    spawn_window_monitor, stop_window_monitor, MonitorSharedState, ProfileMatchRule,
};
use crate::theme::NeuTheme;
use crossbeam_channel::{unbounded, Receiver, Sender};
use parking_lot::{Mutex, RwLock};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ToUnicode, VK_CAPITAL, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetAncestor, GetClassNameW, GetForegroundWindow,
    GetMessageW, GetWindowThreadProcessId, PostThreadMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, WindowFromPoint, GA_ROOT, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
    LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

#[derive(Debug, Clone)]
pub enum EngineEvent {
    StatusToast(String),
    CapturedHotkey(String),
    MacroStepRecorded(MacroStep),
    AutoClickerState(bool),
    MacroLoopState { id: String, running: bool },
    ProfileSwitchRequested { profile_name: String, trigger_exe: String },
    FolderNamePrompt(FolderCreatorItem),
    ColorPicked { hex: String, formatted: String, x: i32, y: i32 },
    RegionSelected { x1: i32, y1: i32, x2: i32, y2: i32 },
    SleepTimerState { active: bool, seconds_left: u32, mode: String },
    ScreenScannerState { active_ids: Vec<String> },
    TrayToggleWindow,
    TrayToggleEngine,
    TrayToggleLock,
    TrayExit,
}

#[derive(Debug, Clone)]
enum HotstringAction {
    ExpandText { trigger: String, output: String },
    LaunchApp { trigger: String, target: String },
    CreateFolders { item: FolderCreatorItem },
}

#[derive(Debug, Clone)]
struct CompiledHotstring {
    trigger: String,
    chars_len: usize,
    action: HotstringAction,
}

#[derive(Debug, Clone)]
struct CompiledRemap {
    spec: HotkeySpec,
    target_raw: String,
    target_mod_vk: Option<u16>,
    target_spec: Option<HotkeySpec>,
    is_mute: bool,
}

#[derive(Debug, Clone)]
struct CompiledMacro {
    id: String,
    spec: HotkeySpec,
    playback_mode: String,
    repeat_interval_ms: u32,
    steps: Vec<MacroStep>,
}

#[derive(Debug, Clone)]
struct CompiledAppHotkey {
    spec: HotkeySpec,
    trigger: String,
    target: String,
}

#[derive(Debug, Clone)]
struct CompiledFolderHotkey {
    spec: HotkeySpec,
    item: FolderCreatorItem,
}

#[derive(Debug, Clone)]
enum SystemHotkeyAction {
    AlwaysOnTop,
    CenterWindow,
    HideWindow,
    GhostMode,
    AppVolumeMute,
    MasterAudioMute,
    AppVolumeDelta(f32),
    WindowShade,
    Borderless,
    TextUpper,
    TextLower,
    TextTitle,
    TextClean,
    ScreenOcr,
    ColorPicker,
    NextDesktop,
    PrevDesktop,
    SleepTrigger,
    RadialMenuOpen,
    ScannerToggleItem(String),
}

#[derive(Debug, Clone)]
struct CompiledSystemHotkey {
    spec: HotkeySpec,
    action: SystemHotkeyAction,
}

#[derive(Debug, Clone)]
struct EngineSnapshot {
    hotstrings: Vec<CompiledHotstring>,
    remaps: Vec<CompiledRemap>,
    app_hotkeys: Vec<CompiledAppHotkey>,
    folder_hotkeys: Vec<CompiledFolderHotkey>,
    system_hotkeys: Vec<CompiledSystemHotkey>,
    macros: Vec<CompiledMacro>,
    ac_enabled: bool,
    ac_hotkey: Option<HotkeySpec>,
    ac_button: String,
    ac_double: bool,
    ac_cps: u8,
    ac_limit: u32,
    wm_transparency_wheel: bool,
    wm_app_volume_wheel: bool,
    wm_taskbar_scroll: bool,
    mg: MouseGesturesConfig,
    rm: RadialMenuConfig,
    osd_bg: [u8; 3],
    osd_accent: [u8; 3],
    osd_text: [u8; 3],
    osd_radius: f32,
}

impl Default for EngineSnapshot {
    fn default() -> Self {
        Self {
            hotstrings: Vec::new(),
            remaps: Vec::new(),
            app_hotkeys: Vec::new(),
            folder_hotkeys: Vec::new(),
            system_hotkeys: Vec::new(),
            macros: Vec::new(),
            ac_enabled: true,
            ac_hotkey: parse_hotkey("F8"),
            ac_button: "Left".to_string(),
            ac_double: false,
            ac_cps: 20,
            ac_limit: 0,
            wm_transparency_wheel: true,
            wm_app_volume_wheel: true,
            wm_taskbar_scroll: true,
            mg: MouseGesturesConfig::default(),
            rm: RadialMenuConfig::default(),
            osd_bg: [0xE8, 0xDF, 0xD5],
            osd_accent: [0xD9, 0x77, 0x06],
            osd_text: [0x1E, 0x29, 0x3B],
            osd_radius: 8.0,
        }
    }
}

enum ActionCmd {
    SendExpansion {
        erase_chars: usize,
        trigger: String,
        output: String,
    },
    LaunchApp {
        erase_chars: usize,
        trigger: String,
        target: String,
    },
    RunFolderCreator {
        erase_chars: usize,
        item: FolderCreatorItem,
        project_name: Option<String>,
    },
    SendKeyOrCombo {
        target_raw: String,
        target_spec: Option<HotkeySpec>,
    },
    ToggleMute,
    SystemHotkey(SystemHotkeyAction),
    SystemAction {
        action_id: String,
        source: String,
    },
    AdjustTransparency(i16),
    AdjustAppVolume(f32),
    SwitchDesktop(i32),
    GestureWheel {
        dir: i32,
        mode: String,
    },
    ReplayMouseClick(String),
    OpenRadialAt {
        x: i32,
        y: i32,
        trigger_mouse_vk: Option<i32>,
    },
    PlayMacroOnce {
        steps: Vec<MacroStep>,
    },
    StartMacroLoop {
        id: String,
        steps: Vec<MacroStep>,
        interval_ms: u32,
    },
    StopMacroLoop {
        id: String,
    },
    ToggleMacroLoop {
        id: String,
        steps: Vec<MacroStep>,
        interval_ms: u32,
    },
    StopAllMacroLoops,
}

struct HookRuntime {
    snapshot: Arc<RwLock<EngineSnapshot>>,
    enabled: Arc<AtomicBool>,
    auto_clicker_running: Arc<AtomicBool>,
    key_capture_active: Arc<AtomicBool>,
    macro_recording: Arc<AtomicBool>,
    macro_fixed_delay: Arc<AtomicBool>,
    own_pid: u32,
    action_tx: Sender<ActionCmd>,
    event_tx: Sender<EngineEvent>,
    ring: VecDeque<char>,
    held_remaps: HashMap<u16, u16>,
    held_macro_keys: HashMap<u16, String>,
    macro_down_keys: HashSet<u16>,
    last_macro_time: Option<Instant>,
    macro_loops_active: Arc<AtomicBool>,
    // Mouse gesture state
    gesture_down: Option<(String, i32, i32, Instant)>,
    gesture_wheel_used: bool,
    rocker_used: bool,
    lmb_phys_down: bool,
    rmb_phys_down: bool,
}

static HOOK_STATE: Mutex<Option<HookRuntime>> = Mutex::new(None);
static ACTIVE_KB_HHOOK: AtomicU32 = AtomicU32::new(0);
static ACTIVE_MOUSE_HHOOK: AtomicU32 = AtomicU32::new(0);

pub struct AutomationEngine {
    snapshot: Arc<RwLock<EngineSnapshot>>,
    action_ctx: Arc<RwLock<SystemActionContext>>,
    monitor_state: Arc<MonitorSharedState>,
    hot_corner_state: Arc<HotCornerState>,
    scanner: ScreenScannerController,
    enabled: Arc<AtomicBool>,
    auto_clicker_running: Arc<AtomicBool>,
    key_capture_active: Arc<AtomicBool>,
    macro_recording: Arc<AtomicBool>,
    macro_fixed_delay: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    hook_thread_id: Arc<AtomicU32>,
    action_tx: Sender<ActionCmd>,
    event_rx: Receiver<EngineEvent>,
    event_tx: Sender<EngineEvent>,
    tray: TrayOsdHandle,
}

impl AutomationEngine {
    pub fn start(config: &AppConfig, theme: &NeuTheme) -> Self {
        let (event_tx, event_rx) = unbounded::<EngineEvent>();
        let (action_tx, action_rx) = unbounded::<ActionCmd>();

        let own_pid = std::process::id();
        let enabled = Arc::new(AtomicBool::new(config.is_enabled()));
        let auto_clicker_running = Arc::new(AtomicBool::new(false));
        let key_capture_active = Arc::new(AtomicBool::new(false));
        let macro_recording = Arc::new(AtomicBool::new(false));
        let macro_fixed_delay = Arc::new(AtomicBool::new(
            config.macro_recorder.uses_standard_delays(),
        ));
        let macro_loops_active = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));
        let hook_thread_id = Arc::new(AtomicU32::new(0));

        let snapshot = Arc::new(RwLock::new(compile_snapshot(config, theme)));
        let action_ctx = Arc::new(RwLock::new(build_action_ctx(
            config,
            own_pid,
            event_tx.clone(),
        )));

        let monitor_state = Arc::new(MonitorSharedState {
            enabled: AtomicBool::new(config.is_enabled()),
            profile_locked: AtomicBool::new(config.is_profile_locked()),
            switch_on_hover_all: AtomicBool::new(config.is_switch_on_hover_all()),
            shutdown: AtomicBool::new(false),
            own_pid,
            rules: RwLock::new(compile_profile_rules(config)),
            active_profile: RwLock::new(config.active_profile.clone()),
            thread_id: AtomicU32::new(0),
        });

        let hot_corner_state = Arc::new(HotCornerState {
            enabled: enabled.clone(),
            shutdown: shutdown.clone(),
            config: Arc::new(RwLock::new(config.mouse_gestures.clone())),
            action_ctx: action_ctx.clone(),
        });

        let scanner = ScreenScannerController::start(
            enabled.clone(),
            shutdown.clone(),
            config.screen_scanner.clone(),
            action_ctx.clone(),
            event_tx.clone(),
        );
        let scanner_active_ids_fn = Arc::new(Mutex::new(scanner.active_ids()));
        let _ = scanner_active_ids_fn;

        // Spawn Action Executor thread
        let snap_for_exec = snapshot.clone();
        let ctx_for_exec = action_ctx.clone();
        let scanner_ref = Arc::new(Mutex::new(Vec::<String>::new()));
        let _ = scanner_ref;
        spawn_action_executor(
            action_rx,
            event_tx.clone(),
            macro_loops_active.clone(),
            shutdown.clone(),
            snap_for_exec,
            ctx_for_exec,
            scanner.active_ids_arc(),
        );

        // Spawn Auto-Clicker thread
        spawn_auto_clicker(
            snapshot.clone(),
            auto_clicker_running.clone(),
            shutdown.clone(),
            event_tx.clone(),
        );

        // Spawn Window Monitor & Hot Corners
        let _ = spawn_window_monitor(monitor_state.clone(), event_tx.clone());
        spawn_hot_corners_thread(hot_corner_state.clone());

        // Spawn Win32 System Tray & Cursor-Monitor OSD
        let tray = spawn_tray_and_osd(
            event_tx.clone(),
            config.is_enabled(),
            config.is_profile_locked(),
        );

        // Install WH_KEYBOARD_LL + WH_MOUSE_LL on dedicated message-loop thread
        *HOOK_STATE.lock() = Some(HookRuntime {
            snapshot: snapshot.clone(),
            enabled: enabled.clone(),
            auto_clicker_running: auto_clicker_running.clone(),
            key_capture_active: key_capture_active.clone(),
            macro_recording: macro_recording.clone(),
            macro_fixed_delay: macro_fixed_delay.clone(),
            own_pid,
            action_tx: action_tx.clone(),
            event_tx: event_tx.clone(),
            ring: VecDeque::with_capacity(64),
            held_remaps: HashMap::new(),
            held_macro_keys: HashMap::new(),
            macro_down_keys: HashSet::new(),
            last_macro_time: None,
            macro_loops_active: macro_loops_active.clone(),
            gesture_down: None,
            gesture_wheel_used: false,
            rocker_used: false,
            lmb_phys_down: false,
            rmb_phys_down: false,
        });

        let tid_out = hook_thread_id.clone();
        let _ = std::thread::Builder::new()
            .name("ahk-ll-hooks".into())
            .spawn(move || unsafe {
                let tid = windows::Win32::System::Threading::GetCurrentThreadId();
                tid_out.store(tid, Ordering::Relaxed);
                let kb_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_kb_proc), None, 0).ok();
                let ms_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), None, 0).ok();
                if let Some(h) = kb_hook {
                    ACTIVE_KB_HHOOK.store(h.0 as u32, Ordering::Relaxed);
                }
                if let Some(h) = ms_hook {
                    ACTIVE_MOUSE_HHOOK.store(h.0 as u32, Ordering::Relaxed);
                }
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if let Some(h) = kb_hook {
                    let _ = UnhookWindowsHookEx(h);
                }
                if let Some(h) = ms_hook {
                    let _ = UnhookWindowsHookEx(h);
                }
                ACTIVE_KB_HHOOK.store(0, Ordering::Relaxed);
                ACTIVE_MOUSE_HHOOK.store(0, Ordering::Relaxed);
                *HOOK_STATE.lock() = None;
            });

        Self {
            snapshot,
            action_ctx,
            monitor_state,
            hot_corner_state,
            scanner,
            enabled,
            auto_clicker_running,
            key_capture_active,
            macro_recording,
            macro_fixed_delay,
            shutdown,
            hook_thread_id,
            action_tx,
            event_rx,
            event_tx,
            tray,
        }
    }

    pub fn update_from_config(&self, config: &AppConfig, theme: &NeuTheme) {
        *self.snapshot.write() = compile_snapshot(config, theme);
        *self.action_ctx.write() = build_action_ctx(config, std::process::id(), self.event_tx.clone());
        *self.hot_corner_state.config.write() = config.mouse_gestures.clone();
        self.scanner.update_section(config.screen_scanner.clone());

        let en = config.is_enabled();
        let locked = config.is_profile_locked();
        self.enabled.store(en, Ordering::Relaxed);
        self.monitor_state.enabled.store(en, Ordering::Relaxed);
        self.monitor_state.profile_locked.store(locked, Ordering::Relaxed);
        self.monitor_state
            .switch_on_hover_all
            .store(config.is_switch_on_hover_all(), Ordering::Relaxed);
        *self.monitor_state.rules.write() = compile_profile_rules(config);
        *self.monitor_state.active_profile.write() = config.active_profile.clone();
        self.tray.sync_state(en, locked);
        if !en {
            self.stop_auto_clicker();
            self.scanner.stop_all();
            let _ = self.action_tx.send(ActionCmd::StopAllMacroLoops);
        }
    }

    pub fn drain_events(&self) -> Vec<EngineEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn start_key_capture(&self) {
        self.key_capture_active.store(true, Ordering::Relaxed);
    }

    pub fn cancel_key_capture(&self) {
        self.key_capture_active.store(false, Ordering::Relaxed);
    }

    pub fn set_macro_recording(&self, active: bool, fixed_delay: bool) {
        self.macro_fixed_delay.store(fixed_delay, Ordering::Relaxed);
        if let Some(mut guard) = HOOK_STATE.try_lock() {
            if let Some(rt) = guard.as_mut() {
                rt.macro_down_keys.clear();
                rt.last_macro_time = None;
            }
        }
        let was = self.macro_recording.swap(active, Ordering::Relaxed);
        if active && !was {
            play_beep_async(1100, 65);
        } else if !active && was {
            play_beep_async(700, 65);
        }
    }

    pub fn is_macro_recording(&self) -> bool {
        self.macro_recording.load(Ordering::Relaxed)
    }

    pub fn is_auto_clicker_running(&self) -> bool {
        self.auto_clicker_running.load(Ordering::Relaxed)
    }

    pub fn toggle_auto_clicker(&self) {
        let next = !self.auto_clicker_running.load(Ordering::Relaxed);
        self.auto_clicker_running.store(next, Ordering::Relaxed);
        play_beep_async(if next { 1100 } else { 550 }, 60);
        let _ = self.event_tx.send(EngineEvent::AutoClickerState(next));
    }

    pub fn stop_auto_clicker(&self) {
        if self.auto_clicker_running.swap(false, Ordering::Relaxed) {
            let _ = self.event_tx.send(EngineEvent::AutoClickerState(false));
        }
    }

    pub fn test_play_macro(&self, steps: Vec<MacroStep>) {
        if !steps.is_empty() {
            let _ = self.action_tx.send(ActionCmd::PlayMacroOnce { steps });
        }
    }

    pub fn test_launch_target(&self, target: String) {
        let _ = self.action_tx.send(ActionCmd::LaunchApp {
            erase_chars: 0,
            trigger: target.clone(),
            target,
        });
    }

    pub fn run_folder_creator(&self, item: FolderCreatorItem, project_name: Option<String>) {
        let _ = self.action_tx.send(ActionCmd::RunFolderCreator {
            erase_chars: 0,
            item,
            project_name,
        });
    }

    pub fn trigger_color_picker(&self) {
        let fmt = self.action_ctx.read().color_format.clone();
        start_color_picker(fmt, self.event_tx.clone());
    }

    pub fn trigger_screen_ocr(&self) {
        start_screen_ocr(self.event_tx.clone());
    }

    pub fn select_region_async(&self) {
        let tx = self.event_tx.clone();
        let _ = std::thread::Builder::new().name("ahk-region-pick".into()).spawn(move || {
            if let Some((x1, y1, x2, y2)) = select_screen_region_blocking() {
                let _ = tx.send(EngineEvent::RegionSelected { x1, y1, x2, y2 });
                let _ = tx.send(EngineEvent::StatusToast(format!(
                    "Region selected: ({x1},{y1})–({x2},{y2})"
                )));
            }
        });
    }

    pub fn cancel_sleep_timer(&self) {
        cancel_sleep_timer(&self.event_tx);
    }

    pub fn trigger_sleep_now_or_timer(&self) {
        let ctx = self.action_ctx.read().clone();
        trigger_sleep_or_hibernate(ctx.sleep_hibernate, ctx.sleep_timer_min, self.event_tx.clone());
    }

    pub fn preview_radial_menu(&self) {
        let mut pt = POINT::default();
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
        }
        let _ = self.action_tx.send(ActionCmd::OpenRadialAt {
            x: pt.x,
            y: pt.y,
            trigger_mouse_vk: None,
        });
    }

    pub fn toggle_scanner_master(&self) {
        self.scanner.toggle_master();
    }

    pub fn toggle_scanner_item(&self, id: &str) {
        self.scanner.toggle_item(id);
    }

    pub fn active_scanner_ids(&self) -> Vec<String> {
        self.scanner.active_ids()
    }

    pub fn show_profile_osd(&self, profile_name: &str, icon_path: Option<PathBuf>) {
        let snap = self.snapshot.read();
        self.tray.show_osd(OsdRequest {
            profile_name: profile_name.to_string(),
            icon_path,
            bg_rgb: snap.osd_bg,
            accent_rgb: snap.osd_accent,
            text_rgb: snap.osd_text,
            radius: snap.osd_radius.max(8.0),
        });
    }

    pub fn hide_main_window(&self) {
        self.tray.hide_main_window();
    }

    pub fn show_main_window(&self) {
        self.tray.show_main_window();
    }

    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
        self.auto_clicker_running.store(false, Ordering::Relaxed);
        stop_window_monitor(&self.monitor_state);
        self.scanner.stop_all();
        let _ = self.action_tx.send(ActionCmd::StopAllMacroLoops);
        self.tray.shutdown();
        let tid = self.hook_thread_id.load(Ordering::Relaxed);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn build_action_ctx(
    config: &AppConfig,
    own_pid: u32,
    event_tx: Sender<EngineEvent>,
) -> SystemActionContext {
    let app_launchers = config
        .app_launcher
        .items
        .iter()
        .map(|i| (i.id.clone(), i.name.clone(), i.target.clone()))
        .collect();
    let macros = config
        .macro_recorder
        .items
        .iter()
        .map(|i| (i.id.clone(), i.name.clone(), i.steps.clone()))
        .collect();
    SystemActionContext {
        own_pid,
        event_tx,
        color_format: config.window_manager.color_format.clone(),
        sleep_hibernate: config.window_manager.is_hibernate(),
        sleep_timer_min: config.window_manager.sleep_timer,
        app_launchers,
        macros,
    }
}

fn compile_profile_rules(config: &AppConfig) -> Vec<ProfileMatchRule> {
    let mut out = Vec::new();
    for (key, _val) in &config.profiles {
        let s = config.profile_settings(key);
        let target_exes: Vec<String> = s
            .target_exe
            .split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        out.push(ProfileMatchRule {
            key: key.clone(),
            target_exes,
            switch_trigger_enabled: s.switch_trigger_enabled,
            switch_on_focus: s.switch_on_focus,
            switch_on_hover: s.switch_on_hover,
            is_default: key.eq_ignore_ascii_case("Default"),
        });
    }
    out
}

fn is_mouse_trigger_name(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "rbutton" | "mbutton" | "xbutton1" | "xbutton2"
    )
}

fn mouse_btn_to_vk(name: &str) -> Option<i32> {
    match name.trim().to_ascii_lowercase().as_str() {
        "rbutton" => Some(0x02),
        "mbutton" => Some(0x04),
        "xbutton1" => Some(0x05),
        "xbutton2" => Some(0x06),
        _ => None,
    }
}

fn compile_snapshot(config: &AppConfig, theme: &NeuTheme) -> EngineSnapshot {
    let mut hotstrings = Vec::new();
    let mut remaps = Vec::new();
    let mut app_hotkeys = Vec::new();
    let mut folder_hotkeys = Vec::new();
    let mut system_hotkeys = Vec::new();
    let mut macros = Vec::new();

    if config.text_expander.is_enabled() {
        for item in &config.text_expander.items {
            let trig = item.input.trim();
            if item.is_enabled() && !trig.is_empty() && !item.output.is_empty() {
                hotstrings.push(CompiledHotstring {
                    trigger: trig.to_string(),
                    chars_len: trig.chars().count(),
                    action: HotstringAction::ExpandText {
                        trigger: trig.to_string(),
                        output: item.output.clone(),
                    },
                });
            }
        }
    }

    if config.key_remapper.is_enabled() {
        for item in &config.key_remapper.items {
            if !item.is_enabled() {
                continue;
            }
            let Some(spec) = parse_hotkey(&item.source) else {
                continue;
            };
            let tgt = item.target.trim();
            if tgt.is_empty() {
                continue;
            }
            let is_mute = tgt.eq_ignore_ascii_case("MuteAudio");
            let target_mod_vk = parse_remap_modifier_target(tgt);
            let target_spec = if is_mute || target_mod_vk.is_some() {
                None
            } else {
                parse_hotkey(tgt)
            };
            remaps.push(CompiledRemap {
                spec,
                target_raw: tgt.to_string(),
                target_mod_vk,
                target_spec,
                is_mute,
            });
        }
    }

    if config.app_launcher.is_enabled() {
        for item in &config.app_launcher.items {
            let trig = item.trigger.trim();
            let target = item.target.trim();
            if !item.is_enabled() || trig.is_empty() || target.is_empty() {
                continue;
            }
            if is_shortcut_trigger(trig, &item.trigger_type) {
                if let Some(spec) = parse_hotkey(trig) {
                    app_hotkeys.push(CompiledAppHotkey {
                        spec,
                        trigger: trig.to_string(),
                        target: target.to_string(),
                    });
                }
            } else {
                hotstrings.push(CompiledHotstring {
                    trigger: trig.to_string(),
                    chars_len: trig.chars().count(),
                    action: HotstringAction::LaunchApp {
                        trigger: trig.to_string(),
                        target: target.to_string(),
                    },
                });
            }
        }
    }

    if config.folder_creator.is_enabled() {
        for item in &config.folder_creator.items {
            let trig = item.trigger.trim();
            if !item.is_enabled() || trig.is_empty() || item.folder_paths.trim().is_empty() {
                continue;
            }
            if is_shortcut_trigger(trig, &item.trigger_type) {
                if let Some(spec) = parse_hotkey(trig) {
                    folder_hotkeys.push(CompiledFolderHotkey {
                        spec,
                        item: item.clone(),
                    });
                }
            } else {
                hotstrings.push(CompiledHotstring {
                    trigger: trig.to_string(),
                    chars_len: trig.chars().count(),
                    action: HotstringAction::CreateFolders { item: item.clone() },
                });
            }
        }
    }

    if config.macro_recorder.is_enabled() {
        for item in &config.macro_recorder.items {
            if !item.is_enabled() || item.steps.is_empty() {
                continue;
            }
            if let Some(spec) = parse_hotkey(&item.trigger) {
                macros.push(CompiledMacro {
                    id: item.id.clone(),
                    spec,
                    playback_mode: item.playback_mode.clone(),
                    repeat_interval_ms: item.repeat_interval.max(10),
                    steps: item.steps.clone(),
                });
            }
        }
    }

    // Window Manager (System Tools) hotkeys
    let wm = &config.window_manager;
    if wm.is_enabled() {
        let mut push_hk = |enabled: bool, raw: &str, act: SystemHotkeyAction| {
            if enabled {
                if let Some(spec) = parse_hotkey(raw) {
                    system_hotkeys.push(CompiledSystemHotkey { spec, action: act });
                }
            }
        };
        push_hk(value_to_bool(&wm.always_on_top_enabled, true), &wm.always_on_top_hotkey, SystemHotkeyAction::AlwaysOnTop);
        push_hk(value_to_bool(&wm.center_window_enabled, true), &wm.center_window_hotkey, SystemHotkeyAction::CenterWindow);
        push_hk(value_to_bool(&wm.hide_window_enabled, true), &wm.hide_window_hotkey, SystemHotkeyAction::HideWindow);
        push_hk(value_to_bool(&wm.click_through_ghost, false), &wm.click_through_ghost_hotkey, SystemHotkeyAction::GhostMode);
        push_hk(value_to_bool(&wm.app_volume_mute_enabled, true), &wm.app_volume_mute_hotkey, SystemHotkeyAction::AppVolumeMute);
        push_hk(value_to_bool(&wm.master_audio_mute_enabled, true), &wm.master_audio_mute_hotkey, SystemHotkeyAction::MasterAudioMute);
        if value_to_bool(&wm.app_volume_wheel, true) {
            push_hk(true, "^!PgUp", SystemHotkeyAction::AppVolumeDelta(0.05));
            push_hk(true, "^!PgDn", SystemHotkeyAction::AppVolumeDelta(-0.05));
        }
        push_hk(value_to_bool(&wm.window_shade_enabled, false), &wm.window_shade_hotkey, SystemHotkeyAction::WindowShade);
        push_hk(value_to_bool(&wm.borderless_enabled, true), &wm.borderless_hotkey, SystemHotkeyAction::Borderless);
        if value_to_bool(&wm.text_transform_enabled, true) {
            push_hk(true, &wm.text_transform_upper_hotkey, SystemHotkeyAction::TextUpper);
            push_hk(true, &wm.text_transform_lower_hotkey, SystemHotkeyAction::TextLower);
            push_hk(true, &wm.text_transform_title_hotkey, SystemHotkeyAction::TextTitle);
        }
        push_hk(value_to_bool(&wm.text_transform_clean_enabled, true), &wm.text_transform_clean_hotkey, SystemHotkeyAction::TextClean);
        push_hk(value_to_bool(&wm.screen_ocr_enabled, true), &wm.screen_ocr_hotkey, SystemHotkeyAction::ScreenOcr);
        push_hk(value_to_bool(&wm.color_picker_enabled, true), &wm.color_picker_hotkey, SystemHotkeyAction::ColorPicker);
        if value_to_bool(&wm.virtual_desktops_enabled, true) {
            push_hk(true, "^!Left", SystemHotkeyAction::PrevDesktop);
            push_hk(true, "^!Right", SystemHotkeyAction::NextDesktop);
        }
        push_hk(value_to_bool(&wm.sleep_enabled, true), &wm.sleep_hotkey, SystemHotkeyAction::SleepTrigger);
    }

    // Radial Menu keyboard trigger
    if config.radial_menu.is_enabled() && !is_mouse_trigger_name(&config.radial_menu.trigger_button) {
        if let Some(spec) = parse_hotkey(&config.radial_menu.trigger_button) {
            system_hotkeys.push(CompiledSystemHotkey {
                spec,
                action: SystemHotkeyAction::RadialMenuOpen,
            });
        }
    }

    // Screen Scanner per-rule hotkeys
    if config.screen_scanner.is_enabled() {
        for item in &config.screen_scanner.items {
            if item.is_enabled() && !item.trigger.trim().is_empty() && !item.id.is_empty() {
                if let Some(spec) = parse_hotkey(&item.trigger) {
                    system_hotkeys.push(CompiledSystemHotkey {
                        spec,
                        action: SystemHotkeyAction::ScannerToggleItem(item.id.clone()),
                    });
                }
            }
        }
    }

    hotstrings.sort_by(|a, b| b.chars_len.cmp(&a.chars_len));

    EngineSnapshot {
        hotstrings,
        remaps,
        app_hotkeys,
        folder_hotkeys,
        system_hotkeys,
        macros,
        ac_enabled: config.auto_clicker.is_enabled(),
        ac_hotkey: parse_hotkey(&config.auto_clicker.hotkey),
        ac_button: config.auto_clicker.button.clone(),
        ac_double: config.auto_clicker.click_type.eq_ignore_ascii_case("Double"),
        ac_cps: config.auto_clicker.cps.clamp(1, 100),
        ac_limit: config.auto_clicker.limit,
        wm_transparency_wheel: wm.is_enabled() && value_to_bool(&wm.transparency_wheel, true),
        wm_app_volume_wheel: wm.is_enabled() && value_to_bool(&wm.app_volume_wheel, true),
        wm_taskbar_scroll: wm.is_enabled()
            && value_to_bool(&wm.virtual_desktops_enabled, true)
            && value_to_bool(&wm.taskbar_scroll_enabled, true),
        mg: config.mouse_gestures.clone(),
        rm: config.radial_menu.clone(),
        osd_bg: [theme.bg.r(), theme.bg.g(), theme.bg.b()],
        osd_accent: [theme.accent.r(), theme.accent.g(), theme.accent.b()],
        osd_text: [theme.text_primary.r(), theme.text_primary.g(), theme.text_primary.b()],
        osd_radius: theme.radius_card.max(8.0),
    }
}

impl ScreenScannerController {
    fn active_ids_arc(&self) -> Arc<Mutex<HashSet<String>>> {
        self.shared_active_ids()
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_action_executor(
    rx: Receiver<ActionCmd>,
    event_tx: Sender<EngineEvent>,
    loops_active: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    snapshot: Arc<RwLock<EngineSnapshot>>,
    action_ctx: Arc<RwLock<SystemActionContext>>,
    scanner_ids: Arc<Mutex<HashSet<String>>>,
) {
    let _ = std::thread::Builder::new()
        .name("ahk-actions".into())
        .spawn(move || {
            let mut active_loops: HashMap<String, Arc<AtomicBool>> = HashMap::new();
            while let Ok(cmd) = rx.recv() {
                if shutdown.load(Ordering::Relaxed) {
                    break;
                }
                match cmd {
                    ActionCmd::SendExpansion { erase_chars, trigger, output } => {
                        send_backspaces(erase_chars);
                        if erase_chars > 0 {
                            std::thread::sleep(Duration::from_millis(8));
                        }
                        send_unicode_text(&output);
                        let _ = event_tx.send(EngineEvent::StatusToast(format!("Expanded: {trigger}")));
                    }
                    ActionCmd::LaunchApp { erase_chars, trigger, target } => {
                        if erase_chars > 0 {
                            send_backspaces(erase_chars);
                        }
                        match launch_target(&target) {
                            Ok(()) => {
                                let _ = event_tx.send(EngineEvent::StatusToast(format!("Launched: {trigger}")));
                            }
                            Err(e) => {
                                let _ = event_tx.send(EngineEvent::StatusToast(e));
                            }
                        }
                    }
                    ActionCmd::RunFolderCreator { erase_chars, item, project_name } => {
                        if erase_chars > 0 {
                            send_backspaces(erase_chars);
                        }
                        if project_name.is_none() && needs_name_prompt(&item) {
                            let _ = event_tx.send(EngineEvent::FolderNamePrompt(item));
                        } else {
                            match execute_folder_creation(&item, project_name.as_deref()) {
                                Ok(n) => {
                                    let _ = event_tx.send(EngineEvent::StatusToast(format!("Created {n} folder(s)")));
                                }
                                Err(e) => {
                                    play_beep_async(400, 100);
                                    let _ = event_tx.send(EngineEvent::StatusToast(e));
                                }
                            }
                        }
                    }
                    ActionCmd::SendKeyOrCombo { target_raw, target_spec } => {
                        if let Some(spec) = target_spec {
                            send_hotkey_combo(&spec);
                        } else {
                            send_unicode_text(&target_raw);
                        }
                    }
                    ActionCmd::ToggleMute => {
                        toggle_master_mute();
                        let _ = event_tx.send(EngineEvent::StatusToast("Toggled Master Audio Mute".into()));
                    }
                    ActionCmd::SystemHotkey(act) => {
                        let ctx = action_ctx.read().clone();
                        let msg = match act {
                            SystemHotkeyAction::AlwaysOnTop => toggle_always_on_top(ctx.own_pid),
                            SystemHotkeyAction::CenterWindow => center_active_window(ctx.own_pid),
                            SystemHotkeyAction::HideWindow => hide_active_window(ctx.own_pid),
                            SystemHotkeyAction::GhostMode => toggle_ghost_mode(ctx.own_pid),
                            SystemHotkeyAction::AppVolumeMute => toggle_active_app_mute(ctx.own_pid),
                            SystemHotkeyAction::MasterAudioMute => {
                                toggle_master_mute();
                                Some("Toggled Master Audio Mute".into())
                            }
                            SystemHotkeyAction::AppVolumeDelta(d) => adjust_active_app_volume(d, ctx.own_pid),
                            SystemHotkeyAction::WindowShade => toggle_window_shade(ctx.own_pid),
                            SystemHotkeyAction::Borderless => toggle_borderless_fullscreen(ctx.own_pid),
                            SystemHotkeyAction::TextUpper => transform_selected_text("upper"),
                            SystemHotkeyAction::TextLower => transform_selected_text("lower"),
                            SystemHotkeyAction::TextTitle => transform_selected_text("title"),
                            SystemHotkeyAction::TextClean => transform_selected_text("clean"),
                            SystemHotkeyAction::ScreenOcr => {
                                start_screen_ocr(event_tx.clone());
                                None
                            }
                            SystemHotkeyAction::ColorPicker => {
                                start_color_picker(ctx.color_format.clone(), event_tx.clone());
                                None
                            }
                            SystemHotkeyAction::NextDesktop => switch_virtual_desktop(1),
                            SystemHotkeyAction::PrevDesktop => switch_virtual_desktop(-1),
                            SystemHotkeyAction::SleepTrigger => {
                                trigger_sleep_or_hibernate(ctx.sleep_hibernate, ctx.sleep_timer_min, event_tx.clone());
                                None
                            }
                            SystemHotkeyAction::RadialMenuOpen => {
                                let mut pt = POINT::default();
                                unsafe {
                                    let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
                                }
                                let s = snapshot.read().clone();
                                show_radial_menu(
                                    pt.x,
                                    pt.y,
                                    s.rm,
                                    RadialThemeColors {
                                        bg: s.osd_bg,
                                        accent: s.osd_accent,
                                        text: s.osd_text,
                                        radius: s.osd_radius,
                                    },
                                    None,
                                    ctx,
                                );
                                None
                            }
                            SystemHotkeyAction::ScannerToggleItem(id) => {
                                let mut set = scanner_ids.lock();
                                if !set.remove(&id) {
                                    set.insert(id);
                                    play_beep_async(850, 75);
                                } else {
                                    play_beep_async(450, 75);
                                }
                                let ids: Vec<String> = set.iter().cloned().collect();
                                drop(set);
                                let _ = event_tx.send(EngineEvent::ScreenScannerState { active_ids: ids });
                                None
                            }
                        };
                        if let Some(m) = msg {
                            let _ = event_tx.send(EngineEvent::StatusToast(m));
                        }
                    }
                    ActionCmd::SystemAction { action_id, source } => {
                        let ctx = action_ctx.read().clone();
                        execute_system_action(&action_id, &source, &ctx);
                    }
                    ActionCmd::AdjustTransparency(delta) => {
                        let pid = action_ctx.read().own_pid;
                        if let Some(m) = adjust_window_transparency(delta, pid) {
                            let _ = event_tx.send(EngineEvent::StatusToast(m));
                        }
                    }
                    ActionCmd::AdjustAppVolume(delta) => {
                        let pid = action_ctx.read().own_pid;
                        if let Some(m) = adjust_active_app_volume(delta, pid) {
                            let _ = event_tx.send(EngineEvent::StatusToast(m));
                        }
                    }
                    ActionCmd::SwitchDesktop(dir) => {
                        if let Some(m) = switch_virtual_desktop(dir) {
                            let _ = event_tx.send(EngineEvent::StatusToast(m));
                        }
                    }
                    ActionCmd::GestureWheel { dir, mode } => {
                        if mode.eq_ignore_ascii_case("tabs") {
                            send_hotkey_combo(&HotkeySpec {
                                ctrl: true,
                                alt: false,
                                shift: dir < 0,
                                win: false,
                                caps: false,
                                vk: 0x09,
                            });
                        } else {
                            let vk = if dir > 0 { 0xAF } else { 0xAE };
                            send_vk_tap(vk);
                            send_vk_tap(vk);
                        }
                    }
                    ActionCmd::ReplayMouseClick(btn) => {
                        send_mouse_action(&btn, MouseClickAction::Click);
                    }
                    ActionCmd::OpenRadialAt { x, y, trigger_mouse_vk } => {
                        let s = snapshot.read().clone();
                        let ctx = action_ctx.read().clone();
                        show_radial_menu(
                            x,
                            y,
                            s.rm,
                            RadialThemeColors {
                                bg: s.osd_bg,
                                accent: s.osd_accent,
                                text: s.osd_text,
                                radius: s.osd_radius,
                            },
                            trigger_mouse_vk,
                            ctx,
                        );
                    }
                    ActionCmd::PlayMacroOnce { steps } => {
                        let stop = Arc::new(AtomicBool::new(false));
                        std::thread::spawn(move || {
                            play_macro_steps(&steps, &stop);
                        });
                    }
                    ActionCmd::StartMacroLoop { id, steps, interval_ms } => {
                        if active_loops.contains_key(&id) {
                            continue;
                        }
                        let stop = Arc::new(AtomicBool::new(false));
                        active_loops.insert(id.clone(), stop.clone());
                        loops_active.store(true, Ordering::Relaxed);
                        let ev = event_tx.clone();
                        let id_c = id.clone();
                        let _ = ev.send(EngineEvent::MacroLoopState { id: id.clone(), running: true });
                        std::thread::spawn(move || {
                            while !stop.load(Ordering::Relaxed) {
                                play_macro_steps(&steps, &stop);
                                if stop.load(Ordering::Relaxed) {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(interval_ms.max(10) as u64));
                            }
                            let _ = ev.send(EngineEvent::MacroLoopState { id: id_c, running: false });
                        });
                    }
                    ActionCmd::StopMacroLoop { id } => {
                        if let Some(flag) = active_loops.remove(&id) {
                            flag.store(true, Ordering::Relaxed);
                        }
                        loops_active.store(!active_loops.is_empty(), Ordering::Relaxed);
                    }
                    ActionCmd::ToggleMacroLoop { id, steps, interval_ms } => {
                        if let Some(flag) = active_loops.remove(&id) {
                            flag.store(true, Ordering::Relaxed);
                            play_beep_async(600, 55);
                            loops_active.store(!active_loops.is_empty(), Ordering::Relaxed);
                        } else {
                            let stop = Arc::new(AtomicBool::new(false));
                            active_loops.insert(id.clone(), stop.clone());
                            loops_active.store(true, Ordering::Relaxed);
                            play_beep_async(1100, 55);
                            let ev = event_tx.clone();
                            let id_c = id.clone();
                            let _ = ev.send(EngineEvent::MacroLoopState { id: id.clone(), running: true });
                            std::thread::spawn(move || {
                                while !stop.load(Ordering::Relaxed) {
                                    play_macro_steps(&steps, &stop);
                                    if stop.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    std::thread::sleep(Duration::from_millis(interval_ms.max(10) as u64));
                                }
                                let _ = ev.send(EngineEvent::MacroLoopState { id: id_c, running: false });
                            });
                        }
                    }
                    ActionCmd::StopAllMacroLoops => {
                        for (_, flag) in active_loops.drain() {
                            flag.store(true, Ordering::Relaxed);
                        }
                        loops_active.store(false, Ordering::Relaxed);
                    }
                }
            }
            for (_, flag) in active_loops.drain() {
                flag.store(true, Ordering::Relaxed);
            }
        });
}

fn play_macro_steps(steps: &[MacroStep], stop: &AtomicBool) {
    for step in steps {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let act = step.action.trim();
        let key = step.key.trim();
        let delay = step.delay.max(5) as u64;

        if act.eq_ignore_ascii_case("Delay") {
            std::thread::sleep(Duration::from_millis(delay));
            continue;
        }
        if key.is_empty() {
            continue;
        }

        let k_low = key.to_ascii_lowercase();
        if matches!(
            k_low.as_str(),
            "lbutton" | "rbutton" | "mbutton" | "left" | "right" | "middle"
        ) {
            let btn = match k_low.as_str() {
                "rbutton" | "right" => "Right",
                "mbutton" | "middle" => "Middle",
                _ => "Left",
            };
            let m_act = if act.eq_ignore_ascii_case("Down") {
                MouseClickAction::Down
            } else if act.eq_ignore_ascii_case("Up") {
                MouseClickAction::Up
            } else {
                MouseClickAction::Click
            };
            send_mouse_action(btn, m_act);
        } else if let Some(spec) = parse_hotkey(key) {
            if act.eq_ignore_ascii_case("Down") {
                send_vk_down(spec.vk);
            } else if act.eq_ignore_ascii_case("Up") {
                send_vk_up(spec.vk);
            } else {
                send_vk_tap(spec.vk);
            }
        }
        std::thread::sleep(Duration::from_millis(delay));
    }
}

fn spawn_auto_clicker(
    snapshot: Arc<RwLock<EngineSnapshot>>,
    running: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    event_tx: Sender<EngineEvent>,
) {
    let _ = std::thread::Builder::new()
        .name("ahk-autoclick".into())
        .spawn(move || {
            let mut clicks_done = 0u32;
            let mut was_running = false;
            while !shutdown.load(Ordering::Relaxed) {
                let is_on = running.load(Ordering::Relaxed);
                if !is_on {
                    was_running = false;
                    clicks_done = 0;
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                }
                if !was_running {
                    was_running = true;
                    clicks_done = 0;
                }
                let (btn, is_double, cps, limit) = {
                    let s = snapshot.read();
                    (s.ac_button.clone(), s.ac_double, s.ac_cps.max(1), s.ac_limit)
                };
                send_mouse_action(
                    &btn,
                    if is_double {
                        MouseClickAction::DoubleClick
                    } else {
                        MouseClickAction::Click
                    },
                );
                clicks_done += 1;
                if limit > 0 && clicks_done >= limit {
                    running.store(false, Ordering::Relaxed);
                    play_beep_async(800, 80);
                    let _ = event_tx.send(EngineEvent::AutoClickerState(false));
                    continue;
                }
                let interval_ms = (1000u64 / cps as u64).max(10);
                std::thread::sleep(Duration::from_millis(interval_ms));
            }
        });
}

fn get_foreground_pid() -> u32 {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return 0;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid
    }
}

fn is_cursor_over_taskbar(pt: POINT) -> bool {
    unsafe {
        let hit = WindowFromPoint(pt);
        if hit.0.is_null() {
            return false;
        }
        let root = GetAncestor(hit, GA_ROOT);
        let hwnd = if !root.0.is_null() { root } else { hit };
        let mut buf = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut buf);
        if len <= 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..len as usize]);
        cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd"
    }
}

fn vk_is_down(vk: u16) -> bool {
    unsafe { (GetKeyState(vk as i32) & (0x8000u16 as i16)) != 0 }
}

fn current_modifiers() -> (bool, bool, bool, bool) {
    let ctrl = vk_is_down(0xA2) || vk_is_down(0xA3) || vk_is_down(0x11);
    let alt = vk_is_down(0xA4) || vk_is_down(0xA5) || vk_is_down(0x12);
    let shift = vk_is_down(0xA0) || vk_is_down(0xA1) || vk_is_down(0x10);
    let win = vk_is_down(0x5B) || vk_is_down(0x5C);
    (ctrl, alt, shift, win)
}

fn vk_to_unicode_str(vk: u16, scan: u32, shift: bool) -> String {
    let mut state = [0u8; 256];
    if shift {
        state[VK_SHIFT.0 as usize] = 0x80;
    }
    let caps_on = unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 };
    if caps_on {
        state[VK_CAPITAL.0 as usize] = 0x01;
    }
    let mut buf = [0u16; 8];
    let n = unsafe { ToUnicode(vk as u32, scan, Some(&state), &mut buf, 0) };
    if n > 0 {
        String::from_utf16_lossy(&buf[..n as usize])
    } else {
        String::new()
    }
}

unsafe extern "system" fn low_level_mouse_proc(
    n_code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let hhook = HHOOK(ACTIVE_MOUSE_HHOOK.load(Ordering::Relaxed) as isize as *mut _);
    if n_code < 0 {
        return CallNextHookEx(hhook, n_code, wparam, lparam);
    }
    let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
    if ms.dwExtraInfo == AHK_INJECTED_TAG || (ms.flags & LLMHF_INJECTED) != 0 {
        return CallNextHookEx(hhook, n_code, wparam, lparam);
    }

    let msg = wparam.0 as u32;
    let swallow = {
        let mut guard = HOOK_STATE.lock();
        if let Some(rt) = guard.as_mut() {
            handle_mouse_event(rt, msg, ms.pt, ms.mouseData)
        } else {
            false
        }
    };

    if swallow {
        LRESULT(1)
    } else {
        CallNextHookEx(hhook, n_code, wparam, lparam)
    }
}

fn handle_mouse_event(rt: &mut HookRuntime, msg: u32, pt: POINT, mouse_data: u32) -> bool {
    if !rt.enabled.load(Ordering::Relaxed) {
        return false;
    }
    let (ctrl, alt, _shift, win) = current_modifiers();
    let snap = rt.snapshot.read().clone();

    match msg {
        WM_MOUSEWHEEL => {
            let delta = ((mouse_data >> 16) as i16) as i32;
            let dir = if delta > 0 { 1 } else { -1 };

            if win && !alt && !ctrl && snap.wm_transparency_wheel {
                let _ = rt.action_tx.send(ActionCmd::AdjustTransparency((dir * 20) as i16));
                return true;
            }
            if alt && !win && !ctrl && snap.wm_app_volume_wheel {
                let _ = rt.action_tx.send(ActionCmd::AdjustAppVolume(dir as f32 * 0.05));
                return true;
            }
            if rt.gesture_down.is_some() && snap.mg.is_wheel_enabled() {
                rt.gesture_wheel_used = true;
                let _ = rt.action_tx.send(ActionCmd::GestureWheel {
                    dir,
                    mode: snap.mg.wheel_mode.clone(),
                });
                return true;
            }
            if !win && !alt && !ctrl && snap.wm_taskbar_scroll && is_cursor_over_taskbar(pt) {
                let _ = rt.action_tx.send(ActionCmd::SwitchDesktop(dir));
                return true;
            }
            false
        }
        WM_LBUTTONDOWN => {
            rt.lmb_phys_down = true;
            if snap.mg.is_rocker_enabled() && rt.rmb_phys_down {
                rt.rocker_used = true;
                let act = snap.mg.action_rocker_left.clone();
                if !act.is_empty() && !act.eq_ignore_ascii_case("None") {
                    let _ = rt.action_tx.send(ActionCmd::SystemAction {
                        action_id: act,
                        source: "Rocker Left".into(),
                    });
                    return true;
                }
            }
            false
        }
        WM_RBUTTONDOWN => {
            rt.rmb_phys_down = true;
            if snap.mg.is_rocker_enabled() && rt.lmb_phys_down {
                rt.rocker_used = true;
                let act = snap.mg.action_rocker_right.clone();
                if !act.is_empty() && !act.eq_ignore_ascii_case("None") {
                    let _ = rt.action_tx.send(ActionCmd::SystemAction {
                        action_id: act,
                        source: "Rocker Right".into(),
                    });
                    return true;
                }
            }
            if snap.rm.is_enabled() && snap.rm.trigger_button.eq_ignore_ascii_case("RButton") {
                let _ = rt.action_tx.send(ActionCmd::OpenRadialAt {
                    x: pt.x,
                    y: pt.y,
                    trigger_mouse_vk: mouse_btn_to_vk("RButton"),
                });
                return true;
            }
            if snap.mg.are_gestures_enabled() && snap.mg.trigger_button.eq_ignore_ascii_case("RButton")
            {
                rt.gesture_down = Some(("Right".into(), pt.x, pt.y, Instant::now()));
                rt.gesture_wheel_used = false;
                rt.rocker_used = false;
                return true;
            }
            false
        }
        WM_RBUTTONUP => {
            rt.rmb_phys_down = false;
            finish_gesture_if_btn(rt, "Right", pt, &snap)
        }
        WM_MBUTTONDOWN => {
            if snap.rm.is_enabled() && snap.rm.trigger_button.eq_ignore_ascii_case("MButton") {
                let _ = rt.action_tx.send(ActionCmd::OpenRadialAt {
                    x: pt.x,
                    y: pt.y,
                    trigger_mouse_vk: mouse_btn_to_vk("MButton"),
                });
                return true;
            }
            if snap.mg.are_gestures_enabled() && snap.mg.trigger_button.eq_ignore_ascii_case("MButton")
            {
                rt.gesture_down = Some(("Middle".into(), pt.x, pt.y, Instant::now()));
                rt.gesture_wheel_used = false;
                rt.rocker_used = false;
                return true;
            }
            false
        }
        WM_MBUTTONUP => finish_gesture_if_btn(rt, "Middle", pt, &snap),
        WM_XBUTTONDOWN => {
            let xb = ((mouse_data >> 16) & 0xFFFF) as u16;
            let btn_name = if xb == 1 { "XButton1" } else { "XButton2" };
            if snap.rm.is_enabled() && snap.rm.trigger_button.eq_ignore_ascii_case(btn_name) {
                let _ = rt.action_tx.send(ActionCmd::OpenRadialAt {
                    x: pt.x,
                    y: pt.y,
                    trigger_mouse_vk: mouse_btn_to_vk(btn_name),
                });
                return true;
            }
            if snap.mg.are_gestures_enabled() && snap.mg.trigger_button.eq_ignore_ascii_case(btn_name)
            {
                rt.gesture_down = Some((btn_name.into(), pt.x, pt.y, Instant::now()));
                rt.gesture_wheel_used = false;
                rt.rocker_used = false;
                return true;
            }
            false
        }
        WM_XBUTTONUP => {
            let xb = ((mouse_data >> 16) & 0xFFFF) as u16;
            let btn_name = if xb == 1 { "XButton1" } else { "XButton2" };
            finish_gesture_if_btn(rt, btn_name, pt, &snap)
        }
        0x0202 => {
            // WM_LBUTTONUP
            rt.lmb_phys_down = false;
            false
        }
        _ => false,
    }
}

fn finish_gesture_if_btn(
    rt: &mut HookRuntime,
    btn_name: &str,
    pt: POINT,
    snap: &EngineSnapshot,
) -> bool {
    let Some((held_btn, sx, sy, started)) = rt.gesture_down.clone() else {
        return false;
    };
    if held_btn != btn_name {
        return false;
    }
    rt.gesture_down = None;
    if rt.gesture_wheel_used || rt.rocker_used {
        rt.gesture_wheel_used = false;
        rt.rocker_used = false;
        return true;
    }
    let dx = (pt.x - sx) as f32;
    let dy = (pt.y - sy) as f32;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < snap.mg.stroke_threshold.max(10) as f32 {
        let _ = rt
            .action_tx
            .send(ActionCmd::ReplayMouseClick(btn_name.to_string()));
        return true;
    }
    if started.elapsed() <= Duration::from_millis(snap.mg.gesture_timeout.max(200).min(3500) as u64) {
        let oct = classify_stroke_octant(dx, dy);
        let act = gesture_action_for_octant(&snap.mg, oct);
        if !act.trim().is_empty() && !act.eq_ignore_ascii_case("None") {
            let _ = rt.action_tx.send(ActionCmd::SystemAction {
                action_id: act,
                source: format!("Gesture ({oct})"),
            });
        }
    }
    true
}

unsafe extern "system" fn low_level_kb_proc(
    n_code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let hhook = HHOOK(ACTIVE_KB_HHOOK.load(Ordering::Relaxed) as isize as *mut _);
    if n_code < 0 {
        return CallNextHookEx(hhook, n_code, wparam, lparam);
    }

    let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    if kb.dwExtraInfo == AHK_INJECTED_TAG || (kb.flags.0 & LLKHF_INJECTED.0) != 0 {
        return CallNextHookEx(hhook, n_code, wparam, lparam);
    }

    let msg = wparam.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = kb.vkCode as u16;
    let scan = kb.scanCode;

    let swallow = {
        let mut guard = HOOK_STATE.lock();
        if let Some(rt) = guard.as_mut() {
            handle_kb_event(rt, vk, scan, is_down, is_up)
        } else {
            false
        }
    };

    if swallow {
        LRESULT(1)
    } else {
        CallNextHookEx(hhook, n_code, wparam, lparam)
    }
}

fn handle_kb_event(rt: &mut HookRuntime, vk: u16, scan: u32, is_down: bool, is_up: bool) -> bool {
    let (ctrl, alt, shift, win) = current_modifiers();

    // 1. Live Hotkey Capture mode
    if rt.key_capture_active.load(Ordering::Relaxed) {
        if is_down && !is_modifier_vk(vk) {
            let spec = HotkeySpec { ctrl, alt, shift, win, caps: false, vk };
            rt.key_capture_active.store(false, Ordering::Relaxed);
            let _ = rt.event_tx.send(EngineEvent::CapturedHotkey(spec.to_human()));
            return true;
        }
        return false;
    }

    // 2. Macro Recording mode
    if rt.macro_recording.load(Ordering::Relaxed) {
        let kname = name_from_vk(vk);
        if is_down && !rt.macro_down_keys.contains(&vk) {
            rt.macro_down_keys.insert(vk);
            let now = Instant::now();
            let delay = if rt.macro_fixed_delay.load(Ordering::Relaxed) {
                50
            } else if let Some(prev) = rt.last_macro_time {
                now.duration_since(prev).as_millis().clamp(10, 5000) as u32
            } else {
                50
            };
            rt.last_macro_time = Some(now);
            let _ = rt.event_tx.send(EngineEvent::MacroStepRecorded(MacroStep::new("Down", kname, delay)));
        } else if is_up && rt.macro_down_keys.remove(&vk) {
            let now = Instant::now();
            let delay = if rt.macro_fixed_delay.load(Ordering::Relaxed) {
                50
            } else if let Some(prev) = rt.last_macro_time {
                now.duration_since(prev).as_millis().clamp(10, 5000) as u32
            } else {
                50
            };
            rt.last_macro_time = Some(now);
            let _ = rt.event_tx.send(EngineEvent::MacroStepRecorded(MacroStep::new("Up", kname, delay)));
        }
        return false;
    }

    // 3. Master enabled gate
    if !rt.enabled.load(Ordering::Relaxed) {
        return false;
    }

    if is_up {
        if let Some(mod_vk) = rt.held_remaps.remove(&vk) {
            send_vk_up(mod_vk);
            return true;
        }
        if let Some(mid) = rt.held_macro_keys.remove(&vk) {
            let _ = rt.action_tx.send(ActionCmd::StopMacroLoop { id: mid });
            return true;
        }
    }

    // 4. Emergency ESC stop (Auto Clicker, Macro loops, Sleep Timer)
    if is_down && vk == 0x1B {
        let mut stopped = false;
        if rt.auto_clicker_running.swap(false, Ordering::Relaxed) {
            let _ = rt.event_tx.send(EngineEvent::AutoClickerState(false));
            stopped = true;
        }
        if rt.macro_loops_active.load(Ordering::Relaxed) {
            let _ = rt.action_tx.send(ActionCmd::StopAllMacroLoops);
            stopped = true;
        }
        if is_sleep_timer_active() {
            cancel_sleep_timer(&rt.event_tx);
            stopped = true;
        }
        if stopped {
            play_beep_async(500, 70);
            return true;
        }
    }

    let snap = rt.snapshot.read().clone();

    // 5. Auto Clicker toggle hotkey
    if is_down && snap.ac_enabled {
        if let Some(hk) = snap.ac_hotkey {
            if hk.vk == vk && hk.matches_modifiers(ctrl, alt, shift, win) {
                let next = !rt.auto_clicker_running.load(Ordering::Relaxed);
                rt.auto_clicker_running.store(next, Ordering::Relaxed);
                play_beep_async(if next { 1100 } else { 550 }, 60);
                let _ = rt.event_tx.send(EngineEvent::AutoClickerState(next));
                return true;
            }
        }
    }

    // 6. Macro triggers
    if is_down {
        for m in &snap.macros {
            if m.spec.vk == vk && m.spec.matches_modifiers(ctrl, alt, shift, win) {
                match m.playback_mode.as_str() {
                    "RepeatWhileHolding" => {
                        if !rt.held_macro_keys.contains_key(&vk) {
                            rt.held_macro_keys.insert(vk, m.id.clone());
                            let _ = rt.action_tx.send(ActionCmd::StartMacroLoop {
                                id: m.id.clone(),
                                steps: m.steps.clone(),
                                interval_ms: m.repeat_interval_ms,
                            });
                        }
                    }
                    "Toggle" => {
                        let _ = rt.action_tx.send(ActionCmd::ToggleMacroLoop {
                            id: m.id.clone(),
                            steps: m.steps.clone(),
                            interval_ms: m.repeat_interval_ms,
                        });
                    }
                    _ => {
                        let _ = rt.action_tx.send(ActionCmd::PlayMacroOnce { steps: m.steps.clone() });
                    }
                }
                return true;
            }
        }
    }

    // 7. System Tools / Radial Menu / Screen Scanner hotkeys
    if is_down {
        for sh in &snap.system_hotkeys {
            if sh.spec.vk == vk && sh.spec.matches_modifiers(ctrl, alt, shift, win) {
                let _ = rt.action_tx.send(ActionCmd::SystemHotkey(sh.action.clone()));
                return true;
            }
        }
    }

    // 8. App Launcher & Folder Creator hotkeys
    if is_down {
        for al in &snap.app_hotkeys {
            if al.spec.vk == vk && al.spec.matches_modifiers(ctrl, alt, shift, win) {
                let _ = rt.action_tx.send(ActionCmd::LaunchApp {
                    erase_chars: 0,
                    trigger: al.trigger.clone(),
                    target: al.target.clone(),
                });
                return true;
            }
        }
        for fc in &snap.folder_hotkeys {
            if fc.spec.vk == vk && fc.spec.matches_modifiers(ctrl, alt, shift, win) {
                let _ = rt.action_tx.send(ActionCmd::RunFolderCreator {
                    erase_chars: 0,
                    item: fc.item.clone(),
                    project_name: None,
                });
                return true;
            }
        }
    }

    // 9. Key Remapper (only outside our own window)
    if is_down && get_foreground_pid() != rt.own_pid {
        for rm in &snap.remaps {
            if rm.spec.vk == vk {
                let mods_ok = if rm.target_mod_vk.is_some() {
                    true
                } else {
                    rm.spec.matches_modifiers(ctrl, alt, shift, win)
                };
                if !mods_ok {
                    continue;
                }
                if rm.is_mute {
                    let _ = rt.action_tx.send(ActionCmd::ToggleMute);
                    return true;
                }
                if let Some(mod_vk) = rm.target_mod_vk {
                    if !rt.held_remaps.contains_key(&vk) {
                        rt.held_remaps.insert(vk, mod_vk);
                        send_vk_down(mod_vk);
                    }
                    return true;
                }
                let _ = rt.action_tx.send(ActionCmd::SendKeyOrCombo {
                    target_raw: rm.target_raw.clone(),
                    target_spec: rm.target_spec,
                });
                return true;
            }
        }
    }

    // 10. Hotstring Ring Buffer
    if is_down {
        if vk == 0x08 {
            rt.ring.pop_back();
            return false;
        }
        if ctrl || alt || win || matches!(vk, 0x0D | 0x09 | 0x1B | 0x21..=0x28) {
            rt.ring.clear();
            return false;
        }
        if !is_modifier_vk(vk) && !snap.hotstrings.is_empty() {
            let text = vk_to_unicode_str(vk, scan, shift);
            if !text.is_empty() {
                for ch in text.chars() {
                    if !ch.is_control() {
                        if rt.ring.len() >= 64 {
                            rt.ring.pop_front();
                        }
                        rt.ring.push_back(ch);
                    }
                }
                let tail: String = rt.ring.iter().collect();
                for hs in &snap.hotstrings {
                    if tail.ends_with(&hs.trigger) {
                        let erase_chars = hs.chars_len.saturating_sub(1);
                        rt.ring.clear();
                        match &hs.action {
                            HotstringAction::ExpandText { trigger, output } => {
                                let _ = rt.action_tx.send(ActionCmd::SendExpansion {
                                    erase_chars,
                                    trigger: trigger.clone(),
                                    output: output.clone(),
                                });
                            }
                            HotstringAction::LaunchApp { trigger, target } => {
                                let _ = rt.action_tx.send(ActionCmd::LaunchApp {
                                    erase_chars,
                                    trigger: trigger.clone(),
                                    target: target.clone(),
                                });
                            }
                            HotstringAction::CreateFolders { item } => {
                                let _ = rt.action_tx.send(ActionCmd::RunFolderCreator {
                                    erase_chars,
                                    item: item.clone(),
                                    project_name: None,
                                });
                            }
                        }
                        return true;
                    }
                }
            }
        }
    }

    false
}
