use crate::config::{resolve_dimension, Config, HorizontalPos};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GWL_STYLE, WS_CAPTION,
};

#[derive(Debug, Clone, Copy)]
pub struct MonitorInfo {
    pub handle: HMONITOR,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub work_left: i32,
    pub work_top: i32,
    pub work_right: i32,
    pub work_bottom: i32,
    pub dpi: u32,
}

impl MonitorInfo {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(1)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(1)
    }

    pub fn dip_to_px(&self, dip: i32) -> i32 {
        ((dip as f64) * (self.dpi as f64 / 96.0)).round() as i32
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PanelGeometry {
    pub vis_x: i32,
    pub vis_y: i32,
    pub vis_w: i32,
    pub vis_h: i32,
    pub tab_bar_h: i32,
    pub web_h: i32,
    pub titlebar_crop_px: i32,
    pub dpi: u32,
    pub width_pct: i32,
}

pub fn primary_monitor() -> MonitorInfo {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return MonitorInfo {
                handle: hmon,
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
                work_left: 0,
                work_top: 0,
                work_right: 1920,
                work_bottom: 1032,
                dpi: 96,
            };
        }

        let mut dx = 96u32;
        let mut dy = 96u32;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) != 0 || dx == 0 {
            dx = 96;
        }

        MonitorInfo {
            handle: hmon,
            left: mi.rcMonitor.left,
            top: mi.rcMonitor.top,
            right: mi.rcMonitor.right,
            bottom: mi.rcMonitor.bottom,
            work_left: mi.rcWork.left,
            work_top: mi.rcWork.top,
            work_right: mi.rcWork.right,
            work_bottom: mi.rcWork.bottom,
            dpi: dx,
        }
    }
}

pub fn compute_geometry(mon: &MonitorInfo, cfg: &Config) -> PanelGeometry {
    let mon_w = mon.width();
    let mon_h = mon.height();

    let min_w = ((mon_w as f32) * 0.16).round().max(360.0) as i32;
    let raw_w = resolve_dimension(cfg.width, mon_w, 55.0);
    let vis_w = raw_w.clamp(min_w.min(mon_w), mon_w);
    let vis_h = resolve_dimension(cfg.height, mon_h, 72.0);
    let raw_x = match cfg.pos_x {
        HorizontalPos::Left => mon.left,
        HorizontalPos::Center => mon.left + (mon_w - vis_w) / 2,
        HorizontalPos::Right => mon.right - vis_w,
        HorizontalPos::Percent(p) => mon.left + ((mon_w as f32) * (p / 100.0)).round() as i32,
        HorizontalPos::Pixels(px) => mon.left + px,
    };
    let vis_x = raw_x.clamp(mon.left, (mon.right - vis_w).max(mon.left));
    let vis_y = mon.top;
    let width_pct = ((vis_w as f32 / mon_w as f32) * 100.0)
        .round()
        .clamp(1.0, 100.0) as i32;

    let tab_bar_h = if cfg.tab_bar_height_dip > 0 {
        mon.dip_to_px(cfg.tab_bar_height_dip).clamp(24, 96)
    } else {
        0
    };
    let web_h = (vis_h - tab_bar_h).max(160);
    let actual_vis_h = web_h + tab_bar_h;
    let titlebar_crop_px = mon.dip_to_px(cfg.titlebar_crop_dip).max(0);

    PanelGeometry {
        vis_x,
        vis_y,
        vis_w,
        vis_h: actual_vis_h,
        tab_bar_h,
        web_h,
        titlebar_crop_px,
        dpi: mon.dpi,
        width_pct,
    }
}

pub fn is_in_hot_zone(
    pt: POINT,
    mon: &MonitorInfo,
    hot_zone_px: i32,
    start_pct: f32,
    end_pct: f32,
) -> bool {
    let x_start = mon.left + ((mon.width() as f32) * (start_pct / 100.0)).round() as i32;
    let x_end = mon.left + ((mon.width() as f32) * (end_pct / 100.0)).round() as i32;
    pt.x >= x_start && pt.x < x_end && pt.y >= mon.top && pt.y < mon.top + hot_zone_px
}

pub fn is_in_panel_area(pt: POINT, geom: &PanelGeometry, bottom_tolerance_px: i32) -> bool {
    pt.x >= geom.vis_x
        && pt.x < geom.vis_x + geom.vis_w
        && pt.y >= geom.vis_y
        && pt.y < geom.vis_y + geom.vis_h + bottom_tolerance_px
}

pub fn is_fullscreen_active(mon: &MonitorInfo, ignored_hwnds: &[HWND]) -> bool {
    unsafe {
        let mut quns = 0;
        if SHQueryUserNotificationState(&mut quns) == 0
            && (quns == QUNS_RUNNING_D3D_FULL_SCREEN
                || quns == QUNS_PRESENTATION_MODE
                || quns == QUNS_BUSY)
        {
            return true;
        }

        let fg = GetForegroundWindow();
        if fg.is_null() {
            return false;
        }
        if ignored_hwnds
            .iter()
            .any(|&h| crate::edge::is_owned_by_edge(fg, h))
        {
            return false;
        }

        let mut class_buf = [0u16; 64];
        let len = GetClassNameW(fg, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
            if matches!(
                class_name.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
        }

        let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if fg_mon != mon.handle {
            return false;
        }

        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(fg, &mut rect) == 0 {
            return false;
        }

        let covers_monitor = rect.left <= mon.left
            && rect.top <= mon.top
            && rect.right >= mon.right
            && rect.bottom >= mon.bottom;

        if !covers_monitor {
            return false;
        }

        // Normal maximized windows fit within work area (leaving taskbar visible) and carry WS_CAPTION.
        // Fullscreen games or F11/video fullscreen either strip WS_CAPTION or cover the taskbar area.
        let style = GetWindowLongPtrW(fg, GWL_STYLE) as u32;
        let has_caption = (style & WS_CAPTION) == WS_CAPTION;
        let taskbar_exists = mon.bottom > mon.work_bottom
            || mon.right > mon.work_right
            || mon.left < mon.work_left
            || mon.top < mon.work_top;

        !has_caption || taskbar_exists
    }
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_monitor(dpi: u32) -> MonitorInfo {
        MonitorInfo {
            handle: std::ptr::null_mut(),
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
            work_left: 0,
            work_top: 0,
            work_right: 2560,
            work_bottom: 1392,
            dpi,
        }
    }

    #[test]
    fn geometry_scales_with_dpi() {
        let mon_100 = sample_monitor(96);
        let mon_150 = sample_monitor(144);
        let cfg = Config::default();

        let g100 = compute_geometry(&mon_100, &cfg);
        let g150 = compute_geometry(&mon_150, &cfg);

        assert_eq!(g100.titlebar_crop_px, 36);
        assert_eq!(g150.titlebar_crop_px, 54);
        assert_eq!(g100.tab_bar_h, 40);
        assert_eq!(g150.tab_bar_h, 60);
        assert_eq!(g100.width_pct, 55);
        assert_eq!(g100.vis_w, 1408);
        assert_eq!(g100.vis_x, (2560 - 1408) / 2);
        assert_eq!(g100.vis_h, g100.web_h + g100.tab_bar_h);
    }

    #[test]
    fn horizontal_positions_and_clamping_work() {
        let mon = sample_monitor(96);
        let mut cfg = Config {
            width: crate::config::Dimension::Percent(25.0),
            ..Config::default()
        };

        cfg.pos_x = HorizontalPos::Left;
        let gl = compute_geometry(&mon, &cfg);
        assert_eq!(gl.vis_w, 640);
        assert_eq!(gl.vis_x, 0);
        assert_eq!(gl.width_pct, 25);

        cfg.pos_x = HorizontalPos::Center;
        let gc = compute_geometry(&mon, &cfg);
        assert_eq!(gc.vis_x, 960);

        cfg.pos_x = HorizontalPos::Right;
        let gr = compute_geometry(&mon, &cfg);
        assert_eq!(gr.vis_x, 1920);

        cfg.pos_x = HorizontalPos::Percent(60.0);
        let gp = compute_geometry(&mon, &cfg);
        assert_eq!(gp.vis_x, 1536);

        cfg.pos_x = HorizontalPos::Percent(90.0);
        let gclamped = compute_geometry(&mon, &cfg);
        assert_eq!(gclamped.vis_x, 1920);
    }

    #[test]
    fn hot_zone_and_panel_bounds_work() {
        let mon = sample_monitor(96);
        let cfg = Config::default();
        let geom = compute_geometry(&mon, &cfg);

        // Rightmost 1/4 of 2560px is [1920, 2560)
        assert!(!is_in_hot_zone(
            POINT { x: 100, y: 0 },
            &mon,
            2,
            75.0,
            100.0
        ));
        assert!(!is_in_hot_zone(
            POINT { x: 1919, y: 0 },
            &mon,
            2,
            75.0,
            100.0
        ));
        assert!(is_in_hot_zone(
            POINT { x: 1920, y: 0 },
            &mon,
            2,
            75.0,
            100.0
        ));
        assert!(is_in_hot_zone(
            POINT { x: 2559, y: 1 },
            &mon,
            2,
            75.0,
            100.0
        ));
        assert!(!is_in_hot_zone(
            POINT { x: 2559, y: 2 },
            &mon,
            2,
            75.0,
            100.0
        ));

        assert!(is_in_panel_area(
            POINT {
                x: geom.vis_x + 100,
                y: geom.vis_h + 5
            },
            &geom,
            8
        ));
        assert!(!is_in_panel_area(
            POINT {
                x: geom.vis_x + 100,
                y: geom.vis_h + 8
            },
            &geom,
            8
        ));
        assert!(!is_in_panel_area(POINT { x: 500, y: 200 }, &geom, 8));
    }

    #[test]
    fn animation_curves_match_endpoints() {
        assert!((ease_out_cubic(0.0) - 0.0).abs() < 1e-6);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-6);
        assert!((ease_out_cubic(-1.0) - 0.0).abs() < 1e-6);
        assert!((ease_out_cubic(2.0) - 1.0).abs() < 1e-6);
        assert!((ease_out_cubic(0.25) - 0.578125).abs() < 1e-6);
    }
}
