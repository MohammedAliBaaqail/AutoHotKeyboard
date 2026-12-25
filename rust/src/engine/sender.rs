use crate::engine::keys::{is_extended_vk, HotkeySpec};
use std::time::Duration;
use windows::core::{w, HSTRING};
use windows::Win32::System::Diagnostics::Debug::Beep;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEINPUT, VIRTUAL_KEY,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Tag attached to every synthetic `SendInput` event so our WH_KEYBOARD_LL hook ignores it.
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
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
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

pub fn send_vk_down(vk: u16) {
    send_inputs(&[make_vk_input(vk, false)]);
}

pub fn send_vk_up(vk: u16) {
    send_inputs(&[make_vk_input(vk, true)]);
}

pub fn send_vk_tap(vk: u16) {
    send_inputs(&[make_vk_input(vk, false), make_vk_input(vk, true)]);
}

pub fn send_backspaces(count: usize) {
    if count == 0 {
        return;
    }
    let mut batch = Vec::with_capacity(count * 2);
    for _ in 0..count {
        batch.push(make_vk_input(0x08, false));
        batch.push(make_vk_input(0x08, true));
    }
    send_inputs(&batch);
}

pub fn send_unicode_text(text: &str) {
    if text.is_empty() {
        return;
    }
    let mut batch: Vec<INPUT> = Vec::with_capacity(64);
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
    if !batch.is_empty() {
        send_inputs(&batch);
    }
}

pub fn send_hotkey_combo(spec: &HotkeySpec) {
    let mut batch: Vec<INPUT> = Vec::with_capacity(12);
    if spec.ctrl {
        batch.push(make_vk_input(0xA2, false));
    }
    if spec.alt {
        batch.push(make_vk_input(0xA4, false));
    }
    if spec.shift {
        batch.push(make_vk_input(0xA0, false));
    }
    if spec.win {
        batch.push(make_vk_input(0x5B, false));
    }
    if spec.vk != 0 {
        batch.push(make_vk_input(spec.vk, false));
        batch.push(make_vk_input(spec.vk, true));
    }
    if spec.win {
        batch.push(make_vk_input(0x5B, true));
    }
    if spec.shift {
        batch.push(make_vk_input(0xA0, true));
    }
    if spec.alt {
        batch.push(make_vk_input(0xA4, true));
    }
    if spec.ctrl {
        batch.push(make_vk_input(0xA2, true));
    }
    send_inputs(&batch);
}

pub fn send_mouse_action(button: &str, action: MouseClickAction) {
    let (down_flag, up_flag) = match button.trim().to_ascii_lowercase().as_str() {
        "right" | "rbutton" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        "middle" | "mbutton" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    };
    let make_mi = |flag| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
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
            std::thread::sleep(Duration::from_millis(18));
            send_inputs(&[make_mi(down_flag), make_mi(up_flag)]);
        }
    }
}

pub fn toggle_master_mute() {
    send_vk_tap(0xAD); // VK_VOLUME_MUTE
    play_beep_async(650, 40);
}

pub fn launch_target(target: &str) -> Result<(), String> {
    let clean = target.trim();
    if clean.is_empty() {
        return Err("Target path or URL is empty.".to_string());
    }
    let h_target = HSTRING::from(clean);
    let res = unsafe { ShellExecuteW(None, w!("open"), &h_target, None, None, SW_SHOWNORMAL) };
    if (res.0 as isize) <= 32 {
        play_beep_async(400, 90);
        Err(format!("Failed to launch '{clean}' (code {}).", res.0 as isize))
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
