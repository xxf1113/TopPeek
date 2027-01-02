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
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetTextMetricsW, InvalidateRect,
    SelectObject, SetBkColor, SetBkMode, SetTextColor, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DEFAULT_PITCH, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_NORMAL,
    HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, TEXTMETRICW, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath,
    GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath,
    GdipDeletePen, GdipDrawLine, GdipDrawPath, GdipFillPath, GdipSetSmoothingMode, GpBrush,
    GpGraphics, GpPath, GpPen, GpSolidFill, SmoothingModeAntiAlias, UnitPixel,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, EM_SETMARGINS, EM_SETSEL, ODS_DISABLED, ODS_SELECTED, WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, TrackMouseEvent, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
    TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_LWIN, VK_MENU,
    VK_RETURN, VK_RWIN, VK_SHIFT, VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetMessageW, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, IsDialogMessageW, LoadCursorW, PostQuitMessage, RegisterClassExW, SendMessageW,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, BS_OWNERDRAW,
    CREATESTRUCTW, DLGC_WANTALLKEYS, EC_LEFTMARGIN, EC_RIGHTMARGIN, EN_KILLFOCUS, EN_SETFOCUS,
    ES_AUTOHSCROLL, GWLP_USERDATA, GWLP_WNDPROC, IDCANCEL, IDC_ARROW, IDC_HAND, IDOK, MSG,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORBTN, WM_CTLCOLORDLG, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DRAWITEM,
    WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_PAINT, WM_SETFOCUS, WM_SETFONT, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSEXW,
    WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_DLGMODALFRAME, WS_EX_TOPMOST, WS_POPUP,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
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

fn colorref_to_argb(c: u32) -> u32 {
    let r = c & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = (c >> 16) & 0xFF;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

const COL_LIGHT_BG: u32 = rgb(255, 255, 255);
const COL_LIGHT_INPUT_BG: u32 = rgb(255, 255, 255);
const COL_LIGHT_TEXT: u32 = rgb(25, 25, 25);
const COL_LIGHT_MUTED: u32 = rgb(96, 96, 92);
const COL_LIGHT_ERROR: u32 = rgb(212, 76, 71);
const COL_LIGHT_BORDER: u32 = rgb(228, 228, 224);
const COL_LIGHT_ACCENT: u32 = rgb(25, 25, 25);
const COL_LIGHT_HOVER: u32 = rgb(239, 239, 236);
const COL_LIGHT_TOGGLE_OFF: u32 = rgb(214, 214, 208);

const COL_DARK_BG: u32 = rgb(28, 30, 34);
const COL_DARK_INPUT_BG: u32 = rgb(34, 37, 43);
const COL_DARK_TEXT: u32 = rgb(240, 241, 244);
const COL_DARK_MUTED: u32 = rgb(156, 161, 172);
const COL_DARK_ERROR: u32 = rgb(248, 113, 113);
const COL_DARK_BORDER: u32 = rgb(46, 49, 56);
const COL_DARK_ACCENT: u32 = rgb(238, 240, 244);
const COL_DARK_HOVER: u32 = rgb(40, 44, 52);
const COL_DARK_TOGGLE_OFF: u32 = rgb(62, 66, 76);

const ID_URL_EDIT: isize = 201;
const ID_NAME_EDIT: isize = 202;
const ID_CLEAR_HOTKEY: i32 = 203;
const ID_AUTO_FOCUS: i32 = 204;
const SITE_HK_BOX_CLASS: &str = "TopHoverPanelSiteHotkeyBox";

struct HoverBtnTag {
    old_proc: isize,
    hovered: bool,
    tracking: bool,
}

struct DialogState {
    url_edit: HWND,
    name_edit: HWND,
    hotkey_box: HWND,
    auto_focus_btn: HWND,
    clear_btn: HWND,
    ok_btn: HWND,
    cancel_btn: HWND,
    err_label: HWND,
    url_box: RECT,
    name_box: RECT,
    footer_div_y: i32,
    dpi: u32,
    is_dark: bool,
    font: HFONT,
    small_font: HFONT,
    bg_col: u32,
    input_bg_col: u32,
    text_col: u32,
    muted_col: u32,
    error_col: u32,
    border_col: u32,
    accent_col: u32,
    hover_col: u32,
    toggle_off_col: u32,
    bg_brush: HBRUSH,
    input_brush: HBRUSH,
    hotkey_draft: Option<HotkeySpec>,
    auto_focus: bool,
    recording: bool,
    taken_hotkeys: Vec<(String, HotkeySpec)>,
    validate: Box<dyn FnMut(&HotkeySpec) -> bool>,
    btn_tags: Vec<*mut HoverBtnTag>,
    done: bool,
    result: Option<SiteDialogResult>,
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

unsafe fn add_round_rect(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let d = (r * 2.0).min(w).min(h).max(1.0);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
}

unsafe fn draw_round_box(
    g: *mut GpGraphics,
    rc: &RECT,
    radius: f32,
    fill: Option<u32>,
    border: Option<u32>,
) {
    let w = (rc.right - rc.left) as f32;
    let h = (rc.bottom - rc.top) as f32;
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        return;
    }
    add_round_rect(
        path,
        rc.left as f32 + 0.5,
        rc.top as f32 + 0.5,
        (w - 1.0).max(1.0),
        (h - 1.0).max(1.0),
        radius,
    );
    if let Some(col) = fill {
        let mut brush: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(colorref_to_argb(col), &mut brush) == 0 && !brush.is_null() {
            GdipFillPath(g, brush as *mut GpBrush, path);
            GdipDeleteBrush(brush as *mut GpBrush);
        }
    }
    if let Some(col) = border {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(colorref_to_argb(col), 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
}

unsafe extern "system" fn hover_btn_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tag_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HoverBtnTag;
    if tag_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let tag = &mut *tag_ptr;
    let old_proc = tag.old_proc;
    match msg {
        WM_MOUSEMOVE => {
            if !tag.tracking {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                tag.tracking = true;
            }
            if !tag.hovered {
                tag.hovered = true;
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        WM_MOUSELEAVE => {
            tag.tracking = false;
            if tag.hovered {
                tag.hovered = false;
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        WM_KEYDOWN if wparam as u32 == VK_SPACE as u32 => {
            // Keep Space toggle/click crisp on owner-draw controls
        }
        _ => {}
    }
    let orig: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
        std::mem::transmute(old_proc);
    CallWindowProcW(Some(orig), hwnd, msg, wparam, lparam)
}

unsafe fn attach_hover_btn(state: &mut DialogState, hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let old_proc = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
    let tag = Box::into_raw(Box::new(HoverBtnTag {
        old_proc,
        hovered: false,
        tracking: false,
    }));
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, tag as isize);
    SetWindowLongPtrW(hwnd, GWLP_WNDPROC, hover_btn_subclass_proc as *const () as isize);
    state.btn_tags.push(tag);
}

unsafe fn is_btn_hovered(hwnd: HWND) -> bool {
    let tag_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const HoverBtnTag;
    !tag_ptr.is_null() && (*tag_ptr).hovered
}

unsafe fn font_line_height(hwnd: HWND, font: HFONT, fallback: i32) -> i32 {
    let hdc = windows_sys::Win32::Graphics::Gdi::GetDC(hwnd);
    if hdc.is_null() {
        return fallback;
    }
    let old = SelectObject(hdc, font);
    let mut tm: TEXTMETRICW = std::mem::zeroed();
    let ok = GetTextMetricsW(hdc, &mut tm) != 0;
    SelectObject(hdc, old);
    windows_sys::Win32::Graphics::Gdi::ReleaseDC(hwnd, hdc);
    if ok && tm.tmHeight > 0 {
        tm.tmHeight
    } else {
        fallback
    }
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
        let is_dark = matches!(theme, Theme::Dark);
        let (
            bg_col,
            input_bg_col,
            text_col,
            muted_col,
            error_col,
            border_col,
            accent_col,
            hover_col,
            toggle_off_col,
            border_bgr,
            dark_mode,
        ) = if is_dark {
            (
                COL_DARK_BG,
                COL_DARK_INPUT_BG,
                COL_DARK_TEXT,
                COL_DARK_MUTED,
                COL_DARK_ERROR,
                COL_DARK_BORDER,
                COL_DARK_ACCENT,
                COL_DARK_HOVER,
                COL_DARK_TOGGLE_OFF,
                COL_DARK_BORDER,
                1i32,
            )
        } else {
            (
                COL_LIGHT_BG,
                COL_LIGHT_INPUT_BG,
                COL_LIGHT_TEXT,
                COL_LIGHT_MUTED,
                COL_LIGHT_ERROR,
                COL_LIGHT_BORDER,
                COL_LIGHT_ACCENT,
                COL_LIGHT_HOVER,
                COL_LIGHT_TOGGLE_OFF,
                COL_LIGHT_BORDER,
                0i32,
            )
        };

        let hinst = GetModuleHandleW(null_mut());
        let class_name = to_wide("TopHoverPanelSiteDialog");
        let hk_cls = to_wide(SITE_HK_BOX_CLASS);

        static DIALOG_CLASSES: std::sync::Once = std::sync::Once::new();
        DIALOG_CLASSES.call_once(|| {
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(site_dialog_proc);
            wc.hInstance = hinst;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.hbrBackground = null_mut();
            wc.lpszClassName = class_name.as_ptr();
            RegisterClassExW(&wc);

            let mut hwc: WNDCLASSEXW = std::mem::zeroed();
            hwc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            hwc.lpfnWndProc = Some(site_hotkey_box_proc);
            hwc.hInstance = hinst;
            hwc.hCursor = LoadCursorW(null_mut(), IDC_HAND);
            hwc.lpszClassName = hk_cls.as_ptr();
            RegisterClassExW(&hwc);
        });

        let want_cw = scale(404, dpi);
        let want_ch = scale(330, dpi);
        let font = create_dialog_font(dpi, 14, FW_NORMAL as i32);
        let small_font = create_dialog_font(dpi, 12, FW_NORMAL as i32);
        let bg_brush = CreateSolidBrush(bg_col);
        let input_brush = CreateSolidBrush(input_bg_col);
        let state = Box::new(DialogState {
            url_edit: null_mut(),
            name_edit: null_mut(),
            hotkey_box: null_mut(),
            auto_focus_btn: null_mut(),
            clear_btn: null_mut(),
            ok_btn: null_mut(),
            cancel_btn: null_mut(),
            err_label: null_mut(),
            url_box: std::mem::zeroed(),
            name_box: std::mem::zeroed(),
            footer_div_y: 0,
            dpi,
            is_dark,
            font,
            small_font,
            bg_col,
            input_bg_col,
            text_col,
            muted_col,
            error_col,
            border_col,
            accent_col,
            hover_col,
            toggle_off_col,
            bg_brush,
            input_brush,
            hotkey_draft: initial_hotkey.cloned(),
            auto_focus: initial_auto_focus,
            recording: false,
            taken_hotkeys: taken_hotkeys.to_vec(),
            validate,
            btn_tags: Vec::new(),
            done: false,
            result: None,
        });
        let state_ptr = Box::into_raw(state);

        let dlg = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_DLGMODALFRAME,
            class_name.as_ptr(),
            to_wide(title).as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            0,
            0,
            want_cw,
            want_ch,
            null_mut(),
            null_mut(),
            hinst,
            state_ptr as *mut _,
        );

        if dlg.is_null() {
            DeleteObject(font);
            DeleteObject(small_font);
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

        let mut wr: RECT = std::mem::zeroed();
        let mut cr: RECT = std::mem::zeroed();
        GetWindowRect(dlg, &mut wr);
        GetClientRect(dlg, &mut cr);
        let outer_w = want_cw + ((wr.right - wr.left) - (cr.right - cr.left));
        let outer_h = want_ch + ((wr.bottom - wr.top) - (cr.bottom - cr.top));
        let work = {
            use windows_sys::Win32::Foundation::POINT;
            use windows_sys::Win32::Graphics::Gdi::{
                GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
            };
            let hmon = MonitorFromPoint(
                POINT {
                    x: anchor_x,
                    y: anchor_y,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if !hmon.is_null() && GetMonitorInfoW(hmon, &mut mi) != 0 {
                mi.rcWork
            } else {
                let mon = primary_monitor();
                RECT {
                    left: mon.work_left,
                    top: mon.work_top,
                    right: mon.work_right,
                    bottom: mon.work_bottom,
                }
            }
        };
        let x = anchor_x.clamp(work.left + 8, (work.right - outer_w - 8).max(work.left));
        let y = anchor_y.clamp(work.top + 8, (work.bottom - outer_h - 8).max(work.top));
        SetWindowPos(
            dlg,
            null_mut(),
            x,
            y,
            outer_w,
            outer_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );

        GetClientRect(dlg, &mut cr);
        let cw_total = cr.right.max(1);
        let ch_total = cr.bottom.max(1);

        let pad = scale(20, dpi);
        let cw = cw_total - pad * 2;
        let label_h = scale(18, dpi);
        let box_h = scale(32, dpi);
        let btn_w = scale(84, dpi);
        let btn_h = scale(32, dpi);
        let clear_w = scale(62, dpi);
        let line_h = font_line_height(dlg, font, scale(18, dpi));
        let inner_edit_h = (line_h + scale(2, dpi)).min(box_h - scale(6, dpi));
        let inner_edit_dy = (box_h - inner_edit_h) / 2;
        let inner_inset = scale(3, dpi);
        let margin_px = scale(7, dpi) as usize;

        let static_cls = to_wide("STATIC");
        let edit_cls = to_wide("EDIT");
        let btn_cls = to_wide("BUTTON");

        let y1 = scale(16, dpi);
        let lbl_url = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("网址 (URL)").as_ptr(),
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
        let y2 = y1 + label_h + scale(5, dpi);
        let url_box = RECT {
            left: pad,
            top: y2,
            right: pad + cw,
            bottom: y2 + box_h,
        };
        let url_edit = CreateWindowExW(
            0,
            edit_cls.as_ptr(),
            to_wide(initial_url).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (ES_AUTOHSCROLL as u32),
            url_box.left + inner_inset,
            url_box.top + inner_edit_dy,
            (cw - inner_inset * 2).max(20),
            inner_edit_h,
            dlg,
            ID_URL_EDIT as HWND,
            hinst,
            null_mut(),
        );

        let y3 = y2 + box_h + scale(12, dpi);
        let lbl_name = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("名称（可选，留空自动识别）").as_ptr(),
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
        let y4 = y3 + label_h + scale(5, dpi);
        let name_box = RECT {
            left: pad,
            top: y4,
            right: pad + cw,
            bottom: y4 + box_h,
        };
        let name_edit = CreateWindowExW(
            0,
            edit_cls.as_ptr(),
            to_wide(initial_name).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (ES_AUTOHSCROLL as u32),
            name_box.left + inner_inset,
            name_box.top + inner_edit_dy,
            (cw - inner_inset * 2).max(20),
            inner_edit_h,
            dlg,
            ID_NAME_EDIT as HWND,
            hinst,
            null_mut(),
        );

        let y5 = y4 + box_h + scale(12, dpi);
        let lbl_hk = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            to_wide("直达快捷键（可选）").as_ptr(),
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
        let y6 = y5 + label_h + scale(5, dpi);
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
            box_h,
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
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_OWNERDRAW as u32),
            pad + hk_w + hk_gap,
            y6,
            clear_w,
            box_h,
            dlg,
            ID_CLEAR_HOTKEY as isize as HWND,
            hinst,
            null_mut(),
        );

        let y6_cb = y6 + box_h + scale(12, dpi);
        let cb_h = scale(26, dpi);
        let auto_focus_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("自动聚焦网页输入框（关闭后仅浏览不抢光标）").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_OWNERDRAW as u32),
            pad,
            y6_cb,
            cw,
            cb_h,
            dlg,
            ID_AUTO_FOCUS as isize as HWND,
            hinst,
            null_mut(),
        );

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

        let footer_h = scale(54, dpi);
        let footer_div_y = ch_total - footer_h;
        let btn_y = footer_div_y + (footer_h - btn_h) / 2;
        let cancel_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("取消").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_OWNERDRAW as u32),
            cw_total - pad - btn_w,
            btn_y,
            btn_w,
            btn_h,
            dlg,
            IDCANCEL as isize as HWND,
            hinst,
            null_mut(),
        );
        let ok_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            to_wide("确定").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_OWNERDRAW as u32),
            cw_total - pad - btn_w * 2 - scale(8, dpi),
            btn_y,
            btn_w,
            btn_h,
            dlg,
            IDOK as isize as HWND,
            hinst,
            null_mut(),
        );

        for ctrl in [lbl_url, lbl_name, lbl_hk, err_label] {
            if !ctrl.is_null() {
                SendMessageW(ctrl, WM_SETFONT, small_font as usize, 1);
            }
        }
        for ctrl in [url_edit, name_edit, hotkey_box, clear_btn, auto_focus_btn, ok_btn, cancel_btn] {
            if !ctrl.is_null() {
                SendMessageW(ctrl, WM_SETFONT, font as usize, 1);
            }
        }
        let margins_lparam = ((margin_px << 16) | margin_px) as LPARAM;
        SendMessageW(
            url_edit,
            EM_SETMARGINS,
            (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
            margins_lparam,
        );
        SendMessageW(
            name_edit,
            EM_SETMARGINS,
            (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
            margins_lparam,
        );

        {
            let st = &mut *state_ptr;
            st.url_edit = url_edit;
            st.name_edit = name_edit;
            st.hotkey_box = hotkey_box;
            st.auto_focus_btn = auto_focus_btn;
            st.clear_btn = clear_btn;
            st.ok_btn = ok_btn;
            st.cancel_btn = cancel_btn;
            st.err_label = err_label;
            st.url_box = url_box;
            st.name_box = name_box;
            st.footer_div_y = footer_div_y;
            attach_hover_btn(st, clear_btn);
            attach_hover_btn(st, auto_focus_btn);
            attach_hover_btn(st, ok_btn);
            attach_hover_btn(st, cancel_btn);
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
                } else if !st.recording && msg.message == WM_KEYDOWN && msg.wParam as u32 == VK_RETURN as u32 {
                    let focused = GetFocus();
                    if focused == st.cancel_btn {
                        SendMessageW(dlg, WM_COMMAND, IDCANCEL as usize, st.cancel_btn as LPARAM);
                    } else if focused == st.clear_btn {
                        SendMessageW(dlg, WM_COMMAND, ID_CLEAR_HOTKEY as usize, st.clear_btn as LPARAM);
                    } else if focused == st.auto_focus_btn {
                        SendMessageW(dlg, WM_COMMAND, ID_AUTO_FOCUS as usize, st.auto_focus_btn as LPARAM);
                    } else {
                        SendMessageW(dlg, WM_COMMAND, IDOK as usize, st.ok_btn as LPARAM);
                    }
                } else if !st.recording && msg.message == WM_KEYDOWN && msg.wParam as u32 == VK_ESCAPE as u32 {
                    SendMessageW(dlg, WM_COMMAND, IDCANCEL as usize, st.cancel_btn as LPARAM);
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
        let state = Box::from_raw(state_ptr);
        for tag in state.btn_tags {
            if !tag.is_null() {
                drop(Box::from_raw(tag));
            }
        }
        DeleteObject(state.font);
        DeleteObject(state.small_font);
        DeleteObject(state.bg_brush);
        DeleteObject(state.input_brush);
        result
    }
}

unsafe fn set_dialog_error(state: &DialogState, text: &str) {
    SetWindowTextW(state.err_label, to_wide(text).as_ptr());
    InvalidateRect(state.err_label, null_mut(), 1);
}

unsafe fn paint_owner_button(state: &DialogState, dis: &DRAWITEMSTRUCT) {
    let hdc = dis.hDC;
    let rc = dis.rcItem;
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    if mem_dc.is_null() {
        return;
    }
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if bmp.is_null() {
        DeleteDC(mem_dc);
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let local_rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &local_rc, state.bg_brush);

    let hovered = is_btn_hovered(dis.hwndItem);
    let pressed = (dis.itemState & ODS_SELECTED) != 0;
    let disabled = (dis.itemState & ODS_DISABLED) != 0;
    let is_toggle = dis.CtlID == ID_AUTO_FOCUS as u32;
    let is_primary = dis.CtlID == IDOK as u32;

    if is_toggle {
        let track_w = scale(36, state.dpi);
        let track_h = scale(20, state.dpi);
        let track_y = (h - track_h) / 2;
        let track_rc = RECT {
            left: 0,
            top: track_y,
            right: track_w,
            bottom: track_y + track_h,
        };
        let knob_d = scale(14, state.dpi);
        let knob_pad = (track_h - knob_d) / 2;
        let knob_x = if state.auto_focus {
            track_rc.right - knob_pad - knob_d
        } else {
            track_rc.left + knob_pad
        };
        let knob_rc = RECT {
            left: knob_x,
            top: track_y + knob_pad,
            right: knob_x + knob_d,
            bottom: track_y + knob_pad + knob_d,
        };
        let track_col = if state.auto_focus {
            state.accent_col
        } else if hovered {
            if state.is_dark {
                rgb(78, 84, 96)
            } else {
                rgb(196, 196, 190)
            }
        } else {
            state.toggle_off_col
        };
        let knob_col = if state.auto_focus && state.is_dark {
            rgb(20, 21, 24)
        } else {
            rgb(255, 255, 255)
        };
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            draw_round_box(g, &track_rc, track_h as f32 / 2.0, Some(track_col), None);
            draw_round_box(g, &knob_rc, knob_d as f32 / 2.0, Some(knob_col), None);
            GdipDeleteGraphics(g);
        }
        SetBkMode(mem_dc, TRANSPARENT as i32);
        let old_font = SelectObject(mem_dc, state.small_font);
        SetTextColor(mem_dc, state.text_col);
        let text = read_hwnd_text(dis.hwndItem);
        let mut wide = to_wide(&text);
        let mut text_rc = RECT {
            left: track_w + scale(10, state.dpi),
            top: 0,
            right: w,
            bottom: h,
        };
        DrawTextW(
            mem_dc,
            wide.as_mut_ptr(),
            -1,
            &mut text_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(mem_dc, old_font);
    } else {
        let radius = scale(6, state.dpi) as f32;
        let (fill, border, fg) = if is_primary {
            let bg = if state.is_dark {
                if pressed {
                    rgb(218, 222, 228)
                } else if hovered {
                    rgb(255, 255, 255)
                } else {
                    state.accent_col
                }
            } else if pressed {
                rgb(48, 48, 48)
            } else if hovered {
                rgb(52, 52, 52)
            } else {
                state.accent_col
            };
            let text = if state.is_dark {
                rgb(20, 21, 24)
            } else {
                rgb(255, 255, 255)
            };
            (bg, None, text)
        } else {
            let bg = if pressed || hovered {
                state.hover_col
            } else {
                state.bg_col
            };
            let fg = if disabled {
                state.muted_col
            } else {
                state.text_col
            };
            (bg, Some(state.border_col), fg)
        };
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            draw_round_box(g, &local_rc, radius, Some(fill), border);
            GdipDeleteGraphics(g);
        }
        SetBkMode(mem_dc, TRANSPARENT as i32);
        let old_font = SelectObject(mem_dc, state.font);
        SetTextColor(mem_dc, fg);
        let text = read_hwnd_text(dis.hwndItem);
        let mut wide = to_wide(&text);
        let mut text_rc = local_rc;
        DrawTextW(
            mem_dc,
            wide.as_mut_ptr(),
            -1,
            &mut text_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(mem_dc, old_font);
    }

    BitBlt(hdc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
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
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);
            let mem_dc = CreateCompatibleDC(hdc);
            if !mem_dc.is_null() {
                let bmp = CreateCompatibleBitmap(hdc, w, h);
                if !bmp.is_null() {
                    let old_bmp = SelectObject(mem_dc, bmp);
                    let local_rc = RECT {
                        left: 0,
                        top: 0,
                        right: w,
                        bottom: h,
                    };
                    FillRect(mem_dc, &local_rc, state.bg_brush);

                    let focused = GetFocus() == hwnd;
                    let fill = if state.recording {
                        state.hover_col
                    } else {
                        state.input_bg_col
                    };
                    let border = if state.recording || focused {
                        state.accent_col
                    } else {
                        state.border_col
                    };
                    let radius = scale(6, state.dpi) as f32;
                    let mut g: *mut GpGraphics = null_mut();
                    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
                        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                        draw_round_box(g, &local_rc, radius, Some(fill), Some(border));
                        GdipDeleteGraphics(g);
                    }

                    SetBkMode(mem_dc, TRANSPARENT as i32);
                    let old_font = SelectObject(mem_dc, state.font);
                    let (text, color) = if state.recording {
                        ("请按下组合键...".to_string(), state.accent_col)
                    } else if let Some(hk) = &state.hotkey_draft {
                        (hk.display.clone(), state.text_col)
                    } else {
                        ("未设置（点击录制）".to_string(), state.muted_col)
                    };
                    SetTextColor(mem_dc, color);
                    let mut wide = to_wide(&text);
                    let mut text_rect = RECT {
                        left: scale(10, state.dpi),
                        top: 0,
                        right: w - scale(10, state.dpi),
                        bottom: h,
                    };
                    DrawTextW(
                        mem_dc,
                        wide.as_mut_ptr(),
                        -1,
                        &mut text_rect,
                        DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX,
                    );
                    SelectObject(mem_dc, old_font);

                    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
                    SelectObject(mem_dc, old_bmp);
                    DeleteObject(bmp);
                }
                DeleteDC(mem_dc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_GETDLGCODE => {
            if state.recording {
                DLGC_WANTALLKEYS as LRESULT
            } else {
                0
            }
        }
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
            }
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !state.recording {
                let vk = wparam as u32;
                if vk == windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_SPACE as u32
                    || vk == windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_RETURN as u32
                {
                    state.recording = true;
                    set_dialog_error(state, "");
                    InvalidateRect(hwnd, null_mut(), 0);
                    return 0;
                }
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
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            FillRect(hdc, &rc, state.bg_brush);

            let focused = GetFocus();
            let radius = scale(6, state.dpi) as f32;
            let mut g: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(hdc, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                for (box_rc, edit_hwnd) in [
                    (state.url_box, state.url_edit),
                    (state.name_box, state.name_edit),
                ] {
                    let bcol = if focused == edit_hwnd {
                        state.accent_col
                    } else {
                        state.border_col
                    };
                    draw_round_box(g, &box_rc, radius, Some(state.input_bg_col), Some(bcol));
                }
                if state.footer_div_y > 0 {
                    let mut pen: *mut GpPen = null_mut();
                    if GdipCreatePen1(colorref_to_argb(state.border_col), 1.0, UnitPixel, &mut pen)
                        == 0
                        && !pen.is_null()
                    {
                        let y = state.footer_div_y as f32 + 0.5;
                        GdipDrawLine(g, pen, 0.0, y, rc.right as f32, y);
                        GdipDeletePen(pen);
                    }
                }
                GdipDeleteGraphics(g);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_DRAWITEM => {
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            paint_owner_button(state, dis);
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
        WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.bg_col);
            SetTextColor(hdc, state.text_col);
            state.bg_brush as LRESULT
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            let notify = ((wparam >> 16) & 0xFFFF) as u32;
            let ctrl = lparam as HWND;
            if (notify == EN_SETFOCUS || notify == EN_KILLFOCUS)
                && (ctrl == state.url_edit || ctrl == state.name_edit)
            {
                let box_rc = if ctrl == state.url_edit {
                    state.url_box
                } else {
                    state.name_box
                };
                InvalidateRect(hwnd, &box_rc, 0);
                return 0;
            }
            if id == ID_AUTO_FOCUS {
                state.auto_focus = !state.auto_focus;
                InvalidateRect(state.auto_focus_btn, null_mut(), 0);
                return 0;
            }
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
                    state.result = Some(SiteDialogResult {
                        name,
                        url,
                        hotkey: state.hotkey_draft.clone(),
                        auto_focus: state.auto_focus,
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

unsafe fn create_dialog_font(dpi: u32, size_dip: i32, weight: i32) -> HFONT {
    const CLEARTYPE_NATURAL_QUALITY: u32 = 6;
    let height = -scale(size_dip, dpi);
    let face = to_wide("Microsoft YaHei UI");
    CreateFontW(
        height,
        0,
        0,
        0,
        weight,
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
