use crate::config::{
    hotkey_from_vk, infer_site_name, is_valid_global_hotkey, normalize_site_url, HotkeySpec, Theme,
};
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
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    FrameRect, InvalidateRect, SelectObject, SetBkColor, SetBkMode, SetTextColor,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_MEDIUM, HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Controls::{BST_CHECKED, EM_SETSEL};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW, LoadCursorW,
    PostQuitMessage, RegisterClassExW, SendMessageW, SetWindowLongPtrW, SetWindowTextW, ShowWindow,
    TranslateMessage, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON,
    CREATESTRUCTW, DLGC_WANTALLKEYS, ES_AUTOHSCROLL, GWLP_USERDATA, IDCANCEL, IDC_ARROW, IDOK, MSG,
    SW_SHOW, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLORDLG,
    WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN, WM_KEYUP,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_PAINT, WM_SETFOCUS, WM_SETFONT, WM_SYSCHAR, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WNDCLASSEXW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_DLGMODALFRAME, WS_EX_TOPMOST,
    WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

pub struct SiteDialogResult {
    pub name: String,
    pub url: String,
    pub hotkey: Option<HotkeySpec>,
    pub auto_focus: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const COL_LIGHT_BG: u32 = rgb(243, 245, 248);
const COL_LIGHT_INPUT_BG: u32 = rgb(255, 255, 255);
const COL_LIGHT_TEXT: u32 = rgb(31, 35, 40);
const COL_LIGHT_MUTED: u32 = rgb(95, 99, 104);
const COL_LIGHT_ERROR: u32 = rgb(217, 48, 37);
const COL_LIGHT_BORDER: u32 = rgb(216, 222, 230);
const COL_LIGHT_ACCENT: u32 = rgb(26, 115, 232);

const COL_DARK_BG: u32 = rgb(24, 26, 31);
const COL_DARK_INPUT_BG: u32 = rgb(36, 40, 48);
const COL_DARK_TEXT: u32 = rgb(248, 250, 252);
const COL_DARK_MUTED: u32 = rgb(168, 176, 190);
const COL_DARK_ERROR: u32 = rgb(248, 113, 113);
const COL_DARK_BORDER: u32 = rgb(66, 74, 88);
const COL_DARK_ACCENT: u32 = rgb(96, 165, 250);

const ID_URL_EDIT: isize = 201;
const ID_NAME_EDIT: isize = 202;
const ID_CLEAR_HOTKEY: i32 = 203;
const SITE_HK_BOX_CLASS: &str = "TopHoverPanelSiteHotkeyBox";

struct DialogState {
    url_edit: HWND,
    name_edit: HWND,
    hotkey_box: HWND,
    auto_focus_cb: HWND,
    err_label: HWND,
    dpi: u32,
    font: HFONT,
    bg_col: u32,
    input_bg_col: u32,
    text_col: u32,
    muted_col: u32,
    error_col: u32,
    border_col: u32,
    accent_col: u32,
    bg_brush: HBRUSH,
    input_brush: HBRUSH,
    hotkey_draft: Option<HotkeySpec>,
    recording: bool,
    taken_hotkeys: Vec<(String, HotkeySpec)>,
    validate: Box<dyn FnMut(&HotkeySpec) -> bool>,
    done: bool,
    result: Option<SiteDialogResult>,
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

#[allow(clippy::too_many_arguments)]
pub fn show_site_dialog(
    title: &str,
    initial_url: &str,
    initial_name: &str,
    initial_hotkey: Option<&HotkeySpec>,
    initial_auto_focus: bool,
    taken_hotkeys: &[(String, HotkeySpec)],
    validate: Box<dyn FnMut(&HotkeySpec) -> bool>,
    anchor_x: i32,
    anchor_y: i32,
    dpi: u32,
    theme: Theme,
) -> Option<SiteDialogResult> {
    unsafe {
        let (
            bg_col,
            input_bg_col,
            text_col,
            muted_col,
            error_col,
            border_col,
            accent_col,
            border_bgr,
            dark_mode,
        ) = match theme {
            Theme::Light => (
                COL_LIGHT_BG,
                COL_LIGHT_INPUT_BG,
                COL_LIGHT_TEXT,
                COL_LIGHT_MUTED,
                COL_LIGHT_ERROR,
                COL_LIGHT_BORDER,
                COL_LIGHT_ACCENT,
                0x00E6_DED8u32,
                0i32,
            ),
            Theme::Dark => (
                COL_DARK_BG,
                COL_DARK_INPUT_BG,
                COL_DARK_TEXT,
                COL_DARK_MUTED,
                COL_DARK_ERROR,
                COL_DARK_BORDER,
                COL_DARK_ACCENT,
                0x0042_3630u32,
                1i32,
            ),
        };

        let hinst = GetModuleHandleW(null_mut());
        let class_name = to_wide("TopHoverPanelSiteDialog");

        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(site_dialog_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hbrBackground = CreateSolidBrush(bg_col);
        wc.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&wc);

        let hk_cls = to_wide(SITE_HK_BOX_CLASS);
        let mut hwc: WNDCLASSEXW = std::mem::zeroed();
        hwc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        hwc.lpfnWndProc = Some(site_hotkey_box_proc);
        hwc.hInstance = hinst;
        hwc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        hwc.lpszClassName = hk_cls.as_ptr();
        RegisterClassExW(&hwc);

        let win_w = scale(390, dpi);
        let win_h = scale(316, dpi);
        let mon = primary_monitor();
        let x = anchor_x.clamp(
            mon.work_left + 8,
            (mon.work_right - win_w - 8).max(mon.work_left),
        );
        let y = anchor_y.clamp(
            mon.work_top + 8,
            (mon.work_bottom - win_h - 8).max(mon.work_top),
        );

        let font = create_dialog_font(dpi);
        let bg_brush = CreateSolidBrush(bg_col);
        let input_brush = CreateSolidBrush(input_bg_col);
        let state = Box::new(DialogState {
            url_edit: null_mut(),
            name_edit: null_mut(),
            hotkey_box: null_mut(),
            auto_focus_cb: null_mut(),
            err_label: null_mut(),
            dpi,
            font,
            bg_col,
            input_bg_col,
            text_col,
            muted_col,
            error_col,
            border_col,
            accent_col,
            bg_brush,
            input_brush,
            hotkey_draft: initial_hotkey.cloned(),
            recording: false,
            taken_hotkeys: taken_hotkeys.to_vec(),
            validate,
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
            DeleteObject(font);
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

        let pad = scale(16, dpi);
        let cw = win_w - pad * 2 - scale(16, dpi);
        let label_h = scale(20, dpi);
        let edit_h = scale(26, dpi);
        let btn_w = scale(84, dpi);
        let btn_h = scale(28, dpi);
        let clear_w = scale(64, dpi);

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

        let y5 = y4 + edit_h + scale(10, dpi);
        let lbl_hk = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("直达快捷键（可选）：").as_ptr(),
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
        let y6 = y5 + label_h + scale(4, dpi);
        let hk_gap = scale(8, dpi);
        let hk_w = cw - clear_w - hk_gap;
        let hotkey_box = CreateWindowExW(
            0,
            hk_cls.as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            pad,
            y6,
            hk_w,
            edit_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        if !hotkey_box.is_null() {
            SetWindowLongPtrW(hotkey_box, GWLP_USERDATA, state_ptr as isize);
        }
        let clear_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("清除").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_PUSHBUTTON as u32),
            pad + hk_w + hk_gap,
            y6,
            clear_w,
            edit_h,
            dlg,
            ID_CLEAR_HOTKEY as isize as HWND,
            hinst,
            null_mut(),
        );

        let y6_cb = y6 + edit_h + scale(10, dpi);
        let cb_h = scale(22, dpi);
        let auto_focus_cb = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("自动聚焦网页输入框（关闭后仅浏览不抢光标）").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_AUTOCHECKBOX as u32),
            pad,
            y6_cb,
            cw,
            cb_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        if !auto_focus_cb.is_null() {
            if dark_mode != 0 {
                // 禁用 uxtheme 默认黑字绘制，使深色模式下严格走 WM_CTLCOLORBTN 的亮色文字与背景
                type SetWindowThemeFn = unsafe extern "system" fn(HWND, *const u16, *const u16) -> i32;
                let lib = LoadLibraryW(to_wide("uxtheme.dll").as_ptr());
                if !lib.is_null() {
                    if let Some(proc) = GetProcAddress(lib, c"SetWindowTheme".as_ptr() as *const u8) {
                        let set_theme = std::mem::transmute::<
                            unsafe extern "system" fn() -> isize,
                            SetWindowThemeFn,
                        >(proc);
                        let empty = to_wide("");
                        set_theme(auto_focus_cb, empty.as_ptr(), empty.as_ptr());
                    }
                }
            }
            SendMessageW(
                auto_focus_cb,
                BM_SETCHECK,
                if initial_auto_focus {
                    BST_CHECKED as usize
                } else {
                    0
                },
                0,
            );
        }

        let y7 = y6_cb + cb_h + scale(4, dpi);
        let err_label = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            pad,
            y7,
            cw,
            label_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );

        let y8 = y7 + label_h + scale(8, dpi);
        let ok_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("确定").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_DEFPUSHBUTTON as u32),
            pad + cw - btn_w * 2 - scale(10, dpi),
            y8,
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
            y8,
            btn_w,
            btn_h,
            dlg,
            IDCANCEL as isize as HWND,
            hinst,
            null_mut(),
        );

        for ctrl in [
            lbl_url,
            url_edit,
            lbl_name,
            name_edit,
            lbl_hk,
            hotkey_box,
            clear_btn,
            auto_focus_cb,
            err_label,
            ok_btn,
            cancel_btn,
        ] {
            if !ctrl.is_null() {
                SendMessageW(ctrl, WM_SETFONT, font as usize, 1);
            }
        }

        {
            let st = &mut *state_ptr;
            st.url_edit = url_edit;
            st.name_edit = name_edit;
            st.hotkey_box = hotkey_box;
            st.auto_focus_cb = auto_focus_cb;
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
                let st = &*state_ptr;
                let key_msg = matches!(
                    msg.message,
                    WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR | WM_CHAR
                );
                if st.recording && key_msg && !st.hotkey_box.is_null() && GetFocus() == st.hotkey_box
                {
                    SendMessageW(st.hotkey_box, msg.message, msg.wParam, msg.lParam);
                } else if IsDialogMessageW(dlg, &msg) == 0 {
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

unsafe fn set_dialog_error(state: &DialogState, text: &str) {
    SetWindowTextW(state.err_label, to_wide(text).as_ptr());
    InvalidateRect(state.err_label, null_mut(), 1);
}

unsafe extern "system" fn site_hotkey_box_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            FillRect(hdc, &rc, state.input_brush);

            let border = if state.recording {
                state.accent_col
            } else {
                state.border_col
            };
            let border_brush = CreateSolidBrush(border);
            FrameRect(hdc, &rc, border_brush);
            DeleteObject(border_brush);

            SetBkMode(hdc, TRANSPARENT as i32);
            SelectObject(hdc, state.font);
            let (text, color) = if state.recording {
                ("请按下组合键...".to_string(), state.muted_col)
            } else if let Some(hk) = &state.hotkey_draft {
                (hk.display.clone(), state.text_col)
            } else {
                ("未设置（点击录制）".to_string(), state.muted_col)
            };
            SetTextColor(hdc, color);
            let mut wide = to_wide(&text);
            let mut text_rect = RECT {
                left: rc.left + scale(8, state.dpi),
                top: rc.top,
                right: rc.right - scale(8, state.dpi),
                bottom: rc.bottom,
            };
            DrawTextW(
                hdc,
                wide.as_mut_ptr(),
                -1,
                &mut text_rect,
                DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX,
            );
            EndPaint(hwnd, &ps);
            0
        }
        WM_GETDLGCODE => DLGC_WANTALLKEYS as LRESULT,
        WM_LBUTTONDOWN => {
            SetFocus(hwnd);
            state.recording = true;
            set_dialog_error(state, "");
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_SETFOCUS => {
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_KILLFOCUS => {
            if state.recording {
                state.recording = false;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !state.recording {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let vk = wparam as u32;
            let mut modifiers = 0;
            if GetKeyState(VK_CONTROL as i32) < 0 {
                modifiers |= MOD_CONTROL;
            }
            if GetKeyState(VK_MENU as i32) < 0 {
                modifiers |= MOD_ALT;
            }
            if GetKeyState(VK_SHIFT as i32) < 0 {
                modifiers |= MOD_SHIFT;
            }
            if GetKeyState(VK_LWIN as i32) < 0 || GetKeyState(VK_RWIN as i32) < 0 {
                modifiers |= MOD_WIN;
            }

            if vk == VK_ESCAPE as u32 && modifiers == 0 {
                state.recording = false;
                InvalidateRect(hwnd, null_mut(), 0);
                return 0;
            }
            if (vk == VK_BACK as u32 || vk == VK_DELETE as u32) && modifiers == 0 {
                state.hotkey_draft = None;
                state.recording = false;
                set_dialog_error(state, "");
                InvalidateRect(hwnd, null_mut(), 0);
                return 0;
            }

            let modifier_keys = [
                VK_CONTROL as u32,
                VK_MENU as u32,
                VK_SHIFT as u32,
                VK_LWIN as u32,
                VK_RWIN as u32,
            ];
            if modifier_keys.contains(&vk) {
                return 0;
            }

            match hotkey_from_vk(modifiers, vk) {
                Some(hk) if is_valid_global_hotkey(modifiers, vk) => {
                    state.hotkey_draft = Some(hk);
                    state.recording = false;
                    set_dialog_error(state, "");
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                Some(_) => {
                    set_dialog_error(state, "该组合不可用（需 Ctrl/Alt/Win 或功能键）");
                }
                None => {
                    set_dialog_error(state, "不支持的按键，请换组合");
                }
            }
            0
        }
        WM_SYSCHAR | WM_CHAR | WM_KEYUP | WM_SYSKEYUP => {
            if state.recording {
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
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
        WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.bg_col);
            SetTextColor(hdc, state.text_col);
            state.bg_brush as LRESULT
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            if id == ID_CLEAR_HOTKEY {
                state.hotkey_draft = None;
                state.recording = false;
                set_dialog_error(state, "");
                InvalidateRect(state.hotkey_box, null_mut(), 0);
                return 0;
            }
            if id == IDOK {
                let raw_url = read_hwnd_text(state.url_edit);
                let raw_name = read_hwnd_text(state.name_edit);
                if let Some(url) = normalize_site_url(&raw_url) {
                    if let Some(hk) = state.hotkey_draft.clone() {
                        if let Some((owner_name, _)) = state
                            .taken_hotkeys
                            .iter()
                            .find(|(_, t)| t.modifiers == hk.modifiers && t.vk == hk.vk)
                        {
                            set_dialog_error(
                                state,
                                &format!("该热键已被「{}」使用", owner_name),
                            );
                            SetFocus(state.hotkey_box);
                            return 0;
                        }
                        if !(state.validate)(&hk) {
                            set_dialog_error(state, "该热键已被其他程序占用，请更换组合");
                            SetFocus(state.hotkey_box);
                            return 0;
                        }
                    }
                    let trimmed_name = raw_name.trim();
                    let name = if trimmed_name.is_empty() {
                        infer_site_name(&url)
                    } else {
                        trimmed_name.to_string()
                    };
                    let auto_focus =
                        SendMessageW(state.auto_focus_cb, BM_GETCHECK, 0, 0) as u32 == BST_CHECKED;
                    state.result = Some(SiteDialogResult {
                        name,
                        url,
                        hotkey: state.hotkey_draft.clone(),
                        auto_focus,
                    });
                    state.done = true;
                } else {
                    set_dialog_error(state, "请输入有效网址（例如 chatgpt.com 或 https://...）");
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
    const CLEARTYPE_NATURAL_QUALITY: u32 = 6;
    let height = -scale(14, dpi);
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
        CLEARTYPE_NATURAL_QUALITY,
        (DEFAULT_PITCH | FF_SWISS) as u32,
        face.as_ptr(),
    )
}
