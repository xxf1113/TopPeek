use crate::config::{AnimStyle, Theme};
use crate::monitor::{ease_out_cubic, ease_out_expo, PanelGeometry};
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWCP_DONOTROUND, DWMWA_BORDER_COLOR,
    DWMWA_NCRENDERING_POLICY, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, EndPaint, FillRect, GetDC, InvalidateRect, ReleaseDC, SelectObject,
    SetBrushOrgEx, SetStretchBltMode, StretchBlt, UpdateWindow, HALFTONE, HBITMAP, PAINTSTRUCT,
    SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    RegisterClassExW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    CREATESTRUCTW, GWLP_USERDATA, HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE,
    SWP_NOOWNERZORDER, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WM_CREATE, WM_ERASEBKGND,
    WM_NCHITTEST, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const COL_BG_LIGHT: u32 = 243 | (245 << 8) | (248 << 16);
const COL_BG_DARK: u32 = 24 | (26 << 8) | (31 << 16);

fn theme_bg_color(theme: Theme) -> u32 {
    match theme {
        Theme::Light => COL_BG_LIGHT,
        Theme::Dark => COL_BG_DARK,
    }
}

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
        AnimStyle::Pop => 0.50,
        AnimStyle::Slide => 0.68,
        AnimStyle::Reveal => 0.75,
    }
}

struct ProxyPaintState {
    snap_bmp: HBITMAP,
    snap_w: i32,
    snap_h: i32,
    tab_bmp: HBITMAP,
    tab_w: i32,
    tab_h: i32,
    style: AnimStyle,
    bg_col: u32,
}

pub struct AnimProxy {
    hwnd: HWND,
    state_ptr: *mut ProxyPaintState,
    tab_override: Option<SiteSnapshot>,
    active: bool,
    shown_once: bool,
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
                snap_bmp: null_mut(),
                snap_w: 0,
                snap_h: 0,
                tab_bmp: null_mut(),
                tab_w: 0,
                tab_h: 0,
                style: AnimStyle::Pop,
                bg_col: COL_BG_LIGHT,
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
                tab_override: None,
                active: false,
                shown_once: false,
            })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if !self.state_ptr.is_null() {
            unsafe {
                (*self.state_ptr).bg_col = theme_bg_color(theme);
            }
        }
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

    pub fn begin(&mut self, snap: &SiteSnapshot) -> bool {
        unsafe {
            let state = &mut *self.state_ptr;
            state.snap_bmp = snap.bmp;
            state.snap_w = snap.w;
            state.snap_h = snap.h;
            state.tab_bmp = null_mut();
            state.tab_w = 0;
            state.tab_h = 0;
        }
        self.tab_override = None;
        self.active = true;
        self.shown_once = false;
        true
    }

    pub fn begin_switch(
        &mut self,
        body_snap: &SiteSnapshot,
        tab_override: Option<SiteSnapshot>,
        geom: &PanelGeometry,
        mon_top: i32,
    ) {
        self.tab_override = tab_override;
        unsafe {
            let state = &mut *self.state_ptr;
            state.snap_bmp = body_snap.bmp;
            state.snap_w = body_snap.w;
            state.snap_h = body_snap.h;
            state.style = AnimStyle::Slide;
            if let Some(tb) = &self.tab_override {
                state.tab_bmp = tb.bmp;
                state.tab_w = tb.w;
                state.tab_h = tb.h;
            } else {
                state.tab_bmp = null_mut();
                state.tab_w = 0;
                state.tab_h = 0;
            }
            self.active = true;
            SetLayeredWindowAttributes(self.hwnd, 0, 255, LWA_ALPHA);
            let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            if !self.shown_once {
                flags |= SWP_SHOWWINDOW;
                self.shown_once = true;
            }
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                geom.vis_x,
                mon_top,
                geom.vis_w,
                geom.vis_h,
                flags,
            );
            InvalidateRect(self.hwnd, null_mut(), 0);
            UpdateWindow(self.hwnd);
        }
    }

    pub fn render_frame(
        &mut self,
        style: AnimStyle,
        geom: &PanelGeometry,
        mon_top: i32,
        progress: f32,
        hiding: bool,
    ) {
        if !self.active {
            return;
        }

        unsafe {
            (*self.state_ptr).style = style;
        }

        let p = progress.clamp(0.0, 1.0);
        let (e_pos, e_alpha) = if !hiding {
            (
                ease_out_expo(p),
                ease_out_cubic((p / 0.45).min(1.0)),
            )
        } else {
            let hide_t = 1.0 - p;
            (
                1.0 - ease_out_cubic(hide_t),
                1.0 - ease_out_cubic((hide_t / 0.80).min(1.0)),
            )
        };
        let alpha = (255.0 * e_alpha).round().clamp(0.0, 255.0) as u8;

        let (cur_x, cur_y, cur_w, cur_h) = match style {
            AnimStyle::Pop => {
                let drop_px = ((28.0 * geom.dpi as f64) / 96.0).round() as i32;
                let scale = 0.955 + 0.045 * e_pos;
                let cur_w = ((geom.vis_w as f32) * scale).round().max(1.0) as i32;
                let cur_h = ((geom.vis_h as f32) * scale).round().max(1.0) as i32;
                let cur_x = geom.vis_x + (geom.vis_w - cur_w) / 2;
                let cur_y = mon_top - ((drop_px as f32) * (1.0 - e_pos)).round() as i32;
                (cur_x, cur_y, cur_w, cur_h)
            }
            AnimStyle::Slide => {
                let drop_px = ((140.0 * geom.dpi as f64) / 96.0).round() as i32;
                let cur_y = mon_top - ((drop_px as f32) * (1.0 - e_pos)).round() as i32;
                (geom.vis_x, cur_y, geom.vis_w, geom.vis_h)
            }
            AnimStyle::Reveal => {
                let min_h = geom.tab_bar_h.max(1) as f32;
                let cur_h = ((geom.vis_h as f32) * e_pos).round().max(min_h) as i32;
                (geom.vis_x, mon_top, geom.vis_w, cur_h)
            }
        };

        unsafe {
            SetLayeredWindowAttributes(self.hwnd, 0, alpha, LWA_ALPHA);

            let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            if !self.shown_once {
                flags |= SWP_SHOWWINDOW;
                self.shown_once = true;
            }
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                cur_x,
                cur_y,
                cur_w,
                cur_h,
                flags,
            );
            InvalidateRect(self.hwnd, null_mut(), 0);
            UpdateWindow(self.hwnd);
        }
    }

    pub fn stop(&mut self) {
        unsafe {
            if !self.state_ptr.is_null() {
                let state = &mut *self.state_ptr;
                state.snap_bmp = null_mut();
                state.snap_w = 0;
                state.snap_h = 0;
                state.tab_bmp = null_mut();
                state.tab_w = 0;
                state.tab_h = 0;
            }
            if !self.hwnd.is_null() {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        self.tab_override = None;
        self.active = false;
        self.shown_once = false;
    }
}

impl Drop for AnimProxy {
    fn drop(&mut self) {
        self.stop();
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

            let mem_dc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old_bmp = SelectObject(mem_dc, bmp);

            let brush = CreateSolidBrush(state.bg_col);
            FillRect(mem_dc, &rc, brush);
            DeleteObject(brush);

            if !state.snap_bmp.is_null() && state.snap_w > 0 && state.snap_h > 0 {
                let src_dc = CreateCompatibleDC(hdc);
                let old_src = SelectObject(src_dc, state.snap_bmp);
                if state.style == AnimStyle::Reveal || (w == state.snap_w && h == state.snap_h) {
                    BitBlt(
                        mem_dc,
                        0,
                        0,
                        w.min(state.snap_w),
                        h.min(state.snap_h),
                        src_dc,
                        0,
                        0,
                        SRCCOPY,
                    );
                } else {
                    SetStretchBltMode(mem_dc, HALFTONE as i32);
                    SetBrushOrgEx(mem_dc, 0, 0, null_mut());
                    StretchBlt(
                        mem_dc,
                        0,
                        0,
                        w,
                        h,
                        src_dc,
                        0,
                        0,
                        state.snap_w,
                        state.snap_h,
                        SRCCOPY,
                    );
                }
                SelectObject(src_dc, old_src);
                DeleteDC(src_dc);
            }

            if !state.tab_bmp.is_null() && state.tab_w > 0 && state.tab_h > 0 {
                let tab_dc = CreateCompatibleDC(hdc);
                let old_tab = SelectObject(tab_dc, state.tab_bmp);
                BitBlt(
                    mem_dc,
                    0,
                    0,
                    w.min(state.tab_w),
                    h.min(state.tab_h),
                    tab_dc,
                    0,
                    0,
                    SRCCOPY,
                );
                SelectObject(tab_dc, old_tab);
                DeleteDC(tab_dc);
            }

            BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
