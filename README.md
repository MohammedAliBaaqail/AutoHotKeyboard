# AutoHotKeyboard

AutoHotKeyboard is a Windows automation suite and productivity utility written in **pure Rust**. A native `WH_KEYBOARD_LL` / `WH_MOUSE_LL` engine runs all automations, and an `egui`/`eframe` GPU-rendered tactile **Neumorphic (Soft UI)** interface sits on top — no AutoHotkey, no WebView2, no browser runtime.

Everything ships as a single portable executable: [`rust/bin/autohotkeyboard.exe`](rust/bin/autohotkeyboard.exe).

---

## Highlights

* **Pure Rust, zero runtime dependencies** – native Win32 hooks, `SendInput`, WASAPI, GDI and system tray. No AutoHotkey or WebView2 install required.
* **Pixel-accurate Neumorphism** – analytic-SDF inset shadows and dual GPU outset shadows, 91 curated presets, custom presets, and live sliders for radius, distance, light/dark shadow and blur.
* **Per-application profiles** – auto-switch on **window focus** or **mouse hover**, with a cursor-monitor OSD, lockable profile, and right-click context menu.
* **Lossless `config.json`** – every setting survives round-trips; unknown keys are preserved.
* **Lives in the system tray** – closing the window hides it; automations keep running.

![Overview](docs/screenshots/overview.png)

---

## Application Profiles

* **Automatic Context Switching** – activate profiles on **Window Focus** or **Mouse Hover**, or set to **Fully Off**. Hover detection uses kernel `WindowFromPoint` with UWP unwrapping and treats the taskbar/desktop as `Default`.
* **Per-Profile Automation** – isolate hotkeys, macros and snippets to specific apps or games.
* **Create / Configure Profile** pages with a live running-windows picker and real `.exe` icons.
* **Force Across All Profiles** – any item can be pinned to run in every profile.
* **Profile OSD** – a Neumorphic toast on the monitor under your cursor when the profile changes.

![Profiles](docs/screenshots/profiles.png)
![Application Profile Settings](docs/screenshots/profile-settings.png)

---

## Modules

### Text Expander
Type a trigger anywhere in Windows and it expands instantly (Unicode-safe, multiline supported).

![Text Expander](docs/screenshots/text-expander.png)

### Key Remapper
Low-level remapping of keys and combos, including modifier remaps (e.g. `CapsLock → Ctrl`), `MuteAudio`, and live hotkey recording.

![Key Remapper](docs/screenshots/key-remapper.png)

### System Tools
* **Window controls** – Always-on-Top, center window, boss key, ghost (click-through), window shade, borderless fullscreen.
* **Wheel controls** – `Win+Wheel` transparency, `Alt+Wheel` per-app volume, taskbar wheel to switch virtual desktops.
* **Audio** – per-app mute/volume via WASAPI, master mute.
* **Text Transformer** – UPPER / lower / Title / clean plain text on the selection.
* **Color Picker** – magnifier loupe with HEX / RGB / RGBA / HSL / HSV / CMYK output.
* **Screen OCR** – drag a region and copy its text using the built-in Windows OCR engine.
* **Sleep / Hibernate** – optional cancellable countdown (cancel with `Esc`).

![System Tools](docs/screenshots/system-tools.png)

### Gestures & Corners
* **Screen Hot Corners** – per-monitor, DPI-aware dwell triggers.
* **Mouse Stroke Gestures** – 8-direction strokes on a configurable trigger button; short strokes replay the normal click.
* **Wheel & Rocker Gestures** – trigger + wheel for volume/tabs; left+right button rockers.

![Gestures & Corners](docs/screenshots/gestures-corners.png)

### Radial Menu
A 4- or 8-slice pie wheel opened by a mouse button or hotkey, themed to your Neumorphic colors. Hover to highlight, release to run; `WASD/QEZC` also select, `Esc` cancels.

![Radial Menu](docs/screenshots/radial-menu.png)

### App Launcher
Launch apps, files, folders or URLs by typed trigger (`@calc`) or global hotkey, with a native file browser.

![App Launcher](docs/screenshots/app-launcher.png)

### Folder Creator
Scaffold folder trees with `{Name}`, `{YYYY}`, `{MM}`, `{DD}`, `{Date}`, `{Time}` tokens and numeric sequences like `Chapter [1-10]` or `Episode [01-12]`, plus seed files.

![Folder Creator](docs/screenshots/folder-creator.png)

### Auto Clicker
1–60 CPS, left/right/middle, single/double, optional click limit, global hotkey, `Esc` to stop.

![Auto Clicker](docs/screenshots/auto-clicker.png)

### Macro Recorder
Record keyboard sequences live, fixed or real-time delays, and play back **Once**, **Hold** or **Toggle**.

![Macro Recorder](docs/screenshots/macro-recorder.png)

### Screen Scanner
Watch the screen for a **pixel**, **point** or **image** and fire a click, key, macro, App Launcher item or system action on appear/disappear with once/debounce/continuous rules.

---

## Neumorphic Theme Customizer

* **91 curated presets** plus saveable custom presets.
* **Sliders** for corner radius, distance, light shadow, dark shadow and blur.
* **Custom background and accent colors** with automatic WCAG-AA text contrast.

![Neumorphic Theme Customizer](docs/screenshots/theme-customizer.png)

---

## Installation

### Prebuilt binary
Download or clone the repo and run `rust/bin/autohotkeyboard.exe` (Windows 10 / 11, x64). Settings are stored in `config.json` next to the app (created from `config.example.json` on first run).

### Build from source
Requires the [Rust toolchain](https://rustup.rs/) (stable, MSVC).

```powershell
cd rust
cargo test
cargo build --release
# output: target\release\autohotkeyboard.exe
```

> Tip: set `CARGO_TARGET_DIR` to a folder on a fast local drive to keep build artifacts out of the repo.

---

## Project Layout

```
rust/
├── Cargo.toml
├── assets/            # embedded font + app icon
├── bin/               # prebuilt autohotkeyboard.exe
└── src/
    ├── config.rs      # lossless config.json model + profile sync
    ├── theme/         # Neumorphic engine (shadows, presets, widgets)
    ├── engine/        # hooks, tray/OSD, window monitor, system tools, radial menu, scanner
    └── ui/            # egui tabs and modals
```

---

## License

MIT License. Open-source for personal and commercial use.
