# Locked In - Focus & App Blocker

A cross-platform productivity application built with **Rust** and **Tauri** for **Windows**, **macOS**, and **Linux** that helps you stay focused by monitoring and blocking distracting applications during work sessions.

## Features

- **Focus Sessions**: Selected apps are launched or activated at startup; allowed apps are optional apps the user may switch to during the session. The focus window stays running in the background during a session, and closing a selected app does not cause it to relaunch automatically
- **Application Blocking**: Block distracting applications during focus sessions
- **Smart Monitoring**: Automatic cross-platform detection of foreground applications (Win32 on Windows, `lsappinfo`/AppleScript on macOS, X11/Wayland on Linux)
- **Focus Modes**: Aggressive closes unauthorized foreground apps and restores focus; Moderate closes unauthorized apps, asks whether to reopen them for the session, and returns the focus window to the background after your choice; Lenient tracks activity without blocking. Explicitly blocked apps cannot be approved during a session.
- **Blocked Apps**: Explicitly blocked applications remain inaccessible in Aggressive and Moderate modes
- **Session Analytics**: Detailed reports on focused time, distractions, and blocked attempts with JSON export
- **Deep App Discovery**: Comprehensive scanning of installed applications (Start Menu, Registry, Office & PWAs on Windows; `.app` bundles on macOS; `.desktop` / Flatpak / Snap entries on Linux)
- **Cross-Platform Integration**: Native OS notifications, file dialogs, and launch-on-boot autostart support across Windows, macOS, and Linux

## Project Structure

- `frontend/`: Vanilla HTML/CSS/JS user interface communicating with Tauri commands and events
- `src-tauri/`: Rust backend (`focus_manager`, `scanner`, `matcher`, and `platform/{windows,macos,linux}`)

## Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (stable toolchain)
- [Node.js](https://nodejs.org/) (for `@tauri-apps/cli`)
- Platform Tauri prerequisites:
  - **Windows**: WebView2 Runtime (pre-installed on Windows 10/11)
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`)
  - **Linux**: `libwebkit2gtk-4.1-dev`, `build-essential`, `curl`, `wget`, `file`, `libxdo-dev`, `libssl-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`

## Building from Source

```bash
# Install Tauri CLI
npm install

# Run in development mode
npm run dev

# Build native installer / bundle for the current OS
npm run build

# Run Rust unit tests
npm test
```
