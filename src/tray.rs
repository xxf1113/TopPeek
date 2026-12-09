use crate::config::{format_pct_value, Config, HorizontalPos, Theme};
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, HMENU, ICONINFO, MF_CHECKED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP,
    WM_NULL,
};

pub const WM_APP_TRAY: u32 = WM_APP + 1;

pub const ID_TOGGLE: usize = 1001;
pub const ID_REFRESH: usize = 1002;
pub const ID_PIN: usize = 1003;
pub const ID_PAUSE: usize = 1004;
pub const ID_OPEN_CONFIG: usize = 1005;
pub const ID_RELOAD_CONFIG: usize = 1006;
pub const ID_EXIT: usize = 1007;
pub const ID_EDIT_HOTZONE: usize = 1008;
pub const ID_TOGGLE_THEME: usize = 1009;
pub const ID_WIDTH_24: usize = 1010;
pub const ID_WIDTH_35: usize = 1011;
pub const ID_WIDTH_50: usize = 1012;
pub const ID_WIDTH_75: usize = 1013;
pub const ID_WIDTH_100: usize = 1014;
pub const ID_POS_RIGHT: usize = 1020;
pub const ID_POS_CENTER: usize = 1021;
pub const ID_POS_LEFT: usize = 1022;
pub const ID_SITE_BASE: usize = 2000;

pub struct TrayIcon {
    hwnd: HWND,
    icon: HICON,
    added: bool,
}

impl TrayIcon {
    pub fn create(controller_hwnd: HWND) -> Option<Self> {
        let icon = create_tray_hicon()?;
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = controller_hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_APP_TRAY;
            nid.hIcon = icon;

            let tip = to_wide("TopHoverPanel - 顶部悬停网页面板");
            let copy_len = tip.len().min(nid.szTip.len());
            nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);

            let ok = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
            if !ok {
                DestroyIcon(icon);
                return None;
            }

            Some(Self {
                hwnd: controller_hwnd,
                icon,
                added: true,
            })
        }
    }

    pub fn show_context_menu(
        &self,
        cfg: &Config,
        active_site: usize,
        pinned: bool,
        paused: bool,
        width_pct: i32,
    ) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }

            let hk_label = cfg
                .toggle_hotkey
                .as_ref()
                .map(|h| format!("显示 / 隐藏面板 ({})", h.display))
                .unwrap_or_else(|| "显示 / 隐藏面板".to_string());
            AppendMenuW(menu, MF_STRING, ID_TOGGLE, to_wide(&hk_label).as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());

            for (idx, site) in cfg.sites.iter().enumerate() {
                let flags = if idx == active_site {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                AppendMenuW(
                    menu,
                    flags,
                    ID_SITE_BASE + idx,
                    to_wide(&site.name).as_ptr(),
                );
            }

            AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
            AppendMenuW(
                menu,
                MF_STRING,
                ID_REFRESH,
                to_wide("刷新当前网页").as_ptr(),
            );
            AppendMenuW(
                menu,
                if pinned {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                },
                ID_PIN,
                to_wide("固定面板 (不自动收起)").as_ptr(),
            );
            AppendMenuW(
                menu,
                if paused {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                },
                ID_PAUSE,
                to_wide("暂停顶部热区触发").as_ptr(),
            );
            let hz_label = format!(
                "调节触发区域... ({}%~{}%, {}px)",
                format_pct_value(cfg.hot_zone_start_pct),
                format_pct_value(cfg.hot_zone_end_pct),
                cfg.hot_zone_px
            );
            AppendMenuW(
                menu,
                MF_STRING,
                ID_EDIT_HOTZONE,
                to_wide(&hz_label).as_ptr(),
            );
            AppendMenuW(
                menu,
                if cfg.theme == Theme::Light {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                },
                ID_TOGGLE_THEME,
                to_wide("浅色主题 (Win11 卡片风)").as_ptr(),
            );

            append_width_pos_submenu(menu, cfg, width_pct);

            AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
            AppendMenuW(
                menu,
                MF_STRING,
                ID_OPEN_CONFIG,
                to_wide("编辑配置文件 (config.ini)").as_ptr(),
            );
            AppendMenuW(
                menu,
                MF_STRING,
                ID_RELOAD_CONFIG,
                to_wide("重新加载配置").as_ptr(),
            );

            AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
            AppendMenuW(menu, MF_STRING, ID_EXIT, to_wide("退出").as_ptr());

            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);

            SetForegroundWindow(self.hwnd);
            TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                null_mut(),
            );
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }
    }
}

pub fn append_width_pos_submenu(parent: HMENU, cfg: &Config, width_pct: i32) {
    unsafe {
        let sub = CreatePopupMenu();
        if sub.is_null() {
            return;
        }
        for (id, label, pct) in [
            (ID_WIDTH_24, "窄卡片 (24%)", 24),
            (ID_WIDTH_35, "较窄 (35%)", 35),
            (ID_WIDTH_50, "半屏 (50%)", 50),
            (ID_WIDTH_75, "较宽 (75%)", 75),
            (ID_WIDTH_100, "全屏宽 (100%)", 100),
        ] {
            let flags = if (width_pct - pct).abs() <= 2 {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            AppendMenuW(sub, flags, id, to_wide(label).as_ptr());
        }
        AppendMenuW(sub, MF_SEPARATOR, 0, null_mut());
        for (id, label, pos) in [
            (ID_POS_RIGHT, "贴靠右上角", HorizontalPos::Right),
            (ID_POS_CENTER, "水平居中", HorizontalPos::Center),
            (ID_POS_LEFT, "贴靠左上角", HorizontalPos::Left),
        ] {
            let flags = if cfg.pos_x == pos {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            AppendMenuW(sub, flags, id, to_wide(label).as_ptr());
        }
        AppendMenuW(
            parent,
            MF_POPUP,
            sub as usize,
            to_wide(&format!("面板宽度与位置 ({}%)", width_pct)).as_ptr(),
        );
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            if self.added {
                let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = self.hwnd;
                nid.uID = 1;
                Shell_NotifyIconW(NIM_DELETE, &nid);
                self.added = false;
            }
            if !self.icon.is_null() {
                DestroyIcon(self.icon);
                self.icon = null_mut();
            }
        }
    }
}

fn create_tray_hicon() -> Option<HICON> {
    const SIZE: i32 = 32;
    unsafe {
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = SIZE;
        bmi.bmiHeader.biHeight = -SIZE;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let hdc = CreateCompatibleDC(null_mut());
        if hdc.is_null() {
            return None;
        }

        let mut bits_ptr: *mut core::ffi::c_void = null_mut();
        let color_bmp = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, null_mut(), 0);
        DeleteDC(hdc);

        if color_bmp.is_null() || bits_ptr.is_null() {
            if !color_bmp.is_null() {
                DeleteObject(color_bmp);
            }
            return None;
        }

        let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u32, (SIZE * SIZE) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let idx = (y * SIZE + x) as usize;
                let dx = (x as f32 - 15.5).abs();
                let dy = (y as f32 - 15.5).abs();
                let inside = rounded_box_alpha(dx, dy, 14.0, 6.0);

                if inside <= 0.0 {
                    pixels[idx] = 0;
                    continue;
                }

                // Deep blue gradient background
                let t = y as f32 / (SIZE - 1) as f32;
                let mut r = (37.0 * (1.0 - t) + 29.0 * t) as u8;
                let mut g = (99.0 * (1.0 - t) + 78.0 * t) as u8;
                let mut b = (235.0 * (1.0 - t) + 216.0 * t) as u8;

                // Top hover bar glyph + down-panel accent
                let is_top_bar = (6..=9).contains(&y) && (7..=24).contains(&x);
                let is_panel_frame = ((12..=24).contains(&y) && (x == 8 || x == 23))
                    || (y == 24 && (8..=23).contains(&x));
                let is_chevron = ((y - 16).abs() <= 2 && (x - 16).abs() == (18 - y))
                    || (y == 19 && (x == 15 || x == 16));

                if is_top_bar || is_panel_frame || is_chevron {
                    r = 248;
                    g = 250;
                    b = 252;
                }

                let a = (inside * 255.0).round().clamp(0.0, 255.0) as u32;
                pixels[idx] = (a << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            }
        }

        let mask_bmp = CreateBitmap(SIZE, SIZE, 1, 1, null_mut());
        let ii = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let hicon = CreateIconIndirect(&ii);

        DeleteObject(color_bmp);
        if !mask_bmp.is_null() {
            DeleteObject(mask_bmp);
        }

        if hicon.is_null() {
            None
        } else {
            Some(hicon)
        }
    }
}

fn rounded_box_alpha(abs_x: f32, abs_y: f32, half_extent: f32, radius: f32) -> f32 {
    let qx = (abs_x - (half_extent - radius)).max(0.0);
    let qy = (abs_y - (half_extent - radius)).max(0.0);
    let dist = (qx * qx + qy * qy).sqrt() - radius;
    (0.5 - dist).clamp(0.0, 1.0)
}
