pub mod folder_creator;
pub mod gestures_corners;
pub mod icons;
pub mod keys;
pub mod mouse_studio;
pub mod radial_menu;
pub mod screen_scanner;
pub mod sender;
pub mod system_tools;
pub mod tray_osd;
pub mod window_monitor;

use crate::config::{
    value_to_bool, AppConfig, FolderCreatorItem, MacroStep, MouseGesturesConfig,
    MouseRecordedEvent, MouseScriptItem, RadialMenuConfig,
};
use crate::engine::folder_creator::{
    execute_folder_creation_with_base, get_active_explorer_path, needs_name_prompt,
};
use crate::engine::gestures_corners::{
    classify_stroke_octant, gesture_action_for_octant, preview_corner_zones,
    spawn_hot_corners_thread, HotCornerState,
};
use crate::engine::keys::{
    is_modifier_vk, is_shortcut_trigger, mouse_button_from_name, name_from_vk, parse_hotkey,
    parse_remap_modifier_target, HotkeySpec,
};
use crate::engine::mouse_studio::{
    is_mouse_countdown_active, is_mouse_playing, is_mouse_recording, is_mouse_recording_hook,
    play_mouse_script_item, record_hook_key_event, record_hook_mouse_event,
    set_ui_context as set_mouse_studio_ui_ctx, stop_all_mouse_studio, toggle_recording,
};
use crate::engine::radial_menu::{
    handle_radial_kb_intercept, handle_radial_mouse_intercept, show_radial_menu, RadialThemeColors,
};
use crate::engine::screen_scanner::ScreenScannerController;
use crate::engine::sender::{
    launch_target, play_beep_async, send_backspaces, send_hotkey_combo, send_mask_key,
    send_mouse_action, send_unicode_text, send_vk_down, send_vk_tap, send_vk_up,
    toggle_master_mute, MouseClickAction, TimePeriodGuard, AHK_INJECTED_TAG,
};
use crate::engine::system_tools::{
    adjust_active_app_volume, adjust_window_transparency, cancel_sleep_timer, center_active_window,
    execute_system_action, handle_color_picker_kb_intercept, handle_color_picker_mouse_intercept,
    hide_active_window, is_sleep_timer_active, select_screen_region_blocking,
    start_color_picker_for, start_screen_ocr, switch_virtual_desktop, toggle_active_app_mute,
    toggle_always_on_top, toggle_borderless_fullscreen, toggle_ghost_mode, toggle_window_shade,
    transform_selected_text, trigger_sleep_or_hibernate, update_last_external_hwnd,
    ColorPickerTarget, SystemActionContext,
};
use crate::engine::tray_osd::{append_debug_log, is_elevated, spawn_tray_and_osd, OsdRequest, TrayOsdHandle};
use crate::engine::window_monitor::{
    spawn_window_monitor, stop_window_monitor, MonitorSharedState, ProfileMatchRule,
};
use crate::theme::NeuTheme;
use crossbeam_channel::{unbounded, Receiver, Sender};
use parking_lot::{Mutex, RwLock};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, GetKeyState, ToUnicodeEx, VK_CAPITAL, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetAncestor, GetClassNameW, GetForegroundWindow,
    GetMessageW, GetWindowThreadProcessId, PeekMessageW, PostThreadMessageW, SetForegroundWindow,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WindowFromPoint, GA_ROOT, HHOOK,
    KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    WM_XBUTTONDOWN, WM_XBUTTONUP,
};

const WM_REINSTALL_HOOKS: u32 = WM_APP + 55;

#[derive(Debug, Clone)]
pub enum EngineEvent {
    StatusToast(String),
    CapturedHotkey(String),
    KeyCaptureCancelled,
    MacroStepRecorded(MacroStep),
    AutoClickerState(bool),
    MacroLoopState { id: String, running: bool },
    MousePathUpdated(Vec<MouseRecordedEvent>),
    MouseStudioState {
        recording: bool,
        playing: bool,
        active_script_id: Option<String>,
    },
    ProfileSwitchRequested {
        profile_name: String,
        trigger_exe: String,
    },
    FolderNamePrompt {
        item: FolderCreatorItem,
        base_dir: Option<PathBuf>,
        was_hidden: bool,
    },
    ColorPicked {
        hex: String,
        formatted: String,
        x: i32,
        y: i32,
        target: ColorPickerTarget,
    },
    ColorFormatChanged(String),
    RegionSelected {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        for_snip: bool,
    },
    SleepTimerState {
        active: bool,
        seconds_left: u32,
        mode: String,
    },
    ScreenScannerState {
        active_ids: Vec<String>,
    },
    TrayToggleWindow,
    TrayToggleEngine,
    TrayToggleLock,
    TrayExit,
}

#[derive(Debug, Clone)]
enum HotstringAction {
    ExpandText { trigger: String, output: String },
    LaunchApp { #[allow(dead_code)] trigger: String, name: String, target: String },
    CreateFolders { item: FolderCreatorItem },
}

#[derive(Debug, Clone)]
struct CompiledHotstring {
    trigger_lower: String,
    chars_len: usize,
    action: HotstringAction,
}

#[derive(Debug, Clone)]
struct CompiledRemap {
    spec: HotkeySpec,
    target_raw: String,
    target_mod_vk: Option<u16>,
    target_mouse_btn: Option<&'static str>,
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
    #[allow(dead_code)]
    trigger: String,
    name: String,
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
    ScannerMasterToggle,
    ScannerToggleItem(String),
    MouseScriptToggle(MouseScriptItem),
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
    has_caps_combos: bool,
    block_system_keys: bool,
    ac_enabled: bool,
    ac_config: crate::config::AutoClickerConfig,
    ac_hotkey: Option<HotkeySpec>,
    ac_button: String,
    ac_double: bool,
    ac_cps: u8,
    ac_limit: u32,
    wm_transparency_wheel: bool,
    wm_ghost_on_wheel: bool,
    wm_app_volume_wheel: bool,
    wm_taskbar_scroll: bool,
    mg: MouseGesturesConfig,
    rm: RadialMenuConfig,
    osd_bg: [u8; 3],
    osd_accent: [u8; 3],
    osd_text: [u8; 3],
    osd_radius: f32,
    osd_mode: String,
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
            has_caps_combos: false,
            block_system_keys: false,
            ac_enabled: true,
            ac_config: crate::config::AutoClickerConfig::default(),
            ac_hotkey: parse_hotkey("F8"),
            ac_button: "Left".to_string(),
            ac_double: false,
            ac_cps: 20,
            ac_limit: 0,
            wm_transparency_wheel: true,
            wm_ghost_on_wheel: false,
            wm_app_volume_wheel: true,
            wm_taskbar_scroll: true,
            mg: MouseGesturesConfig::default(),
            rm: RadialMenuConfig::default(),
            osd_bg: [0xE8, 0xDF, 0xD5],
            osd_accent: [0xD9, 0x77, 0x06],
            osd_text: [0x1E, 0x29, 0x3B],
            osd_radius: 5.0,
            osd_mode: "both".to_string(),
        }
    }
}

enum ActionCmd {
    SendMaskKey,
    SendExpansion {
        erase_chars: usize,
        trigger: String,
        output: String,
    },
    LaunchApp {
        erase_chars: usize,
        label: String,
        target: String,
    },
    RunFolderCreator {
        erase_chars: usize,
        item: FolderCreatorItem,
        project_name: Option<String>,
        captured_base: Option<PathBuf>,
    },
    SendKeyOrCombo {
        target_raw: String,
        target_spec: Option<HotkeySpec>,
        target_mouse_btn: Option<&'static str>,
    },
    ToggleMute,
    SystemHotkey(SystemHotkeyAction),
    SystemAction {
        action_id: String,
        source: String,
        activate_at: Option<(i32, i32)>,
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
    ToggleMouseRecorder,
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
    LogDebug(String),
}

enum PendingKeySend {
    None,
    Tap(u16),
    Down(u16),
    Up(u16),
}

fn wake_ui(ui_ctx: &RwLock<Option<egui::Context>>) {
    if let Some(ctx) = ui_ctx.read().as_ref() {
        ctx.request_repaint();
    }
}

struct HookRuntime {
    snapshot: Arc<RwLock<Arc<EngineSnapshot>>>,
    enabled: Arc<AtomicBool>,
    auto_clicker_running: Arc<AtomicBool>,
    key_capture_active: Arc<AtomicBool>,
    mouse_capture_allowed: Arc<AtomicBool>,
    capture_allow_rbutton: Arc<AtomicBool>,
    macro_recording: Arc<AtomicBool>,
    macro_fixed_delay: Arc<AtomicBool>,
    ui_ctx: Arc<RwLock<Option<egui::Context>>>,
    own_pid: u32,
    action_tx: Sender<ActionCmd>,
    event_tx: Sender<EngineEvent>,
    ring: VecDeque<char>,
    last_ring_hwnd: isize,
    phys_mods: HashSet<u16>,
    held_remaps: HashMap<u16, u16>,
    held_key_remaps: HashMap<u16, u16>,
    swallowed_downs: HashSet<u16>,
    held_macro_keys: HashMap<u16, String>,
    macro_down_times: HashMap<u16, Instant>,
    last_macro_time: Option<Instant>,
    macro_loops_active: Arc<AtomicBool>,
    macro_once_active: Arc<AtomicBool>,
    caps_phys_down: bool,
    caps_combo_used: bool,
    pending_capture_mod: Option<u16>,
    capture_swallow_mouse_up: Option<&'static str>,
    // Mouse gesture / radial / rocker swallow state
    gesture_down: Option<(String, i32, i32, Instant)>,
    gesture_wheel_used: bool,
    rocker_used: bool,
    rocker_swallow_lmb: bool,
    rocker_swallow_rmb: bool,
    radial_swallow_btn: Option<String>,
    lmb_phys_down: bool,
    rmb_phys_down: bool,
}

impl HookRuntime {
    fn current_modifiers(&self) -> (bool, bool, bool, bool, bool) {
        let ctrl = self.phys_mods.contains(&0xA2)
            || self.phys_mods.contains(&0xA3)
            || self.phys_mods.contains(&0x11)
            || vk_is_down(0xA2)
            || vk_is_down(0xA3)
            || vk_is_down(0x11);
        let alt = self.phys_mods.contains(&0xA4)
            || self.phys_mods.contains(&0xA5)
            || self.phys_mods.contains(&0x12)
            || vk_is_down(0xA4)
            || vk_is_down(0xA5)
            || vk_is_down(0x12);
        let shift = self.phys_mods.contains(&0xA0)
            || self.phys_mods.contains(&0xA1)
            || self.phys_mods.contains(&0x10)
            || vk_is_down(0xA0)
            || vk_is_down(0xA1)
            || vk_is_down(0x10);
        let win = self.phys_mods.contains(&0x5B)
            || self.phys_mods.contains(&0x5C)
            || vk_is_down(0x5B)
            || vk_is_down(0x5C);
        (ctrl, alt, shift, win, self.caps_phys_down)
    }
}

static HOOK_STATE: Mutex<Option<HookRuntime>> = Mutex::new(None);
static ACTIVE_KB_HHOOK: AtomicIsize = AtomicIsize::new(0);
static ACTIVE_MOUSE_HHOOK: AtomicIsize = AtomicIsize::new(0);
static KB_HOOK_EVENTS: AtomicU64 = AtomicU64::new(0);
static FIRST_KB_LOGGED: AtomicBool = AtomicBool::new(false);

pub struct AutomationEngine {
    snapshot: Arc<RwLock<Arc<EngineSnapshot>>>,
    action_ctx: Arc<RwLock<SystemActionContext>>,
    monitor_state: Arc<MonitorSharedState>,
    hot_corner_state: Arc<HotCornerState>,
    scanner: ScreenScannerController,
    enabled: Arc<AtomicBool>,
    auto_clicker_running: Arc<AtomicBool>,
    key_capture_active: Arc<AtomicBool>,
    mouse_capture_allowed: Arc<AtomicBool>,
    capture_allow_rbutton: Arc<AtomicBool>,
    macro_recording: Arc<AtomicBool>,
    macro_fixed_delay: Arc<AtomicBool>,
    ui_ctx: Arc<RwLock<Option<egui::Context>>>,
    debug_log_path: Arc<RwLock<Option<PathBuf>>>,
    #[allow(dead_code)]
    macro_once_active: Arc<AtomicBool>,
    macro_once_stop: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    hook_thread_id: Arc<AtomicU32>,
    action_tx: Sender<ActionCmd>,
    event_rx: Receiver<EngineEvent>,
    event_tx: Sender<EngineEvent>,
    tray: TrayOsdHandle,
}

impl AutomationEngine {
    pub fn start(config: &AppConfig, theme: &NeuTheme, log_path: Option<PathBuf>) -> Self {
        let (event_tx, event_rx) = unbounded::<EngineEvent>();
        let (action_tx, action_rx) = unbounded::<ActionCmd>();

        let own_pid = std::process::id();
        let enabled = Arc::new(AtomicBool::new(config.is_enabled()));
        let auto_clicker_running = Arc::new(AtomicBool::new(false));
        let key_capture_active = Arc::new(AtomicBool::new(false));
        let mouse_capture_allowed = Arc::new(AtomicBool::new(false));
        let capture_allow_rbutton = Arc::new(AtomicBool::new(false));
        let macro_recording = Arc::new(AtomicBool::new(false));
        let ui_ctx = Arc::new(RwLock::new(None));
        let debug_log_path: Arc<RwLock<Option<PathBuf>>> = Arc::new(RwLock::new(log_path));
        let macro_fixed_delay = Arc::new(AtomicBool::new(
            config.macro_recorder.uses_standard_delays(),
        ));
        let macro_loops_active = Arc::new(AtomicBool::new(false));
        let macro_once_active = Arc::new(AtomicBool::new(false));
        let macro_once_stop = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));
        let hook_thread_id = Arc::new(AtomicU32::new(0));

        let snapshot = Arc::new(RwLock::new(Arc::new(compile_snapshot(config, theme))));
        let action_ctx = Arc::new(RwLock::new(build_action_ctx(
            config,
            theme,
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
            ui_ctx: RwLock::new(None),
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

        spawn_action_executor(
            action_rx,
            event_tx.clone(),
            macro_loops_active.clone(),
            macro_once_active.clone(),
            macro_once_stop.clone(),
            shutdown.clone(),
            snapshot.clone(),
            action_ctx.clone(),
            scanner.shared_active_ids(),
            debug_log_path.clone(),
        );

        spawn_auto_clicker(
            snapshot.clone(),
            auto_clicker_running.clone(),
            shutdown.clone(),
            event_tx.clone(),
        );

        let _ = spawn_window_monitor(monitor_state.clone(), event_tx.clone());
        spawn_hot_corners_thread(hot_corner_state.clone());

        let tray = spawn_tray_and_osd(
            event_tx.clone(),
            config.is_enabled(),
            config.is_profile_locked(),
        );

        *HOOK_STATE.lock() = Some(HookRuntime {
            snapshot: snapshot.clone(),
            enabled: enabled.clone(),
            auto_clicker_running: auto_clicker_running.clone(),
            key_capture_active: key_capture_active.clone(),
            mouse_capture_allowed: mouse_capture_allowed.clone(),
            capture_allow_rbutton: capture_allow_rbutton.clone(),
            macro_recording: macro_recording.clone(),
            macro_fixed_delay: macro_fixed_delay.clone(),
            ui_ctx: ui_ctx.clone(),
            own_pid,
            action_tx: action_tx.clone(),
            event_tx: event_tx.clone(),
            ring: VecDeque::with_capacity(128),
            last_ring_hwnd: 0,
            phys_mods: HashSet::new(),
            held_remaps: HashMap::new(),
            held_key_remaps: HashMap::new(),
            swallowed_downs: HashSet::new(),
            held_macro_keys: HashMap::new(),
            macro_down_times: HashMap::new(),
            last_macro_time: None,
            macro_loops_active: macro_loops_active.clone(),
            macro_once_active: macro_once_active.clone(),
            caps_phys_down: false,
            caps_combo_used: false,
            pending_capture_mod: None,
            capture_swallow_mouse_up: None,
            gesture_down: None,
            gesture_wheel_used: false,
            rocker_used: false,
            rocker_swallow_lmb: false,
            rocker_swallow_rmb: false,
            radial_swallow_btn: None,
            lmb_phys_down: false,
            rmb_phys_down: false,
        });

        let tid_out = hook_thread_id.clone();
        let hook_ev_tx = event_tx.clone();
        let hook_log_path = debug_log_path.clone();
        let _ = std::thread::Builder::new()
            .name("ahk-ll-hooks".into())
            .spawn(move || unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                let tid = windows::Win32::System::Threading::GetCurrentThreadId();
                tid_out.store(tid, Ordering::Relaxed);
                // Force-create Win32 message queue before installing LL hooks
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);

                let install_both = |ev_tx: &Sender<EngineEvent>,
                                    lp_rw: &RwLock<Option<PathBuf>>,
                                    reason: &str|
                 -> (Option<HHOOK>, Option<HHOOK>) {
                    let hmod: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
                    let kb_res =
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_kb_proc), hmod, 0);
                    let ms_res =
                        SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), hmod, 0);
                    let kb_h = match kb_res {
                        Ok(h) => {
                            ACTIVE_KB_HHOOK.store(h.0 as isize, Ordering::Relaxed);
                            Some(h)
                        }
                        Err(e) => {
                            let m = format!("Keyboard hook install failed: {e}");
                            if let Some(lp) = lp_rw.read().as_ref() {
                                append_debug_log(lp, &format!("[ERROR] {m}"));
                            }
                            let _ = ev_tx.send(EngineEvent::StatusToast(m));
                            None
                        }
                    };
                    let ms_h = match ms_res {
                        Ok(h) => {
                            ACTIVE_MOUSE_HHOOK.store(h.0 as isize, Ordering::Relaxed);
                            Some(h)
                        }
                        Err(e) => {
                            let m = format!("Mouse hook install failed: {e}");
                            if let Some(lp) = lp_rw.read().as_ref() {
                                append_debug_log(lp, &format!("[ERROR] {m}"));
                            }
                            let _ = ev_tx.send(EngineEvent::StatusToast(m));
                            None
                        }
                    };
                    if let Some(lp) = lp_rw.read().as_ref() {
                        append_debug_log(
                            lp,
                            &format!(
                                "[INFO] {reason}: kb=0x{:X}, ms=0x{:X}, elevated={}",
                                kb_h.map(|h| h.0 as usize).unwrap_or(0),
                                ms_h.map(|h| h.0 as usize).unwrap_or(0),
                                is_elevated()
                            ),
                        );
                    }
                    (kb_h, ms_h)
                };

                let (mut kb_hook, mut ms_hook) =
                    install_both(&hook_ev_tx, &hook_log_path, "Hooks installed");

                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_REINSTALL_HOOKS {
                        if let Some(h) = kb_hook.take() {
                            let _ = UnhookWindowsHookEx(h);
                        }
                        if let Some(h) = ms_hook.take() {
                            let _ = UnhookWindowsHookEx(h);
                        }
                        ACTIVE_KB_HHOOK.store(0, Ordering::Relaxed);
                        ACTIVE_MOUSE_HHOOK.store(0, Ordering::Relaxed);
                        let (new_kb, new_ms) =
                            install_both(&hook_ev_tx, &hook_log_path, "Reinstalled LL hooks");
                        kb_hook = new_kb;
                        ms_hook = new_ms;
                        continue;
                    }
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
            mouse_capture_allowed,
            capture_allow_rbutton,
            macro_recording,
            macro_fixed_delay,
            ui_ctx,
            debug_log_path,
            macro_once_active,
            macro_once_stop,
            shutdown,
            hook_thread_id,
            action_tx,
            event_rx,
            event_tx,
            tray,
        }
    }

    pub fn are_hooks_installed(&self) -> (bool, bool) {
        (
            ACTIVE_KB_HHOOK.load(Ordering::Relaxed) != 0,
            ACTIVE_MOUSE_HHOOK.load(Ordering::Relaxed) != 0,
        )
    }

    pub fn kb_hook_event_count(&self) -> u64 {
        KB_HOOK_EVENTS.load(Ordering::Relaxed)
    }

    pub fn reinstall_hooks(&self) {
        let tid = self.hook_thread_id.load(Ordering::Relaxed);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_REINSTALL_HOOKS, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn set_ui_context(&self, ctx: egui::Context) {
        *self.ui_ctx.write() = Some(ctx.clone());
        *self.monitor_state.ui_ctx.write() = Some(ctx.clone());
        set_mouse_studio_ui_ctx(ctx.clone());
        self.tray.set_ui_context(ctx);
    }

    pub fn set_debug_log_path(&self, path: PathBuf) {
        *self.debug_log_path.write() = Some(path.clone());
        self.tray.set_debug_log_path(path);
    }

    pub fn update_from_config(&self, config: &AppConfig, theme: &NeuTheme) {
        let new_snap = Arc::new(compile_snapshot(config, theme));
        let ac_on = new_snap.ac_enabled;
        *self.snapshot.write() = new_snap;
        *self.action_ctx.write() =
            build_action_ctx(config, theme, std::process::id(), self.event_tx.clone());
        *self.hot_corner_state.config.write() = config.mouse_gestures.clone();
        self.scanner.update_section(config.screen_scanner.clone());
        self.macro_fixed_delay
            .store(config.macro_recorder.uses_standard_delays(), Ordering::Relaxed);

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

        // Stop active macro loops & release any stuck remapped modifiers whenever config changes
        let _ = self.action_tx.send(ActionCmd::StopAllMacroLoops);
        release_all_held_remaps();

        if !en || !ac_on {
            self.stop_auto_clicker();
        }
        if !en {
            self.scanner.stop_all();
            stop_all_mouse_studio(Some(&self.event_tx));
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
        if self.macro_recording.swap(false, Ordering::Relaxed) {
            play_beep_async(700, 55);
        }
        if let Some(mut guard) = HOOK_STATE.try_lock() {
            if let Some(rt) = guard.as_mut() {
                rt.pending_capture_mod = None;
            }
        }
        self.mouse_capture_allowed.store(true, Ordering::Relaxed);
        self.capture_allow_rbutton.store(false, Ordering::Relaxed);
        self.key_capture_active.store(true, Ordering::Relaxed);
    }

    pub fn start_key_or_mouse_capture(&self) {
        if self.macro_recording.swap(false, Ordering::Relaxed) {
            play_beep_async(700, 55);
        }
        if let Some(mut guard) = HOOK_STATE.try_lock() {
            if let Some(rt) = guard.as_mut() {
                rt.pending_capture_mod = None;
            }
        }
        self.mouse_capture_allowed.store(true, Ordering::Relaxed);
        self.capture_allow_rbutton.store(true, Ordering::Relaxed);
        self.key_capture_active.store(true, Ordering::Relaxed);
    }

    pub fn cancel_key_capture(&self) {
        self.key_capture_active.store(false, Ordering::Relaxed);
        self.mouse_capture_allowed.store(false, Ordering::Relaxed);
        self.capture_allow_rbutton.store(false, Ordering::Relaxed);
        if let Some(mut guard) = HOOK_STATE.try_lock() {
            if let Some(rt) = guard.as_mut() {
                rt.pending_capture_mod = None;
            }
        }
    }

    pub fn set_macro_recording(&self, active: bool, fixed_delay: bool) {
        self.macro_fixed_delay.store(fixed_delay, Ordering::Relaxed);
        if active {
            self.key_capture_active.store(false, Ordering::Relaxed);
            self.mouse_capture_allowed.store(false, Ordering::Relaxed);
            self.capture_allow_rbutton.store(false, Ordering::Relaxed);
        }
        if let Some(mut guard) = HOOK_STATE.try_lock() {
            if let Some(rt) = guard.as_mut() {
                rt.pending_capture_mod = None;
                rt.macro_down_times.clear();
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
        let cur = self.auto_clicker_running.load(Ordering::Relaxed);
        if !cur {
            if !self.enabled.load(Ordering::Relaxed) || !self.snapshot.read().ac_enabled {
                let _ = self.event_tx.send(EngineEvent::StatusToast(
                    "Enable AutoHotKeyboard & Auto Clicker first".into(),
                ));
                return;
            }
        }
        let next = !cur;
        self.auto_clicker_running.store(next, Ordering::Relaxed);
        play_beep_async(if next { 1100 } else { 550 }, 60);
        let _ = self.event_tx.send(EngineEvent::AutoClickerState(next));
    }

    pub fn stop_auto_clicker(&self) {
        if self.auto_clicker_running.swap(false, Ordering::Relaxed) {
            let _ = self.event_tx.send(EngineEvent::AutoClickerState(false));
        }
    }

    pub fn toggle_mouse_record(&self) {
        let snap = Arc::clone(&self.snapshot.read());
        toggle_recording(&snap.ac_config, snap.osd_accent, self.event_tx.clone());
    }

    pub fn play_recorded_mouse_path(&self, events: Vec<MouseRecordedEvent>, cfg: &crate::config::AutoClickerConfig) {
        let accent = self.snapshot.read().osd_accent;
        mouse_studio::play_mouse_events(
            mouse_studio::PlaybackParams {
                events,
                speed: cfg.playback_speed,
                origin_mode: cfg.origin_mode.clone(),
                repeat_count: cfg.playback_repeat_count,
                infinite: cfg.is_infinite(),
                clicks_only: cfg.is_clicks_only(),
                humanize: cfg.is_humanize(),
                emergency_stop: cfg.is_emergency_stop(),
                countdown: cfg.countdown,
                script_id: None,
                accent_rgb: accent,
            },
            self.event_tx.clone(),
        );
    }

    pub fn play_mouse_script(&self, item: &MouseScriptItem) {
        let accent = self.snapshot.read().osd_accent;
        play_mouse_script_item(item, accent, self.event_tx.clone());
    }

    pub fn stop_mouse_studio(&self) {
        stop_all_mouse_studio(Some(&self.event_tx));
    }

    pub fn test_play_macro(&self, steps: Vec<MacroStep>) {
        if !steps.is_empty() {
            let _ = self.action_tx.send(ActionCmd::PlayMacroOnce { steps });
        }
    }

    pub fn test_launch_target(&self, target: String) {
        let _ = self.action_tx.send(ActionCmd::LaunchApp {
            erase_chars: 0,
            label: target.clone(),
            target,
        });
    }

    pub fn run_folder_creator(
        &self,
        item: FolderCreatorItem,
        project_name: Option<String>,
        captured_base: Option<PathBuf>,
    ) {
        let _ = self.action_tx.send(ActionCmd::RunFolderCreator {
            erase_chars: 0,
            item,
            project_name,
            captured_base,
        });
    }

    pub fn trigger_color_picker(&self) {
        self.trigger_color_picker_for(ColorPickerTarget::SystemTools);
    }

    pub fn trigger_color_picker_for(&self, target: ColorPickerTarget) {
        let fmt = self.action_ctx.read().color_format.clone();
        start_color_picker_for(fmt, target, self.event_tx.clone());
    }

    pub fn trigger_screen_ocr(&self) {
        start_screen_ocr(self.event_tx.clone());
    }

    pub fn select_region_async(&self, for_snip: bool) {
        let tx = self.event_tx.clone();
        let _ = std::thread::Builder::new()
            .name("ahk-region-pick".into())
            .spawn(move || {
                if let Some((x1, y1, x2, y2)) = select_screen_region_blocking() {
                    let _ = tx.send(EngineEvent::RegionSelected {
                        x1,
                        y1,
                        x2,
                        y2,
                        for_snip,
                    });
                    if !for_snip {
                        let _ = tx.send(EngineEvent::StatusToast(format!(
                            "Region selected: ({x1},{y1})–({x2},{y2})"
                        )));
                    }
                }
            });
    }

    pub fn preview_hot_corner_zones(&self, corner_size: u8, monitor_mode: &str) {
        let accent = self.snapshot.read().osd_accent;
        preview_corner_zones(corner_size, monitor_mode, accent);
    }

    pub fn cancel_sleep_timer(&self) {
        cancel_sleep_timer(&self.event_tx);
    }

    pub fn trigger_sleep_now_or_timer(&self) {
        let ctx = self.action_ctx.read().clone();
        trigger_sleep_or_hibernate(
            ctx.sleep_hibernate,
            ctx.sleep_timer_min,
            self.event_tx.clone(),
        );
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
        let snap = Arc::clone(&self.snapshot.read());
        self.tray.show_osd(OsdRequest {
            profile_name: profile_name.to_string(),
            icon_path,
            bg_rgb: snap.osd_bg,
            accent_rgb: snap.osd_accent,
            text_rgb: snap.osd_text,
            radius: snap.osd_radius,
            mode: snap.osd_mode.clone(),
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
        self.macro_once_stop.store(true, Ordering::Relaxed);
        release_all_held_remaps();
        stop_all_mouse_studio(None);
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

fn release_all_held_remaps() {
    if let Some(mut guard) = HOOK_STATE.try_lock() {
        if let Some(rt) = guard.as_mut() {
            for (_, mod_vk) in rt.held_remaps.drain() {
                send_vk_up(mod_vk);
            }
            for (_, tgt_vk) in rt.held_key_remaps.drain() {
                send_vk_up(tgt_vk);
            }
        }
    }
}

fn build_action_ctx(
    config: &AppConfig,
    theme: &NeuTheme,
    own_pid: u32,
    event_tx: Sender<EngineEvent>,
) -> SystemActionContext {
    // Active profile items first, then fallback across all profiles (matches legacy MouseGestures.ahk).
    let mut app_launchers: Vec<(String, String, String)> = config
        .app_launcher
        .items
        .iter()
        .map(|i| (i.id.clone(), i.name.clone(), i.target.clone()))
        .collect();
    let mut macros: Vec<(String, String, Vec<MacroStep>)> = config
        .macro_recorder
        .items
        .iter()
        .map(|i| (i.id.clone(), i.name.clone(), i.steps.clone()))
        .collect();
    let mut mouse_scripts: Vec<MouseScriptItem> = config.auto_clicker.items.clone();

    let active = &config.active_profile;
    for (p_key, p_val) in &config.profiles {
        if p_key == active {
            continue;
        }
        if let Some(arr) = p_val
            .get("appLauncher")
            .and_then(|s| s.get("items"))
            .and_then(|v| v.as_array())
        {
            for v in arr {
                if let Ok(i) = serde_json::from_value::<crate::config::AppLauncherItem>(v.clone()) {
                    if !i.id.is_empty() && !app_launchers.iter().any(|(id, _, _)| id == &i.id) {
                        app_launchers.push((i.id, i.name, i.target));
                    }
                }
            }
        }
        if let Some(arr) = p_val
            .get("macroRecorder")
            .and_then(|s| s.get("items"))
            .and_then(|v| v.as_array())
        {
            for v in arr {
                if let Ok(i) = serde_json::from_value::<crate::config::MacroItem>(v.clone()) {
                    if !i.id.is_empty() && !macros.iter().any(|(id, _, _)| id == &i.id) {
                        macros.push((i.id, i.name, i.steps));
                    }
                }
            }
        }
        if let Some(arr) = p_val
            .get("autoClicker")
            .and_then(|s| s.get("items"))
            .and_then(|v| v.as_array())
        {
            for v in arr {
                if let Ok(i) = serde_json::from_value::<MouseScriptItem>(v.clone()) {
                    if !i.id.is_empty() && !mouse_scripts.iter().any(|s| s.id == i.id) {
                        mouse_scripts.push(i);
                    }
                }
            }
        }
    }

    SystemActionContext {
        own_pid,
        event_tx,
        color_format: config.window_manager.color_format.clone(),
        sleep_hibernate: config.window_manager.is_hibernate(),
        sleep_timer_min: config.window_manager.sleep_timer,
        accent_rgb: [theme.accent.r(), theme.accent.g(), theme.accent.b()],
        app_launchers,
        macros,
        mouse_scripts,
    }
}

fn compile_profile_rules(config: &AppConfig) -> Vec<ProfileMatchRule> {
    let mut out = Vec::new();
    for key in config.profiles.keys() {
        let s = config.profile_settings(key);
        let target_exes: Vec<String> = s
            .target_exe
            .split([',', ';', '|'])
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
                    trigger_lower: trig.to_lowercase(),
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
            let target_mouse_btn = if is_mute || target_mod_vk.is_some() {
                None
            } else {
                mouse_button_from_name(tgt)
            };
            let target_spec = if is_mute || target_mod_vk.is_some() || target_mouse_btn.is_some() {
                None
            } else {
                parse_hotkey(tgt)
            };
            remaps.push(CompiledRemap {
                spec,
                target_raw: tgt.to_string(),
                target_mod_vk,
                target_mouse_btn,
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
            let label = if item.name.trim().is_empty() {
                target.to_string()
            } else {
                item.name.trim().to_string()
            };
            if is_shortcut_trigger(trig, &item.trigger_type) {
                if let Some(spec) = parse_hotkey(trig) {
                    app_hotkeys.push(CompiledAppHotkey {
                        spec,
                        trigger: trig.to_string(),
                        name: label,
                        target: target.to_string(),
                    });
                }
            } else {
                hotstrings.push(CompiledHotstring {
                    trigger_lower: trig.to_lowercase(),
                    chars_len: trig.chars().count(),
                    action: HotstringAction::LaunchApp {
                        trigger: trig.to_string(),
                        name: label,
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
                    trigger_lower: trig.to_lowercase(),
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
                    repeat_interval_ms: item.repeat_interval.max(5),
                    steps: item.steps.clone(),
                });
            }
        }
    }

    // Saved Mouse Scripts hotkeys
    if config.auto_clicker.is_enabled() {
        for ms in &config.auto_clicker.items {
            if ms.is_enabled() && !ms.hotkey.trim().is_empty() && !ms.events.is_empty() {
                if let Some(spec) = parse_hotkey(&ms.hotkey) {
                    system_hotkeys.push(CompiledSystemHotkey {
                        spec,
                        action: SystemHotkeyAction::MouseScriptToggle(ms.clone()),
                    });
                }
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
        push_hk(
            value_to_bool(&wm.always_on_top_enabled, true),
            &wm.always_on_top_hotkey,
            SystemHotkeyAction::AlwaysOnTop,
        );
        push_hk(
            value_to_bool(&wm.center_window_enabled, true),
            &wm.center_window_hotkey,
            SystemHotkeyAction::CenterWindow,
        );
        push_hk(
            value_to_bool(&wm.hide_window_enabled, true),
            &wm.hide_window_hotkey,
            SystemHotkeyAction::HideWindow,
        );
        // GhostMode hotkey (^!g) stays registered whenever System Tools is enabled (legacy parity)
        push_hk(
            true,
            &wm.click_through_ghost_hotkey,
            SystemHotkeyAction::GhostMode,
        );
        push_hk(
            value_to_bool(&wm.app_volume_mute_enabled, true),
            &wm.app_volume_mute_hotkey,
            SystemHotkeyAction::AppVolumeMute,
        );
        push_hk(
            value_to_bool(&wm.master_audio_mute_enabled, true),
            &wm.master_audio_mute_hotkey,
            SystemHotkeyAction::MasterAudioMute,
        );
        if value_to_bool(&wm.app_volume_wheel, true) {
            push_hk(true, "^!PgUp", SystemHotkeyAction::AppVolumeDelta(0.05));
            push_hk(true, "^!PgDn", SystemHotkeyAction::AppVolumeDelta(-0.05));
        }
        push_hk(
            value_to_bool(&wm.window_shade_enabled, false),
            &wm.window_shade_hotkey,
            SystemHotkeyAction::WindowShade,
        );
        push_hk(
            value_to_bool(&wm.borderless_enabled, true),
            &wm.borderless_hotkey,
            SystemHotkeyAction::Borderless,
        );
        if value_to_bool(&wm.text_transform_enabled, true) {
            push_hk(
                true,
                &wm.text_transform_upper_hotkey,
                SystemHotkeyAction::TextUpper,
            );
            push_hk(
                true,
                &wm.text_transform_lower_hotkey,
                SystemHotkeyAction::TextLower,
            );
            push_hk(
                true,
                &wm.text_transform_title_hotkey,
                SystemHotkeyAction::TextTitle,
            );
        }
        push_hk(
            value_to_bool(&wm.text_transform_clean_enabled, true),
            &wm.text_transform_clean_hotkey,
            SystemHotkeyAction::TextClean,
        );
        push_hk(
            value_to_bool(&wm.screen_ocr_enabled, true),
            &wm.screen_ocr_hotkey,
            SystemHotkeyAction::ScreenOcr,
        );
        push_hk(
            value_to_bool(&wm.color_picker_enabled, true),
            &wm.color_picker_hotkey,
            SystemHotkeyAction::ColorPicker,
        );
        if value_to_bool(&wm.virtual_desktops_enabled, true) {
            push_hk(true, "^!Left", SystemHotkeyAction::PrevDesktop);
            push_hk(true, "^!Right", SystemHotkeyAction::NextDesktop);
        }
        push_hk(
            value_to_bool(&wm.sleep_enabled, true),
            &wm.sleep_hotkey,
            SystemHotkeyAction::SleepTrigger,
        );
    }

    // Radial Menu keyboard trigger
    if config.radial_menu.is_enabled()
        && !is_mouse_trigger_name(&config.radial_menu.trigger_button)
        && !config.radial_menu.trigger_button.eq_ignore_ascii_case("none")
    {
        if let Some(spec) = parse_hotkey(&config.radial_menu.trigger_button) {
            system_hotkeys.push(CompiledSystemHotkey {
                spec,
                action: SystemHotkeyAction::RadialMenuOpen,
            });
        }
    }

    // Screen Scanner master + per-rule hotkeys
    if config.screen_scanner.is_enabled() {
        if !config.screen_scanner.hotkey.trim().is_empty() {
            if let Some(spec) = parse_hotkey(&config.screen_scanner.hotkey) {
                system_hotkeys.push(CompiledSystemHotkey {
                    spec,
                    action: SystemHotkeyAction::ScannerMasterToggle,
                });
            }
        }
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

    let ac_hotkey = parse_hotkey(&config.auto_clicker.hotkey);
    let has_caps_combos = remaps.iter().any(|r| r.spec.caps)
        || app_hotkeys.iter().any(|a| a.spec.caps)
        || folder_hotkeys.iter().any(|f| f.spec.caps)
        || system_hotkeys.iter().any(|s| s.spec.caps)
        || macros.iter().any(|m| m.spec.caps)
        || ac_hotkey.map(|h| h.caps).unwrap_or(false);

    EngineSnapshot {
        hotstrings,
        remaps,
        app_hotkeys,
        folder_hotkeys,
        system_hotkeys,
        macros,
        has_caps_combos,
        block_system_keys: config.is_block_system_keys(),
        ac_enabled: config.auto_clicker.is_enabled(),
        ac_config: config.auto_clicker.clone(),
        ac_hotkey,
        ac_button: config.auto_clicker.button.clone(),
        ac_double: config
            .auto_clicker
            .click_type
            .eq_ignore_ascii_case("Double"),
        ac_cps: config.auto_clicker.cps.clamp(1, 100),
        ac_limit: config.auto_clicker.limit,
        wm_transparency_wheel: wm.is_enabled() && value_to_bool(&wm.transparency_wheel, true),
        wm_ghost_on_wheel: wm.is_enabled() && value_to_bool(&wm.click_through_ghost, false),
        wm_app_volume_wheel: wm.is_enabled() && value_to_bool(&wm.app_volume_wheel, true),
        wm_taskbar_scroll: wm.is_enabled()
            && value_to_bool(&wm.virtual_desktops_enabled, true)
            && value_to_bool(&wm.taskbar_scroll_enabled, true),
        mg: config.mouse_gestures.clone(),
        rm: config.radial_menu.clone(),
        osd_bg: [theme.bg.r(), theme.bg.g(), theme.bg.b()],
        osd_accent: [theme.accent.r(), theme.accent.g(), theme.accent.b()],
        osd_text: [
            theme.text_primary.r(),
            theme.text_primary.g(),
            theme.text_primary.b(),
        ],
        osd_radius: theme.radius_card.max(0.0),
        osd_mode: config.theme.effective_notification_mode().to_string(),
    }
}

fn activate_window_at(x: i32, y: i32, own_pid: u32) {
    unsafe {
        let hit = WindowFromPoint(POINT { x, y });
        if hit.0.is_null() {
            return;
        }
        let root = GetAncestor(hit, GA_ROOT);
        let hwnd = if !root.0.is_null() { root } else { hit };
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 && pid != own_pid {
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_action_executor(
    rx: Receiver<ActionCmd>,
    event_tx: Sender<EngineEvent>,
    loops_active: Arc<AtomicBool>,
    macro_once_active: Arc<AtomicBool>,
    macro_once_stop: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    snapshot: Arc<RwLock<Arc<EngineSnapshot>>>,
    action_ctx: Arc<RwLock<SystemActionContext>>,
    scanner_ids: Arc<Mutex<HashSet<String>>>,
    debug_log_path: Arc<RwLock<Option<PathBuf>>>,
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
                    ActionCmd::SendMaskKey => send_mask_key(),
                    ActionCmd::SendExpansion {
                        erase_chars,
                        trigger,
                        output,
                    } => {
                        send_backspaces(erase_chars);
                        if erase_chars > 0 {
                            std::thread::sleep(Duration::from_millis(8));
                        }
                        send_unicode_text(&output);
                        let _ = event_tx
                            .send(EngineEvent::StatusToast(format!("Expanded: {trigger}")));
                    }
                    ActionCmd::LaunchApp {
                        erase_chars,
                        label,
                        target,
                    } => {
                        if erase_chars > 0 {
                            send_backspaces(erase_chars);
                        }
                        match launch_target(&target) {
                            Ok(()) => {
                                let _ = event_tx
                                    .send(EngineEvent::StatusToast(format!("Launched: {label}")));
                            }
                            Err(e) => {
                                let _ = event_tx.send(EngineEvent::StatusToast(e));
                            }
                        }
                    }
                    ActionCmd::RunFolderCreator {
                        erase_chars,
                        item,
                        project_name,
                        captured_base,
                    } => {
                        if erase_chars > 0 {
                            send_backspaces(erase_chars);
                        }
                        let is_active_exp = !item.target_location.eq_ignore_ascii_case("custom")
                            || item.custom_path.trim().is_empty();
                        let base_dir = captured_base.or_else(|| {
                            if is_active_exp {
                                Some(get_active_explorer_path())
                            } else {
                                None
                            }
                        });
                        if project_name.is_none() && needs_name_prompt(&item) {
                            let _ = event_tx.send(EngineEvent::FolderNamePrompt {
                                item,
                                base_dir,
                                was_hidden: false,
                            });
                        } else {
                            match execute_folder_creation_with_base(
                                &item,
                                project_name.as_deref(),
                                base_dir,
                            ) {
                                Ok(n) => {
                                    let _ = event_tx.send(EngineEvent::StatusToast(format!(
                                        "Created {n} folder(s)"
                                    )));
                                }
                                Err(e) => {
                                    play_beep_async(400, 100);
                                    let _ = event_tx.send(EngineEvent::StatusToast(e));
                                }
                            }
                        }
                    }
                    ActionCmd::SendKeyOrCombo {
                        target_raw,
                        target_spec,
                        target_mouse_btn,
                    } => {
                        if let Some(btn) = target_mouse_btn {
                            send_mouse_action(btn, MouseClickAction::Click);
                        } else if let Some(spec) = target_spec {
                            send_hotkey_combo(&spec);
                        } else {
                            let _ = event_tx.send(EngineEvent::StatusToast(format!(
                                "Unrecognized remap target: {target_raw}"
                            )));
                        }
                    }
                    ActionCmd::ToggleMute => {
                        toggle_master_mute();
                        let _ = event_tx
                            .send(EngineEvent::StatusToast("Toggled Master Audio Mute".into()));
                    }
                    ActionCmd::SystemHotkey(act) => {
                        let ctx = action_ctx.read().clone();
                        let msg = match act {
                            SystemHotkeyAction::AlwaysOnTop => toggle_always_on_top(ctx.own_pid),
                            SystemHotkeyAction::CenterWindow => center_active_window(ctx.own_pid),
                            SystemHotkeyAction::HideWindow => hide_active_window(ctx.own_pid),
                            SystemHotkeyAction::GhostMode => toggle_ghost_mode(ctx.own_pid),
                            SystemHotkeyAction::AppVolumeMute => {
                                toggle_active_app_mute(ctx.own_pid)
                            }
                            SystemHotkeyAction::MasterAudioMute => {
                                toggle_master_mute();
                                Some("Toggled Master Audio Mute".into())
                            }
                            SystemHotkeyAction::AppVolumeDelta(d) => {
                                adjust_active_app_volume(d, ctx.own_pid)
                            }
                            SystemHotkeyAction::WindowShade => toggle_window_shade(ctx.own_pid),
                            SystemHotkeyAction::Borderless => {
                                toggle_borderless_fullscreen(ctx.own_pid)
                            }
                            SystemHotkeyAction::TextUpper => transform_selected_text("upper"),
                            SystemHotkeyAction::TextLower => transform_selected_text("lower"),
                            SystemHotkeyAction::TextTitle => transform_selected_text("title"),
                            SystemHotkeyAction::TextClean => transform_selected_text("clean"),
                            SystemHotkeyAction::ScreenOcr => {
                                start_screen_ocr(event_tx.clone());
                                None
                            }
                            SystemHotkeyAction::ColorPicker => {
                                start_color_picker_for(
                                    ctx.color_format.clone(),
                                    ColorPickerTarget::SystemTools,
                                    event_tx.clone(),
                                );
                                None
                            }
                            SystemHotkeyAction::NextDesktop => switch_virtual_desktop(1),
                            SystemHotkeyAction::PrevDesktop => switch_virtual_desktop(-1),
                            SystemHotkeyAction::SleepTrigger => {
                                // Guard against Win+Shift+S screenshot chord
                                std::thread::sleep(Duration::from_millis(60));
                                let shift_now = unsafe {
                                    (GetAsyncKeyState(0x10) as u16 & 0x8000) != 0
                                };
                                if shift_now {
                                    send_hotkey_combo(&HotkeySpec {
                                        ctrl: false,
                                        alt: false,
                                        shift: true,
                                        win: true,
                                        caps: false,
                                        vk: b'S' as u16,
                                    });
                                    None
                                } else {
                                    trigger_sleep_or_hibernate(
                                        ctx.sleep_hibernate,
                                        ctx.sleep_timer_min,
                                        event_tx.clone(),
                                    );
                                    None
                                }
                            }
                            SystemHotkeyAction::RadialMenuOpen => {
                                let mut pt = POINT::default();
                                unsafe {
                                    let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(
                                        &mut pt,
                                    );
                                }
                                let s = Arc::clone(&snapshot.read());
                                show_radial_menu(
                                    pt.x,
                                    pt.y,
                                    s.rm.clone(),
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
                            SystemHotkeyAction::ScannerMasterToggle => {
                                let mut set = scanner_ids.lock();
                                if !set.is_empty() {
                                    set.clear();
                                    play_beep_async(450, 75);
                                    let _ = event_tx.send(EngineEvent::ScreenScannerState {
                                        active_ids: Vec::new(),
                                    });
                                    Some("Screen Scanner: Stopped all".into())
                                } else {
                                    // UI/controller handles start-all
                                    drop(set);
                                    Some("Use Screen Scanner tab to start rules".into())
                                }
                            }
                            SystemHotkeyAction::ScannerToggleItem(id) => {
                                let mut set = scanner_ids.lock();
                                let started = if set.remove(&id) {
                                    play_beep_async(450, 75);
                                    false
                                } else {
                                    set.insert(id);
                                    play_beep_async(850, 75);
                                    true
                                };
                                let ids: Vec<String> = set.iter().cloned().collect();
                                drop(set);
                                let _ = event_tx
                                    .send(EngineEvent::ScreenScannerState { active_ids: ids });
                                Some(if started {
                                    "Screen Scanner: Rule started".into()
                                } else {
                                    "Screen Scanner: Rule stopped".into()
                                })
                            }
                            SystemHotkeyAction::MouseScriptToggle(script) => {
                                play_mouse_script_item(&script, ctx.accent_rgb, event_tx.clone());
                                None
                            }
                        };
                        if let Some(m) = msg {
                            let _ = event_tx.send(EngineEvent::StatusToast(m));
                        }
                    }
                    ActionCmd::SystemAction {
                        action_id,
                        source,
                        activate_at,
                    } => {
                        let ctx = action_ctx.read().clone();
                        if let Some((ax, ay)) = activate_at {
                            activate_window_at(ax, ay, ctx.own_pid);
                            std::thread::sleep(Duration::from_millis(18));
                        }
                        execute_system_action(&action_id, &source, &ctx);
                    }
                    ActionCmd::AdjustTransparency(delta) => {
                        let pid = action_ctx.read().own_pid;
                        let ghost_on_wheel = snapshot.read().wm_ghost_on_wheel;
                        if let Some(m) = adjust_window_transparency(delta, pid, ghost_on_wheel) {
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
                            let mut pt = POINT::default();
                            unsafe {
                                let _ =
                                    windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
                            }
                            let pid = action_ctx.read().own_pid;
                            activate_window_at(pt.x, pt.y, pid);
                            std::thread::sleep(Duration::from_millis(12));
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
                    ActionCmd::OpenRadialAt {
                        x,
                        y,
                        trigger_mouse_vk,
                    } => {
                        let s = Arc::clone(&snapshot.read());
                        let ctx = action_ctx.read().clone();
                        show_radial_menu(
                            x,
                            y,
                            s.rm.clone(),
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
                    ActionCmd::ToggleMouseRecorder => {
                        let s = Arc::clone(&snapshot.read());
                        toggle_recording(&s.ac_config, s.osd_accent, event_tx.clone());
                    }
                    ActionCmd::PlayMacroOnce { steps } => {
                        if macro_once_active.swap(true, Ordering::AcqRel) {
                            continue; // prevent overlapping concurrent runs
                        }
                        macro_once_stop.store(false, Ordering::Release);
                        let stop = macro_once_stop.clone();
                        let active_flag = macro_once_active.clone();
                        std::thread::spawn(move || {
                            play_macro_steps(&steps, &stop);
                            active_flag.store(false, Ordering::Release);
                        });
                    }
                    ActionCmd::StartMacroLoop {
                        id,
                        steps,
                        interval_ms,
                    } => {
                        if active_loops.contains_key(&id) {
                            continue;
                        }
                        let stop = Arc::new(AtomicBool::new(false));
                        active_loops.insert(id.clone(), stop.clone());
                        loops_active.store(true, Ordering::Relaxed);
                        let ev = event_tx.clone();
                        let id_c = id.clone();
                        let _ = ev.send(EngineEvent::MacroLoopState {
                            id: id.clone(),
                            running: true,
                        });
                        std::thread::spawn(move || {
                            while !stop.load(Ordering::Relaxed) {
                                play_macro_steps(&steps, &stop);
                                if !sleep_interruptible(interval_ms.max(5) as u64, &stop) {
                                    break;
                                }
                            }
                            let _ = ev.send(EngineEvent::MacroLoopState {
                                id: id_c,
                                running: false,
                            });
                        });
                    }
                    ActionCmd::StopMacroLoop { id } => {
                        if let Some(flag) = active_loops.remove(&id) {
                            flag.store(true, Ordering::Relaxed);
                        }
                        loops_active.store(!active_loops.is_empty(), Ordering::Relaxed);
                    }
                    ActionCmd::ToggleMacroLoop {
                        id,
                        steps,
                        interval_ms,
                    } => {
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
                            let _ = ev.send(EngineEvent::MacroLoopState {
                                id: id.clone(),
                                running: true,
                            });
                            std::thread::spawn(move || {
                                while !stop.load(Ordering::Relaxed) {
                                    play_macro_steps(&steps, &stop);
                                    if !sleep_interruptible(interval_ms.max(5) as u64, &stop) {
                                        break;
                                    }
                                }
                                let _ = ev.send(EngineEvent::MacroLoopState {
                                    id: id_c,
                                    running: false,
                                });
                            });
                        }
                    }
                    ActionCmd::StopAllMacroLoops => {
                        macro_once_stop.store(true, Ordering::Release);
                        for (_, flag) in active_loops.drain() {
                            flag.store(true, Ordering::Relaxed);
                        }
                        loops_active.store(false, Ordering::Relaxed);
                    }
                    ActionCmd::LogDebug(msg) => {
                        if let Some(lp) = debug_log_path.read().as_ref() {
                            append_debug_log(lp, &msg);
                        }
                    }
                }
            }
            macro_once_stop.store(true, Ordering::Release);
            for (_, flag) in active_loops.drain() {
                flag.store(true, Ordering::Relaxed);
            }
        });
}

fn sleep_interruptible(total_ms: u64, stop: &AtomicBool) -> bool {
    let mut left = total_ms;
    while left > 0 {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let chunk = left.min(15);
        std::thread::sleep(Duration::from_millis(chunk));
        left -= chunk;
    }
    !stop.load(Ordering::Relaxed)
}

/// Shared macro runner used by Macro Recorder, Screen Scanner, Radial Menu, and Gestures.
/// Tracks all held keys and mouse buttons and releases them cleanly if cancelled mid-sequence.
pub fn play_macro_steps(steps: &[MacroStep], stop: &AtomicBool) {
    let mut held_keys: HashSet<u16> = HashSet::new();
    let mut held_btns: HashSet<&'static str> = HashSet::new();

    for step in steps {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let act = step.action.trim();
        let key = step.key.trim();
        let delay = step.delay.max(5) as u64;

        if act.eq_ignore_ascii_case("Delay") {
            if !sleep_interruptible(delay, stop) {
                break;
            }
            continue;
        }
        if key.is_empty() {
            continue;
        }

        if let Some(btn) = mouse_button_from_name(key) {
            if act.eq_ignore_ascii_case("Down") {
                send_mouse_action(btn, MouseClickAction::Down);
                held_btns.insert(btn);
            } else if act.eq_ignore_ascii_case("Up") {
                send_mouse_action(btn, MouseClickAction::Up);
                held_btns.remove(btn);
            } else {
                send_mouse_action(btn, MouseClickAction::Click);
            }
        } else if let Some(spec) = parse_hotkey(key) {
            if act.eq_ignore_ascii_case("Down") {
                send_vk_down(spec.vk);
                held_keys.insert(spec.vk);
            } else if act.eq_ignore_ascii_case("Up") {
                send_vk_up(spec.vk);
                held_keys.remove(&spec.vk);
            } else {
                send_vk_tap(spec.vk);
            }
        }
        if !sleep_interruptible(delay, stop) {
            break;
        }
    }

    // Safety release of any keys/buttons left held after cancel or completion
    for btn in held_btns {
        send_mouse_action(btn, MouseClickAction::Up);
    }
    for vk in held_keys {
        send_vk_up(vk);
    }
}

fn spawn_auto_clicker(
    snapshot: Arc<RwLock<Arc<EngineSnapshot>>>,
    running: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    event_tx: Sender<EngineEvent>,
) {
    let _ = std::thread::Builder::new()
        .name("ahk-autoclick".into())
        .spawn(move || {
            let mut clicks_done = 0u32;
            let mut was_running = false;
            let mut _tp_guard: Option<TimePeriodGuard> = None;
            while !shutdown.load(Ordering::Relaxed) {
                let is_on = running.load(Ordering::Relaxed);
                if !is_on {
                    was_running = false;
                    clicks_done = 0;
                    _tp_guard = None;
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                }
                let (ac_enabled, btn, is_double, cps, limit) = {
                    let s = Arc::clone(&snapshot.read());
                    (
                        s.ac_enabled,
                        s.ac_button.clone(),
                        s.ac_double,
                        s.ac_cps.max(1),
                        s.ac_limit,
                    )
                };
                if !ac_enabled {
                    running.store(false, Ordering::Relaxed);
                    let _ = event_tx.send(EngineEvent::AutoClickerState(false));
                    continue;
                }

                let interval_ms = (1000u64 / cps as u64).max(10);
                if !was_running {
                    was_running = true;
                    clicks_done = 0;
                    _tp_guard = Some(TimePeriodGuard::new(1));
                    // Wait one interval BEFORE the very first click so clicking UI START
                    // doesn't immediately click STOP!
                    if !sleep_interruptible(interval_ms, &shutdown)
                        || !running.load(Ordering::Relaxed)
                    {
                        continue;
                    }
                }

                let tick_start = Instant::now();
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
                let elapsed = tick_start.elapsed().as_millis() as u64;
                let rem = interval_ms.saturating_sub(elapsed);
                if rem > 0 {
                    std::thread::sleep(Duration::from_millis(rem));
                }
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
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

fn is_blocked_windows_shell_key(vk: u16) -> bool {
    matches!(
        vk,
        0x44 // D
            | 0x45 // E
            | 0x52 // R
            | 0x4D // M
            | 0x53 // S
            | 0x41 // A
            | 0x58 // X
            | 0x09 // Tab
            | 0x47 // G
            | 0x57 // W
            | 0x43 // C
            | 0x51 // Q
            | 0x46 // F
            | 0x48 // H
            | 0x4B // K
            | 0x49 // I
            | 0x50 // P
            | 0x54 // T
            | 0x42 // B
            | 0x30..=0x39 // 0-9
    )
}

fn vk_to_unicode_str(vk: u16, scan: u32, shift: bool, ctrl: bool, alt: bool) -> String {
    let mut state = [0u8; 256];
    if shift {
        state[VK_SHIFT.0 as usize] = 0x80;
    }
    if ctrl && alt {
        // AltGr composition on international layouts
        state[0x11] = 0x80; // VK_CONTROL
        state[0x12] = 0x80; // VK_MENU
    }
    let caps_on = unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 };
    if caps_on {
        state[VK_CAPITAL.0 as usize] = 0x01;
    }
    let mut buf = [0u16; 8];
    let fg_tid = unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, None)
        }
    };
    let hkl = unsafe { GetKeyboardLayout(fg_tid) };
    // Flag 0x4: do not alter kernel dead-key state (Win10 1607+)
    let n = unsafe { ToUnicodeEx(vk as u32, scan, &state, &mut buf, 0x4, hkl) };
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
    let hhook = HHOOK(ACTIVE_MOUSE_HHOOK.load(Ordering::Relaxed) as *mut _);
    if n_code < 0 {
        return CallNextHookEx(hhook, n_code, wparam, lparam);
    }
    let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
    if ms.dwExtraInfo == AHK_INJECTED_TAG {
        return CallNextHookEx(hhook, n_code, wparam, lparam);
    }

    let msg = wparam.0 as u32;
    // Fast-path WM_MOUSEMOVE without locking HOOK_STATE to avoid LowLevelHooksTimeout stalls.
    if msg == WM_MOUSEMOVE {
        if is_mouse_recording_hook() {
            record_hook_mouse_event("m", "", ms.pt.x, ms.pt.y);
        }
        return CallNextHookEx(hhook, n_code, wparam, lparam);
    }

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
    update_last_external_hwnd(rt.own_pid);

    // 0. Color Picker & Radial Menu interceptors (prevent click passthrough!)
    match msg {
        WM_LBUTTONDOWN => {
            if handle_color_picker_mouse_intercept(true, false, true)
                || handle_radial_mouse_intercept(true, false, true)
            {
                return true;
            }
        }
        WM_LBUTTONUP => {
            if handle_color_picker_mouse_intercept(true, false, false)
                || handle_radial_mouse_intercept(true, false, false)
            {
                return true;
            }
        }
        WM_RBUTTONDOWN => {
            if handle_color_picker_mouse_intercept(false, true, true)
                || handle_radial_mouse_intercept(false, true, true)
            {
                return true;
            }
        }
        WM_RBUTTONUP => {
            if handle_color_picker_mouse_intercept(false, true, false)
                || handle_radial_mouse_intercept(false, true, false)
            {
                return true;
            }
        }
        _ => {}
    }

    // 0b. Swallow matching UP after mouse button capture
    if let Some(sw_btn) = rt.capture_swallow_mouse_up {
        let is_match = matches!(
            (msg, sw_btn),
            (WM_MBUTTONUP, "MButton") | (WM_RBUTTONUP, "RButton")
        ) || (msg == WM_XBUTTONUP && {
            let xb = ((mouse_data >> 16) & 0xFFFF) as u16;
            (xb == 1 && sw_btn == "XButton1") || (xb == 2 && sw_btn == "XButton2")
        });
        if is_match {
            rt.capture_swallow_mouse_up = None;
            return true;
        }
    }

    // 0c. Mouse path recording — record and isolate so gestures/radial/rockers never swallow clicks
    if is_mouse_recording() {
        if is_mouse_recording_hook() {
            match msg {
                WM_MOUSEMOVE => record_hook_mouse_event("m", "", pt.x, pt.y),
                WM_LBUTTONDOWN => record_hook_mouse_event("d", "Left", pt.x, pt.y),
                WM_LBUTTONUP => record_hook_mouse_event("u", "Left", pt.x, pt.y),
                WM_RBUTTONDOWN => record_hook_mouse_event("d", "Right", pt.x, pt.y),
                WM_RBUTTONUP => record_hook_mouse_event("u", "Right", pt.x, pt.y),
                WM_MBUTTONDOWN => record_hook_mouse_event("d", "Middle", pt.x, pt.y),
                WM_MBUTTONUP => record_hook_mouse_event("u", "Middle", pt.x, pt.y),
                WM_XBUTTONDOWN => {
                    let xb = ((mouse_data >> 16) & 0xFFFF) as u16;
                    record_hook_mouse_event("d", if xb == 1 { "XButton1" } else { "XButton2" }, pt.x, pt.y);
                }
                WM_XBUTTONUP => {
                    let xb = ((mouse_data >> 16) & 0xFFFF) as u16;
                    record_hook_mouse_event("u", if xb == 1 { "XButton1" } else { "XButton2" }, pt.x, pt.y);
                }
                WM_MOUSEWHEEL => {
                    let delta = ((mouse_data >> 16) as i16) as i32;
                    record_hook_mouse_event("w", if delta > 0 { "WheelUp" } else { "WheelDown" }, pt.x, pt.y);
                }
                _ => {}
            }
        }
        return false;
    }

    // 0d. Hotkey capture for mouse trigger buttons (MButton/X1/X2 on all recorders; RButton when allowed)
    if rt.key_capture_active.load(Ordering::Relaxed) && rt.mouse_capture_allowed.load(Ordering::Relaxed) {
        let allow_r = rt.capture_allow_rbutton.load(Ordering::Relaxed);
        let captured = match msg {
            WM_MBUTTONDOWN => Some("MButton"),
            WM_RBUTTONDOWN if allow_r => Some("RButton"),
            WM_XBUTTONDOWN => {
                let xb = ((mouse_data >> 16) & 0xFFFF) as u16;
                Some(if xb == 1 { "XButton1" } else { "XButton2" })
            }
            _ => None,
        };
        if let Some(btn) = captured {
            rt.key_capture_active.store(false, Ordering::Relaxed);
            rt.mouse_capture_allowed.store(false, Ordering::Relaxed);
            rt.capture_allow_rbutton.store(false, Ordering::Relaxed);
            rt.capture_swallow_mouse_up = Some(btn);
            let _ = rt.event_tx.send(EngineEvent::CapturedHotkey(btn.to_string()));
            wake_ui(&rt.ui_ctx);
            return true;
        }
    }

    // Clear hotstring ring buffer on mouse clicks
    if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
        rt.ring.clear();
    }

    if !rt.enabled.load(Ordering::Relaxed) {
        return false;
    }

    let (ctrl, alt, _shift, win, _caps) = rt.current_modifiers();
    let snap = Arc::clone(&rt.snapshot.read());
    let in_own_app = get_foreground_pid() == rt.own_pid;

    match msg {
        WM_MOUSEWHEEL => {
            let delta = ((mouse_data >> 16) as i16) as i32;
            let dir = if delta > 0 { 1 } else { -1 };

            if win && !alt && !ctrl && snap.wm_transparency_wheel {
                let _ = rt.action_tx.send(ActionCmd::AdjustTransparency((dir * 20) as i16));
                return true;
            }
            if alt && !win && !ctrl && snap.wm_app_volume_wheel {
                let _ = rt
                    .action_tx
                    .send(ActionCmd::AdjustAppVolume(dir as f32 * 0.05));
                return true;
            }
            // Gesture wheel works independently of stroke gestures!
            if rt.gesture_down.is_some() && snap.mg.is_wheel_enabled() {
                rt.gesture_wheel_used = true;
                let _ = rt.action_tx.send(ActionCmd::GestureWheel {
                    dir,
                    mode: snap.mg.effective_wheel_mode().to_string(),
                });
                return true;
            }
            // Fixed virtual desktop scroll direction: WheelUp (-1 Prev), WheelDown (+1 Next)
            if !win && !alt && !ctrl && snap.wm_taskbar_scroll && is_cursor_over_taskbar(pt) {
                let _ = rt.action_tx.send(ActionCmd::SwitchDesktop(-dir));
                return true;
            }
            false
        }
        WM_LBUTTONDOWN => {
            rt.lmb_phys_down = true;
            if !in_own_app && snap.mg.is_rocker_enabled() && rt.rmb_phys_down {
                let act = snap.mg.action_rocker_left.clone();
                if !act.trim().is_empty() && !act.eq_ignore_ascii_case("none") {
                    rt.rocker_used = true;
                    rt.rocker_swallow_lmb = true;
                    let _ = rt.action_tx.send(ActionCmd::SendMaskKey);
                    let _ = rt.action_tx.send(ActionCmd::SystemAction {
                        action_id: act,
                        source: "Rocker Left".into(),
                        activate_at: Some((pt.x, pt.y)),
                    });
                    return true;
                }
            }
            false
        }
        WM_LBUTTONUP => {
            rt.lmb_phys_down = false;
            if rt.rocker_swallow_lmb {
                rt.rocker_swallow_lmb = false;
                return true;
            }
            false
        }
        WM_RBUTTONDOWN => {
            rt.rmb_phys_down = true;
            if !in_own_app && snap.mg.is_rocker_enabled() && rt.lmb_phys_down {
                let act = snap.mg.action_rocker_right.clone();
                if !act.trim().is_empty() && !act.eq_ignore_ascii_case("none") {
                    rt.rocker_used = true;
                    rt.rocker_swallow_rmb = true;
                    let _ = rt.action_tx.send(ActionCmd::SystemAction {
                        action_id: act,
                        source: "Rocker Right".into(),
                        activate_at: Some((pt.x, pt.y)),
                    });
                    return true;
                }
            }
            if snap.rm.is_enabled() && snap.rm.trigger_button.eq_ignore_ascii_case("RButton") {
                rt.radial_swallow_btn = Some("Right".into());
                let _ = rt.action_tx.send(ActionCmd::OpenRadialAt {
                    x: pt.x,
                    y: pt.y,
                    trigger_mouse_vk: mouse_btn_to_vk("RButton"),
                });
                return true;
            }
            let want_hold = (snap.mg.are_gestures_enabled() || snap.mg.is_wheel_enabled())
                && snap.mg.trigger_button.eq_ignore_ascii_case("RButton");
            if want_hold {
                rt.gesture_down = Some(("Right".into(), pt.x, pt.y, Instant::now()));
                rt.gesture_wheel_used = false;
                rt.rocker_used = false;
                return true;
            }
            false
        }
        WM_RBUTTONUP => {
            rt.rmb_phys_down = false;
            if rt.rocker_swallow_rmb {
                rt.rocker_swallow_rmb = false;
                return true;
            }
            if rt.radial_swallow_btn.as_deref() == Some("Right") {
                rt.radial_swallow_btn = None;
                return true;
            }
            finish_gesture_if_btn(rt, "Right", pt, &snap)
        }
        WM_MBUTTONDOWN => {
            if snap.rm.is_enabled() && snap.rm.trigger_button.eq_ignore_ascii_case("MButton") {
                rt.radial_swallow_btn = Some("Middle".into());
                let _ = rt.action_tx.send(ActionCmd::OpenRadialAt {
                    x: pt.x,
                    y: pt.y,
                    trigger_mouse_vk: mouse_btn_to_vk("MButton"),
                });
                return true;
            }
            let want_hold = (snap.mg.are_gestures_enabled() || snap.mg.is_wheel_enabled())
                && snap.mg.trigger_button.eq_ignore_ascii_case("MButton");
            if want_hold {
                rt.gesture_down = Some(("Middle".into(), pt.x, pt.y, Instant::now()));
                rt.gesture_wheel_used = false;
                rt.rocker_used = false;
                return true;
            }
            false
        }
        WM_MBUTTONUP => {
            if rt.radial_swallow_btn.as_deref() == Some("Middle") {
                rt.radial_swallow_btn = None;
                return true;
            }
            finish_gesture_if_btn(rt, "Middle", pt, &snap)
        }
        WM_XBUTTONDOWN => {
            let xb = ((mouse_data >> 16) & 0xFFFF) as u16;
            let btn_name = if xb == 1 { "XButton1" } else { "XButton2" };
            if snap.rm.is_enabled() && snap.rm.trigger_button.eq_ignore_ascii_case(btn_name) {
                rt.radial_swallow_btn = Some(btn_name.into());
                let _ = rt.action_tx.send(ActionCmd::OpenRadialAt {
                    x: pt.x,
                    y: pt.y,
                    trigger_mouse_vk: mouse_btn_to_vk(btn_name),
                });
                return true;
            }
            let want_hold = (snap.mg.are_gestures_enabled() || snap.mg.is_wheel_enabled())
                && snap.mg.trigger_button.eq_ignore_ascii_case(btn_name);
            if want_hold {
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
            if rt.radial_swallow_btn.as_deref() == Some(btn_name) {
                rt.radial_swallow_btn = None;
                return true;
            }
            finish_gesture_if_btn(rt, btn_name, pt, &snap)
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
    if !snap.mg.are_gestures_enabled() {
        let _ = rt
            .action_tx
            .send(ActionCmd::ReplayMouseClick(btn_name.to_string()));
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
    if started.elapsed() <= Duration::from_millis(snap.mg.gesture_timeout.max(200).min(3500) as u64)
    {
        let oct = classify_stroke_octant(dx, dy);
        let act = gesture_action_for_octant(&snap.mg, oct);
        if !act.trim().is_empty() && !act.eq_ignore_ascii_case("none") {
            let _ = rt.action_tx.send(ActionCmd::SystemAction {
                action_id: act,
                source: format!("Gesture ({oct})"),
                activate_at: Some((sx, sy)),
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
    let hhook = HHOOK(ACTIVE_KB_HHOOK.load(Ordering::Relaxed) as *mut _);
    if n_code < 0 {
        return CallNextHookEx(hhook, n_code, wparam, lparam);
    }

    KB_HOOK_EVENTS.fetch_add(1, Ordering::Relaxed);

    let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    if kb.dwExtraInfo == AHK_INJECTED_TAG {
        return CallNextHookEx(hhook, n_code, wparam, lparam);
    }

    let msg = wparam.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = kb.vkCode as u16;
    let scan = kb.scanCode;

    let (swallow, pending_send) = {
        let mut guard = HOOK_STATE.lock();
        if let Some(rt) = guard.as_mut() {
            if !FIRST_KB_LOGGED.swap(true, Ordering::Relaxed) {
                let _ = rt.action_tx.send(ActionCmd::LogDebug(format!(
                    "[INFO] First KB hook callback received (vk=0x{vk:X}, down={is_down})"
                )));
            }
            handle_kb_event(rt, vk, scan, is_down, is_up)
        } else {
            (false, PendingKeySend::None)
        }
    };

    // Execute any synthesized key input AFTER releasing HOOK_STATE lock to prevent stalls/deadlocks
    match pending_send {
        PendingKeySend::None => {}
        PendingKeySend::Tap(v) => send_vk_tap(v),
        PendingKeySend::Down(v) => send_vk_down(v),
        PendingKeySend::Up(v) => send_vk_up(v),
    }

    if swallow {
        LRESULT(1)
    } else {
        CallNextHookEx(hhook, n_code, wparam, lparam)
    }
}

fn handle_kb_event(
    rt: &mut HookRuntime,
    vk: u16,
    scan: u32,
    is_down: bool,
    is_up: bool,
) -> (bool, PendingKeySend) {
    // Track physical modifier keys immediately before any early return
    if is_modifier_vk(vk) {
        if is_down {
            rt.phys_mods.insert(vk);
        } else if is_up {
            rt.phys_mods.remove(&vk);
        }
    }

    // 0. Overlay interceptors (Radial Menu & Color Picker) — zero leak!
    if handle_radial_kb_intercept(vk, is_down) || handle_color_picker_kb_intercept(vk, is_down) {
        return (true, PendingKeySend::None);
    }

    // 1. Macro Recording mode — ABOVE CapsLock interception so CapsLock is recorded cleanly!
    if rt.macro_recording.load(Ordering::Relaxed) {
        if is_down && vk == 0x1B {
            rt.macro_recording.store(false, Ordering::Relaxed);
            rt.macro_down_times.clear();
            rt.swallowed_downs.insert(0x1B);
            let _ = rt.event_tx.send(EngineEvent::StatusToast(
                "Macro recording stopped (Esc)".into(),
            ));
            wake_ui(&rt.ui_ctx);
            return (true, PendingKeySend::None);
        }
        let kname = name_from_vk(vk);
        if is_down && !rt.macro_down_times.contains_key(&vk) {
            let now = Instant::now();
            rt.macro_down_times.insert(vk, now);
            let delay = if rt.macro_fixed_delay.load(Ordering::Relaxed) {
                50
            } else if let Some(prev) = rt.last_macro_time {
                now.duration_since(prev).as_millis().clamp(10, 5000) as u32
            } else {
                50
            };
            rt.last_macro_time = Some(now);
            let _ = rt
                .event_tx
                .send(EngineEvent::MacroStepRecorded(MacroStep::new(
                    "Down", kname, delay,
                )));
            wake_ui(&rt.ui_ctx);
        } else if is_up {
            if let Some(t_down) = rt.macro_down_times.remove(&vk) {
                let now = Instant::now();
                let delay = if rt.macro_fixed_delay.load(Ordering::Relaxed) {
                    50
                } else {
                    now.duration_since(t_down).as_millis().clamp(10, 5000) as u32
                };
                rt.last_macro_time = Some(now);
                let _ = rt
                    .event_tx
                    .send(EngineEvent::MacroStepRecorded(MacroStep::new(
                        "Up", kname, delay,
                    )));
                wake_ui(&rt.ui_ctx);
            }
        }
        return (true, PendingKeySend::None);
    }

    // 1b. Track physical CapsLock hold state for `CapsLock & <key>` combos
    let snap = Arc::clone(&rt.snapshot.read());
    if vk == 0x14 && (snap.has_caps_combos || rt.key_capture_active.load(Ordering::Relaxed)) {
        if is_down {
            if !rt.caps_phys_down {
                rt.caps_phys_down = true;
                rt.caps_combo_used = false;
            }
            return (true, PendingKeySend::None);
        } else if is_up {
            let was_used = rt.caps_combo_used;
            let was_capture = rt.key_capture_active.load(Ordering::Relaxed);
            rt.caps_phys_down = false;
            rt.caps_combo_used = false;
            if was_capture && !was_used {
                rt.key_capture_active.store(false, Ordering::Relaxed);
                rt.mouse_capture_allowed.store(false, Ordering::Relaxed);
                rt.capture_allow_rbutton.store(false, Ordering::Relaxed);
                let _ = rt
                    .event_tx
                    .send(EngineEvent::CapturedHotkey("CapsLock".to_string()));
                wake_ui(&rt.ui_ctx);
                return (true, PendingKeySend::None);
            } else if !was_used {
                // Preserve standalone CapsLock tap toggle (sent outside lock!)
                return (true, PendingKeySend::Tap(0x14));
            }
            return (true, PendingKeySend::None);
        }
    }

    let (ctrl, alt, shift, win, caps) = rt.current_modifiers();

    // 2. Live Hotkey Capture mode
    if rt.key_capture_active.load(Ordering::Relaxed) {
        if is_down && vk == 0x1B {
            rt.key_capture_active.store(false, Ordering::Relaxed);
            rt.mouse_capture_allowed.store(false, Ordering::Relaxed);
            rt.capture_allow_rbutton.store(false, Ordering::Relaxed);
            rt.pending_capture_mod = None;
            rt.swallowed_downs.insert(0x1B);
            let _ = rt.event_tx.send(EngineEvent::KeyCaptureCancelled);
            wake_ui(&rt.ui_ctx);
            return (true, PendingKeySend::None);
        }
        if is_down {
            if is_modifier_vk(vk) {
                rt.pending_capture_mod = Some(vk);
                return (false, PendingKeySend::None);
            }
            rt.pending_capture_mod = None;
            if caps {
                rt.caps_combo_used = true;
            }
            let spec = HotkeySpec {
                ctrl,
                alt,
                shift,
                win,
                caps,
                vk,
            };
            rt.key_capture_active.store(false, Ordering::Relaxed);
            rt.mouse_capture_allowed.store(false, Ordering::Relaxed);
            rt.capture_allow_rbutton.store(false, Ordering::Relaxed);
            rt.swallowed_downs.insert(vk);
            if win {
                let _ = rt.action_tx.send(ActionCmd::SendMaskKey);
            }
            let _ = rt
                .event_tx
                .send(EngineEvent::CapturedHotkey(spec.to_human()));
            wake_ui(&rt.ui_ctx);
            return (true, PendingKeySend::None);
        } else if is_up {
            if let Some(pend) = rt.pending_capture_mod.take() {
                if pend == vk {
                    rt.key_capture_active.store(false, Ordering::Relaxed);
                    rt.mouse_capture_allowed.store(false, Ordering::Relaxed);
                    rt.capture_allow_rbutton.store(false, Ordering::Relaxed);
                    let _ = rt
                        .event_tx
                        .send(EngineEvent::CapturedHotkey(name_from_vk(vk)));
                    wake_ui(&rt.ui_ctx);
                    return (true, PendingKeySend::None);
                }
            }
        }
        return (false, PendingKeySend::None);
    }

    // Always release held remaps/macro-holds even if engine was just disabled!
    if is_up {
        if let Some(mod_vk) = rt.held_remaps.remove(&vk) {
            return (true, PendingKeySend::Up(mod_vk));
        }
        if let Some(tgt_vk) = rt.held_key_remaps.remove(&vk) {
            return (true, PendingKeySend::Up(tgt_vk));
        }
        if let Some(mid) = rt.held_macro_keys.remove(&vk) {
            let _ = rt.action_tx.send(ActionCmd::StopMacroLoop { id: mid });
            return (true, PendingKeySend::None);
        }
        if rt.swallowed_downs.remove(&vk) {
            return (true, PendingKeySend::None);
        }
    }

    // 2b. Mouse Path Recording isolation (Esc & ac_hotkey still stop even when !enabled!)
    if is_mouse_recording() {
        if is_down && vk == 0x1B {
            stop_all_mouse_studio(Some(&rt.event_tx));
            play_beep_async(500, 70);
            rt.swallowed_downs.insert(vk);
            wake_ui(&rt.ui_ctx);
            return (true, PendingKeySend::None);
        }
        if is_down && snap.ac_enabled {
            if let Some(hk) = snap.ac_hotkey {
                if hk.vk == vk && hk.matches_modifiers(ctrl, alt, shift, win, caps) {
                    let _ = rt.action_tx.send(ActionCmd::ToggleMouseRecorder);
                    rt.swallowed_downs.insert(vk);
                    return (true, PendingKeySend::None);
                }
            }
        }
        if is_down || is_up {
            record_hook_key_event(vk, is_down);
        }
        return (false, PendingKeySend::None);
    }

    // 3. Emergency ESC stop for mouse studio playback/countdown even if engine disabled
    if is_down && vk == 0x1B && (is_mouse_playing() || is_mouse_countdown_active()) {
        stop_all_mouse_studio(Some(&rt.event_tx));
        play_beep_async(500, 70);
        rt.swallowed_downs.insert(vk);
        wake_ui(&rt.ui_ctx);
        return (true, PendingKeySend::None);
    }

    // 4. Master enabled gate
    if !rt.enabled.load(Ordering::Relaxed) {
        return (false, PendingKeySend::None);
    }

    // 5. Emergency ESC stop (Auto Clicker, Macro loops/once, Sleep Timer)
    if is_down && vk == 0x1B {
        let mut stopped = false;
        if rt.auto_clicker_running.swap(false, Ordering::Relaxed) {
            let _ = rt.event_tx.send(EngineEvent::AutoClickerState(false));
            stopped = true;
        }
        if rt.macro_loops_active.load(Ordering::Relaxed)
            || rt.macro_once_active.load(Ordering::Relaxed)
        {
            let _ = rt.action_tx.send(ActionCmd::StopAllMacroLoops);
            stopped = true;
        }
        if is_sleep_timer_active() {
            cancel_sleep_timer(&rt.event_tx);
            stopped = true;
        }
        if stopped {
            play_beep_async(500, 70);
            rt.swallowed_downs.insert(vk);
            return (true, PendingKeySend::None);
        }
    }

    // Track last external hwnd
    update_last_external_hwnd(rt.own_pid);
    let in_own_app = get_foreground_pid() == rt.own_pid;

    let swallow_with_mask = |rt: &mut HookRuntime, vk: u16, is_win: bool, is_caps: bool| {
        rt.swallowed_downs.insert(vk);
        if is_win {
            let _ = rt.action_tx.send(ActionCmd::SendMaskKey);
        }
        if is_caps {
            rt.caps_combo_used = true;
        }
        (true, PendingKeySend::None)
    };

    // 5. Auto Clicker / Mouse Studio toggle hotkey (works even over own window to stop!)
    if is_down && snap.ac_enabled {
        if let Some(hk) = snap.ac_hotkey {
            if hk.vk == vk && hk.matches_modifiers(ctrl, alt, shift, win, caps) {
                if snap.ac_config.is_recorder_mode() {
                    let _ = rt.action_tx.send(ActionCmd::ToggleMouseRecorder);
                } else {
                    let next = !rt.auto_clicker_running.load(Ordering::Relaxed);
                    rt.auto_clicker_running.store(next, Ordering::Relaxed);
                    play_beep_async(if next { 1100 } else { 550 }, 60);
                    let _ = rt.event_tx.send(EngineEvent::AutoClickerState(next));
                }
                return swallow_with_mask(rt, vk, hk.win, hk.caps);
            }
        }
    }

    // Guard all user-trigger hotkeys/hotstrings from firing inside AutoHotKeyboard's own UI
    if in_own_app {
        return (false, PendingKeySend::None);
    }

    // 6. Macro triggers
    if is_down {
        for m in &snap.macros {
            if m.spec.vk == vk && m.spec.matches_modifiers(ctrl, alt, shift, win, caps) {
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
                        let _ = rt.action_tx.send(ActionCmd::PlayMacroOnce {
                            steps: m.steps.clone(),
                        });
                    }
                }
                return swallow_with_mask(rt, vk, m.spec.win, m.spec.caps);
            }
        }
    }

    // 7. System Tools / Radial Menu / Screen Scanner / Mouse Script hotkeys
    if is_down {
        for sh in &snap.system_hotkeys {
            if sh.spec.vk == vk && sh.spec.matches_modifiers(ctrl, alt, shift, win, caps) {
                let _ = rt
                    .action_tx
                    .send(ActionCmd::SystemHotkey(sh.action.clone()));
                return swallow_with_mask(rt, vk, sh.spec.win, sh.spec.caps);
            }
        }
    }

    // 8. App Launcher & Folder Creator hotkeys
    if is_down {
        for al in &snap.app_hotkeys {
            if al.spec.vk == vk && al.spec.matches_modifiers(ctrl, alt, shift, win, caps) {
                let _ = rt.action_tx.send(ActionCmd::LaunchApp {
                    erase_chars: 0,
                    label: al.name.clone(),
                    target: al.target.clone(),
                });
                return swallow_with_mask(rt, vk, al.spec.win, al.spec.caps);
            }
        }
        for fc in &snap.folder_hotkeys {
            if fc.spec.vk == vk && fc.spec.matches_modifiers(ctrl, alt, shift, win, caps) {
                let _ = rt.action_tx.send(ActionCmd::RunFolderCreator {
                    erase_chars: 0,
                    item: fc.item.clone(),
                    project_name: None,
                    captured_base: None,
                });
                return swallow_with_mask(rt, vk, fc.spec.win, fc.spec.caps);
            }
        }
    }

    // 9. Key Remapper ({Blind} single-key mirroring + required-mod check on modifier targets)
    if is_down {
        for rm in &snap.remaps {
            if rm.spec.vk != vk {
                continue;
            }
            let is_single_key_remap = !rm.spec.has_any_modifier()
                && rm.target_mod_vk.is_none()
                && rm.target_mouse_btn.is_none()
                && !rm.is_mute
                && rm
                    .target_spec
                    .map(|t| !t.has_any_modifier())
                    .unwrap_or(false);

            let mods_ok = if rm.target_mod_vk.is_some() || is_single_key_remap {
                rm.spec.matches_required_modifiers(ctrl, alt, shift, win, caps)
            } else {
                rm.spec.matches_modifiers(ctrl, alt, shift, win, caps)
            };
            if !mods_ok {
                continue;
            }

            if rm.is_mute {
                let _ = rt.action_tx.send(ActionCmd::ToggleMute);
                return swallow_with_mask(rt, vk, rm.spec.win, rm.spec.caps);
            }
            if let Some(mod_vk) = rm.target_mod_vk {
                let send = if !rt.held_remaps.contains_key(&vk) {
                    rt.held_remaps.insert(vk, mod_vk);
                    PendingKeySend::Down(mod_vk)
                } else {
                    PendingKeySend::None
                };
                if rm.spec.caps {
                    rt.caps_combo_used = true;
                }
                return (true, send);
            }
            if is_single_key_remap {
                if let Some(ts) = rm.target_spec {
                    if !rt.held_key_remaps.contains_key(&vk) {
                        rt.held_key_remaps.insert(vk, ts.vk);
                    }
                    if rm.spec.caps {
                        rt.caps_combo_used = true;
                    }
                    return (true, PendingKeySend::Down(ts.vk));
                }
            }
            let _ = rt.action_tx.send(ActionCmd::SendKeyOrCombo {
                target_raw: rm.target_raw.clone(),
                target_spec: rm.target_spec,
                target_mouse_btn: rm.target_mouse_btn,
            });
            return swallow_with_mask(rt, vk, rm.spec.win, rm.spec.caps);
        }
    }

    // 9b. Block Windows System Keys (`blockSystemKeys`)
    if is_down && snap.block_system_keys && win && !ctrl && !alt && !shift && is_blocked_windows_shell_key(vk) {
        return swallow_with_mask(rt, vk, true, false);
    }

    // 10. Hotstring Ring Buffer (case-insensitive, AltGr-safe, resets on focus switch / Delete)
    if is_down {
        let cur_hwnd = unsafe { GetForegroundWindow().0 as isize };
        if cur_hwnd != rt.last_ring_hwnd {
            rt.last_ring_hwnd = cur_hwnd;
            rt.ring.clear();
        }
        if vk == 0x08 {
            rt.ring.pop_back();
            return (false, PendingKeySend::None);
        }
        let is_alt_gr = ctrl && alt && !win;
        if (win || ((ctrl || alt) && !is_alt_gr))
            || matches!(vk, 0x0D | 0x09 | 0x1B | 0x2E | 0x21..=0x28)
        {
            rt.ring.clear();
            return (false, PendingKeySend::None);
        }
        if !is_modifier_vk(vk) && !snap.hotstrings.is_empty() {
            let text = vk_to_unicode_str(vk, scan, shift, ctrl, alt);
            if !text.is_empty() {
                for ch in text.chars() {
                    if !ch.is_control() {
                        if rt.ring.len() >= 128 {
                            rt.ring.pop_front();
                        }
                        rt.ring.push_back(ch);
                    }
                }
                let tail_lower: String = rt.ring.iter().collect::<String>().to_lowercase();
                for hs in &snap.hotstrings {
                    if tail_lower.ends_with(&hs.trigger_lower) {
                        let erase_chars = hs.chars_len.saturating_sub(1);
                        rt.ring.clear();
                        rt.swallowed_downs.insert(vk);
                        match &hs.action {
                            HotstringAction::ExpandText { trigger, output } => {
                                let _ = rt.action_tx.send(ActionCmd::SendExpansion {
                                    erase_chars,
                                    trigger: trigger.clone(),
                                    output: output.clone(),
                                });
                            }
                            HotstringAction::LaunchApp {
                                trigger: _,
                                name,
                                target,
                            } => {
                                let _ = rt.action_tx.send(ActionCmd::LaunchApp {
                                    erase_chars,
                                    label: name.clone(),
                                    target: target.clone(),
                                });
                            }
                            HotstringAction::CreateFolders { item } => {
                                let _ = rt.action_tx.send(ActionCmd::RunFolderCreator {
                                    erase_chars,
                                    item: item.clone(),
                                    project_name: None,
                                    captured_base: None,
                                });
                            }
                        }
                        return (true, PendingKeySend::None);
                    }
                }
            }
        }
    }

    (false, PendingKeySend::None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ThemeConfig;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        VIRTUAL_KEY,
    };

    fn inject_raw_vk(vk: u16, up: bool) {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    time: 0,
                    dwExtraInfo: 0, // intentionally NOT AHK_INJECTED_TAG
                },
            },
        };
        unsafe {
            let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }
    }

    #[test]
    fn live_kb_hook_captures_hotkey_and_macro_step() {
        let cfg = AppConfig::default();
        let theme = NeuTheme::from_config(&ThemeConfig::default());
        let engine = AutomationEngine::start(&cfg, &theme, None);

        let wait_start = Instant::now();
        while !engine.are_hooks_installed().0 && wait_start.elapsed() < Duration::from_millis(500) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(engine.are_hooks_installed().0, "WH_KEYBOARD_LL did not install");

        // 1. Hotkey capture for VK_F24 (0x87)
        engine.start_key_capture();
        inject_raw_vk(0x87, false);
        inject_raw_vk(0x87, true);

        let mut got_capture = false;
        let t1 = Instant::now();
        while t1.elapsed() < Duration::from_millis(600) {
            for ev in engine.drain_events() {
                if let EngineEvent::CapturedHotkey(hk) = ev {
                    if hk == "F24" {
                        got_capture = true;
                    }
                }
            }
            if got_capture {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            got_capture,
            "expected CapturedHotkey(F24), kb_events={}",
            engine.kb_hook_event_count()
        );

        // 2. Macro recording for VK_F24 down + up
        engine.set_macro_recording(true, true);
        inject_raw_vk(0x87, false);
        std::thread::sleep(Duration::from_millis(20));
        inject_raw_vk(0x87, true);

        let mut got_down = false;
        let mut got_up = false;
        let t2 = Instant::now();
        while t2.elapsed() < Duration::from_millis(600) {
            for ev in engine.drain_events() {
                if let EngineEvent::MacroStepRecorded(step) = ev {
                    if step.key == "F24" && step.action == "Down" {
                        got_down = true;
                    } else if step.key == "F24" && step.action == "Up" {
                        got_up = true;
                    }
                }
            }
            if got_down && got_up {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        engine.set_macro_recording(false, true);
        engine.shutdown();
        assert!(got_down && got_up, "expected Down+Up macro steps for F24 (down={got_down}, up={got_up})");
    }
}
