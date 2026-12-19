use crate::config::{format_pct_value, normalize_hot_zone};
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
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect,
    LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode, SetTextColor, UpdateWindow,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_MEDIUM, FW_SEMIBOLD, HDC, HFONT, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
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

const COL_TRACK_BG: u32 = rgb(20, 22, 27);
const COL_TOOLBAR_BG: u32 = rgb(24, 26, 31);
const COL_BORDER: u32 = rgb(52, 58, 70);
const COL_TICK_MINOR: u32 = rgb(55, 62, 74);
const COL_TICK_MAJOR: u32 = rgb(88, 97, 114);
const COL_PANEL_REF: u32 = rgb(148, 163, 184);
const COL_ZONE_FILL: u32 = rgb(30, 64, 175);
const COL_ZONE_HOVER: u32 = rgb(37, 99, 235);
const COL_HOT_BAND: u32 = rgb(56, 189, 248);
const COL_HOT_EDGE: u32 = rgb(224, 242, 254);
const COL_HANDLE_FILL: u32 = rgb(248, 250, 252);
const COL_BTN_BG: u32 = rgb(38, 43, 52);
const COL_BTN_HOVER: u32 = rgb(55, 63, 77);
const COL_BTN_ACTIVE: u32 = rgb(37, 99, 235);
const COL_BTN_PRIMARY: u32 = rgb(37, 99, 235);
const COL_BTN_PRIMARY_HOVER: u32 = rgb(59, 130, 246);
const COL_TEXT_BRIGHT: u32 = rgb(248, 250, 252);
const COL_TEXT_MUTED: u32 = rgb(156, 163, 175);
const COL_TEXT_VALUE: u32 = rgb(125, 211, 252);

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
) -> Option<HotZoneResult> {
    unsafe {
        let hinst = GetModuleHandleW(null_mut());
        let class_name = to_wide("TopHoverPanelHotZoneEditor");

        static REGISTERED: std::sync::Once = std::sync::Once::new();
        REGISTERED.call_once(|| {
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(editor_wnd_proc);
            wc.hInstance = hinst;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.lpszClassName = class_name.as_ptr();
            RegisterClassExW(&wc);
        });

        let dpi = mon.dpi;
        let mon_w = mon.width().max(400);
        let track_h = scale(56, dpi).max(54);
        let toolbar_h = scale(46, dpi);
        let win_h = track_h + toolbar_h;

        let (start_pct, end_pct, hot_zone_px) =
            normalize_hot_zone(initial_start_pct, initial_end_pct, initial_hot_zone_px);
        let (follow_start_pct, follow_end_pct) = compute_panel_follow_range(mon, geom);

        let mut state = Box::new(EditorState {
            mon_w,
            dpi,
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

        SetLayeredWindowAttributes(hwnd, 0, 232, LWA_ALPHA);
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
    let height = -scale(size_dip, dpi);
    let face = to_wide("Microsoft YaHei UI");
    CreateFontW(
        height,
        0,
        0,
        0,
        if bold {
            FW_SEMIBOLD as i32
        } else {
            FW_MEDIUM as i32
        },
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

unsafe fn draw_round_rect(hdc: HDC, r: &RECT, fill_col: u32, border_col: u32, radius: i32) {
    let brush = CreateSolidBrush(fill_col);
    let pen = CreatePen(PS_SOLID, 1, border_col);
    let old_b = SelectObject(hdc, brush);
    let old_p = SelectObject(hdc, pen);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    DeleteObject(pen);
    DeleteObject(brush);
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

    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, bmp);

    // 1. Track background (y = 0..track_h)
    let track_rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: state.track_h,
    };
    let track_bg = CreateSolidBrush(COL_TRACK_BG);
    FillRect(mem_dc, &track_rc, track_bg);
    DeleteObject(track_bg);

    // 2. Ruler ticks & percentage labels
    let tick_font = create_ui_font(state.dpi, 10, false);
    let old_font = SelectObject(mem_dc, tick_font);
    SetBkMode(mem_dc, TRANSPARENT as i32);
    SetTextColor(mem_dc, COL_TEXT_MUTED);

    let minor_pen = CreatePen(PS_SOLID, 1, COL_TICK_MINOR);
    let major_pen = CreatePen(PS_SOLID, 1, COL_TICK_MAJOR);
    for step in (5..100).step_by(5) {
        let tx = ((w as f32) * (step as f32 / 100.0)).round() as i32;
        let is_major = step % 10 == 0;
        let tick_len = scale(if is_major { 12 } else { 6 }, state.dpi);
        let old_pen = SelectObject(mem_dc, if is_major { major_pen } else { minor_pen });
        MoveToEx(mem_dc, tx, state.track_h - tick_len, null_mut());
        LineTo(mem_dc, tx, state.track_h);
        SelectObject(mem_dc, old_pen);

        if is_major {
            let mut lbl_rc = RECT {
                left: tx - scale(20, state.dpi),
                top: state.track_h - scale(26, state.dpi),
                right: tx + scale(20, state.dpi),
                bottom: state.track_h - scale(12, state.dpi),
            };
            let wide = to_wide(&format!("{step}%"));
            DrawTextW(
                mem_dc,
                wide.as_ptr(),
                -1,
                &mut lbl_rc,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
        }
    }
    DeleteObject(minor_pen);
    DeleteObject(major_pen);

    // 3. Subtle panel position reference strip along bottom 3px of track
    let panel_ref_rc = RECT {
        left: state.panel_left_rel.clamp(0, w),
        top: state.track_h - scale(3, state.dpi),
        right: (state.panel_left_rel + state.panel_width).clamp(0, w),
        bottom: state.track_h,
    };
    if panel_ref_rc.right > panel_ref_rc.left {
        let ref_brush = CreateSolidBrush(COL_PANEL_REF);
        FillRect(mem_dc, &panel_ref_rc, ref_brush);
        DeleteObject(ref_brush);
    }

    // 4. Active trigger zone highlight
    let (zx1, zx2) = state.zone_x_bounds();
    let zone_active = matches!(
        state.hover,
        Some(
            ControlTarget::TrackLeftHandle
                | ControlTarget::TrackRightHandle
                | ControlTarget::TrackInterior
        )
    ) || state.drag.is_some();
    let zone_rc = RECT {
        left: zx1,
        top: 0,
        right: zx2,
        bottom: state.track_h,
    };
    let zone_brush = CreateSolidBrush(if zone_active {
        COL_ZONE_HOVER
    } else {
        COL_ZONE_FILL
    });
    FillRect(mem_dc, &zone_rc, zone_brush);
    DeleteObject(zone_brush);

    // Exact physical hot_zone_px thickness band anchored at monitor top (y = 0)
    let hot_h = state.hot_zone_px.clamp(1, state.track_h);
    let hot_band_rc = RECT {
        left: zx1,
        top: 0,
        right: zx2,
        bottom: hot_h,
    };
    let hot_brush = CreateSolidBrush(COL_HOT_BAND);
    FillRect(mem_dc, &hot_band_rc, hot_brush);
    DeleteObject(hot_brush);

    let edge_pen = CreatePen(PS_SOLID, 1, COL_HOT_EDGE);
    let old_edge_pen = SelectObject(mem_dc, edge_pen);
    MoveToEx(mem_dc, zx1, hot_h.min(state.track_h - 1), null_mut());
    LineTo(mem_dc, zx2, hot_h.min(state.track_h - 1));
    SelectObject(mem_dc, old_edge_pen);
    DeleteObject(edge_pen);

    // Left & right grab handles
    let hw = scale(6, state.dpi).max(4);
    let hpad_y = scale(6, state.dpi);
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
    draw_round_rect(mem_dc, &left_handle, COL_HANDLE_FILL, COL_ZONE_HOVER, 4);
    draw_round_rect(mem_dc, &right_handle, COL_HANDLE_FILL, COL_ZONE_HOVER, 4);

    // Zone live info text
    let info_font = create_ui_font(state.dpi, 12, true);
    SelectObject(mem_dc, info_font);
    SetTextColor(mem_dc, COL_TEXT_BRIGHT);
    let zone_px_w = (zx2 - zx1).max(1);
    let info_text = format!(
        "触发区域 {}% ~ {}%  ·  宽 {}px  ·  高 {}px",
        format_pct_value(state.start_pct),
        format_pct_value(state.end_pct),
        zone_px_w,
        state.hot_zone_px
    );
    let min_inside_w = scale(250, state.dpi);
    let mut info_rc = if zone_px_w >= min_inside_w {
        RECT {
            left: zx1 + hw + scale(4, state.dpi),
            top: scale(10, state.dpi),
            right: zx2 - hw - scale(4, state.dpi),
            bottom: state.track_h - scale(6, state.dpi),
        }
    } else if zx1 >= min_inside_w + scale(16, state.dpi) {
        RECT {
            left: (zx1 - min_inside_w - scale(12, state.dpi)).max(scale(8, state.dpi)),
            top: scale(10, state.dpi),
            right: zx1 - scale(10, state.dpi),
            bottom: state.track_h - scale(6, state.dpi),
        }
    } else {
        RECT {
            left: (zx2 + scale(10, state.dpi)).min((w - min_inside_w).max(0)),
            top: scale(10, state.dpi),
            right: w - scale(8, state.dpi),
            bottom: state.track_h - scale(6, state.dpi),
        }
    };
    let wide_info = to_wide(&info_text);
    DrawTextW(
        mem_dc,
        wide_info.as_ptr(),
        -1,
        &mut info_rc,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
    );

    // 5. Toolbar background & borders
    let tb_rc = RECT {
        left: 0,
        top: state.track_h,
        right: w,
        bottom: h,
    };
    let tb_brush = CreateSolidBrush(COL_TOOLBAR_BG);
    FillRect(mem_dc, &tb_rc, tb_brush);
    DeleteObject(tb_brush);

    let border_pen = CreatePen(PS_SOLID, 1, COL_BORDER);
    let old_bp = SelectObject(mem_dc, border_pen);
    MoveToEx(mem_dc, 0, state.track_h, null_mut());
    LineTo(mem_dc, w, state.track_h);
    MoveToEx(mem_dc, 0, h - 1, null_mut());
    LineTo(mem_dc, w, h - 1);
    SelectObject(mem_dc, old_bp);
    DeleteObject(border_pen);

    // Optional left hint when enough horizontal margin exists
    let ui_font = create_ui_font(state.dpi, 12, false);
    if let Some(first_ctrl) = state.controls.first() {
        let hint_need = scale(250, state.dpi);
        if first_ctrl.rect.left >= hint_need {
            SelectObject(mem_dc, tick_font);
            SetTextColor(mem_dc, COL_TEXT_MUTED);
            let mut hint_rc = RECT {
                left: scale(14, state.dpi),
                top: state.track_h,
                right: first_ctrl.rect.left - scale(10, state.dpi),
                bottom: h,
            };
            let hint_w = to_wide("拖动蓝条边缘/空白画选 · 滚轮调高度");
            DrawTextW(
                mem_dc,
                hint_w.as_ptr(),
                -1,
                &mut hint_rc,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER,
            );
        }
    }

    // 6. Toolbar buttons
    let radius = scale(6, state.dpi);
    for ctrl in &state.controls {
        let hovered = state.hover == Some(ctrl.target);
        let fill = if ctrl.primary {
            if hovered {
                COL_BTN_PRIMARY_HOVER
            } else {
                COL_BTN_PRIMARY
            }
        } else if ctrl.active {
            COL_BTN_ACTIVE
        } else if hovered {
            COL_BTN_HOVER
        } else {
            COL_BTN_BG
        };
        let border = if ctrl.primary || ctrl.active {
            COL_BTN_PRIMARY_HOVER
        } else {
            COL_BORDER
        };
        draw_round_rect(mem_dc, &ctrl.rect, fill, border, radius);

        SelectObject(mem_dc, ui_font);
        SetTextColor(
            mem_dc,
            if ctrl.primary || ctrl.active || hovered {
                COL_TEXT_BRIGHT
            } else {
                COL_TEXT_MUTED
            },
        );
        let mut text_rc = ctrl.rect;
        let wide_lbl = to_wide(&ctrl.label);
        DrawTextW(
            mem_dc,
            wide_lbl.as_ptr(),
            -1,
            &mut text_rc,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }

    // Draw "高度" label & "{px}px" readout between HeightMinus and HeightPlus
    if let (Some(minus_c), Some(plus_c)) = (
        state
            .controls
            .iter()
            .find(|c| c.target == ControlTarget::HeightMinus),
        state
            .controls
            .iter()
            .find(|c| c.target == ControlTarget::HeightPlus),
    ) {
        SelectObject(mem_dc, ui_font);
        SetTextColor(mem_dc, COL_TEXT_MUTED);
        let mut lbl_rc = RECT {
            left: minus_c.rect.left - scale(40, state.dpi),
            top: minus_c.rect.top,
            right: minus_c.rect.left - scale(4, state.dpi),
            bottom: minus_c.rect.bottom,
        };
        let lbl_w = to_wide("高度");
        DrawTextW(
            mem_dc,
            lbl_w.as_ptr(),
            -1,
            &mut lbl_rc,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );

        SelectObject(mem_dc, info_font);
        SetTextColor(mem_dc, COL_TEXT_VALUE);
        let mut val_rc = RECT {
            left: minus_c.rect.right,
            top: minus_c.rect.top,
            right: plus_c.rect.left,
            bottom: minus_c.rect.bottom,
        };
        let val_w = to_wide(&format!("{}px", state.hot_zone_px));
        DrawTextW(
            mem_dc,
            val_w.as_ptr(),
            -1,
            &mut val_rc,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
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
