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
