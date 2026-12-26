use crate::engine::window_monitor::find_main_window_hwnd;
use crate::engine::EngineEvent;
use crossbeam_channel::Sender;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDC,
    GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    CLEARTYPE_QUALITY, DIB_RGB_COLORS, DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FW_SEMIBOLD, MONITORINFO, MONITOR_DEFAULTTONEAREST, TRANSPARENT,
};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, ShellExecuteW, Shell_NotifyIconW, FOS_FORCEFILESYSTEM,
    FOS_PICKFOLDERS, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    SetTimer, ShowWindow, TrackPopupMenu, TranslateMessage, UpdateLayeredWindow, CS_HREDRAW,
    CS_VREDRAW, HICON, IDC_ARROW, LR_DEFAULTCOLOR, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, MSG, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    ULW_ALPHA, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const WM_TRAY_ICON: u32 = WM_APP + 1;
const WM_SHOW_OSD: u32 = WM_APP + 2;
const WM_SYNC_TRAY: u32 = WM_APP + 3;
const WM_QUIT_TRAY: u32 = WM_APP + 4;

const TIMER_HIDE_OSD: usize = 77;
const TRAY_UID: u32 = 1001;

const IDM_SHOW: usize = 2001;
const IDM_TOGGLE_ENABLED: usize = 2002;
const IDM_TOGGLE_LOCK: usize = 2003;
const IDM_STARTUP: usize = 2004;
const IDM_RESTART_ADMIN: usize = 2005;
const IDM_VIEW_LOG: usize = 2006;
const IDM_EXIT: usize = 2007;

#[derive(Debug, Clone)]
pub struct OsdRequest {
    pub profile_name: String,
    pub icon_path: Option<PathBuf>,
    pub bg_rgb: [u8; 3],
    pub accent_rgb: [u8; 3],
    pub text_rgb: [u8; 3],
    pub radius: f32,
    /// `"both"` | `"icon"` | `"text"` | `"off"`
    pub mode: String,
}

#[derive(Clone)]
pub struct TrayOsdHandle {
    tray_hwnd: Arc<AtomicIsize>,
    osd_hwnd: Arc<AtomicIsize>,
    main_hwnd: Arc<AtomicIsize>,
    enabled: Arc<AtomicBool>,
    locked: Arc<AtomicBool>,
    pending_osd: Arc<Mutex<Option<OsdRequest>>>,
    debug_log_path: Arc<Mutex<Option<PathBuf>>>,
    ui_ctx: Arc<Mutex<Option<egui::Context>>>,
    own_pid: u32,
}

impl TrayOsdHandle {
    pub fn set_main_hwnd(&self, hwnd: isize) {
        self.main_hwnd.store(hwnd, Ordering::Relaxed);
    }

    pub fn set_debug_log_path(&self, path: PathBuf) {
        *self.debug_log_path.lock() = Some(path);
    }

    pub fn set_ui_context(&self, ctx: egui::Context) {
        *self.ui_ctx.lock() = Some(ctx);
    }

    fn wake_ui(&self) {
        if let Some(ctx) = self.ui_ctx.lock().as_ref() {
            ctx.request_repaint();
        }
    }

    pub fn show_main_window(&self) {
        let mut h = self.main_hwnd.load(Ordering::Relaxed);
        if h == 0 {
            if let Some(found) = find_main_window_hwnd(self.own_pid) {
                h = found.0 as isize;
                self.main_hwnd.store(h, Ordering::Relaxed);
            }
        }
        if h != 0 {
            unsafe {
                let hwnd = HWND(h as *mut _);
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
        self.wake_ui();
    }

    pub fn hide_main_window(&self) {
        let mut h = self.main_hwnd.load(Ordering::Relaxed);
        if h == 0 {
            if let Some(found) = find_main_window_hwnd(self.own_pid) {
                h = found.0 as isize;
                self.main_hwnd.store(h, Ordering::Relaxed);
            }
        }
        if h != 0 {
            unsafe {
                let _ = ShowWindow(HWND(h as *mut _), SW_HIDE);
            }
        }
    }

    pub fn sync_state(&self, enabled: bool, locked: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        self.locked.store(locked, Ordering::Relaxed);
        let h = self.tray_hwnd.load(Ordering::Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(HWND(h as *mut _), WM_SYNC_TRAY, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn show_osd(&self, req: OsdRequest) {
        if req.mode.eq_ignore_ascii_case("off") {
            return;
        }
        *self.pending_osd.lock() = Some(req);
        let h = self.tray_hwnd.load(Ordering::Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(HWND(h as *mut _), WM_SHOW_OSD, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn shutdown(&self) {
        let h = self.tray_hwnd.load(Ordering::Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(HWND(h as *mut _), WM_QUIT_TRAY, WPARAM(0), LPARAM(0));
            }
        }
    }
}

struct TrayContext {
    event_tx: Sender<EngineEvent>,
    handle: TrayOsdHandle,
    tray_icon: isize,
}

unsafe extern "system" fn osd_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

static TRAY_CTX: Mutex<Option<TrayContext>> = Mutex::new(None);

pub fn spawn_tray_and_osd(
    event_tx: Sender<EngineEvent>,
    enabled: bool,
    locked: bool,
) -> TrayOsdHandle {
    let handle = TrayOsdHandle {
        tray_hwnd: Arc::new(AtomicIsize::new(0)),
        osd_hwnd: Arc::new(AtomicIsize::new(0)),
        main_hwnd: Arc::new(AtomicIsize::new(0)),
        enabled: Arc::new(AtomicBool::new(enabled)),
        locked: Arc::new(AtomicBool::new(locked)),
        pending_osd: Arc::new(Mutex::new(None)),
        debug_log_path: Arc::new(Mutex::new(None)),
        ui_ctx: Arc::new(Mutex::new(None)),
        own_pid: std::process::id(),
    };

    let h_clone = handle.clone();
    let _ = std::thread::Builder::new()
        .name("ahk-tray-osd".into())
        .spawn(move || unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();

            let tray_cls = w!("AutoHotKeyboardTrayClass");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinst,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: tray_cls,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let osd_cls = w!("AutoHotKeyboardOsdClass");
            let wc_osd = WNDCLASSW {
                lpfnWndProc: Some(osd_wnd_proc),
                hInstance: hinst,
                lpszClassName: osd_cls,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc_osd);

            let Ok(tray_hwnd) = CreateWindowExW(
                Default::default(),
                tray_cls,
                w!("AutoHotKeyboardTray"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                hinst,
                None,
            ) else {
                return;
            };

            let Ok(osd_hwnd) = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW,
                osd_cls,
                w!("AutoHotKeyboardOSD"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                hinst,
                None,
            ) else {
                let _ = DestroyWindow(tray_hwnd);
                return;
            };

            let tray_icon = create_embedded_tray_icon();
            h_clone.tray_hwnd.store(tray_hwnd.0 as isize, Ordering::Relaxed);
            h_clone.osd_hwnd.store(osd_hwnd.0 as isize, Ordering::Relaxed);

            *TRAY_CTX.lock() = Some(TrayContext {
                event_tx,
                handle: h_clone.clone(),
                tray_icon: tray_icon.0 as isize,
            });

            add_tray_icon(tray_hwnd, tray_icon, enabled, locked);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            remove_tray_icon(tray_hwnd);
            if !tray_icon.0.is_null() {
                let _ = DestroyIcon(tray_icon);
            }
            let _ = DestroyWindow(osd_hwnd);
            *TRAY_CTX.lock() = None;
        });

    handle
}

unsafe fn create_embedded_tray_icon() -> HICON {
    let bytes = include_bytes!("../../assets/app-icon.png");
    let Ok(img) = image::load_from_memory(bytes) else {
        return HICON::default();
    };
    let mut buf = Vec::new();
    let resized = img.resize_exact(32, 32, image::imageops::FilterType::Lanczos3);
    let mut cur = std::io::Cursor::new(&mut buf);
    if resized.write_to(&mut cur, image::ImageFormat::Png).is_err() {
        return HICON::default();
    }
    CreateIconFromResourceEx(&buf, true, 0x0003_0000, 32, 32, LR_DEFAULTCOLOR).unwrap_or_default()
}

fn fill_tip(dst: &mut [u16; 128], text: &str) {
    dst.fill(0);
    for (i, unit) in text.encode_utf16().take(127).enumerate() {
        dst[i] = unit;
    }
}

unsafe fn add_tray_icon(hwnd: HWND, hicon: HICON, enabled: bool, locked: bool) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: hicon,
        ..Default::default()
    };
    let status = if !enabled {
        "Suspended"
    } else if locked {
        "Active (Profile Locked)"
    } else {
        "Active"
    };
    fill_tip(&mut nid.szTip, &format!("AutoHotKeyboard — {status}"));
    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn update_tray_tip(hwnd: HWND, hicon: HICON, enabled: bool, locked: bool) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_ICON | NIF_TIP,
        hIcon: hicon,
        ..Default::default()
    };
    let status = if !enabled {
        "Suspended"
    } else if locked {
        "Active (Profile Locked)"
    } else {
        "Active"
    };
    fill_tip(&mut nid.szTip, &format!("AutoHotKeyboard — {status}"));
    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_ICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                let info = TRAY_CTX
                    .lock()
                    .as_ref()
                    .map(|c| (c.event_tx.clone(), c.handle.clone()));
                if let Some((tx, handle)) = info {
                    handle.show_main_window();
                    let _ = tx.send(EngineEvent::TrayToggleWindow);
                    handle.wake_ui();
                }
            } else if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            let ctx_tx = TRAY_CTX
                .lock()
                .as_ref()
                .map(|c| (c.event_tx.clone(), c.handle.clone()));
            if let Some((tx, handle)) = ctx_tx {
                match cmd {
                    IDM_SHOW => {
                        handle.show_main_window();
                        let _ = tx.send(EngineEvent::TrayToggleWindow);
                        handle.wake_ui();
                    }
                    IDM_TOGGLE_ENABLED => {
                        let _ = tx.send(EngineEvent::TrayToggleEngine);
                        handle.wake_ui();
                    }
                    IDM_TOGGLE_LOCK => {
                        let _ = tx.send(EngineEvent::TrayToggleLock);
                        handle.wake_ui();
                    }
                    IDM_STARTUP => {
                        let next = !is_startup_enabled();
                        let _ = set_startup_enabled(next);
                    }
                    IDM_RESTART_ADMIN => {
                        if restart_as_admin().is_ok() {
                            let _ = tx.send(EngineEvent::TrayExit);
                            handle.wake_ui();
                        }
                    }
                    IDM_VIEW_LOG => {
                        let log_p = handle.debug_log_path.lock().clone();
                        if let Some(p) = log_p {
                            open_debug_log(&p);
                        }
                    }
                    IDM_EXIT => {
                        let _ = tx.send(EngineEvent::TrayExit);
                        handle.wake_ui();
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_SYNC_TRAY => {
            let info = TRAY_CTX.lock().as_ref().map(|c| {
                (
                    c.tray_icon,
                    c.handle.enabled.load(Ordering::Relaxed),
                    c.handle.locked.load(Ordering::Relaxed),
                )
            });
            if let Some((icon, en, lk)) = info {
                update_tray_tip(hwnd, HICON(icon as *mut _), en, lk);
            }
            LRESULT(0)
        }
        WM_SHOW_OSD => {
            let info = TRAY_CTX.lock().as_ref().and_then(|c| {
                let req = c.handle.pending_osd.lock().take()?;
                let osd = c.handle.osd_hwnd.load(Ordering::Relaxed);
                Some((req, HWND(osd as *mut _)))
            });
            if let Some((req, osd_hwnd)) = info {
                render_and_show_osd(hwnd, osd_hwnd, &req);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_HIDE_OSD {
                let _ = KillTimer(hwnd, TIMER_HIDE_OSD);
                let osd = TRAY_CTX
                    .lock()
                    .as_ref()
                    .map(|c| c.handle.osd_hwnd.load(Ordering::Relaxed))
                    .unwrap_or(0);
                if osd != 0 {
                    let _ = ShowWindow(HWND(osd as *mut _), SW_HIDE);
                }
            }
            LRESULT(0)
        }
        WM_QUIT_TRAY => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let (enabled, locked) = TRAY_CTX
        .lock()
        .as_ref()
        .map(|c| {
            (
                c.handle.enabled.load(Ordering::Relaxed),
                c.handle.locked.load(Ordering::Relaxed),
            )
        })
        .unwrap_or((true, false));

    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let _ = AppendMenuW(menu, MF_STRING, IDM_SHOW, w!("Show AutoHotKeyboard"));
    let _ = AppendMenuW(
        menu,
        MF_STRING | if enabled { MF_CHECKED } else { MF_UNCHECKED },
        IDM_TOGGLE_ENABLED,
        w!("Active / Enabled"),
    );
    let _ = AppendMenuW(
        menu,
        MF_STRING | if locked { MF_CHECKED } else { MF_UNCHECKED },
        IDM_TOGGLE_LOCK,
        w!("Lock Active Profile"),
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let startup = is_startup_enabled();
    let _ = AppendMenuW(
        menu,
        MF_STRING | if startup { MF_CHECKED } else { MF_UNCHECKED },
        IDM_STARTUP,
        w!("Start with Windows"),
    );
    if !is_elevated() {
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            IDM_RESTART_ADMIN,
            w!("Restart as Administrator"),
        );
    }
    let _ = AppendMenuW(menu, MF_STRING, IDM_VIEW_LOG, w!("View Debug Log"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, IDM_EXIT, w!("Exit"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
}

unsafe fn render_and_show_osd(tray_hwnd: HWND, osd_hwnd: HWND, req: &OsdRequest) {
    if osd_hwnd.0.is_null() {
        return;
    }
    let mode = req.mode.trim().to_ascii_lowercase();
    if mode == "off" {
        return;
    }
    let show_icon = mode != "text";
    let show_text = mode != "icon";

    // Determine target monitor & DPI scale
    let mut cursor = POINT::default();
    let _ = GetCursorPos(&mut cursor);
    let hmon = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
    let scale = (dpi_x as f32 / 96.0).clamp(1.0, 3.0);

    let text = if req.profile_name.to_ascii_lowercase().starts_with("profile:") {
        req.profile_name.trim().to_string()
    } else {
        format!("Profile: {}", req.profile_name.trim())
    };
    let icon_sz = (28.0 * scale).round() as i32;
    let pad_x = (16.0 * scale).round() as i32;
    let gap = (11.0 * scale).round() as i32;
    let h = (52.0 * scale).round() as i32;
    let font_px = (-16.0 * scale).round() as i32;

    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(screen_dc);

    let font = CreateFontW(
        font_px,
        0,
        0,
        0,
        FW_SEMIBOLD.0 as i32,
        0,
        0,
        0,
        0,
        0,
        0,
        CLEARTYPE_QUALITY.0 as u32,
        0,
        w!("Segoe UI"),
    );
    let old_font = SelectObject(mem_dc, font);

    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let measured_text_w = if show_text {
        let mut calc = RECT {
            left: 0,
            top: 0,
            right: (420.0 * scale) as i32,
            bottom: h,
        };
        let _ = DrawTextW(
            mem_dc,
            &mut wide,
            &mut calc,
            DT_CALCRECT | DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
        );
        (calc.right - calc.left).clamp((48.0 * scale) as i32, (360.0 * scale) as i32)
    } else {
        0
    };

    let w = if show_icon && show_text {
        pad_x * 2 + icon_sz + gap + measured_text_w
    } else if show_icon {
        h
    } else {
        pad_x * 2 + measured_text_w
    }
    .clamp((52.0 * scale) as i32, (480.0 * scale) as i32);

    let bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    let Ok(hbmp) = CreateDIBSection(mem_dc, &bi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) else {
        SelectObject(mem_dc, old_font);
        let _ = DeleteObject(font);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        return;
    };
    let old_bmp = SelectObject(mem_dc, hbmp);

    // Draw rounded Neumorphic pill directly into BGRA buffer (premultiplied alpha).
    let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, (w * h * 4) as usize);
    let r = (req.radius * scale).clamp(0.0, (h as f32) * 0.5);
    let hw = w as f32 * 0.5 - 1.5;
    let hh = h as f32 * 0.5 - 1.5;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    for y in 0..h {
        for x in 0..w {
            let px = x as f32 + 0.5 - cx;
            let py = y as f32 + 0.5 - cy;
            let dx = px.abs() - (hw - r);
            let dy = py.abs() - (hh - r);
            let d = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r;
            let idx = ((y * w + x) * 4) as usize;
            if d > 0.8 {
                pixels[idx..idx + 4].fill(0);
            } else {
                let cov = (0.8 - d).clamp(0.0, 1.0);
                let is_border = d > -(1.4 * scale);
                let rgb = if is_border { req.accent_rgb } else { req.bg_rgb };
                let a = (cov * if is_border { 235.0 } else { 246.0 }) as u8;
                let af = a as f32 / 255.0;
                pixels[idx] = (rgb[2] as f32 * af) as u8;
                pixels[idx + 1] = (rgb[1] as f32 * af) as u8;
                pixels[idx + 2] = (rgb[0] as f32 * af) as u8;
                pixels[idx + 3] = a;
            }
        }
    }

    if show_icon {
        let ix = if show_text { pad_x } else { (w - icon_sz) / 2 };
        let iy = (h - icon_sz) / 2;
        let loaded_bytes = req
            .icon_path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .unwrap_or_else(|| include_bytes!("../../assets/app-icon.png").to_vec());
        if let Ok(img) = image::load_from_memory(&loaded_bytes) {
            let resized = img
                .resize_exact(
                    icon_sz as u32,
                    icon_sz as u32,
                    image::imageops::FilterType::Lanczos3,
                )
                .to_rgba8();
            for sy in 0..icon_sz {
                for sx in 0..icon_sz {
                    let sp = resized.get_pixel(sx as u32, sy as u32);
                    let sa = sp[3] as f32 / 255.0;
                    if sa <= 0.01 {
                        continue;
                    }
                    let dst_idx = (((iy + sy) * w + (ix + sx)) * 4) as usize;
                    let inv = 1.0 - sa;
                    pixels[dst_idx] = (sp[2] as f32 * sa + pixels[dst_idx] as f32 * inv) as u8;
                    pixels[dst_idx + 1] =
                        (sp[1] as f32 * sa + pixels[dst_idx + 1] as f32 * inv) as u8;
                    pixels[dst_idx + 2] =
                        (sp[0] as f32 * sa + pixels[dst_idx + 2] as f32 * inv) as u8;
                    pixels[dst_idx + 3] = pixels[dst_idx + 3].max(sp[3]);
                }
            }
        }
    }

    if show_text {
        let pre_text_alpha: Vec<u8> = pixels.chunks_exact(4).map(|p| p[3]).collect();
        let pre_text_rgb: Vec<[u8; 3]> = pixels.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
        let _ = SetBkMode(mem_dc, TRANSPARENT);
        let _ = SetTextColor(
            mem_dc,
            COLORREF(
                (req.text_rgb[0] as u32)
                    | ((req.text_rgb[1] as u32) << 8)
                    | ((req.text_rgb[2] as u32) << 16),
            ),
        );
        let mut rc = RECT {
            left: if show_icon { pad_x + icon_sz + gap } else { pad_x },
            top: 0,
            right: w - pad_x,
            bottom: h,
        };
        let _ = DrawTextW(
            mem_dc,
            &mut wide,
            &mut rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
            let changed = px[0] != pre_text_rgb[i][0]
                || px[1] != pre_text_rgb[i][1]
                || px[2] != pre_text_rgb[i][2];
            if changed {
                px[3] = 255;
            } else {
                px[3] = pre_text_alpha[i];
            }
        }
    }

    SelectObject(mem_dc, old_font);
    let _ = DeleteObject(font);

    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let margin = (24.0 * scale).round() as i32;
    let (pos_x, pos_y) = if GetMonitorInfoW(hmon, &mut mi).as_bool() {
        (mi.rcWork.right - w - margin, mi.rcWork.bottom - h - margin)
    } else {
        (100, 100)
    };

    let pt_dst = POINT { x: pos_x, y: pos_y };
    let size = SIZE { cx: w, cy: h };
    let pt_src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };

    let _ = ShowWindow(osd_hwnd, SW_SHOW);
    let _ = UpdateLayeredWindow(
        osd_hwnd,
        screen_dc,
        Some(&pt_dst),
        Some(&size),
        mem_dc,
        Some(&pt_src),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );

    SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(hbmp);
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(None, screen_dc);

    let _ = SetTimer(tray_hwnd, TIMER_HIDE_OSD, 1600, None);
}

const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "AutoHotKeyboard";

fn legacy_startup_lnk_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|ad| {
        PathBuf::from(ad)
            .join("Microsoft\\Windows\\Start Menu\\Programs\\Startup\\AutoHotKeyboard.lnk")
    })
}

pub fn is_startup_enabled() -> bool {
    let reg_on = unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(RUN_KEY_PATH),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            false
        } else {
            let res = RegQueryValueExW(
                hkey,
                &HSTRING::from(RUN_VALUE_NAME),
                None,
                None,
                None,
                None,
            );
            let _ = RegCloseKey(hkey);
            res.is_ok()
        }
    };
    reg_on || legacy_startup_lnk_path().map(|p| p.exists()).unwrap_or(false)
}

pub fn set_startup_enabled(enable: bool) -> Result<(), String> {
    // Always remove any legacy Startup folder .lnk to avoid double-launching.
    if let Some(lnk) = legacy_startup_lnk_path() {
        if lnk.exists() {
            let _ = std::fs::remove_file(&lnk);
        }
    }
    unsafe {
        let mut hkey = HKEY::default();
        let open_err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(RUN_KEY_PATH),
            0,
            KEY_WRITE,
            &mut hkey,
        );
        if open_err.is_err() {
            return Err(format!("Registry open failed (code {}).", open_err.0));
        }
        if enable {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Cannot resolve current exe: {e}"))?;
            let val = format!("\"{}\" --minimized", exe.display());
            let wide: Vec<u16> = val.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(
                wide.as_ptr() as *const u8,
                wide.len() * std::mem::size_of::<u16>(),
            );
            let res = RegSetValueExW(
                hkey,
                &HSTRING::from(RUN_VALUE_NAME),
                0,
                REG_SZ,
                Some(bytes),
            );
            let _ = RegCloseKey(hkey);
            if res.is_err() {
                Err(format!("Registry write failed (code {}).", res.0))
            } else {
                Ok(())
            }
        } else {
            let _ = RegDeleteValueW(hkey, &HSTRING::from(RUN_VALUE_NAME));
            let _ = RegCloseKey(hkey);
            Ok(())
        }
    }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = windows::Win32::Foundation::HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

pub fn restart_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot resolve exe: {e}"))?;
    let h_exe = HSTRING::from(exe.to_string_lossy().as_ref());
    let res = unsafe { ShellExecuteW(None, w!("runas"), &h_exe, None, None, SW_SHOWNORMAL) };
    if (res.0 as isize) <= 32 {
        Err(format!("UAC elevation cancelled or failed (code {}).", res.0 as isize))
    } else {
        Ok(())
    }
}

pub fn open_debug_log(path: &Path) {
    if !path.exists() {
        let _ = std::fs::write(path, "[AutoHotKeyboard] Debug log initialized.\r\n");
    }
    let h_arg = HSTRING::from(format!("\"{}\"", path.display()));
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), w!("notepad.exe"), &h_arg, None, SW_SHOWNORMAL);
    }
}

pub fn append_debug_log(path: &Path, line: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

/// Native Win32 Folder Picker Dialog via COM `IFileOpenDialog` (`FOS_PICKFOLDERS`).
pub fn open_folder_dialog(title: &str) -> Option<String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let did_init = hr.is_ok();
        let result = (|| -> windows::core::Result<String> {
            let dlg: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let opts = dlg.GetOptions()?;
            dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            let h_title = HSTRING::from(title);
            let _ = dlg.SetTitle(&h_title);
            dlg.Show(None)?;
            let item: IShellItem = dlg.GetResult()?;
            let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = pwstr.to_string().unwrap_or_default();
            CoTaskMemFree(Some(pwstr.0 as *const _));
            Ok(path)
        })();
        if did_init {
            CoUninitialize();
        }
        result.ok().filter(|s| !s.is_empty())
    }
}

/// Native Win32 Open File Dialog via `comdlg32!GetOpenFileNameW`.
pub fn open_file_dialog(title: &str, filter: &str) -> Option<String> {
    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: isize,
        lp_template_name: *const u16,
        pv_reserved: isize,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    let mut filter_w: Vec<u16> = filter.encode_utf16().collect();
    filter_w.push(0);
    filter_w.push(0);
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let mut file_buf = vec![0u16; 1024];

    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: 0,
        h_instance: 0,
        lpstr_filter: filter_w.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title_w.as_ptr(),
        flags: 0x0008_0000 | 0x0000_1000 | 0x0000_0008,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: std::ptr::null(),
        pv_reserved: 0,
        dw_reserved: 0,
        flags_ex: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok != 0 {
        let len = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
        if len > 0 {
            return Some(String::from_utf16_lossy(&file_buf[..len]));
        }
    }
    None
}
