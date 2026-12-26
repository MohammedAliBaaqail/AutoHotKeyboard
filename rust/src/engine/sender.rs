use crate::engine::keys::{is_extended_vk, HotkeySpec};
use std::path::Path;
use std::time::Duration;
use windows::core::{w, HSTRING};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::Debug::Beep;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
    KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MAPVK_VK_TO_VSC, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN,
    MOUSEEVENTF_XUP, MOUSEINPUT, VIRTUAL_KEY,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SW_SHOWNORMAL,
};

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(uPeriod: u32) -> u32;
    fn timeEndPeriod(uPeriod: u32) -> u32;
}

/// RAII guard for Windows multimedia timer resolution (e.g. `1 ms` for accurate high-CPS/playback).
pub struct TimePeriodGuard(u32);

impl TimePeriodGuard {
    pub fn new(period_ms: u32) -> Self {
        let p = period_ms.max(1);
        unsafe {
            let _ = timeBeginPeriod(p);
        }
        Self(p)
    }
}

impl Drop for TimePeriodGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = timeEndPeriod(self.0);
        }
    }
}

/// Tag attached to every synthetic `SendInput` event so our WH_KEYBOARD_LL / WH_MOUSE_LL hook ignores it.
pub const AHK_INJECTED_TAG: usize = 0x4148_4B52;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseClickAction {
    Down,
    Up,
    Click,
    DoubleClick,
}

fn make_vk_input(vk: u16, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if is_extended_vk(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: AHK_INJECTED_TAG,
            },
        },
    }
}

fn make_unicode_input(code_unit: u16, up: bool) -> INPUT {
    let mut flags = KEYEVENTF_UNICODE;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: code_unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: AHK_INJECTED_TAG,
            },
        },
    }
}

fn send_inputs(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    unsafe {
        let _ = SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[inline]
fn is_vk_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

pub fn send_vk_down(vk: u16) {
    send_inputs(&[make_vk_input(vk, false)]);
}

pub fn send_vk_up(vk: u16) {
    send_inputs(&[make_vk_input(vk, true)]);
}

pub fn send_vk_tap(vk: u16) {
    send_inputs(&[make_vk_input(vk, false), make_vk_input(vk, true)]);
}

/// Sends the Windows menu-mask key (`VK 0xE8`) to suppress Start Menu / Alt menu bar activation.
pub fn send_mask_key() {
    send_inputs(&[make_vk_input(0xE8, false), make_vk_input(0xE8, true)]);
}

pub fn send_backspaces(count: usize) {
    if count == 0 {
        return;
    }
    // Temporarily release physically held Shift so Backspace is clean.
    let lshift = is_vk_down(0xA0);
    let rshift = is_vk_down(0xA1);
    let mut batch = Vec::with_capacity(count * 2 + 4);
    if lshift {
        batch.push(make_vk_input(0xA0, true));
    }
    if rshift {
        batch.push(make_vk_input(0xA1, true));
    }
    for _ in 0..count {
        batch.push(make_vk_input(0x08, false));
        batch.push(make_vk_input(0x08, true));
    }
    if lshift {
        batch.push(make_vk_input(0xA0, false));
    }
    if rshift {
        batch.push(make_vk_input(0xA1, false));
    }
    send_inputs(&batch);
}

pub fn send_unicode_text(text: &str) {
    if text.is_empty() {
        return;
    }
    // Temporarily release physically held Shift so `\n` and `\t` don't become Shift+Enter/Shift+Tab.
    let lshift = is_vk_down(0xA0);
    let rshift = is_vk_down(0xA1);
    let mut batch: Vec<INPUT> = Vec::with_capacity(68);
    if lshift {
        batch.push(make_vk_input(0xA0, true));
    }
    if rshift {
        batch.push(make_vk_input(0xA1, true));
    }
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                batch.push(make_vk_input(0x0D, false));
                batch.push(make_vk_input(0x0D, true));
            }
            '\n' => {
                batch.push(make_vk_input(0x0D, false));
                batch.push(make_vk_input(0x0D, true));
            }
            '\t' => {
                batch.push(make_vk_input(0x09, false));
                batch.push(make_vk_input(0x09, true));
            }
            _ => {
                let mut buf = [0u16; 2];
                for &unit in ch.encode_utf16(&mut buf).iter() {
                    batch.push(make_unicode_input(unit, false));
                    batch.push(make_unicode_input(unit, true));
                }
            }
        }

        if batch.len() >= 64 {
            send_inputs(&batch);
            batch.clear();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    if lshift {
        batch.push(make_vk_input(0xA0, false));
    }
    if rshift {
        batch.push(make_vk_input(0xA1, false));
    }
    if !batch.is_empty() {
        send_inputs(&batch);
    }
}

/// Sends a hotkey combo safely: temporarily releases any physically held modifiers that are
/// NOT requested by `spec`, presses only missing modifiers, taps `spec.vk`, releases only what
/// we pressed, and restores the user's temporarily-released physical modifiers.
pub fn send_hotkey_combo(spec: &HotkeySpec) {
    let phys_lctrl = is_vk_down(0xA2);
    let phys_rctrl = is_vk_down(0xA3);
    let phys_lalt = is_vk_down(0xA4);
    let phys_ralt = is_vk_down(0xA5);
    let phys_lshift = is_vk_down(0xA0);
    let phys_rshift = is_vk_down(0xA1);
    let phys_lwin = is_vk_down(0x5B);
    let phys_rwin = is_vk_down(0x5C);

    let mut temp_released: Vec<u16> = Vec::new();
    let mut pressed_by_us: Vec<u16> = Vec::new();
    let mut batch: Vec<INPUT> = Vec::with_capacity(24);

    // Temporarily release conflicting physical modifiers
    let release_if = |cond: bool, vk: u16, temp: &mut Vec<u16>, b: &mut Vec<INPUT>| {
        if cond {
            temp.push(vk);
            b.push(make_vk_input(vk, true));
        }
    };
    if !spec.ctrl && !matches!(spec.vk, 0xA2 | 0xA3) {
        release_if(phys_lctrl, 0xA2, &mut temp_released, &mut batch);
        release_if(phys_rctrl, 0xA3, &mut temp_released, &mut batch);
    }
    if !spec.alt && !matches!(spec.vk, 0xA4 | 0xA5) {
        release_if(phys_lalt, 0xA4, &mut temp_released, &mut batch);
        release_if(phys_ralt, 0xA5, &mut temp_released, &mut batch);
    }
    if !spec.shift && !matches!(spec.vk, 0xA0 | 0xA1) {
        release_if(phys_lshift, 0xA0, &mut temp_released, &mut batch);
        release_if(phys_rshift, 0xA1, &mut temp_released, &mut batch);
    }
    if !spec.win && !matches!(spec.vk, 0x5B | 0x5C) {
        release_if(phys_lwin, 0x5B, &mut temp_released, &mut batch);
        release_if(phys_rwin, 0x5C, &mut temp_released, &mut batch);
    }

    // Press requested modifiers not already physically held
    let press_if = |need: bool, already: bool, vk: u16, ours: &mut Vec<u16>, b: &mut Vec<INPUT>| {
        if need && !already {
            ours.push(vk);
            b.push(make_vk_input(vk, false));
        }
    };
    press_if(
        spec.ctrl && !matches!(spec.vk, 0xA2 | 0xA3),
        phys_lctrl || phys_rctrl,
        0xA2,
        &mut pressed_by_us,
        &mut batch,
    );
    press_if(
        spec.alt && !matches!(spec.vk, 0xA4 | 0xA5),
        phys_lalt || phys_ralt,
        0xA4,
        &mut pressed_by_us,
        &mut batch,
    );
    press_if(
        spec.shift && !matches!(spec.vk, 0xA0 | 0xA1),
        phys_lshift || phys_rshift,
        0xA0,
        &mut pressed_by_us,
        &mut batch,
    );
    press_if(
        spec.win && !matches!(spec.vk, 0x5B | 0x5C),
        phys_lwin || phys_rwin,
        0x5B,
        &mut pressed_by_us,
        &mut batch,
    );

    if spec.vk != 0 {
        batch.push(make_vk_input(spec.vk, false));
        batch.push(make_vk_input(spec.vk, true));
    }

    // Release modifiers we pressed
    for &vk in pressed_by_us.iter().rev() {
        batch.push(make_vk_input(vk, true));
    }
    // Restore temporarily released physical modifiers
    for &vk in temp_released.iter().rev() {
        batch.push(make_vk_input(vk, false));
    }
    send_inputs(&batch);
}

/// Moves the mouse cursor to virtual-screen coordinates `(x, y)` using `MOUSEEVENTF_MOVE | ABSOLUTE | VIRTUALDESK`
/// so dragging and games receive proper `WM_MOUSEMOVE` events.
pub fn move_mouse_abs(x: i32, y: i32) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        let norm_x = (((x - vx) as f64) * 65535.0 / ((vw - 1).max(1) as f64)).round() as i32;
        let norm_y = (((y - vy) as f64) * 65535.0 / ((vh - 1).max(1) as f64)).round() as i32;
        let inp = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: norm_x.clamp(0, 65535),
                    dy: norm_y.clamp(0, 65535),
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    time: 0,
                    dwExtraInfo: AHK_INJECTED_TAG,
                },
            },
        };
        send_inputs(&[inp]);
    }
}

pub fn send_mouse_action(button: &str, action: MouseClickAction) {
    let low = button.trim().to_ascii_lowercase();
    if matches!(low.as_str(), "wheelup" | "mwheelup" | "scrollup") {
        let inp = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 120u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: AHK_INJECTED_TAG,
                },
            },
        };
        send_inputs(&[inp]);
        return;
    }
    if matches!(low.as_str(), "wheeldown" | "mwheeldown" | "scrolldown") {
        let inp = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: (-120i32) as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: AHK_INJECTED_TAG,
                },
            },
        };
        send_inputs(&[inp]);
        return;
    }

    let (down_flag, up_flag, mouse_data) = match low.as_str() {
        "right" | "rbutton" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0u32),
        "middle" | "mbutton" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0u32),
        "xbutton1" | "x1" | "xb1" => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1u32),
        "xbutton2" | "x2" | "xb2" => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2u32),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0u32),
    };
    let make_mi = |flag| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: mouse_data,
                dwFlags: flag,
                time: 0,
                dwExtraInfo: AHK_INJECTED_TAG,
            },
        },
    };
    match action {
        MouseClickAction::Down => send_inputs(&[make_mi(down_flag)]),
        MouseClickAction::Up => send_inputs(&[make_mi(up_flag)]),
        MouseClickAction::Click => send_inputs(&[make_mi(down_flag), make_mi(up_flag)]),
        MouseClickAction::DoubleClick => {
            send_inputs(&[make_mi(down_flag), make_mi(up_flag)]);
            std::thread::sleep(Duration::from_millis(12));
            send_inputs(&[make_mi(down_flag), make_mi(up_flag)]);
        }
    }
}

/// Toggles default render endpoint master mute via Windows Core Audio (`IAudioEndpointVolume`),
/// falling back to `VK_VOLUME_MUTE` only if COM fails.
pub fn toggle_master_mute() {
    let ok = unsafe {
        let hr_init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr_init.is_ok();
        let res = (|| -> windows::core::Result<()> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let vol: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let muted = vol.GetMute()?.as_bool();
            vol.SetMute(!muted, std::ptr::null())?;
            Ok(())
        })();
        if did_init {
            CoUninitialize();
        }
        res.is_ok()
    };
    if !ok {
        send_vk_tap(0xAD); // VK_VOLUME_MUTE fallback
    }
    play_beep_async(650, 40);
}

fn expand_env_vars(input: &str) -> String {
    if !input.contains('%') {
        return input.to_string();
    }
    let wide = HSTRING::from(input);
    let mut buf = vec![0u16; 1024];
    let len = unsafe { ExpandEnvironmentStringsW(&wide, Some(&mut buf)) };
    if len > 0 && (len as usize) <= buf.len() {
        String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)])
    } else {
        input.to_string()
    }
}

fn split_command_and_args(cmd: &str) -> (String, Option<String>) {
    let trimmed = cmd.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end_q) = rest.find('"') {
            let file = rest[..end_q].trim().to_string();
            let args = rest[end_q + 1..].trim();
            return (file, if args.is_empty() { None } else { Some(args.to_string()) });
        }
    }
    // If whole path exists on disk, don't split on spaces.
    if Path::new(trimmed).exists() {
        return (trimmed.to_string(), None);
    }
    if let Some(sp) = trimmed.find(char::is_whitespace) {
        let file = trimmed[..sp].trim().to_string();
        let args = trimmed[sp..].trim();
        (file, if args.is_empty() { None } else { Some(args.to_string()) })
    } else {
        (trimmed.to_string(), None)
    }
}

pub fn launch_target(target: &str) -> Result<(), String> {
    let raw = target.trim();
    if raw.is_empty() {
        return Err("Target path or URL is empty.".to_string());
    }
    let expanded = expand_env_vars(raw);
    let low = expanded.to_ascii_lowercase();
    let is_uri = low.starts_with("http://")
        || low.starts_with("https://")
        || low.starts_with("mailto:")
        || low.starts_with("ms-")
        || low.starts_with("shell:")
        || low.starts_with("file://");

    let try_shell = |file: &str, params: Option<&str>, dir: Option<&str>| -> isize {
        let h_file = HSTRING::from(file);
        let h_params = params.map(HSTRING::from);
        let h_dir = dir.map(HSTRING::from);
        let res = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &h_file,
                h_params.as_ref().map(|h| windows::core::PCWSTR(h.as_ptr())).unwrap_or(windows::core::PCWSTR::null()),
                h_dir.as_ref().map(|h| windows::core::PCWSTR(h.as_ptr())).unwrap_or(windows::core::PCWSTR::null()),
                SW_SHOWNORMAL,
            )
        };
        res.0 as isize
    };

    let code = if is_uri {
        try_shell(&expanded, None, None)
    } else {
        let (file, args) = split_command_and_args(&expanded);
        let dir = Path::new(&file)
            .parent()
            .filter(|p| !p.as_os_str().is_empty() && p.exists())
            .map(|p| p.to_string_lossy().to_string());
        let r = try_shell(&file, args.as_deref(), dir.as_deref());
        if r <= 32 {
            // Retry with full raw string as shell:<target> (e.g. shell:AppsFolder\..., shell:downloads)
            if !low.starts_with("shell:") {
                let r2 = try_shell(&format!("shell:{expanded}"), None, None);
                if r2 > 32 {
                    r2
                } else {
                    r
                }
            } else {
                r
            }
        } else {
            r
        }
    };

    if code <= 32 {
        play_beep_async(400, 90);
        Err(format!("Failed to launch '{raw}' (code {code})."))
    } else {
        play_beep_async(950, 50);
        Ok(())
    }
}

pub fn play_beep_async(freq_hz: u32, dur_ms: u32) {
    let _ = std::thread::Builder::new()
        .name("ahk-beep".into())
        .spawn(move || unsafe {
            let _ = Beep(freq_hz, dur_ms);
        });
}
