use crate::config::{ScreenshotPrompt, Theme};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Once;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, GetDC, InvalidateRect, ReleaseDC, ScreenToClient,
    SelectObject, SetBkMode, SetTextColor, UpdateWindow, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
    DT_CALCRECT, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_SEMIBOLD, HDC,
    HGDIOBJ, OUT_DEFAULT_PRECIS, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    CombineModeReplace, FillModeAlternate, FillModeWinding, GdipAddPathArc, GdipClosePathFigure,
    GdipCreateBitmapFromHBITMAP, GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1,
    GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen,
    GdipDisposeImage, GdipDrawLine, GdipDrawPath, GdipDrawRectangleI, GdipFillPath,
    GdipFillPolygonI, GdipFillRectangleI, GdipResetClip, GdipSaveImageToFile, GdipSetClipRectI,
    GdipSetSmoothingMode, GpBitmap, GpBrush, GpGraphics, GpImage, GpPath, GpPen, GpSolidFill,
    Point as GpPoint, SmoothingModeAntiAlias, UnitPixel,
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
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, LoadCursorW, PostQuitMessage, RegisterClassExW,
    SetCursor, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    CREATESTRUCTW, CS_DBLCLKS, GWLP_USERDATA, IDC_CROSS, IDC_HAND, IDC_SIZEALL, IDC_SIZENESW,
    IDC_SIZENWSE, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_SHOW, WM_CLOSE, WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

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
const TOOLBAR_H: i32 = 38;
const TOOLBAR_PAD: i32 = 6;
const TOOLBAR_RADIUS: f32 = 8.0;
const TOOLBAR_ITEM_H: i32 = 28;
const TOOLBAR_ICON_W: i32 = 28;
const TOOLBAR_CONFIRM_W: i32 = 30;
const TOOLBAR_GAP: i32 = 2;
const TOOLBAR_PROMPT_GAP: i32 = 4;
const TOOLBAR_DIVIDER_MARGIN: i32 = 5;
const TOOLBAR_MAX_PROMPTS: usize = 6;

pub struct CapturedScreenshot {
    pub png_bytes: Vec<u8>,
    pub dib_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub prompt: Option<String>,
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BarAction {
    ToolRect,
    ToolArrow,
    Undo,
    Prompt(usize),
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
    Corner(usize),
    Inside,
    Outside,
}

struct OverlayState {
    desk_dc: HDC,
    dim_dc: HDC,
    buf_dc: HDC,
    font: *mut c_void,
    vw: i32,
    vh: i32,
    theme: Theme,
    prompts: Vec<ScreenshotPrompt>,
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
    shadow: u32,
    fg: u32,
    disabled: u32,
    hover: u32,
    active_bg: u32,
    active_border: u32,
    divider: u32,
    confirm_bg: u32,
    confirm_fg: u32,
}

fn toolbar_palette(theme: Theme) -> ToolbarPalette {
    match theme {
        Theme::Light => ToolbarPalette {
            bg: argb(252, 255, 255, 255),
            border: argb(255, 227, 226, 223),
            shadow: argb(38, 15, 15, 15),
            fg: bgr(0x37, 0x35, 0x2F),
            disabled: bgr(0xA9, 0xA8, 0xA5),
            hover: argb(255, 243, 242, 239),
            active_bg: argb(255, 239, 239, 237),
            active_border: argb(255, 224, 62, 62),
            divider: argb(255, 233, 233, 231),
            confirm_bg: argb(255, 47, 46, 42),
            confirm_fg: bgr(255, 255, 255),
        },
        Theme::Dark => ToolbarPalette {
            bg: argb(250, 37, 37, 37),
            border: argb(255, 55, 55, 55),
            shadow: argb(90, 0, 0, 0),
            fg: bgr(0xE6, 0xE5, 0xE3),
            disabled: bgr(0x6D, 0x6D, 0x6C),
            hover: argb(255, 47, 47, 47),
            active_bg: argb(255, 58, 58, 58),
            active_border: argb(255, 255, 107, 107),
            divider: argb(255, 55, 55, 55),
            confirm_bg: argb(255, 230, 229, 227),
            confirm_fg: bgr(32, 32, 32),
        },
    }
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

fn handle_rect(sel: RECT, idx: usize) -> RECT {
    let (x, y) = match idx {
        0 => (sel.left, sel.top),
        1 => (sel.right, sel.top),
        2 => (sel.right, sel.bottom),
        _ => (sel.left, sel.bottom),
    };
    RECT {
        left: x - 3,
        top: y - 3,
        right: x + 4,
        bottom: y + 4,
    }
}

fn handle_hit_rect(sel: RECT, idx: usize) -> RECT {
    let r = handle_rect(sel, idx);
    RECT {
        left: r.left - 2,
        top: r.top - 2,
        right: r.right + 2,
        bottom: r.bottom + 2,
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
        for button in &state.bar_buttons {
            if point_in_rect(pt, button.rect) {
                return HitTarget::Bar(button.action);
            }
        }
        if state.tool == Tool::None {
            for idx in 0..4 {
                if point_in_rect(pt, handle_hit_rect(state.sel_rect, idx)) {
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

unsafe fn measure_text_width(state: &OverlayState, text: &str) -> i32 {
    if state.font.is_null() || state.buf_dc.is_null() {
        return (text.chars().count() as i32 * 12).max(1);
    }
    let wide_text = wide(text);
    let old = SelectObject(state.buf_dc, state.font);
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
    (measure.right - measure.left).max(1)
}

unsafe fn relayout_toolbar(state: &mut OverlayState) {
    state.bar_buttons.clear();
    state.bar_dividers.clear();
    if state.phase != Phase::Editing {
        state.bar_rect = std::mem::zeroed();
        return;
    }
    let mut items: Vec<(BarAction, i32, i32)> = Vec::new();
    let mut rel = TOOLBAR_PAD;

    items.push((BarAction::ToolRect, TOOLBAR_ICON_W, rel));
    rel += TOOLBAR_ICON_W + TOOLBAR_GAP;
    items.push((BarAction::ToolArrow, TOOLBAR_ICON_W, rel));
    rel += TOOLBAR_ICON_W + TOOLBAR_GAP;
    items.push((BarAction::Undo, TOOLBAR_ICON_W, rel));
    rel += TOOLBAR_ICON_W + TOOLBAR_DIVIDER_MARGIN;
    let mut dividers = vec![rel];
    rel += 1 + TOOLBAR_DIVIDER_MARGIN;

    let prompt_entries: Vec<(usize, String, i32)> = state
        .prompts
        .iter()
        .enumerate()
        .take(TOOLBAR_MAX_PROMPTS)
        .map(|(idx, prompt)| {
            let label = prompt_display_label(prompt);
            let width = measure_text_width(state, &label) + 16;
            (idx, label, width)
        })
        .collect();
    for (i, (idx, _label, width)) in prompt_entries.iter().enumerate() {
        if i > 0 {
            rel += TOOLBAR_PROMPT_GAP;
        }
        items.push((BarAction::Prompt(*idx), *width, rel));
        rel += *width;
    }
    if !prompt_entries.is_empty() {
        rel += TOOLBAR_DIVIDER_MARGIN;
        dividers.push(rel);
        rel += 1 + TOOLBAR_DIVIDER_MARGIN;
    }

    items.push((BarAction::Cancel, TOOLBAR_ICON_W, rel));
    rel += TOOLBAR_ICON_W + TOOLBAR_GAP;
    items.push((BarAction::Confirm, TOOLBAR_CONFIRM_W, rel));
    rel += TOOLBAR_CONFIRM_W;

    let bar_w = rel + TOOLBAR_PAD;
    let bar_h = TOOLBAR_H;
    let sel = state.sel_rect;
    let mut top = sel.bottom + 8;
    if top + bar_h > state.vh - 8 {
        let above = sel.top - bar_h - 8;
        if above >= 8 {
            top = above;
        } else {
            top = sel.bottom - bar_h - 10;
        }
    }
    top = top.clamp(0, (state.vh - bar_h).max(0));
    let left = (sel.right - bar_w).clamp(8, (state.vw - bar_w - 8).max(8));
    state.bar_rect = RECT {
        left,
        top,
        right: left + bar_w,
        bottom: top + bar_h,
    };
    let item_top = top + (bar_h - TOOLBAR_ITEM_H) / 2;
    state.bar_buttons = items
        .into_iter()
        .map(|(action, width, rel_x)| BarButton {
            rect: RECT {
                left: left + rel_x,
                top: item_top,
                right: left + rel_x + width,
                bottom: item_top + TOOLBAR_ITEM_H,
            },
            action,
        })
        .collect();
    state.bar_dividers = dividers.into_iter().map(|x| left + x).collect();
}

unsafe fn create_overlay_font() -> *mut c_void {
    let face = wide("Segoe UI");
    CreateFontW(
        -16,
        0,
        0,
        0,
        FW_SEMIBOLD as i32,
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

unsafe fn draw_arrow(
    g: *mut GpGraphics,
    pen: *mut GpPen,
    brush: *mut GpBrush,
    start: POINT,
    end: POINT,
    offset_x: i32,
    offset_y: i32,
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
    GdipDrawLine(g, pen, sx, sy, ex, ey);
    if brush.is_null() {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let head_len = 12.0_f32.min(len);
    let base_x = ex - ux * head_len;
    let base_y = ey - uy * head_len;
    let half = 12.0 * 26.0_f32.to_radians().tan();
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
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(ANNOTATION_RED, 2.5, UnitPixel, &mut pen) != 0 || pen.is_null() {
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
                );
            }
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

unsafe fn draw_toolbar_background(g: *mut GpGraphics, state: &OverlayState) {
    if state.bar_rect.right <= state.bar_rect.left || state.bar_rect.bottom <= state.bar_rect.top {
        return;
    }
    let pal = toolbar_palette(state.theme);
    let bar = state.bar_rect;
    let shadow_rc = RECT {
        left: bar.left,
        top: bar.top + 2,
        right: bar.right,
        bottom: bar.bottom + 2,
    };
    draw_round_rect(g, &shadow_rc, TOOLBAR_RADIUS + 2.0, Some(pal.shadow), None, 0.0);
    draw_round_rect(
        g,
        &bar,
        TOOLBAR_RADIUS,
        Some(pal.bg),
        Some(pal.border),
        1.0,
    );
    for &x in &state.bar_dividers {
        let line = RECT {
            left: x,
            top: bar.top + 9,
            right: x + 1,
            bottom: bar.bottom - 9,
        };
        fill_rect_gp(g, &line, pal.divider);
    }
    for button in &state.bar_buttons {
        let active = matches!(
            (button.action, state.tool),
            (BarAction::ToolRect, Tool::Rect) | (BarAction::ToolArrow, Tool::Arrow)
        );
        let disabled = button.action == BarAction::Undo && state.annotations.is_empty();
        let hovered = !disabled && state.hover_action == Some(button.action);
        let radius = if matches!(button.action, BarAction::Prompt(_)) {
            14.0
        } else {
            6.0
        };
        if button.action == BarAction::Confirm {
            draw_round_rect(g, &button.rect, 6.0, Some(pal.confirm_bg), None, 0.0);
        } else if active {
            draw_round_rect(
                g,
                &button.rect,
                6.0,
                Some(pal.active_bg),
                Some(pal.active_border),
                1.0,
            );
        } else if hovered && !disabled {
            draw_round_rect(g, &button.rect, radius, Some(pal.hover), None, 0.0);
        }
    }
}

unsafe fn draw_toolbar_text(state: &OverlayState) {
    if state.font.is_null() || state.buf_dc.is_null() || state.bar_buttons.is_empty() {
        return;
    }
    let pal = toolbar_palette(state.theme);
    let old_font = SelectObject(state.buf_dc, state.font);
    SetBkMode(state.buf_dc, TRANSPARENT as i32);
    for button in &state.bar_buttons {
        let (text, color) = match button.action {
            BarAction::ToolRect => ("□".to_string(), pal.fg),
            BarAction::ToolArrow => ("↗".to_string(), pal.fg),
            BarAction::Undo => {
                let disabled = state.annotations.is_empty();
                (
                    "↩".to_string(),
                    if disabled { pal.disabled } else { pal.fg },
                )
            }
            BarAction::Prompt(idx) => (
                state
                    .prompts
                    .get(idx)
                    .map(prompt_display_label)
                    .unwrap_or_default(),
                pal.fg,
            ),
            BarAction::Cancel => ("×".to_string(), pal.fg),
            BarAction::Confirm => ("✓".to_string(), pal.confirm_fg),
        };
        SetTextColor(state.buf_dc, color);
        let text_wide = wide(&text);
        let mut text_rect = button.rect;
        DrawTextW(
            state.buf_dc,
            text_wide.as_ptr(),
            -1,
            &mut text_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }
    SelectObject(state.buf_dc, old_font);
}

unsafe fn paint_overlay(hwnd: HWND, state: &OverlayState) {
    let mut ps = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);

    BitBlt(state.buf_dc, 0, 0, w, h, state.dim_dc, 0, 0, SRCCOPY);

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
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(state.buf_dc, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let preview = annotation_preview(state);
            draw_annotations(g, &state.annotations, preview.as_ref(), 0, 0, sel);
            GdipResetClip(g);

            let frame_width = if state.phase == Phase::Editing {
                1.5
            } else {
                2.0
            };
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(argb(255, 0, 120, 212), frame_width, UnitPixel, &mut pen) == 0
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
                if GdipCreatePen1(argb(255, 120, 120, 120), 1.0, UnitPixel, &mut handle_pen) == 0
                    && !handle_pen.is_null()
                {
                    for idx in 0..4 {
                        let hr = handle_rect(sel, idx);
                        fill_rect_gp(g, &hr, argb(255, 255, 255, 255));
                        GdipDrawRectangleI(g, handle_pen, hr.left, hr.top, hr.right - hr.left, hr.bottom - hr.top);
                    }
                    GdipDeletePen(handle_pen);
                }
            }
            if state.phase == Phase::Editing {
                draw_toolbar_background(g, state);
            }
            GdipDeleteGraphics(g);
        }
    }

    if state.phase == Phase::Editing {
        draw_toolbar_text(state);
    }

    BitBlt(hdc, 0, 0, w, h, state.buf_dc, 0, 0, SRCCOPY);
    EndPaint(hwnd, &ps);
}

unsafe fn update_cursor(hwnd: HWND, state: &OverlayState) {
    let mut pt: POINT = std::mem::zeroed();
    if GetCursorPos(&mut pt) == 0 {
        return;
    }
    ScreenToClient(hwnd, &mut pt);
    let cursor = match hit_test(state, pt) {
        HitTarget::Bar(_) => IDC_HAND,
        HitTarget::Corner(0) | HitTarget::Corner(2) => IDC_SIZENWSE,
        HitTarget::Corner(_) => IDC_SIZENESW,
        HitTarget::Inside if state.tool == Tool::None => IDC_SIZEALL,
        _ => IDC_CROSS,
    };
    SetCursor(LoadCursorW(null_mut(), cursor));
}

unsafe fn finish_confirm(hwnd: HWND, state: &mut OverlayState, prompt: Option<String>) {
    if state.phase != Phase::Editing {
        return;
    }
    state.confirmed_rect = Some(state.sel_rect);
    state.confirmed_prompt = prompt;
    state.done = true;
    DestroyWindow(hwnd);
}

unsafe fn cancel_overlay(hwnd: HWND, state: &mut OverlayState) {
    if GetCapture() == hwnd {
        ReleaseCapture();
    }
    state.confirmed_rect = None;
    state.confirmed_prompt = None;
    state.done = true;
    DestroyWindow(hwnd);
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
        BarAction::Undo => {
            if state.annotations.pop().is_some() {
                state.hover_action = None;
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        BarAction::Prompt(idx) => {
            let prompt = state.prompts.get(idx).map(|item| item.prompt.clone());
            finish_confirm(hwnd, state, prompt);
        }
        BarAction::Cancel => cancel_overlay(hwnd, state),
        BarAction::Confirm => finish_confirm(hwnd, state, None),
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
                    let hover = match hit_test(state, pt) {
                        HitTarget::Bar(action) => Some(action),
                        _ => None,
                    };
                    if state.hover_action != hover {
                        state.hover_action = hover;
                        InvalidateRect(hwnd, null_mut(), 0);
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
                    let rect = state
                        .drag_start
                        .map(|start| selection_rect(state.vw, state.vh, start, end))
                        .unwrap_or(RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        });
                    if rect.right - rect.left >= 8 && rect.bottom - rect.top >= 8 {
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
                finish_confirm(hwnd, state, None);
            }
            0
        }
        WM_RBUTTONUP => {
            if matches!(state.drag_mode, DragMode::None) {
                cancel_overlay(hwnd, state);
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u32;
            if vk == VK_ESCAPE as u32 {
                cancel_overlay(hwnd, state);
                return 0;
            }
            if vk == VK_RETURN as u32 {
                if state.phase == Phase::Editing {
                    finish_confirm(hwnd, state, None);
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
) -> Option<CapturedScreenshot> {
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
        let desk_bmp = CreateCompatibleBitmap(screen_dc, vw, vh);
        if desk_bmp.is_null() {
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
        let desk = DeskSnapshot {
            dc: desk_dc,
            bmp: desk_bmp,
            old: old_desk,
        };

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
        let buf_bmp = CreateCompatibleBitmap(desk.dc, vw, vh);
        if buf_bmp.is_null() {
            DeleteDC(buf_dc);
            return None;
        }
        let old_buf = SelectObject(buf_dc, buf_bmp);
        let buf = OwnedSurface {
            dc: buf_dc,
            bmp: buf_bmp,
            old: old_buf,
        };

        let font = OverlayFont(create_overlay_font());

        let state_ptr = Box::into_raw(Box::new(OverlayState {
            desk_dc: desk.dc,
            dim_dc: dim.dc,
            buf_dc: buf.dc,
            font: font.0,
            vw,
            vh,
            theme,
            prompts: prompts.to_vec(),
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
        while !(*state_ptr).done {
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

        let state = Box::from_raw(state_ptr);
        let rect = state.confirmed_rect;
        let prompt = state.confirmed_prompt.clone();
        let annotations = state.annotations.clone();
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
                );
                GdipDeleteGraphics(g);
            }
        }

        let stride = cw as usize * 4;
        let pixel_len = stride * ch as usize;
        let pixels = std::slice::from_raw_parts(bits as *const u8, pixel_len);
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

        let tmp_path = std::env::temp_dir().join(format!(
            "toppeek_shot_{}.png",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp_path);
        let mut bitmap: *mut GpBitmap = null_mut();
        let png_bytes = if GdipCreateBitmapFromHBITMAP(section.bmp, null_mut(), &mut bitmap) == 0
            && !bitmap.is_null()
        {
            let path_wide = wide(&tmp_path.to_string_lossy());
            let status = GdipSaveImageToFile(
                bitmap as *mut GpImage,
                path_wide.as_ptr(),
                &PNG_ENCODER_CLSID,
                null(),
            );
            GdipDisposeImage(bitmap as *mut GpImage);
            if status == 0 {
                std::fs::read(&tmp_path).ok()
            } else {
                None
            }
        } else {
            None
        };
        let _ = std::fs::remove_file(&tmp_path);
        let png_bytes = png_bytes?;

        Some(CapturedScreenshot {
            png_bytes,
            dib_bytes,
            width: cw as u32,
            height: ch as u32,
            prompt,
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
