use crate::config::{ScreenshotPrompt, SiteEntry, Theme};
use crate::tab_switcher::{
    badge_color, draw_custom_favicon, draw_site_icon, favicon_cache_path, site_icon, site_initial,
    SiteIcon,
};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Once;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, GdiFlush, GetDC, GetMonitorInfoW, InvalidateRect, MonitorFromPoint,
    ReleaseDC, ScreenToClient, SelectObject, SetBkMode, SetTextColor, UpdateWindow, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    FF_SWISS, FW_BOLD, FW_NORMAL, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    OUT_DEFAULT_PRECIS, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    CombineModeReplace, FillModeAlternate, FillModeWinding, GdipAddPathArc, GdipClosePathFigure,
    GdipCreateBitmapFromScan0, GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1,
    GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen,
    GdipDisposeImage, GdipDrawArc, GdipDrawLine, GdipDrawLines, GdipDrawPath, GdipDrawRectangleI,
    GdipFillPath, GdipFillPolygonI, GdipFillRectangleI, GdipResetClip, GdipSaveImageToStream,
    GdipSetClipRectI, GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap, GdipSetSmoothingMode,
    GpBitmap, GpBrush, GpGraphics, GpImage, GpPath, GpPen, GpSolidFill, LineCapRound, LineJoinRound,
    Point as GpPoint, PointF as GpPointF, SmoothingModeAntiAlias, UnitPixel,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, IsWindow, LoadCursorW, PostQuitMessage,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    CREATESTRUCTW, CS_DBLCLKS, GWLP_USERDATA, IDC_CROSS, IDC_HAND, IDC_SIZEALL, IDC_SIZENESW,
    IDC_SIZENWSE, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_SHOW, WM_CAPTURECHANGED, WM_CLOSE, WM_CREATE, WM_DESTROY, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

#[link(name = "ole32")]
extern "system" {
    fn CreateStreamOnHGlobal(
        hglobal: *mut c_void,
        fdeleteonrelease: i32,
        ppstm: *mut *mut c_void,
    ) -> i32;
    fn GetHGlobalFromStream(pstm: *mut c_void, phglobal: *mut *mut c_void) -> i32;
}

unsafe fn encode_bgra_to_png_memory(bits: *const u8, w: i32, h: i32) -> Option<Vec<u8>> {
    const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
    if bits.is_null() || w <= 0 || h <= 0 {
        return None;
    }
    let mut bitmap: *mut GpBitmap = null_mut();
    let stride = w.checked_mul(4)?;
    if GdipCreateBitmapFromScan0(w, h, stride, PIXEL_FORMAT_32BPP_ARGB, bits, &mut bitmap) != 0
        || bitmap.is_null()
    {
        return None;
    }
    let mut stream: *mut c_void = null_mut();
    if CreateStreamOnHGlobal(null_mut(), 1, &mut stream) != 0 || stream.is_null() {
        GdipDisposeImage(bitmap as *mut GpImage);
        return None;
    }
    let status = GdipSaveImageToStream(
        bitmap as *mut GpImage,
        stream,
        &PNG_ENCODER_CLSID,
        null(),
    );
    GdipDisposeImage(bitmap as *mut GpImage);

    let out = if status == 0 {
        // COM IStream::Seek (vtable index 5) with STREAM_SEEK_CUR (1) returns exact written size.
        let vtbl = *(stream as *const *const *const c_void);
        let seek_fn: unsafe extern "system" fn(*mut c_void, i64, u32, *mut u64) -> i32 =
            std::mem::transmute(*vtbl.add(5));
        let mut size: u64 = 0;
        if seek_fn(stream, 0, 1, &mut size) == 0 && size > 0 {
            let mut hglobal: *mut c_void = null_mut();
            if GetHGlobalFromStream(stream, &mut hglobal) == 0 && !hglobal.is_null() {
                let ptr = GlobalLock(hglobal) as *const u8;
                if !ptr.is_null() {
                    let bytes = std::slice::from_raw_parts(ptr, size as usize).to_vec();
                    GlobalUnlock(hglobal);
                    Some(bytes)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    // COM IUnknown::Release (vtable index 2); fDeleteOnRelease=1 frees the backing HGLOBAL.
    let vtbl = *(stream as *const *const *const c_void);
    let release_fn: unsafe extern "system" fn(*mut c_void) -> u32 =
        std::mem::transmute(*vtbl.add(2));
    release_fn(stream);
    out
}

const OVERLAY_CLASS: &str = "TopPeekScreenshotOverlay";
const CF_DIB: u32 = 8;
const PNG_ENCODER_CLSID: GUID = GUID {
    data1: 0x557C_F406,
    data2: 0x1A04,
    data3: 0x11D3,
    data4: [0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E],
};
static OVERLAY_CLASS_ONCE: Once = Once::new();

const ANNOTATION_RED: u32 = 0xFFEB5757;
const TOOLBAR_H_DIP: i32 = 42;
const TOOLBAR_PAD_DIP: i32 = 8;
const TOOLBAR_RADIUS_DIP: f32 = 10.0;
const TOOLBAR_ITEM_H_DIP: i32 = 28;
const TOOLBAR_ITEM_W_DIP: i32 = 30;
const TOOLBAR_CONFIRM_W_DIP: i32 = 32;
const TOOLBAR_GAP_DIP: i32 = 4;
const TOOLBAR_PROMPT_GAP_DIP: i32 = 6;
const TOOLBAR_DIVIDER_MARGIN_DIP: i32 = 6;
const TOOLBAR_MAX_PROMPTS: usize = 6;
const MIN_SELECTION_SIZE: i32 = 8;

pub struct CapturedScreenshot {
    pub png_bytes: Vec<u8>,
    pub dib_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub prompt: Option<String>,
    pub copy_only: bool,
    pub target_site_idx: Option<usize>,
    pub new_chat: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Selecting,
    Editing,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    None,
    Rect,
    Arrow,
    Mosaic,
}

#[derive(Clone, Copy)]
enum DragMode {
    None,
    SelectNew,
    MoveSelection { offset_x: i32, offset_y: i32 },
    ResizeCorner { anchor: POINT },
    DrawAnnotation,
}

#[derive(Clone)]
enum Annotation {
    Rect { rect: RECT },
    Arrow { start: POINT, end: POINT },
    Mosaic { rect: RECT },
}

#[derive(Clone)]
enum SiteMenuMode {
    Closed,
    SelectOnly,
    SendImmediately(Option<String>, bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BarAction {
    ToolRect,
    ToolArrow,
    ToolMosaic,
    Undo,
    Prompt(usize),
    TargetSite,
    ToggleNewChat,
    CopyOnly,
    Cancel,
    Confirm,
}

struct BarButton {
    rect: RECT,
    action: BarAction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitTarget {
    Bar(BarAction),
    SiteMenu(usize),
    Corner(usize),
    Inside,
    Outside,
}

struct OverlayState {
    desk_dc: HDC,
    dim_dc: HDC,
    buf_dc: HDC,
    desk_bits: *const u8,
    buf_bits: *mut u8,
    dpi: u32,
    bar_font: *mut c_void,
    dim_font: *mut c_void,
    vw: i32,
    vh: i32,
    vx: i32,
    vy: i32,
    theme: Theme,
    prompts: Vec<ScreenshotPrompt>,
    sites: Vec<SiteEntry>,
    site_names: Vec<String>,
    selected_site_idx: usize,
    site_menu_mode: SiteMenuMode,
    site_menu_rect: RECT,
    site_menu_items: Vec<(usize, RECT)>,
    site_menu_hover: Option<usize>,
    phase: Phase,
    tool: Tool,
    drag_mode: DragMode,
    drag_start: Option<POINT>,
    drag_current: POINT,
    sel_rect: RECT,
    annotations: Vec<Annotation>,
    hover_action: Option<BarAction>,
    bar_rect: RECT,
    bar_buttons: Vec<BarButton>,
    bar_dividers: Vec<i32>,
    confirmed_rect: Option<RECT>,
    confirmed_prompt: Option<String>,
    confirmed_copy_only: bool,
    new_chat: bool,
    new_chat_overridden: bool,
    confirmed_new_chat: bool,
    done: bool,
}

struct DeskSnapshot {
    dc: HDC,
    bmp: *mut c_void,
    old: HGDIOBJ,
}

impl Drop for DeskSnapshot {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

struct SectionSurface {
    dc: HDC,
    bmp: *mut c_void,
    old: HGDIOBJ,
}

impl Drop for SectionSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

struct OwnedSurface {
    dc: HDC,
    bmp: *mut c_void,
    old: HGDIOBJ,
}

impl Drop for OwnedSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

struct OverlayFont(*mut c_void);

impl Drop for OverlayFont {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteObject(self.0);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct ToolbarPalette {
    bg: u32,
    border: u32,
    shadow_layers: [u32; 3],
    text_fg: u32,
    icon_fg: u32,
    icon_disabled: u32,
    hover: u32,
    prompt_bg: u32,
    prompt_hover: u32,
    active_bg: u32,
    active_border: u32,
    new_chat_bg: u32,
    new_chat_border: u32,
    new_chat_icon: u32,
    divider: u32,
    confirm_bg: u32,
    confirm_fg: u32,
}

fn toolbar_palette(theme: Theme) -> ToolbarPalette {
    match theme {
        Theme::Light => ToolbarPalette {
            bg: argb(252, 255, 255, 255),
            border: argb(255, 227, 226, 223),
            shadow_layers: [argb(8, 0, 0, 0), argb(12, 0, 0, 0), argb(16, 0, 0, 0)],
            text_fg: bgr(0x37, 0x35, 0x2F),
            icon_fg: argb(255, 0x37, 0x35, 0x2F),
            icon_disabled: argb(255, 0xA9, 0xA8, 0xA5),
            hover: argb(255, 243, 242, 239),
            prompt_bg: argb(255, 247, 246, 243),
            prompt_hover: argb(255, 235, 234, 230),
            active_bg: argb(255, 239, 239, 237),
            active_border: argb(255, 224, 62, 62),
            new_chat_bg: argb(255, 235, 242, 255),
            new_chat_border: argb(255, 78, 134, 245),
            new_chat_icon: argb(255, 52, 110, 230),
            divider: argb(255, 233, 233, 231),
            confirm_bg: argb(255, 47, 46, 42),
            confirm_fg: argb(255, 255, 255, 255),
        },
        Theme::Dark => ToolbarPalette {
            bg: argb(250, 37, 37, 37),
            border: argb(255, 55, 55, 55),
            shadow_layers: [argb(18, 0, 0, 0), argb(24, 0, 0, 0), argb(30, 0, 0, 0)],
            text_fg: bgr(0xE6, 0xE5, 0xE3),
            icon_fg: argb(255, 0xE6, 0xE5, 0xE3),
            icon_disabled: argb(255, 0x6D, 0x6D, 0x6C),
            hover: argb(255, 47, 47, 47),
            prompt_bg: argb(255, 47, 47, 47),
            prompt_hover: argb(255, 62, 62, 62),
            active_bg: argb(255, 58, 58, 58),
            active_border: argb(255, 255, 107, 107),
            new_chat_bg: argb(255, 38, 52, 78),
            new_chat_border: argb(255, 108, 160, 255),
            new_chat_icon: argb(255, 128, 178, 255),
            divider: argb(255, 55, 55, 55),
            confirm_bg: argb(255, 230, 229, 227),
            confirm_fg: argb(255, 32, 32, 32),
        },
    }
}

fn scale(dip: i32, dpi: u32) -> i32 {
    ((dip as f64 * dpi as f64) / 96.0).round() as i32
}

fn scalef(dip: f32, dpi: u32) -> f32 {
    dip * dpi as f32 / 96.0
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

const fn bgr(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn point_from_lparam(lparam: LPARAM) -> POINT {
    POINT {
        x: (lparam as i16) as i32,
        y: ((lparam >> 16) as i16) as i32,
    }
}

fn clamp_point(vw: i32, vh: i32, pt: POINT) -> POINT {
    POINT {
        x: pt.x.clamp(0, vw.max(0)),
        y: pt.y.clamp(0, vh.max(0)),
    }
}

fn clamp_point_to_rect(pt: POINT, rect: RECT) -> POINT {
    POINT {
        x: pt.x.clamp(rect.left, rect.right),
        y: pt.y.clamp(rect.top, rect.bottom),
    }
}

fn normalize_rect(a: POINT, b: POINT) -> RECT {
    RECT {
        left: a.x.min(b.x),
        top: a.y.min(b.y),
        right: a.x.max(b.x),
        bottom: a.y.max(b.y),
    }
}

fn selection_rect(vw: i32, vh: i32, a: POINT, b: POINT) -> RECT {
    normalize_rect(clamp_point(vw, vh, a), clamp_point(vw, vh, b))
}

fn clamp_monitor_to_overlay(rc_monitor: RECT, vx: i32, vy: i32, vw: i32, vh: i32) -> RECT {
    let vw = vw.max(0);
    let vh = vh.max(0);
    RECT {
        left: rc_monitor.left.saturating_sub(vx).clamp(0, vw),
        top: rc_monitor.top.saturating_sub(vy).clamp(0, vh),
        right: rc_monitor.right.saturating_sub(vx).clamp(0, vw),
        bottom: rc_monitor.bottom.saturating_sub(vy).clamp(0, vh),
    }
}

unsafe fn monitor_rect_for_point(vx: i32, vy: i32, vw: i32, vh: i32, client_pt: POINT) -> RECT {
    let fallback = RECT {
        left: 0,
        top: 0,
        right: vw.max(0),
        bottom: vh.max(0),
    };
    let screen_pt = POINT {
        x: vx.saturating_add(client_pt.x),
        y: vy.saturating_add(client_pt.y),
    };
    let monitor = MonitorFromPoint(screen_pt, MONITOR_DEFAULTTONEAREST);
    if monitor.is_null() {
        return fallback;
    }
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(monitor, &mut info) == 0 {
        return fallback;
    }
    let rect = clamp_monitor_to_overlay(info.rcMonitor, vx, vy, vw, vh);
    if rect.right - rect.left <= 0 || rect.bottom - rect.top <= 0 {
        fallback
    } else {
        rect
    }
}

fn resolve_select_new_release(
    vw: i32,
    vh: i32,
    start: POINT,
    end: POINT,
    click_monitor: RECT,
) -> Option<RECT> {
    let rect = selection_rect(vw, vh, start, end);
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if w >= MIN_SELECTION_SIZE && h >= MIN_SELECTION_SIZE {
        Some(rect)
    } else if w < MIN_SELECTION_SIZE && h < MIN_SELECTION_SIZE {
        let mw = click_monitor.right - click_monitor.left;
        let mh = click_monitor.bottom - click_monitor.top;
        (mw >= MIN_SELECTION_SIZE && mh >= MIN_SELECTION_SIZE).then_some(click_monitor)
    } else {
        None
    }
}

unsafe fn monitor_rect_for_rect(state: &OverlayState, rect: RECT) -> RECT {
    let center = POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    };
    monitor_rect_for_point(state.vx, state.vy, state.vw, state.vh, center)
}

fn rect_intersection(a: RECT, b: RECT) -> Option<RECT> {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);
    let right = a.right.min(b.right);
    let bottom = a.bottom.min(b.bottom);
    (right > left && bottom > top).then_some(RECT {
        left,
        top,
        right,
        bottom,
    })
}

fn rects_equal(a: RECT, b: RECT) -> bool {
    a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom
}

fn point_in_rect(pt: POINT, rect: RECT) -> bool {
    pt.x >= rect.left && pt.x < rect.right && pt.y >= rect.top && pt.y < rect.bottom
}

fn handle_rect(sel: RECT, idx: usize, dpi: u32) -> RECT {
    let (x, y) = match idx {
        0 => (sel.left, sel.top),
        1 => (sel.right, sel.top),
        2 => (sel.right, sel.bottom),
        _ => (sel.left, sel.bottom),
    };
    let size = scale(8, dpi);
    let half = size / 2;
    RECT {
        left: x - half,
        top: y - half,
        right: x - half + size,
        bottom: y - half + size,
    }
}

fn handle_hit_rect(sel: RECT, idx: usize, dpi: u32) -> RECT {
    let r = handle_rect(sel, idx, dpi);
    let pad = scale(4, dpi);
    RECT {
        left: r.left - pad,
        top: r.top - pad,
        right: r.right + pad,
        bottom: r.bottom + pad,
    }
}

fn opposite_corner(sel: RECT, idx: usize) -> POINT {
    match idx {
        0 => POINT {
            x: sel.right,
            y: sel.bottom,
        },
        1 => POINT {
            x: sel.left,
            y: sel.bottom,
        },
        2 => POINT {
            x: sel.left,
            y: sel.top,
        },
        _ => POINT {
            x: sel.right,
            y: sel.top,
        },
    }
}

fn resize_axis(anchor: i32, target: i32, max: i32) -> i32 {
    let t = target.clamp(0, max);
    if (t - anchor).abs() >= 8 {
        return t;
    }
    let sign = if t > anchor {
        1
    } else if t < anchor {
        -1
    } else if anchor + 8 <= max {
        1
    } else {
        -1
    };
    let mut candidate = anchor + sign * 8;
    if candidate < 0 || candidate > max {
        candidate = anchor - sign * 8;
    }
    candidate.clamp(0, max)
}

fn resize_selection(vw: i32, vh: i32, anchor: POINT, cursor: POINT) -> RECT {
    let p = clamp_point(vw, vh, cursor);
    let adjusted = POINT {
        x: resize_axis(anchor.x, p.x, vw),
        y: resize_axis(anchor.y, p.y, vh),
    };
    normalize_rect(anchor, adjusted)
}

fn prompt_display_label(prompt: &ScreenshotPrompt) -> String {
    prompt.label.chars().take(6).collect()
}

fn bound_site_for_prompt<'a>(
    sites: &'a [SiteEntry],
    prompt: &ScreenshotPrompt,
) -> Option<&'a SiteEntry> {
    let target = prompt
        .target_site
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    sites
        .iter()
        .find(|s| s.name == target)
        .or_else(|| sites.iter().find(|s| s.name.eq_ignore_ascii_case(target)))
}

fn site_has_image_icon(site: &SiteEntry) -> bool {
    site_icon(site) != SiteIcon::Initial
        || favicon_cache_path(&site.url).is_some_and(|p| p.is_file())
}

fn prompt_icon_rect(btn_rect: RECT, dpi: u32) -> RECT {
    let icon_sz = scale(14, dpi).max(12);
    let left = btn_rect.left + scale(8, dpi);
    let top = btn_rect.top + ((btn_rect.bottom - btn_rect.top) - icon_sz) / 2;
    RECT {
        left,
        top,
        right: left + icon_sz,
        bottom: top + icon_sz,
    }
}

fn site_menu_icon_rect(item_rect: RECT, dpi: u32) -> RECT {
    let icon_sz = scale(14, dpi).max(12);
    let left = item_rect.left + scale(26, dpi);
    let top = item_rect.top + ((item_rect.bottom - item_rect.top) - icon_sz) / 2;
    RECT {
        left,
        top,
        right: left + icon_sz,
        bottom: top + icon_sz,
    }
}

unsafe fn draw_site_icon_gp(g: *mut GpGraphics, site: &SiteEntry, icon_rc: &RECT, dpi: u32) {
    let builtin = site_icon(site);
    if builtin != SiteIcon::Initial {
        draw_site_icon(g, icon_rc, builtin);
    } else if let Some(path) = favicon_cache_path(&site.url) {
        if !draw_custom_favicon(g, icon_rc, &path) {
            draw_round_rect(
                g,
                icon_rc,
                scalef(4.0, dpi),
                Some(badge_color(site)),
                None,
                0.0,
            );
        }
    } else {
        draw_round_rect(
            g,
            icon_rc,
            scalef(4.0, dpi),
            Some(badge_color(site)),
            None,
            0.0,
        );
    }
}

unsafe fn draw_site_initial_if_needed(
    state: &OverlayState,
    site: &SiteEntry,
    icon_rc: RECT,
    restore_color: u32,
) {
    if site_has_image_icon(site) {
        return;
    }
    let initial = wide(&site_initial(site).to_string());
    let prev_f = SelectObject(state.buf_dc, state.dim_font);
    SetTextColor(state.buf_dc, bgr(255, 255, 255));
    let mut irc = icon_rc;
    DrawTextW(
        state.buf_dc,
        initial.as_ptr(),
        -1,
        &mut irc,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(state.buf_dc, prev_f);
    SetTextColor(state.buf_dc, restore_color);
}

fn site_display_label(name: &str) -> String {
    if name.chars().count() > 8 {
        let mut label: String = name.chars().take(7).collect();
        label.push('…');
        label
    } else {
        name.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_mosaic_to_bgra(
    dst_bits: *mut u8,
    dst_w: i32,
    dst_h: i32,
    src_bits: *const u8,
    src_w: i32,
    src_h: i32,
    rect: RECT,
    offset_x: i32,
    offset_y: i32,
    clip: RECT,
    block_px: i32,
) {
    if dst_bits.is_null()
        || src_bits.is_null()
        || dst_w <= 0
        || dst_h <= 0
        || src_w <= 0
        || src_h <= 0
    {
        return;
    }
    let block_px = block_px.max(1);
    let dst_rect = RECT {
        left: rect.left + offset_x,
        top: rect.top + offset_y,
        right: rect.right + offset_x,
        bottom: rect.bottom + offset_y,
    };
    let left = dst_rect.left.max(clip.left).max(0);
    let top = dst_rect.top.max(clip.top).max(0);
    let right = dst_rect.right.min(clip.right).min(dst_w);
    let bottom = dst_rect.bottom.min(clip.bottom).min(dst_h);
    if right <= left || bottom <= top {
        return;
    }
    let dst_stride = dst_w as usize * 4;
    let src_stride = src_w as usize * 4;
    let dst_len = dst_stride * dst_h as usize;
    let src_len = src_stride * src_h as usize;
    unsafe {
        let dst = std::slice::from_raw_parts_mut(dst_bits, dst_len);
        let src = std::slice::from_raw_parts(src_bits, src_len);
        let mut by = top;
        while by < bottom {
            let bh = block_px.min(bottom - by);
            let sy0 = (by - offset_y).max(rect.top).max(0);
            let sy1 = (by + bh - offset_y).min(rect.bottom).min(src_h);
            let mut bx = left;
            while bx < right {
                let bw = block_px.min(right - bx);
                let sx0 = (bx - offset_x).max(rect.left).max(0);
                let sx1 = (bx + bw - offset_x).min(rect.right).min(src_w);
                if sx1 > sx0 && sy1 > sy0 {
                    let mut sum_b: u64 = 0;
                    let mut sum_g: u64 = 0;
                    let mut sum_r: u64 = 0;
                    let mut count: u64 = 0;
                    for sy in sy0..sy1 {
                        let row = sy as usize * src_stride;
                        for sx in sx0..sx1 {
                            let i = row + sx as usize * 4;
                            sum_b += src[i] as u64;
                            sum_g += src[i + 1] as u64;
                            sum_r += src[i + 2] as u64;
                            count += 1;
                        }
                    }
                    if let (Some(b), Some(g), Some(r)) = (
                        sum_b.checked_div(count),
                        sum_g.checked_div(count),
                        sum_r.checked_div(count),
                    ) {
                        let b = b as u8;
                        let g = g as u8;
                        let r = r as u8;
                        for dy in by..by + bh {
                            let row = dy as usize * dst_stride;
                            for dx in bx..bx + bw {
                                let i = row + dx as usize * 4;
                                dst[i] = b;
                                dst[i + 1] = g;
                                dst[i + 2] = r;
                                dst[i + 3] = 255;
                            }
                        }
                    }
                }
                bx += bw;
            }
            by += bh;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_mosaics_to_buffer(
    dst_bits: *mut u8,
    dst_w: i32,
    dst_h: i32,
    src_bits: *const u8,
    src_w: i32,
    src_h: i32,
    annotations: &[Annotation],
    preview: Option<&Annotation>,
    offset_x: i32,
    offset_y: i32,
    clip: RECT,
    block_px: i32,
) {
    for annotation in annotations.iter().chain(preview) {
        if let Annotation::Mosaic { rect } = annotation {
            apply_mosaic_to_bgra(
                dst_bits,
                dst_w,
                dst_h,
                src_bits,
                src_w,
                src_h,
                *rect,
                offset_x,
                offset_y,
                clip,
                block_px,
            );
        }
    }
}

fn current_selection(state: &OverlayState) -> Option<RECT> {
    if state.phase == Phase::Editing {
        let r = state.sel_rect;
        return (r.right > r.left && r.bottom > r.top).then_some(r);
    }
    if matches!(state.drag_mode, DragMode::SelectNew) {
        let start = state.drag_start?;
        let r = selection_rect(state.vw, state.vh, start, state.drag_current);
        return (r.right > r.left && r.bottom > r.top).then_some(r);
    }
    None
}

fn make_annotation(tool: Tool, start: POINT, end: POINT, sel: RECT) -> Option<Annotation> {
    match tool {
        Tool::Rect => {
            let a = clamp_point_to_rect(start, sel);
            let b = clamp_point_to_rect(end, sel);
            let r = normalize_rect(a, b);
            let clipped = rect_intersection(r, sel)?;
            (clipped.right - clipped.left > 1 && clipped.bottom - clipped.top > 1)
                .then_some(Annotation::Rect { rect: clipped })
        }
        Tool::Arrow => {
            let a = clamp_point_to_rect(start, sel);
            let b = clamp_point_to_rect(end, sel);
            let dx = (b.x - a.x) as i64;
            let dy = (b.y - a.y) as i64;
            (dx * dx + dy * dy >= 4).then_some(Annotation::Arrow { start: a, end: b })
        }
        Tool::Mosaic => {
            let a = clamp_point_to_rect(start, sel);
            let b = clamp_point_to_rect(end, sel);
            let clipped = rect_intersection(normalize_rect(a, b), sel)?;
            (clipped.right - clipped.left >= 4 && clipped.bottom - clipped.top >= 4)
                .then_some(Annotation::Mosaic { rect: clipped })
        }
        Tool::None => None,
    }
}

fn annotation_preview(state: &OverlayState) -> Option<Annotation> {
    if state.phase != Phase::Editing || !matches!(state.drag_mode, DragMode::DrawAnnotation) {
        return None;
    }
    let start = state.drag_start?;
    make_annotation(state.tool, start, state.drag_current, state.sel_rect)
}

fn hit_test(state: &OverlayState, pt: POINT) -> HitTarget {
    if state.phase == Phase::Editing {
        if !matches!(&state.site_menu_mode, SiteMenuMode::Closed) {
            for &(idx, rect) in &state.site_menu_items {
                if point_in_rect(pt, rect) {
                    return HitTarget::SiteMenu(idx);
                }
            }
        }
        for button in &state.bar_buttons {
            if point_in_rect(pt, button.rect) {
                return HitTarget::Bar(button.action);
            }
        }
        if state.tool == Tool::None {
            for idx in 0..4 {
                if point_in_rect(pt, handle_hit_rect(state.sel_rect, idx, state.dpi)) {
                    return HitTarget::Corner(idx);
                }
            }
        }
        if point_in_rect(pt, state.sel_rect) {
            return HitTarget::Inside;
        }
    }
    HitTarget::Outside
}

unsafe fn measure_text_size_with_font(
    state: &OverlayState,
    font: *mut c_void,
    text: &str,
) -> (i32, i32) {
    if font.is_null() || state.buf_dc.is_null() {
        return (
            (text.chars().count() as i32 * scale(8, state.dpi)).max(1),
            scale(16, state.dpi),
        );
    }
    let wide_text = wide(text);
    let old = SelectObject(state.buf_dc, font);
    SetBkMode(state.buf_dc, TRANSPARENT as i32);
    let mut measure = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    DrawTextW(
        state.buf_dc,
        wide_text.as_ptr(),
        -1,
        &mut measure,
        DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(state.buf_dc, old);
    (
        (measure.right - measure.left).max(1),
        (measure.bottom - measure.top).max(1),
    )
}

unsafe fn measure_text_width(state: &OverlayState, text: &str) -> i32 {
    measure_text_size_with_font(state, state.bar_font, text).0
}

unsafe fn relayout_toolbar(state: &mut OverlayState) {
    state.bar_buttons.clear();
    state.bar_dividers.clear();
    if state.phase != Phase::Editing {
        state.bar_rect = std::mem::zeroed();
        return;
    }
    let dpi = state.dpi;
    let pad = scale(TOOLBAR_PAD_DIP, dpi);
    let item_w = scale(TOOLBAR_ITEM_W_DIP, dpi);
    let item_h = scale(TOOLBAR_ITEM_H_DIP, dpi);
    let item_gap = scale(TOOLBAR_GAP_DIP, dpi);
    let prompt_gap = scale(TOOLBAR_PROMPT_GAP_DIP, dpi);
    let divider_margin = scale(TOOLBAR_DIVIDER_MARGIN_DIP, dpi);
    let divider_w = scale(1, dpi).max(1);
    let confirm_w = scale(TOOLBAR_CONFIRM_W_DIP, dpi);
    let edge_margin = scale(8, dpi);
    let mut items: Vec<(BarAction, i32, i32)> = Vec::new();
    let mut rel = pad;

    items.push((BarAction::ToolRect, item_w, rel));
    rel += item_w + item_gap;
    items.push((BarAction::ToolArrow, item_w, rel));
    rel += item_w + item_gap;
    items.push((BarAction::ToolMosaic, item_w, rel));
    rel += item_w + item_gap;
    items.push((BarAction::Undo, item_w, rel));
    rel += item_w + divider_margin;
    let mut dividers = vec![rel];
    rel += divider_w + divider_margin;

    let prompt_entries: Vec<(usize, String, i32)> = state
        .prompts
        .iter()
        .enumerate()
        .take(TOOLBAR_MAX_PROMPTS)
        .map(|(idx, prompt)| {
            let label = prompt_display_label(prompt);
            let text_w = measure_text_width(state, &label);
            let width = if bound_site_for_prompt(&state.sites, prompt).is_some() {
                scale(8, dpi) + scale(14, dpi).max(12) + scale(5, dpi) + text_w + scale(9, dpi)
            } else {
                text_w + scale(20, dpi)
            };
            (idx, label, width)
        })
        .collect();
    for (i, (idx, _label, width)) in prompt_entries.iter().enumerate() {
        if i > 0 {
            rel += prompt_gap;
        }
        items.push((BarAction::Prompt(*idx), *width, rel));
        rel += *width;
    }
    if !prompt_entries.is_empty() {
        rel += divider_margin;
        dividers.push(rel);
        rel += divider_w + divider_margin;
    }

    if state.site_names.len() > 1 {
        let selected = state.selected_site_idx.min(state.site_names.len() - 1);
        let site_label = site_display_label(&state.site_names[selected]);
        let has_icon = state.sites.get(selected).is_some();
        let icon_extra = if has_icon {
            scale(14, dpi).max(12) + scale(5, dpi)
        } else {
            0
        };
        let site_w = (measure_text_width(state, &site_label) + icon_extra + scale(30, dpi))
            .max(item_w);
        items.push((BarAction::TargetSite, site_w, rel));
        rel += site_w + item_gap;
    }
    if !state.site_names.is_empty() {
        items.push((BarAction::ToggleNewChat, item_w, rel));
        rel += item_w + item_gap;
    }
    items.push((BarAction::CopyOnly, item_w, rel));
    rel += item_w + item_gap;
    items.push((BarAction::Cancel, item_w, rel));
    rel += item_w + item_gap;
    items.push((BarAction::Confirm, confirm_w, rel));
    rel += confirm_w;

    let bar_w = rel + pad;
    let bar_h = scale(TOOLBAR_H_DIP, dpi);
    let sel = state.sel_rect;
    let bounds = monitor_rect_for_rect(state, sel);
    let mut top = sel.bottom + edge_margin;
    if top + bar_h > bounds.bottom - edge_margin {
        let above = sel.top - bar_h - edge_margin;
        if above >= bounds.top + edge_margin {
            top = above;
        } else {
            top = sel.bottom - bar_h - scale(10, dpi);
        }
    }
    top = top.clamp(bounds.top, (bounds.bottom - bar_h).max(bounds.top));
    let min_left = bounds.left + edge_margin;
    let max_left = (bounds.right - bar_w - edge_margin).max(min_left);
    let left = (sel.right - bar_w).clamp(min_left, max_left);
    state.bar_rect = RECT {
        left,
        top,
        right: left + bar_w,
        bottom: top + bar_h,
    };
    let item_top = top + (bar_h - item_h) / 2;
    state.bar_buttons = items
        .into_iter()
        .map(|(action, width, rel_x)| BarButton {
            rect: RECT {
                left: left + rel_x,
                top: item_top,
                right: left + rel_x + width,
                bottom: item_top + item_h,
            },
            action,
        })
        .collect();
    state.bar_dividers = dividers.into_iter().map(|x| left + x).collect();
}

unsafe fn relayout_site_menu(state: &mut OverlayState) {
    state.site_menu_items.clear();
    state.site_menu_hover = None;
    if matches!(&state.site_menu_mode, SiteMenuMode::Closed) || state.site_names.is_empty() {
        state.site_menu_rect = std::mem::zeroed();
        return;
    }
    let dpi = state.dpi;
    let edge = scale(8, dpi);
    let gap = scale(6, dpi);
    let pad = scale(6, dpi);
    let item_h = scale(30, dpi);
    let max_text_w = state
        .site_names
        .iter()
        .map(|name| measure_text_width(state, name))
        .max()
        .unwrap_or(0);
    let bounds = monitor_rect_for_rect(state, state.sel_rect);
    let bounds_w = bounds.right - bounds.left;
    let menu_w = (max_text_w + scale(74, dpi))
        .max(scale(172, dpi))
        .min((bounds_w - edge * 2).max(scale(120, dpi)));
    let menu_h = pad * 2 + item_h * state.site_names.len() as i32;
    let bar = state.bar_rect;
    let mut top = bar.top - menu_h - gap;
    if top < bounds.top + edge {
        top = bar.bottom + gap;
    }
    top = top.clamp(bounds.top, (bounds.bottom - menu_h).max(bounds.top));
    let min_left = bounds.left + edge;
    let max_left = (bounds.right - menu_w - edge).max(min_left);
    let left = (bar.right - menu_w).clamp(min_left, max_left);
    state.site_menu_rect = RECT {
        left,
        top,
        right: left + menu_w,
        bottom: top + menu_h,
    };
    let item_left = left + pad;
    let item_right = left + menu_w - pad;
    state.site_menu_items = (0..state.site_names.len())
        .map(|idx| {
            let item_top = top + pad + idx as i32 * item_h;
            (
                idx,
                RECT {
                    left: item_left,
                    top: item_top,
                    right: item_right,
                    bottom: item_top + item_h,
                },
            )
        })
        .collect();
}

unsafe fn create_overlay_font(face_name: &str, height_dip: i32, weight: i32, dpi: u32) -> *mut c_void {
    let face = wide(face_name);
    CreateFontW(
        -scale(height_dip, dpi),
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
        crate::ui_theme::CLEARTYPE_NATURAL_QUALITY,
        (DEFAULT_PITCH | FF_SWISS) as u32,
        face.as_ptr(),
    )
}

unsafe fn draw_round_rect(
    g: *mut GpGraphics,
    rc: &RECT,
    radius: f32,
    fill: Option<u32>,
    stroke: Option<u32>,
    stroke_width: f32,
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
    let d = (radius * 2.0).clamp(1.0, w.min(h));
    let x = rc.left as f32;
    let y = rc.top as f32;
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    if let Some(color) = fill {
        let mut brush: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(color, &mut brush) == 0 && !brush.is_null() {
            GdipFillPath(g, brush as *mut GpBrush, path);
            GdipDeleteBrush(brush as *mut GpBrush);
        }
    }
    if let Some(color) = stroke {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(color, stroke_width.max(0.5), UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
}

unsafe fn fill_rect_gp(g: *mut GpGraphics, rc: &RECT, color: u32) {
    if rc.right <= rc.left || rc.bottom <= rc.top {
        return;
    }
    let mut brush: *mut GpSolidFill = null_mut();
    if GdipCreateSolidFill(color, &mut brush) == 0 && !brush.is_null() {
        GdipFillRectangleI(
            g,
            brush as *mut GpBrush,
            rc.left,
            rc.top,
            rc.right - rc.left,
            rc.bottom - rc.top,
        );
        GdipDeleteBrush(brush as *mut GpBrush);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_arrow(
    g: *mut GpGraphics,
    pen: *mut GpPen,
    brush: *mut GpBrush,
    start: POINT,
    end: POINT,
    offset_x: i32,
    offset_y: i32,
    dpi: u32,
) {
    let sx = (start.x + offset_x) as f32;
    let sy = (start.y + offset_y) as f32;
    let ex = (end.x + offset_x) as f32;
    let ey = (end.y + offset_y) as f32;
    let dx = ex - sx;
    let dy = ey - sy;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.5 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let max_head = scalef(12.0, dpi).max(8.0);
    let head_len = max_head.min(len);
    let base_x = ex - ux * head_len;
    let base_y = ey - uy * head_len;
    if len > head_len {
        GdipDrawLine(g, pen, sx, sy, base_x, base_y);
    }
    if brush.is_null() {
        return;
    }
    let half = head_len * 26.0_f32.to_radians().tan();
    let nx = -uy;
    let ny = ux;
    let points = [
        GpPoint {
            X: ex.round() as i32,
            Y: ey.round() as i32,
        },
        GpPoint {
            X: (base_x + nx * half).round() as i32,
            Y: (base_y + ny * half).round() as i32,
        },
        GpPoint {
            X: (base_x - nx * half).round() as i32,
            Y: (base_y - ny * half).round() as i32,
        },
    ];
    GdipFillPolygonI(g, brush, points.as_ptr(), 3, FillModeWinding);
}

unsafe fn draw_annotations(
    g: *mut GpGraphics,
    annotations: &[Annotation],
    preview: Option<&Annotation>,
    offset_x: i32,
    offset_y: i32,
    clip: RECT,
    dpi: u32,
) {
    if annotations.is_empty() && preview.is_none() {
        return;
    }
    if clip.right <= clip.left || clip.bottom <= clip.top {
        return;
    }
    GdipSetClipRectI(
        g,
        clip.left,
        clip.top,
        clip.right - clip.left,
        clip.bottom - clip.top,
        CombineModeReplace,
    );
    let pen_w = scalef(2.5, dpi).max(2.0);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(ANNOTATION_RED, pen_w, UnitPixel, &mut pen) != 0 || pen.is_null() {
        return;
    }
    let mut brush: *mut GpSolidFill = null_mut();
    if GdipCreateSolidFill(ANNOTATION_RED, &mut brush) != 0 {
        brush = null_mut();
    }
    let draw_one = |ann: &Annotation| {
        match ann {
            Annotation::Rect { rect } => {
                let x = rect.left + offset_x;
                let y = rect.top + offset_y;
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                if w > 0 && h > 0 {
                    GdipDrawRectangleI(g, pen, x, y, w, h);
                }
            }
            Annotation::Arrow { start, end } => {
                draw_arrow(
                    g,
                    pen,
                    brush as *mut GpBrush,
                    *start,
                    *end,
                    offset_x,
                    offset_y,
                    dpi,
                );
            }
            Annotation::Mosaic { .. } => {}
        }
    };
    for ann in annotations {
        draw_one(ann);
    }
    if let Some(preview) = preview {
        draw_one(preview);
    }
    if !brush.is_null() {
        GdipDeleteBrush(brush as *mut GpBrush);
    }
    GdipDeletePen(pen);
}

unsafe fn create_icon_pen(color: u32, width: f32) -> *mut GpPen {
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(color, width, UnitPixel, &mut pen) != 0 || pen.is_null() {
        return null_mut();
    }
    GdipSetPenStartCap(pen, LineCapRound);
    GdipSetPenEndCap(pen, LineCapRound);
    GdipSetPenLineJoin(pen, LineJoinRound);
    pen
}

unsafe fn draw_toolbar_background(g: *mut GpGraphics, state: &OverlayState) {
    if state.bar_rect.right <= state.bar_rect.left || state.bar_rect.bottom <= state.bar_rect.top {
        return;
    }
    let dpi = state.dpi;
    let pal = toolbar_palette(state.theme);
    let bar = state.bar_rect;
    for (idx, (dy, expand)) in [(6, 2), (3, 1), (1, 0)].iter().enumerate() {
        let e = scale(*expand, dpi);
        let shadow_rc = RECT {
            left: bar.left - e,
            top: bar.top + scale(*dy, dpi) - e,
            right: bar.right + e,
            bottom: bar.bottom + scale(*dy, dpi) + e,
        };
        draw_round_rect(
            g,
            &shadow_rc,
            scalef(TOOLBAR_RADIUS_DIP, dpi) + e as f32,
            Some(pal.shadow_layers[idx]),
            None,
            0.0,
        );
    }
    draw_round_rect(
        g,
        &bar,
        scalef(TOOLBAR_RADIUS_DIP, dpi),
        Some(pal.bg),
        Some(pal.border),
        scalef(1.0, dpi).max(1.0),
    );
    let divider_inset = scale(10, dpi);
    let divider_w = scale(1, dpi).max(1);
    for &x in &state.bar_dividers {
        let line = RECT {
            left: x,
            top: bar.top + divider_inset,
            right: x + divider_w,
            bottom: bar.bottom - divider_inset,
        };
        fill_rect_gp(g, &line, pal.divider);
    }
    let button_radius = scalef(6.0, dpi);
    let confirm_radius = scalef(7.0, dpi);
    let stroke_w = scalef(1.0, dpi).max(1.0);
    for button in &state.bar_buttons {
        let active = matches!(
            (button.action, state.tool),
            (BarAction::ToolRect, Tool::Rect)
                | (BarAction::ToolArrow, Tool::Arrow)
                | (BarAction::ToolMosaic, Tool::Mosaic)
        );
        let new_chat_active = button.action == BarAction::ToggleNewChat && state.new_chat;
        let disabled = button.action == BarAction::Undo && state.annotations.is_empty();
        let hovered = !disabled && state.hover_action == Some(button.action);
        let menu_open = !matches!(&state.site_menu_mode, SiteMenuMode::Closed);
        if matches!(button.action, BarAction::Prompt(_)) {
            let bg = if hovered { pal.prompt_hover } else { pal.prompt_bg };
            draw_round_rect(g, &button.rect, button_radius, Some(bg), None, 0.0);
        } else if button.action == BarAction::Confirm {
            draw_round_rect(g, &button.rect, confirm_radius, Some(pal.confirm_bg), None, 0.0);
        } else if new_chat_active {
            draw_round_rect(
                g,
                &button.rect,
                button_radius,
                Some(pal.new_chat_bg),
                Some(pal.new_chat_border),
                stroke_w,
            );
        } else if active {
            draw_round_rect(
                g,
                &button.rect,
                button_radius,
                Some(pal.active_bg),
                Some(pal.active_border),
                stroke_w,
            );
        } else if hovered || (button.action == BarAction::TargetSite && menu_open) {
            draw_round_rect(g, &button.rect, button_radius, Some(pal.hover), None, 0.0);
        }
    }
}

unsafe fn draw_toolbar_icons(g: *mut GpGraphics, state: &OverlayState) {
    if state.bar_buttons.is_empty() {
        return;
    }
    let dpi = state.dpi;
    let pal = toolbar_palette(state.theme);
    let factor = dpi as f32 / 96.0;
    let base_w = scalef(1.55, dpi).max(1.3);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    for button in &state.bar_buttons {
        let cx = (button.rect.left + button.rect.right) as f32 / 2.0;
        let cy = (button.rect.top + button.rect.bottom) as f32 / 2.0;
        let pt = |x: f32, y: f32| GpPointF {
            X: cx + x * factor,
            Y: cy + y * factor,
        };
        match button.action {
            BarAction::ToolRect => {
                let active = state.tool == Tool::Rect;
                let color = if active { pal.active_border } else { pal.icon_fg };
                let w = scalef(13.0, dpi);
                let h = scalef(10.0, dpi);
                let rc = RECT {
                    left: (cx - w / 2.0).round() as i32,
                    top: (cy - h / 2.0).round() as i32,
                    right: (cx + w / 2.0).round() as i32,
                    bottom: (cy + h / 2.0).round() as i32,
                };
                draw_round_rect(g, &rc, scalef(2.0, dpi), None, Some(color), base_w);
            }
            BarAction::ToolArrow => {
                let active = state.tool == Tool::Arrow;
                let color = if active { pal.active_border } else { pal.icon_fg };
                let pen = create_icon_pen(color, base_w);
                if pen.is_null() {
                    continue;
                }
                let start = pt(-5.0, 5.0);
                let tip = pt(5.0, -5.0);
                GdipDrawLine(g, pen, start.X, start.Y, tip.X, tip.Y);
                let wings = [pt(0.5, -5.0), pt(5.0, -5.0), pt(5.0, -0.5)];
                GdipDrawLines(g, pen, wings.as_ptr(), wings.len() as i32);
                GdipDeletePen(pen);
            }
            BarAction::ToolMosaic => {
                let active = state.tool == Tool::Mosaic;
                let color = if active { pal.active_border } else { pal.icon_fg };
                let cell = 3.0 * factor;
                let step = 4.0 * factor;
                for (gx, gy) in [(0, 0), (2, 0), (1, 1), (0, 2), (2, 2)] {
                    let x = cx + (gx as f32 - 1.0) * step - cell / 2.0;
                    let y = cy + (gy as f32 - 1.0) * step - cell / 2.0;
                    let rc = RECT {
                        left: x.round() as i32,
                        top: y.round() as i32,
                        right: (x + cell).round() as i32,
                        bottom: (y + cell).round() as i32,
                    };
                    fill_rect_gp(g, &rc, color);
                }
            }
            BarAction::Undo => {
                let disabled = state.annotations.is_empty();
                let color = if disabled { pal.icon_disabled } else { pal.icon_fg };
                let pen = create_icon_pen(color, base_w);
                if pen.is_null() {
                    continue;
                }
                let line_start = pt(-6.0, -2.0);
                let line_end = pt(2.0, -2.0);
                GdipDrawLine(g, pen, line_start.X, line_start.Y, line_end.X, line_end.Y);
                GdipDrawArc(
                    g,
                    pen,
                    cx - 2.0 * factor,
                    cy - 2.0 * factor,
                    8.0 * factor,
                    8.0 * factor,
                    -90.0,
                    180.0,
                );
                let lower_start = pt(2.0, 6.0);
                let lower_end = pt(-1.5, 6.0);
                GdipDrawLine(g, pen, lower_start.X, lower_start.Y, lower_end.X, lower_end.Y);
                let wings = [pt(-3.4, -4.6), pt(-6.0, -2.0), pt(-3.4, 0.6)];
                GdipDrawLines(g, pen, wings.as_ptr(), wings.len() as i32);
                GdipDeletePen(pen);
            }
            BarAction::Cancel => {
                let pen = create_icon_pen(pal.icon_fg, base_w);
                if pen.is_null() {
                    continue;
                }
                let half = 4.5 * factor;
                GdipDrawLine(g, pen, cx - half, cy - half, cx + half, cy + half);
                GdipDrawLine(g, pen, cx + half, cy - half, cx - half, cy + half);
                GdipDeletePen(pen);
            }
            BarAction::ToggleNewChat => {
                let color = if state.new_chat {
                    pal.new_chat_icon
                } else {
                    pal.icon_fg
                };
                let pen = create_icon_pen(color, base_w);
                if pen.is_null() {
                    continue;
                }
                let bubble = [
                    pt(-5.6, 5.4),
                    pt(-5.6, -4.4),
                    pt(-4.6, -5.2),
                    pt(4.6, -5.2),
                    pt(5.6, -4.4),
                    pt(5.6, 2.4),
                    pt(4.6, 3.2),
                    pt(-2.6, 3.2),
                    pt(-5.6, 5.4),
                ];
                GdipDrawLines(g, pen, bubble.as_ptr(), bubble.len() as i32);
                let py = -1.0;
                let h0 = pt(-2.3, py);
                let h1 = pt(2.3, py);
                let v0 = pt(0.0, py - 2.3);
                let v1 = pt(0.0, py + 2.3);
                GdipDrawLine(g, pen, h0.X, h0.Y, h1.X, h1.Y);
                GdipDrawLine(g, pen, v0.X, v0.Y, v1.X, v1.Y);
                GdipDeletePen(pen);
            }
            BarAction::CopyOnly => {
                let pen = create_icon_pen(pal.icon_fg, base_w);
                if pen.is_null() {
                    continue;
                }
                let back = [
                    pt(-3.2, 2.5),
                    pt(-5.5, 2.5),
                    pt(-5.5, -5.5),
                    pt(2.0, -5.5),
                    pt(2.0, -3.2),
                ];
                GdipDrawLines(g, pen, back.as_ptr(), back.len() as i32);
                GdipDeletePen(pen);
                let front = RECT {
                    left: (cx - 2.0 * factor).round() as i32,
                    top: (cy - 2.0 * factor).round() as i32,
                    right: (cx + 5.5 * factor).round() as i32,
                    bottom: (cy + 6.0 * factor).round() as i32,
                };
                draw_round_rect(
                    g,
                    &front,
                    scalef(1.6, dpi),
                    None,
                    Some(pal.icon_fg),
                    base_w,
                );
            }
            BarAction::TargetSite => {
                if let Some(site) = state.sites.get(state.selected_site_idx) {
                    let icon_rc = prompt_icon_rect(button.rect, dpi);
                    draw_site_icon_gp(g, site, &icon_rc, dpi);
                }
                let pen = create_icon_pen(pal.icon_fg, base_w);
                if pen.is_null() {
                    continue;
                }
                let ax = button.rect.right as f32 - 9.0 * factor;
                let chevron = [
                    GpPointF {
                        X: ax - 3.5 * factor,
                        Y: cy - 2.0 * factor,
                    },
                    GpPointF {
                        X: ax,
                        Y: cy + 1.5 * factor,
                    },
                    GpPointF {
                        X: ax + 3.5 * factor,
                        Y: cy - 2.0 * factor,
                    },
                ];
                GdipDrawLines(g, pen, chevron.as_ptr(), chevron.len() as i32);
                GdipDeletePen(pen);
            }
            BarAction::Confirm => {
                let width = scalef(1.9, dpi).max(1.6);
                let pen = create_icon_pen(pal.confirm_fg, width);
                if pen.is_null() {
                    continue;
                }
                let check = [pt(-4.8, 0.6), pt(-1.2, 4.0), pt(5.2, -3.4)];
                GdipDrawLines(g, pen, check.as_ptr(), check.len() as i32);
                GdipDeletePen(pen);
            }
            BarAction::Prompt(idx) => {
                let Some(prompt) = state.prompts.get(idx) else {
                    continue;
                };
                let Some(site) = bound_site_for_prompt(&state.sites, prompt) else {
                    continue;
                };
                let icon_rc = prompt_icon_rect(button.rect, dpi);
                draw_site_icon_gp(g, site, &icon_rc, dpi);
            }
        }
    }
}

unsafe fn draw_toolbar_text(state: &OverlayState) {
    if state.bar_font.is_null() || state.buf_dc.is_null() || state.bar_buttons.is_empty() {
        return;
    }
    let pal = toolbar_palette(state.theme);
    let old_font = SelectObject(state.buf_dc, state.bar_font);
    SetBkMode(state.buf_dc, TRANSPARENT as i32);
    SetTextColor(state.buf_dc, pal.text_fg);
    for button in &state.bar_buttons {
        let (text, mut text_rect, flags) = match button.action {
            BarAction::Prompt(idx) => {
                let Some(prompt) = state.prompts.get(idx) else {
                    continue;
                };
                let text = prompt_display_label(prompt);
                if let Some(site) = bound_site_for_prompt(&state.sites, prompt) {
                    let icon_rc = prompt_icon_rect(button.rect, state.dpi);
                    draw_site_initial_if_needed(state, site, icon_rc, pal.text_fg);
                    let mut rect = button.rect;
                    rect.left = icon_rc.right + scale(5, state.dpi);
                    rect.right -= scale(8, state.dpi);
                    (
                        text,
                        rect,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    )
                } else {
                    (
                        text,
                        button.rect,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    )
                }
            }
            BarAction::TargetSite => {
                let Some(name) = state.site_names.get(state.selected_site_idx) else {
                    continue;
                };
                let text = site_display_label(name);
                let mut rect = button.rect;
                if let Some(site) = state.sites.get(state.selected_site_idx) {
                    let icon_rc = prompt_icon_rect(button.rect, state.dpi);
                    draw_site_initial_if_needed(state, site, icon_rc, pal.text_fg);
                    rect.left = icon_rc.right + scale(5, state.dpi);
                } else {
                    rect.left += scale(8, state.dpi);
                }
                rect.right -= scale(18, state.dpi);
                (
                    text,
                    rect,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                )
            }
            _ => continue,
        };
        if text.is_empty() {
            continue;
        }
        let text_wide = wide(&text);
        DrawTextW(
            state.buf_dc,
            text_wide.as_ptr(),
            -1,
            &mut text_rect,
            flags,
        );
    }
    SelectObject(state.buf_dc, old_font);
}

unsafe fn draw_site_menu_background(g: *mut GpGraphics, state: &OverlayState) {
    if matches!(&state.site_menu_mode, SiteMenuMode::Closed) {
        return;
    }
    let menu = state.site_menu_rect;
    if menu.right <= menu.left || menu.bottom <= menu.top {
        return;
    }
    let dpi = state.dpi;
    let pal = toolbar_palette(state.theme);
    let radius = scalef(TOOLBAR_RADIUS_DIP, dpi);
    for (idx, (dy, expand)) in [(6, 2), (3, 1), (1, 0)].iter().enumerate() {
        let e = scale(*expand, dpi);
        let shadow_rc = RECT {
            left: menu.left - e,
            top: menu.top + scale(*dy, dpi) - e,
            right: menu.right + e,
            bottom: menu.bottom + scale(*dy, dpi) + e,
        };
        draw_round_rect(
            g,
            &shadow_rc,
            radius + e as f32,
            Some(pal.shadow_layers[idx]),
            None,
            0.0,
        );
    }
    draw_round_rect(
        g,
        &menu,
        radius,
        Some(pal.bg),
        Some(pal.border),
        scalef(1.0, dpi).max(1.0),
    );
    let item_radius = scalef(6.0, dpi);
    for &(idx, rect) in &state.site_menu_items {
        if state.site_menu_hover == Some(idx) {
            draw_round_rect(g, &rect, item_radius, Some(pal.hover), None, 0.0);
        }
        if idx == state.selected_site_idx {
            let check_pen = create_icon_pen(pal.icon_fg, scalef(1.6, dpi).max(1.3));
            if !check_pen.is_null() {
                let factor = dpi as f32 / 96.0;
                let cx = rect.left as f32 + scalef(12.0, dpi);
                let cy = (rect.top + rect.bottom) as f32 / 2.0;
                let check = [
                    GpPointF {
                        X: cx - 3.5 * factor,
                        Y: cy,
                    },
                    GpPointF {
                        X: cx - 1.0 * factor,
                        Y: cy + 2.5 * factor,
                    },
                    GpPointF {
                        X: cx + 4.0 * factor,
                        Y: cy - 3.0 * factor,
                    },
                ];
                GdipDrawLines(g, check_pen, check.as_ptr(), check.len() as i32);
                GdipDeletePen(check_pen);
            }
        }
        if let Some(site) = state.sites.get(idx) {
            let icon_rc = site_menu_icon_rect(rect, dpi);
            draw_site_icon_gp(g, site, &icon_rc, dpi);
        }
    }
}

unsafe fn draw_site_menu_text(state: &OverlayState) {
    if state.bar_font.is_null()
        || state.buf_dc.is_null()
        || matches!(&state.site_menu_mode, SiteMenuMode::Closed)
    {
        return;
    }
    let pal = toolbar_palette(state.theme);
    let old_font = SelectObject(state.buf_dc, state.bar_font);
    SetBkMode(state.buf_dc, TRANSPARENT as i32);
    SetTextColor(state.buf_dc, pal.text_fg);
    for &(idx, rect) in &state.site_menu_items {
        let Some(name) = state.site_names.get(idx) else {
            continue;
        };
        let mut text_rect = rect;
        if let Some(site) = state.sites.get(idx) {
            let icon_rc = site_menu_icon_rect(rect, state.dpi);
            draw_site_initial_if_needed(state, site, icon_rc, pal.text_fg);
            text_rect.left = icon_rc.right + scale(6, state.dpi);
        } else {
            text_rect.left += scale(28, state.dpi);
        }
        text_rect.right -= scale(8, state.dpi);
        let text_wide = wide(name);
        DrawTextW(
            state.buf_dc,
            text_wide.as_ptr(),
            -1,
            &mut text_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }
    SelectObject(state.buf_dc, old_font);
}

unsafe fn size_capsule_layout(state: &OverlayState, sel: RECT) -> (RECT, String) {
    let text = format!("{} × {}", sel.right - sel.left, sel.bottom - sel.top);
    let dpi = state.dpi;
    let (text_w, text_h) = measure_text_size_with_font(state, state.dim_font, &text);
    let cap_w = text_w + scale(16, dpi);
    let cap_h = text_h.max(scale(16, dpi)) + scale(8, dpi);
    let bounds = monitor_rect_for_rect(state, sel);
    let mut left = sel.left;
    let mut top = sel.top - cap_h - scale(6, dpi);
    if top < bounds.top {
        left = sel.left + scale(6, dpi);
        top = sel.top + scale(6, dpi);
    }
    left = left.clamp(bounds.left, (bounds.right - cap_w).max(bounds.left));
    top = top.clamp(bounds.top, (bounds.bottom - cap_h).max(bounds.top));
    (
        RECT {
            left,
            top,
            right: left + cap_w,
            bottom: top + cap_h,
        },
        text,
    )
}

unsafe fn draw_size_capsule_background(g: *mut GpGraphics, state: &OverlayState, sel: RECT) {
    let (rc, _) = size_capsule_layout(state, sel);
    let radius = (rc.bottom - rc.top) as f32 / 2.0;
    draw_round_rect(g, &rc, radius, Some(argb(215, 30, 30, 30)), None, 0.0);
}

unsafe fn draw_size_capsule_text(state: &OverlayState, sel: RECT) {
    if state.dim_font.is_null() || state.buf_dc.is_null() {
        return;
    }
    let (rc, text) = size_capsule_layout(state, sel);
    let old_font = SelectObject(state.buf_dc, state.dim_font);
    SetBkMode(state.buf_dc, TRANSPARENT as i32);
    SetTextColor(state.buf_dc, bgr(255, 255, 255));
    let text_wide = wide(&text);
    let mut text_rect = rc;
    DrawTextW(
        state.buf_dc,
        text_wide.as_ptr(),
        -1,
        &mut text_rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(state.buf_dc, old_font);
}

unsafe fn paint_overlay(hwnd: HWND, state: &OverlayState) {
    let mut ps = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let dirty_l = ps.rcPaint.left.clamp(0, w);
    let dirty_t = ps.rcPaint.top.clamp(0, h);
    let dirty_r = ps.rcPaint.right.clamp(dirty_l, w);
    let dirty_b = ps.rcPaint.bottom.clamp(dirty_t, h);
    let dirty_w = dirty_r - dirty_l;
    let dirty_h = dirty_b - dirty_t;
    if dirty_w <= 0 || dirty_h <= 0 {
        EndPaint(hwnd, &ps);
        return;
    }

    BitBlt(
        state.buf_dc,
        dirty_l,
        dirty_t,
        dirty_w,
        dirty_h,
        state.dim_dc,
        dirty_l,
        dirty_t,
        SRCCOPY,
    );

    // 选区等待态顶部轻提示胶囊（开始拖拽或进入编辑态自动隐藏）
    if state.phase == Phase::Selecting && matches!(state.drag_mode, DragMode::None) {
        let hint_text = "拖拽框选 · 单击左键截全屏 · Esc / 右键取消";
        let (tw, th) = measure_text_size_with_font(state, state.dim_font, hint_text);
        let pad_x = scale(14, state.dpi);
        let pad_y = scale(7, state.dpi);
        let cap_w = tw + pad_x * 2;
        let cap_h = th.max(scale(16, state.dpi)) + pad_y * 2;
        let mut cursor_pt: POINT = std::mem::zeroed();
        let client_pt = if GetCursorPos(&mut cursor_pt) != 0 {
            POINT {
                x: cursor_pt.x - state.vx,
                y: cursor_pt.y - state.vy,
            }
        } else {
            POINT { x: w / 2, y: h / 2 }
        };
        let bounds = monitor_rect_for_point(state.vx, state.vy, state.vw, state.vh, client_pt);
        let cx = bounds.left + ((bounds.right - bounds.left) - cap_w) / 2;
        let cy = bounds.top + scale(22, state.dpi);
        let margin = scale(8, state.dpi);
        let hint_left = cx.clamp(bounds.left + margin, (bounds.right - cap_w - margin).max(bounds.left + margin));
        let hint_rc = RECT {
            left: hint_left,
            top: cy,
            right: (hint_left + cap_w).min(bounds.right - margin),
            bottom: cy + cap_h,
        };
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(state.buf_dc, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            draw_round_rect(
                g,
                &hint_rc,
                cap_h as f32 / 2.0,
                Some(argb(214, 24, 25, 29)),
                Some(argb(72, 255, 255, 255)),
                1.0,
            );
            GdipDeleteGraphics(g);
        }
        let old_f = SelectObject(state.buf_dc, state.dim_font);
        SetBkMode(state.buf_dc, TRANSPARENT as i32);
        SetTextColor(state.buf_dc, bgr(244, 245, 248));
        let wide_hint = wide(hint_text);
        let mut trc = hint_rc;
        DrawTextW(
            state.buf_dc,
            wide_hint.as_ptr(),
            -1,
            &mut trc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(state.buf_dc, old_f);
    }

    if let Some(sel) = current_selection(state) {
        BitBlt(
            state.buf_dc,
            sel.left,
            sel.top,
            sel.right - sel.left,
            sel.bottom - sel.top,
            state.desk_dc,
            sel.left,
            sel.top,
            SRCCOPY,
        );
        GdiFlush();
        let preview = annotation_preview(state);
        let block_px = scale(10, state.dpi).clamp(6, 24);
        apply_mosaics_to_buffer(
            state.buf_bits,
            state.vw,
            state.vh,
            state.desk_bits,
            state.vw,
            state.vh,
            &state.annotations,
            preview.as_ref(),
            0,
            0,
            sel,
            block_px,
        );
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(state.buf_dc, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            draw_annotations(g, &state.annotations, preview.as_ref(), 0, 0, sel, state.dpi);
            if let Some(Annotation::Mosaic { rect }) = preview.as_ref() {
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                if w > 0 && h > 0 {
                    fill_rect_gp(g, rect, argb(18, 47, 46, 42));
                    let mut outer_pen: *mut GpPen = null_mut();
                    if GdipCreatePen1(
                        argb(200, 47, 46, 42),
                        scalef(1.2, state.dpi).max(1.0),
                        UnitPixel,
                        &mut outer_pen,
                    ) == 0
                        && !outer_pen.is_null()
                    {
                        GdipDrawRectangleI(
                            g,
                            outer_pen,
                            rect.left,
                            rect.top,
                            (w - 1).max(1),
                            (h - 1).max(1),
                        );
                        GdipDeletePen(outer_pen);
                    }
                    if w > 3 && h > 3 {
                        let mut inner_pen: *mut GpPen = null_mut();
                        if GdipCreatePen1(
                            argb(235, 255, 255, 255),
                            1.0,
                            UnitPixel,
                            &mut inner_pen,
                        ) == 0
                            && !inner_pen.is_null()
                        {
                            GdipDrawRectangleI(
                                g,
                                inner_pen,
                                rect.left + 1,
                                rect.top + 1,
                                w - 3,
                                h - 3,
                            );
                            GdipDeletePen(inner_pen);
                        }
                    }
                }
            }
            GdipResetClip(g);

            let frame_width = scalef(1.5, state.dpi);
            let mut outer_pen: *mut GpPen = null_mut();
            if GdipCreatePen1(argb(95, 0, 0, 0), 1.0, UnitPixel, &mut outer_pen) == 0
                && !outer_pen.is_null()
            {
                GdipDrawRectangleI(
                    g,
                    outer_pen,
                    sel.left - 1,
                    sel.top - 1,
                    sel.right - sel.left + 2,
                    sel.bottom - sel.top + 2,
                );
                GdipDeletePen(outer_pen);
            }
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(argb(245, 255, 255, 255), frame_width, UnitPixel, &mut pen) == 0
                && !pen.is_null()
            {
                GdipDrawRectangleI(
                    g,
                    pen,
                    sel.left,
                    sel.top,
                    sel.right - sel.left,
                    sel.bottom - sel.top,
                );
                GdipDeletePen(pen);
            }
            if state.phase == Phase::Editing && state.tool == Tool::None {
                let mut handle_pen: *mut GpPen = null_mut();
                if GdipCreatePen1(argb(255, 55, 53, 47), 1.2, UnitPixel, &mut handle_pen) == 0
                    && !handle_pen.is_null()
                {
                    for idx in 0..4 {
                        let hr = handle_rect(sel, idx, state.dpi);
                        fill_rect_gp(g, &hr, argb(255, 255, 255, 255));
                        GdipDrawRectangleI(g, handle_pen, hr.left, hr.top, hr.right - hr.left, hr.bottom - hr.top);
                    }
                    GdipDeletePen(handle_pen);
                }
            }
            if state.phase == Phase::Editing {
                draw_toolbar_background(g, state);
                draw_toolbar_icons(g, state);
            }
            GdipDeleteGraphics(g);
        }

        // 严格按 Z-order 分层绘制（先底后顶，每层 GDI+ 完毕立即释放再绘 GDI 文字），
        // 避免工具栏/尺寸胶囊文字穿透站点下拉菜单背景。
        if state.phase == Phase::Editing {
            draw_toolbar_text(state);
        }

        let mut g_cap: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(state.buf_dc, &mut g_cap) == 0 && !g_cap.is_null() {
            GdipSetSmoothingMode(g_cap, SmoothingModeAntiAlias);
            draw_size_capsule_background(g_cap, state, sel);
            GdipDeleteGraphics(g_cap);
        }
        draw_size_capsule_text(state, sel);

        if state.phase == Phase::Editing && !matches!(state.site_menu_mode, SiteMenuMode::Closed) {
            let mut g_menu: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(state.buf_dc, &mut g_menu) == 0 && !g_menu.is_null() {
                GdipSetSmoothingMode(g_menu, SmoothingModeAntiAlias);
                draw_site_menu_background(g_menu, state);
                GdipDeleteGraphics(g_menu);
            }
            draw_site_menu_text(state);
        }
    }

    BitBlt(
        hdc,
        dirty_l,
        dirty_t,
        dirty_w,
        dirty_h,
        state.buf_dc,
        dirty_l,
        dirty_t,
        SRCCOPY,
    );
    EndPaint(hwnd, &ps);
}

unsafe fn update_cursor(hwnd: HWND, state: &OverlayState) {
    let mut pt: POINT = std::mem::zeroed();
    if GetCursorPos(&mut pt) == 0 {
        return;
    }
    ScreenToClient(hwnd, &mut pt);
    let cursor = match hit_test(state, pt) {
        HitTarget::Bar(_) | HitTarget::SiteMenu(_) => IDC_HAND,
        HitTarget::Corner(0) | HitTarget::Corner(2) => IDC_SIZENWSE,
        HitTarget::Corner(_) => IDC_SIZENESW,
        HitTarget::Inside if state.tool == Tool::None => IDC_SIZEALL,
        _ => IDC_CROSS,
    };
    SetCursor(LoadCursorW(null_mut(), cursor));
}

unsafe fn finish_confirm(
    hwnd: HWND,
    state: &mut OverlayState,
    prompt: Option<String>,
    new_chat: bool,
) {
    if state.phase != Phase::Editing {
        return;
    }
    if GetCapture() == hwnd {
        ReleaseCapture();
    }
    state.confirmed_rect = Some(state.sel_rect);
    state.confirmed_prompt = prompt;
    state.confirmed_copy_only = false;
    state.confirmed_new_chat = new_chat;
    close_site_menu(state);
    state.done = true;
}

unsafe fn finish_copy_only(hwnd: HWND, state: &mut OverlayState) {
    if state.phase != Phase::Editing {
        return;
    }
    if GetCapture() == hwnd {
        ReleaseCapture();
    }
    state.confirmed_rect = Some(state.sel_rect);
    state.confirmed_prompt = None;
    state.confirmed_copy_only = true;
    state.done = true;
}

fn close_site_menu(state: &mut OverlayState) {
    state.site_menu_mode = SiteMenuMode::Closed;
    state.site_menu_rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    state.site_menu_items.clear();
    state.site_menu_hover = None;
}

unsafe fn cancel_overlay(hwnd: HWND, state: &mut OverlayState) {
    if GetCapture() == hwnd {
        ReleaseCapture();
    }
    state.confirmed_rect = None;
    state.confirmed_prompt = None;
    state.confirmed_copy_only = false;
    close_site_menu(state);
    state.done = true;
}

unsafe fn handle_bar_action(hwnd: HWND, state: &mut OverlayState, action: BarAction) {
    match action {
        BarAction::ToolRect => {
            state.tool = if state.tool == Tool::Rect {
                Tool::None
            } else {
                Tool::Rect
            };
            state.hover_action = None;
            InvalidateRect(hwnd, null_mut(), 0);
        }
        BarAction::ToolArrow => {
            state.tool = if state.tool == Tool::Arrow {
                Tool::None
            } else {
                Tool::Arrow
            };
            state.hover_action = None;
            InvalidateRect(hwnd, null_mut(), 0);
        }
        BarAction::ToolMosaic => {
            state.tool = if state.tool == Tool::Mosaic {
                Tool::None
            } else {
                Tool::Mosaic
            };
            state.hover_action = None;
            InvalidateRect(hwnd, null_mut(), 0);
        }
        BarAction::Undo => {
            if state.annotations.pop().is_some() {
                state.hover_action = None;
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        BarAction::Prompt(idx) => {
            if let Some(item) = state.prompts.get(idx) {
                let prompt = Some(item.prompt.clone());
                let effective_new_chat = if state.new_chat_overridden {
                    state.new_chat
                } else {
                    item.new_chat.resolve(state.new_chat)
                };
                if let Some(target_name) = item
                    .target_site
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if let Some(site_idx) = state
                        .site_names
                        .iter()
                        .position(|name| name == target_name)
                        .or_else(|| {
                            state
                                .site_names
                                .iter()
                                .position(|name| name.eq_ignore_ascii_case(target_name))
                        })
                    {
                        state.selected_site_idx = site_idx;
                    }
                }
                finish_confirm(hwnd, state, prompt, effective_new_chat);
            } else {
                finish_confirm(hwnd, state, None, state.new_chat);
            }
        }
        BarAction::TargetSite => {
            state.site_menu_mode = SiteMenuMode::SelectOnly;
            relayout_site_menu(state);
            state.hover_action = None;
            InvalidateRect(hwnd, null_mut(), 0);
        }
        BarAction::ToggleNewChat => {
            state.new_chat = !state.new_chat;
            state.new_chat_overridden = true;
            InvalidateRect(hwnd, null_mut(), 0);
        }
        BarAction::CopyOnly => finish_copy_only(hwnd, state),
        BarAction::Cancel => cancel_overlay(hwnd, state),
        BarAction::Confirm => finish_confirm(hwnd, state, None, state.new_chat),
    }
}

unsafe extern "system" fn overlay_wnd_proc(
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
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_overlay(hwnd, state);
            0
        }
        WM_SETCURSOR => {
            update_cursor(hwnd, state);
            1
        }
        WM_MOUSEMOVE => {
            let pt = point_from_lparam(lparam);
            match state.drag_mode {
                DragMode::None => {
                    let pad = scale(12, state.dpi);
                    if !matches!(&state.site_menu_mode, SiteMenuMode::Closed) {
                        let hover = match hit_test(state, pt) {
                            HitTarget::SiteMenu(idx) => Some(idx),
                            _ => None,
                        };
                        if state.site_menu_hover != hover || state.hover_action.is_some() {
                            state.site_menu_hover = hover;
                            state.hover_action = None;
                            let dirty = RECT {
                                left: state.site_menu_rect.left - pad,
                                top: state.site_menu_rect.top - pad,
                                right: state.site_menu_rect.right + pad,
                                bottom: state.site_menu_rect.bottom + pad,
                            };
                            InvalidateRect(hwnd, &dirty, 0);
                        }
                        return 0;
                    }
                    let hover = match hit_test(state, pt) {
                        HitTarget::Bar(action) => Some(action),
                        _ => None,
                    };
                    if state.hover_action != hover {
                        state.hover_action = hover;
                        let dirty = RECT {
                            left: state.bar_rect.left - pad,
                            top: state.bar_rect.top - pad,
                            right: state.bar_rect.right + pad,
                            bottom: state.bar_rect.bottom + pad,
                        };
                        InvalidateRect(hwnd, &dirty, 0);
                    }
                }
                DragMode::SelectNew => {
                    let next = clamp_point(state.vw, state.vh, pt);
                    if next.x == state.drag_current.x && next.y == state.drag_current.y {
                        return 0;
                    }
                    state.drag_current = next;
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                DragMode::MoveSelection { offset_x, offset_y } => {
                    let next = clamp_point(state.vw, state.vh, pt);
                    if next.x == state.drag_current.x && next.y == state.drag_current.y {
                        return 0;
                    }
                    state.drag_current = next;
                    let sel = state.sel_rect;
                    let sw = sel.right - sel.left;
                    let sh = sel.bottom - sel.top;
                    let left = (next.x - offset_x).clamp(0, (state.vw - sw).max(0));
                    let top = (next.y - offset_y).clamp(0, (state.vh - sh).max(0));
                    let new_rect = RECT {
                        left,
                        top,
                        right: left + sw,
                        bottom: top + sh,
                    };
                    if !rects_equal(new_rect, state.sel_rect) {
                        state.sel_rect = new_rect;
                        relayout_toolbar(state);
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                }
                DragMode::ResizeCorner { anchor } => {
                    let next = clamp_point(state.vw, state.vh, pt);
                    if next.x == state.drag_current.x && next.y == state.drag_current.y {
                        return 0;
                    }
                    state.drag_current = next;
                    let new_rect = resize_selection(state.vw, state.vh, anchor, next);
                    if !rects_equal(new_rect, state.sel_rect) {
                        state.sel_rect = new_rect;
                        relayout_toolbar(state);
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                }
                DragMode::DrawAnnotation => {
                    let next = clamp_point_to_rect(pt, state.sel_rect);
                    if next.x == state.drag_current.x && next.y == state.drag_current.y {
                        return 0;
                    }
                    state.drag_current = next;
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let pt = point_from_lparam(lparam);
            if state.phase == Phase::Selecting {
                let start = clamp_point(state.vw, state.vh, pt);
                state.drag_start = Some(start);
                state.drag_current = start;
                state.drag_mode = DragMode::SelectNew;
                SetCapture(hwnd);
                InvalidateRect(hwnd, null_mut(), 0);
                return 0;
            }
            let hit = hit_test(state, pt);
            if !matches!(&state.site_menu_mode, SiteMenuMode::Closed) {
                if let HitTarget::SiteMenu(idx) = hit {
                    if idx < state.site_names.len() {
                        state.selected_site_idx = idx;
                        let mode = std::mem::replace(
                            &mut state.site_menu_mode,
                            SiteMenuMode::Closed,
                        );
                        state.site_menu_rect = std::mem::zeroed();
                        state.site_menu_items.clear();
                        state.site_menu_hover = None;
                        if let SiteMenuMode::SendImmediately(prompt, new_chat) = mode {
                            finish_confirm(hwnd, state, prompt, new_chat);
                        } else {
                            relayout_toolbar(state);
                            InvalidateRect(hwnd, null_mut(), 0);
                        }
                        return 0;
                    }
                }
                close_site_menu(state);
                InvalidateRect(hwnd, null_mut(), 0);
                return 0;
            }
            if let HitTarget::Bar(action) = hit {
                handle_bar_action(hwnd, state, action);
                return 0;
            }
            if state.tool == Tool::None {
                match hit {
                    HitTarget::Corner(idx) => {
                        let anchor = opposite_corner(state.sel_rect, idx);
                        let next = clamp_point(state.vw, state.vh, pt);
                        state.drag_current = next;
                        state.drag_mode = DragMode::ResizeCorner { anchor };
                        state.hover_action = None;
                        SetCapture(hwnd);
                    }
                    HitTarget::Inside => {
                        let next = clamp_point(state.vw, state.vh, pt);
                        state.drag_current = next;
                        let offset_x = next.x - state.sel_rect.left;
                        let offset_y = next.y - state.sel_rect.top;
                        state.drag_mode = DragMode::MoveSelection {
                            offset_x,
                            offset_y,
                        };
                        state.hover_action = None;
                        SetCapture(hwnd);
                    }
                    _ => {}
                }
            } else if point_in_rect(pt, state.sel_rect) {
                let start = clamp_point_to_rect(pt, state.sel_rect);
                state.drag_start = Some(start);
                state.drag_current = start;
                state.drag_mode = DragMode::DrawAnnotation;
                state.hover_action = None;
                SetCapture(hwnd);
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let pt = point_from_lparam(lparam);
            match state.drag_mode {
                DragMode::SelectNew => {
                    ReleaseCapture();
                    state.drag_mode = DragMode::None;
                    let end = clamp_point(state.vw, state.vh, pt);
                    let click_monitor =
                        monitor_rect_for_point(state.vx, state.vy, state.vw, state.vh, end);
                    let resolved = state.drag_start.and_then(|start| {
                        resolve_select_new_release(
                            state.vw,
                            state.vh,
                            start,
                            end,
                            click_monitor,
                        )
                    });
                    if let Some(rect) = resolved {
                        state.sel_rect = rect;
                        state.phase = Phase::Editing;
                        state.tool = Tool::None;
                        state.annotations.clear();
                        state.drag_start = None;
                        state.hover_action = None;
                        relayout_toolbar(state);
                    } else {
                        state.drag_start = None;
                        state.sel_rect = std::mem::zeroed();
                    }
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                DragMode::MoveSelection { .. } | DragMode::ResizeCorner { .. } => {
                    ReleaseCapture();
                    state.drag_mode = DragMode::None;
                    state.hover_action = None;
                    relayout_toolbar(state);
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                DragMode::DrawAnnotation => {
                    ReleaseCapture();
                    if let Some(start) = state.drag_start {
                        let end = clamp_point_to_rect(pt, state.sel_rect);
                        if let Some(ann) = make_annotation(state.tool, start, end, state.sel_rect) {
                            state.annotations.push(ann);
                        }
                    }
                    state.drag_start = None;
                    state.drag_mode = DragMode::None;
                    state.hover_action = None;
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                DragMode::None => {}
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            let pt = point_from_lparam(lparam);
            if state.phase == Phase::Editing
                && state.tool == Tool::None
                && matches!(hit_test(state, pt), HitTarget::Inside)
            {
                finish_confirm(hwnd, state, None, state.new_chat);
            }
            0
        }
        WM_MOUSEWHEEL => {
            if state.phase == Phase::Editing
                && matches!(state.drag_mode, DragMode::None)
                && state.site_names.len() > 1
            {
                let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
                if delta != 0 {
                    let count = state.site_names.len();
                    if delta < 0 {
                        state.selected_site_idx = (state.selected_site_idx + 1) % count;
                    } else {
                        state.selected_site_idx = (state.selected_site_idx + count - 1) % count;
                    }
                    relayout_toolbar(state);
                    if !matches!(&state.site_menu_mode, SiteMenuMode::Closed) {
                        relayout_site_menu(state);
                    }
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            0
        }
        WM_RBUTTONUP => {
            if matches!(state.drag_mode, DragMode::None) {
                if !matches!(&state.site_menu_mode, SiteMenuMode::Closed) {
                    close_site_menu(state);
                    InvalidateRect(hwnd, null_mut(), 0);
                    return 0;
                }
                if state.phase == Phase::Editing {
                    let pt = point_from_lparam(lparam);
                    let send_prompt = match hit_test(state, pt) {
                        HitTarget::Bar(BarAction::Confirm) => Some((None, state.new_chat)),
                        HitTarget::Bar(BarAction::Prompt(idx)) => Some(
                            if let Some(item) = state.prompts.get(idx) {
                                let nc = if state.new_chat_overridden {
                                    state.new_chat
                                } else {
                                    item.new_chat.resolve(state.new_chat)
                                };
                                (Some(item.prompt.clone()), nc)
                            } else {
                                (None, state.new_chat)
                            },
                        ),
                        _ => None,
                    };
                    if let Some((prompt, new_chat)) = send_prompt {
                        if state.site_names.len() > 1 {
                            state.site_menu_mode = SiteMenuMode::SendImmediately(prompt, new_chat);
                            relayout_site_menu(state);
                            state.hover_action = None;
                            InvalidateRect(hwnd, null_mut(), 0);
                            return 0;
                        }
                    }
                }
                cancel_overlay(hwnd, state);
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u32;
            if vk == VK_ESCAPE as u32 {
                if !matches!(&state.site_menu_mode, SiteMenuMode::Closed) {
                    close_site_menu(state);
                    InvalidateRect(hwnd, null_mut(), 0);
                } else {
                    cancel_overlay(hwnd, state);
                }
                return 0;
            }
            if vk == b'C' as u32 && GetKeyState(VK_CONTROL as i32) < 0 {
                if state.phase == Phase::Editing {
                    finish_copy_only(hwnd, state);
                }
                return 0;
            }
            if vk == VK_RETURN as u32 {
                if state.phase == Phase::Editing {
                    finish_confirm(hwnd, state, None, state.new_chat);
                }
                return 0;
            }
            if vk == b'Z' as u32 && GetKeyState(VK_CONTROL as i32) < 0 {
                if state.phase == Phase::Editing && state.annotations.pop().is_some() {
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                return 0;
            }
            0
        }
        WM_CAPTURECHANGED => {
            if (lparam as HWND) != hwnd {
                state.drag_mode = DragMode::None;
                state.drag_start = None;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_CLOSE => {
            cancel_overlay(hwnd, state);
            0
        }
        WM_DESTROY => {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            state.done = true;
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn register_overlay_class() {
    OVERLAY_CLASS_ONCE.call_once(|| unsafe {
        let hinst = GetModuleHandleW(null());
        let class_name = wide(OVERLAY_CLASS);
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_DBLCLKS;
        wc.lpfnWndProc = Some(overlay_wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_CROSS);
        wc.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&wc);
    });
}

pub fn capture_region_interactive(
    theme: Theme,
    prompts: &[ScreenshotPrompt],
    sites: &[SiteEntry],
    site_names: &[String],
    default_site_idx: usize,
    default_new_chat: bool,
    dpi: u32,
) -> Option<CapturedScreenshot> {
    let dpi = dpi.max(96);
    register_overlay_class();
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if vw <= 0 || vh <= 0 {
            return None;
        }

        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return None;
        }
        let desk_dc = CreateCompatibleDC(screen_dc);
        if desk_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }
        let mut desk_bmi: BITMAPINFO = std::mem::zeroed();
        desk_bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        desk_bmi.bmiHeader.biWidth = vw;
        desk_bmi.bmiHeader.biHeight = -vh;
        desk_bmi.bmiHeader.biPlanes = 1;
        desk_bmi.bmiHeader.biBitCount = 32;
        desk_bmi.bmiHeader.biCompression = BI_RGB;
        let mut desk_bits_mut: *mut c_void = null_mut();
        let desk_bmp = CreateDIBSection(
            screen_dc,
            &desk_bmi,
            DIB_RGB_COLORS,
            &mut desk_bits_mut,
            null_mut(),
            0,
        );
        if desk_bmp.is_null() || desk_bits_mut.is_null() {
            if !desk_bmp.is_null() {
                DeleteObject(desk_bmp);
            }
            DeleteDC(desk_dc);
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }
        let old_desk = SelectObject(desk_dc, desk_bmp);
        let copied = BitBlt(
            desk_dc,
            0,
            0,
            vw,
            vh,
            screen_dc,
            vx,
            vy,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(null_mut(), screen_dc);
        if copied == 0 {
            SelectObject(desk_dc, old_desk);
            DeleteObject(desk_bmp);
            DeleteDC(desk_dc);
            return None;
        }
        GdiFlush();
        let desk = DeskSnapshot {
            dc: desk_dc,
            bmp: desk_bmp,
            old: old_desk,
        };
        let desk_bits = desk_bits_mut as *const u8;

        let mut dim_bmi: BITMAPINFO = std::mem::zeroed();
        dim_bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        dim_bmi.bmiHeader.biWidth = vw;
        dim_bmi.bmiHeader.biHeight = -vh;
        dim_bmi.bmiHeader.biPlanes = 1;
        dim_bmi.bmiHeader.biBitCount = 32;
        dim_bmi.bmiHeader.biCompression = BI_RGB;
        let mut dim_bits: *mut c_void = null_mut();
        let dim_dc = CreateCompatibleDC(desk.dc);
        if dim_dc.is_null() {
            return None;
        }
        let dim_bmp = CreateDIBSection(
            desk.dc,
            &dim_bmi,
            DIB_RGB_COLORS,
            &mut dim_bits,
            null_mut(),
            0,
        );
        if dim_bmp.is_null() || dim_bits.is_null() {
            if !dim_bmp.is_null() {
                DeleteObject(dim_bmp);
            }
            DeleteDC(dim_dc);
            return None;
        }
        let old_dim = SelectObject(dim_dc, dim_bmp);
        let dim = OwnedSurface {
            dc: dim_dc,
            bmp: dim_bmp,
            old: old_dim,
        };
        if BitBlt(dim.dc, 0, 0, vw, vh, desk.dc, 0, 0, SRCCOPY) == 0 {
            return None;
        }
        GdiFlush();
        let dim_len = (vw as usize)
            .saturating_mul(vh as usize)
            .saturating_mul(4);
        let dim_pixels = std::slice::from_raw_parts_mut(dim_bits as *mut u8, dim_len);
        for byte in dim_pixels {
            *byte >>= 1;
        }

        let buf_dc = CreateCompatibleDC(desk.dc);
        if buf_dc.is_null() {
            return None;
        }
        let mut buf_bmi: BITMAPINFO = std::mem::zeroed();
        buf_bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        buf_bmi.bmiHeader.biWidth = vw;
        buf_bmi.bmiHeader.biHeight = -vh;
        buf_bmi.bmiHeader.biPlanes = 1;
        buf_bmi.bmiHeader.biBitCount = 32;
        buf_bmi.bmiHeader.biCompression = BI_RGB;
        let mut buf_bits_mut: *mut c_void = null_mut();
        let buf_bmp = CreateDIBSection(
            desk.dc,
            &buf_bmi,
            DIB_RGB_COLORS,
            &mut buf_bits_mut,
            null_mut(),
            0,
        );
        if buf_bmp.is_null() || buf_bits_mut.is_null() {
            if !buf_bmp.is_null() {
                DeleteObject(buf_bmp);
            }
            DeleteDC(buf_dc);
            return None;
        }
        let old_buf = SelectObject(buf_dc, buf_bmp);
        let buf = OwnedSurface {
            dc: buf_dc,
            bmp: buf_bmp,
            old: old_buf,
        };
        let buf_bits = buf_bits_mut as *mut u8;

        let bar_font = OverlayFont(create_overlay_font(
            "Microsoft YaHei UI",
            13,
            FW_NORMAL as i32,
            dpi,
        ));
        let dim_font = OverlayFont(create_overlay_font(
            "Microsoft YaHei UI",
            12,
            FW_BOLD as i32,
            dpi,
        ));

        let initial_site_idx = if site_names.is_empty() {
            0
        } else {
            default_site_idx.min(site_names.len() - 1)
        };
        let state_ptr = Box::into_raw(Box::new(OverlayState {
            desk_dc: desk.dc,
            dim_dc: dim.dc,
            buf_dc: buf.dc,
            desk_bits,
            buf_bits,
            dpi,
            bar_font: bar_font.0,
            dim_font: dim_font.0,
            vw,
            vh,
            vx,
            vy,
            theme,
            prompts: prompts.to_vec(),
            sites: sites.to_vec(),
            site_names: site_names.to_vec(),
            selected_site_idx: initial_site_idx,
            site_menu_mode: SiteMenuMode::Closed,
            site_menu_rect: std::mem::zeroed(),
            site_menu_items: Vec::new(),
            site_menu_hover: None,
            phase: Phase::Selecting,
            tool: Tool::None,
            drag_mode: DragMode::None,
            drag_start: None,
            drag_current: POINT { x: 0, y: 0 },
            sel_rect: std::mem::zeroed(),
            annotations: Vec::new(),
            hover_action: None,
            bar_rect: std::mem::zeroed(),
            bar_buttons: Vec::new(),
            bar_dividers: Vec::new(),
            confirmed_rect: None,
            confirmed_prompt: None,
            confirmed_copy_only: false,
            new_chat: default_new_chat,
            new_chat_overridden: false,
            confirmed_new_chat: default_new_chat,
            done: false,
        }));
        let hinst = GetModuleHandleW(null());
        let class_name = wide(OVERLAY_CLASS);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            wide("TopPeek Screenshot").as_ptr(),
            WS_POPUP,
            vx,
            vy,
            vw,
            vh,
            null_mut(),
            null_mut(),
            hinst,
            state_ptr as *const c_void,
        );
        if hwnd.is_null() {
            drop(Box::from_raw(state_ptr));
            return None;
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        UpdateWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        loop {
            if (*state_ptr).done {
                break;
            }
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

        if IsWindow(hwnd) != 0 {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DestroyWindow(hwnd);
        }

        let state = Box::from_raw(state_ptr);
        let rect = state.confirmed_rect;
        let prompt = state.confirmed_prompt.clone();
        let annotations = state.annotations.clone();
        let copy_only = state.confirmed_copy_only;
        let new_chat = state.confirmed_new_chat;
        let target_site_idx = if state.site_names.is_empty() {
            None
        } else {
            Some(state.selected_site_idx.min(state.site_names.len() - 1))
        };
        let desk_bits = state.desk_bits;
        drop(state);
        let rect = rect?;
        let cw = rect.right - rect.left;
        let ch = rect.bottom - rect.top;
        if cw <= 0 || ch <= 0 {
            return None;
        }

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = cw;
        bmi.bmiHeader.biHeight = -ch;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut c_void = null_mut();
        let section_dc = CreateCompatibleDC(desk.dc);
        if section_dc.is_null() {
            return None;
        }
        let section_bmp = CreateDIBSection(
            desk.dc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            null_mut(),
            0,
        );
        if section_bmp.is_null() || bits.is_null() {
            if !section_bmp.is_null() {
                DeleteObject(section_bmp);
            }
            DeleteDC(section_dc);
            return None;
        }
        let old_section = SelectObject(section_dc, section_bmp);
        let section = SectionSurface {
            dc: section_dc,
            bmp: section_bmp,
            old: old_section,
        };
        if BitBlt(
            section.dc,
            0,
            0,
            cw,
            ch,
            desk.dc,
            rect.left,
            rect.top,
            SRCCOPY,
        ) == 0
        {
            return None;
        }

        // 先写入真实像素马赛克，再叠加红框/箭头，保证预览与导出一致。
        GdiFlush();
        if !annotations.is_empty() {
            let block_px = scale(10, dpi).clamp(6, 24);
            apply_mosaics_to_buffer(
                bits as *mut u8,
                cw,
                ch,
                desk_bits,
                vw,
                vh,
                &annotations,
                None,
                -rect.left,
                -rect.top,
                RECT {
                    left: 0,
                    top: 0,
                    right: cw,
                    bottom: ch,
                },
                block_px,
            );
        }
        GdiFlush();

        if !annotations.is_empty() {
            let mut g: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(section.dc, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                draw_annotations(
                    g,
                    &annotations,
                    None,
                    -rect.left,
                    -rect.top,
                    RECT {
                        left: 0,
                        top: 0,
                        right: cw,
                        bottom: ch,
                    },
                    dpi,
                );
                GdipDeleteGraphics(g);
            }
        }
        GdiFlush();

        // 统一将 32bpp 像素 Alpha 置为 0xFF，避免标注区 0xFF 与桌面区 0x00 混杂导致粘贴到 Chromium/Telegram/Office 时底图发黑透明。
        let stride = cw as usize * 4;
        let pixel_len = stride * ch as usize;
        let pixels_mut = std::slice::from_raw_parts_mut(bits as *mut u8, pixel_len);
        for px in pixels_mut.as_chunks_mut::<4>().0 {
            px[3] = 0xFF;
        }
        let pixels: &[u8] = pixels_mut;
        let mut dib_bytes = Vec::with_capacity(40 + pixel_len);
        push_u32(&mut dib_bytes, 40);
        push_i32(&mut dib_bytes, cw);
        push_i32(&mut dib_bytes, ch);
        push_u16(&mut dib_bytes, 1);
        push_u16(&mut dib_bytes, 32);
        push_u32(&mut dib_bytes, BI_RGB);
        push_u32(&mut dib_bytes, pixel_len as u32);
        push_i32(&mut dib_bytes, 0);
        push_i32(&mut dib_bytes, 0);
        push_u32(&mut dib_bytes, 0);
        push_u32(&mut dib_bytes, 0);
        for y in (0..ch as usize).rev() {
            let start = y * stride;
            dib_bytes.extend_from_slice(&pixels[start..start + stride]);
        }

        let png_bytes = if copy_only {
            Vec::new()
        } else {
            encode_bgra_to_png_memory(bits as *const u8, cw, ch)?
        };

        Some(CapturedScreenshot {
            png_bytes,
            dib_bytes,
            width: cw as u32,
            height: ch as u32,
            prompt,
            copy_only,
            target_site_idx,
            new_chat,
        })
    }
}

pub fn write_dib_to_clipboard(dib_bytes: &[u8]) -> bool {
    if dib_bytes.is_empty() {
        return false;
    }
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return false;
        }
        let ok = if EmptyClipboard() == 0 {
            false
        } else {
            let hmem = GlobalAlloc(GMEM_MOVEABLE, dib_bytes.len());
            if hmem.is_null() {
                false
            } else {
                let ptr = GlobalLock(hmem);
                if ptr.is_null() {
                    GlobalFree(hmem);
                    false
                } else {
                    std::ptr::copy_nonoverlapping(
                        dib_bytes.as_ptr(),
                        ptr as *mut u8,
                        dib_bytes.len(),
                    );
                    GlobalUnlock(hmem);
                    if SetClipboardData(CF_DIB, hmem).is_null() {
                        GlobalFree(hmem);
                        false
                    } else {
                        true
                    }
                }
            }
        };
        CloseClipboard();
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_new_release_handles_drag_click_and_thin_drag() {
        let monitor = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        // Normal drag >= 8x8 -> selected region
        let dragged = resolve_select_new_release(
            1920,
            1080,
            POINT { x: 100, y: 120 },
            POINT { x: 300, y: 260 },
            monitor,
        )
        .expect("drag should produce selection");
        assert!(rects_equal(
            dragged,
            RECT {
                left: 100,
                top: 120,
                right: 300,
                bottom: 260,
            }
        ));

        // Left click (<8x<8) -> full monitor
        let clicked = resolve_select_new_release(
            1920,
            1080,
            POINT { x: 500, y: 400 },
            POINT { x: 503, y: 402 },
            monitor,
        )
        .expect("click should select full monitor");
        assert!(rects_equal(clicked, monitor));

        // Thin horizontal drag (50x3) -> canceled
        let thin = resolve_select_new_release(
            1920,
            1080,
            POINT { x: 100, y: 100 },
            POINT { x: 150, y: 103 },
            monitor,
        );
        assert!(thin.is_none());
    }

    #[test]
    fn clamp_monitor_to_overlay_handles_single_and_negative_multimonitor() {
        let single = clamp_monitor_to_overlay(
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            0,
            0,
            1920,
            1080,
        );
        assert!(rects_equal(
            single,
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        ));

        // Secondary monitor on left (-1920..0) with virtual desktop (-1920, 0, 3840x1080)
        let left_mon = clamp_monitor_to_overlay(
            RECT {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1080,
            },
            -1920,
            0,
            3840,
            1080,
        );
        assert!(rects_equal(
            left_mon,
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        ));

        // Primary monitor on right (0..1920)
        let right_mon = clamp_monitor_to_overlay(
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            -1920,
            0,
            3840,
            1080,
        );
        assert!(rects_equal(
            right_mon,
            RECT {
                left: 1920,
                top: 0,
                right: 3840,
                bottom: 1080,
            }
        ));
    }
}
