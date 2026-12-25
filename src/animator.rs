use crate::config::AnimStyle;
use crate::monitor::{ease_out_cubic, PanelGeometry};
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_NCRENDERING_POLICY,
    DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC,
    DeleteObject, EndPaint, GetDC, InvalidateRect, ReleaseDC, SelectObject, SetBrushOrgEx,
    SetStretchBltMode, StretchBlt, UpdateWindow, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC, HGDIOBJ,
    PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    RegisterClassExW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    UpdateLayeredWindow, CREATESTRUCTW, GWL_EXSTYLE, GWLP_USERDATA, HTTRANSPARENT, HWND_TOPMOST,
    LWA_ALPHA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WM_CREATE, WM_ERASEBKGND, WM_NCHITTEST, WM_PAINT,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const OPAQUE_PROGRESS: f32 = 0.8;

pub struct SiteSnapshot {
    bmp: HBITMAP,
    pub w: i32,
    pub h: i32,
}

impl SiteSnapshot {
    pub fn from_raw(bmp: HBITMAP, w: i32, h: i32) -> Self {
        Self { bmp, w, h }
    }
}

impl Drop for SiteSnapshot {
    fn drop(&mut self) {
        if !self.bmp.is_null() {
            unsafe {
                DeleteObject(self.bmp);
            }
            self.bmp = null_mut();
        }
    }
}

pub fn capture_screen_rect(x: i32, y: i32, w: i32, h: i32) -> Option<SiteSnapshot> {
    if w <= 32 || h <= 32 {
        return None;
    }
    unsafe {
        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        if bmp.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }
        let old = SelectObject(mem_dc, bmp);
        let ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, x, y, SRCCOPY) != 0;
        SelectObject(mem_dc, old);
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);

        if !ok {
            DeleteObject(bmp);
            return None;
        }
        Some(SiteSnapshot { bmp, w, h })
    }
}

pub fn wake_threshold(style: AnimStyle) -> f32 {
    match style {
        AnimStyle::Pop | AnimStyle::Slide => 0.9,
        AnimStyle::Reveal => 0.85,
    }
}

pub fn slide_distance(style: AnimStyle, dpi: u32) -> i32 {
    let dip = if style == AnimStyle::Slide {
        24.0
    } else {
        20.0
    };
    (dip * dpi as f64 / 96.0).round() as i32
}

pub fn animation_progress(from: f32, to: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let eased = if to > from {
        ease_out_cubic(t)
    } else {
        t * t * (3.0 - 2.0 * t)
    };
    from + (to - from) * eased
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationFrame {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub alpha: u8,
}

pub fn animation_frame(
    style: AnimStyle,
    geom: &PanelGeometry,
    mon_top: i32,
    progress: f32,
) -> AnimationFrame {
    // Position and opacity share one openness value in both directions.
    let p = progress.clamp(0.0, 1.0);
    let mut frame = AnimationFrame {
        x: geom.vis_x,
        y: mon_top,
        width: geom.vis_w,
        height: geom.vis_h,
        alpha: (255.0 * (p / OPAQUE_PROGRESS).min(1.0)).round() as u8,
    };
    match style {
        AnimStyle::Pop | AnimStyle::Slide => {
            frame.y -= (slide_distance(style, geom.dpi) as f32 * (1.0 - p)).round() as i32;
        }
        AnimStyle::Reveal => {
            frame.height = (geom.vis_h as f32 * p)
                .round()
                .max(geom.tab_bar_h.max(1) as f32) as i32;
        }
    }
    frame
}

struct ProxyPaintState {
    frame_dc: HDC,
    frame_bmp: HBITMAP,
    old_bmp: HGDIOBJ,
    width: i32,
    height: i32,
}

impl ProxyPaintState {
    fn clear_buffer(&mut self) {
        unsafe {
            if !self.frame_dc.is_null() {
                SelectObject(self.frame_dc, self.old_bmp);
                DeleteObject(self.frame_bmp);
                DeleteDC(self.frame_dc);
            }
        }
        self.frame_dc = null_mut();
        self.frame_bmp = null_mut();
        self.old_bmp = null_mut();
        self.width = 0;
        self.height = 0;
    }

    fn prepare_frame(
        &mut self,
        snap: &SiteSnapshot,
        tab: Option<&SiteSnapshot>,
        geom: &PanelGeometry,
    ) -> bool {
        if snap.bmp.is_null() || geom.vis_w <= 0 || geom.vis_h <= 0 {
            return false;
        }
        unsafe {
            if self.width != geom.vis_w || self.height != geom.vis_h {
                let screen_dc = GetDC(null_mut());
                if screen_dc.is_null() {
                    return false;
                }
                let dc = CreateCompatibleDC(screen_dc);
                let bmp = CreateCompatibleBitmap(screen_dc, geom.vis_w, geom.vis_h);
                ReleaseDC(null_mut(), screen_dc);
                if dc.is_null() || bmp.is_null() {
                    DeleteObject(bmp);
                    DeleteDC(dc);
                    return false;
                }
                let old_bmp = SelectObject(dc, bmp);
                if old_bmp.is_null() {
                    DeleteObject(bmp);
                    DeleteDC(dc);
                    return false;
                }
                self.clear_buffer();
                self.old_bmp = old_bmp;
                self.frame_dc = dc;
                self.frame_bmp = bmp;
                self.width = geom.vis_w;
                self.height = geom.vis_h;
            }

            let src_dc = CreateCompatibleDC(self.frame_dc);
            if src_dc.is_null() {
                return false;
            }
            let old_src = SelectObject(src_dc, snap.bmp);
            if old_src.is_null() {
                DeleteDC(src_dc);
                return false;
            }
            let mut ok = if snap.w == self.width && snap.h == self.height {
                BitBlt(
                    self.frame_dc,
                    0,
                    0,
                    self.width,
                    self.height,
                    src_dc,
                    0,
                    0,
                    SRCCOPY,
                ) != 0
            } else {
                // A cached snapshot can differ by a few pixels after layout rounding.
                // Resample it once, before any animation frames are presented.
                SetStretchBltMode(self.frame_dc, HALFTONE);
                SetBrushOrgEx(self.frame_dc, 0, 0, null_mut());
                StretchBlt(
                    self.frame_dc,
                    0,
                    0,
                    self.width,
                    self.height,
                    src_dc,
                    0,
                    0,
                    snap.w,
                    snap.h,
                    SRCCOPY,
                ) != 0
            };
            if let Some(tab) = tab {
                ok &= !SelectObject(src_dc, tab.bmp).is_null()
                    && BitBlt(
                        self.frame_dc,
                        0,
                        0,
                        self.width.min(tab.w),
                        self.height.min(tab.h),
                        src_dc,
                        0,
                        0,
                        SRCCOPY,
                    ) != 0;
            }
            SelectObject(src_dc, old_src);
            DeleteDC(src_dc);
            ok
        }
    }

    fn prepare_rect_frame(&mut self, snap: &SiteSnapshot, w: i32, h: i32) -> bool {
        if snap.bmp.is_null() || w <= 0 || h <= 0 {
            return false;
        }
        unsafe {
            if self.width != w || self.height != h {
                let screen_dc = GetDC(null_mut());
                if screen_dc.is_null() {
                    return false;
                }
                let dc = CreateCompatibleDC(screen_dc);
                let bmp = CreateCompatibleBitmap(screen_dc, w, h);
                ReleaseDC(null_mut(), screen_dc);
                if dc.is_null() || bmp.is_null() {
                    DeleteObject(bmp);
                    DeleteDC(dc);
                    return false;
                }
                let old_bmp = SelectObject(dc, bmp);
                if old_bmp.is_null() {
                    DeleteObject(bmp);
                    DeleteDC(dc);
                    return false;
                }
                self.clear_buffer();
                self.old_bmp = old_bmp;
                self.frame_dc = dc;
                self.frame_bmp = bmp;
                self.width = w;
                self.height = h;
            }

            let src_dc = CreateCompatibleDC(self.frame_dc);
            if src_dc.is_null() {
                return false;
            }
            let old_src = SelectObject(src_dc, snap.bmp);
            if old_src.is_null() {
                DeleteDC(src_dc);
                return false;
            }
            let ok = if snap.w == w && snap.h == h {
                BitBlt(self.frame_dc, 0, 0, w, h, src_dc, 0, 0, SRCCOPY) != 0
            } else {
                SetStretchBltMode(self.frame_dc, HALFTONE);
                SetBrushOrgEx(self.frame_dc, 0, 0, null_mut());
                StretchBlt(
                    self.frame_dc,
                    0,
                    0,
                    w,
                    h,
                    src_dc,
                    0,
                    0,
                    snap.w,
                    snap.h,
                    SRCCOPY,
                ) != 0
            };
            SelectObject(src_dc, old_src);
            DeleteDC(src_dc);
            ok
        }
    }
}

impl Drop for ProxyPaintState {
    fn drop(&mut self) {
        self.clear_buffer();
    }
}

pub struct AnimProxy {
    hwnd: HWND,
    state_ptr: *mut ProxyPaintState,
    active: bool,
    last_frame: Option<AnimationFrame>,
    needs_paint: bool,
    width_mode: bool,
    width_snap_bmp: HBITMAP,
    width_snap_w: i32,
    width_snap_h: i32,
    dib_dc: HDC,
    dib_bmp: HBITMAP,
    dib_old_bmp: HGDIOBJ,
    dib_bits: *mut u32,
    dib_w: i32,
    dib_h: i32,
    canvas_x: i32,
}

impl AnimProxy {
    pub fn create() -> Option<Self> {
        unsafe {
            let hinst = GetModuleHandleW(null_mut());
            let class_name = to_wide("TopHoverPanelAnimProxy");

            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(proxy_wnd_proc);
            wc.hInstance = hinst;
            wc.lpszClassName = class_name.as_ptr();
            RegisterClassExW(&wc);

            let state = Box::new(ProxyPaintState {
                frame_dc: null_mut(),
                frame_bmp: null_mut(),
                old_bmp: null_mut(),
                width: 0,
                height: 0,
            });
            let state_ptr = Box::into_raw(state);

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED,
                class_name.as_ptr(),
                to_wide("TopHoverPanelProxy").as_ptr(),
                WS_POPUP,
                0,
                -2000,
                100,
                100,
                null_mut(),
                null_mut(),
                hinst,
                state_ptr as *mut _,
            );
            if hwnd.is_null() {
                drop(Box::from_raw(state_ptr));
                return None;
            }

            let disable_trans: u32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                &disable_trans as *const u32 as *const _,
                std::mem::size_of::<u32>() as u32,
            );
            let ncrp = DWMNCRP_DISABLED;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY as u32,
                &ncrp as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let corner_pref = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &corner_pref as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let no_border: u32 = 0xFFFF_FFFE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                &no_border as *const u32 as *const _,
                std::mem::size_of::<u32>() as u32,
            );

            Some(Self {
                hwnd,
                state_ptr,
                active: false,
                last_frame: None,
                needs_paint: false,
                width_mode: false,
                width_snap_bmp: null_mut(),
                width_snap_w: 0,
                width_snap_h: 0,
                dib_dc: null_mut(),
                dib_bmp: null_mut(),
                dib_old_bmp: null_mut(),
                dib_bits: null_mut(),
                dib_w: 0,
                dib_h: 0,
                canvas_x: 0,
            })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn bring_to_top(&self) {
        if self.hwnd.is_null() {
            return;
        }
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }

    pub fn begin(&mut self, snap: &SiteSnapshot, geom: &PanelGeometry) -> bool {
        if !unsafe { (*self.state_ptr).prepare_frame(snap, None, geom) } {
            self.stop();
            return false;
        }
        self.active = true;
        self.needs_paint = true;
        true
    }

    pub fn begin_switch(
        &mut self,
        body_snap: &SiteSnapshot,
        tab_override: Option<SiteSnapshot>,
        geom: &PanelGeometry,
        mon_top: i32,
    ) -> bool {
        if !unsafe { (*self.state_ptr).prepare_frame(body_snap, tab_override.as_ref(), geom) } {
            self.stop();
            return false;
        }
        self.active = true;
        self.needs_paint = true;
        self.render_frame(AnimStyle::Slide, geom, mon_top, 1.0);
        true
    }

    pub fn begin_rect_overlay(
        &mut self,
        snap: &SiteSnapshot,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    ) -> bool {
        if !unsafe { (*self.state_ptr).prepare_rect_frame(snap, w, h) } {
            self.stop();
            return false;
        }
        self.active = true;
        self.needs_paint = false;
        unsafe {
            SetLayeredWindowAttributes(self.hwnd, 0, 255, LWA_ALPHA);
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            );
            InvalidateRect(self.hwnd, null_mut(), 0);
            UpdateWindow(self.hwnd);
        }
        self.last_frame = Some(AnimationFrame {
            x,
            y,
            width: w,
            height: h,
            alpha: 255,
        });
        true
    }

    pub fn set_overlay_alpha(&mut self, alpha: u8) {
        if !self.active {
            return;
        }
        let Some(frame) = self.last_frame.as_mut() else {
            return;
        };
        if frame.alpha == alpha {
            return;
        }
        unsafe {
            SetLayeredWindowAttributes(self.hwnd, 0, alpha, LWA_ALPHA);
        }
        frame.alpha = alpha;
    }

    pub fn render_frame(
        &mut self,
        style: AnimStyle,
        geom: &PanelGeometry,
        mon_top: i32,
        progress: f32,
    ) {
        if !self.active {
            return;
        }

        let frame = animation_frame(style, geom, mon_top, progress);
        let previous = self.last_frame;
        let moved = previous.is_none_or(|p| (p.x, p.y) != (frame.x, frame.y));
        let resized = previous.is_none_or(|p| (p.width, p.height) != (frame.width, frame.height));
        let alpha_changed = previous.is_none_or(|p| p.alpha != frame.alpha);

        unsafe {
            if alpha_changed {
                SetLayeredWindowAttributes(self.hwnd, 0, frame.alpha, LWA_ALPHA);
            }
            if moved || resized {
                let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                if previous.is_none() {
                    flags |= SWP_SHOWWINDOW;
                } else {
                    flags |= SWP_NOZORDER;
                }
                if !moved {
                    flags |= SWP_NOMOVE;
                }
                if !resized {
                    flags |= SWP_NOSIZE;
                }
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    frame.x,
                    frame.y,
                    frame.width,
                    frame.height,
                    flags,
                );
            }
            if self.needs_paint || resized {
                InvalidateRect(self.hwnd, null_mut(), 0);
                UpdateWindow(self.hwnd);
                self.needs_paint = false;
            }
        }
        self.last_frame = Some(frame);
    }

    fn reset_layered_mode(&mut self) {
        // Windows 不允许对同一 WS_EX_LAYERED 窗口混用 SetLayeredWindowAttributes 与 UpdateLayeredWindow；
        // 切换模式前翻转一次 WS_EX_LAYERED 复位内部状态。
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex | (WS_EX_LAYERED as isize));
        }
    }

    fn clear_width_buffers(&mut self) {
        unsafe {
            if !self.dib_dc.is_null() {
                if !self.dib_old_bmp.is_null() {
                    SelectObject(self.dib_dc, self.dib_old_bmp);
                    self.dib_old_bmp = null_mut();
                }
                DeleteDC(self.dib_dc);
                self.dib_dc = null_mut();
            }
            if !self.dib_bmp.is_null() {
                DeleteObject(self.dib_bmp);
                self.dib_bmp = null_mut();
            }
            self.dib_bits = null_mut();
            self.dib_w = 0;
            self.dib_h = 0;
            if !self.width_snap_bmp.is_null() {
                DeleteObject(self.width_snap_bmp);
                self.width_snap_bmp = null_mut();
            }
            self.width_snap_w = 0;
            self.width_snap_h = 0;
        }
    }

    fn ensure_width_dib(&mut self, w: i32, h: i32) -> bool {
        if w <= 0 || h <= 0 {
            return false;
        }
        if self.dib_w == w && self.dib_h == h && !self.dib_dc.is_null() && !self.dib_bits.is_null()
        {
            return true;
        }
        unsafe {
            if !self.dib_dc.is_null() {
                if !self.dib_old_bmp.is_null() {
                    SelectObject(self.dib_dc, self.dib_old_bmp);
                    self.dib_old_bmp = null_mut();
                }
                DeleteDC(self.dib_dc);
                self.dib_dc = null_mut();
            }
            if !self.dib_bmp.is_null() {
                DeleteObject(self.dib_bmp);
                self.dib_bmp = null_mut();
            }
            self.dib_bits = null_mut();
            self.dib_w = 0;
            self.dib_h = 0;

            let screen_dc = GetDC(null_mut());
            if screen_dc.is_null() {
                return false;
            }
            let dc = CreateCompatibleDC(screen_dc);
            if dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
                return false;
            }
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h; // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut std::ffi::c_void = null_mut();
            let bmp = CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            ReleaseDC(null_mut(), screen_dc);
            if bmp.is_null() || bits.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp);
                }
                DeleteDC(dc);
                return false;
            }
            let old = SelectObject(dc, bmp);
            if old.is_null() {
                DeleteObject(bmp);
                DeleteDC(dc);
                return false;
            }
            self.dib_dc = dc;
            self.dib_bmp = bmp;
            self.dib_old_bmp = old;
            self.dib_bits = bits as *mut u32;
            self.dib_w = w;
            self.dib_h = h;
            true
        }
    }

    /// 一次性将缓存快照与主题底色合成到 `[canvas_x, canvas_x + canvas_w]` 包络画布，
    /// 后续动画帧仅做零分配裁剪提交或纯 GPU Alpha 更新。
    pub fn rebuild_width_canvas(
        &mut self,
        canvas_x: i32,
        canvas_w: i32,
        h: i32,
        snap_screen_x: i32,
        bg_bgr: u32,
    ) -> bool {
        if self.width_snap_bmp.is_null() || canvas_w <= 0 || h <= 0 {
            return false;
        }
        if !self.ensure_width_dib(canvas_w, h) {
            return false;
        }
        let r = bg_bgr & 0xFF;
        let g = (bg_bgr >> 8) & 0xFF;
        let b = (bg_bgr >> 16) & 0xFF;
        let bg_px: u32 = 0xFF00_0000 | (r << 16) | (g << 8) | b;
        let total = (canvas_w as usize) * (h as usize);
        unsafe {
            let pixels = std::slice::from_raw_parts_mut(self.dib_bits, total);
            pixels.fill(bg_px);

            let dst_x = snap_screen_x - canvas_x;
            let clip_left = dst_x.max(0);
            let clip_right = (dst_x + self.width_snap_w).min(canvas_w);
            let copy_w = clip_right - clip_left;
            let copy_h = self.width_snap_h.min(h);
            if copy_w > 0 && copy_h > 0 {
                let src_x = clip_left - dst_x;
                let src_dc = CreateCompatibleDC(self.dib_dc);
                if !src_dc.is_null() {
                    let old_src = SelectObject(src_dc, self.width_snap_bmp);
                    if !old_src.is_null() {
                        BitBlt(
                            self.dib_dc,
                            clip_left,
                            0,
                            copy_w,
                            copy_h,
                            src_dc,
                            src_x,
                            0,
                            SRCCOPY,
                        );
                        SelectObject(src_dc, old_src);
                    }
                    DeleteDC(src_dc);
                }
                // 确保贴入区域 alpha=255（预乘要求，GDI BitBlt 从屏幕 DDB 会留下 alpha=0）。
                for row in 0..(copy_h as usize) {
                    let base = row * (canvas_w as usize) + (clip_left as usize);
                    for col in 0..(copy_w as usize) {
                        *pixels.get_unchecked_mut(base + col) |= 0xFF00_0000;
                    }
                }
            }
        }
        self.canvas_x = canvas_x;
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn begin_width_overlay(
        &mut self,
        snap: &SiteSnapshot,
        canvas_x: i32,
        canvas_w: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        snap_screen_x: i32,
        bg_bgr: u32,
    ) -> bool {
        if snap.bmp.is_null() || snap.w <= 0 || snap.h <= 0 || canvas_w <= 0 || w <= 0 || h <= 0 {
            return false;
        }
        self.clear_width_buffers();
        let cloned = unsafe {
            let screen_dc = GetDC(null_mut());
            if screen_dc.is_null() {
                return false;
            }
            let src_dc = CreateCompatibleDC(screen_dc);
            let dst_dc = CreateCompatibleDC(screen_dc);
            let bmp = CreateCompatibleBitmap(screen_dc, snap.w, snap.h);
            ReleaseDC(null_mut(), screen_dc);
            if src_dc.is_null() || dst_dc.is_null() || bmp.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp);
                }
                if !dst_dc.is_null() {
                    DeleteDC(dst_dc);
                }
                if !src_dc.is_null() {
                    DeleteDC(src_dc);
                }
                return false;
            }
            let old_src = SelectObject(src_dc, snap.bmp);
            let old_dst = SelectObject(dst_dc, bmp);
            let ok = BitBlt(dst_dc, 0, 0, snap.w, snap.h, src_dc, 0, 0, SRCCOPY) != 0;
            SelectObject(src_dc, old_src);
            SelectObject(dst_dc, old_dst);
            DeleteDC(src_dc);
            DeleteDC(dst_dc);
            if !ok {
                DeleteObject(bmp);
                return false;
            }
            bmp
        };

        if !self.width_mode {
            self.reset_layered_mode();
            self.width_mode = true;
        }
        self.width_snap_bmp = cloned;
        self.width_snap_w = snap.w;
        self.width_snap_h = snap.h;
        if !self.rebuild_width_canvas(canvas_x, canvas_w, h, snap_screen_x, bg_bgr) {
            self.clear_width_buffers();
            self.width_mode = false;
            return false;
        }
        self.active = true;
        self.needs_paint = false;
        self.last_frame = None;
        self.update_width_overlay(x, y, w, h, 255, true);
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            );
        }
        true
    }

    pub fn update_width_overlay(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        alpha: u8,
        size_changed: bool,
    ) {
        if !self.active || !self.width_mode || self.dib_dc.is_null() || w <= 0 || h <= 0 {
            return;
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            if !size_changed {
                UpdateLayeredWindow(
                    self.hwnd,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                return;
            }
            let src_x = (x - self.canvas_x).clamp(0, (self.dib_w - w).max(0));
            let pt_dst = POINT { x, y };
            let pt_src = POINT { x: src_x, y: 0 };
            let size = SIZE { cx: w, cy: h };
            UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &pt_dst,
                &size,
                self.dib_dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    pub fn stop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        if self.width_mode {
            self.width_mode = false;
            self.clear_width_buffers();
            self.reset_layered_mode();
        }
        self.active = false;
        self.last_frame = None;
        self.needs_paint = false;
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    fn geometry(dpi: u32) -> PanelGeometry {
        PanelGeometry {
            vis_x: 600,
            vis_y: 0,
            vis_w: 800,
            vis_h: 720,
            tab_bar_h: 40,
            web_h: 680,
            titlebar_crop_px: 36,
            dpi,
            width_pct: 50,
        }
    }

    #[test]
    fn slide_frames_keep_fixed_size_and_scale_distance_with_dpi() {
        for dpi in [96, 144, 192] {
            let geom = geometry(dpi);
            for style in [AnimStyle::Pop, AnimStyle::Slide] {
                let hidden = animation_frame(style, &geom, 0, 0.0);
                assert_eq!(hidden.y, -slide_distance(style, dpi));
                assert_eq!(hidden.alpha, 0);
                for step in 0..=100 {
                    let frame = animation_frame(style, &geom, 0, step as f32 / 100.0);
                    assert_eq!((frame.x, frame.width, frame.height), (600, 800, 720));
                }
                let shown = animation_frame(style, &geom, 0, 1.0);
                assert_eq!((shown.y, shown.alpha), (0, 255));
            }
        }
    }

    #[test]
    fn reversing_animation_preserves_position_opacity_and_reveal_height() {
        let geom = geometry(144);
        for style in [AnimStyle::Pop, AnimStyle::Slide, AnimStyle::Reveal] {
            for step in 0..=100 {
                let p = animation_progress(0.0, 1.0, step as f32 / 100.0);
                let before = animation_frame(style, &geom, 0, p);
                let reversed = animation_progress(p, 0.0, 0.0);
                assert_eq!(before, animation_frame(style, &geom, 0, reversed));
                let closing = animation_progress(reversed, 0.0, 0.4);
                let reopened = animation_progress(closing, 1.0, 0.0);
                assert_eq!(
                    animation_frame(style, &geom, 0, closing),
                    animation_frame(style, &geom, 0, reopened)
                );
            }
            let wake_frame = animation_frame(style, &geom, 0, wake_threshold(style));
            assert_eq!(wake_frame.alpha, 255);
        }
        assert_eq!(animation_progress(0.4, 1.0, 1.0), 1.0);
        assert_eq!(animation_progress(0.4, 0.0, 1.0), 0.0);
        let half_closed = animation_progress(1.0, 0.0, 0.5);
        assert!(animation_frame(AnimStyle::Pop, &geom, 0, half_closed).alpha > 80);
    }
}

impl Drop for AnimProxy {
    fn drop(&mut self) {
        self.stop();
        self.clear_width_buffers();
        unsafe {
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
                self.hwnd = null_mut();
            }
            if !self.state_ptr.is_null() {
                drop(Box::from_raw(self.state_ptr));
                self.state_ptr = null_mut();
            }
        }
    }
}

unsafe extern "system" fn proxy_wnd_proc(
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

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ProxyPaintState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &*state_ptr;

    match msg {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);

            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);

            if !state.frame_dc.is_null() {
                BitBlt(
                    hdc,
                    0,
                    0,
                    w.min(state.width),
                    h.min(state.height),
                    state.frame_dc,
                    0,
                    0,
                    SRCCOPY,
                );
            }
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
