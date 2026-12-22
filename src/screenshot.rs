use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Once;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, GetDC, InvalidateRect, ReleaseDC, SelectObject,
    SetBkMode, SetTextColor, UpdateWindow, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
    DT_CALCRECT, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_SEMIBOLD, HDC,
    HGDIOBJ, OUT_DEFAULT_PRECIS, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromHBITMAP,
    GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush,
    GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDisposeImage, GdipDrawRectangleI,
    GdipFillPath, GdipSaveImageToFile, GdipSetSmoothingMode, GpBitmap, GpBrush, GpGraphics, GpImage,
    GpPath, GpPen, GpSolidFill, SmoothingModeAntiAlias, UnitPixel,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, LoadCursorW, PostQuitMessage, RegisterClassExW,
    SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage, CREATESTRUCTW,
    GWLP_USERDATA, IDC_CROSS, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_SHOW, WM_CLOSE, WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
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

pub struct CapturedScreenshot {
    pub png_bytes: Vec<u8>,
    pub dib_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

struct OverlayState {
    desk_dc: HDC,
    dim_dc: HDC,
    buf_dc: HDC,
    font: *mut c_void,
    vw: i32,
    vh: i32,
    drag_start: Option<POINT>,
    drag_current: POINT,
    confirmed_rect: Option<RECT>,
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

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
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

fn selection_rect(vw: i32, vh: i32, a: POINT, b: POINT) -> RECT {
    let a = clamp_point(vw, vh, a);
    let b = clamp_point(vw, vh, b);
    RECT {
        left: a.x.min(b.x),
        top: a.y.min(b.y),
        right: a.x.max(b.x),
        bottom: a.y.max(b.y),
    }
}

unsafe fn fill_round_rect(g: *mut GpGraphics, rc: &RECT, radius: f32, color: u32) {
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
    let mut brush: *mut GpSolidFill = null_mut();
    if GdipCreateSolidFill(color, &mut brush) == 0 && !brush.is_null() {
        GdipFillPath(g, brush as *mut GpBrush, path);
        GdipDeleteBrush(brush as *mut GpBrush);
    }
    GdipDeletePath(path);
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

unsafe fn paint_overlay(hwnd: HWND, state: &OverlayState) {
    let mut ps = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);

    BitBlt(state.buf_dc, 0, 0, w, h, state.dim_dc, 0, 0, SRCCOPY);

    let selected = state
        .drag_start
        .map(|start| selection_rect(state.vw, state.vh, start, state.drag_current))
        .filter(|r| r.right > r.left && r.bottom > r.top);

    if let Some(sel) = selected {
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

        let mut used_font = false;
        let mut old_font: HGDIOBJ = null_mut();
        let mut text_wide: Vec<u16> = Vec::new();
        let mut cap_rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if !state.font.is_null() {
            old_font = SelectObject(state.buf_dc, state.font);
            used_font = true;
            SetBkMode(state.buf_dc, TRANSPARENT as i32);
            text_wide = wide(&format!("{} × {}", sel.right - sel.left, sel.bottom - sel.top));
            let mut measure = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            DrawTextW(
                state.buf_dc,
                text_wide.as_ptr(),
                -1,
                &mut measure,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            let text_w = (measure.right - measure.left).max(0);
            let text_h = (measure.bottom - measure.top).max(0);
            let cap_w = text_w + 16;
            let cap_h = text_h.max(16) + 8;
            let mut cap_left = sel.left;
            let mut cap_top = sel.top - cap_h - 6;
            if cap_top < 0 {
                cap_left = sel.left + 6;
                cap_top = sel.top + 6;
            }
            cap_left = cap_left.clamp(0, (w - cap_w).max(0));
            cap_top = cap_top.clamp(0, (h - cap_h).max(0));
            cap_rect = RECT {
                left: cap_left,
                top: cap_top,
                right: cap_left + cap_w,
                bottom: cap_top + cap_h,
            };
        }

        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(state.buf_dc, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(argb(255, 0, 120, 212), 2.0, UnitPixel, &mut pen) == 0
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
            if cap_rect.right > cap_rect.left && cap_rect.bottom > cap_rect.top {
                let radius = (cap_rect.bottom - cap_rect.top) as f32 / 2.0;
                fill_round_rect(g, &cap_rect, radius, argb(204, 24, 26, 31));
            }
            GdipDeleteGraphics(g);
        }

        if used_font {
            SetBkMode(state.buf_dc, TRANSPARENT as i32);
            SetTextColor(state.buf_dc, 0x00FF_FFFF);
            let mut text_rect = cap_rect;
            DrawTextW(
                state.buf_dc,
                text_wide.as_ptr(),
                -1,
                &mut text_rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(state.buf_dc, old_font);
        }
    }

    BitBlt(hdc, 0, 0, w, h, state.buf_dc, 0, 0, SRCCOPY);
    EndPaint(hwnd, &ps);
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
        WM_LBUTTONDOWN => {
            let pt = clamp_point(state.vw, state.vh, point_from_lparam(lparam));
            state.drag_start = Some(pt);
            state.drag_current = pt;
            SetCapture(hwnd);
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_MOUSEMOVE => {
            if state.drag_start.is_some() {
                let next = clamp_point(state.vw, state.vh, point_from_lparam(lparam));
                if next.x == state.drag_current.x && next.y == state.drag_current.y {
                    return 0;
                }
                state.drag_current = next;
                InvalidateRect(hwnd, null_mut(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(start) = state.drag_start {
                let end = clamp_point(state.vw, state.vh, point_from_lparam(lparam));
                let rect = selection_rect(state.vw, state.vh, start, end);
                ReleaseCapture();
                if rect.right - rect.left >= 8 && rect.bottom - rect.top >= 8 {
                    state.confirmed_rect = Some(rect);
                    state.done = true;
                    DestroyWindow(hwnd);
                } else {
                    state.drag_start = None;
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
            0
        }
        WM_RBUTTONUP => {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            state.confirmed_rect = None;
            state.done = true;
            DestroyWindow(hwnd);
            0
        }
        WM_KEYDOWN => {
            if wparam as u32 == VK_ESCAPE as u32 {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                state.confirmed_rect = None;
                state.done = true;
                DestroyWindow(hwnd);
            }
            0
        }
        WM_CLOSE => {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            state.confirmed_rect = None;
            state.done = true;
            DestroyWindow(hwnd);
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
        wc.lpfnWndProc = Some(overlay_wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_CROSS);
        wc.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&wc);
    });
}

pub fn capture_region_interactive() -> Option<CapturedScreenshot> {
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
            drag_start: None,
            drag_current: POINT { x: 0, y: 0 },
            confirmed_rect: None,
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
