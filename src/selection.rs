//! 划词文字解读：静默读取选中文字 + 光标旁现代圆角解读卡片。

use crate::config::{ScreenshotPrompt, SiteEntry, Theme};
use crate::tab_switcher::draw_site_icon_badge;
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
};
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, GetMonitorInfoW, GetTextExtentPoint32W,
    InvalidateRect, MonitorFromPoint, ReleaseDC, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, DT_CALCRECT, DT_CENTER, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_WORDBREAK, HBRUSH, HDC, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath,
    GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath,
    GdipDeletePen, GdipDrawLine, GdipDrawLines, GdipDrawPath, GdipFillPath, GdipSetPenEndCap,
    GdipSetPenLineJoin, GdipSetPenStartCap, GdipSetSmoothingMode, GpBrush, GpGraphics, GpPath,
    GpPen, GpSolidFill, LineCapRound, LineJoinRound, PointF as GpPointF, SmoothingModeHighQuality,
    UnitPixel,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Threading::Sleep;
use windows_sys::Win32::UI::Controls::{EM_SETMARGINS, WM_MOUSELEAVE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, SendInput, SetFocus, TrackMouseEvent, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, TME_LEAVE, TRACKMOUSEEVENT, VK_C, VK_CONTROL,
    VK_ESCAPE, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN,
    VK_SHIFT, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetParent,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindow,
    LoadCursorW, PostQuitMessage, RegisterClassExW, SendMessageW, SetCursor,
    SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage, CREATESTRUCTW,
    CS_DROPSHADOW, DLGC_WANTALLKEYS, EC_LEFTMARGIN, EC_RIGHTMARGIN, ES_AUTOHSCROLL, GUITHREADINFO,
    GWLP_USERDATA, GWLP_WNDPROC, IDC_ARROW, IDC_HAND, MSG, SW_SHOW, WA_INACTIVE, WM_ACTIVATE,
    WM_CANCELMODE, WM_CHAR, WM_CLOSE, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND,
    WM_GETDLGCODE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_SETFONT, WM_SETCURSOR, WNDCLASSEXW, WNDPROC, WS_CHILD, WS_CLIPCHILDREN, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const CARD_CLASS: &str = "TopPeekSelectionCard";
const EM_SETCUEBANNER: u32 = 0x1501;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CARD_WIDTH_DIP: i32 = 376;
const DEFAULT_PROMPT: &str = "请解读以下内容：";
const CUE_BANNER: &str = "输入指令，留空回车默认解读...";
const SWITCH_TO_SHOT_LABEL: &str = "改用截图 (Tab)";

pub enum SelectionCardOutcome {
    Send {
        prompt: String,
        target_site_idx: Option<usize>,
    },
    SwitchToScreenshot,
    Cancel,
}

// ---------------------------------------------------------------------------
// 双层静默获取选中文字
// ---------------------------------------------------------------------------

fn capture_via_uia() -> Option<String> {
    unsafe {
        let automation: IUIAutomation = CoCreateInstance(
            &CUIAutomation,
            None::<&windows::core::IUnknown>,
            CLSCTX_INPROC_SERVER,
        )
        .ok()?;
        let focused = automation.GetFocusedElement().ok()?;
        let pattern = focused
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .ok()?;
        let selection = pattern.GetSelection().ok()?;
        let count = selection.Length().ok()?;
        let mut out = String::new();
        for i in 0..count {
            if let Ok(range) = selection.GetElement(i) {
                if let Ok(text) = range.GetText(8192) {
                    out.push_str(&text.to_string());
                }
            }
        }
        let trimmed = out.trim();
        if trimmed.chars().count() >= 2 {
            Some(trimmed.to_string())
        } else {
            None
        }
    }
}

unsafe fn class_name_of(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

/// 桌面/资源管理器处于前台时，只有真正聚焦在 Edit 类控件上才尝试 Ctrl+C，避免误复制文件。
unsafe fn should_skip_clipboard_probe() -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() {
        return false;
    }
    let cls = class_name_of(fg);
    let is_shell = ["Progman", "WorkerW", "CabinetWClass"]
        .iter()
        .any(|c| cls.eq_ignore_ascii_case(c));
    if !is_shell {
        return false;
    }
    let tid = GetWindowThreadProcessId(fg, null_mut());
    let mut info: GUITHREADINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    let focus = if tid != 0 && GetGUIThreadInfo(tid, &mut info) != 0 {
        info.hwndFocus
    } else {
        null_mut()
    };
    let focus_cls = class_name_of(focus).to_ascii_lowercase();
    !focus_cls.contains("edit")
}

unsafe fn clipboard_unicode_after_open() -> Option<Vec<u16>> {
    if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
        return None;
    }
    let handle = GetClipboardData(CF_UNICODETEXT);
    if handle.is_null() {
        return None;
    }
    let ptr = GlobalLock(handle) as *const u16;
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let data = std::slice::from_raw_parts(ptr, len).to_vec();
    GlobalUnlock(handle);
    Some(data)
}

unsafe fn set_clipboard_unicode_after_open(data: &[u16]) -> bool {
    let bytes = (data.len() + 1) * std::mem::size_of::<u16>();
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
    if hmem.is_null() {
        return false;
    }
    let ptr = GlobalLock(hmem) as *mut u16;
    if ptr.is_null() {
        GlobalFree(hmem);
        return false;
    }
    if !data.is_empty() {
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
    }
    *ptr.add(data.len()) = 0;
    GlobalUnlock(hmem);
    if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
        GlobalFree(hmem);
        false
    } else {
        true
    }
}

unsafe fn restore_clipboard(backup: Option<&[u16]>) {
    if OpenClipboard(null_mut()) == 0 {
        return;
    }
    let _ = EmptyClipboard();
    if let Some(data) = backup {
        let _ = set_clipboard_unicode_after_open(data);
    }
    CloseClipboard();
}

pub fn write_text_to_clipboard(text: &str) -> bool {
    let data: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return false;
        }
        let ok = EmptyClipboard() != 0 && set_clipboard_unicode_after_open(&data);
        CloseClipboard();
        ok
    }
}

fn key_event(vk: u16, keyup: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if keyup { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn capture_via_clipboard() -> Option<String> {
    unsafe {
        if should_skip_clipboard_probe() {
            return None;
        }
        let seq_before = GetClipboardSequenceNumber();
        if OpenClipboard(null_mut()) == 0 {
            return None;
        }
        let backup = clipboard_unicode_after_open();
        CloseClipboard();

        let mut inputs: Vec<INPUT> = Vec::with_capacity(10);
        for vk in [VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN] {
            if GetAsyncKeyState(vk as i32) < 0 {
                inputs.push(key_event(vk, true));
            }
        }
        inputs.push(key_event(VK_CONTROL, false));
        inputs.push(key_event(VK_C, false));
        inputs.push(key_event(VK_C, true));
        inputs.push(key_event(VK_CONTROL, true));
        let sent = SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
        if sent != inputs.len() as u32 {
            return None;
        }

        let mut changed = false;
        for _ in 0..9 {
            Sleep(10);
            if GetClipboardSequenceNumber() != seq_before {
                changed = true;
                break;
            }
        }
        if !changed {
            return None;
        }
        if IsClipboardFormatAvailable(CF_HDROP) != 0 {
            restore_clipboard(backup.as_deref());
            return None;
        }
        if OpenClipboard(null_mut()) == 0 {
            return None;
        }
        let new_text = clipboard_unicode_after_open();
        let _ = EmptyClipboard();
        if let Some(data) = backup.as_deref() {
            let _ = set_clipboard_unicode_after_open(data);
        }
        CloseClipboard();
        let data = new_text?;
        let text = String::from_utf16_lossy(&data);
        let trimmed = text.trim();
        if trimmed.chars().count() >= 2 {
            Some(trimmed.to_string())
        } else {
            None
        }
    }
}

pub fn capture_selected_text() -> Option<String> {
    if let Some(text) = capture_via_uia() {
        return Some(text);
    }
    capture_via_clipboard()
}

// ---------------------------------------------------------------------------
// 光标旁现代圆角解读卡片
// ---------------------------------------------------------------------------

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const fn colorref_to_argb(c: u32) -> u32 {
    let r = c & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = (c >> 16) & 0xFF;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

fn blend_color(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mut out = 0u32;
    for shift in [0u32, 8, 16] {
        let ca = ((a >> shift) & 0xFF) as f32;
        let cb = ((b >> shift) & 0xFF) as f32;
        let value = (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32;
        out |= value << shift;
    }
    out
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

#[derive(Clone, Copy)]
struct CardPalette {
    bg: u32,
    preview_bg: u32,
    border: u32,
    text: u32,
    muted: u32,
    primary_bg: u32,
    primary_fg: u32,
    hover: u32,
    dark_mode: i32,
}

fn card_palette(theme: Theme) -> CardPalette {
    match theme {
        Theme::Light => CardPalette {
            bg: rgb(255, 255, 255),
            preview_bg: rgb(244, 244, 242),
            border: rgb(228, 228, 224),
            text: rgb(25, 25, 25),
            muted: rgb(96, 96, 92),
            primary_bg: rgb(25, 25, 25),
            primary_fg: rgb(255, 255, 255),
            hover: rgb(236, 236, 232),
            dark_mode: 0,
        },
        Theme::Dark => CardPalette {
            bg: rgb(28, 30, 34),
            preview_bg: rgb(36, 39, 45),
            border: rgb(46, 49, 56),
            text: rgb(240, 241, 244),
            muted: rgb(156, 161, 172),
            primary_bg: rgb(238, 240, 244),
            primary_fg: rgb(20, 21, 24),
            hover: rgb(43, 47, 55),
            dark_mode: 1,
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CardHover {
    Switch,
    Send,
    Chip(usize),
    Target,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextStyle {
    SingleCenter,
    SingleLeftEllipsis,
    Preview,
}

struct TextTask {
    rc: RECT,
    text: Vec<u16>,
    color: u32,
    small: bool,
    style: TextStyle,
}

struct CardState {
    pal: CardPalette,
    dpi: u32,
    font: HFONT,
    small_font: HFONT,
    bg_brush: HBRUSH,
    edit_brush: HBRUSH,
    edit_hwnd: HWND,
    edit_old_proc: isize,
    width: i32,
    height: i32,
    top_label: String,
    switch_rect: RECT,
    preview_rect: RECT,
    preview_text_rect: RECT,
    preview_text: String,
    input_rect: RECT,
    send_rect: RECT,
    chip_rects: Vec<RECT>,
    chip_kbd_rects: Vec<RECT>,
    chip_keys: Vec<String>,
    chip_texts: Vec<String>,
    target_rect: RECT,
    target_text: String,
    prompts: Vec<ScreenshotPrompt>,
    sites: Vec<SiteEntry>,
    site_names: Vec<String>,
    selected_site_idx: usize,
    hover: Option<CardHover>,
    tracking_leave: bool,
    ready: bool,
    done: bool,
    outcome: Option<SelectionCardOutcome>,
}

unsafe fn create_card_font(dpi: u32, size_dip: i32) -> HFONT {
    crate::ui_theme::create_ui_font(dpi, size_dip, false)
}

unsafe fn measure_text_width(hdc: HDC, font: HFONT, text: &str) -> i32 {
    if hdc.is_null() || text.is_empty() {
        return 0;
    }
    let old = SelectObject(hdc, font);
    let wide = to_wide(text);
    let mut sz: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(hdc, wide.as_ptr(), (wide.len() - 1) as i32, &mut sz);
    SelectObject(hdc, old);
    sz.cx
}

unsafe fn measure_line_height(hdc: HDC, font: HFONT, fallback: i32) -> i32 {
    if hdc.is_null() {
        return fallback;
    }
    let old = SelectObject(hdc, font);
    let sample = to_wide("Ag中");
    let mut sz: SIZE = std::mem::zeroed();
    let ok = GetTextExtentPoint32W(hdc, sample.as_ptr(), (sample.len() - 1) as i32, &mut sz);
    SelectObject(hdc, old);
    if ok != 0 && sz.cy > 0 {
        sz.cy
    } else {
        fallback
    }
}

unsafe fn measure_wrapped_height(
    hdc: HDC,
    font: HFONT,
    text: &str,
    max_width: i32,
    line_h: i32,
    max_lines: i32,
) -> i32 {
    if hdc.is_null() || text.is_empty() {
        return line_h;
    }
    let old = SelectObject(hdc, font);
    let mut wide = to_wide(text);
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: max_width.max(1),
        bottom: 0,
    };
    DrawTextW(
        hdc,
        wide.as_mut_ptr(),
        -1,
        &mut rc,
        DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL,
    );
    SelectObject(hdc, old);
    let h = rc.bottom - rc.top;
    h.clamp(line_h, line_h * max_lines.max(1))
}

fn collapse_preview_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim_end().to_string()
}

unsafe fn add_round_rect_path(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let d = (r * 2.0).min(w).min(h).max(0.0);
    if d <= 0.01 {
        GdipAddPathArc(path, x, y, 0.1, 0.1, 180.0, 90.0);
        GdipAddPathArc(path, x + w - 0.1, y, 0.1, 0.1, 270.0, 90.0);
        GdipAddPathArc(path, x + w - 0.1, y + h - 0.1, 0.1, 0.1, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - 0.1, 0.1, 0.1, 90.0, 90.0);
        GdipClosePathFigure(path);
        return;
    }
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
}

unsafe fn fill_round_rect(
    g: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill_col: u32,
    stroke_col: Option<u32>,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        return;
    }
    add_round_rect_path(path, x, y, w, h, r);
    let mut fill: *mut GpSolidFill = null_mut();
    if GdipCreateSolidFill(colorref_to_argb(fill_col), &mut fill) == 0 && !fill.is_null() {
        GdipFillPath(g, fill as *mut GpBrush, path);
        GdipDeleteBrush(fill as *mut GpBrush);
    }
    if let Some(sc) = stroke_col {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(colorref_to_argb(sc), 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
}

unsafe fn build_layout(
    state: &mut CardState,
    collapsed: &str,
    prompts: &[ScreenshotPrompt],
    site_names: &[String],
) {
    let dpi = state.dpi;
    let small_font = state.small_font;
    let pad_x = scale(14, dpi);
    let width = scale(CARD_WIDTH_DIP, dpi);
    let inner_w = width - pad_x * 2;
    let hdc = GetDC(null_mut());
    let measure_small = |text: &str| measure_text_width(hdc, small_font, text);

    let pad_top = scale(12, dpi);
    let top_h = scale(24, dpi);
    let switch_w = (measure_small(SWITCH_TO_SHOT_LABEL) + scale(20, dpi))
        .min(inner_w / 2)
        .max(scale(48, dpi));
    let switch_rect = RECT {
        left: width - pad_x - switch_w,
        top: pad_top,
        right: width - pad_x,
        bottom: pad_top + top_h,
    };

    let gap = scale(8, dpi);
    let preview_top = pad_top + top_h + gap;
    let preview_pad_x = scale(8, dpi);
    let preview_pad_y = scale(6, dpi);
    let line_h = measure_line_height(hdc, small_font, scale(17, dpi));
    let text_w = (inner_w - preview_pad_x * 2).max(1);
    let text_h = measure_wrapped_height(hdc, small_font, collapsed, text_w, line_h, 2);
    let preview_h = text_h + preview_pad_y * 2;
    let preview_rect = RECT {
        left: pad_x,
        top: preview_top,
        right: width - pad_x,
        bottom: preview_top + preview_h,
    };
    let preview_text_rect = RECT {
        left: pad_x + preview_pad_x,
        top: preview_top + preview_pad_y,
        right: width - pad_x - preview_pad_x,
        bottom: preview_top + preview_h - preview_pad_y,
    };

    let input_top = preview_rect.bottom + gap;
    let input_h = scale(36, dpi);
    let send_w = input_h;
    let input_gap = scale(8, dpi);
    let send_rect = RECT {
        left: width - pad_x - send_w,
        top: input_top,
        right: width - pad_x,
        bottom: input_top + input_h,
    };
    let input_rect = RECT {
        left: pad_x,
        top: input_top,
        right: send_rect.left - input_gap,
        bottom: input_top + input_h,
    };

    let bottom_top = input_top + input_h + scale(10, dpi);
    let capsule_h = scale(24, dpi);
    let row_gap = scale(6, dpi);
    let right_edge = width - pad_x;

    let target_pad = scale(10, dpi);
    let target_icon_sz = scale(14, dpi);
    let target_icon_gap = scale(5, dpi);
    let has_site_entries = !state.sites.is_empty();
    let max_target_w = scale(126, dpi);
    let target_w = if !site_names.is_empty() {
        let widest = site_names
            .iter()
            .map(|n| measure_small(n))
            .max()
            .unwrap_or(0);
        let icon_extra = if has_site_entries {
            target_icon_sz + target_icon_gap
        } else {
            0
        };
        (widest + icon_extra + target_pad * 2)
            .min(max_target_w)
            .max(scale(56, dpi))
    } else {
        0
    };

    let chip_gap = scale(6, dpi);
    let chip_pad_l = scale(5, dpi);
    let chip_pad_r = scale(8, dpi);
    let kbd_sz = scale(15, dpi);
    let kbd_gap = scale(5, dpi);
    let mut chip_rects = Vec::new();
    let mut chip_kbd_rects = Vec::new();
    let mut chip_keys = Vec::new();
    let mut chip_texts = Vec::new();

    // 流式多行自动换行，完整显示全部快捷提示词（最多 9 条对应 1-9 快捷键）
    let mut cur_x = pad_x;
    let mut cur_y = bottom_top;
    let max_chip_w = (right_edge - pad_x).max(scale(48, dpi));
    for (i, prompt) in prompts.iter().enumerate().take(9) {
        let label_raw = prompt.label.trim();
        let label_src = if label_raw.is_empty() {
            prompt.prompt.trim()
        } else {
            label_raw
        };
        let key_str = (i + 1).to_string();
        let natural_w = chip_pad_l + kbd_sz + kbd_gap + measure_small(label_src) + chip_pad_r;
        let chip_w = natural_w.min(max_chip_w).max(scale(36, dpi));
        if cur_x > pad_x && cur_x + chip_w > right_edge {
            cur_x = pad_x;
            cur_y += capsule_h + row_gap;
        }
        let kbd_y = cur_y + (capsule_h - kbd_sz) / 2;
        chip_rects.push(RECT {
            left: cur_x,
            top: cur_y,
            right: (cur_x + chip_w).min(right_edge),
            bottom: cur_y + capsule_h,
        });
        chip_kbd_rects.push(RECT {
            left: cur_x + chip_pad_l,
            top: kbd_y,
            right: cur_x + chip_pad_l + kbd_sz,
            bottom: kbd_y + kbd_sz,
        });
        chip_keys.push(key_str);
        chip_texts.push(label_src.to_string());
        cur_x += chip_w + chip_gap;
    }

    // 目标站点胶囊：若最后一行右侧剩余空间够则同行右对齐，否则自动另起一行右对齐
    let mut target_rect: RECT = std::mem::zeroed();
    let mut final_bottom = cur_y + capsule_h;
    if target_w > 0 {
        let need_new_row = !chip_rects.is_empty() && cur_x + target_w > right_edge;
        let target_y = if need_new_row {
            cur_y + capsule_h + row_gap
        } else {
            cur_y
        };
        target_rect = RECT {
            left: (right_edge - target_w).max(pad_x),
            top: target_y,
            right: right_edge,
            bottom: target_y + capsule_h,
        };
        final_bottom = target_rect.bottom;
    }

    if !hdc.is_null() {
        ReleaseDC(null_mut(), hdc);
    }
    state.width = width;
    state.height = final_bottom + scale(12, dpi);
    state.switch_rect = switch_rect;
    state.preview_rect = preview_rect;
    state.preview_text_rect = preview_text_rect;
    state.input_rect = input_rect;
    state.send_rect = send_rect;
    state.chip_rects = chip_rects;
    state.chip_kbd_rects = chip_kbd_rects;
    state.chip_keys = chip_keys;
    state.chip_texts = chip_texts;
    state.target_rect = target_rect;
}

unsafe fn compute_card_position(width: i32, height: i32, dpi: u32) -> (i32, i32) {
    let mut pt: POINT = std::mem::zeroed();
    GetCursorPos(&mut pt);
    let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let work = if GetMonitorInfoW(hmon, &mut mi) != 0 {
        mi.rcWork
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    };
    let off = scale(12, dpi);
    let mut x = pt.x + off;
    let mut y = pt.y + off;
    if x + width > work.right - 4 {
        x = pt.x - width - off;
    }
    if y + height > work.bottom - 4 {
        y = pt.y - height - off;
    }
    let min_x = work.left + 4;
    let max_x = (work.right - width - 4).max(min_x);
    let min_y = work.top + 4;
    let max_y = (work.bottom - height - 4).max(min_y);
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

fn pt_in_rect(rc: &RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

fn hit_test_card(state: &CardState, x: i32, y: i32) -> Option<CardHover> {
    if pt_in_rect(&state.switch_rect, x, y) {
        return Some(CardHover::Switch);
    }
    if pt_in_rect(&state.send_rect, x, y) {
        return Some(CardHover::Send);
    }
    for (i, rc) in state.chip_rects.iter().enumerate() {
        if pt_in_rect(rc, x, y) {
            return Some(CardHover::Chip(i));
        }
    }
    if state.site_names.len() > 1
        && state.target_rect.right > state.target_rect.left
        && pt_in_rect(&state.target_rect, x, y)
    {
        return Some(CardHover::Target);
    }
    None
}

unsafe fn read_hwnd_text(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
}

fn no_modifiers_down() -> bool {
    for vk in [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN] {
        if unsafe { (GetKeyState(vk as i32) as u16 & 0x8000) != 0 } {
            return false;
        }
    }
    true
}

fn digit_prompt_index(vk: u32) -> Option<usize> {
    if (b'1' as u32..=b'9' as u32).contains(&vk) {
        Some((vk - b'1' as u32) as usize)
    } else {
        None
    }
}

fn finish_card(state: &mut CardState, outcome: SelectionCardOutcome) {
    state.outcome = Some(outcome);
    state.done = true;
}

unsafe fn send_with_edit_text(state: &mut CardState) {
    let raw = read_hwnd_text(state.edit_hwnd);
    let trimmed = raw.trim();
    let prompt = if trimmed.is_empty() {
        DEFAULT_PROMPT.to_string()
    } else {
        trimmed.to_string()
    };
    let target = state.selected_site_idx;
    finish_card(
        state,
        SelectionCardOutcome::Send {
            prompt,
            target_site_idx: Some(target),
        },
    );
}

fn send_prompt_by_index(state: &mut CardState, idx: usize) -> bool {
    let Some(prompt) = state.prompts.get(idx).cloned() else {
        return false;
    };
    let mut target = state.selected_site_idx;
    if let Some(name) = prompt
        .target_site
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(pos) = state.site_names.iter().position(|n| n == name) {
            target = pos;
        }
    }
    finish_card(
        state,
        SelectionCardOutcome::Send {
            prompt: prompt.prompt.clone(),
            target_site_idx: Some(target),
        },
    );
    true
}

unsafe fn paint_card(hdc: HDC, state: &CardState) {
    let pal = state.pal;
    let dpi = state.dpi;
    let w = state.width.max(1);
    let h = state.height.max(1);
    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if mem_dc.is_null() || bmp.is_null() {
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem_dc.is_null() {
            DeleteDC(mem_dc);
        }
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);
    let full = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(mem_dc, &full, state.bg_brush);

    let switch_hover = state.hover == Some(CardHover::Switch);
    let send_hover = state.hover == Some(CardHover::Send);

    // 预先测量目标站点文字宽度，使图标 + 站点名在胶囊内严格水平居中
    let target_layout: Option<(Option<RECT>, RECT)> = if state.target_rect.right > state.target_rect.left {
        let tr = state.target_rect;
        let tw = tr.right - tr.left;
        let pad_h = scale(8, dpi);
        let has_site = state.sites.get(state.selected_site_idx).is_some();
        let icon_sz = scale(14, dpi);
        let icon_gap = scale(5, dpi);
        let wide_t = to_wide(&state.target_text);
        let mut tsz: SIZE = std::mem::zeroed();
        let old_f = SelectObject(mem_dc, state.small_font);
        if wide_t.len() > 1 {
            GetTextExtentPoint32W(mem_dc, wide_t.as_ptr(), (wide_t.len() - 1) as i32, &mut tsz);
        }
        SelectObject(mem_dc, old_f);
        if has_site {
            let max_text_w = (tw - pad_h * 2 - icon_sz - icon_gap).max(0);
            let text_w = tsz.cx.min(max_text_w);
            let content_w = icon_sz + icon_gap + text_w;
            let start_x = tr.left + ((tw - content_w) / 2).max(pad_h);
            let iy = tr.top + ((tr.bottom - tr.top) - icon_sz) / 2;
            let icon_rc = RECT {
                left: start_x,
                top: iy,
                right: start_x + icon_sz,
                bottom: iy + icon_sz,
            };
            let text_rc = RECT {
                left: icon_rc.right + icon_gap,
                top: tr.top,
                right: (tr.right - pad_h).max(icon_rc.right + icon_gap),
                bottom: tr.bottom,
            };
            Some((Some(icon_rc), text_rc))
        } else {
            let text_rc = RECT {
                left: tr.left + pad_h,
                top: tr.top,
                right: (tr.right - pad_h).max(tr.left + pad_h),
                bottom: tr.bottom,
            };
            Some((None, text_rc))
        }
    } else {
        None
    };

    // ---------- 阶段 1：纯 GDI+ 圆角块与边框 ----------
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);

        fill_round_rect(
            g,
            state.switch_rect.left as f32 + 0.5,
            state.switch_rect.top as f32 + 0.5,
            (state.switch_rect.right - state.switch_rect.left - 1) as f32,
            (state.switch_rect.bottom - state.switch_rect.top - 1) as f32,
            scale(6, dpi) as f32,
            if switch_hover { pal.hover } else { pal.bg },
            Some(pal.border),
        );

        fill_round_rect(
            g,
            state.preview_rect.left as f32,
            state.preview_rect.top as f32,
            (state.preview_rect.right - state.preview_rect.left) as f32,
            (state.preview_rect.bottom - state.preview_rect.top) as f32,
            scale(6, dpi) as f32,
            pal.preview_bg,
            None,
        );

        fill_round_rect(
            g,
            state.input_rect.left as f32 + 0.5,
            state.input_rect.top as f32 + 0.5,
            (state.input_rect.right - state.input_rect.left - 1) as f32,
            (state.input_rect.bottom - state.input_rect.top - 1) as f32,
            scale(8, dpi) as f32,
            pal.bg,
            Some(pal.border),
        );

        let send_toward = if pal.dark_mode != 0 {
            pal.bg
        } else {
            rgb(255, 255, 255)
        };
        let send_fill = if send_hover {
            blend_color(pal.primary_bg, send_toward, 0.14)
        } else {
            pal.primary_bg
        };
        fill_round_rect(
            g,
            state.send_rect.left as f32 + 0.5,
            state.send_rect.top as f32 + 0.5,
            (state.send_rect.right - state.send_rect.left - 1) as f32,
            (state.send_rect.bottom - state.send_rect.top - 1) as f32,
            scale(8, dpi) as f32,
            send_fill,
            None,
        );
        // 绘制发送按钮纸飞机矢量图标
        {
            let u = dpi as f32 / 96.0;
            let cx = (state.send_rect.left + state.send_rect.right) as f32 * 0.5 + 0.4 * u;
            let cy = (state.send_rect.top + state.send_rect.bottom) as f32 * 0.5;
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(
                colorref_to_argb(pal.primary_fg),
                (1.7 * u).max(1.4),
                UnitPixel,
                &mut pen,
            ) == 0
                && !pen.is_null()
            {
                GdipSetPenStartCap(pen, LineCapRound);
                GdipSetPenEndCap(pen, LineCapRound);
                GdipSetPenLineJoin(pen, LineJoinRound);
                let pts = [
                    GpPointF {
                        X: cx - 6.0 * u,
                        Y: cy - 5.2 * u,
                    },
                    GpPointF {
                        X: cx + 6.4 * u,
                        Y: cy,
                    },
                    GpPointF {
                        X: cx - 6.0 * u,
                        Y: cy + 5.2 * u,
                    },
                    GpPointF {
                        X: cx - 3.6 * u,
                        Y: cy,
                    },
                    GpPointF {
                        X: cx - 6.0 * u,
                        Y: cy - 5.2 * u,
                    },
                ];
                GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
                GdipDrawLine(g, pen, cx - 3.6 * u, cy, cx + 1.4 * u, cy);
                GdipDeletePen(pen);
            }
        }

        let chip_radius = scale(6, dpi) as f32;
        for (i, rc) in state.chip_rects.iter().enumerate() {
            let hovered = state.hover == Some(CardHover::Chip(i));
            let chip_h = (rc.bottom - rc.top - 1) as f32;
            fill_round_rect(
                g,
                rc.left as f32 + 0.5,
                rc.top as f32 + 0.5,
                (rc.right - rc.left - 1) as f32,
                chip_h,
                chip_radius,
                if hovered { pal.hover } else { pal.preview_bg },
                Some(pal.border),
            );
            if let Some(krc) = state.chip_kbd_rects.get(i) {
                fill_round_rect(
                    g,
                    krc.left as f32 + 0.5,
                    krc.top as f32 + 0.5,
                    (krc.right - krc.left - 1) as f32,
                    (krc.bottom - krc.top - 1) as f32,
                    scale(4, dpi) as f32,
                    pal.bg,
                    Some(pal.border),
                );
            }
        }

        if state.target_rect.right > state.target_rect.left {
            let hovered =
                state.site_names.len() > 1 && state.hover == Some(CardHover::Target);
            let th = (state.target_rect.bottom - state.target_rect.top - 1) as f32;
            fill_round_rect(
                g,
                state.target_rect.left as f32 + 0.5,
                state.target_rect.top as f32 + 0.5,
                (state.target_rect.right - state.target_rect.left - 1) as f32,
                th,
                chip_radius,
                if hovered { pal.hover } else { pal.preview_bg },
                Some(pal.border),
            );
            if let (Some(site), Some((Some(icon_rc), _))) = (
                state.sites.get(state.selected_site_idx),
                target_layout.as_ref(),
            ) {
                draw_site_icon_badge(mem_dc, g, site, icon_rc, state.small_font);
            }
        }
        GdipDeleteGraphics(g);
    }

    // ---------- 阶段 2：原生 GDI 文字 ----------
    let mut text_tasks: Vec<TextTask> = Vec::new();
    let pad_x = scale(14, dpi);
    let top_h = state.switch_rect.bottom - state.switch_rect.top;
    text_tasks.push(TextTask {
        rc: RECT {
            left: pad_x,
            top: state.switch_rect.top,
            right: (state.switch_rect.left - scale(8, dpi)).max(pad_x),
            bottom: state.switch_rect.top + top_h,
        },
        text: to_wide(&state.top_label),
        color: pal.muted,
        small: true,
        style: TextStyle::SingleLeftEllipsis,
    });
    text_tasks.push(TextTask {
        rc: state.switch_rect,
        text: to_wide(SWITCH_TO_SHOT_LABEL),
        color: if switch_hover { pal.text } else { pal.muted },
        small: true,
        style: TextStyle::SingleCenter,
    });
    if !state.preview_text.is_empty() {
        text_tasks.push(TextTask {
            rc: state.preview_text_rect,
            text: to_wide(&state.preview_text),
            color: pal.text,
            small: true,
            style: TextStyle::Preview,
        });
    }
    for (i, rc) in state.chip_rects.iter().enumerate() {
        if let (Some(krc), Some(kstr)) = (state.chip_kbd_rects.get(i), state.chip_keys.get(i)) {
            text_tasks.push(TextTask {
                rc: *krc,
                text: to_wide(kstr),
                color: pal.muted,
                small: true,
                style: TextStyle::SingleCenter,
            });
        }
        if let Some(label) = state.chip_texts.get(i) {
            let left = state
                .chip_kbd_rects
                .get(i)
                .map(|k| k.right + scale(5, dpi))
                .unwrap_or(rc.left + scale(6, dpi));
            let trc = RECT {
                left,
                top: rc.top,
                right: (rc.right - scale(7, dpi)).max(left),
                bottom: rc.bottom,
            };
            text_tasks.push(TextTask {
                rc: trc,
                text: to_wide(label),
                color: pal.text,
                small: true,
                style: TextStyle::SingleLeftEllipsis,
            });
        }
    }
    if let Some((icon_opt, text_rc)) = target_layout {
        text_tasks.push(TextTask {
            rc: text_rc,
            text: to_wide(&state.target_text),
            color: pal.muted,
            small: true,
            style: if icon_opt.is_some() {
                TextStyle::SingleLeftEllipsis
            } else {
                TextStyle::SingleCenter
            },
        });
    }

    SetBkMode(mem_dc, TRANSPARENT as i32);
    let old_font = SelectObject(mem_dc, state.font);
    for mut task in text_tasks {
        SelectObject(
            mem_dc,
            if task.small {
                state.small_font
            } else {
                state.font
            },
        );
        SetTextColor(mem_dc, task.color);
        let flags = match task.style {
            TextStyle::SingleCenter => {
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX
            }
            TextStyle::SingleLeftEllipsis => {
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX
            }
            TextStyle::Preview => {
                DT_LEFT | DT_TOP | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX | DT_EDITCONTROL
            }
        };
        DrawTextW(mem_dc, task.text.as_mut_ptr(), -1, &mut task.rc, flags);
    }
    SelectObject(mem_dc, old_font);

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CardState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_GETDLGCODE => return DLGC_WANTALLKEYS as LRESULT,
        WM_KEYDOWN => {
            let vk = wparam as u32;
            if vk == VK_RETURN as u32 {
                send_with_edit_text(state);
                return 0;
            }
            if vk == VK_TAB as u32 {
                finish_card(state, SelectionCardOutcome::SwitchToScreenshot);
                return 0;
            }
            if vk == VK_ESCAPE as u32 {
                finish_card(state, SelectionCardOutcome::Cancel);
                return 0;
            }
            if let Some(idx) = digit_prompt_index(vk) {
                if no_modifiers_down() && read_hwnd_text(state.edit_hwnd).trim().is_empty() {
                    if send_prompt_by_index(state, idx) {
                        return 0;
                    }
                }
            }
        }
        WM_CHAR => {
            let ch = wparam as u32;
            if ch == 13 || ch == 9 || ch == 27 {
                return 0;
            }
            if let Some(idx) = digit_prompt_index(ch) {
                if read_hwnd_text(state.edit_hwnd).trim().is_empty()
                    && idx < state.prompts.len().min(9)
                {
                    return 0;
                }
            }
        }
        WM_MOUSEWHEEL => {
            if state.site_names.len() > 1 {
                let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
                if delta != 0 {
                    let count = state.site_names.len();
                    if delta < 0 {
                        state.selected_site_idx = (state.selected_site_idx + 1) % count;
                    } else {
                        state.selected_site_idx = (state.selected_site_idx + count - 1) % count;
                    }
                    state.target_text = state
                        .site_names
                        .get(state.selected_site_idx)
                        .cloned()
                        .unwrap_or_default();
                    let parent = GetParent(hwnd);
                    if !parent.is_null() {
                        InvalidateRect(parent, null_mut(), 0);
                    }
                    return 0;
                }
            }
        }
        _ => {}
    }
    let old = std::mem::transmute::<isize, WNDPROC>(state.edit_old_proc);
    CallWindowProcW(old, hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn card_wnd_proc(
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
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CardState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_card(hdc, state);
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, state.pal.bg);
            SetTextColor(hdc, state.pal.text);
            state.edit_brush as LRESULT
        }
        WM_SETCURSOR => {
            let cur = match state.hover {
                Some(CardHover::Switch)
                | Some(CardHover::Send)
                | Some(CardHover::Chip(_))
                | Some(CardHover::Target) => IDC_HAND,
                None => IDC_ARROW,
            };
            SetCursor(LoadCursorW(null_mut(), cur));
            1
        }
        WM_MOUSEMOVE => {
            if !state.tracking_leave {
                state.tracking_leave = true;
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
            }
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            let new_hover = hit_test_card(state, x, y);
            if state.hover != new_hover {
                state.hover = new_hover;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            state.tracking_leave = false;
            if state.hover.take().is_some() {
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            if state.site_names.len() > 1 {
                let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
                if delta != 0 {
                    let count = state.site_names.len();
                    if delta < 0 {
                        state.selected_site_idx = (state.selected_site_idx + 1) % count;
                    } else {
                        state.selected_site_idx = (state.selected_site_idx + count - 1) % count;
                    }
                    state.target_text = state
                        .site_names
                        .get(state.selected_site_idx)
                        .cloned()
                        .unwrap_or_default();
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            if !state.edit_hwnd.is_null() && pt_in_rect(&state.input_rect, x, y) {
                SetFocus(state.edit_hwnd);
                return 0;
            }
            match hit_test_card(state, x, y) {
                Some(CardHover::Switch) => {
                    finish_card(state, SelectionCardOutcome::SwitchToScreenshot)
                }
                Some(CardHover::Send) => send_with_edit_text(state),
                Some(CardHover::Chip(idx)) => {
                    let _ = send_prompt_by_index(state, idx);
                }
                Some(CardHover::Target) => {
                    if state.site_names.len() > 1 {
                        state.selected_site_idx =
                            (state.selected_site_idx + 1) % state.site_names.len();
                        state.target_text = state
                            .site_names
                            .get(state.selected_site_idx)
                            .cloned()
                            .unwrap_or_default();
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                }
                None => {
                    if !state.edit_hwnd.is_null() {
                        SetFocus(state.edit_hwnd);
                    }
                }
            }
            0
        }
        WM_LBUTTONUP => 0,
        WM_KEYDOWN => {
            let vk = wparam as u32;
            if vk == VK_RETURN as u32 {
                send_with_edit_text(state);
                return 0;
            }
            if vk == VK_TAB as u32 {
                finish_card(state, SelectionCardOutcome::SwitchToScreenshot);
                return 0;
            }
            if vk == VK_ESCAPE as u32 {
                finish_card(state, SelectionCardOutcome::Cancel);
                return 0;
            }
            if let Some(idx) = digit_prompt_index(vk) {
                if no_modifiers_down() && read_hwnd_text(state.edit_hwnd).trim().is_empty() {
                    if send_prompt_by_index(state, idx) {
                        return 0;
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CHAR => {
            let ch = wparam as u32;
            if ch == 13 || ch == 9 || ch == 27 {
                return 0;
            }
            if let Some(idx) = digit_prompt_index(ch) {
                if read_hwnd_text(state.edit_hwnd).trim().is_empty()
                    && idx < state.prompts.len().min(9)
                {
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ACTIVATE => {
            let active = (wparam & 0xFFFF) as u32;
            let other = lparam as HWND;
            if state.ready
                && active == WA_INACTIVE
                && other != state.edit_hwnd
                && other != hwnd
            {
                finish_card(state, SelectionCardOutcome::Cancel);
            }
            0
        }
        WM_CANCELMODE | WM_CLOSE => {
            finish_card(state, SelectionCardOutcome::Cancel);
            0
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn show_selection_card(
    theme: Theme,
    selected_text: &str,
    prompts: &[ScreenshotPrompt],
    sites: &[SiteEntry],
    site_names: &[String],
    default_target_idx: usize,
    dpi: u32,
) -> SelectionCardOutcome {
    unsafe {
        let hinst = GetModuleHandleW(null_mut());
        let cls = to_wide(CARD_CLASS);
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_DROPSHADOW;
        wc.lpfnWndProc = Some(card_wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = cls.as_ptr();
        RegisterClassExW(&wc);

        let pal = card_palette(theme);
        let font = create_card_font(dpi, 13);
        let small_font = create_card_font(dpi, 12);
        let bg_brush = CreateSolidBrush(pal.bg);
        let edit_brush = CreateSolidBrush(pal.bg);

        let selected_site_idx = if site_names.is_empty() {
            0
        } else {
            default_target_idx.min(site_names.len() - 1)
        };
        let preview_src: String = selected_text.chars().take(600).collect();
        let preview_text = collapse_preview_text(&preview_src);

        let mut state = Box::new(CardState {
            pal,
            dpi,
            font,
            small_font,
            bg_brush,
            edit_brush,
            edit_hwnd: null_mut(),
            edit_old_proc: 0,
            width: 0,
            height: 0,
            top_label: format!("选中文字 · {} 字", selected_text.chars().count()),
            switch_rect: std::mem::zeroed(),
            preview_rect: std::mem::zeroed(),
            preview_text_rect: std::mem::zeroed(),
            preview_text,
            input_rect: std::mem::zeroed(),
            send_rect: std::mem::zeroed(),
            chip_rects: Vec::new(),
            chip_kbd_rects: Vec::new(),
            chip_keys: Vec::new(),
            chip_texts: Vec::new(),
            target_rect: std::mem::zeroed(),
            target_text: site_names.get(selected_site_idx).cloned().unwrap_or_default(),
            prompts: prompts.to_vec(),
            sites: sites.to_vec(),
            site_names: site_names.to_vec(),
            selected_site_idx,
            hover: None,
            tracking_leave: false,
            ready: false,
            done: false,
            outcome: None,
        });
        let collapsed = state.preview_text.clone();
        build_layout(&mut state, &collapsed, prompts, site_names);
        let (x, y) = compute_card_position(state.width, state.height, dpi);

        let state_ptr: *mut CardState = state.as_mut();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            to_wide("").as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            state.width,
            state.height,
            null_mut(),
            null_mut(),
            hinst,
            state_ptr as *mut _,
        );
        if hwnd.is_null() {
            DeleteObject(font);
            DeleteObject(small_font);
            DeleteObject(bg_brush);
            DeleteObject(edit_brush);
            return SelectionCardOutcome::Cancel;
        }

        crate::ui_theme::apply_rounded_dwm_frame(hwnd, theme, pal.border);

        let edit_inset_x = scale(11, dpi);
        let edit_h = scale(22, dpi);
        let edit_x = state.input_rect.left + edit_inset_x;
        let edit_w = (state.input_rect.right - state.input_rect.left - edit_inset_x * 2)
            .max(scale(20, dpi));
        let edit_y =
            state.input_rect.top + ((state.input_rect.bottom - state.input_rect.top) - edit_h) / 2;
        let edit = CreateWindowExW(
            0,
            to_wide("EDIT").as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | (ES_AUTOHSCROLL as u32),
            edit_x,
            edit_y,
            edit_w,
            edit_h,
            hwnd,
            null_mut(),
            hinst,
            null_mut(),
        );
        if !edit.is_null() {
            SendMessageW(edit, WM_SETFONT, font as usize, 0);
            let cue = to_wide(CUE_BANNER);
            SendMessageW(edit, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);
            let margin = scale(1, dpi);
            SendMessageW(
                edit,
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                ((margin << 16) | (margin & 0xFFFF)) as isize,
            );
            SetWindowLongPtrW(edit, GWLP_USERDATA, state_ptr as isize);
            let old = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_subclass_proc as *const () as isize);
            state.edit_old_proc = old;
            state.edit_hwnd = edit;
        }

        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        if !state.edit_hwnd.is_null() {
            SetFocus(state.edit_hwnd);
        }
        state.ready = true;

        let mut msg: MSG = std::mem::zeroed();
        while !state.done {
            let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
            if ret <= 0 {
                if ret == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let outcome = state.outcome.take().unwrap_or(SelectionCardOutcome::Cancel);
        if !state.edit_hwnd.is_null() && IsWindow(state.edit_hwnd) != 0 && state.edit_old_proc != 0 {
            SetWindowLongPtrW(state.edit_hwnd, GWLP_WNDPROC, state.edit_old_proc);
        }
        DestroyWindow(hwnd);
        DeleteObject(font);
        DeleteObject(small_font);
        DeleteObject(bg_brush);
        DeleteObject(edit_brush);
        outcome
    }
}
