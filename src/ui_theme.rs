//! 共享 UI 设计令牌与通用字体/DWM 辅助函数（零外部依赖）。

use crate::config::Theme;
use crate::tabbar::to_wide;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS, FW_BOLD, FW_NORMAL,
    HFONT, OUT_DEFAULT_PRECIS,
};

/// Win7+ 自然字距 ClearType（高分屏中文微软雅黑锐利度显著优于 CLEARTYPE_QUALITY=5）。
pub const CLEARTYPE_NATURAL_QUALITY: u32 = 6;

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// 跨模块共享的 Notion / Linear 极简语义色板（COLORREF / ARGB 统一源）。
#[derive(Clone, Copy)]
pub struct UiPalette {
    pub bg: u32,
    pub surface: u32,
    pub hover: u32,
    pub selected: u32,
    pub border: u32,
    pub border_bgr: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub accent_fg: u32,
    pub active_bg: u32,
    pub active_fg: u32,
    pub danger: u32,
    pub danger_hover: u32,
    pub loading_bar_argb: u32,
    pub loading_glow_argb: u32,
}

pub const LIGHT_UI_PALETTE: UiPalette = UiPalette {
    bg: rgb(247, 247, 245),
    surface: rgb(255, 255, 255),
    hover: rgb(239, 239, 236),
    selected: rgb(233, 233, 229),
    border: rgb(232, 232, 229),
    border_bgr: 0x00E5_E8E8,
    text: rgb(25, 25, 25),
    muted: rgb(96, 96, 92),
    accent: rgb(25, 25, 25),
    accent_fg: rgb(255, 255, 255),
    active_bg: rgb(232, 240, 254),
    active_fg: rgb(26, 115, 232),
    danger: rgb(212, 76, 71),
    danger_hover: rgb(252, 236, 236),
    loading_bar_argb: argb(0xFF, 0x25, 0x63, 0xEB),
    loading_glow_argb: argb(0x5A, 0x3B, 0x82, 0xF6),
};

pub const DARK_UI_PALETTE: UiPalette = UiPalette {
    bg: rgb(22, 23, 26),
    surface: rgb(28, 30, 34),
    hover: rgb(44, 48, 57),
    selected: rgb(52, 56, 66),
    border: rgb(46, 49, 56),
    border_bgr: 0x0038_312E,
    text: rgb(240, 241, 244),
    muted: rgb(156, 161, 172),
    accent: rgb(238, 240, 244),
    accent_fg: rgb(20, 21, 24),
    active_bg: rgb(35, 48, 70),
    active_fg: rgb(122, 178, 255),
    danger: rgb(242, 109, 104),
    danger_hover: rgb(56, 35, 38),
    loading_bar_argb: argb(0xFF, 0x60, 0xA5, 0xFA),
    loading_glow_argb: argb(0x66, 0x38, 0xBD, 0xF8),
};

pub const fn ui_palette(theme: Theme) -> UiPalette {
    match theme {
        Theme::Light => LIGHT_UI_PALETTE,
        Theme::Dark => DARK_UI_PALETTE,
    }
}

pub const fn scale_dip(dip: i32, dpi: u32) -> i32 {
    ((dip as i64 * dpi as i64 + 48) / 96) as i32
}

/// 创建统一风格的 `"Microsoft YaHei UI"` 界面字体（真实字重 + 自然字距 ClearType）。
pub unsafe fn create_ui_font(dpi: u32, size_dip: i32, bold: bool) -> HFONT {
    let height = -scale_dip(size_dip, dpi);
    let face = to_wide("Microsoft YaHei UI");
    CreateFontW(
        height,
        0,
        0,
        0,
        if bold {
            FW_BOLD as i32
        } else {
            FW_NORMAL as i32
        },
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_NATURAL_QUALITY,
        (DEFAULT_PITCH | FF_SWISS) as u32,
        face.as_ptr(),
    )
}

/// 为弹出/卡片窗口应用统一的 Win11 圆角、深浅色标题栏与 1px 主题边框色。
pub unsafe fn apply_rounded_dwm_frame(hwnd: HWND, theme: Theme, border_bgr: u32) {
    let dark_mode: i32 = i32::from(matches!(theme, Theme::Dark));
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark_mode as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let corner_pref: i32 = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        &corner_pref as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR as u32,
        &border_bgr as *const u32 as *const _,
        std::mem::size_of::<u32>() as u32,
    );
}
