# TopPeek

English | [简体中文](README.zh-CN.md)

A lightweight Windows 11 top-hover web panel written in pure Rust + native Win32 (`< 1 MB` single executable) that natively reuses your local Microsoft Edge login state, cookies, extensions, and autofill — no re-login required.

## Features

- **Native Edge Login State Reuse**: Hosts real Microsoft Edge `--app` windows directly so all sessions, cookies, and extensions are shared seamlessly with your everyday Edge browser.
- **Borderless Portrait Card**: Defaults to a tall, compact vertical card (`24%` width × `72%` height, anchored top-right) styled with Windows 11 rounded corners, `1px` `#D8DEE6` border, and a seamless `#F3F5F8` light top control bar (dark theme optional via `[Appearance] Theme = dark`).
- **Ultra-Lightweight Footprint**: Pure Rust Win32 message loop + 50ms lightweight polling — no Electron, Tauri, or extra WebView2 host overhead (~0% idle CPU).
- **Minimalist Top Switcher Bar**:
  - Segmented pill switcher across **Muse / ChatGPT / Gemini** (`Tab` / `Shift+Tab` cycling supported), draggable tabs to reorder, and right-click menu to add/edit/delete URLs, adjust the trigger zone, or pick width/position presets.
  - Drag the empty bar space to reposition horizontally, and drag the left/right grips or window borders to resize freely (persisted automatically to `config.ini`).
  - Anti-aliased GDI+ vector icons grouped cleanly into Page/Pin (`↻`, Pin) and Window controls (`−`, `+`, `×`) with native Win32 tooltips.
- **Anti-Misclick & Fullscreen Avoidance**: Triggers only on the rightmost quarter (`75%`–`100%`) of the top screen edge after a 200ms hover, slides smoothly at monitor refresh rate via DWM VSync, automatically focuses the webpage's main input box on reveal/switch, and pauses when a fullscreen game or video is active.
- **Visual Trigger Zone Editor**: Right-click the top switcher bar or the tray icon and choose **Adjust Trigger Zone...** (`调节触发区域...`) to interactively drag the horizontal trigger range (`HotZoneStartPct`–`HotZoneEndPct`), adjust trigger thickness (`HotZonePx` via mouse wheel or `−`/`+`), or pick presets (`右上 1/4`, `右上 1/2`, `顶部居中`, `整条顶部`, `跟随面板`) directly on the top screen edge (persisted automatically to `config.ini`).
- **System Tray & Global Hotkey**: Toggle visibility anytime with `Ctrl+Alt+Space`, press `Esc` while the panel is open and focused (or hovering the top bar) to hide it immediately, switch sites, pin, pause triggers, choose width/position presets, or edit and hot-reload `config.ini` from the tray menu.

## Quick Start

1. Download `TopHoverPanel.exe` (or the `.zip` archive) from [Releases](https://github.com/xxf1113/TopPeek/releases) and place it in any folder.
2. Double-click `TopHoverPanel.exe` (it runs quietly in the system tray, auto-creates a default `config.ini` on first launch, and preloads the first site in the background).
3. Move your cursor to the **top-right quarter of your primary monitor's top edge** and hold for ~200ms to slide the panel down smoothly; move away for ~300ms to slide it back out of view.
4. Edit `[Sites]` in `config.ini` to customize your sites (e.g., **Muse**, **ChatGPT**, **Gemini**), then right-click the tray icon → **Reload Config**.

## Configuration (`config.ini`)

| Section | Key | Default | Description |
|---|---|---|---|
| `Panel` | `Height` | `72%` | Total panel height (`72%`, `Full`, or pixels like `900`) |
| `Panel` | `Width` | `24%` | Panel width (`Full`, percentage like `24%`, or pixels; min `16%` / `360px`; saved automatically on resize) |
| `Panel` | `PosX` | `Right` | Horizontal position when width < `Full`: `Right`, `Center`, `Left`, or percentage (e.g., `70%`); updated on drag |
| `Panel` | `TitleBarCropDip` | `36` | Edge App titlebar vertical crop offset in DIPs (DPI-scaled; `0` keeps the native titlebar) |
| `Panel` | `TabBarHeightDip` | `40` | Top switcher bar height in DIPs (`40` matches the Win11 light bar; `0` hides the bar) |
| `Appearance` | `Theme` | `light` | UI theme: `light` (Win11 light native card, default) or `dark` |
| `Sites` | `1`, `2`, ... | Muse / ChatGPT / Gemini | Site list in `Name\|URL` format; each site preserves its own live page state |
| `Trigger` | `HotZonePx` | `2` | Top edge trigger band height in physical pixels (visual editor or `1`–`50`) |
| `Trigger` | `HotZoneStartPct` | `75` | Horizontal start percentage of top trigger zone (`75`–`100` = rightmost quarter; adjustable visually) |
| `Trigger` | `HotZoneEndPct` | `100` | Horizontal end percentage of top trigger zone (adjustable visually) |
| `Trigger` | `ShowDelayMs` | `200` | Hover dwell delay before sliding in (ms) |
| `Trigger` | `HideDelayMs` | `300` | Leave delay before sliding out (ms) |
| `Trigger` | `AnimDurationMs` | `220` | Slide/pop animation duration via DWM VSync (ms; `0` disables animation) |
| `Trigger` | `AnimStyle` | `Pop` | Animation style: `Pop` (micro-scale + short slide + fade, default), `Slide` (top slide + fade), or `Reveal` (top-down curtain) |
| `Trigger` | `BottomTolerancePx` | `8` | Bottom tolerance margin (physical pixels) to prevent accidental hide on edge graze |
| `Behavior` | `PauseOnFullscreen` | `1` | Pause hot-zone trigger when a fullscreen app/game is active (`1`/`0`) |
| `Behavior` | `ToggleHotkey` | `Ctrl+Alt+Space` | Global toggle hotkey (`Ctrl+Alt+Space` or `^!Space`) |
| `Behavior` | `KeepOpenWhenFocused` | `0` | `0`: auto-hide when cursor leaves (pair with Pin); `1`: stay open while focused |
| `Behavior` | `PreloadDefaultSite` | `1` | Preload the first site in the background on startup (`1`/`0`) |
| `Behavior` | `AutoFocusOnShow` | `1` | Bring panel to foreground and focus the webpage input composer on show/switch (`1`/`0`) |
| `Behavior` | `EdgePath` | empty | Custom path to `msedge.exe` (auto-detected when empty) |
| `Behavior` | `EdgeProfile` | empty | Edge profile directory name (e.g., `Default` or `Profile 1`; empty uses default) |

## Launch at Startup

1. Press `Win + R`, type `shell:startup`, and press Enter to open the Windows Startup folder.
2. Create a shortcut to `TopHoverPanel.exe` and move it into that folder.

## Known Limitations

- **Coupled to Edge Lifecycle**: Managed `--app` windows run under Microsoft Edge; if you close all Edge processes or close a managed panel window manually, TopPeek will relaunch it cleanly on the next trigger.
- **In-Page Custom Popovers**: Web-rendered popovers positioned near the card boundary are clipped by the panel bounds (native `<select>` OS menus are unaffected).
- **Stacked Multi-Monitor Layouts**: Top-edge hover detection applies only to the primary monitor's top edge.

## Build from Source

```powershell
cargo test
cargo build --release
```
