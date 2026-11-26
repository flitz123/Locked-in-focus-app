use crate::matcher;
use crate::models::{ActiveWindowInfo, AppInfo, RunningProcess};
use crate::platform::is_protected_process_name;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use sysinfo::{ProcessRefreshKind, RefreshKind, System};

pub fn get_foreground_window() -> Option<ActiveWindowInfo> {
    // `lsappinfo` works without macOS Accessibility permissions for frontmost app PID, name, and bundle path.
    let front_asn = Command::new("lsappinfo")
        .arg("front")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    if !front_asn.is_empty() {
        if let Ok(info_out) = Command::new("lsappinfo")
            .args(["info", "-only", "pid,name,bundlepath", &front_asn])
            .output()
        {
            if info_out.status.success() {
                let text = String::from_utf8_lossy(&info_out.stdout);
                let mut pid: u32 = 0;
                let mut name = String::new();
                let mut bundle_path = String::new();
                for line in text.lines() {
                    let trimmed = line.trim();
                    if let Some(val) = trimmed.strip_prefix("\"pid\"=") {
                        pid = val.trim().parse::<u32>().unwrap_or(0);
                    } else if let Some(val) = trimmed.strip_prefix("\"LSDisplayName\"=") {
                        name = val.trim().trim_matches('"').to_string();
                    } else if let Some(val) = trimmed.strip_prefix("\"CFBundleName\"=") {
                        if name.is_empty() {
                            name = val.trim().trim_matches('"').to_string();
                        }
                    } else if let Some(val) = trimmed.strip_prefix("\"LSBundlePath\"=") {
                        bundle_path = val.trim().trim_matches('"').to_string();
                    }
                }
                let title = get_frontmost_window_title().unwrap_or_default();
                if !name.is_empty() || pid > 0 {
                    return Some(ActiveWindowInfo {
                        name,
                        title,
                        path: bundle_path,
                        pid,
                    });
                }
            }
        }
    }

    // Fallback to AppleScript if lsappinfo did not yield an active app
    let script = r#"
        tell application "System Events"
            set frontProc to first application process whose frontmost is true
            set pName to name of frontProc
            set pId to unix id of frontProc
            set wTitle to ""
            try
                set wTitle to name of first window of frontProc
            end try
            return (pId as text) & "|" & pName & "|" & wTitle
        end tell
    "#;
    if let Ok(out) = Command::new("osascript").args(["-e", script]).output() {
        if out.status.success() {
            let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let mut parts = line.splitn(3, '|');
            let pid = parts
                .next()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .unwrap_or(0);
            let name = parts.next().unwrap_or("").trim().to_string();
            let title = parts.next().unwrap_or("").trim().to_string();
            if !name.is_empty() || !title.is_empty() {
                return Some(ActiveWindowInfo {
                    name,
                    title,
                    path: String::new(),
                    pid,
                });
            }
        }
    }
    None
}

fn get_frontmost_window_title() -> Option<String> {
    let script = r#"
        tell application "System Events"
            set frontProc to first application process whose frontmost is true
            return name of first window of frontProc
        end tell
    "#;
    Command::new("osascript")
        .args(["-e", script])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

pub fn get_running_processes() -> Vec<RunningProcess> {
    let mut sys = System::new_with_specifics(
        RefreshKind::new().with_processes(ProcessRefreshKind::new()),
    );
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

    sys.processes()
        .iter()
        .map(|(pid, proc_info)| {
            let name = proc_info.name().to_string_lossy().to_string();
            let exe = proc_info
                .exe()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            RunningProcess {
                name: matcher::normalize_name(&name),
                image: name,
                pid: pid.as_u32(),
                title: String::new(),
                path: exe,
            }
        })
        .collect()
}

pub fn get_process_ancestor_ids(pid: u32) -> Vec<u32> {
    crate::platform::get_ancestor_pids_via_sysinfo(pid)
}

pub fn activate_app(app_name_or_process: &str) -> bool {
    if app_name_or_process.trim().is_empty() {
        return false;
    }

    if Path::new(app_name_or_process).exists() {
        if Command::new("open")
            .arg(app_name_or_process)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return true;
        }
    }

    if Command::new("open")
        .args(["-a", app_name_or_process])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return true;
    }

    let escaped = app_name_or_process.replace('"', "\\\"");
    let script = format!("tell application \"{escaped}\" to activate");
    Command::new("osascript")
        .args(["-e", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn send_terminate_signal(pid: u32) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    unsafe {
        if libc::kill(pid as libc::pid_t, libc::SIGTERM) == 0 {
            return true;
        }
        libc::kill(pid as libc::pid_t, libc::SIGKILL) == 0
    }
}

pub fn kill_process_by_pid(pid: u32, protected_pids: &[u32]) -> bool {
    if pid == 0 || pid == std::process::id() || protected_pids.contains(&pid) {
        return false;
    }
    let running = get_running_processes();
    let target = running.iter().find(|p| p.pid == pid);
    match target {
        Some(p) if !is_protected_process_name(&p.name) => send_terminate_signal(pid),
        _ => false,
    }
}

pub fn kill_process(app_name_or_process: &str, protected_pids: &[u32]) -> bool {
    if app_name_or_process.trim().is_empty() {
        return false;
    }
    let running = get_running_processes();
    let empty_cache = HashMap::new();
    let mut killed_any = false;

    for proc in &running {
        if proc.pid == std::process::id() || protected_pids.contains(&proc.pid) {
            continue;
        }
        if is_protected_process_name(&proc.name) {
            continue;
        }
        let info = ActiveWindowInfo {
            name: proc.name.clone(),
            title: proc.title.clone(),
            path: proc.path.clone(),
            pid: proc.pid,
        };
        if matcher::matches_app(&info, app_name_or_process, &empty_cache) {
            if send_terminate_signal(proc.pid) {
                killed_any = true;
            }
        }
    }

    killed_any
}

pub fn launch_app(app_name_or_path: &str) -> bool {
    if app_name_or_path.trim().is_empty() {
        return false;
    }
    if Path::new(app_name_or_path).exists() {
        return Command::new("open")
            .arg(app_name_or_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok();
    }
    if Command::new("open")
        .args(["-a", app_name_or_path])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return true;
    }
    Command::new(app_name_or_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

pub fn scan_installed_apps() -> Vec<AppInfo> {
    let mut apps = Vec::new();
    let home = std::env::var("HOME").unwrap_or_default();
    let app_dirs = [
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
        PathBuf::from(&home).join("Applications"),
        PathBuf::from(&home).join("Applications/Chrome Apps.localized"),
        PathBuf::from(&home).join("Applications/Edge Apps.localized"),
    ];

    for dir in app_dirs {
        if dir.exists() {
            scan_app_bundles(&dir, 0, &mut apps);
        }
    }

    apps
}

fn scan_app_bundles(dir: &Path, depth: usize, apps: &mut Vec<AppInfo>) {
    if depth > 2 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let is_app = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("app"))
            .unwrap_or(false);
        if is_app {
            let fallback_name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Mac App")
                .to_string();
            let app_name = read_bundle_display_name(&path).unwrap_or(fallback_name);
            let is_pwa = dir.to_string_lossy().contains("Chrome Apps")
                || dir.to_string_lossy().contains("Edge Apps");
            apps.push(AppInfo {
                name: app_name,
                app_type: if is_pwa {
                    "Progressive Web App (PWA)".to_string()
                } else {
                    "Mac Application".to_string()
                },
                executable: path.to_string_lossy().to_string(),
                path: path.to_string_lossy().to_string(),
                publisher: if is_pwa {
                    "PWA".to_string()
                } else {
                    "macOS".to_string()
                },
                category: None,
            });
        } else {
            scan_app_bundles(&path, depth + 1, apps);
        }
    }
}

fn read_bundle_display_name(app_bundle: &Path) -> Option<String> {
    let plist_path = app_bundle.join("Contents/Info.plist");
    let val = plist::Value::from_file(plist_path).ok()?;
    let dict = val.as_dictionary()?;
    dict.get("CFBundleDisplayName")
        .or_else(|| dict.get("CFBundleName"))
        .and_then(|v| v.as_string())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
