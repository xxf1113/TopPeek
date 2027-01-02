use crate::config::{format_pct_value, normalize_hot_zone, Theme};
use crate::focus::force_foreground_window;
use crate::monitor::{MonitorInfo, PanelGeometry};
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect, SelectObject, SetBkMode,
    SetTextColor, UpdateWindow, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HFONT,
    PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath,
    GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath,
    GdipDeletePen, GdipDrawLine, GdipDrawPath, GdipFillPath, GdipFillRectangle,
    GdipSetSmoothingMode, GpBrush, GpGraphics, GpPath, GpPen, GpSolidFill,
    SmoothingModeHighQuality, UnitPixel,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, LoadCursorW, PostQuitMessage, RegisterClassExW, SetCursor,
    SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindow, TranslateMessage, CREATESTRUCTW,
    GWLP_USERDATA, HTCLIENT, IDC_ARROW, IDC_HAND, IDC_SIZEALL, IDC_SIZEWE, LWA_ALPHA, MSG, SW_SHOW,
    WM_CAPTURECHANGED, WM_CLOSE, WM_CREATE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotZoneResult {
    pub start_pct: f32,
    pub end_pct: f32,
    pub hot_zone_px: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ControlTarget {
    TrackLeftHandle,
    TrackRightHandle,
    TrackInterior,
    PresetQuarterRight,
    PresetHalfRight,
    PresetCenter,
    PresetFull,
    PresetFollowPanel,
    HeightMinus,
    HeightPlus,
    Cancel,
    Confirm,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum DragMode {
    ResizeLeft,
    ResizeRight,
    MoveZone { grab_offset_pct: f32, span_pct: f32 },
    Sweep { anchor_x: i32, activated: bool },
}

#[derive(Clone)]
struct ControlRect {
    rect: RECT,
    label: String,
    target: ControlTarget,
    active: bool,
    primary: bool,
}

struct EditorState {
    mon_w: i32,
    dpi: u32,
    theme: Theme,
    track_h: i32,
    toolbar_h: i32,
    panel_left_rel: i32,
    panel_width: i32,
    follow_start_pct: f32,
    follow_end_pct: f32,
    start_pct: f32,
    end_pct: f32,
    hot_zone_px: i32,
    hover: Option<ControlTarget>,
    pressed: Option<ControlTarget>,
    drag: Option<DragMode>,
    tracking_leave: bool,
    controls: Vec<ControlRect>,
    done: bool,
    result: Option<HotZoneResult>,
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const fn colorref_to_argb(c: u32) -> u32 {
    let r = c & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = (c >> 16) & 0xFF;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

#[derive(Clone, Copy)]
struct HotZonePalette {
    track_bg: u32,
    toolbar_bg: u32,
    border: u32,
    tick_minor: u32,
    tick_major: u32,
    panel_ref: u32,
    zone_fill: u32,
    zone_hover: u32,
    zone_border: u32,
    hot_band: u32,
    hot_edge: u32,
    handle_fill: u32,
    handle_border: u32,
    handle_grip: u32,
    info_pill_bg: u32,
    info_pill_border: u32,
    info_text: u32,
    btn_bg: u32,
    btn_hover: u32,
    btn_border: u32,
    btn_active_bg: u32,
    btn_active_border: u32,
    btn_active_text: u32,
    btn_primary_bg: u32,
    btn_primary_hover: u32,
    btn_primary_text: u32,
    val_box_bg: u32,
    text_primary: u32,
    text_muted: u32,
    text_value: u32,
    window_alpha: u8,
}

fn palette_for(theme: Theme) -> HotZonePalette {
    match theme {
        Theme::Light => HotZonePalette {
            track_bg: rgb(243, 245, 248),
            toolbar_bg: rgb(255, 255, 255),
            border: rgb(226, 228, 233),
            tick_minor: rgb(212, 216, 224),
            tick_major: rgb(174, 181, 194),
            panel_ref: rgb(148, 163, 184),
            zone_fill: rgb(220, 235, 254),
            zone_hover: rgb(198, 224, 254),
            zone_border: rgb(96, 165, 250),
            hot_band: rgb(37, 99, 235),
            hot_edge: rgb(29, 78, 216),
            handle_fill: rgb(255, 255, 255),
            handle_border: rgb(37, 99, 235),
            handle_grip: rgb(147, 197, 253),
            info_pill_bg: rgb(255, 255, 255),
            info_pill_border: rgb(191, 219, 254),
            info_text: rgb(25, 25, 25),
            btn_bg: rgb(247, 247, 245),
            btn_hover: rgb(238, 238, 235),
            btn_border: rgb(224, 224, 220),
            btn_active_bg: rgb(232, 240, 254),
            btn_active_border: rgb(59, 130, 246),
            btn_active_text: rgb(26, 115, 232),
            btn_primary_bg: rgb(25, 25, 25),
            btn_primary_hover: rgb(48, 48, 48),
            btn_primary_text: rgb(255, 255, 255),
            val_box_bg: rgb(244, 246, 250),
            text_primary: rgb(25, 25, 25),
            text_muted: rgb(96, 96, 92),
            text_value: rgb(26, 115, 232),
            window_alpha: 246,
        },
        Theme::Dark => HotZonePalette {
            track_bg: rgb(22, 23, 26),
            toolbar_bg: rgb(28, 30, 34),
            border: rgb(46, 49, 56),
            tick_minor: rgb(50, 54, 64),
            tick_major: rgb(82, 89, 104),
            panel_ref: rgb(100, 116, 139),
            zone_fill: rgb(30, 55, 104),
            zone_hover: rgb(37, 68, 132),
            zone_border: rgb(96, 165, 250),
            hot_band: rgb(56, 189, 248),
            hot_edge: rgb(186, 230, 253),
            handle_fill: rgb(240, 241, 244),
            handle_border: rgb(96, 165, 250),
            handle_grip: rgb(100, 116, 139),
            info_pill_bg: rgb(22, 26, 36),
            info_pill_border: rgb(62, 102, 174),
            info_text: rgb(240, 241, 244),
            btn_bg: rgb(36, 39, 46),
            btn_hover: rgb(48, 52, 62),
            btn_border: rgb(56, 60, 70),
            btn_active_bg: rgb(35, 48, 70),
            btn_active_border: rgb(96, 165, 250),
            btn_active_text: rgb(147, 197, 253),
            btn_primary_bg: rgb(238, 240, 244),
            btn_primary_hover: rgb(255, 255, 255),
            btn_primary_text: rgb(20, 21, 24),
            val_box_bg: rgb(36, 39, 46),
            text_primary: rgb(240, 241, 244),
            text_muted: rgb(156, 161, 172),
            text_value: rgb(125, 211, 252),
            window_alpha: 238,
        },
    }
}

fn scale(px: i32, dpi: u32) -> i32 {
    ((px as f64) * (dpi as f64 / 96.0)).round() as i32
}

fn lparam_point(lparam: LPARAM) -> POINT {
    POINT {
        x: (lparam & 0xFFFF) as u16 as i16 as i32,
        y: ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32,
    }
}

fn pt_in_rect(pt: POINT, r: &RECT) -> bool {
    pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
}

fn approx_eq(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.26
}

fn is_shift_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0 }
}

pub(crate) fn compute_panel_follow_range(mon: &MonitorInfo, geom: &PanelGeometry) -> (f32, f32) {
    let mon_w = mon.width().max(1) as f32;
    let start = ((geom.vis_x - mon.left) as f32 / mon_w) * 100.0;
    let end = ((geom.vis_x - mon.left + geom.vis_w) as f32 / mon_w) * 100.0;
    let (s, e, _) = normalize_hot_zone(start, end, 1);
    (s, e)
}

pub(crate) fn apply_drag_update(
    mode: DragMode,
    cur_x: i32,
    mon_w: i32,
    start_pct: f32,
    end_pct: f32,
) -> (f32, f32) {
    let w = mon_w.max(1) as f32;
    let cur_pct = ((cur_x as f32 / w) * 100.0).clamp(0.0, 100.0);
    let snap = |p: f32| -> f32 { (p * 2.0).round() / 2.0 };

    match mode {
        DragMode::ResizeLeft => {
            let new_start = snap(cur_pct).clamp(0.0, (end_pct - 2.0).max(0.0));
            (new_start, end_pct)
        }
        DragMode::ResizeRight => {
            let new_end = snap(cur_pct).clamp((start_pct + 2.0).min(100.0), 100.0);
            (start_pct, new_end)
        }
        DragMode::MoveZone {
            grab_offset_pct,
            span_pct,
        } => {
            let span = span_pct.clamp(2.0, 100.0);
            let max_start = (100.0 - span).max(0.0);
            let new_start = snap(cur_pct - grab_offset_pct).clamp(0.0, max_start);
            let new_end = (new_start + span).min(100.0);
            (new_start, new_end)
        }
        DragMode::Sweep { anchor_x, .. } => {
            let anchor_pct = ((anchor_x as f32 / w) * 100.0).clamp(0.0, 100.0);
            let lo = anchor_pct.min(cur_pct);
            let hi = anchor_pct.max(cur_pct);
            let (s, e, _) = normalize_hot_zone(lo, hi, 1);
            (s, e)
        }
    }
}

pub(crate) fn nudge_zone(start_pct: f32, end_pct: f32, delta_pct: f32) -> (f32, f32) {
    let span = (end_pct - start_pct).clamp(2.0, 100.0);
    let max_start = (100.0 - span).max(0.0);
    let snapped = (((start_pct + delta_pct) * 2.0).round() / 2.0).clamp(0.0, max_start);
    (snapped, (snapped + span).min(100.0))
}

impl EditorState {
    fn zone_x_bounds(&self) -> (i32, i32) {
        let w = self.mon_w.max(1) as f32;
        let x1 = (w * (self.start_pct / 100.0)).round() as i32;
        let x2 = (w * (self.end_pct / 100.0)).round() as i32;
        (
            x1.clamp(0, (self.mon_w - 2).max(0)),
            x2.clamp((x1 + 2).min(self.mon_w), self.mon_w),
        )
    }

    fn rebuild_controls(&mut self) {
        self.controls.clear();
        let dpi = self.dpi;
        let top = self.track_h + scale(8, dpi);
        let btn_h = (self.toolbar_h - scale(16, dpi)).max(scale(26, dpi));
        let gap = scale(6, dpi);
        let section_gap = scale(14, dpi);

        let presets = [
            ("右上 1/4", ControlTarget::PresetQuarterRight, 75.0, 100.0),
            ("右上 1/2", ControlTarget::PresetHalfRight, 50.0, 100.0),
            ("顶部居中", ControlTarget::PresetCenter, 35.0, 65.0),
            ("整条顶部", ControlTarget::PresetFull, 0.0, 100.0),
            (
                "跟随面板",
                ControlTarget::PresetFollowPanel,
                self.follow_start_pct,
                self.follow_end_pct,
            ),
        ];

        let preset_w = scale(70, dpi);
        let presets_w = (presets.len() as i32) * preset_w + ((presets.len() as i32) - 1) * gap;
        let lbl_h_w = scale(34, dpi);
        let step_w = scale(26, dpi);
        let val_w = scale(48, dpi);
        let height_grp_w = lbl_h_w + gap + step_w + scale(4, dpi) + val_w + scale(4, dpi) + step_w;
        let cancel_w = scale(64, dpi);
        let ok_w = scale(68, dpi);
        let actions_w = cancel_w + gap + ok_w;

        let total_w = presets_w + section_gap + height_grp_w + section_gap + actions_w;
        let mut x = ((self.mon_w - total_w) / 2).max(scale(12, dpi));

        for (label, target, s, e) in presets {
            let active = approx_eq(self.start_pct, s) && approx_eq(self.end_pct, e);
            self.controls.push(ControlRect {
                rect: RECT {
                    left: x,
                    top,
                    right: x + preset_w,
                    bottom: top + btn_h,
                },
                label: label.to_string(),
                target,
                active,
                primary: false,
            });
            x += preset_w + gap;
        }
        x += section_gap - gap;

        // Leave space for "高度" label + readout text (drawn directly in paint)
        let minus_x = x + lbl_h_w + gap;
        self.controls.push(ControlRect {
            rect: RECT {
                left: minus_x,
                top,
                right: minus_x + step_w,
                bottom: top + btn_h,
            },
            label: "−".to_string(),
            target: ControlTarget::HeightMinus,
            active: false,
            primary: false,
        });
        let plus_x = minus_x + step_w + scale(4, dpi) + val_w + scale(4, dpi);
        self.controls.push(ControlRect {
            rect: RECT {
                left: plus_x,
                top,
                right: plus_x + step_w,
                bottom: top + btn_h,
            },
            label: "+".to_string(),
            target: ControlTarget::HeightPlus,
            active: false,
            primary: false,
        });

        let act_x = plus_x + step_w + section_gap;
        self.controls.push(ControlRect {
            rect: RECT {
                left: act_x,
                top,
                right: act_x + cancel_w,
                bottom: top + btn_h,
            },
            label: "取消".to_string(),
            target: ControlTarget::Cancel,
            active: false,
            primary: false,
        });
        self.controls.push(ControlRect {
            rect: RECT {
                left: act_x + cancel_w + gap,
                top,
                right: act_x + cancel_w + gap + ok_w,
                bottom: top + btn_h,
            },
            label: "确定".to_string(),
            target: ControlTarget::Confirm,
            active: false,
            primary: true,
        });
    }

    fn hit_test(&self, pt: POINT) -> Option<ControlTarget> {
        if pt.y < self.track_h && pt.y >= 0 {
            let (x1, x2) = self.zone_x_bounds();
            let handle_hit = scale(10, self.dpi);
            let d_left = (pt.x - x1).abs();
            let d_right = (pt.x - x2).abs();
            let near_left = d_left <= handle_hit;
            let near_right = d_right <= handle_hit;
            if near_left && near_right {
                return Some(if d_left <= d_right {
                    ControlTarget::TrackLeftHandle
                } else {
                    ControlTarget::TrackRightHandle
                });
            }
            if near_left {
                return Some(ControlTarget::TrackLeftHandle);
            }
            if near_right {
                return Some(ControlTarget::TrackRightHandle);
            }
            if pt.x >= x1 && pt.x <= x2 {
                return Some(ControlTarget::TrackInterior);
            }
            return None;
        }

        for ctrl in &self.controls {
            if pt_in_rect(pt, &ctrl.rect) {
                return Some(ctrl.target);
            }
        }
        None
    }

    fn apply_control_action(&mut self, target: ControlTarget) {
        let step = if is_shift_down() { 5 } else { 1 };
        match target {
            ControlTarget::PresetQuarterRight => {
                self.start_pct = 75.0;
                self.end_pct = 100.0;
            }
            ControlTarget::PresetHalfRight => {
                self.start_pct = 50.0;
                self.end_pct = 100.0;
            }
            ControlTarget::PresetCenter => {
                self.start_pct = 35.0;
                self.end_pct = 65.0;
            }
            ControlTarget::PresetFull => {
                self.start_pct = 0.0;
                self.end_pct = 100.0;
            }
            ControlTarget::PresetFollowPanel => {
                self.start_pct = self.follow_start_pct;
                self.end_pct = self.follow_end_pct;
            }
            ControlTarget::HeightMinus => {
                self.hot_zone_px = (self.hot_zone_px - step).clamp(1, 50);
            }
            ControlTarget::HeightPlus => {
                self.hot_zone_px = (self.hot_zone_px + step).clamp(1, 50);
            }
            ControlTarget::Cancel => {
                self.result = None;
                self.done = true;
            }
            ControlTarget::Confirm => {
                let (s, e, px) = normalize_hot_zone(self.start_pct, self.end_pct, self.hot_zone_px);
                self.result = Some(HotZoneResult {
                    start_pct: s,
                    end_pct: e,
                    hot_zone_px: px,
                });
                self.done = true;
            }
            ControlTarget::TrackLeftHandle
            | ControlTarget::TrackRightHandle
            | ControlTarget::TrackInterior => {}
        }
        self.rebuild_controls();
    }
}

pub fn show_hotzone_editor(
    mon: &MonitorInfo,
    geom: &PanelGeometry,
    initial_start_pct: f32,
    initial_end_pct: f32,
    initial_hot_zone_px: i32,
    theme: Theme,
) -> Option<HotZoneResult> {
    unsafe {
        let hinst = GetModuleHandleW(null_mut());
        let class_name = to_wide("TopHoverPanelHotZoneEditor");

        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(editor_wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&wc);

        let dpi = mon.dpi;
        let mon_w = mon.width().max(400);
        let track_h = scale(56, dpi).max(54);
        let toolbar_h = scale(48, dpi);
        let win_h = track_h + toolbar_h;

        let (start_pct, end_pct, hot_zone_px) =
            normalize_hot_zone(initial_start_pct, initial_end_pct, initial_hot_zone_px);
        let (follow_start_pct, follow_end_pct) = compute_panel_follow_range(mon, geom);

        let mut state = Box::new(EditorState {
            mon_w,
            dpi,
            theme,
            track_h,
            toolbar_h,
            panel_left_rel: (geom.vis_x - mon.left).clamp(0, mon_w),
            panel_width: geom.vis_w.clamp(1, mon_w),
            follow_start_pct,
            follow_end_pct,
            start_pct,
            end_pct,
            hot_zone_px,
            hover: None,
            pressed: None,
            drag: None,
            tracking_leave: false,
            controls: Vec::new(),
            done: false,
            result: None,
        });
        state.rebuild_controls();
        let state_ptr = Box::into_raw(state);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            class_name.as_ptr(),
            to_wide("TopPeek 触发区域设置").as_ptr(),
            WS_POPUP,
            mon.left,
            mon.top,
            mon_w,
            win_h,
            null_mut(),
            null_mut(),
            hinst,
            state_ptr as *mut _,
        );

        if hwnd.is_null() {
            drop(Box::from_raw(state_ptr));
            return None;
        }

        let pal = palette_for(theme);
        SetLayeredWindowAttributes(hwnd, 0, pal.window_alpha, LWA_ALPHA);
        let corner_pref: i32 = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner_pref as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let nc_policy: i32 = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY as u32,
            &nc_policy as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        ShowWindow(hwnd, SW_SHOW);
        InvalidateRect(hwnd, null_mut(), 0);
        UpdateWindow(hwnd);
        force_foreground_window(hwnd);
        SetFocus(hwnd);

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
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if (*state_ptr).done {
                    break;
                }
            }
        }

        let result = (*state_ptr).result.take();
        DestroyWindow(hwnd);
        drop(Box::from_raw(state_ptr));
        result
    }
}

unsafe fn request_repaint(hwnd: HWND) {
    InvalidateRect(hwnd, null_mut(), 0);
    UpdateWindow(hwnd);
}

unsafe extern "system" fn editor_wnd_proc(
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

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_editor(hwnd, state);
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as u32 == HTCLIENT {
                let cursor_id = match state.drag {
                    Some(DragMode::ResizeLeft | DragMode::ResizeRight) => IDC_SIZEWE,
                    Some(DragMode::MoveZone { .. }) => IDC_SIZEALL,
                    Some(DragMode::Sweep { .. }) => IDC_SIZEWE,
                    None => match state.hover {
                        Some(ControlTarget::TrackLeftHandle | ControlTarget::TrackRightHandle) => {
                            IDC_SIZEWE
                        }
                        Some(ControlTarget::TrackInterior) => IDC_SIZEALL,
                        Some(_) => IDC_HAND,
                        None => IDC_ARROW,
                    },
                };
                SetCursor(LoadCursorW(null_mut(), cursor_id));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if !state.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme) != 0 {
                    state.tracking_leave = true;
                }
            }
            let pt = lparam_point(lparam);
            if let Some(mut mode) = state.drag {
                if let DragMode::Sweep {
                    anchor_x,
                    activated,
                } = mode
                {
                    if !activated && (pt.x - anchor_x).abs() >= 4 {
                        mode = DragMode::Sweep {
                            anchor_x,
                            activated: true,
                        };
                        state.drag = Some(mode);
                    }
                }
                let active_sweep = !matches!(
                    mode,
                    DragMode::Sweep {
                        activated: false,
                        ..
                    }
                );
                if active_sweep {
                    let (ns, ne) =
                        apply_drag_update(mode, pt.x, state.mon_w, state.start_pct, state.end_pct);
                    if !approx_eq(ns, state.start_pct) || !approx_eq(ne, state.end_pct) {
                        state.start_pct = ns;
                        state.end_pct = ne;
                        state.rebuild_controls();
                        request_repaint(hwnd);
                    }
                }
            } else {
                let new_hover = state.hit_test(pt);
                if new_hover != state.hover {
                    state.hover = new_hover;
                    request_repaint(hwnd);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            state.tracking_leave = false;
            if state.hover.is_some() {
                state.hover = None;
                request_repaint(hwnd);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let pt = lparam_point(lparam);
            SetFocus(hwnd);
            let hit = state.hit_test(pt);
            state.hover = hit;
            if pt.y < state.track_h && pt.y >= 0 {
                let drag_mode = match hit {
                    Some(ControlTarget::TrackLeftHandle) => DragMode::ResizeLeft,
                    Some(ControlTarget::TrackRightHandle) => DragMode::ResizeRight,
                    Some(ControlTarget::TrackInterior) => {
                        let cursor_pct = (pt.x as f32 / state.mon_w.max(1) as f32) * 100.0;
                        DragMode::MoveZone {
                            grab_offset_pct: cursor_pct - state.start_pct,
                            span_pct: (state.end_pct - state.start_pct).clamp(2.0, 100.0),
                        }
                    }
                    _ => DragMode::Sweep {
                        anchor_x: pt.x.clamp(0, state.mon_w),
                        activated: false,
                    },
                };
                state.drag = Some(drag_mode);
                state.pressed = None;
                SetCapture(hwnd);
                request_repaint(hwnd);
            } else if let Some(target) = hit {
                state.pressed = Some(target);
                SetCapture(hwnd);
                request_repaint(hwnd);
            }
            0
        }
        WM_LBUTTONUP => {
            let pt = lparam_point(lparam);
            let was_drag = state.drag.take();
            let was_pressed = state.pressed.take();
            if was_drag.is_some() || was_pressed.is_some() {
                ReleaseCapture();
            }
            if let Some(DragMode::Sweep {
                anchor_x,
                activated: true,
            }) = was_drag
            {
                let (ns, ne) = apply_drag_update(
                    DragMode::Sweep {
                        anchor_x,
                        activated: true,
                    },
                    pt.x,
                    state.mon_w,
                    state.start_pct,
                    state.end_pct,
                );
                state.start_pct = ns;
                state.end_pct = ne;
                state.rebuild_controls();
                request_repaint(hwnd);
            } else if let Some(pressed_target) = was_pressed {
                if state.hit_test(pt) == Some(pressed_target) {
                    state.apply_control_action(pressed_target);
                    if !state.done {
                        request_repaint(hwnd);
                    }
                } else {
                    request_repaint(hwnd);
                }
            } else if was_drag.is_some() {
                request_repaint(hwnd);
            }
            0
        }
        WM_CAPTURECHANGED => {
            state.drag = None;
            state.pressed = None;
            request_repaint(hwnd);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
            let step = if is_shift_down() { 5 } else { 1 };
            let next = if delta > 0 {
                state.hot_zone_px + step
            } else if delta < 0 {
                state.hot_zone_px - step
            } else {
                state.hot_zone_px
            };
            let clamped = next.clamp(1, 50);
            if clamped != state.hot_zone_px {
                state.hot_zone_px = clamped;
                request_repaint(hwnd);
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            if vk == VK_RETURN {
                state.apply_control_action(ControlTarget::Confirm);
                return 0;
            }
            if vk == VK_ESCAPE {
                state.apply_control_action(ControlTarget::Cancel);
                return 0;
            }
            if vk == VK_UP {
                let step = if is_shift_down() { 5 } else { 1 };
                state.hot_zone_px = (state.hot_zone_px + step).clamp(1, 50);
                request_repaint(hwnd);
                return 0;
            }
            if vk == VK_DOWN {
                let step = if is_shift_down() { 5 } else { 1 };
                state.hot_zone_px = (state.hot_zone_px - step).clamp(1, 50);
                request_repaint(hwnd);
                return 0;
            }
            if vk == VK_LEFT || vk == VK_RIGHT {
                let delta = if vk == VK_LEFT { -1.0 } else { 1.0 };
                let (ns, ne) = nudge_zone(state.start_pct, state.end_pct, delta);
                state.start_pct = ns;
                state.end_pct = ne;
                state.rebuild_controls();
                request_repaint(hwnd);
                return 0;
            }
            0
        }
        WM_CLOSE => {
            state.result = None;
            state.done = true;
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn create_ui_font(dpi: u32, size_dip: i32, bold: bool) -> HFONT {
    crate::ui_theme::create_ui_font(dpi, size_dip, bold)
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

unsafe fn gdip_round_rect(
    g: *mut GpGraphics,
    r: &RECT,
    fill_col: u32,
    border_col: Option<u32>,
    radius: f32,
) {
    let w = (r.right - r.left).max(1) as f32;
    let h = (r.bottom - r.top).max(1) as f32;
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        return;
    }
    add_round_rect_path(
        path,
        r.left as f32 + 0.5,
        r.top as f32 + 0.5,
        (w - 1.0).max(1.0),
        (h - 1.0).max(1.0),
        radius,
    );
    let mut fill: *mut GpSolidFill = null_mut();
    if GdipCreateSolidFill(colorref_to_argb(fill_col), &mut fill) == 0 && !fill.is_null() {
        GdipFillPath(g, fill as *mut GpBrush, path);
        GdipDeleteBrush(fill as *mut GpBrush);
    }
    if let Some(bc) = border_col {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(colorref_to_argb(bc), 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
    GdipDeletePath(path);
}

unsafe fn gdip_fill_rect(g: *mut GpGraphics, r: &RECT, fill_col: u32) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    let mut fill: *mut GpSolidFill = null_mut();
    if GdipCreateSolidFill(colorref_to_argb(fill_col), &mut fill) == 0 && !fill.is_null() {
        GdipFillRectangle(
            g,
            fill as *mut GpBrush,
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
        );
        GdipDeleteBrush(fill as *mut GpBrush);
    }
}

unsafe fn gdip_line(g: *mut GpGraphics, x1: f32, y1: f32, x2: f32, y2: f32, col: u32) {
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(colorref_to_argb(col), 1.0, UnitPixel, &mut pen) == 0 && !pen.is_null() {
        GdipDrawLine(g, pen, x1, y1, x2, y2);
        GdipDeletePen(pen);
    }
}

unsafe fn paint_editor(hwnd: HWND, state: &EditorState) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    if hdc.is_null() {
        return;
    }

    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let pal = palette_for(state.theme);

    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, bmp);

    // 预计算布局坐标，严格拆分 阶段 1 (GDI+) 与 阶段 2 (GDI DrawTextW)
    let (zx1, zx2) = state.zone_x_bounds();
    let zone_active = matches!(
        state.hover,
        Some(
            ControlTarget::TrackLeftHandle
                | ControlTarget::TrackRightHandle
                | ControlTarget::TrackInterior
        )
    ) || state.drag.is_some();
    let hot_h = state.hot_zone_px.clamp(1, state.track_h);
    let hw = scale(7, state.dpi).max(5);
    let hpad_y = scale(7, state.dpi);
    let left_handle = RECT {
        left: zx1.clamp(0, (w - hw).max(0)),
        top: hpad_y,
        right: zx1.clamp(0, (w - hw).max(0)) + hw,
        bottom: state.track_h - hpad_y,
    };
    let right_handle_left = (zx2 - hw).clamp(0, (w - hw).max(0));
    let right_handle = RECT {
        left: right_handle_left,
        top: hpad_y,
        right: right_handle_left + hw,
        bottom: state.track_h - hpad_y,
    };

    let zone_px_w = (zx2 - zx1).max(1);
    let info_text = format!(
        "触发区域 {}% ~ {}%  ·  宽 {}px  ·  高 {}px",
        format_pct_value(state.start_pct),
        format_pct_value(state.end_pct),
        zone_px_w,
        state.hot_zone_px
    );
    let pill_w = scale(286, state.dpi);
    let pill_h = scale(24, state.dpi);
    let pill_y = ((state.track_h - pill_h) / 2 + scale(2, state.dpi))
        .max(hot_h.min(state.track_h - pill_h - 2) + 2)
        .min((state.track_h - pill_h - scale(4, state.dpi)).max(2));
    let pill_x = if zone_px_w >= pill_w + hw * 2 + scale(12, state.dpi) {
        zx1 + (zone_px_w - pill_w) / 2
    } else if zx1 >= pill_w + scale(16, state.dpi) {
        zx1 - pill_w - scale(10, state.dpi)
    } else {
        (zx2 + scale(10, state.dpi)).min((w - pill_w - scale(8, state.dpi)).max(scale(8, state.dpi)))
    };
    let info_pill_rc = RECT {
        left: pill_x,
        top: pill_y,
        right: pill_x + pill_w,
        bottom: pill_y + pill_h,
    };

    let height_val_rc = match (
        state
            .controls
            .iter()
            .find(|c| c.target == ControlTarget::HeightMinus),
        state
            .controls
            .iter()
            .find(|c| c.target == ControlTarget::HeightPlus),
    ) {
        (Some(minus_c), Some(plus_c)) => Some((
            RECT {
                left: minus_c.rect.left - scale(40, state.dpi),
                top: minus_c.rect.top,
                right: minus_c.rect.left - scale(4, state.dpi),
                bottom: minus_c.rect.bottom,
            },
            RECT {
                left: minus_c.rect.right + scale(2, state.dpi),
                top: minus_c.rect.top,
                right: plus_c.rect.left - scale(2, state.dpi),
                bottom: minus_c.rect.bottom,
            },
        )),
        _ => None,
    };

    // 底色速填
    let track_rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: state.track_h,
    };
    let track_bg = CreateSolidBrush(pal.track_bg);
    FillRect(mem_dc, &track_rc, track_bg);
    DeleteObject(track_bg);

    let tb_rc = RECT {
        left: 0,
        top: state.track_h,
        right: w,
        bottom: h,
    };
    let tb_brush = CreateSolidBrush(pal.toolbar_bg);
    FillRect(mem_dc, &tb_rc, tb_brush);
    DeleteObject(tb_brush);

    // ---------- 阶段 1：纯 GDI+ 抗锯齿矢量图形 ----------
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(mem_dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeHighQuality);

        // 1. 刻度线
        for step in (5..100).step_by(5) {
            let tx = ((w as f32) * (step as f32 / 100.0)).round() as f32;
            let is_major = step % 10 == 0;
            let tick_len = scale(if is_major { 11 } else { 5 }, state.dpi) as f32;
            gdip_line(
                g,
                tx + 0.5,
                state.track_h as f32 - tick_len,
                tx + 0.5,
                state.track_h as f32,
                if is_major {
                    pal.tick_major
                } else {
                    pal.tick_minor
                },
            );
        }

        // 2. 面板水平位置参考条（轨道底边 3px）
        let panel_ref_rc = RECT {
            left: state.panel_left_rel.clamp(0, w),
            top: state.track_h - scale(3, state.dpi),
            right: (state.panel_left_rel + state.panel_width).clamp(0, w),
            bottom: state.track_h,
        };
        gdip_fill_rect(g, &panel_ref_rc, pal.panel_ref);

        // 3. 热区高亮背景块 + 左右边界细线
        let zone_rc = RECT {
            left: zx1,
            top: 0,
            right: zx2,
            bottom: state.track_h,
        };
        gdip_fill_rect(
            g,
            &zone_rc,
            if zone_active {
                pal.zone_hover
            } else {
                pal.zone_fill
            },
        );
        gdip_line(g, zx1 as f32 + 0.5, 0.0, zx1 as f32 + 0.5, state.track_h as f32, pal.zone_border);
        gdip_line(
            g,
            (zx2 - 1).max(zx1) as f32 + 0.5,
            0.0,
            (zx2 - 1).max(zx1) as f32 + 0.5,
            state.track_h as f32,
            pal.zone_border,
        );

        // 4. 顶部物理高度热区条（精确映射 hot_zone_px）
        let hot_band_rc = RECT {
            left: zx1,
            top: 0,
            right: zx2,
            bottom: hot_h,
        };
        gdip_fill_rect(g, &hot_band_rc, pal.hot_band);
        let edge_y = hot_h.min(state.track_h - 1) as f32 + 0.5;
        gdip_line(g, zx1 as f32, edge_y, zx2 as f32, edge_y, pal.hot_edge);

        // 5. 左右圆角拖动手柄 + 中央抓握细线
        let handle_r = scale(3, state.dpi) as f32;
        gdip_round_rect(
            g,
            &left_handle,
            pal.handle_fill,
            Some(pal.handle_border),
            handle_r,
        );
        gdip_round_rect(
            g,
            &right_handle,
            pal.handle_fill,
            Some(pal.handle_border),
            handle_r,
        );
        for hr in [&left_handle, &right_handle] {
            let cx = (hr.left + hr.right) as f32 * 0.5;
            let gy1 = (hr.top + scale(8, state.dpi)) as f32;
            let gy2 = (hr.bottom - scale(8, state.dpi)) as f32;
            if gy2 > gy1 {
                gdip_line(g, cx, gy1, cx, gy2, pal.handle_grip);
            }
        }

        // 6. 中央悬浮信息胶囊
        gdip_round_rect(
            g,
            &info_pill_rc,
            pal.info_pill_bg,
            Some(pal.info_pill_border),
            scale(7, state.dpi) as f32,
        );

        // 7. 底栏上下 1px 分割线
        gdip_line(
            g,
            0.0,
            state.track_h as f32 + 0.5,
            w as f32,
            state.track_h as f32 + 0.5,
            pal.border,
        );
        gdip_line(
            g,
            0.0,
            (h - 1) as f32 + 0.5,
            w as f32,
            (h - 1) as f32 + 0.5,
            pal.border,
        );

        // 8. 高度读数底框
        let btn_r = scale(6, state.dpi) as f32;
        if let Some((_, ref val_rc)) = height_val_rc {
            gdip_round_rect(g, val_rc, pal.val_box_bg, Some(pal.border), btn_r);
        }

        // 9. 工具栏圆角按钮
        for ctrl in &state.controls {
            let hovered = state.hover == Some(ctrl.target);
            let (fill, border) = if ctrl.primary {
                (
                    if hovered {
                        pal.btn_primary_hover
                    } else {
                        pal.btn_primary_bg
                    },
                    None,
                )
            } else if ctrl.active {
                (pal.btn_active_bg, Some(pal.btn_active_border))
            } else if hovered {
                (pal.btn_hover, Some(pal.btn_border))
            } else {
                (pal.btn_bg, Some(pal.btn_border))
            };
            gdip_round_rect(g, &ctrl.rect, fill, border, btn_r);
        }

        GdipDeleteGraphics(g);
    }

    // ---------- 阶段 2：纯 GDI 自然字距 ClearType 文本 ----------
    let tick_font = create_ui_font(state.dpi, 10, false);
    let info_font = create_ui_font(state.dpi, 12, true);
    let ui_font = create_ui_font(state.dpi, 12, false);
    let old_font = SelectObject(mem_dc, tick_font);
    SetBkMode(mem_dc, TRANSPARENT as i32);
    SetTextColor(mem_dc, pal.text_muted);

    // 刻度数字（避开信息胶囊覆盖区）
    for step in (10..100).step_by(10) {
        let tx = ((w as f32) * (step as f32 / 100.0)).round() as i32;
        let mut lbl_rc = RECT {
            left: tx - scale(20, state.dpi),
            top: state.track_h - scale(26, state.dpi),
            right: tx + scale(20, state.dpi),
            bottom: state.track_h - scale(11, state.dpi),
        };
        let overlaps_pill = lbl_rc.right > info_pill_rc.left - 4
            && lbl_rc.left < info_pill_rc.right + 4
            && lbl_rc.bottom > info_pill_rc.top
            && lbl_rc.top < info_pill_rc.bottom;
        if overlaps_pill {
            continue;
        }
        let wide = to_wide(&format!("{step}%"));
        DrawTextW(
            mem_dc,
            wide.as_ptr(),
            -1,
            &mut lbl_rc,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
    }

    // 信息胶囊文字
    SelectObject(mem_dc, info_font);
    SetTextColor(mem_dc, pal.info_text);
    let mut info_rc = info_pill_rc;
    let wide_info = to_wide(&info_text);
    DrawTextW(
        mem_dc,
        wide_info.as_ptr(),
        -1,
        &mut info_rc,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );

    // 左侧提示文案
    if let Some(first_ctrl) = state.controls.first() {
        let hint_need = scale(250, state.dpi);
        if first_ctrl.rect.left >= hint_need {
            SelectObject(mem_dc, tick_font);
            SetTextColor(mem_dc, pal.text_muted);
            let mut hint_rc = RECT {
                left: scale(14, state.dpi),
                top: state.track_h,
                right: first_ctrl.rect.left - scale(10, state.dpi),
                bottom: h,
            };
            let hint_w = to_wide("拖动边缘/空白画选 · 滚轮调高度 · Esc 取消");
            DrawTextW(
                mem_dc,
                hint_w.as_ptr(),
                -1,
                &mut hint_rc,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
        }
    }

    // 工具栏按钮文字
    for ctrl in &state.controls {
        let hovered = state.hover == Some(ctrl.target);
        SelectObject(mem_dc, if ctrl.primary { info_font } else { ui_font });
        let text_col = if ctrl.primary {
            pal.btn_primary_text
        } else if ctrl.active {
            pal.btn_active_text
        } else if hovered {
            pal.text_primary
        } else {
            pal.text_muted
        };
        SetTextColor(mem_dc, text_col);
        let mut text_rc = ctrl.rect;
        let wide_lbl = to_wide(&ctrl.label);
        DrawTextW(
            mem_dc,
            wide_lbl.as_ptr(),
            -1,
            &mut text_rc,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
    }

    // "高度" 标签与 "{px}px" 读数
    if let Some((mut lbl_rc, mut val_rc)) = height_val_rc {
        SelectObject(mem_dc, ui_font);
        SetTextColor(mem_dc, pal.text_muted);
        let lbl_w = to_wide("高度");
        DrawTextW(
            mem_dc,
            lbl_w.as_ptr(),
            -1,
            &mut lbl_rc,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );

        SelectObject(mem_dc, info_font);
        SetTextColor(mem_dc, pal.text_value);
        let val_w = to_wide(&format!("{}px", state.hot_zone_px));
        DrawTextW(
            mem_dc,
            val_w.as_ptr(),
            -1,
            &mut val_rc,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
    }

    SelectObject(mem_dc, old_font);
    DeleteObject(tick_font);
    DeleteObject(info_font);
    DeleteObject(ui_font);

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
    EndPaint(hwnd, &ps);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_mon_geom() -> (MonitorInfo, PanelGeometry) {
        let mon = MonitorInfo {
            handle: null_mut(),
            left: 0,
            top: 0,
            right: 2000,
            bottom: 1200,
            work_left: 0,
            work_top: 0,
            work_right: 2000,
            work_bottom: 1152,
            dpi: 96,
        };
        let geom = PanelGeometry {
            vis_x: 1500,
            vis_y: 0,
            vis_w: 500,
            vis_h: 800,
            tab_bar_h: 36,
            web_h: 764,
            titlebar_crop_px: 36,
            dpi: 96,
            width_pct: 25,
        };
        (mon, geom)
    }

    #[test]
    fn resizes_handles_and_enforces_min_span() {
        // Left handle dragged past right edge clamps to end - 2%
        assert_eq!(
            apply_drag_update(DragMode::ResizeLeft, 1980, 2000, 75.0, 90.0),
            (88.0, 90.0)
        );
        // Right handle dragged left past start + 2% clamps to start + 2%
        assert_eq!(
            apply_drag_update(DragMode::ResizeRight, 1000, 2000, 75.0, 100.0),
            (75.0, 77.0)
        );
    }

    #[test]
    fn moves_zone_preserving_width_at_edges() {
        let mode = DragMode::MoveZone {
            grab_offset_pct: 10.0,
            span_pct: 25.0,
        };
        // Drag past left edge -> sticks at 0..25
        assert_eq!(apply_drag_update(mode, 50, 2000, 50.0, 75.0), (0.0, 25.0));
        // Drag past right edge -> sticks at 75..100
        assert_eq!(
            apply_drag_update(mode, 1990, 2000, 50.0, 75.0),
            (75.0, 100.0)
        );
    }

    #[test]
    fn sweeps_new_range_both_directions() {
        assert_eq!(
            apply_drag_update(
                DragMode::Sweep {
                    anchor_x: 400,
                    activated: true
                },
                1000,
                2000,
                75.0,
                100.0
            ),
            (20.0, 50.0)
        );
        assert_eq!(
            apply_drag_update(
                DragMode::Sweep {
                    anchor_x: 1000,
                    activated: true
                },
                400,
                2000,
                75.0,
                100.0
            ),
            (20.0, 50.0)
        );
    }

    #[test]
    fn computes_panel_follow_range_and_nudge() {
        let (mon, geom) = sample_mon_geom();
        assert_eq!(compute_panel_follow_range(&mon, &geom), (75.0, 100.0));
        assert_eq!(nudge_zone(75.0, 100.0, 5.0), (75.0, 100.0));
        assert_eq!(nudge_zone(75.0, 100.0, -10.0), (65.0, 90.0));
    }
}
