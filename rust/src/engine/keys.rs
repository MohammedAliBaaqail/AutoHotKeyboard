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
    pub fn matches_modifiers(&self, ctrl: bool, alt: bool, shift: bool, win: bool) -> bool {
        self.ctrl == ctrl && self.alt == alt && self.shift == shift && self.win == win
    }

    pub fn to_human(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.win {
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
        0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0xA3 | 0xA5 | 0x6F | 0x90
    )
}

pub fn parse_remap_modifier_target(target: &str) -> Option<u16> {
    match target.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" | "lctrl" | "lcontrol" => Some(0xA2), // VK_LCONTROL
        "rctrl" | "rcontrol" => Some(0xA3),
        "shift" | "lshift" => Some(0xA0), // VK_LSHIFT
        "rshift" => Some(0xA1),
        "alt" | "lalt" => Some(0xA4), // VK_LMENU
        "ralt" => Some(0xA5),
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
    t.contains('+')
        || t.contains('^')
        || t.contains('!')
        || t.contains('#')
        || t.contains("CapsLock")
        || t.starts_with("Win")
        || t.starts_with("Ctrl")
        || t.starts_with("Alt")
        || t.starts_with("Shift")
}

/// Parses both AHK notation (`^!m`, `^SPACE`, `+F9`, `#s`, `$F8`, `CapsLock & 3`)
/// and human notation (`Ctrl+Alt+Shift+E`, `Ctrl + Shift + A`, `F8`, `CapsLock`).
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

    // Pure AHK notation: leading prefixes ($ * ~ < > ^ ! + #) followed by a key token.
    let has_human_plus = s.contains(" + ") || (s.contains('+') && s.len() > 2 && !s.starts_with('+'));
    let looks_like_ahk = s.starts_with('^')
        || s.starts_with('!')
        || s.starts_with('#')
        || s.starts_with('$')
        || s.starts_with('*')
        || s.starts_with('~')
        || (s.starts_with('+') && !has_human_plus);

    if looks_like_ahk && !has_human_plus {
        while let Some(ch) = s.chars().next() {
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

    // Human-readable notation separated by '+'.
    let mut vk: Option<u16> = None;
    for part in s.split('+') {
        let tok = part.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "win" | "windows" | "meta" | "cmd" | "super" => win = true,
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

    let final_vk = match vk {
        Some(v) => v,
        None if caps => {
            caps = false;
            0x14 // Standalone CapsLock
        }
        None if ctrl => 0xA2,
        None if shift => 0xA0,
        None if alt => 0xA4,
        None if win => 0x5B,
        None => return None,
    };

    Some(HotkeySpec {
        ctrl,
        alt,
        shift,
        win,
        caps,
        vk: final_vk,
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
            '=' => Some(0xBB),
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
        "enter" | "return" => Some(0x0D),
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
        "printscreen" | "prtsc" => Some(0x2C),
        "pause" => Some(0x13),
        "appskey" | "menu" => Some(0x5D),
        "lwin" | "win" => Some(0x5B),
        "rwin" => Some(0x5C),
        "lctrl" | "ctrl" | "control" | "lcontrol" => Some(0xA2),
        "rctrl" | "rcontrol" => Some(0xA3),
        "lshift" | "shift" => Some(0xA0),
        "rshift" => Some(0xA1),
        "lalt" | "alt" | "lmenu" => Some(0xA4),
        "ralt" | "rmenu" => Some(0xA5),
        "volume_mute" | "mute" => Some(0xAD),
        "volume_down" => Some(0xAE),
        "volume_up" => Some(0xAF),
        "media_next" => Some(0xB0),
        "media_prev" => Some(0xB1),
        "media_stop" => Some(0xB2),
        "media_play_pause" => Some(0xB3),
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

        let s7 = parse_hotkey("CapsLock").unwrap();
        assert!(!s7.caps && s7.vk == 0x14);
        assert_eq!(s7.to_human(), "CapsLock");

        assert!(is_shortcut_trigger("Ctrl+Alt+E", "string"));
        assert!(!is_shortcut_trigger("@calc", "string"));
        assert!(is_shortcut_trigger("@calc", "hotkey"));
    }
}
