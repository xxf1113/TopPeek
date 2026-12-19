use crate::config::{hotkey_from_vk, is_valid_global_hotkey, parse_hotkey, HotkeySpec, Theme};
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
    FrameRect, GetStockObject, InvalidateRect, RoundRect, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_MEDIUM, HBRUSH, HDC, HFONT, NULL_PEN,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_BACK, VK_CONTROL,
    VK_DELETE, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, IsDialogMessageW, LoadCursorW, PostQuitMessage, RegisterClassExW,
    SendMessageW, SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage, BM_GETCHECK,
    BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CREATESTRUCTW, DLGC_WANTALLKEYS,
    GWLP_USERDATA, IDCANCEL, IDC_ARROW, IDOK, MSG, SW_SHOW, WM_CHAR, WM_CLOSE, WM_COMMAND,
    WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLORDLG, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_GETDLGCODE,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_PAINT, WM_SETFOCUS, WM_SYSCHAR, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_EX_DLGMODALFRAME, WS_EX_TOPMOST, WS_POPUP,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

pub struct SettingsDialogResult {
    pub toggle_hotkey: Option<HotkeySpec>,
    pub preload_all_sites: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const COL_LIGHT_BG: u32 = rgb(243, 245, 248);
const COL_LIGHT_CARD: u32 = rgb(255, 255, 255);
const COL_LIGHT_TEXT: u32 = rgb(31, 35, 40);
const COL_LIGHT_MUTED: u32 = rgb(95, 99, 104);
const COL_LIGHT_ERROR: u32 = rgb(217, 48, 37);
const COL_LIGHT_BORDER: u32 = rgb(216, 222, 230);
const COL_LIGHT_ACCENT: u32 = rgb(26, 115, 232);

const COL_DARK_BG: u32 = rgb(24, 26, 31);
const COL_DARK_CARD: u32 = rgb(36, 40, 48);
const COL_DARK_TEXT: u32 = rgb(248, 250, 252);
const COL_DARK_MUTED: u32 = rgb(168, 176, 190);
const COL_DARK_ERROR: u32 = rgb(248, 113, 113);
const COL_DARK_BORDER: u32 = rgb(66, 74, 88);
const COL_DARK_ACCENT: u32 = rgb(96, 165, 250);

const ID_RESTORE_DEFAULT: i32 = 301;
const ID_CLEAR_HOTKEY: i32 = 302;
const ID_PRELOAD_CHECK: i32 = 303;

const BOX_CLASS: &str = "TopHoverPanelHotkeyBox";

struct SettingsState {
    hotkey_box: HWND,
    section_label: HWND,
    hotkey_label: HWND,
    hint_label: HWND,
    err_label: HWND,
    preload_check: HWND,
    draft: Option<HotkeySpec>,
    recording: bool,
    bg_col: u32,
    card_col: u32,
    text_col: u32,
    muted_col: u32,
    error_col: u32,
    border_col: u32,
    accent_col: u32,
    dpi: u32,
    bg_brush: HBRUSH,
    card_brush: HBRUSH,
    input_brush: HBRUSH,
    font: HFONT,
    validate: Box<dyn FnMut(&HotkeySpec) -> bool>,
    done: bool,
    result: Option<SettingsDialogResult>,
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

unsafe fn set_error(state: &SettingsState, text: &str) {
    SetWindowTextW(state.err_label, to_wide(text).as_ptr());
    InvalidateRect(state.err_label, null_mut(), 1);
}

unsafe fn begin_recording(state: &mut SettingsState) {
    state.recording = true;
    set_error(state, "");
    InvalidateRect(state.hotkey_box, null_mut(), 0);
}

unsafe fn end_recording(state: &mut SettingsState) {
    state.recording = false;
    InvalidateRect(state.hotkey_box, null_mut(), 0);
}

pub fn show_settings_dialog(
    current: Option<&HotkeySpec>,
    current_preload_all: bool,
    anchor_x: i32,
    anchor_y: i32,
    dpi: u32,
    theme: Theme,
    validate: Box<dyn FnMut(&HotkeySpec) -> bool>,
) -> Option<SettingsDialogResult> {
    unsafe {
        let (
            bg_col,
            card_col,
            input_bg_col,
            text_col,
            muted_col,
            error_col,
            border_col,
            accent_col,
            dark_mode,
        ) = match theme {
            Theme::Light => (
                COL_LIGHT_BG,
                COL_LIGHT_CARD,
                COL_LIGHT_CARD,
                COL_LIGHT_TEXT,
                COL_LIGHT_MUTED,
                COL_LIGHT_ERROR,
                COL_LIGHT_BORDER,
                COL_LIGHT_ACCENT,
                0i32,
            ),
            Theme::Dark => (
                COL_DARK_BG,
                COL_DARK_CARD,
                COL_DARK_CARD,
                COL_DARK_TEXT,
                COL_DARK_MUTED,
                COL_DARK_ERROR,
                COL_DARK_BORDER,
                COL_DARK_ACCENT,
                1i32,
            ),
        };

        let hinst = GetModuleHandleW(null_mut());
        let class_name = to_wide("TopHoverPanelSettingsDialog");
        let box_class = to_wide(BOX_CLASS);
        static REGISTERED: std::sync::Once = std::sync::Once::new();
        REGISTERED.call_once(|| {
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(settings_dialog_proc);
            wc.hInstance = hinst;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.lpszClassName = class_name.as_ptr();
            RegisterClassExW(&wc);

            let mut bwc: WNDCLASSEXW = std::mem::zeroed();
            bwc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            bwc.lpfnWndProc = Some(hotkey_box_proc);
            bwc.hInstance = hinst;
            bwc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            bwc.lpszClassName = box_class.as_ptr();
            RegisterClassExW(&bwc);
        });

        let win_w = scale(430, dpi);
        let win_h = scale(280, dpi);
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
        let card_brush = CreateSolidBrush(card_col);
        let input_brush = CreateSolidBrush(input_bg_col);

        let state = Box::new(SettingsState {
            hotkey_box: null_mut(),
            section_label: null_mut(),
            hotkey_label: null_mut(),
            hint_label: null_mut(),
            err_label: null_mut(),
            preload_check: null_mut(),
            draft: current.cloned(),
            recording: false,
            bg_col,
            card_col,
            text_col,
            muted_col,
            error_col,
            border_col,
            accent_col,
            dpi,
            bg_brush,
            card_brush,
            input_brush,
            font,
            validate,
            done: false,
            result: None,
        });
        let state_ptr = Box::into_raw(state);

        let dlg = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_DLGMODALFRAME,
            class_name.as_ptr(),
            to_wide("设置").as_ptr(),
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
            DeleteObject(card_brush);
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
        let border_bgr: u32 = if dark_mode == 0 {
            0x00E6_DED8
        } else {
            0x0042_3630
        };
        let _ = DwmSetWindowAttribute(
            dlg,
            DWMWA_BORDER_COLOR as u32,
            &border_bgr as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let pad = scale(16, dpi);
        let cw = win_w - pad * 2;
        let label_h = scale(18, dpi);
        let card_top = scale(30, dpi);
        let card_h = scale(168, dpi);
        let card_pad = scale(12, dpi);
        let box_h = scale(30, dpi);
        let btn_w = scale(84, dpi);
        let btn_h = scale(28, dpi);
        let small_btn_w = scale(78, dpi);
        let clear_btn_w = scale(60, dpi);
        let gap = scale(6, dpi);

        let static_cls = to_wide("STATIC");
        let btn_cls = to_wide("BUTTON");

        let section_label = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("快捷键").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            pad,
            scale(8, dpi),
            cw,
            label_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        let hotkey_label = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("全局显隐热键").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            pad + card_pad,
            card_top + scale(10, dpi),
            cw - card_pad * 2,
            label_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );

        let box_w = (cw - card_pad * 2 - small_btn_w - clear_btn_w - gap * 2).max(scale(120, dpi));
        let box_y = card_top + scale(32, dpi);
        let hotkey_box = CreateWindowExW(
            0,
            box_class.as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            pad + card_pad,
            box_y,
            box_w,
            box_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        if !hotkey_box.is_null() {
            SetWindowLongPtrW(hotkey_box, GWLP_USERDATA, state_ptr as isize);
        }

        let restore_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("恢复默认").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_PUSHBUTTON as u32),
            pad + card_pad + box_w + gap,
            box_y + scale(1, dpi),
            small_btn_w,
            btn_h,
            dlg,
            ID_RESTORE_DEFAULT as isize as HWND,
            hinst,
            null_mut(),
        );
        let clear_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("清除").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_PUSHBUTTON as u32),
            pad + card_pad + box_w + gap * 2 + small_btn_w,
            box_y + scale(1, dpi),
            clear_btn_w,
            btn_h,
            dlg,
            ID_CLEAR_HOTKEY as isize as HWND,
            hinst,
            null_mut(),
        );

        let hint_label = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("支持 Ctrl / Alt / Shift / Win，单独 F1–F12 也可。").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            pad + card_pad,
            box_y + box_h + scale(8, dpi),
            cw - card_pad * 2,
            label_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        let err_label = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            pad + card_pad,
            box_y + box_h + scale(26, dpi),
            cw - card_pad * 2,
            label_h,
            dlg,
            null_mut(),
            hinst,
            null_mut(),
        );
        let preload_check = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("启动时预加载全部站点（切换免等待，会闪窗且占内存）").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_AUTOCHECKBOX as u32),
            pad + card_pad,
            card_top + scale(138, dpi),
            cw - card_pad * 2,
            scale(20, dpi),
            dlg,
            ID_PRELOAD_CHECK as isize as HWND,
            hinst,
            null_mut(),
        );
        if !preload_check.is_null() {
            SendMessageW(
                preload_check,
                BM_SETCHECK,
                if current_preload_all {
                    BST_CHECKED as WPARAM
                } else {
                    BST_UNCHECKED as WPARAM
                },
                0,
            );
        }

        let btn_y = card_top + card_h + scale(22, dpi);
        let ok_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("保存").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_DEFPUSHBUTTON as u32),
            pad + cw - btn_w * 2 - scale(10, dpi),
            btn_y,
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
            btn_y,
            btn_w,
            btn_h,
            dlg,
            IDCANCEL as isize as HWND,
            hinst,
            null_mut(),
        );

        for ctrl in [
            section_label,
            hotkey_label,
            hotkey_box,
            restore_btn,
            clear_btn,
            hint_label,
            err_label,
            preload_check,
            ok_btn,
            cancel_btn,
        ] {
            if !ctrl.is_null() {
                apply_font(ctrl, font);
            }
        }

        {
            let st = &mut *state_ptr;
            st.hotkey_box = hotkey_box;
            st.section_label = section_label;
            st.hotkey_label = hotkey_label;
            st.hint_label = hint_label;
            st.err_label = err_label;
            st.preload_check = preload_check;
        }

        ShowWindow(dlg, SW_SHOW);
        force_foreground_window(dlg);
        SetFocus(hotkey_box);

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
                // While recording, route keyboard messages straight to the
                // capture box. IsDialogMessageW would otherwise treat Alt
                // combinations as menu input and swallow WM_SYSKEYDOWN.
                let recording = (*state_ptr).recording;
                let key_message = matches!(
                    msg.message,
                    WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR | WM_CHAR
                );
                if recording && key_message && GetFocus() == (*state_ptr).hotkey_box {
                    SendMessageW((*state_ptr).hotkey_box, msg.message, msg.wParam, msg.lParam);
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
        DeleteObject(card_brush);
        DeleteObject(input_brush);
        drop(Box::from_raw(state_ptr));
        result
    }
}

unsafe fn apply_font(ctrl: HWND, font: HFONT) {
    windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
        ctrl,
        windows_sys::Win32::UI::WindowsAndMessaging::WM_SETFONT,
        font as usize,
        1,
    );
}

unsafe extern "system" fn hotkey_box_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_hotkey_box(hdc, hwnd, state);
            EndPaint(hwnd, &ps);
            0
        }
        WM_GETDLGCODE => DLGC_WANTALLKEYS as LRESULT,
        WM_LBUTTONDOWN => {
            SetFocus(hwnd);
            begin_recording(state);
            0
        }
        WM_SETFOCUS => {
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        windows_sys::Win32::UI::WindowsAndMessaging::WM_KILLFOCUS => {
            if state.recording {
                end_recording(state);
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !state.recording {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let vk = wparam as u32;
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let alt = GetKeyState(VK_MENU as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            let win = GetKeyState(VK_LWIN as i32) < 0 || GetKeyState(VK_RWIN as i32) < 0;
            let mut modifiers = 0;
            if ctrl {
                modifiers |= MOD_CONTROL;
            }
            if alt {
                modifiers |= MOD_ALT;
            }
            if shift {
                modifiers |= MOD_SHIFT;
            }
            if win {
                modifiers |= MOD_WIN;
            }

            if vk == VK_ESCAPE as u32 && modifiers == 0 {
                end_recording(state);
                return 0;
            }
            if (vk == VK_BACK as u32 || vk == VK_DELETE as u32) && modifiers == 0 {
                state.draft = None;
                end_recording(state);
                InvalidateRect(state.hotkey_box, null_mut(), 0);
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
                    state.draft = Some(hk);
                    end_recording(state);
                }
                Some(_) => {
                    set_error(state, "该组合不可用（需 Ctrl/Alt/Win 或功能键）");
                }
                None => {
                    set_error(state, "不支持的按键，请换组合");
                }
            }
            0
        }
        WM_SYSCHAR | WM_CHAR => {
            if state.recording {
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            if state.recording {
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_hotkey_box(hdc: HDC, hwnd: HWND, state: &SettingsState) {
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
    let old_font = SelectObject(hdc, state.font);
    let (text, color) = if state.recording {
        ("请按下组合键...".to_string(), state.muted_col)
    } else if let Some(hk) = &state.draft {
        (hk.display.clone(), state.text_col)
    } else {
        ("未设置（已禁用）".to_string(), state.muted_col)
    };
    SetTextColor(hdc, color);
    let mut wide = to_wide(&text);
    let mut text_rect = RECT {
        left: rc.left + scale(10, state.dpi),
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
    SelectObject(hdc, old_font);
}

unsafe extern "system" fn settings_dialog_proc(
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

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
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
            FillRect(hdc, &rc, state.bg_brush);
            let pad = scale(16, state.dpi);
            let card_top = scale(30, state.dpi);
            let card_bottom = card_top + scale(168, state.dpi);
            let old_brush = SelectObject(hdc, state.card_brush);
            let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
            RoundRect(
                hdc,
                pad,
                card_top,
                rc.right - pad,
                card_bottom,
                scale(10, state.dpi),
                scale(10, state.dpi),
            );
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_brush);
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLORDLG => state.bg_brush as LRESULT,
        WM_CTLCOLORBTN => {
            let ctrl = lparam as HWND;
            if ctrl == state.preload_check {
                let hdc = wparam as HDC;
                SetBkColor(hdc, state.card_col);
                SetTextColor(hdc, state.text_col);
                state.card_brush as LRESULT
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            let inside_card =
                ctrl == state.hotkey_label || ctrl == state.hint_label || ctrl == state.err_label;
            SetBkColor(
                hdc,
                if inside_card {
                    state.card_col
                } else {
                    state.bg_col
                },
            );
            SetTextColor(
                hdc,
                if ctrl == state.err_label {
                    state.error_col
                } else if ctrl == state.hotkey_label {
                    state.text_col
                } else {
                    state.muted_col
                },
            );
            let brush = if inside_card {
                state.card_brush
            } else {
                state.bg_brush
            };
            brush as LRESULT
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            if id == IDOK {
                if let Some(hk) = &state.draft {
                    if !(state.validate)(hk) {
                        set_error(state, "该热键已被其他程序占用，请更换组合");
                        SetFocus(state.hotkey_box);
                        return 0;
                    }
                }
                state.result = Some(SettingsDialogResult {
                    toggle_hotkey: state.draft.clone(),
                    preload_all_sites: SendMessageW(state.preload_check, BM_GETCHECK, 0, 0)
                        == BST_CHECKED as LRESULT,
                });
                state.done = true;
                return 0;
            }
            if id == IDCANCEL {
                state.result = None;
                state.done = true;
                return 0;
            }
            if id == ID_RESTORE_DEFAULT {
                state.draft = parse_hotkey("Ctrl+Alt+Space");
                end_recording(state);
                set_error(state, "");
                return 0;
            }
            if id == ID_CLEAR_HOTKEY {
                state.draft = None;
                end_recording(state);
                set_error(state, "");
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
