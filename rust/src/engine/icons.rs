use crate::config::AppConfig;
use image::RgbaImage;
use std::collections::VecDeque;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ,
};
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetClassLongPtrW, GetIconInfo, PrivateExtractIconsW, SendMessageTimeoutW,
    GCLP_HICON, GCLP_HICONSM, HICON, ICONINFO, ICON_BIG, ICON_SMALL2, SMTO_ABORTIFHUNG, WM_GETICON,
};

pub fn extract_exe_icon_to_png(exe_path: &Path, out_png: &Path) -> bool {
    if !exe_path.exists() {
        return false;
    }
    let Some(path_str) = exe_path.to_str() else {
        return false;
    };
    unsafe {
        let h_path = HSTRING::from(path_str);
        let mut path_buf = [0u16; 260];
        for (i, u) in path_str.encode_utf16().take(259).enumerate() {
            path_buf[i] = u;
        }
        let mut hicons = [HICON::default(); 1];
        let mut icon_ids = [0u32; 1];
        let extracted = PrivateExtractIconsW(
            &path_buf,
            0,
            48,
            48,
            Some(&mut hicons),
            Some(icon_ids.as_mut_ptr()),
            0,
        );
        let mut hicon = if extracted > 0 && !hicons[0].0.is_null() {
            hicons[0]
        } else {
            HICON::default()
        };

        if hicon.0.is_null() {
            let mut shfi = SHFILEINFOW::default();
            let ok = SHGetFileInfoW(
                &h_path,
                windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut shfi),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if ok != 0 && !shfi.hIcon.0.is_null() {
                hicon = shfi.hIcon;
            }
        }
        if hicon.0.is_null() {
            return false;
        }

        let saved = hicon_to_png(hicon, out_png);
        let _ = DestroyIcon(hicon);
        saved
    }
}

/// Fallback: extracts an icon directly from an open window handle (`WM_GETICON` / `GCLP_HICON`).
pub fn extract_window_icon_to_png(hwnd: HWND, out_png: &Path) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        let mut raw_icon: usize = 0;
        for icon_type in [ICON_BIG, ICON_SMALL2] {
            let mut res: usize = 0;
            let ok = SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(icon_type as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                150,
                Some(&mut res),
            );
            if ok.0 != 0 && res != 0 {
                raw_icon = res;
                break;
            }
        }
        if raw_icon == 0 {
            let v = GetClassLongPtrW(hwnd, GCLP_HICON);
            if v != 0 {
                raw_icon = v;
            } else {
                raw_icon = GetClassLongPtrW(hwnd, GCLP_HICONSM);
            }
        }
        if raw_icon == 0 {
            return false;
        }
        // Do NOT DestroyIcon on shared window/class icons.
        hicon_to_png(HICON(raw_icon as *mut _), out_png)
    }
}

/// Attempts to locate an executable via Windows `App Paths` registry keys.
pub fn resolve_app_path_from_registry(exe_name: &str) -> Option<String> {
    let mut clean = exe_name.trim().to_string();
    if clean.is_empty() {
        return None;
    }
    if !clean.to_ascii_lowercase().ends_with(".exe") {
        clean.push_str(".exe");
    }
    let sub = format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{clean}");
    let h_sub = HSTRING::from(&sub);
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(hive, &h_sub, 0, KEY_READ, &mut hkey).is_ok() {
                let mut buf = vec![0u8; 1024];
                let mut len = buf.len() as u32;
                let res = RegQueryValueExW(
                    hkey,
                    None,
                    None,
                    None,
                    Some(buf.as_mut_ptr()),
                    Some(&mut len),
                );
                let _ = RegCloseKey(hkey);
                if res.is_ok() && len >= 2 {
                    let u16s = std::slice::from_raw_parts(
                        buf.as_ptr() as *const u16,
                        (len as usize) / 2,
                    );
                    let end = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
                    let s = String::from_utf16_lossy(&u16s[..end])
                        .trim()
                        .trim_matches('"')
                        .to_string();
                    if !s.is_empty() && Path::new(&s).exists() {
                        return Some(s);
                    }
                }
            }
        }
    }
    None
}

/// Ensures every non-default profile with a resolvable executable has a cached PNG icon.
pub fn ensure_all_profile_icons(config: &AppConfig, icons_dir: &Path) {
    let _ = std::fs::create_dir_all(icons_dir);
    for summary in config.profile_summaries() {
        if summary.is_default {
            continue;
        }
        let target_png = icons_dir.join(format!("{}.png", summary.key));
        if target_png.exists() {
            continue;
        }
        for raw_exe in summary.target_exe.split([',', ';', '|']) {
            let tok = raw_exe.trim();
            if tok.is_empty() {
                continue;
            }
            let p = Path::new(tok);
            if p.exists() && extract_exe_icon_to_png(p, &target_png) {
                break;
            }
            if let Some(found) = resolve_app_path_from_registry(tok) {
                if extract_exe_icon_to_png(Path::new(&found), &target_png) {
                    break;
                }
            }
            // Check stem.png already cached by running app scan
            let stem = tok
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or(tok)
                .strip_suffix(".exe")
                .or_else(|| tok.rsplit(['\\', '/']).next().unwrap_or(tok).strip_suffix(".EXE"))
                .unwrap_or(tok);
            let stem_png = icons_dir.join(format!("{stem}.png"));
            if stem_png.exists() && stem_png != target_png {
                let _ = std::fs::copy(&stem_png, &target_png);
                break;
            }
        }
    }
}

unsafe fn hicon_to_png(hicon: HICON, out_png: &Path) -> bool {
    let mut ii = ICONINFO::default();
    if GetIconInfo(hicon, &mut ii).is_err() {
        return false;
    }
    let hbm_color: HBITMAP = ii.hbmColor;
    let hbm_mask: HBITMAP = ii.hbmMask;
    if hbm_color.0.is_null() {
        if !hbm_mask.0.is_null() {
            let _ = DeleteObject(hbm_mask);
        }
        return false;
    }

    let hdc: HDC = GetDC(None);
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let res = GetDIBits(hdc, hbm_color, 0, 0, None, &mut bi, DIB_RGB_COLORS);
    if res == 0 || bi.bmiHeader.biWidth <= 0 || bi.bmiHeader.biHeight == 0 {
        let _ = ReleaseDC(None, hdc);
        let _ = DeleteObject(hbm_color);
        if !hbm_mask.0.is_null() {
            let _ = DeleteObject(hbm_mask);
        }
        return false;
    }

    let w = bi.bmiHeader.biWidth as u32;
    let h = bi.bmiHeader.biHeight.unsigned_abs();
    bi.bmiHeader.biHeight = -(h as i32); // top-down
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB.0;

    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let got = GetDIBits(
        hdc,
        hbm_color,
        0,
        h,
        Some(bgra.as_mut_ptr() as *mut _),
        &mut bi,
        DIB_RGB_COLORS,
    );

    let has_alpha = bgra.chunks_exact(4).any(|p| p[3] != 0);
    let mut mask_bgra = Vec::new();
    if !has_alpha && !hbm_mask.0.is_null() {
        mask_bgra.resize((w * h * 4) as usize, 0u8);
        let mut bi_mask = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let _ = GetDIBits(
            hdc,
            hbm_mask,
            0,
            h,
            Some(mask_bgra.as_mut_ptr() as *mut _),
            &mut bi_mask,
            DIB_RGB_COLORS,
        );
    }

    let _ = ReleaseDC(None, hdc);
    let _ = DeleteObject(hbm_color);
    if !hbm_mask.0.is_null() {
        let _ = DeleteObject(hbm_mask);
    }
    if got == 0 {
        return false;
    }

    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for (i, (src, dst)) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)).enumerate() {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        if has_alpha {
            dst[3] = src[3];
        } else if !mask_bgra.is_empty() {
            // In AND mask, white (0xFF) = transparent pixel, black (0x00) = opaque pixel.
            let m = mask_bgra[i * 4];
            dst[3] = if m > 127 { 0 } else { 255 };
        } else {
            dst[3] = 255;
        }
    }

    clean_white_corners(&mut rgba, w as usize, h as usize);

    if let Some(parent) = out_png.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Some(img) = RgbaImage::from_raw(w, h, rgba) else {
        return false;
    };
    img.save(out_png).is_ok()
}

fn clean_white_corners(rgba: &mut [u8], w: usize, h: usize) {
    if w < 4 || h < 4 || w > 128 || h > 128 {
        return;
    }
    let p0 = &rgba[0..4];
    if p0[3] < 250 || p0[0] < 240 || p0[1] < 240 || p0[2] < 240 {
        return;
    }
    let mut visited = vec![false; w * h];
    let mut queue = VecDeque::new();
    for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
        queue.push_back((x, y));
    }
    let mut steps = 0usize;
    while let Some((x, y)) = queue.pop_front() {
        steps += 1;
        if steps > 1200 {
            break;
        }
        let idx = y * w + x;
        if visited[idx] {
            continue;
        }
        visited[idx] = true;
        let o = idx * 4;
        if rgba[o + 3] == 255 && rgba[o] > 240 && rgba[o + 1] > 240 && rgba[o + 2] > 240 {
            rgba[o + 3] = 0;
            if x > 0 {
                queue.push_back((x - 1, y));
            }
            if x + 1 < w {
                queue.push_back((x + 1, y));
            }
            if y > 0 {
                queue.push_back((x, y - 1));
            }
            if y + 1 < h {
                queue.push_back((x, y + 1));
            }
        }
    }
}
