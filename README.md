# Locked In - Focus & App Blocker

A cross-platform productivity application built with **Rust** and **Tauri** for **Windows**, **macOS**, and **Linux** that helps you stay focused by monitoring and blocking distracting applications during work sessions.

## Features

- **Focus Sessions**: Selected apps are launched or activated at startup and relaunched if they close during a session; allowed apps are optional apps the user may switch to. The focus window stays running in the background during a session; closing it ends the session and shows the summary
- **Application Blocking**: Block distracting applications during focus sessions
- **Smart Monitoring**: Automatic cross-platform detection of foreground applications (Win32 on Windows, `lsappinfo`/AppleScript on macOS, X11/Wayland on Linux)
- **Focus Modes**: Aggressive closes unauthorized foreground apps and restores focus; Moderate closes unauthorized apps, asks whether to reopen them for the session, and returns the focus window to the background after your choice; Lenient tracks activity without blocking. Explicitly blocked apps cannot be approved during a session.
- **Blocked Apps**: Explicitly blocked applications remain inaccessible in Aggressive and Moderate modes
- **Session Analytics**: Detailed reports on focused time, distractions, and blocked attempts with JSON export
- **Deep App Discovery**: Scans installed applications, Windows Start Menu and packaged apps, Registry entries, Office apps, PWAs, and running apps on Windows; `.app` bundles on macOS; `.desktop` / Flatpak / Snap entries on Linux
- **Website Blocking**: Add HTTP/HTTPS sites to the block list; the Chrome/Edge companion extension closes matching tabs and blocks matching site navigations while a focus session is active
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

### Browser website blocking

The app's website list is enforced in Chrome and Edge by the bundled companion extension. In the browser, open `chrome://extensions` or `edge://extensions`, enable Developer mode, select **Load unpacked**, and choose the extension folder shown in App Management. The extension requires permission to inspect web navigations so it can close tabs matching the list. Keep Locked-In running while a session is active; the extension communicates with its read-only local bridge at `127.0.0.1:43871`. Website blocks apply during sessions and are removed when a session ends. Other browsers require a compatible companion extension.

The bridge binds only to the loopback interface and exposes the configured website list and session-active state to the extension. It does not modify the system hosts file or require administrator access.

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
