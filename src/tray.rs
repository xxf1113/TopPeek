use crate::config::{format_pct_value, Config, HorizontalPos, Theme, ThemePref};
use crate::context_menu::{self, MenuIcon, MenuItem, QuickAction};
use crate::tabbar::to_wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetCursorPos, GetSystemMetrics, LoadImageW, HICON, IMAGE_ICON, LR_DEFAULTCOLOR,
    SM_CXSMICON, SM_CYSMICON, WM_APP,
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
pub const ID_WIDTH_60: usize = 1018;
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
    unsafe fn build_base_nid(controller_hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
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
        nid
    }

    pub fn create(controller_hwnd: HWND) -> Option<Self> {
        let icon = create_tray_hicon()?;
        unsafe {
            let nid = Self::build_base_nid(controller_hwnd, icon);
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

    pub fn is_added(&self) -> bool {
        self.added
    }

    /// 响应 Explorer 重启（`TaskbarCreated`）或异常丢失时重新注册托盘图标。
    pub fn recreate(&mut self) -> bool {
        if self.hwnd.is_null() || self.icon.is_null() {
            return false;
        }
        unsafe {
            let nid = Self::build_base_nid(self.hwnd, self.icon);
            let ok = Shell_NotifyIconW(NIM_ADD, &nid) != 0
                || Shell_NotifyIconW(NIM_MODIFY, &nid) != 0;
            self.added = ok;
            ok
        }
    }

    /// 轻量探测托盘图标是否仍被 Shell 持有，若已丢失则自动重新添加。
    pub fn ensure_alive(&mut self) -> bool {
        if self.hwnd.is_null() || self.icon.is_null() {
            return false;
        }
        unsafe {
            let nid = Self::build_base_nid(self.hwnd, self.icon);
            if self.added && Shell_NotifyIconW(NIM_MODIFY, &nid) != 0 {
                return true;
            }
            self.recreate()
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
        fallback_dpi: u32,
    ) -> Option<usize> {
        let mut pt: POINT = unsafe { std::mem::zeroed() };
        unsafe {
            GetCursorPos(&mut pt);
        }
        let dpi = monitor_dpi_at(pt, fallback_dpi);

        let quick_actions = vec![
            QuickAction {
                id: ID_TOGGLE,
                icon: MenuIcon::PanelToggle,
                label: "显隐".to_string(),
                enabled: true,
                active: false,
            },
            QuickAction {
                id: ID_PIN,
                icon: MenuIcon::Pin,
                label: if pinned { "已置顶" } else { "置顶" }.to_string(),
                enabled: true,
                active: pinned,
            },
            QuickAction {
                id: ID_PAUSE,
                icon: MenuIcon::Pause,
                label: if paused { "已暂停" } else { "暂停" }.to_string(),
                enabled: true,
                active: paused,
            },
            QuickAction {
                id: ID_SETTINGS,
                icon: MenuIcon::Settings,
                label: "设置".to_string(),
                enabled: true,
                active: false,
            },
        ];

        let mut items: Vec<MenuItem> = Vec::new();

        // 切换站点二级菜单（收拢避免托盘菜单过长）
        let site_items: Vec<MenuItem> = cfg
            .sites
            .iter()
            .enumerate()
            .map(|(idx, site)| MenuItem::Action {
                id: ID_SITE_BASE + idx,
                icon: None,
                label: site.name.clone(),
                badge: site.hotkey.as_ref().map(|h| h.display.clone()),
                enabled: true,
                danger: false,
                checked: idx == active_site,
            })
            .collect();
        let active_name = cfg
            .sites
            .get(active_site)
            .map(|s| s.name.clone());
        items.push(MenuItem::Submenu {
            icon: Some(MenuIcon::Globe),
            label: "切换站点".to_string(),
            badge: active_name,
            items: site_items,
        });

        items.push(MenuItem::Action {
            id: ID_REFRESH,
            icon: Some(MenuIcon::Refresh),
            label: "刷新当前网页".to_string(),
            badge: Some("F5".to_string()),
            enabled: true,
            danger: false,
            checked: false,
        });

        items.push(MenuItem::Separator);

        let pos_short = match cfg.pos_x {
            HorizontalPos::Left => "居左",
            HorizontalPos::Center => "居中",
            HorizontalPos::Right => "居右",
            _ => "自定义",
        };
        let mut layout_sub: Vec<MenuItem> = Vec::new();
        for (id, label, pct) in [
            (ID_WIDTH_24, "窄卡片 (24%)", 24),
            (ID_WIDTH_35, "较窄 (35%)", 35),
            (ID_WIDTH_50, "半屏 (50%)", 50),
            (ID_WIDTH_60, "适中 (60%)", 60),
            (ID_WIDTH_75, "较宽 (75%)", 75),
            (ID_WIDTH_100, "全屏宽 (100%)", 100),
        ] {
            layout_sub.push(MenuItem::Action {
                id,
                icon: None,
                label: label.to_string(),
                badge: None,
                enabled: true,
                danger: false,
                checked: (width_pct - pct).abs() <= 2,
            });
        }
        layout_sub.push(MenuItem::Separator);
        for (id, label, pos) in [
            (ID_POS_RIGHT, "贴靠右上角", HorizontalPos::Right),
            (ID_POS_CENTER, "水平居中", HorizontalPos::Center),
            (ID_POS_LEFT, "贴靠左上角", HorizontalPos::Left),
        ] {
            layout_sub.push(MenuItem::Action {
                id,
                icon: None,
                label: label.to_string(),
                badge: None,
                enabled: true,
                danger: false,
                checked: cfg.pos_x == pos,
            });
        }
        items.push(MenuItem::Submenu {
            icon: Some(MenuIcon::Layout),
            label: "面板宽度与位置".to_string(),
            badge: Some(format!("{}% · {}", width_pct, pos_short)),
            items: layout_sub,
        });

        let hz_badge = format!(
            "{}%~{}%",
            format_pct_value(cfg.hot_zone_start_pct),
            format_pct_value(cfg.hot_zone_end_pct)
        );
        items.push(MenuItem::Action {
            id: ID_EDIT_HOTZONE,
            icon: Some(MenuIcon::Target),
            label: "调节触发区域...".to_string(),
            badge: Some(hz_badge),
            enabled: true,
            danger: false,
            checked: false,
        });

        let (theme_icon, theme_label, theme_badge) = match cfg.theme_pref {
            ThemePref::Light => (MenuIcon::Moon, "切换主题（深色 / 跟随系统）", "浅色"),
            ThemePref::Dark => (MenuIcon::Monitor, "切换主题（跟随系统）", "深色"),
            ThemePref::System => (
                MenuIcon::Sun,
                "切换主题（浅色）",
                if cfg.theme == Theme::Dark {
                    "跟随系统 · 深"
                } else {
                    "跟随系统 · 浅"
                },
            ),
        };
        items.push(MenuItem::Action {
            id: ID_TOGGLE_THEME,
            icon: Some(theme_icon),
            label: theme_label.to_string(),
            badge: Some(theme_badge.to_string()),
            enabled: true,
            danger: false,
            checked: false,
        });

        items.push(MenuItem::Separator);

        items.push(MenuItem::Action {
            id: ID_CHECK_UPDATE,
            icon: Some(MenuIcon::Download),
            label: "检查更新...".to_string(),
            badge: Some(format!("v{}", env!("CARGO_PKG_VERSION"))),
            enabled: true,
            danger: false,
            checked: false,
        });

        items.push(MenuItem::Submenu {
            icon: Some(MenuIcon::FileText),
            label: "配置文件".to_string(),
            badge: None,
            items: vec![
                MenuItem::Action {
                    id: ID_OPEN_CONFIG,
                    icon: Some(MenuIcon::Edit),
                    label: "编辑 config.ini".to_string(),
                    badge: None,
                    enabled: true,
                    danger: false,
                    checked: false,
                },
                MenuItem::Action {
                    id: ID_RELOAD_CONFIG,
                    icon: Some(MenuIcon::Refresh),
                    label: "重新加载配置".to_string(),
                    badge: None,
                    enabled: true,
                    danger: false,
                    checked: false,
                },
            ],
        });

        items.push(MenuItem::Separator);

        items.push(MenuItem::Action {
            id: ID_RESTART,
            icon: Some(MenuIcon::Refresh),
            label: "重启软件".to_string(),
            badge: None,
            enabled: true,
            danger: false,
            checked: false,
        });

        items.push(MenuItem::Action {
            id: ID_EXIT,
            icon: Some(MenuIcon::Power),
            label: "退出 TopPeek".to_string(),
            badge: None,
            enabled: true,
            danger: true,
            checked: false,
        });

        context_menu::show_context_menu(
            self.hwnd,
            pt.x,
            pt.y,
            quick_actions,
            items,
            dpi,
            cfg.theme,
        )
    }
}

fn monitor_dpi_at(pt: POINT, fallback_dpi: u32) -> u32 {
    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        if !hmon.is_null() {
            let mut dx = 0u32;
            let mut dy = 0u32;
            if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx >= 72 {
                return dx;
            }
        }
        fallback_dpi.max(96)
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
