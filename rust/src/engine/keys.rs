use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HotkeySpec {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub caps: bool,
    pub vk: u16,
}

impl HotkeySpec {
    pub fn matches_modifiers(
        &self,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
        caps: bool,
    ) -> bool {
        self.ctrl == ctrl
            && self.alt == alt
            && self.shift == shift
            && self.win == win
            && self.caps == caps
    }

    /// Requires every modifier set on `self` to be held, while allowing extra modifiers.
    pub fn matches_required_modifiers(
        &self,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
        caps: bool,
    ) -> bool {
        (!self.ctrl || ctrl)
            && (!self.alt || alt)
            && (!self.shift || shift)
            && (!self.win || win)
            && (!self.caps || caps)
    }

    pub fn has_any_modifier(&self) -> bool {
        self.ctrl || self.alt || self.shift || self.win || self.caps
    }

    pub fn to_human(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl && !matches!(self.vk, 0x11 | 0xA2 | 0xA3) {
            parts.push("Ctrl".to_string());
        }
        if self.alt && !matches!(self.vk, 0x12 | 0xA4 | 0xA5) {
            parts.push("Alt".to_string());
        }
        if self.shift && !matches!(self.vk, 0x10 | 0xA0 | 0xA1) {
            parts.push("Shift".to_string());
        }
        if self.win && !matches!(self.vk, 0x5B | 0x5C) {
            parts.push("Win".to_string());
        }
        if self.caps && self.vk != 0x14 {
            parts.push("CapsLock".to_string());
        }
        if self.vk != 0 {
            parts.push(name_from_vk(self.vk));
        }
        parts.join(" + ")
    }
}

impl fmt::Display for HotkeySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_human())
    }
}

pub fn is_modifier_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5
    )
}

pub fn is_extended_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x13 | 0x21..=0x28
            | 0x2C
            | 0x2D
            | 0x2E
            | 0x5B
            | 0x5C
            | 0x5D
            | 0x6F
            | 0x90
            | 0xA3
            | 0xA5
            | 0xAC..=0xB7
    )
}

pub fn parse_remap_modifier_target(target: &str) -> Option<u16> {
    match target.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" | "lctrl" | "lcontrol" => Some(0xA2), // VK_LCONTROL
        "rctrl" | "rcontrol" => Some(0xA3),
        "shift" | "lshift" => Some(0xA0), // VK_LSHIFT
        "rshift" => Some(0xA1),
        "alt" | "lalt" | "lmenu" => Some(0xA4), // VK_LMENU
        "ralt" | "rmenu" => Some(0xA5),
        "win" | "lwin" => Some(0x5B),
        "rwin" => Some(0x5C),
        _ => None,
    }
}

/// Normalizes a mouse button/wheel name to canonical form (`"Left"`, `"Right"`, `"Middle"`,
/// `"XButton1"`, `"XButton2"`, `"WheelUp"`, `"WheelDown"`).
pub fn mouse_button_from_name(raw: &str) -> Option<&'static str> {
    match raw
        .trim()
        .trim_matches(|c| c == '{' || c == '}')
        .to_ascii_lowercase()
        .as_str()
    {
        "lbutton" | "left" | "leftclick" | "lmb" => Some("Left"),
        "rbutton" | "right" | "rightclick" | "rmb" => Some("Right"),
        "mbutton" | "middle" | "middleclick" | "mmb" => Some("Middle"),
        "xbutton1" | "x1" | "xb1" | "mouse4" | "backbutton" => Some("XButton1"),
        "xbutton2" | "x2" | "xb2" | "mouse5" | "forwardbutton" => Some("XButton2"),
        "wheelup" | "mwheelup" | "scrollup" => Some("WheelUp"),
        "wheeldown" | "mwheeldown" | "scrolldown" => Some("WheelDown"),
        _ => None,
    }
}

pub fn is_shortcut_trigger(trigger: &str, trigger_type: &str) -> bool {
    let t = trigger.trim();
    if t.is_empty() {
        return false;
    }
    let tt = trigger_type.trim().to_ascii_lowercase();
    if tt == "hotkey" || tt == "shortcut" {
        return true;
    }
    let low = t.to_ascii_lowercase();
    t.contains('+')
        || t.contains('^')
        || t.contains('!')
        || t.contains('#')
        || low.contains("capslock")
        || low.contains("win")
        || low.contains("ctrl")
        || low.contains("alt")
        || low.contains("shift")
        || low.contains("meta")
}

fn is_named_modifier(tok: &str) -> bool {
    matches!(
        tok.trim().to_ascii_lowercase().as_str(),
        "ctrl"
            | "control"
            | "lctrl"
            | "lcontrol"
            | "rctrl"
            | "rcontrol"
            | "alt"
            | "lalt"
            | "lmenu"
            | "ralt"
            | "rmenu"
            | "shift"
            | "lshift"
            | "rshift"
            | "win"
            | "lwin"
            | "rwin"
            | "windows"
            | "meta"
            | "cmd"
            | "super"
            | "capslock"
            | "caps"
    )
}

fn is_ahk_prefix_char(ch: char) -> bool {
    matches!(ch, '^' | '!' | '#' | '+' | '$' | '*' | '~' | '<' | '>')
}

/// Parses both AHK notation (`^!m`, `^+a`, `^!+s`, `^SPACE`, `+F9`, `#s`, `$F8`, `CapsLock & 3`)
/// and human notation (`Ctrl+Alt+Shift+E`, `Ctrl + Shift + A`, `F8`, `CapsLock`, `Ctrl + +`).
pub fn parse_hotkey(raw: &str) -> Option<HotkeySpec> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }

    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut caps = false;

    // Handle "CapsLock & X" custom combinations (with optional leading AHK mods).
    if let Some(pos) = s.find('&') {
        let left = s[..pos].trim();
        let right = s[pos + 1..].trim();
        let mut l = left;
        while let Some(ch) = l.chars().next() {
            match ch {
                '^' => ctrl = true,
                '!' => alt = true,
                '+' => shift = true,
                '#' => win = true,
                '$' | '*' | '~' | '<' | '>' => {}
                _ => break,
            }
            l = &l[ch.len_utf8()..];
        }
        if l.trim().eq_ignore_ascii_case("capslock") || l.trim().eq_ignore_ascii_case("caps") {
            caps = true;
        }
        let vk = vk_from_name(right)?;
        return Some(HotkeySpec {
            ctrl,
            alt,
            shift,
            win,
            caps,
            vk,
        });
    }

    // Decide between pure AHK prefix notation vs human '+' separated notation.
    // AHK strings like `^+a`, `^!+s`, `#!+d`, `$^+c`, `*+F1` start with prefix chars
    // and never contain " + ".
    let starts_with_ahk_mod = s.chars().next().map(is_ahk_prefix_char).unwrap_or(false);
    let has_spaced_plus = s.contains(" + ");
    let first_tok_is_named_mod = s
        .split('+')
        .next()
        .map(is_named_modifier)
        .unwrap_or(false);

    if starts_with_ahk_mod && !has_spaced_plus && !first_tok_is_named_mod {
        // Standalone "+" key
        if s == "+" {
            return Some(HotkeySpec {
                ctrl: false,
                alt: false,
                shift: false,
                win: false,
                caps: false,
                vk: 0xBB, // VK_OEM_PLUS
            });
        }
        while let Some(ch) = s.chars().next() {
            // If only one char remains, treat it as the key (so `^+` parses as Ctrl + '+').
            if s.len() == ch.len_utf8() {
                break;
            }
            match ch {
                '^' => ctrl = true,
                '!' => alt = true,
                '+' => shift = true,
                '#' => win = true,
                '$' | '*' | '~' | '<' | '>' => {}
                _ => break,
            }
            s = &s[ch.len_utf8()..];
        }
        let key_tok = s.trim().trim_matches(|c| c == '{' || c == '}');
        if key_tok.is_empty() {
            return None;
        }
        let vk = vk_from_name(key_tok)?;
        return Some(HotkeySpec {
            ctrl,
            alt,
            shift,
            win,
            caps,
            vk,
        });
    }

    // Check for trailing literal '+' key in human notation, e.g. "Ctrl + +" or "Ctrl++"
    let (body, trailing_plus_key) = if s == "+" {
        ("", true)
    } else if let Some(stripped) = s.strip_suffix(" + +") {
        (stripped, true)
    } else if let Some(stripped) = s.strip_suffix("++") {
        (stripped, true)
    } else {
        (s, false)
    };

    let mut vk: Option<u16> = if trailing_plus_key { Some(0xBB) } else { None };
    let mut mod_vk_fallback: Option<u16> = None;
    let mut token_count = usize::from(trailing_plus_key);

    for part in body.split('+') {
        let tok = part.trim();
        if tok.is_empty() {
            continue;
        }
        token_count += 1;
        match tok.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "lctrl" | "lcontrol" => {
                ctrl = true;
                if mod_vk_fallback.is_none() {
                    mod_vk_fallback = Some(0xA2);
                }
            }
            "rctrl" | "rcontrol" => {
                ctrl = true;
                if mod_vk_fallback.is_none() {
                    mod_vk_fallback = Some(0xA3);
                }
            }
            "alt" | "lalt" | "lmenu" => {
                alt = true;
                if mod_vk_fallback.is_none() {
                    mod_vk_fallback = Some(0xA4);
                }
            }
            "ralt" | "rmenu" => {
                alt = true;
                if mod_vk_fallback.is_none() {
                    mod_vk_fallback = Some(0xA5);
                }
            }
            "shift" | "lshift" => {
                shift = true;
                if mod_vk_fallback.is_none() {
                    mod_vk_fallback = Some(0xA0);
                }
            }
            "rshift" => {
                shift = true;
                if mod_vk_fallback.is_none() {
                    mod_vk_fallback = Some(0xA1);
                }
            }
            "win" | "lwin" | "windows" | "meta" | "cmd" | "super" => {
                win = true;
                if mod_vk_fallback.is_none() {
                    mod_vk_fallback = Some(0x5B);
                }
            }
            "rwin" => {
                win = true;
                if mod_vk_fallback.is_none() {
                    mod_vk_fallback = Some(0x5C);
                }
            }
            "capslock" | "caps" => {
                if vk.is_none() {
                    caps = true;
                }
            }
            _ => {
                vk = vk_from_name(tok);
            }
        }
    }

    // Standalone modifier (e.g., "Ctrl", "Shift", "RAlt", "CapsLock"):
    // leave the matching modifier bool FALSE so `to_human()` does not double it
    // and `send_hotkey_combo` presses it once.
    if vk.is_none() {
        if caps && token_count == 1 && !ctrl && !alt && !shift && !win {
            return Some(HotkeySpec {
                ctrl: false,
                alt: false,
                shift: false,
                win: false,
                caps: false,
                vk: 0x14,
            });
        }
        if let Some(mvk) = mod_vk_fallback {
            if token_count == 1 {
                return Some(HotkeySpec {
                    ctrl: false,
                    alt: false,
                    shift: false,
                    win: false,
                    caps: false,
                    vk: mvk,
                });
            }
            // Multi-modifier without main key: clear the chosen vk's own flag.
            let final_ctrl = ctrl && !matches!(mvk, 0xA2 | 0xA3);
            let final_alt = alt && !matches!(mvk, 0xA4 | 0xA5);
            let final_shift = shift && !matches!(mvk, 0xA0 | 0xA1);
            let final_win = win && !matches!(mvk, 0x5B | 0x5C);
            return Some(HotkeySpec {
                ctrl: final_ctrl,
                alt: final_alt,
                shift: final_shift,
                win: final_win,
                caps,
                vk: mvk,
            });
        }
        return None;
    }

    Some(HotkeySpec {
        ctrl,
        alt,
        shift,
        win,
        caps,
        vk: vk?,
    })
}

pub fn format_hotkey_human(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(spec) = parse_hotkey(trimmed) {
        spec.to_human()
    } else {
        trimmed.to_string()
    }
}

pub fn vk_from_name(name: &str) -> Option<u16> {
    let clean = name.trim().trim_matches(|c| c == '{' || c == '}');
    if clean.is_empty() {
        return None;
    }
    if clean.len() == 1 {
        let ch = clean.chars().next()?.to_ascii_uppercase();
        if ch.is_ascii_alphanumeric() {
            return Some(ch as u16);
        }
        return match ch {
            ';' => Some(0xBA),
            '=' | '+' => Some(0xBB),
            ',' => Some(0xBC),
            '-' => Some(0xBD),
            '.' => Some(0xBE),
            '/' => Some(0xBF),
            '`' => Some(0xC0),
            '[' => Some(0xDB),
            '\\' => Some(0xDC),
            ']' => Some(0xDD),
            '\'' => Some(0xDE),
            _ => None,
        };
    }

    let low = clean.to_ascii_lowercase();
    if let Some(hex) = low.strip_prefix("vk_").or_else(|| low.strip_prefix("vk")) {
        if (hex.len() == 2 || hex.len() == 1) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Ok(v) = u16::from_str_radix(hex, 16) {
                if v > 0 && v <= 0xFE {
                    return Some(v);
                }
            }
        }
    }
    if let Some(num_str) = low.strip_prefix('f') {
        if let Ok(n) = num_str.parse::<u16>() {
            if (1..=24).contains(&n) {
                return Some(0x6F + n);
            }
        }
    }
    if let Some(num_str) = low.strip_prefix("numpad") {
        if let Ok(n) = num_str.parse::<u16>() {
            if n <= 9 {
                return Some(0x60 + n);
            }
        }
    }

    match low.as_str() {
        "space" => Some(0x20),
        "enter" | "return" | "numpadenter" => Some(0x0D),
        "tab" => Some(0x09),
        "esc" | "escape" => Some(0x1B),
        "backspace" | "bs" | "back" => Some(0x08),
        "delete" | "del" => Some(0x2E),
        "insert" | "ins" => Some(0x2D),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pgup" | "pageup" | "prior" => Some(0x21),
        "pgdn" | "pagedown" | "next" => Some(0x22),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "capslock" | "caps" => Some(0x14),
        "numlock" => Some(0x90),
        "scrolllock" => Some(0x91),
        "printscreen" | "prtsc" | "printscr" | "snapshot" => Some(0x2C),
        "pause" | "break" => Some(0x13),
        "appskey" | "menu" => Some(0x5D),
        "lwin" | "win" => Some(0x5B),
        "rwin" => Some(0x5C),
        "lctrl" | "ctrl" | "control" | "lcontrol" => Some(0xA2),
        "rctrl" | "rcontrol" => Some(0xA3),
        "lshift" | "shift" => Some(0xA0),
        "rshift" => Some(0xA1),
        "lalt" | "alt" | "lmenu" => Some(0xA4),
        "ralt" | "rmenu" => Some(0xA5),
        "numpadmult" | "numpadmultiply" | "multiply" => Some(0x6A),
        "numpadadd" | "add" => Some(0x6B),
        "numpadsub" | "numpadsubtract" | "subtract" => Some(0x6D),
        "numpaddot" | "numpaddecimal" | "decimal" => Some(0x6E),
        "numpaddiv" | "numpaddivide" | "divide" => Some(0x6F),
        "volume_mute" | "volumemute" | "mute" | "muteaudio" => Some(0xAD),
        "volume_down" | "volumedown" => Some(0xAE),
        "volume_up" | "volumeup" => Some(0xAF),
        "media_next" | "medianext" => Some(0xB0),
        "media_prev" | "mediaprev" => Some(0xB1),
        "media_stop" | "mediastop" => Some(0xB2),
        "media_play_pause" | "mediaplaypause" => Some(0xB3),
        "browser_back" | "browserback" => Some(0xA6),
        "browser_forward" | "browserforward" => Some(0xA7),
        "browser_refresh" | "browserrefresh" => Some(0xA8),
        "browser_stop" | "browserstop" => Some(0xA9),
        "browser_search" | "browsersearch" => Some(0xAA),
        "browser_favorites" | "browserfavorites" => Some(0xAB),
        "browser_home" | "browserhome" => Some(0xAC),
        "launch_mail" | "launchmail" => Some(0xB4),
        "launch_media" | "launchmedia" => Some(0xB5),
        "launch_app1" | "launchapp1" => Some(0xB6),
        "launch_app2" | "launchapp2" => Some(0xB7),
        "sleep" => Some(0x5F),
        _ => None,
    }
}

pub fn name_from_vk(vk: u16) -> String {
    if (0x41..=0x5A).contains(&vk) || (0x30..=0x39).contains(&vk) {
        return (vk as u8 as char).to_string();
    }
    if (0x70..=0x87).contains(&vk) {
        return format!("F{}", vk - 0x6F);
    }
    if (0x60..=0x69).contains(&vk) {
        return format!("Numpad{}", vk - 0x60);
    }
    match vk {
        0x20 => "Space",
        0x0D => "Enter",
        0x09 => "Tab",
        0x1B => "Esc",
        0x08 => "Backspace",
        0x2E => "Delete",
        0x2D => "Insert",
        0x24 => "Home",
        0x23 => "End",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x14 => "CapsLock",
        0x90 => "NumLock",
        0x91 => "ScrollLock",
        0x2C => "PrintScreen",
        0x13 => "Pause",
        0x5D => "Menu",
        0x5B => "LWin",
        0x5C => "RWin",
        0x11 | 0xA2 | 0xA3 => "Ctrl",
        0x10 | 0xA0 | 0xA1 => "Shift",
        0x12 | 0xA4 | 0xA5 => "Alt",
        0x6A => "NumpadMult",
        0x6B => "NumpadAdd",
        0x6D => "NumpadSub",
        0x6E => "NumpadDot",
        0x6F => "NumpadDiv",
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        0xDB => "[",
        0xDC => "\\",
        0xDD => "]",
        0xDE => "'",
        0xAD => "VolumeMute",
        0xAE => "VolumeDown",
        0xAF => "VolumeUp",
        0xB0 => "MediaNext",
        0xB1 => "MediaPrev",
        0xB2 => "MediaStop",
        0xB3 => "MediaPlayPause",
        0xA6 => "Browser_Back",
        0xA7 => "Browser_Forward",
        0xA8 => "Browser_Refresh",
        0xAC => "Browser_Home",
        0xB4 => "Launch_Mail",
        0xB5 => "Launch_Media",
        0xB6 => "Launch_App1",
        0xB7 => "Launch_App2",
        0x5F => "Sleep",
        _ => return format!("VK_{vk:02X}"),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ahk_and_human_hotkeys() {
        let s1 = parse_hotkey("^!m").unwrap();
        assert!(s1.ctrl && s1.alt && !s1.shift && !s1.win && s1.vk == b'M' as u16);
        assert_eq!(s1.to_human(), "Ctrl + Alt + M");

        let s_cs = parse_hotkey("^+a").unwrap();
        assert!(s_cs.ctrl && !s_cs.alt && s_cs.shift && !s_cs.win && s_cs.vk == b'A' as u16);

        let s_cas = parse_hotkey("^!+s").unwrap();
        assert!(s_cas.ctrl && s_cas.alt && s_cas.shift && !s_cas.win && s_cas.vk == b'S' as u16);

        let s_was = parse_hotkey("#!+d").unwrap();
        assert!(!s_was.ctrl && s_was.alt && s_was.shift && s_was.win && s_was.vk == b'D' as u16);

        let s2 = parse_hotkey("^SPACE").unwrap();
        assert!(s2.ctrl && !s2.alt && s2.vk == 0x20);
        assert_eq!(s2.to_human(), "Ctrl + Space");

        let s3 = parse_hotkey("Ctrl+Alt+Shift+E").unwrap();
        assert!(s3.ctrl && s3.alt && s3.shift && !s3.win && s3.vk == b'E' as u16);

        let s4 = parse_hotkey("+F9").unwrap();
        assert!(s4.shift && s4.vk == 0x78);

        let s5 = parse_hotkey("#s").unwrap();
        assert!(s5.win && s5.vk == b'S' as u16);

        let s6 = parse_hotkey("CapsLock & 3").unwrap();
        assert!(s6.caps && s6.vk == b'3' as u16);
        assert!(s6.matches_modifiers(false, false, false, false, true));
        assert!(!s6.matches_modifiers(false, false, false, false, false));

        let s7 = parse_hotkey("CapsLock").unwrap();
        assert!(!s7.caps && s7.vk == 0x14);
        assert_eq!(s7.to_human(), "CapsLock");

        // Standalone modifiers must not double up
        let sm_c = parse_hotkey("Ctrl").unwrap();
        assert!(!sm_c.ctrl && sm_c.vk == 0xA2);
        assert_eq!(sm_c.to_human(), "Ctrl");

        let sm_s = parse_hotkey("Shift").unwrap();
        assert!(!sm_s.shift && sm_s.vk == 0xA0);
        assert_eq!(sm_s.to_human(), "Shift");

        let sm_a = parse_hotkey("Alt").unwrap();
        assert!(!sm_a.alt && sm_a.vk == 0xA4);
        assert_eq!(sm_a.to_human(), "Alt");

        // Round-trip media/volume/numpad/browser/VK_XX
        for vk in [0xAD, 0xAE, 0xAF, 0xB0, 0xB1, 0xB2, 0xB3, 0x6A, 0x6B, 0x6D, 0x6E, 0x6F, 0xA6] {
            let name = name_from_vk(vk);
            assert_eq!(vk_from_name(&name), Some(vk), "roundtrip failed for {name}");
        }
        assert_eq!(vk_from_name("volume_up"), Some(0xAF));
        assert_eq!(vk_from_name("media_play_pause"), Some(0xB3));
        assert_eq!(vk_from_name("VK_5A"), Some(0x5A));
        assert_eq!(mouse_button_from_name("X1"), Some("XButton1"));
        assert_eq!(mouse_button_from_name("xbutton2"), Some("XButton2"));

        assert!(is_shortcut_trigger("Ctrl+Alt+E", "string"));
        assert!(is_shortcut_trigger("meta+k", "string"));
        assert!(!is_shortcut_trigger("@calc", "string"));
        assert!(is_shortcut_trigger("@calc", "hotkey"));
    }
}
