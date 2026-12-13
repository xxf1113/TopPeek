# TopPeek

[简体中文](README.md) | English

![Version](https://img.shields.io/github/v/release/xxf1113/TopPeek?label=version)
![Platform](https://img.shields.io/badge/platform-Windows%2011%20x64-blue)
![Runtime](https://img.shields.io/badge/runtime-native%20Win32-5c6bc0)
![Size](https://img.shields.io/badge/single%20exe-%3C1%20MB-2e7d32)

TopPeek is a lightweight Windows 11 top-hover web panel built with Rust, native Win32, GDI+, and Microsoft Edge app windows. It reuses your local Edge login state, cookies, extensions, and autofill data, so your favorite sites open without a separate login flow.

The panel is horizontally centered with a default width of `55%`. Move the pointer to the trigger area along the top edge of the primary monitor to reveal it. Press `Tab` briefly to cycle through sites, or hold `Tab` to open the three-column site switcher.

## Highlights

- **Reuse the Edge session.** Sites run in Microsoft Edge `--app` windows and share accounts, cookies, and extensions with your normal Edge profile.
- **Top-edge hover trigger.** The default trigger covers only the rightmost quarter of the primary monitor's top edge to reduce accidental activation.
- **Long-press Tab switcher.** A short `Tab` or `Shift+Tab` press switches sites immediately. Holding `Tab` for about `180ms` opens a three-column tile grid.
- **Branded site icons.** Muse, Gemini, ChatGPT, DeepSeek, Telegram, Todoist, and LiteMonitor use embedded brand artwork. Unknown sites fall back to an initial badge.
- **Multiple selection methods.** Use the arrow keys, number keys `1` through `9`, `Enter`, mouse hover, or mouse click.
- **Light and dark themes.** The UI supports Windows 11 rounded corners, DWM border colors, per-monitor DPI, and double-buffered GDI+ rendering.
- **Top control bar.** Switch sites, reorder tabs, add or edit URLs, refresh, pin, resize, and hide the panel.
- **Flexible sizing and placement.** Drag the empty area of the top bar to move the panel horizontally, or drag its left and right edges to resize it. Changes are saved to `config.ini`.
- **Visual trigger-zone editor.** Adjust the trigger range, thickness, and common presets directly along the top edge of the screen.
- **Fullscreen awareness and focus handling.** Top-edge activation pauses while a fullscreen app is active. Leaving the panel with `Alt+Tab` triggers the normal auto-hide delay.
- **Tray controls and a global hotkey.** Use `Ctrl+Alt+Space` to show or hide the panel, reload configuration, change themes, and pause the trigger from the tray.
- **Single executable.** The current release is about `0.56 MiB`, uses a statically linked CRT, and requires no extra runtime.

## Requirements

- Windows 11 x64
- Microsoft Edge
- The hover trigger currently uses the primary monitor's top edge

## Download and Installation

1. Open [Releases](https://github.com/xxf1113/TopPeek/releases).
2. Download `TopHoverPanel.exe` or `TopPeek-<version>-windows-x64.zip`.
3. Place the program in a permanent directory and run it.
4. On first launch, TopPeek creates `config.ini` next to the executable.
5. The program has no main window. Its icon appears in the system tray.

Each release also includes `SHA256SUMS.txt`. You can verify the downloaded EXE or ZIP with PowerShell.

```powershell
Get-FileHash .\TopHoverPanel.exe -Algorithm SHA256
```

## Basic Usage

### Show and Hide

Move the pointer to the rightmost area of the primary monitor's top edge. The panel opens after about `200ms`. When the pointer leaves the panel for about `120ms`, it hides automatically.

You can also control the panel in these ways:

- Press `Ctrl+Alt+Space` to toggle the panel globally.
- Press `Esc` while the panel is focused or the pointer is over the top bar.
- Click the hide button on the right side of the top bar.
- Use the tray menu to show or hide the panel.

### Short Press Tab

When more than one site is configured, press `Tab` briefly to move to the next site. Press `Shift+Tab` briefly to move to the previous site.

### Long Press Tab

Hold `Tab` for about `180ms` to open the three-column site switcher in the center of the panel.

While the switcher is open, you can:

- Use `←`, `→`, `↑`, and `↓` to move the highlight.
- Press number keys `1` through `9` to select the matching site.
- Press `Enter` to confirm the highlighted site.
- Move the pointer over a tile to highlight it, then left-click to confirm.
- Release `Tab` to confirm the highlighted site.
- Press `Esc` to cancel the selection and close the switcher while keeping the panel open.

The panel's auto-hide logic pauses while the switcher is visible, so the panel does not disappear during selection.

### Top Control Bar

The top control bar supports these actions:

- Click a site tab to switch pages.
- Drag a site tab to change its order.
- Drag the empty area to move the panel horizontally.
- Drag the left or right edge to resize the panel.
- Right-click the empty area or a site tab to open the context menu.
- Use the refresh, pin, shrink, enlarge, and hide buttons.

The context menu can add, edit, and remove sites. It also provides quick access to width, position, and trigger-zone settings.

### System Tray

The tray menu can:

- Show or hide the panel.
- Switch sites.
- Pin the panel.
- Pause or resume top-edge activation.
- Switch between light and dark themes.
- Adjust the trigger zone.
- Change panel width and position.
- Edit and reload `config.ini`.
- Exit the program.

## Configuration

`config.ini` is stored next to `TopHoverPanel.exe`. TopPeek creates a default file on first launch. After editing the file, choose **Reload Config** from the tray or top-bar context menu.

### Example

```ini
[Panel]
Url=https://chatgpt.com
Height=72%
Width=55%
PosX=Center
TitleBarCropDip=36
TabBarHeightDip=40

[Appearance]
Theme=light

[Sites]
1=Muse|https://muse.ai
2=ChatGPT|https://chatgpt.com
3=Gemini|https://gemini.google.com
4=DeepSeek|https://chat.deepseek.com
5=Telegram|https://web.telegram.org

[Trigger]
HotZonePx=2
HotZoneStartPct=75
HotZoneEndPct=100
ShowDelayMs=200
HideDelayMs=120
AnimDurationMs=160
AnimStyle=Pop
BottomTolerancePx=8

[Behavior]
PauseOnFullscreen=1
ToggleHotkey=Ctrl+Alt+Space
KeepOpenWhenFocused=0
PreloadDefaultSite=1
AutoFocusOnShow=1
EdgePath=
EdgeProfile=
```

### Panel

| Key | Default | Description |
|---|---|---|
| `Url` | `https://chatgpt.com` | Fallback URL used when `[Sites]` is empty |
| `Height` | `72%` | Panel height. Accepts a percentage, `Full`, or a pixel value such as `900` |
| `Width` | `55%` | Panel width. Accepts `Full`, a percentage, or pixels. A minimum of `16%` or `360px` is recommended |
| `PosX` | `Center` | Horizontal position. Accepts `Center`, `Right`, `Left`, or a percentage |
| `TitleBarCropDip` | `36` | Edge app title-bar crop height in DIPs. Use `0` to keep the native title bar |
| `TabBarHeightDip` | `40` | Top switcher height in DIPs. Use `0` to hide it |

### Appearance

| Key | Default | Description |
|---|---|---|
| `Theme` | `light` | UI theme. Accepts `light` or `dark` |

### Sites

Each site uses the format `number=name|URL`.

```ini
[Sites]
1=ChatGPT|https://chatgpt.com
2=Gemini|https://gemini.google.com
```

Each site keeps its own live page state. You can edit the list in `config.ini` or use the top-bar context menu.

### Trigger

| Key | Default | Description |
|---|---|---|
| `HotZonePx` | `2` | Trigger-band height in physical pixels |
| `HotZoneStartPct` | `75` | Horizontal start position of the trigger as a percentage |
| `HotZoneEndPct` | `100` | Horizontal end position of the trigger as a percentage |
| `ShowDelayMs` | `200` | Hover delay before the panel opens |
| `HideDelayMs` | `120` | Delay before the panel hides after the pointer leaves |
| `AnimDurationMs` | `160` | Animation duration in milliseconds. Use `0` to disable animation |
| `AnimStyle` | `Pop` | Animation style. Accepts `Pop`, `Slide`, or `Reveal` |
| `BottomTolerancePx` | `8` | Bottom tolerance band used to avoid accidental hiding |

### Behavior

| Key | Default | Description |
|---|---|---|
| `PauseOnFullscreen` | `1` | Pause the top trigger while a fullscreen app is active |
| `ToggleHotkey` | `Ctrl+Alt+Space` | Global show/hide hotkey. The `^!Space` format is also supported |
| `KeepOpenWhenFocused` | `0` | `0` hides after the pointer leaves. `1` keeps the panel open while focused |
| `PreloadDefaultSite` | `1` | Preload the first site at startup |
| `AutoFocusOnShow` | `1` | Focus the page input when the panel opens or switches sites |
| `EdgePath` | Empty | Custom path to `msedge.exe`. Edge is detected automatically when empty |
| `EdgeProfile` | Empty | Edge profile directory such as `Default` or `Profile 1` |

## Trigger-Zone Editor

Open **Adjust Trigger Zone** from the top bar or tray menu to edit the activation area along the top edge.

- Drag the left and right handles to change the horizontal range.
- Drag across the empty ruler area to select a new range.
- Use the mouse wheel or `−` / `+` to change trigger thickness.
- Choose the right-top quarter, right-top half, top-center, full-top, or follow-panel preset.
- Confirm to apply the change immediately and save it to `config.ini`.

## Launch at Startup

1. Press `Win + R`.
2. Enter `shell:startup` and press Enter.
3. Create a shortcut to `TopHoverPanel.exe`.
4. Move the shortcut into the Startup folder.

## Build from Source

### Development Checks

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

### Static Release Build

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked
```

The executable is written to:

```text
target\release\TopHoverPanel.exe
```

The GitHub Actions workflow runs tests, builds a static Windows x64 executable, and uploads the EXE, ZIP, and SHA256 checksum after a `v*` tag is pushed.

## Troubleshooting

### The Panel Does Not Open When the Pointer Reaches the Top Edge

- Confirm that the pointer is on the primary monitor's top edge.
- Check whether `HotZoneStartPct` and `HotZoneEndPct` cover the pointer position.
- Check whether the top trigger is paused in the tray menu.
- A fullscreen app pauses the trigger when `PauseOnFullscreen=1`.
- Increase `HotZonePx` or use the trigger-zone editor to select the area again.

### The Panel Uses the Wrong Edge Profile

Set `EdgeProfile` in `config.ini`. Common values are `Default` and `Profile 1`. Reload the configuration after changing it.

### Edge Does Not Start

Check `EdgePath`. Leave it empty to detect Edge automatically, or enter the full path to `msedge.exe`.

### Configuration Changes Do Not Apply

Choose **Reload Config** from the tray or top-bar context menu. Some window-related settings take full effect after the panel is reopened or the program is restarted.

### The Managed Panel Window Was Closed Manually

TopPeek manages Edge app windows. If you close a managed window or exit every Edge process, the program creates the required window again the next time the panel is activated.

## Known Limitations

- Top-edge detection currently uses only the primary monitor.
- Web-rendered popovers that extend beyond the panel boundary are clipped by the window. Native `<select>` menus are not affected.
- Managed pages run inside Microsoft Edge processes and follow Edge's process lifecycle.
- Branded artwork is currently embedded for Muse, Gemini, ChatGPT, DeepSeek, Telegram, Todoist, and LiteMonitor. Other sites use an initial badge.

## Feedback

For issues, include reproduction steps, the Windows version, display scaling, and the relevant `config.ini` settings in [Issues](https://github.com/xxf1113/TopPeek/issues).

Before submitting code, run the development checks listed above and make sure formatting, Clippy, and tests pass.
