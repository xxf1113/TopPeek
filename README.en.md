# TopPeek

**A top-edge web panel for Windows: ask AI, check docs, manage tasks, and paste screenshots into chat without switching browser windows.**

[简体中文](README.md) | English

TopPeek slides down from the top edge of your screen. Put the pointer on the top edge (or press `Ctrl + Alt + Space`) to reveal your favorite sites above the current window. Move the pointer away and the panel hides automatically, leaving your work in place.

[Download Installer / Latest Release](https://github.com/xxf1113/TopPeek/releases/latest) · [Portable TopPeek.exe](https://github.com/xxf1113/TopPeek/releases/latest/download/TopPeek.exe) · [Changelog](https://github.com/xxf1113/TopPeek/blob/main/CHANGELOG.md)

## Highlights

- **Bring your own sites**: ChatGPT, Gemini, DeepSeek, Todoist, documentation sites, or anything else you open in a browser. TopPeek shows the real web pages and uses your existing site logins; no model API key is required.
- **Hover or hotkey**: Move the pointer to the top edge of the primary monitor (centered to match the default 55% panel, 22.5%–77.5%), or press `Ctrl + Alt + Space` to toggle the panel.
- **Screenshot to AI**: Press `Ctrl + Alt + A`, drag a screen region, and TopPeek expands the configured target site and attempts to paste the image into its input box. It never presses Enter for you.
- **Site switching**: Click tabs or use short `Tab` / `Shift + Tab`. Hold `Tab` for about 180 ms to open the three-column site switcher.
- **Pin, move, resize, fade**: Pin the panel to keep it open, drag the top bar to move it horizontally, drag its side edges to resize, and scroll over the top bar to adjust panel opacity in 5% steps (30–100%).
- **Settings center**: Five pages for appearance/layout, trigger/animation, hotkeys/behavior, advanced options, and script sync.
- **Lightweight userscripts**: Install `.user.js` files locally or sync them read-only from WebDAV, with `@require` dependency confirmation/cache, common `GM_*` / GM4 APIs, and a top-bar context submenu for script menu commands.
- **Custom site icons**: Built-in icons for Gemini, Muse, ChatGPT, DeepSeek, Telegram, Todoist, and LiteMonitor. Other WebView2 sites automatically fetch and cache a high-resolution favicon.
- **Check for updates**: Available from the tray menu and the settings window; it opens the GitHub release page when a newer version is found.

## First Run

1. **Install or run**: Download the `TopPeek-*-setup-x64.exe` installer from [Releases](https://github.com/xxf1113/TopPeek/releases/latest) (recommended; installs per-user without UAC by default and stores config/data in `%LOCALAPPDATA%\TopPeek\`), or download the portable `TopPeek.exe` into a permanent writable folder (creates `config.ini` next to itself on first launch).
2. Move the pointer to the top edge of the primary monitor (centered 22.5%–77.5% by default), or press `Ctrl + Alt + Space`.
3. Right-click the top bar and choose **Add URL...** to add your sites. Drag tabs to reorder, or right-click a tab to edit/delete it.
4. Move the pointer away to auto-hide, or pin the panel to keep it visible. Press `Esc` or click the hide button to close it immediately.

> **Requirements**: Windows x64 (Windows 11 recommended). The default host uses the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). WebView2 uses its own data folder and does not inherit Edge browser cookies; sign in to sites inside the panel. The legacy Edge-window host can be selected as a fallback.

## Controls

| Action | How |
| --- | --- |
| Show / hide panel | Hover the top trigger zone, or press `Ctrl + Alt + Space`. Inside the panel, press `Esc` or click the hide button. |
| Screenshot to AI | Press `Ctrl + Alt + A` (configurable), drag a region, and release. The target site opens and TopPeek tries to paste the image into the input box. |
| Cycle sites | Short `Tab` / `Shift + Tab`, or click a site tab. |
| Site switcher | Hold `Tab` for about 180 ms, then use arrow keys, `1`–`9`, `Enter`, mouse, or release `Tab`. `Esc` cancels. |
| Pin / move / resize | Click the pin button; drag the empty top bar to move horizontally; drag the left or right edge to resize. |
| Adjust opacity | Scroll the mouse wheel over the top bar; each step changes opacity by 5% and displays a short percentage pill. |
| Site and script menus | Right-click the top bar or a site tab for add/edit/delete, width/position, and the **Userscript Menu** submenu when scripts register menu commands. |
| Tray menu | Toggle, switch sites, refresh, pin, pause top trigger, settings, check for updates, trigger zone, light/dark theme, width/position, edit/reload config, exit. |

The right side of the top bar contains **Settings**, **Refresh**, **Pin**, **Narrower**, **Wider**, and **Hide**. The hide button only hides the panel; use the tray menu's **Exit** to quit TopPeek.

## Screenshot to AI

1. Open **Settings → Hotkeys & Behavior**, confirm the screenshot hotkey (default `Ctrl + Alt + A`), and choose a **Screenshot target site**. When unset, the first site is used.
2. Press the screenshot hotkey. TopPeek dims the virtual desktop and shows a crosshair. Drag with the left mouse button and release to confirm; right-click or press `Esc` to cancel.
3. If the panel is visible, it hides first so it is not captured. After selection, TopPeek switches to the target site and expands the panel.
4. In **WebView2 mode**, TopPeek looks for the page input (`#prompt-textarea`, `.ql-editor`, `rich-textarea`, `textarea`, or a contenteditable element) and dispatches a paste event containing `screenshot.png`. It does not submit the message.
5. If automatic injection fails or the target page is not ready, the screenshot is copied to the clipboard as DIB data and a tray balloon asks you to press `Ctrl + V`.
6. In **Edge fallback mode**, the image is always copied to the clipboard with the same `Ctrl + V` prompt.

For pages that are still loading, TopPeek waits for navigation completion and attempts delayed injection within 15 seconds before falling back to the clipboard.

## Settings Center

Click the top-bar gear or choose **Settings...** from the tray menu:

| Page | Options |
| --- | --- |
| Appearance & Layout | Light/dark theme, panel width, height, horizontal position, top-bar height. |
| Trigger & Animation | Top trigger zone (with visual editor), show/hide delays, animation style (Pop / Slide / Reveal) and duration. |
| Hotkeys & Behavior | Global toggle hotkey, screenshot hotkey, screenshot target site, pause trigger in fullscreen, keep open when focused, auto-focus page input, preload first site, start TopPeek at sign-in. |
| Advanced | Preload site limit, panel host (WebView2 / Edge, restart required), portable mode, custom data folder, custom download folder, install/update local userscripts, open scripts folder, check for updates. |
| Script Sync | WebDAV URL, username, app password, automatic check interval, test connection, sync now, review pending changes, manage synced scripts. |

The bottom bar provides **Open config.ini**, **Check for Updates**, **Save**, and **Cancel**. Most options take effect immediately; host, data folder, and userscript installation/enabled state require restarting TopPeek.

The global toggle hotkey and screenshot hotkey must be different. New hotkeys are checked for conflicts with other applications. The visual trigger editor only affects the primary monitor's top edge.

## Sites, Icons, and Custom Favicons

Default sites are Muse, ChatGPT, and Gemini. Change them in Settings or via the top-bar context menu. The default Muse URL is `https://muse.ai`; update it if your Muse site uses another address.

- Trusted sites keep their own pages alive while you switch. Built-in icons cover Gemini, Muse, ChatGPT, DeepSeek, Telegram, Todoist, and LiteMonitor. Narrow tabs prioritize the icon.
- In WebView2 mode, other sites automatically fetch a favicon and cache it in the `favicons` folder next to `config.ini`. TopPeek prefers high-resolution declared icons and rasterizes them to a 128×128 PNG. If a cross-origin CDN blocks page access, it falls back to WinHTTP and protects existing high-resolution cache from being overwritten by smaller icons.
- To refresh a wrong or missing custom icon, exit TopPeek, delete the corresponding cache file (or the whole `favicons` folder), start TopPeek, and open the site again. If fetching fails, the switcher falls back to an initial badge.

## Userscripts and WebDAV Sync

Userscript support is available only in **WebView2 mode** and is intentionally lightweight rather than a full Tampermonkey replacement.

### Local Installation

1. Download the original `.user.js` file from a trusted source. Make sure it ends with `.user.js`, not `.user.js.txt`.
2. In **Settings → Advanced**, click **Install Script...** and confirm the script name, version, and matching URLs. You can also place files directly in the `scripts` folder next to `TopPeek.exe`.
3. TopPeek also scans the `scripts` folder next to the WebView2 data folder (default `%LOCALAPPDATA%\TopPeek\scripts\`). Files next to the executable take precedence over same-named files there.
4. Exit TopPeek from the tray and start it again after installing, updating, enabling, or disabling scripts.

### WebDAV Script Sync

Use **Settings → Script Sync** to configure an HTTPS WebDAV folder (for example, Jianguoyun WebDAV). The app password is stored in Windows Credential Manager, not as plain text in `config.ini`.

- Use **Test Connection**, **Sync Now**, **Review Pending**, and **Manage Synced**. Automatic checks can run every 15 / 30 / 60 / 120 minutes; set `0` to disable scheduled checks.
- Loose `.user.js` files take precedence over the latest Tampermonkey backup named `backup-chrome-YYYY-MM-DDTHH-MM-SS-mmmZ.zip`.
- New or updated scripts require per-item confirmation. Synced scripts can be disabled, enabled, or deleted locally. Missing cloud files keep their local copy, and manually installed scripts take precedence.
- WebDAV and `@require` downloads use the system proxy. Anonymous dependency downloads carry no account credentials and disallow HTTPS-to-HTTP redirects.

### Compatibility Scope

- **Metadata**: UTF-8 with `// ==UserScript==` / `// ==/UserScript==`; supports `@name`, `@version`, `@match`, `@include`, `@exclude` / `@exclude-match`, `@run-at` (`document-start`, `document-end`, `document-idle`, case-insensitive), and `@require`.
- **Matching**: scripts run in matching top-level pages only, not iframes or OAuth popups. If the document is still loading, `document-end` / `document-idle` wait for `DOMContentLoaded`; already-loaded pages execute without missing the event.
- **`@require` dependencies**: up to 8 dependencies, loaded in declaration order and cached locally. The first download asks for confirmation; cached code is reused afterward. Downloads use the system proxy and safe HTTPS redirects.
- **`GM_*` / GM4 APIs**: `unsafeWindow`; `localStorage`-backed `GM_getValue` / `GM_setValue` / `GM_deleteValue` / `GM_listValues` (namespaced per script file); `GM_addStyle`, `GM_openInTab`, `GM_setClipboard`, `GM_registerMenuCommand`, `GM_unregisterMenuCommand`, `GM_download`, `GM_xmlhttpRequest`, and a no-op `GM_notification`. GM4 aliases include `GM.info`, `GM.getValue`, `GM.setValue`, `GM.deleteValue`, `GM.listValues`, `GM.addStyle`, `GM.openInTab`, `GM.setClipboard`, `GM.registerMenuCommand`, `GM.unregisterMenuCommand`, `GM.notification`, `GM.download`, and `GM.xmlHttpRequest` (value/style/clipboard helpers return Promises).
- **Script menus**: commands registered with `GM_registerMenuCommand` appear in the top-bar right-click **Userscript Menu** submenu and run in the current active site.
- **Limits**: not all Tampermonkey-specific APIs are available (`GM_addValueChangeListener`, `GM_getResourceText`, etc. are not supported). `GM_xmlhttpRequest` is a lightweight `fetch` wrapper subject to page CORS rules. Script top-level `this` is bound to `window` for libraries such as FileSaver. Only install scripts and dependencies you trust.

## Configuration Reference

`config.ini` is stored next to `TopPeek.exe`. Edit it and choose **Reload Config** from the tray or top-bar context menu, or use the Settings window. Default values:

```ini
[Panel]
Url=https://chatgpt.com
Width=55%
Height=72%
PosX=Center
TabBarHeightDip=40
TitleBarCropDip=36

[Appearance]
Theme=light
OpacityPct=100

[Sites]
1=Muse|https://muse.ai
2=ChatGPT|https://chatgpt.com
3=Gemini|https://gemini.google.com

[Trigger]
HotZonePx=2
HotZoneStartPct=22.5
HotZoneEndPct=77.5
ShowDelayMs=200
HideDelayMs=120
AnimDurationMs=160
AnimStyle=Pop
BottomTolerancePx=8

[Behavior]
PauseOnFullscreen=1
ToggleHotkey=Ctrl+Alt+Space
ScreenshotHotkey=Ctrl+Alt+A
ScreenshotTargetSite=
KeepOpenWhenFocused=0
PreloadDefaultSite=1
AutoFocusOnShow=1
EdgePath=
EdgeProfile=
HostType=webview2
MaxPreloadSites=0
Portable=0
UserDataDir=
DownloadDir=
```

- `Width` and `Height` accept percentages or pixels; `PosX` accepts `Left`, `Center`, `Right`, or a percentage. `TabBarHeightDip=0` hides the top bar.
- `Theme` is `light` or `dark`; `OpacityPct` is 30–100 and is updated when you scroll the top bar; `AnimStyle` is `Pop`, `Slide`, or `Reveal`.
- `HotZonePx` is measured in physical pixels; `HotZoneStartPct` / `HotZoneEndPct` are percentages of the monitor width. `BottomTolerancePx` prevents accidental hiding near the bottom edge.
- `ToggleHotkey` and `ScreenshotHotkey` accept `Ctrl+Alt+Space` or `^!Space` syntax. Leave empty (or `None` for toggle) to disable. `ScreenshotTargetSite` is a site display name from `[Sites]`; empty or unmatched falls back to the first site.
- `HostType=webview2` is the default embedded host; `HostType=edge` uses legacy Edge app windows. `EdgePath`, `EdgeProfile`, and `TitleBarCropDip` mainly apply to Edge mode.
- `MaxPreloadSites` limits WebView2 preloading (`0` means unlimited); it does not close already loaded pages.
- `Portable=1` or a `portable.txt` file next to the EXE uses a local `WebView2Data` folder. `UserDataDir` (absolute or EXE-relative) overrides portable mode.
- `DownloadDir` sets the WebView2 download folder (absolute or EXE-relative); empty uses the system Downloads folder. It takes effect immediately in WebView2 mode.
- Boolean options use `1` for on and `0` for off.

## Data and Privacy

| Item | Default location / notes |
| --- | --- |
| WebView2 data | `%LOCALAPPDATA%\TopPeek\WebView2Data`; portable mode uses `WebView2Data` next to the EXE. |
| Logins | WebView2 uses its own data folder, separate from Edge cookies and extensions. Sites share this WebView2 environment; they are not isolated browser profiles. |
| Local userscripts | `scripts\` next to `TopPeek.exe` (priority) and `%LOCALAPPDATA%\TopPeek\scripts\`. |
| `@require` cache | `.requires` next to the WebView2/scripts data (default `%LOCALAPPDATA%\TopPeek\.requires`). |
| Custom favicons | `favicons\` next to `config.ini`. |
| WebDAV credentials | App password in Windows Credential Manager; `config.ini` only stores URL, username, and interval. |
| Downloads | Windows Downloads by default, or the folder set in **Settings → Advanced**. |

TopPeek does not store website passwords or include model API keys. **Check for Updates** contacts the GitHub Release API only when invoked, to compare versions and open the release page.

## Updating and Troubleshooting

- **Check for updates**: tray menu → **Check for Updates...**, or the settings window's **Check for Updates** button. TopPeek only opens the GitHub download page; it does not replace itself automatically.
- **Manual upgrade**: Exit TopPeek from the tray, replace `TopPeek.exe`, and keep your existing `config.ini`, `scripts\`, `favicons\`, and WebView2 data folder.
- **Start at sign-in**: Enable **Start TopPeek at sign-in** in **Settings → Hotkeys & Behavior**; this writes the current user's Run registry entry. Clear the checkbox to disable it.
- **Top trigger does nothing**: Try the global hotkey first, then check that the pointer is on the primary monitor's top edge, the tray trigger is not paused, no fullscreen app is active, and the hotzone height is large enough for your display scaling.
- **Screenshot was not pasted automatically**: When the page input is not found or rejects the paste event, TopPeek copies the screenshot to the clipboard and shows a tray balloon. Click the input and press `Ctrl + V`; wait for the site to finish loading before taking another screenshot.
- **Userscript does not run**: Confirm WebView2 host mode, check the script folder or **Install Script...**, verify `@match`, and fully restart TopPeek. Scripts with `@require` need dependency confirmation on first run.
- **Custom favicon looks wrong**: Exit TopPeek, remove the corresponding file (or the whole `favicons` folder), then start TopPeek and open the site again to refetch it.
- **Verify a download**: Run `Get-FileHash .\TopPeek.exe -Algorithm SHA256` in PowerShell and compare it with the matching entry in `SHA256SUMS.txt`.
- **Report an issue**: Open an [Issue](https://github.com/xxf1113/TopPeek/issues) with reproduction steps, TopPeek version, Windows version, display scaling, host mode, and whether userscripts are enabled. Remove private URLs, accounts, and session data.

## Build from Source

TopPeek is written in Rust with native Win32, GDI+, and WebView2. Install Rust stable (MSVC), Visual Studio C++ build tools, and the Windows SDK, then run in PowerShell from the repository root:

```powershell
rustup target add x86_64-pc-windows-msvc
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Output: `target\x86_64-pc-windows-msvc\release\TopPeek.exe`. Release builds statically link the CRT and WebView2Loader, so no separate `WebView2Loader.dll` is needed; page rendering still requires WebView2 Runtime or the Edge fallback host.

## License

This project is licensed under the [MIT License](LICENSE).
