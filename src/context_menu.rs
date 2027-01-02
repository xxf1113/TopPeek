use crate::config::Theme;
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, GetMonitorInfoW, GetTextExtentPoint32W,
    InvalidateRect, MonitorFromPoint, ReleaseDC, SelectObject, SetBkMode, SetTextColor, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath,
    GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath,
    GdipDeletePen, GdipDrawArc, GdipDrawEllipse, GdipDrawLine, GdipDrawLines, GdipDrawPath,
    GdipFillEllipse, GdipFillPath, GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap,
    GdipSetSmoothingMode, GpBrush, GpGraphics, GpPath, GpPen, GpSolidFill, LineCapRound,
    LineJoinRound, PointF, SmoothingModeHighQuality, UnitPixel,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT,
    VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassExW,
    SetCursor, SetTimer, SetWindowLongPtrW, ShowWindow, TranslateMessage, CREATESTRUCTW,
    CS_DROPSHADOW, GWLP_USERDATA, IDC_ARROW, IDC_HAND, MA_NOACTIVATE, MSG, SW_SHOW,
    SW_SHOWNOACTIVATE, WA_INACTIVE, WM_ACTIVATE, WM_CANCELMODE, WM_CREATE, WM_DESTROY,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuIcon {
    Plus,
    ExternalLink,
    Copy,
    Home,
    Mute,
    Unmute,
    ZoomReset,
    Edit,
    Trash,
    Target,
    Layout,
    Bolt,
    PanelToggle,
    Pin,
    Pause,
    Settings,
    Refresh,
    Globe,
    Sun,
    Moon,
    Monitor,
    Download,
    FileText,
    Power,
}

#[derive(Clone)]
pub struct QuickAction {
    pub id: usize,
    pub icon: MenuIcon,
    pub label: String,
    pub enabled: bool,
    pub active: bool,
}

#[derive(Clone)]
pub enum MenuItem {
    Action {
        id: usize,
        icon: Option<MenuIcon>,
        label: String,
        badge: Option<String>,
        enabled: bool,
        danger: bool,
        checked: bool,
    },
    Submenu {
        icon: Option<MenuIcon>,
        label: String,
        badge: Option<String>,
        items: Vec<MenuItem>,
    },
    Separator,
}

const MENU_CLASS: &str = "TopPeekContextMenu";
const TIMER_OPEN_SUBMENU: usize = 1;
const TIMER_CLOSE_SUBMENU: usize = 2;
const SUBMENU_DELAY_MS: u32 = 120;
const SUBMENU_CLOSE_DELAY_MS: u32 = 220;

const fn colorref_to_argb(c: u32) -> u32 {
    let r = c & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = (c >> 16) & 0xFF;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

fn color_channel(color: u32, shift: u32) -> u32 {
    (color >> shift) & 0xFF
}

fn blend_color(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mut out = 0u32;
    for shift in [0u32, 8, 16] {
        let ca = color_channel(a, shift) as f32;
        let cb = color_channel(b, shift) as f32;
        let value = (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32;
        out |= value << shift;
    }
    out
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

#[derive(Clone, Copy)]
struct Palette {
    bg: u32,
    hover: u32,
    border: u32,
    text: u32,
    muted: u32,
    danger: u32,
    danger_hover: u32,
    active_bg: u32,
    active_fg: u32,
    border_bgr: u32,
}

fn palette(theme: Theme) -> Palette {
    let p = crate::ui_theme::ui_palette(theme);
    Palette {
        bg: p.surface,
        hover: p.hover,
        border: p.border,
        text: p.text,
        muted: p.muted,
        danger: p.danger,
        danger_hover: p.danger_hover,
        active_bg: p.active_bg,
        active_fg: p.active_fg,
        border_bgr: p.border_bgr,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HoverTarget {
    Quick(usize),
    Row(usize),
}

struct Session {
    result: Option<usize>,
    done: bool,
    root_hwnd: HWND,
    sub_hwnd: HWND,
    sub_owner_row: Option<usize>,
    dpi: u32,
    theme: Theme,
    pal: Palette,
    font: HFONT,
    small_font: HFONT,
    bg_brush: HBRUSH,
}

struct MenuWindowData {
    session: *mut Session,
    is_submenu: bool,
    hwnd: HWND,
    quick_actions: Vec<QuickAction>,
    items: Vec<MenuItem>,
    quick_rects: Vec<RECT>,
    row_rects: Vec<RECT>,
    width: i32,
    height: i32,
    quick_divider_y: Option<i32>,
    hover: Option<HoverTarget>,
    tracking_leave: bool,
    pending_sub_row: Option<usize>,
}

unsafe fn create_menu_font(dpi: u32, size_dip: i32) -> HFONT {
    crate::ui_theme::create_ui_font(dpi, size_dip, false)
}

unsafe fn measure_text_width(hdc: HDC, font: HFONT, text: &str) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let old = SelectObject(hdc, font);
    let wide = to_wide(text);
    let mut sz: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(hdc, wide.as_ptr(), (wide.len() - 1) as i32, &mut sz);
    SelectObject(hdc, old);
    sz.cx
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

#[allow(clippy::too_many_arguments)]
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

unsafe fn draw_check_icon(g: *mut GpGraphics, x: f32, y: f32, size: f32, dpi: u32, col: u32) {
    let pen_w = 1.4 * (dpi as f32 / 96.0);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(colorref_to_argb(col), pen_w, UnitPixel, &mut pen) != 0 || pen.is_null() {
        return;
    }
    GdipSetPenStartCap(pen, LineCapRound);
    GdipSetPenEndCap(pen, LineCapRound);
    GdipSetPenLineJoin(pen, LineJoinRound);
    let u = size / 14.0;
    let pts = [
        PointF {
            X: x + 2.4 * u,
            Y: y + 7.2 * u,
        },
        PointF {
            X: x + 5.8 * u,
            Y: y + 10.6 * u,
        },
        PointF {
            X: x + 11.6 * u,
            Y: y + 3.6 * u,
        },
    ];
    GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
    GdipDeletePen(pen);
}

unsafe fn draw_chevron_right(g: *mut GpGraphics, x: f32, y: f32, size: f32, dpi: u32, col: u32) {
    let pen_w = 1.3 * (dpi as f32 / 96.0);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(colorref_to_argb(col), pen_w, UnitPixel, &mut pen) != 0 || pen.is_null() {
        return;
    }
    GdipSetPenStartCap(pen, LineCapRound);
    GdipSetPenEndCap(pen, LineCapRound);
    GdipSetPenLineJoin(pen, LineJoinRound);
    let u = size / 10.0;
    let pts = [
        PointF {
            X: x + 3.2 * u,
            Y: y + 1.8 * u,
        },
        PointF {
            X: x + 6.8 * u,
            Y: y + 5.0 * u,
        },
        PointF {
            X: x + 3.2 * u,
            Y: y + 8.2 * u,
        },
    ];
    GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
    GdipDeletePen(pen);
}

unsafe fn draw_menu_icon(
    g: *mut GpGraphics,
    icon: MenuIcon,
    x: f32,
    y: f32,
    size: f32,
    dpi: u32,
    col: u32,
) {
    let pen_w = 1.35 * (dpi as f32 / 96.0);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(colorref_to_argb(col), pen_w, UnitPixel, &mut pen) != 0 || pen.is_null() {
        return;
    }
    GdipSetPenStartCap(pen, LineCapRound);
    GdipSetPenEndCap(pen, LineCapRound);
    GdipSetPenLineJoin(pen, LineJoinRound);
    let u = size / 14.0;
    let px = |vx: f32| x + vx * u;
    let py = |vy: f32| y + vy * u;
    match icon {
        MenuIcon::Plus => {
            GdipDrawLine(g, pen, px(7.0), py(2.4), px(7.0), py(11.6));
            GdipDrawLine(g, pen, px(2.4), py(7.0), px(11.6), py(7.0));
        }
        MenuIcon::ExternalLink => {
            let box_pts = [
                PointF { X: px(6.5), Y: py(2.6) },
                PointF { X: px(2.4), Y: py(2.6) },
                PointF { X: px(2.4), Y: py(11.6) },
                PointF { X: px(11.4), Y: py(11.6) },
                PointF { X: px(11.4), Y: py(7.5) },
            ];
            GdipDrawLines(g, pen, box_pts.as_ptr(), box_pts.len() as i32);
            GdipDrawLine(g, pen, px(6.2), py(7.8), px(11.8), py(2.2));
            let arr = [
                PointF { X: px(8.2), Y: py(2.2) },
                PointF { X: px(11.8), Y: py(2.2) },
                PointF { X: px(11.8), Y: py(5.8) },
            ];
            GdipDrawLines(g, pen, arr.as_ptr(), arr.len() as i32);
        }
        MenuIcon::Copy => {
            let mut p1: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut p1) == 0 && !p1.is_null() {
                add_round_rect_path(p1, px(4.6), py(4.6), 7.2 * u, 7.6 * u, 1.4 * u);
                GdipDrawPath(g, pen, p1);
                GdipDeletePath(p1);
            }
            let back = [
                PointF { X: px(9.2), Y: py(4.6) },
                PointF { X: px(9.2), Y: py(2.2) },
                PointF { X: px(2.2), Y: py(2.2) },
                PointF { X: px(2.2), Y: py(9.6) },
                PointF { X: px(4.6), Y: py(9.6) },
            ];
            GdipDrawLines(g, pen, back.as_ptr(), back.len() as i32);
        }
        MenuIcon::Home => {
            let roof = [
                PointF { X: px(1.8), Y: py(6.8) },
                PointF { X: px(7.0), Y: py(2.0) },
                PointF { X: px(12.2), Y: py(6.8) },
            ];
            GdipDrawLines(g, pen, roof.as_ptr(), roof.len() as i32);
            let body = [
                PointF { X: px(3.2), Y: py(5.8) },
                PointF { X: px(3.2), Y: py(11.8) },
                PointF { X: px(10.8), Y: py(11.8) },
                PointF { X: px(10.8), Y: py(5.8) },
            ];
            GdipDrawLines(g, pen, body.as_ptr(), body.len() as i32);
            GdipDrawLine(g, pen, px(5.8), py(11.8), px(5.8), py(8.4));
            GdipDrawLine(g, pen, px(5.8), py(8.4), px(8.2), py(8.4));
            GdipDrawLine(g, pen, px(8.2), py(8.4), px(8.2), py(11.8));
        }
        MenuIcon::Mute | MenuIcon::Unmute => {
            let spk = [
                PointF { X: px(2.0), Y: py(5.4) },
                PointF { X: px(4.2), Y: py(5.4) },
                PointF { X: px(7.0), Y: py(2.8) },
                PointF { X: px(7.0), Y: py(11.2) },
                PointF { X: px(4.2), Y: py(8.6) },
                PointF { X: px(2.0), Y: py(8.6) },
                PointF { X: px(2.0), Y: py(5.4) },
            ];
            GdipDrawLines(g, pen, spk.as_ptr(), spk.len() as i32);
            if icon == MenuIcon::Mute {
                GdipDrawLine(g, pen, px(9.4), py(5.0), px(12.2), py(9.0));
                GdipDrawLine(g, pen, px(12.2), py(5.0), px(9.4), py(9.0));
            } else {
                GdipDrawArc(g, pen, px(6.8), py(4.4), 3.8 * u, 5.2 * u, -60.0, 120.0);
                GdipDrawArc(g, pen, px(7.8), py(2.6), 4.8 * u, 8.8 * u, -60.0, 120.0);
            }
        }
        MenuIcon::ZoomReset => {
            GdipDrawEllipse(g, pen, px(2.0), py(2.0), 7.8 * u, 7.8 * u);
            GdipDrawLine(g, pen, px(8.7), py(8.7), px(12.0), py(12.0));
            GdipDrawLine(g, pen, px(4.3), py(5.9), px(7.5), py(5.9));
        }
        MenuIcon::Edit => {
            let body = [
                PointF { X: px(9.8), Y: py(2.1) },
                PointF { X: px(11.9), Y: py(4.2) },
                PointF { X: px(4.6), Y: py(11.5) },
                PointF { X: px(2.0), Y: py(12.0) },
                PointF { X: px(2.5), Y: py(9.4) },
                PointF { X: px(9.8), Y: py(2.1) },
            ];
            GdipDrawLines(g, pen, body.as_ptr(), body.len() as i32);
            GdipDrawLine(g, pen, px(8.4), py(3.5), px(10.5), py(5.6));
        }
        MenuIcon::Trash => {
            GdipDrawLine(g, pen, px(2.4), py(3.8), px(11.6), py(3.8));
            GdipDrawLine(g, pen, px(5.1), py(3.8), px(5.1), py(2.2));
            GdipDrawLine(g, pen, px(5.1), py(2.2), px(8.9), py(2.2));
            GdipDrawLine(g, pen, px(8.9), py(2.2), px(8.9), py(3.8));
            let bin = [
                PointF { X: px(3.6), Y: py(3.8) },
                PointF { X: px(4.2), Y: py(11.8) },
                PointF { X: px(9.8), Y: py(11.8) },
                PointF { X: px(10.4), Y: py(3.8) },
            ];
            GdipDrawLines(g, pen, bin.as_ptr(), bin.len() as i32);
            GdipDrawLine(g, pen, px(5.9), py(6.0), px(5.9), py(9.7));
            GdipDrawLine(g, pen, px(8.1), py(6.0), px(8.1), py(9.7));
        }
        MenuIcon::Target => {
            GdipDrawEllipse(g, pen, px(1.8), py(1.8), 10.4 * u, 10.4 * u);
            GdipDrawEllipse(g, pen, px(4.6), py(4.6), 4.8 * u, 4.8 * u);
            let mut fill: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(colorref_to_argb(col), &mut fill) == 0 && !fill.is_null() {
                GdipFillEllipse(g, fill as *mut GpBrush, px(6.1), py(6.1), 1.8 * u, 1.8 * u);
                GdipDeleteBrush(fill as *mut GpBrush);
            }
        }
        MenuIcon::Layout => {
            let mut p: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut p) == 0 && !p.is_null() {
                add_round_rect_path(p, px(1.6), py(2.2), 10.8 * u, 9.6 * u, 1.8 * u);
                GdipDrawPath(g, pen, p);
                GdipDeletePath(p);
            }
            GdipDrawLine(g, pen, px(5.2), py(2.4), px(5.2), py(11.6));
            GdipDrawLine(g, pen, px(1.8), py(5.8), px(5.2), py(5.8));
        }
        MenuIcon::Bolt => {
            let pts = [
                PointF { X: px(8.2), Y: py(1.4) },
                PointF { X: px(2.8), Y: py(7.8) },
                PointF { X: px(6.8), Y: py(7.8) },
                PointF { X: px(5.8), Y: py(12.6) },
                PointF { X: px(11.2), Y: py(6.2) },
                PointF { X: px(7.2), Y: py(6.2) },
                PointF { X: px(8.2), Y: py(1.4) },
            ];
            GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
        }
        MenuIcon::PanelToggle => {
            let mut p: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut p) == 0 && !p.is_null() {
                add_round_rect_path(p, px(1.6), py(2.0), 10.8 * u, 10.0 * u, 1.8 * u);
                GdipDrawPath(g, pen, p);
                GdipDeletePath(p);
            }
            GdipDrawLine(g, pen, px(1.8), py(5.2), px(12.2), py(5.2));
            let chev = [
                PointF { X: px(4.8), Y: py(7.6) },
                PointF { X: px(7.0), Y: py(9.8) },
                PointF { X: px(9.2), Y: py(7.6) },
            ];
            GdipDrawLines(g, pen, chev.as_ptr(), chev.len() as i32);
        }
        MenuIcon::Pin => {
            let head = [
                PointF { X: px(5.2), Y: py(2.2) },
                PointF { X: px(8.8), Y: py(2.2) },
                PointF { X: px(8.2), Y: py(6.2) },
                PointF { X: px(10.6), Y: py(8.2) },
                PointF { X: px(3.4), Y: py(8.2) },
                PointF { X: px(5.8), Y: py(6.2) },
                PointF { X: px(5.2), Y: py(2.2) },
            ];
            GdipDrawLines(g, pen, head.as_ptr(), head.len() as i32);
            GdipDrawLine(g, pen, px(7.0), py(8.2), px(7.0), py(12.2));
        }
        MenuIcon::Pause => {
            let mut p1: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut p1) == 0 && !p1.is_null() {
                add_round_rect_path(p1, px(3.0), py(2.6), 2.8 * u, 8.8 * u, 1.0 * u);
                GdipDrawPath(g, pen, p1);
                GdipDeletePath(p1);
            }
            let mut p2: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut p2) == 0 && !p2.is_null() {
                add_round_rect_path(p2, px(8.2), py(2.6), 2.8 * u, 8.8 * u, 1.0 * u);
                GdipDrawPath(g, pen, p2);
                GdipDeletePath(p2);
            }
        }
        MenuIcon::Settings => {
            GdipDrawLine(g, pen, px(2.0), py(4.0), px(5.0), py(4.0));
            GdipDrawLine(g, pen, px(8.2), py(4.0), px(12.0), py(4.0));
            GdipDrawEllipse(g, pen, px(5.0), py(2.4), 3.2 * u, 3.2 * u);
            GdipDrawLine(g, pen, px(2.0), py(10.0), px(6.2), py(10.0));
            GdipDrawLine(g, pen, px(9.4), py(10.0), px(12.0), py(10.0));
            GdipDrawEllipse(g, pen, px(6.2), py(8.4), 3.2 * u, 3.2 * u);
        }
        MenuIcon::Refresh => {
            GdipDrawArc(g, pen, px(2.2), py(2.2), 9.6 * u, 9.6 * u, 30.0, 295.0);
            let arr = [
                PointF { X: px(9.0), Y: py(2.2) },
                PointF { X: px(11.8), Y: py(2.2) },
                PointF { X: px(11.8), Y: py(5.0) },
            ];
            GdipDrawLines(g, pen, arr.as_ptr(), arr.len() as i32);
        }
        MenuIcon::Globe => {
            GdipDrawEllipse(g, pen, px(1.8), py(1.8), 10.4 * u, 10.4 * u);
            GdipDrawEllipse(g, pen, px(4.6), py(1.8), 4.8 * u, 10.4 * u);
            GdipDrawLine(g, pen, px(2.0), py(7.0), px(12.0), py(7.0));
        }
        MenuIcon::Sun => {
            GdipDrawEllipse(g, pen, px(4.4), py(4.4), 5.2 * u, 5.2 * u);
            GdipDrawLine(g, pen, px(7.0), py(1.4), px(7.0), py(2.8));
            GdipDrawLine(g, pen, px(7.0), py(11.2), px(7.0), py(12.6));
            GdipDrawLine(g, pen, px(1.4), py(7.0), px(2.8), py(7.0));
            GdipDrawLine(g, pen, px(11.2), py(7.0), px(12.6), py(7.0));
            GdipDrawLine(g, pen, px(3.0), py(3.0), px(4.0), py(4.0));
            GdipDrawLine(g, pen, px(10.0), py(10.0), px(11.0), py(11.0));
            GdipDrawLine(g, pen, px(11.0), py(3.0), px(10.0), py(4.0));
            GdipDrawLine(g, pen, px(4.0), py(10.0), px(3.0), py(11.0));
        }
        MenuIcon::Moon => {
            GdipDrawArc(g, pen, px(2.2), py(2.2), 9.6 * u, 9.6 * u, 25.0, 235.0);
            GdipDrawArc(g, pen, px(5.4), py(1.6), 7.6 * u, 7.6 * u, 65.0, 145.0);
        }
        MenuIcon::Monitor => {
            let mut p: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut p) == 0 && !p.is_null() {
                add_round_rect_path(p, px(1.6), py(2.2), 10.8 * u, 7.2 * u, 1.4 * u);
                GdipDrawPath(g, pen, p);
                GdipDeletePath(p);
            }
            GdipDrawLine(g, pen, px(7.0), py(9.4), px(7.0), py(11.8));
            GdipDrawLine(g, pen, px(4.4), py(11.8), px(9.6), py(11.8));
        }
        MenuIcon::Download => {
            GdipDrawLine(g, pen, px(7.0), py(2.0), px(7.0), py(9.2));
            let arr = [
                PointF { X: px(4.2), Y: py(6.6) },
                PointF { X: px(7.0), Y: py(9.4) },
                PointF { X: px(9.8), Y: py(6.6) },
            ];
            GdipDrawLines(g, pen, arr.as_ptr(), arr.len() as i32);
            let tray = [
                PointF { X: px(2.2), Y: py(9.6) },
                PointF { X: px(2.2), Y: py(11.8) },
                PointF { X: px(11.8), Y: py(11.8) },
                PointF { X: px(11.8), Y: py(9.6) },
            ];
            GdipDrawLines(g, pen, tray.as_ptr(), tray.len() as i32);
        }
        MenuIcon::FileText => {
            let mut p: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut p) == 0 && !p.is_null() {
                add_round_rect_path(p, px(2.6), py(1.8), 8.8 * u, 10.4 * u, 1.4 * u);
                GdipDrawPath(g, pen, p);
                GdipDeletePath(p);
            }
            GdipDrawLine(g, pen, px(4.8), py(5.2), px(9.2), py(5.2));
            GdipDrawLine(g, pen, px(4.8), py(7.4), px(9.2), py(7.4));
            GdipDrawLine(g, pen, px(4.8), py(9.6), px(7.6), py(9.6));
        }
        MenuIcon::Power => {
            GdipDrawLine(g, pen, px(7.0), py(1.8), px(7.0), py(6.6));
            GdipDrawArc(g, pen, px(2.4), py(2.8), 9.2 * u, 9.2 * u, -45.0, 270.0);
        }
    }
    GdipDeletePen(pen);
}

unsafe fn compute_layout(
    session: &Session,
    quick_actions: &[QuickAction],
    items: &[MenuItem],
) -> (i32, i32, Vec<RECT>, Vec<RECT>, Option<i32>) {
    let dpi = session.dpi;
    let pad = scale(6, dpi);
    let min_w = scale(244, dpi);
    let max_w = scale(320, dpi);
    let row_h = scale(34, dpi);
    let sep_h = scale(9, dpi);

    let hdc = GetDC(null_mut());
    let mut best_w = min_w;
    if !hdc.is_null() {
        for item in items {
            let (label, badge, is_sub) = match item {
                MenuItem::Action { label, badge, .. } => (label.as_str(), badge.as_deref(), false),
                MenuItem::Submenu { label, badge, .. } => (label.as_str(), badge.as_deref(), true),
                MenuItem::Separator => continue,
            };
            let lw = measure_text_width(hdc, session.font, label);
            let bw = badge
                .map(|b| measure_text_width(hdc, session.small_font, b) + scale(20, dpi))
                .unwrap_or(0);
            let extra = scale(36, dpi) + if is_sub { scale(20, dpi) } else { scale(12, dpi) };
            let need = pad * 2 + extra + lw + bw + scale(14, dpi);
            best_w = best_w.max(need);
        }
        ReleaseDC(null_mut(), hdc);
    }
    let width = best_w.clamp(min_w, max_w);

    let mut y = pad;
    let mut quick_rects = Vec::new();
    let mut quick_divider_y = None;
    if !quick_actions.is_empty() {
        let top_pad = scale(4, dpi);
        let qh = scale(52, dpi);
        let gap = scale(6, dpi);
        let count = quick_actions.len() as i32;
        let inner_w = width - pad * 2;
        let slot_w = (inner_w - gap * (count - 1)) / count;
        let qy = y + top_pad;
        for i in 0..count {
            let qx = pad + i * (slot_w + gap);
            quick_rects.push(RECT {
                left: qx,
                top: qy,
                right: qx + slot_w,
                bottom: qy + qh,
            });
        }
        y = qy + qh + scale(4, dpi);
        quick_divider_y = Some(y);
        y += scale(6, dpi);
    }

    let mut row_rects = Vec::with_capacity(items.len());
    for item in items {
        let h = match item {
            MenuItem::Separator => sep_h,
            _ => row_h,
        };
        row_rects.push(RECT {
            left: pad,
            top: y,
            right: width - pad,
            bottom: y + h,
        });
        y += h;
    }
    let height = y + pad;
    (width, height, quick_rects, row_rects, quick_divider_y)
}

fn pt_in_rect(rc: &RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

fn hit_test(data: &MenuWindowData, x: i32, y: i32) -> Option<HoverTarget> {
    for (i, rc) in data.quick_rects.iter().enumerate() {
        if pt_in_rect(rc, x, y) {
            return Some(HoverTarget::Quick(i));
        }
    }
    if x >= 0 && x < data.width {
        for (i, rc) in data.row_rects.iter().enumerate() {
            if y >= rc.top && y < rc.bottom {
                if !matches!(data.items.get(i), Some(MenuItem::Separator)) {
                    return Some(HoverTarget::Row(i));
                }
                return None;
            }
        }
    }
    None
}

fn target_enabled(data: &MenuWindowData, target: HoverTarget) -> bool {
    match target {
        HoverTarget::Quick(i) => data.quick_actions.get(i).is_some_and(|q| q.enabled),
        HoverTarget::Row(i) => match data.items.get(i) {
            Some(MenuItem::Action { enabled, .. }) => *enabled,
            Some(MenuItem::Submenu { .. }) => true,
            _ => false,
        },
    }
}

unsafe fn close_submenu(session: &mut Session) {
    if !session.sub_hwnd.is_null() {
        let sub = session.sub_hwnd;
        session.sub_hwnd = null_mut();
        session.sub_owner_row = None;
        DestroyWindow(sub);
    }
}

unsafe fn open_submenu_for_row(parent: &mut MenuWindowData, row_idx: usize) {
    let session = &mut *parent.session;
    if session.sub_owner_row == Some(row_idx) && !session.sub_hwnd.is_null() {
        return;
    }
    close_submenu(session);
    let Some(MenuItem::Submenu { items, .. }) = parent.items.get(row_idx) else {
        return;
    };
    if items.is_empty() {
        return;
    }
    let Some(row_rc) = parent.row_rects.get(row_idx) else {
        return;
    };
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(parent.hwnd, &mut wr);
    let (sub_w, sub_h, sub_q, sub_r, sub_div) = compute_layout(session, &[], items);

    let pt = POINT {
        x: wr.left,
        y: wr.top + row_rc.top,
    };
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

    let mut sx = wr.right;
    if sx + sub_w > work.right - 4 {
        sx = wr.left - sub_w;
    }
    sx = sx.clamp(work.left + 4, (work.right - sub_w - 4).max(work.left + 4));
    let mut sy = wr.top + row_rc.top - scale(6, session.dpi);
    sy = sy.clamp(work.top + 4, (work.bottom - sub_h - 4).max(work.top + 4));

    let sub_data = Box::new(MenuWindowData {
        session: parent.session,
        is_submenu: true,
        hwnd: null_mut(),
        quick_actions: Vec::new(),
        items: items.clone(),
        quick_rects: sub_q,
        row_rects: sub_r,
        width: sub_w,
        height: sub_h,
        quick_divider_y: sub_div,
        hover: None,
        tracking_leave: false,
        pending_sub_row: None,
    });
    let sub_ptr = Box::into_raw(sub_data);
    let hwnd = create_menu_window(sx, sy, sub_w, sub_h, session, sub_ptr);
    if hwnd.is_null() {
        drop(Box::from_raw(sub_ptr));
        return;
    }
    (*sub_ptr).hwnd = hwnd;
    session.sub_hwnd = hwnd;
    session.sub_owner_row = Some(row_idx);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
}

unsafe fn create_menu_window(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    session: &Session,
    data_ptr: *mut MenuWindowData,
) -> HWND {
    let hinst = GetModuleHandleW(null_mut());
    let cls = to_wide(MENU_CLASS);
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        cls.as_ptr(),
        to_wide("").as_ptr(),
        WS_POPUP,
        x,
        y,
        w,
        h,
        null_mut(),
        null_mut(),
        hinst,
        data_ptr as *mut _,
    );
    if !hwnd.is_null() {
        crate::ui_theme::apply_rounded_dwm_frame(hwnd, session.theme, session.pal.border_bgr);
    }
    hwnd
}

unsafe fn paint_menu(hdc: HDC, data: &MenuWindowData) {
    let session = &*data.session;
    let pal = session.pal;
    let dpi = session.dpi;
    let w = data.width.max(1);
    let h = data.height.max(1);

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
    FillRect(mem_dc, &full, session.bg_brush);

    // 预计算文本/徽章绘制任务，确保在 GdipDeleteGraphics 之后再调用原生 GDI DrawTextW
    struct TextTask {
        rc: RECT,
        text: Vec<u16>,
        color: u32,
        small: bool,
        center: bool,
    }
    // ---------- 阶段 0：预测量徽章文字宽度（严禁在 GpGraphics 存活期调用 GDI） ----------
    let badge_widths: Vec<i32> = data
        .items
        .iter()
        .map(|item| match item {
            MenuItem::Action {
                badge: Some(btxt), ..
            }
            | MenuItem::Submenu {
                badge: Some(btxt), ..
            } => measure_text_width(mem_dc, session.small_font, btxt) + scale(12, dpi),
            _ => 0,
        })
        .collect();

    let mut text_tasks: Vec<TextTask> = Vec::new();

    // ---------- 阶段 1：纯 GDI+ ----------
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);

        // 顶部快捷图标栏
        let icon_box_w = scale(38, dpi);
        let icon_box_h = scale(34, dpi);
        let icon_sz = scale(14, dpi) as f32;
        for (i, qa) in data.quick_actions.iter().enumerate() {
            let Some(rc) = data.quick_rects.get(i) else {
                continue;
            };
            let hovered = qa.enabled && data.hover == Some(HoverTarget::Quick(i));
            let bx = rc.left + ((rc.right - rc.left) - icon_box_w) / 2;
            let by = rc.top;
            let fill_col = if qa.active && qa.enabled {
                if hovered {
                    blend_color(pal.active_bg, pal.active_fg, 0.14)
                } else {
                    pal.active_bg
                }
            } else if hovered {
                pal.hover
            } else {
                pal.bg
            };
            let stroke_col = if qa.active && qa.enabled {
                blend_color(pal.active_bg, pal.active_fg, 0.35)
            } else {
                pal.border
            };
            fill_round_rect(
                g,
                bx as f32 + 0.5,
                by as f32 + 0.5,
                (icon_box_w - 1) as f32,
                (icon_box_h - 1) as f32,
                scale(8, dpi) as f32,
                fill_col,
                Some(stroke_col),
            );
            let ic_col = if !qa.enabled {
                blend_color(pal.muted, pal.bg, 0.5)
            } else if qa.active {
                pal.active_fg
            } else {
                pal.text
            };
            draw_menu_icon(
                g,
                qa.icon,
                bx as f32 + (icon_box_w as f32 - icon_sz) * 0.5,
                by as f32 + (icon_box_h as f32 - icon_sz) * 0.5,
                icon_sz,
                dpi,
                ic_col,
            );
            let lbl_col = if !qa.enabled {
                blend_color(pal.muted, pal.bg, 0.5)
            } else if qa.active {
                pal.active_fg
            } else {
                pal.muted
            };
            text_tasks.push(TextTask {
                rc: RECT {
                    left: rc.left - scale(2, dpi),
                    top: by + icon_box_h + scale(2, dpi),
                    right: rc.right + scale(2, dpi),
                    bottom: rc.bottom,
                },
                text: to_wide(&qa.label),
                color: lbl_col,
                small: true,
                center: true,
            });
        }

        // 快捷栏底部分割线
        if let Some(dy) = data.quick_divider_y {
            let mut sep_pen: *mut GpPen = null_mut();
            if GdipCreatePen1(
                colorref_to_argb(blend_color(pal.bg, pal.border, 0.85)),
                1.0,
                UnitPixel,
                &mut sep_pen,
            ) == 0
                && !sep_pen.is_null()
            {
                let x0 = scale(10, dpi) as f32;
                let x1 = (w - scale(10, dpi)) as f32;
                GdipDrawLine(g, sep_pen, x0, dy as f32 + 0.5, x1, dy as f32 + 0.5);
                GdipDeletePen(sep_pen);
            }
        }

        // 列表项
        let row_r = scale(6, dpi) as f32;
        let chevron_sz = scale(10, dpi) as f32;
        for (i, item) in data.items.iter().enumerate() {
            let Some(rc) = data.row_rects.get(i) else {
                continue;
            };
            match item {
                MenuItem::Separator => {
                    let cy = (rc.top + rc.bottom) as f32 * 0.5;
                    let mut sep_pen: *mut GpPen = null_mut();
                    if GdipCreatePen1(
                        colorref_to_argb(blend_color(pal.bg, pal.border, 0.85)),
                        1.0,
                        UnitPixel,
                        &mut sep_pen,
                    ) == 0
                        && !sep_pen.is_null()
                    {
                        let x0 = scale(10, dpi) as f32;
                        let x1 = (w - scale(10, dpi)) as f32;
                        GdipDrawLine(g, sep_pen, x0, cy, x1, cy);
                        GdipDeletePen(sep_pen);
                    }
                }
                MenuItem::Action {
                    icon,
                    label,
                    badge,
                    enabled,
                    danger,
                    checked,
                    ..
                } => {
                    let hovered = *enabled && data.hover == Some(HoverTarget::Row(i));
                    if hovered {
                        let hbg = if *danger { pal.danger_hover } else { pal.hover };
                        fill_round_rect(
                            g,
                            rc.left as f32,
                            rc.top as f32,
                            (rc.right - rc.left) as f32,
                            (rc.bottom - rc.top) as f32,
                            row_r,
                            hbg,
                            None,
                        );
                    }
                    let fg = if !*enabled {
                        blend_color(pal.muted, pal.bg, 0.5)
                    } else if *danger {
                        pal.danger
                    } else {
                        pal.text
                    };
                    let ix = (rc.left + scale(10, dpi)) as f32;
                    let iy = rc.top as f32 + ((rc.bottom - rc.top) as f32 - icon_sz) * 0.5;
                    if *checked {
                        draw_check_icon(g, ix, iy, icon_sz, dpi, fg);
                    } else if let Some(ic) = *icon {
                        draw_menu_icon(g, ic, ix, iy, icon_sz, dpi, fg);
                    }
                    let mut text_right = rc.right - scale(10, dpi);
                    if let Some(btxt) = badge {
                        let bw = badge_widths.get(i).copied().unwrap_or(0);
                        let bh = scale(20, dpi);
                        let br = text_right;
                        let bl = br - bw;
                        let bt = rc.top + ((rc.bottom - rc.top) - bh) / 2;
                        fill_round_rect(
                            g,
                            bl as f32,
                            bt as f32,
                            bw as f32,
                            bh as f32,
                            scale(5, dpi) as f32,
                            pal.hover,
                            Some(pal.border),
                        );
                        text_tasks.push(TextTask {
                            rc: RECT {
                                left: bl,
                                top: bt,
                                right: br,
                                bottom: bt + bh,
                            },
                            text: to_wide(btxt),
                            color: pal.muted,
                            small: true,
                            center: true,
                        });
                        text_right = bl - scale(8, dpi);
                    }
                    text_tasks.push(TextTask {
                        rc: RECT {
                            left: rc.left + scale(32, dpi),
                            top: rc.top,
                            right: text_right.max(rc.left + scale(32, dpi)),
                            bottom: rc.bottom,
                        },
                        text: to_wide(label),
                        color: fg,
                        small: false,
                        center: false,
                    });
                }
                MenuItem::Submenu {
                    icon,
                    label,
                    badge,
                    ..
                } => {
                    let hovered = data.hover == Some(HoverTarget::Row(i))
                        || session.sub_owner_row == Some(i);
                    if hovered {
                        fill_round_rect(
                            g,
                            rc.left as f32,
                            rc.top as f32,
                            (rc.right - rc.left) as f32,
                            (rc.bottom - rc.top) as f32,
                            row_r,
                            pal.hover,
                            None,
                        );
                    }
                    let ix = (rc.left + scale(10, dpi)) as f32;
                    let iy = rc.top as f32 + ((rc.bottom - rc.top) as f32 - icon_sz) * 0.5;
                    if let Some(ic) = *icon {
                        draw_menu_icon(g, ic, ix, iy, icon_sz, dpi, pal.text);
                    }
                    let cx = (rc.right - scale(18, dpi)) as f32;
                    let cy = rc.top as f32 + ((rc.bottom - rc.top) as f32 - chevron_sz) * 0.5;
                    draw_chevron_right(g, cx, cy, chevron_sz, dpi, pal.muted);

                    let mut text_right = rc.right - scale(22, dpi);
                    if let Some(btxt) = badge {
                        let bw = badge_widths.get(i).copied().unwrap_or(0);
                        let bh = scale(20, dpi);
                        let br = text_right;
                        let bl = br - bw;
                        let bt = rc.top + ((rc.bottom - rc.top) - bh) / 2;
                        fill_round_rect(
                            g,
                            bl as f32,
                            bt as f32,
                            bw as f32,
                            bh as f32,
                            scale(5, dpi) as f32,
                            pal.hover,
                            Some(pal.border),
                        );
                        text_tasks.push(TextTask {
                            rc: RECT {
                                left: bl,
                                top: bt,
                                right: br,
                                bottom: bt + bh,
                            },
                            text: to_wide(btxt),
                            color: pal.muted,
                            small: true,
                            center: true,
                        });
                        text_right = bl - scale(8, dpi);
                    }
                    text_tasks.push(TextTask {
                        rc: RECT {
                            left: rc.left + scale(32, dpi),
                            top: rc.top,
                            right: text_right.max(rc.left + scale(32, dpi)),
                            bottom: rc.bottom,
                        },
                        text: to_wide(label),
                        color: pal.text,
                        small: false,
                        center: false,
                    });
                }
            }
        }
        GdipDeleteGraphics(g);
    }

    // ---------- 阶段 2：纯 GDI 文字 ----------
    SetBkMode(mem_dc, TRANSPARENT as i32);
    let old_font = SelectObject(mem_dc, session.font);
    for mut task in text_tasks {
        SelectObject(
            mem_dc,
            if task.small {
                session.small_font
            } else {
                session.font
            },
        );
        SetTextColor(mem_dc, task.color);
        let flags = if task.center {
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX
        } else {
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX
        };
        DrawTextW(mem_dc, task.text.as_mut_ptr(), -1, &mut task.rc, flags);
    }
    SelectObject(mem_dc, old_font);

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

unsafe fn activate_target(data: &mut MenuWindowData, target: HoverTarget) {
    match target {
        HoverTarget::Quick(i) => {
            if let Some(q) = data.quick_actions.get(i).filter(|q| q.enabled) {
                let session = &mut *data.session;
                session.result = Some(q.id);
                session.done = true;
            }
        }
        HoverTarget::Row(i) => match data.items.get(i) {
            Some(MenuItem::Action {
                id, enabled: true, ..
            }) => {
                let session = &mut *data.session;
                session.result = Some(*id);
                session.done = true;
            }
            Some(MenuItem::Submenu { .. }) => {
                KillTimer(data.hwnd, TIMER_OPEN_SUBMENU);
                data.pending_sub_row = None;
                open_submenu_for_row(data, i);
            }
            _ => {}
        },
    }
}

fn step_row_hover(data: &MenuWindowData, dir: isize) -> Option<HoverTarget> {
    let valid: Vec<usize> = data
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            MenuItem::Action { enabled: true, .. } | MenuItem::Submenu { .. } => Some(i),
            _ => None,
        })
        .collect();
    if valid.is_empty() {
        return None;
    }
    let cur = match data.hover {
        Some(HoverTarget::Row(r)) => valid.iter().position(|&x| x == r),
        _ => None,
    };
    let next_pos = match cur {
        Some(p) => {
            let n = valid.len() as isize;
            (((p as isize) + dir).rem_euclid(n)) as usize
        }
        None if dir > 0 => 0,
        None => valid.len() - 1,
    };
    Some(HoverTarget::Row(valid[next_pos]))
}

unsafe extern "system" fn menu_wnd_proc(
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
    let data_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MenuWindowData;
    if data_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_DESTROY {
        KillTimer(hwnd, TIMER_OPEN_SUBMENU);
        KillTimer(hwnd, TIMER_CLOSE_SUBMENU);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(data_ptr));
        return 0;
    }
    let data = &mut *data_ptr;

    match msg {
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE if data.is_submenu => MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => {
            let cur = if data.hover.is_some_and(|t| target_enabled(data, t)) {
                IDC_HAND
            } else {
                IDC_ARROW
            };
            SetCursor(LoadCursorW(null_mut(), cur));
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_menu(hdc, data);
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            if !data.tracking_leave {
                data.tracking_leave = true;
                let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                TrackMouseEvent(&mut tme);
            }
            if data.is_submenu {
                let root = (*data.session).root_hwnd;
                if !root.is_null() {
                    KillTimer(root, TIMER_CLOSE_SUBMENU);
                }
            }
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            let new_hover = hit_test(data, x, y);
            if data.hover != new_hover {
                data.hover = new_hover;
                InvalidateRect(hwnd, null_mut(), 0);
                if !data.is_submenu {
                    let session = &mut *data.session;
                    match new_hover {
                        Some(HoverTarget::Row(r))
                            if matches!(data.items.get(r), Some(MenuItem::Submenu { .. })) =>
                        {
                            KillTimer(hwnd, TIMER_CLOSE_SUBMENU);
                            if session.sub_owner_row != Some(r) {
                                data.pending_sub_row = Some(r);
                                SetTimer(hwnd, TIMER_OPEN_SUBMENU, SUBMENU_DELAY_MS, None);
                            }
                        }
                        _ => {
                            KillTimer(hwnd, TIMER_OPEN_SUBMENU);
                            data.pending_sub_row = None;
                            if !session.sub_hwnd.is_null() {
                                SetTimer(hwnd, TIMER_CLOSE_SUBMENU, SUBMENU_CLOSE_DELAY_MS, None);
                            }
                        }
                    }
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            data.tracking_leave = false;
            if data.hover.take().is_some() {
                InvalidateRect(hwnd, null_mut(), 0);
            }
            if !data.is_submenu && data.pending_sub_row.is_some() {
                KillTimer(hwnd, TIMER_OPEN_SUBMENU);
                data.pending_sub_row = None;
            }
            0
        }
        WM_TIMER if wparam == TIMER_OPEN_SUBMENU => {
            KillTimer(hwnd, TIMER_OPEN_SUBMENU);
            if let Some(r) = data.pending_sub_row.take() {
                if data.hover == Some(HoverTarget::Row(r)) {
                    open_submenu_for_row(data, r);
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            0
        }
        WM_TIMER if wparam == TIMER_CLOSE_SUBMENU => {
            KillTimer(hwnd, TIMER_CLOSE_SUBMENU);
            let session = &mut *data.session;
            if !session.sub_hwnd.is_null() {
                let mut pt: POINT = std::mem::zeroed();
                let mut sub_rc: RECT = std::mem::zeroed();
                let in_sub = GetCursorPos(&mut pt) != 0
                    && GetWindowRect(session.sub_hwnd, &mut sub_rc) != 0
                    && pt_in_rect(&sub_rc, pt.x, pt.y);
                let on_owner = session
                    .sub_owner_row
                    .is_some_and(|r| data.hover == Some(HoverTarget::Row(r)));
                if !in_sub && !on_owner {
                    close_submenu(session);
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => 0,
        WM_LBUTTONUP => {
            let x = (lparam as i16) as i32;
            let y = ((lparam >> 16) as i16) as i32;
            if let Some(target) = hit_test(data, x, y) {
                activate_target(data, target);
            }
            0
        }
        WM_RBUTTONUP => {
            let session = &mut *data.session;
            session.done = true;
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let session = &mut *data.session;
            // 若子菜单已展开，将键盘导航优先路由到子菜单
            if !data.is_submenu && !session.sub_hwnd.is_null() {
                let sub_hwnd = session.sub_hwnd;
                if vk == VK_ESCAPE || vk == VK_LEFT {
                    close_submenu(session);
                    InvalidateRect(hwnd, null_mut(), 0);
                    return 0;
                }
                let sub_ptr = GetWindowLongPtrW(sub_hwnd, GWLP_USERDATA) as *mut MenuWindowData;
                if !sub_ptr.is_null() {
                    let sub_data = &mut *sub_ptr;
                    if vk == VK_UP || vk == VK_DOWN {
                        let dir = if vk == VK_DOWN { 1 } else { -1 };
                        if let Some(next) = step_row_hover(sub_data, dir) {
                            sub_data.hover = Some(next);
                            InvalidateRect(sub_hwnd, null_mut(), 0);
                        }
                        return 0;
                    }
                    if vk == VK_RETURN {
                        if let Some(target) = sub_data.hover {
                            activate_target(sub_data, target);
                        }
                        return 0;
                    }
                }
            }
            if vk == VK_ESCAPE {
                if data.is_submenu {
                    close_submenu(session);
                } else {
                    session.done = true;
                }
                return 0;
            }
            if vk == VK_UP || vk == VK_DOWN {
                let dir = if vk == VK_DOWN { 1 } else { -1 };
                if let Some(next) = step_row_hover(data, dir) {
                    data.hover = Some(next);
                    InvalidateRect(hwnd, null_mut(), 0);
                }
                return 0;
            }
            if vk == VK_RIGHT && !data.is_submenu {
                if let Some(HoverTarget::Row(r)) = data.hover {
                    if matches!(data.items.get(r), Some(MenuItem::Submenu { .. })) {
                        open_submenu_for_row(data, r);
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                }
                return 0;
            }
            if vk == VK_LEFT && data.is_submenu {
                close_submenu(session);
                return 0;
            }
            if vk == VK_RETURN {
                if let Some(target) = data.hover {
                    activate_target(data, target);
                }
                return 0;
            }
            0
        }
        WM_ACTIVATE => {
            let state = (wparam & 0xFFFF) as u32;
            if state == WA_INACTIVE {
                let other = lparam as HWND;
                let session = &mut *data.session;
                if other != session.root_hwnd && other != session.sub_hwnd {
                    session.done = true;
                }
            }
            0
        }
        WM_CANCELMODE => {
            let session = &mut *data.session;
            session.done = true;
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn show_context_menu(
    owner: HWND,
    x: i32,
    y: i32,
    quick_actions: Vec<QuickAction>,
    items: Vec<MenuItem>,
    dpi: u32,
    theme: Theme,
) -> Option<usize> {
    unsafe {
        let hinst = GetModuleHandleW(null_mut());
        let cls = to_wide(MENU_CLASS);
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_DROPSHADOW;
        wc.lpfnWndProc = Some(menu_wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = cls.as_ptr();
        RegisterClassExW(&wc);

        let pal = palette(theme);
        let font = create_menu_font(dpi, 13);
        let small_font = create_menu_font(dpi, 11);
        let bg_brush = CreateSolidBrush(pal.bg);

        let session = Box::new(Session {
            result: None,
            done: false,
            root_hwnd: null_mut(),
            sub_hwnd: null_mut(),
            sub_owner_row: None,
            dpi,
            theme,
            pal,
            font,
            small_font,
            bg_brush,
        });
        let session_ptr: *mut Session = Box::into_raw(session);

        let (width, height, quick_rects, row_rects, quick_divider_y) =
            compute_layout(&*session_ptr, &quick_actions, &items);

        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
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
        let mut px = x;
        let mut py = y;
        if px + width > work.right - 4 {
            px = x - width;
        }
        if py + height > work.bottom - 4 {
            py = y - height;
        }
        px = px.clamp(work.left + 4, (work.right - width - 4).max(work.left + 4));
        py = py.clamp(work.top + 4, (work.bottom - height - 4).max(work.top + 4));

        let root_data = Box::new(MenuWindowData {
            session: session_ptr,
            is_submenu: false,
            hwnd: null_mut(),
            quick_actions,
            items,
            quick_rects,
            row_rects,
            width,
            height,
            quick_divider_y,
            hover: None,
            tracking_leave: false,
            pending_sub_row: None,
        });
        let root_ptr = Box::into_raw(root_data);
        let root_hwnd = create_menu_window(px, py, width, height, &*session_ptr, root_ptr);
        if root_hwnd.is_null() {
            drop(Box::from_raw(root_ptr));
            drop(Box::from_raw(session_ptr));
            DeleteObject(font);
            DeleteObject(small_font);
            DeleteObject(bg_brush);
            return None;
        }
        (*root_ptr).hwnd = root_hwnd;
        (*session_ptr).root_hwnd = root_hwnd;

        let _ = owner;
        ShowWindow(root_hwnd, SW_SHOW);
        crate::focus::force_foreground_window(root_hwnd);

        let mut msg: MSG = std::mem::zeroed();
        loop {
            if (*session_ptr).done {
                break;
            }
            let ret = GetMessageW(&mut msg, null_mut(), 0, 0);
            if ret <= 0 {
                if ret == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            // If submenu is open and user presses keyboard arrows/Esc, route them to active window.
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        close_submenu(&mut *session_ptr);
        DestroyWindow(root_hwnd);
        let session = Box::from_raw(session_ptr);
        let result = session.result;
        DeleteObject(font);
        DeleteObject(small_font);
        DeleteObject(bg_brush);
        result
    }
}
