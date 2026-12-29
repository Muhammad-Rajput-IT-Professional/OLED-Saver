# OLED Burn-In Saver 🖥️🖤

An ultra-lightweight, native Windows utility designed to protect OLED and QD-OLED displays from burn-in by monitoring keystroke inactivity and blanking selected displays into pitch-black (`#000000`) or putting screens into hardware power-off standby.

---

## ⚡ Why OLED Burn-In Saver?

When standard Windows power management puts monitors to sleep:
* ⚠️ Windows plays device disconnect chimes.
* ⚠️ Open windows get shuffled and moved onto remaining displays.
* ⚠️ High refresh rate / HDR / DisplayPort monitors take 3–10 seconds to handshake and turn back on.
* ⚠️ Audio routed through DisplayPort/HDMI gets cut off.

**OLED Burn-In Saver gives you the best of both worlds:**
* 🌟 **Mode 1: Pure OLED Blackout Overlay (`#000000`)**:
  * Self-emissive OLED subpixels turn off completely (0 nits, zero power per pixel, zero burn-in risk).
  * **Instant 0 ms Resume**: Moving the mouse or touching any key instantly restores your display with zero delay and zero window rearrangement.
  * **Per-Display Target**: Choose which specific monitors go dark (e.g., blank only your OLED monitor, leaving LCD screens active).
  * Uses two non-activating black panels per display to cover every pixel without presenting a single full-screen window to Windows' automatic Do Not Disturb rule. Existing Do Not Disturb settings and app-specific notification settings still apply.
* ⚡ **Mode 2: Hardware Screen Power Off (Standby / No Signal)**:
  * Uses the native Windows display-power request (`SC_MONITORPOWER`) for all monitors. Actual standby/no-signal behavior depends on the display and graphics driver; this does not shut down the PC.
  * PC, running apps, and background downloads stay active. Audio through HDMI/DisplayPort may stop when the display powers off; use Overlay mode to keep that audio connection active.
  * Resumes automatically on any mouse movement or keystroke.

---

## 🔒 100% Privacy (Zero Key Logging)
Uses passive Windows Raw Input (`RIDEV_INPUTSINK`) and event timestamping purely to measure idle duration. System-wide keyboard/mouse hooks are installed only if Raw Input registration fails, and are removed when registration succeeds. During blackout a separate recovery watchdog checks Escape and compares transient keyboard/mouse-button pressed states between polls to detect a new press, rather than a held or stuck state. These states are discarded when recovery stops. Typed text and keystroke history are never recorded; individual key codes and pressed-state details are never written to diagnostic logs.

---

## 🚀 Quick Start

1. Download the **ARM64** or **x64** installer from [GitHub Releases](https://github.com/Muhammad-Rajput-IT-Professional/OLED-Saver/releases/latest). Portable ZIPs are also available: extract the ZIP and keep **`app.ico`** beside **`OLEDSaver.exe`**.
2. Choose your timeout with the rounded stepper, then use the checkmark to apply an edited value. Preset buttons provide 1, 2, 5, 10, 15, and 30 minutes.
3. Use **Also reset on mouse activity** to choose keyboard-only or keyboard-and-mouse inactivity. Active Xbox/XInput controllers reset the timer in either mode; an idle, connected controller does not. Raw Input cannot see typing or mouse use aimed at apps running as administrator. Keyboard-and-mouse mode also uses Windows' last-input time to cover sustained use there (two input events within 10 seconds, so a lone periodic keep-awake event is ignored); keyboard-only mode cannot.
4. Under **When the timer runs out**, select **Pure Black Overlay (#000000)** or **Hardware Screen Off (all monitors)**. The highlighted button is your saved timeout action. Display selection applies only to blackout; standby always affects all monitors.
5. **Blackout now** blanks your selected displays immediately without changing the saved timeout action. Pausing replaces the countdown with a large orange **PAUSED** indicator (Windows colors take priority in High Contrast).

The Rust Slint software-rendered, PowerToys-inspired interface offers System, Light, and Dark themes
and respects Windows High Contrast colors. Acrylic is no longer used.
The top-right **Preferences** gear expands settings inside the display-protection
panel, with no separate collapsed card. **Activity & updates** expands in place; settings remain
scrollable at smaller sizes. Icon buttons have accessible names and keyboard focus.
The floating pill has been removed. A second launch restores and focuses the existing settings window.
The settings window is created only when opened. Returning to the tray releases
its component, native window, and rendering resources while retaining lightweight
window/layout state; background protection continues independently. After teardown,
a one-shot Windows working-set trim lets inactive frontend pages leave RAM.
There is no periodic memory-trimming timer; reopening rebuilds the interface.
Under the **Preferences** gear, **Show notification banners during blackout** controls
Windows-native banners and recognized compact app notification popups, without an
app/executable allowlist. It is enabled by default and saved independently of activity
detection. The taskbar stays hidden under blackout in either mode and returns on wake
(or at the next app start if the app was force-closed). An open Start menu, Search, or
system flyout is closed with Escape first. Turning it off temporarily
hides active Windows toast surfaces, restoring their host on expiry or wake; it does
not change notification history, Windows notification settings, or sounds.
App-drawn popup recognition uses notification-window classes and compact, unframed
topmost tool-window styles; ordinary windows, tooltips, and menus remain covered.
The option applies only to overlays, not hardware screen off.
**Minimize fullscreen apps after blackout** is also enabled by default in Preferences.
After 60 uninterrupted seconds of blackout or hardware screen off, it minimizes the
foreground fullscreen/borderless app detected on a protected display when blackout
started. Waking early or switching the option off cancels the pending action.
Windowed/maximized apps and apps on unprotected displays are left alone. Apps
minimized by OLED Saver are restored on wake. This does not suspend a game or cap
its frame rate: GPU savings depend on how the app behaves when minimized.
The Rust app has a separate single-instance identity, settings folder, startup
entry, and hotkey, independent from other copies of OLED Saver.

---

## ⚙️ Features

| Feature | Description |
| :--- | :--- |
| **Keystroke Timer** | Monitors keyboard activity. If no key is registered within your configured minutes, your chosen action triggers. |
| **Dual Inactivity Modes** | Choose between **Keyboard Inactivity Only** (ideal for reading/watching) or **Keyboard + Mouse Inactivity**. |
| **Two Idle Protection Modes** | **Pure OLED Blackout Overlay** (per-monitor) OR **Hardware Screen Power Off** (Windows standby request for all displays). |
| **Per-Display Selection** | Choose any individual display or combination in Overlay mode. Non-selected displays stay untouched. |
| **Effective Display Checks** | Friendly monitor names include Primary and Built-in/External labels. Individual checkboxes show blackout targets, independently of the two side-by-side timeout modes. An empty or disconnected saved selection falls back to all displays; hardware standby always affects every monitor regardless of selection. |
| **Instant Wake-Up** | Moving the mouse (configurable sensitivity), clicking, or pressing any key immediately dismisses the action. |
| **Hidden Blackout Cursor** | Black overlay panels hide the pointer, including when it is stationary at blackout. The pointer remains available on unaffected displays and returns normally on wake; system cursor visibility counters are not changed. |
| **Taskbar Coverage Recovery** | While blackout is active, taskbars on blacked-out displays are hidden and restored on wake, because Windows can leave them above every topmost window. Window-order events also restore any panel overtaken by another topmost window, without stealing focus. Hooks are removed on wake and exit; normal operation adds no polling timer. |
| **Optional Notification Banners** | A saved, app-independent Preferences toggle controls Windows-native banners and recognized app notification popups while keeping taskbars black. Allowed popups retain their order through taskbar repairs; expired popups below blackout are not revived. Notification sounds and history are unchanged. |
| **Global Hotkey** | Press **`Ctrl + Alt + Shift + B`** anywhere in Windows to trigger the action immediately; press it again to dismiss blackout. |
| **System Tray** | Minimizes to the notification area with a live countdown tooltip and right-click quick menu. |
| **Windows Startup** | One-click toggle to launch silently in the background when Windows boots up. |
| **Teams Status Selection** | Expand Activity & updates to choose In a call, Presenting, Busy, Do not disturb, and Away independently. A call is detected from a Teams call/meeting window or from Teams using any active microphone, not only the Windows default. |
| **Media Playback Detection** | Pauses the countdown only after 5 continuous seconds of audible playback from supported browsers and media players. System sounds are excluded. Silence before confirmation restarts the five-second check, so separate notification sounds cannot accumulate. Short silent gaps are tolerated for up to 2 seconds only after playback is confirmed. |
| **Fullscreen Games** | Game audio and fullscreen mode do not pause the inactivity timer. An enabled-by-default Preferences option minimizes the foreground fullscreen/borderless app on a protected display after 60 seconds of uninterrupted blackout, then restores it on wake. Disabling the option or waking early cancels the pending action. Works with overlay and hardware screen off; GPU savings depend on the app. Video/media and configured Teams pauses still take priority. |
| **Captured Mouse Support** | Background raw mouse and keyboard input drive inactivity and wake detection even when another app has focus or a game captures the cursor. The Windows input registration is restored after frontend initialization. Mouse movement wakes blackout in either inactivity mode, using the configured sensitivity and a brief settling guard. |
| **Controller Activity** | Automatically monitors up to four Xbox/XInput-compatible controllers in both idle modes. Buttons, triggers and sticks outside standard deadzones reset inactivity and wake blackout. Held controls count as activity; simply connecting a controller, neutral state updates and minor stick drift do not pause the timer. Supports automatic connection/disconnection without restarting. |
| **Update Check** | The GUI shows the installed version and checks the latest stable GitHub release on demand. When newer, **Download Update** opens the official EXE download in your browser. The app does not download, run, or replace executables itself. |
| **High-DPI GUI** | Text, buttons, badges and spacing scale together for 4K TVs and high-DPI laptops, including when moving the window between monitors with different scaling. The window fits the monitor's working area, with scrolling for the remaining settings. |
| **Dock / Resolution Changes** | Overlay panels track current physical monitor bounds, including the switch from a lower-resolution fullscreen game back to the desktop. Cursor-coordinate jumps alone do not dismiss blackout; absolute pointing devices keep separate position histories that reset on display changes. |
| **Blackout Recovery** | If raw events stop, independent polling can wake on a recent post-blackout Windows input timestamp confirmed by a newly pressed key or mouse button. Held/stuck states, timestamp-only dock reports and cursor jumps do not dismiss blackout. **Escape** requests wake even if normal input delivery fails. If the saver cannot process a wake request within 2 seconds, a background watchdog exits the saver to remove its black windows rather than leave the desktop covered. |

---

## Updating

Open **Activity & updates**, then click **Check for updates**.
If a newer release is available, click **Download Update** to download the
installer matching your app's architecture from this repository. Choose
**Exit OLED Saver** from the tray menu, run the installer, and reopen the app.
Settings are preserved. Portable users can instead download the matching
portable ZIP and replace their extracted application files after exiting.
Checks compare published release versions, not unreleased commits on `main`.

For future Rust releases, increment `version` in `Cargo.toml`, rebuild both
architectures, and publish matching installers and portable ZIPs containing
`OLEDSaver.exe` and its required `app.ico`. Source is maintained in
[OLED-Saver](https://github.com/Muhammad-Rajput-IT-Professional/OLED-Saver);
building locally does not publish anything. Generated `target`, `dist`, and
root executable outputs are excluded from Git.

---

## Troubleshooting unexpected wake-ups

Expand **Activity & updates** and tick **Enable diagnostic logging**.
On the affected PC, let the timer reach zero and wait for the unwanted wake-up.
Then click **Export diagnostic log...** and share the exported
`OLEDSaver-diagnostics.txt` file. Turn logging off when finished.

Logs record the app version/platform, display geometry/events, blackout lifecycle,
and which path requested wake (raw mouse, keyboard, controller, Windows input,
Escape, or the watchdog). They do not record typed text, key codes, window titles,
device serial numbers, or usernames, and are never uploaded automatically.
Files are stored under `%LOCALAPPDATA%\OLEDSaverRust\Diagnostics`, with at most two
256 KiB log files retained. The export combines both, using UTC timestamps.
Diagnostics also record ignored Windows timestamp reports, helping distinguish dock-related updates from confirmed input.

---

## 🛠️ Building from Source

Install Rust's MSVC toolchain and Visual Studio C++ build tools, including the
ARM64 compiler/linker and Windows SDK. Add the ARM64 Rust target once:

```powershell
rustup target add aarch64-pc-windows-msvc
.\build.bat
```

The build produces x64 and ARM64 executables under their respective
`target\<target-triple>\release` directories and copies the host-native executable
(ARM64 on Windows ARM64; x64 otherwise) to the project root.
Each output directory includes `app.ico`. No .NET runtime or web
runtime is used by the Rust app.

Run native Rust regression and layout tests:

```powershell
cargo test --target x86_64-pc-windows-msvc
cargo fmt --check
cargo check --target aarch64-pc-windows-msvc
```

### Installers

Build both per-user installers with Inno Setup 6.3 or later:

```powershell
.\build-installers.ps1
```

The resulting `dist\OLEDSaverRust-Setup-x64-1.0.17.exe` and
`dist\OLEDSaverRust-Setup-arm64-1.0.17.exe` install the native Rust app under
`%LOCALAPPDATA%\Programs\OLED Saver Rust`, with a Start menu shortcut and an
Installed Apps/uninstall entry. Administrator rights are not required. The ARM64
installer contains the native ARM64 application. Uninstall preserves settings
and diagnostics and does not remove other OLED Saver copies.

### Rendering

The default `OLEDSaver.exe` uses Slint's CPU software renderer, with no WebView,
browser runtime, GPU renderer, or .NET runtime. The Windows backend remains Rust
and `windows-rs`, including protection, input, media/Teams, tray, hotkey,
diagnostics, and updates. Its native message window stays hidden; visible
controls and scrolling are rendered together by Slint instead of compositing
individual native child controls. Updates remain event-driven with no added
frontend polling timer.

---

## 📁 Settings Location
Settings are saved automatically for the current Windows user on this PC in:
`%LOCALAPPDATA%\OLEDSaverRust\settings.json`

This is Windows' standard per-user, non-roaming application-data folder (normally
`C:\Users\<username>\AppData\Local`). The app and its required files can stay in
OneDrive; settings are not stored beside the EXE or synchronized between PCs.
Each PC keeps its own checkbox selections, timeout, display choices, and other
preferences. Start with Windows is also configured separately for each Windows
user on each PC.

On the first launch, preferences are copied from
`%LOCALAPPDATA%\OLEDSaver\settings.json`, or from the older
`%APPDATA%\OLEDSaver\settings.json` if the local legacy file is absent.
Original settings are never modified. Later changes are independent.
The Rust startup entry is named `OLEDSaverRust`; the original app's startup entry
is left untouched.
