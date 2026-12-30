use crate::config::{format_pct_value, Config, HorizontalPos, Theme};
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, GetSystemMetrics,
    LoadImageW, PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, HMENU, IMAGE_ICON,
    LR_DEFAULTCOLOR, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, SM_CXSMICON, SM_CYSMICON,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_NULL,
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
pub const ID_SETTINGS: usize = 1015;
pub const ID_CHECK_UPDATE: usize = 1016;
pub const ID_RESTART: usize = 1017;
pub const ID_WIDTH_24: usize = 1010;
pub const ID_WIDTH_35: usize = 1011;
pub const ID_WIDTH_50: usize = 1012;
pub const ID_WIDTH_58: usize = 1018;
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

            let tip = to_wide("TopPeek - 顶部悬停网页面板");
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

    /// 托盘气泡提示（系统通知区信息气泡）。
    pub fn show_balloon(&self, title: &str, body: &str) {
        if !self.added {
            return;
        }
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_INFO;
            nid.dwInfoFlags = NIIF_INFO;
            let t = to_wide(title);
            let t_len = t.len().saturating_sub(1).min(nid.szInfoTitle.len() - 1);
            nid.szInfoTitle[..t_len].copy_from_slice(&t[..t_len]);
            let b = to_wide(body);
            let b_len = b.len().saturating_sub(1).min(nid.szInfo.len() - 1);
            nid.szInfo[..b_len].copy_from_slice(&b[..b_len]);
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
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
            AppendMenuW(menu, MF_STRING, ID_SETTINGS, to_wide("设置...").as_ptr());
            AppendMenuW(
                menu,
                MF_STRING,
                ID_CHECK_UPDATE,
                to_wide("检查更新...").as_ptr(),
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
            AppendMenuW(menu, MF_STRING, ID_RESTART, to_wide("重启软件").as_ptr());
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
            (ID_WIDTH_58, "适中 (58%)", 58),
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
    unsafe {
        // Reuse icon resource id 1 embedded from assets/app.ico (see build.rs) so
        // the notification area shows the same artwork as Explorer and Task Manager.
        let icon = LoadImageW(
            GetModuleHandleW(null_mut()),
            // MAKEINTRESOURCEW(1): ordinal resource id 1.
            std::ptr::without_provenance::<u16>(1),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        );
        if icon.is_null() {
            None
        } else {
            Some(icon)
        }
    }
}
