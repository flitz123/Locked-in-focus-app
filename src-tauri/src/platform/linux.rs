use crate::matcher;
use crate::models::{ActiveWindowInfo, AppInfo, RunningProcess};
use crate::platform::is_protected_process_name;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use sysinfo::{ProcessRefreshKind, RefreshKind, System};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, Window, CLIENT_MESSAGE_EVENT,
};
use x11rb::rust_connection::RustConnection;

fn read_proc_comm(pid: u32) -> String {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn read_proc_exe(pid: u32) -> String {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn x11_get_atom(conn: &RustConnection, name: &[u8]) -> Option<u32> {
    conn.intern_atom(false, name)
        .ok()?
        .reply()
        .ok()
        .map(|r| r.atom)
}

fn x11_get_window_pid(conn: &RustConnection, win: Window, atom_pid: u32) -> Option<u32> {
    let reply = conn
        .get_property(false, win, atom_pid, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    reply.value32()?.next()
}

fn x11_get_window_text(
    conn: &RustConnection,
    win: Window,
    atom_net_wm_name: u32,
    atom_utf8: u32,
) -> String {
    if let Ok(cookie) = conn.get_property(false, win, atom_net_wm_name, atom_utf8, 0, 1024) {
        if let Ok(reply) = cookie.reply() {
            if !reply.value.is_empty() {
                return String::from_utf8_lossy(&reply.value).trim().to_string();
            }
        }
    }
    if let Ok(cookie) =
        conn.get_property(false, win, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 1024)
    {
        if let Ok(reply) = cookie.reply() {
            if !reply.value.is_empty() {
                return String::from_utf8_lossy(&reply.value).trim().to_string();
            }
        }
    }
    String::new()
}

fn x11_get_wm_class(conn: &RustConnection, win: Window) -> String {
    if let Ok(cookie) =
        conn.get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
    {
        if let Ok(reply) = cookie.reply() {
            if !reply.value.is_empty() {
                let parts: Vec<&str> = std::str::from_utf8(&reply.value)
                    .unwrap_or("")
                    .split('\0')
                    .filter(|s| !s.is_empty())
                    .collect();
                if let Some(last) = parts.last() {
                    return last.to_string();
                }
            }
        }
    }
    String::new()
}

fn get_foreground_via_x11() -> Option<ActiveWindowInfo> {
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen_num)?.root;
    let atom_active = x11_get_atom(&conn, b"_NET_ACTIVE_WINDOW")?;
    let atom_pid = x11_get_atom(&conn, b"_NET_WM_PID")?;
    let atom_net_wm_name = x11_get_atom(&conn, b"_NET_WM_NAME")?;
    let atom_utf8 = x11_get_atom(&conn, b"UTF8_STRING")?;

    let reply = conn
        .get_property(false, root, atom_active, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let active_win = reply.value32()?.next()?;
    if active_win == 0 {
        return None;
    }

    let pid = x11_get_window_pid(&conn, active_win, atom_pid).unwrap_or(0);
    let title = x11_get_window_text(&conn, active_win, atom_net_wm_name, atom_utf8);
    let wm_class = x11_get_wm_class(&conn, active_win);
    let path = if pid > 0 { read_proc_exe(pid) } else { String::new() };
    let comm = if pid > 0 { read_proc_comm(pid) } else { String::new() };
    let name = if !comm.is_empty() { comm } else { wm_class };

    if name.is_empty() && title.is_empty() {
        return None;
    }

    Some(ActiveWindowInfo {
        name,
        title,
        path,
        pid,
    })
}

fn get_foreground_via_wayland() -> Option<ActiveWindowInfo> {
    // Hyprland
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        if let Ok(out) = Command::new("hyprctl").args(["activewindow", "-j"]).output() {
            if out.status.success() {
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                    let pid = val.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let title = val
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let class = val
                        .get("class")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let path = if pid > 0 { read_proc_exe(pid) } else { String::new() };
                    let comm = if pid > 0 { read_proc_comm(pid) } else { String::new() };
                    let name = if !comm.is_empty() { comm } else { class };
                    if !name.is_empty() || !title.is_empty() {
                        return Some(ActiveWindowInfo {
                            name,
                            title,
                            path,
                            pid,
                        });
                    }
                }
            }
        }
    }

    // Sway
    if std::env::var_os("SWAYSOCK").is_some() {
        if let Ok(out) = Command::new("swaymsg").args(["-t", "get_tree"]).output() {
            if out.status.success() {
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                    if let Some(info) = find_sway_focused(&val) {
                        return Some(info);
                    }
                }
            }
        }
    }

    None
}

fn find_sway_focused(node: &serde_json::Value) -> Option<ActiveWindowInfo> {
    if node.get("focused").and_then(|v| v.as_bool()) == Some(true) {
        let pid = node.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let title = node
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let app_id = node
            .get("app_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let path = if pid > 0 { read_proc_exe(pid) } else { String::new() };
        let comm = if pid > 0 { read_proc_comm(pid) } else { String::new() };
        let name = if !comm.is_empty() { comm } else { app_id };
        if !name.is_empty() || !title.is_empty() {
            return Some(ActiveWindowInfo {
                name,
                title,
                path,
                pid,
            });
        }
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(arr) = node.get(key).and_then(|v| v.as_array()) {
            for child in arr {
                if let Some(found) = find_sway_focused(child) {
                    return Some(found);
                }
            }
        }
    }
    None
}

pub fn get_foreground_window() -> Option<ActiveWindowInfo> {
    get_foreground_via_x11().or_else(get_foreground_via_wayland)
}

fn collect_x11_window_titles() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    let (conn, screen_num) = match x11rb::connect(None) {
        Ok(c) => c,
        Err(_) => return map,
    };
    let root = match conn.setup().roots.get(screen_num) {
        Some(s) => s.root,
        None => return map,
    };
    let (atom_list, atom_pid, atom_name, atom_utf8) = match (
        x11_get_atom(&conn, b"_NET_CLIENT_LIST"),
        x11_get_atom(&conn, b"_NET_WM_PID"),
        x11_get_atom(&conn, b"_NET_WM_NAME"),
        x11_get_atom(&conn, b"UTF8_STRING"),
    ) {
        (Some(a), Some(b), Some(c), Some(d)) => (a, b, c, d),
        _ => return map,
    };

    if let Ok(cookie) = conn.get_property(false, root, atom_list, AtomEnum::WINDOW, 0, 4096) {
        if let Ok(reply) = cookie.reply() {
            if let Some(wins) = reply.value32() {
                for win in wins {
                    if let Some(pid) = x11_get_window_pid(&conn, win, atom_pid) {
                        let title = x11_get_window_text(&conn, win, atom_name, atom_utf8);
                        if !title.is_empty() {
                            map.entry(pid).or_insert(title);
                        }
                    }
                }
            }
        }
    }
    map
}

pub fn get_running_processes() -> Vec<RunningProcess> {
    let titles = collect_x11_window_titles();
    let mut sys = System::new_with_specifics(
        RefreshKind::new().with_processes(ProcessRefreshKind::new()),
    );
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

    sys.processes()
        .iter()
        .map(|(pid, proc_info)| {
            let pid_u32 = pid.as_u32();
            let raw_name = proc_info.name().to_string_lossy().to_string();
            let exe = proc_info
                .exe()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            RunningProcess {
                name: matcher::normalize_name(&raw_name),
                image: raw_name,
                pid: pid_u32,
                title: titles.get(&pid_u32).cloned().unwrap_or_default(),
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

    // 1. X11 _NET_ACTIVE_WINDOW client message
    if let Ok((conn, screen_num)) = x11rb::connect(None) {
        if let Some(screen) = conn.setup().roots.get(screen_num) {
            let root = screen.root;
            if let (Some(atom_list), Some(atom_active), Some(atom_pid), Some(atom_name), Some(atom_utf8)) = (
                x11_get_atom(&conn, b"_NET_CLIENT_LIST"),
                x11_get_atom(&conn, b"_NET_ACTIVE_WINDOW"),
                x11_get_atom(&conn, b"_NET_WM_PID"),
                x11_get_atom(&conn, b"_NET_WM_NAME"),
                x11_get_atom(&conn, b"UTF8_STRING"),
            ) {
                if let Ok(cookie) =
                    conn.get_property(false, root, atom_list, AtomEnum::WINDOW, 0, 4096)
                {
                    if let Ok(reply) = cookie.reply() {
                        if let Some(wins) = reply.value32() {
                            let empty_cache = HashMap::new();
                            for win in wins {
                                let pid = x11_get_window_pid(&conn, win, atom_pid).unwrap_or(0);
                                let title = x11_get_window_text(&conn, win, atom_name, atom_utf8);
                                let wm_class = x11_get_wm_class(&conn, win);
                                let path = if pid > 0 { read_proc_exe(pid) } else { String::new() };
                                let comm = if pid > 0 { read_proc_comm(pid) } else { String::new() };
                                let info = ActiveWindowInfo {
                                    name: if !comm.is_empty() { comm } else { wm_class },
                                    title,
                                    path,
                                    pid,
                                };
                                if matcher::matches_app(&info, app_name_or_process, &empty_cache) {
                                    let event = ClientMessageEvent::new(
                                        32,
                                        win,
                                        atom_active,
                                        [1, 0, 0, 0, 0],
                                    );
                                    let _ = conn.send_event(
                                        false,
                                        root,
                                        EventMask::SUBSTRUCTURE_REDIRECT
                                            | EventMask::SUBSTRUCTURE_NOTIFY,
                                        event,
                                    );
                                    let _ = conn.flush();
                                    return true;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Wayland compositor fallbacks
    let empty_cache = HashMap::new();
    let running = get_running_processes();
    for proc in running {
        let info = ActiveWindowInfo {
            name: proc.name.clone(),
            title: proc.title.clone(),
            path: proc.path.clone(),
            pid: proc.pid,
        };
        if matcher::matches_app(&info, app_name_or_process, &empty_cache) {
            if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
                && Command::new("hyprctl")
                    .args(["dispatch", "focuswindow", &format!("pid:{}", proc.pid)])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            {
                return true;
            }
            if std::env::var_os("SWAYSOCK").is_some()
                && Command::new("swaymsg")
                    .args([&format!("[pid={}] focus", proc.pid)])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            {
                return true;
            }
        }
    }

    false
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

fn clean_desktop_exec(exec_line: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut quote_char = '"';

    for ch in exec_line.chars() {
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            } else {
                current.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                parts.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }

    parts
        .into_iter()
        .filter(|arg| {
            !matches!(
                arg.as_str(),
                "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%i" | "%c" | "%k" | "%v" | "%m"
            )
        })
        .collect()
}

pub fn launch_app(app_name_or_path: &str) -> bool {
    if app_name_or_path.trim().is_empty() {
        return false;
    }

    if app_name_or_path.ends_with(".desktop") && Path::new(app_name_or_path).exists() {
        if let Ok(content) = std::fs::read_to_string(app_name_or_path) {
            if let Some(exec_val) = parse_desktop_field(&content, "Exec") {
                let args = clean_desktop_exec(&exec_val);
                if let Some((cmd, rest)) = args.split_first() {
                    if Command::new(cmd)
                        .args(rest)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .is_ok()
                    {
                        return true;
                    }
                }
            }
        }
        if let Some(desktop_id) = Path::new(app_name_or_path)
            .file_name()
            .and_then(|s| s.to_str())
        {
            if Command::new("gtk-launch")
                .arg(desktop_id)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
            {
                return true;
            }
        }
    }

    let args = clean_desktop_exec(app_name_or_path);
    if let Some((cmd, rest)) = args.split_first() {
        if Command::new(cmd)
            .args(rest)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
        {
            return true;
        }
    }

    false
}

fn parse_desktop_field(content: &str, key: &str) -> Option<String> {
    let mut in_entry = false;
    let prefix = format!("{key}=");
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if in_entry {
            if let Some(val) = trimmed.strip_prefix(&prefix) {
                let clean = val.trim();
                if !clean.is_empty() {
                    return Some(clean.to_string());
                }
            }
        }
    }
    None
}

pub fn scan_installed_apps() -> Vec<AppInfo> {
    let mut apps = Vec::new();
    let home = std::env::var("HOME").unwrap_or_default();
    let desktop_dirs = [
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from(&home).join(".local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from(&home).join(".local/share/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/snapd/desktop/applications"),
    ];

    for dir in desktop_dirs {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("desktop") {
                    if let Ok(content) = std::fs::read_to_string(&p) {
                        let no_display = parse_desktop_field(&content, "NoDisplay")
                            .map(|v| v.eq_ignore_ascii_case("true"))
                            .unwrap_or(false);
                        let hidden = parse_desktop_field(&content, "Hidden")
                            .map(|v| v.eq_ignore_ascii_case("true"))
                            .unwrap_or(false);
                        if no_display || hidden {
                            continue;
                        }
                        if let Some(name) = parse_desktop_field(&content, "Name") {
                            let exec_raw = parse_desktop_field(&content, "Exec").unwrap_or_default();
                            let exec_cmd = clean_desktop_exec(&exec_raw)
                                .into_iter()
                                .next()
                                .unwrap_or_default();
                            apps.push(AppInfo {
                                name,
                                app_type: "Linux Application".to_string(),
                                executable: p.to_string_lossy().to_string(),
                                path: exec_cmd,
                                publisher: "Linux".to_string(),
                                category: None,
                            });
                        }
                    }
                }
            }
        }
    }

    apps
}
