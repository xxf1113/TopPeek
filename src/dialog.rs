use crate::config::{infer_site_name, normalize_site_url, Theme};
use crate::focus::force_foreground_window;
use crate::monitor::primary_monitor;
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, FillRect, InvalidateRect, SetBkColor,
    SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS,
    FW_MEDIUM, HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::EM_SETSEL;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW, LoadCursorW,
    PostQuitMessage, RegisterClassExW, SendMessageW, SetWindowLongPtrW, SetWindowTextW, ShowWindow,
    TranslateMessage, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CREATESTRUCTW, ES_AUTOHSCROLL,
    GWLP_USERDATA, IDCANCEL, IDC_ARROW, IDOK, MSG, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORDLG, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_SETFONT, WNDCLASSEXW,
    WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_DLGMODALFRAME, WS_EX_TOPMOST, WS_POPUP, WS_SYSMENU,
    WS_TABSTOP, WS_VISIBLE,
};

pub struct SiteDialogResult {
    pub name: String,
    pub url: String,
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const COL_LIGHT_BG: u32 = rgb(243, 245, 248);
const COL_LIGHT_INPUT_BG: u32 = rgb(255, 255, 255);
const COL_LIGHT_TEXT: u32 = rgb(31, 35, 40);
const COL_LIGHT_MUTED: u32 = rgb(95, 99, 104);
const COL_LIGHT_ERROR: u32 = rgb(217, 48, 37);

const COL_DARK_BG: u32 = rgb(24, 26, 31);
const COL_DARK_INPUT_BG: u32 = rgb(36, 40, 48);
const COL_DARK_TEXT: u32 = rgb(248, 250, 252);
const COL_DARK_MUTED: u32 = rgb(168, 176, 190);
const COL_DARK_ERROR: u32 = rgb(248, 113, 113);

const ID_URL_EDIT: isize = 201;
const ID_NAME_EDIT: isize = 202;

struct DialogState {
    url_edit: HWND,
    name_edit: HWND,
    err_label: HWND,
    bg_col: u32,
    input_bg_col: u32,
    text_col: u32,
    muted_col: u32,
    error_col: u32,
    bg_brush: HBRUSH,
    input_brush: HBRUSH,
    done: bool,
    result: Option<SiteDialogResult>,
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

pub fn show_site_dialog(
    title: &str,
    initial_url: &str,
    initial_name: &str,
    anchor_x: i32,
    anchor_y: i32,
    dpi: u32,
    theme: Theme,
) -> Option<SiteDialogResult> {
    unsafe {
        let (bg_col, input_bg_col, text_col, muted_col, error_col, border_bgr, dark_mode) =
            match theme {
                Theme::Light => (
                    COL_LIGHT_BG,
                    COL_LIGHT_INPUT_BG,
                    COL_LIGHT_TEXT,
                    COL_LIGHT_MUTED,
                    COL_LIGHT_ERROR,
                    0x00E6_DED8u32,
                    0i32,
                ),
                Theme::Dark => (
                    COL_DARK_BG,
                    COL_DARK_INPUT_BG,
                    COL_DARK_TEXT,
                    COL_DARK_MUTED,
                    COL_DARK_ERROR,
                    0x0042_3630u32,
                    1i32,
                ),
            };

        let hinst = GetModuleHandleW(null_mut());
        let class_name = to_wide("TopHoverPanelSiteDialog");

        static REGISTERED: std::sync::Once = std::sync::Once::new();
        REGISTERED.call_once(|| {
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(site_dialog_proc);
            wc.hInstance = hinst;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.hbrBackground = null_mut();
            wc.lpszClassName = class_name.as_ptr();
            RegisterClassExW(&wc);
        });

        let win_w = scale(390, dpi);
        let win_h = scale(214, dpi);
        let mon = primary_monitor();
        let x = anchor_x.clamp(
            mon.work_left + 8,
            (mon.work_right - win_w - 8).max(mon.work_left),
        );
        let y = anchor_y.clamp(
            mon.work_top + 8,
            (mon.work_bottom - win_h - 8).max(mon.work_top),
        );

        let bg_brush = CreateSolidBrush(bg_col);
        let input_brush = CreateSolidBrush(input_bg_col);
        let state = Box::new(DialogState {
            url_edit: null_mut(),
            name_edit: null_mut(),
            err_label: null_mut(),
            bg_col,
            input_bg_col,
            text_col,
            muted_col,
            error_col,
            bg_brush,
            input_brush,
            done: false,
            result: None,
        });
        let state_ptr = Box::into_raw(state);

        let dlg = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_DLGMODALFRAME,
            class_name.as_ptr(),
            to_wide(title).as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            x,
            y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinst,
            state_ptr as *mut _,
        );

        if dlg.is_null() {
            DeleteObject(bg_brush);
            DeleteObject(input_brush);
            drop(Box::from_raw(state_ptr));
            return None;
        }

        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark_mode as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let corner_pref: i32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner_pref as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_BORDER_COLOR as u32,
            &border_bgr as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let font = create_dialog_font(dpi);
        let pad = scale(16, dpi);
        let cw = win_w - pad * 2 - scale(16, dpi);
        let label_h = scale(18, dpi);
        let edit_h = scale(26, dpi);
        let btn_w = scale(84, dpi);
        let btn_h = scale(28, dpi);

        let static_cls = to_wide("STATIC");
        let edit_cls = to_wide("EDIT");
        let btn_cls = to_wide("BUTTON");

        let y1 = scale(12, dpi);
        let lbl_url = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("网址 (URL)：").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            pad,
            y1,
            cw,
            label_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        let y2 = y1 + label_h + scale(4, dpi);
        let url_edit = CreateWindowExW(
            0,
            edit_cls.as_ptr(),
            to_wide(initial_url).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | (ES_AUTOHSCROLL as u32),
            pad,
            y2,
            cw,
            edit_h,
            dlg,
            ID_URL_EDIT as HWND,
            hinst,
            null_mut(),
        );

        let y3 = y2 + edit_h + scale(10, dpi);
        let lbl_name = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("名称 (可选，留空自动识别)：").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            pad,
            y3,
            cw,
            label_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        let y4 = y3 + label_h + scale(4, dpi);
        let name_edit = CreateWindowExW(
            0,
            edit_cls.as_ptr(),
            to_wide(initial_name).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | (ES_AUTOHSCROLL as u32),
            pad,
            y4,
            cw,
            edit_h,
            dlg,
            ID_NAME_EDIT as HWND,
            hinst,
            null_mut(),
        );

        let y5 = y4 + edit_h + scale(6, dpi);
        let err_label = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            pad,
            y5,
            cw,
            label_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );

        let y6 = y5 + label_h + scale(8, dpi);
        let ok_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("确定").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_DEFPUSHBUTTON as u32),
            pad + cw - btn_w * 2 - scale(10, dpi),
            y6,
            btn_w,
            btn_h,
            dlg,
            IDOK as isize as HWND,
            hinst,
            null_mut(),
        );
        let cancel_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("取消").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_PUSHBUTTON as u32),
            pad + cw - btn_w,
            y6,
            btn_w,
            btn_h,
            dlg,
            IDCANCEL as isize as HWND,
            hinst,
            null_mut(),
        );

        for ctrl in [
            lbl_url, url_edit, lbl_name, name_edit, err_label, ok_btn, cancel_btn,
        ] {
            if !ctrl.is_null() {
                SendMessageW(ctrl, WM_SETFONT, font as usize, 1);
            }
        }

        {
            let st = &mut *state_ptr;
            st.url_edit = url_edit;
            st.name_edit = name_edit;
            st.err_label = err_label;
        }

        ShowWindow(dlg, SW_SHOW);
        force_foreground_window(dlg);
        SetFocus(url_edit);
        if !initial_url.is_empty() {
            SendMessageW(url_edit, EM_SETSEL, 0, -1);
        }

        let mut msg: MSG = std::mem::zeroed();
        if !(*state_ptr).done {
            loop {
                let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
                if ret <= 0 {
                    if ret == 0 {
                        PostQuitMessage(msg.wParam as i32);
                    }
                    break;
                }
                if IsDialogMessageW(dlg, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if (*state_ptr).done {
                    break;
                }
            }
        }

        let result = (*state_ptr).result.take();
        DestroyWindow(dlg);
        DeleteObject(font);
        DeleteObject(bg_brush);
        DeleteObject(input_brush);
        drop(Box::from_raw(state_ptr));
        result
    }
}

unsafe extern "system" fn site_dialog_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 0;
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    match msg {
        WM_ERASEBKGND => {
            let hdc = wparam as HDC;
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            FillRect(hdc, &rc, state.bg_brush);
            1
        }
        WM_CTLCOLORDLG => state.bg_brush as LRESULT,
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            SetBkColor(hdc, state.bg_col);
            SetTextColor(
                hdc,
                if ctrl == state.err_label {
                    state.error_col
                } else {
                    state.muted_col
                },
            );
            state.bg_brush as LRESULT
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.input_bg_col);
            SetTextColor(hdc, state.text_col);
            state.input_brush as LRESULT
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            if id == IDOK {
                let raw_url = read_hwnd_text(state.url_edit);
                let raw_name = read_hwnd_text(state.name_edit);
                if let Some(url) = normalize_site_url(&raw_url) {
                    let trimmed_name = raw_name.trim();
                    let name = if trimmed_name.is_empty() {
                        infer_site_name(&url)
                    } else {
                        trimmed_name.to_string()
                    };
                    state.result = Some(SiteDialogResult { name, url });
                    state.done = true;
                } else {
                    SetWindowTextW(
                        state.err_label,
                        to_wide("请输入有效网址（例如 chatgpt.com 或 https://...）").as_ptr(),
                    );
                    InvalidateRect(state.err_label, null_mut(), 1);
                    SetFocus(state.url_edit);
                    SendMessageW(state.url_edit, EM_SETSEL, 0, -1);
                }
                return 0;
            }
            if id == IDCANCEL {
                state.result = None;
                state.done = true;
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            state.result = None;
            state.done = true;
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn read_hwnd_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 2];
    let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
}

unsafe fn create_dialog_font(dpi: u32) -> HFONT {
    let height = -scale(13, dpi);
    let face = to_wide("Microsoft YaHei UI");
    CreateFontW(
        height,
        0,
        0,
        0,
        FW_MEDIUM as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        (DEFAULT_PITCH | FF_SWISS) as u32,
        face.as_ptr(),
    )
}
