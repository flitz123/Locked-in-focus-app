use crate::matcher;
use crate::models::{ActiveWindowInfo, AppInfo, RunningProcess};
use crate::platform::is_protected_process_name;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows_sys::Win32::Foundation::{CloseHandle, BOOL, FALSE, HWND, LPARAM, TRUE};
use windows_sys::Win32::System::Diagnostics::Toolhelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::keybd_event;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW, WM_CLOSE,
};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x08000000;

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn wide_slice_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end])
}

unsafe fn get_process_image_path(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if handle.is_null() {
        return String::new();
    }
    let mut buf = vec![0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
    CloseHandle(handle);
    if ok != 0 && size > 0 {
        String::from_utf16_lossy(&buf[..size as usize])
    } else {
        String::new()
    }
}

unsafe fn get_window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len > 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    }
}

fn snapshot_processes() -> Vec<(u32, u32, String)> {
    let mut list = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return list;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let name = wide_slice_to_string(&entry.szExeFile);
                list.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    list
}

fn collect_visible_window_titles() -> HashMap<u32, String> {
    struct State {
        titles: HashMap<u32, String>,
    }
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd) != 0 {
            let title = get_window_title(hwnd);
            if !title.trim().is_empty() {
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid > 0 {
                    let state = &mut *(lparam as *mut State);
                    state.titles.entry(pid).or_insert(title);
                }
            }
        }
        TRUE
    }

    let mut state = State {
        titles: HashMap::new(),
    };
    unsafe {
        EnumWindows(Some(enum_proc), &mut state as *mut State as LPARAM);
    }
    state.titles
}

pub fn get_foreground_window() -> Option<ActiveWindowInfo> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let title = get_window_title(hwnd);
        let proc_path = get_process_image_path(pid);

        let mut proc_name = Path::new(&proc_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();

        if proc_name.is_empty() && pid > 0 {
            for (p_pid, _, exe_name) in snapshot_processes() {
                if p_pid == pid {
                    proc_name = matcher::normalize_name(&exe_name);
                    break;
                }
            }
        }

        pub fn close_foreground_window(expected_pid: u32) -> bool {
            if expected_pid == 0 {
                return false;
            }
            unsafe {
                let hwnd = GetForegroundWindow();
                if hwnd.is_null() {
                    return false;
                }
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                pid == expected_pid && PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0
            }
        }

        if proc_name.is_empty() && title.is_empty() {
            return None;
        }

        Some(ActiveWindowInfo {
            name: proc_name,
            title,
            path: proc_path,
            pid,
        })
    }
}

pub fn get_running_processes() -> Vec<RunningProcess> {
    let titles = collect_visible_window_titles();
    snapshot_processes()
        .into_iter()
        .map(|(pid, _, exe_name)| {
            let base = exe_name
                .strip_suffix(".exe")
                .or_else(|| exe_name.strip_suffix(".EXE"))
                .unwrap_or(&exe_name)
                .to_lowercase();
            let title = titles.get(&pid).cloned().unwrap_or_default();
            RunningProcess {
                name: base.clone(),
                image: exe_name,
                pid,
                title,
                path: String::new(),
            }
        })
        .collect()
}

pub fn get_process_ancestor_ids(pid: u32) -> Vec<u32> {
    let procs = snapshot_processes();
    let mut parent_by_id = HashMap::with_capacity(procs.len());
    for (p_pid, ppid, _) in procs {
        parent_by_id.insert(p_pid, ppid);
    }
    let mut parents = Vec::new();
    let mut current = pid;
    while let Some(&parent) = parent_by_id.get(&current) {
        if parent == 0 || parent == current || parents.contains(&parent) {
            break;
        }
        parents.push(parent);
        current = parent;
    }
    parents
}

unsafe fn force_foreground(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    keybd_event(0, 0, 0, 0);
    ShowWindow(hwnd, SW_RESTORE);

    let fg_wnd = GetForegroundWindow();
    let mut fg_thread: u32 = 0;
    if !fg_wnd.is_null() {
        fg_thread = GetWindowThreadProcessId(fg_wnd, std::ptr::null_mut());
    }
    let current_thread = GetCurrentThreadId();
    if fg_thread != 0 && fg_thread != current_thread {
        AttachThreadInput(current_thread, fg_thread, TRUE);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        AttachThreadInput(current_thread, fg_thread, FALSE);
    } else {
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
    }
}

fn find_and_activate_window(query: &str, path_cache: &HashMap<String, String>) -> bool {
    struct Search<'a> {
        query: &'a str,
        path_cache: &'a HashMap<String, String>,
        proc_names: HashMap<u32, String>,
        activated: bool,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd) == 0 {
            return TRUE;
        }
        let search = &mut *(lparam as *mut Search);
        let title = get_window_title(hwnd);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let proc_path = get_process_image_path(pid);
        let proc_name = Path::new(&proc_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
            .or_else(|| search.proc_names.get(&pid).cloned())
            .unwrap_or_default();

        let info = ActiveWindowInfo {
            name: proc_name,
            title,
            path: proc_path,
            pid,
        };
        if matcher::matches_app(&info, search.query, search.path_cache) {
            force_foreground(hwnd);
            search.activated = true;
            return FALSE;
        }
        TRUE
    }

    let mut proc_names = HashMap::new();
    for (pid, _, exe) in snapshot_processes() {
        proc_names.insert(pid, matcher::normalize_name(&exe));
    }

    let mut search = Search {
        query,
        path_cache,
        proc_names,
        activated: false,
    };

    unsafe {
        EnumWindows(Some(enum_proc), &mut search as *mut Search as LPARAM);
    }
    search.activated
}

pub fn activate_app(app_name_or_process: &str) -> bool {
    if app_name_or_process.trim().is_empty() {
        return false;
    }

    let aliases = matcher::get_known_process_names(app_name_or_process);
    let preferred = matcher::get_preferred_process_names(app_name_or_process);
    let candidates = if !preferred.is_empty() {
        preferred
    } else {
        aliases.clone()
    };
    let empty_cache = HashMap::new();

    for alias in &candidates {
        if matcher::is_generic_process_name(alias) {
            continue;
        }
        if find_and_activate_window(alias, &empty_cache) {
            return true;
        }
    }

    let generic: Vec<String> = aliases
        .into_iter()
        .filter(|a| matcher::is_generic_process_name(a))
        .collect();
    if !generic.is_empty() {
        let running = get_running_processes();
        let has_matching = running.iter().any(|p| {
            generic.contains(&p.name.to_lowercase())
                && matcher::title_matches_app(&p.title, app_name_or_process)
        });
        if has_matching && find_and_activate_window(app_name_or_process, &empty_cache) {
            return true;
        }
    }

    false
}

fn terminate_pid_tree(
    pid: u32,
    protected_pids: &[u32],
    protected_set_names: &HashMap<u32, String>,
) -> bool {
    if pid == 0 || pid == std::process::id() || protected_pids.contains(&pid) {
        return false;
    }
    if let Some(name) = protected_set_names.get(&pid) {
        if is_protected_process_name(name) {
            return false;
        }
    }

    let procs = snapshot_processes();
    let mut to_kill = Vec::new();
    let mut queue = vec![pid];
    let mut visited = HashSet::new();
    while let Some(curr) = queue.pop() {
        if !visited.insert(curr) {
            continue;
        }
        if curr == std::process::id() || protected_pids.contains(&curr) {
            continue;
        }
        if let Some(name) = protected_set_names.get(&curr) {
            if is_protected_process_name(name) {
                continue;
            }
        }
        to_kill.push(curr);
        for (child_pid, ppid, _) in &procs {
            if *ppid == curr && !visited.contains(child_pid) {
                queue.push(*child_pid);
            }
        }
    }

    let mut killed = false;
    unsafe {
        for target_pid in to_kill {
            let handle = OpenProcess(PROCESS_TERMINATE, FALSE, target_pid);
            if !handle.is_null() {
                if TerminateProcess(handle, 1) != 0 {
                    killed = true;
                }
                CloseHandle(handle);
            }
        }
    }
    killed
}

pub fn kill_process_by_pid(pid: u32, protected_pids: &[u32]) -> bool {
    if pid == 0 || pid == std::process::id() || protected_pids.contains(&pid) {
        return false;
    }
    let procs = snapshot_processes();
    let mut name_map = HashMap::with_capacity(procs.len());
    for (p_pid, _, exe) in procs {
        name_map.insert(p_pid, matcher::normalize_name(&exe));
    }
    match name_map.get(&pid) {
        Some(name) if !is_protected_process_name(name) => {
            terminate_pid_tree(pid, protected_pids, &name_map)
        }
        _ => false,
    }
}

pub fn kill_process(app_name_or_process: &str, protected_pids: &[u32]) -> bool {
    if app_name_or_process.trim().is_empty() {
        return false;
    }
    let aliases = matcher::get_known_process_names(app_name_or_process);
    let running = get_running_processes();
    let mut name_map = HashMap::with_capacity(running.len());
    for proc in &running {
        name_map.insert(proc.pid, proc.name.clone());
    }

    let mut killed_any = false;
    for alias in &aliases {
        let alias_lower = matcher::normalize_name(alias);
        if is_protected_process_name(&alias_lower) {
            continue;
        }
        let is_generic = matcher::is_generic_process_name(&alias_lower);
        let matching_pids: Vec<u32> = running
            .iter()
            .filter(|proc| {
                let proc_norm = matcher::normalize_name(&proc.name);
                if proc_norm != alias_lower {
                    return false;
                }
                if is_generic && !matcher::title_matches_app(&proc.title, app_name_or_process) {
                    return false;
                }
                true
            })
            .map(|proc| proc.pid)
            .collect();

        for pid in matching_pids {
            if terminate_pid_tree(pid, protected_pids, &name_map) {
                killed_any = true;
            }
        }
    }

    killed_any
}

fn shell_open(target: &str) -> bool {
    let op = to_wide_null("open");
    let file = to_wide_null(target);
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOW,
        )
    };
    (res as isize) > 32
}

pub fn launch_app(app_name_or_path: &str) -> bool {
    if app_name_or_path.trim().is_empty() {
        return false;
    }

    if app_name_or_path
        .to_ascii_lowercase()
        .starts_with("shell:appsfolder\\")
    {
        return shell_open(app_name_or_path);
    }

    if Path::new(app_name_or_path).exists() {
        if shell_open(app_name_or_path) {
            return true;
        }
        return Command::new("cmd.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/C", "start", "", app_name_or_path])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok();
    }

    let base_name = app_name_or_path
        .strip_suffix(".exe")
        .or_else(|| app_name_or_path.strip_suffix(".EXE"))
        .unwrap_or(app_name_or_path);
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let sys32_path = PathBuf::from(&system_root)
        .join("System32")
        .join(format!("{base_name}.exe"));
    if sys32_path.exists() {
        if let Some(s) = sys32_path.to_str() {
            if shell_open(s) {
                return true;
            }
        }
    }

    if let Ok(output) = Command::new("where.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .arg(app_name_or_path)
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(first_line) = stdout.lines().next() {
                let verified = first_line.trim();
                if !verified.is_empty() && shell_open(verified) {
                    return true;
                }
            }
        }
    }

    false
}

pub fn scan_installed_apps() -> Vec<AppInfo> {
    let mut apps = Vec::new();

    // 1. Microsoft Office apps
    let office_apps = [
        ("Microsoft Word", "WINWORD.EXE"),
        ("Microsoft Excel", "EXCEL.EXE"),
        ("Microsoft PowerPoint", "POWERPNT.EXE"),
        ("Microsoft Outlook", "OUTLOOK.EXE"),
        ("Microsoft OneNote", "ONENOTE.EXE"),
        ("Microsoft Access", "MSACCESS.EXE"),
        ("Microsoft Publisher", "MSPUB.EXE"),
        ("Microsoft Teams", "Teams.exe"),
    ];
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let base_roots = [
        PathBuf::from(r"C:\Program Files\Microsoft Office\root\Office16"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft Office\root\Office16"),
        PathBuf::from(r"C:\Program Files\Microsoft Office\Office16"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft Office\Office16"),
        PathBuf::from(r"C:\Program Files\Microsoft Office\root\Office15"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft Office\root\Office15"),
        PathBuf::from(r"C:\Program Files\Microsoft 365\Office16"),
        PathBuf::from(&local_app_data).join("Microsoft\\Teams\\current"),
        PathBuf::from(&local_app_data).join("Microsoft\\WindowsApps"),
    ];
    for (name, exe) in office_apps {
        for root in &base_roots {
            let target = root.join(exe);
            if target.exists() {
                apps.push(AppInfo {
                    name: name.to_string(),
                    app_type: "Microsoft Office & Business".to_string(),
                    executable: target.to_string_lossy().to_string(),
                    path: root.to_string_lossy().to_string(),
                    publisher: "Microsoft Corporation".to_string(),
                    category: None,
                });
                break;
            }
        }
    }

    // 2. Built-in Windows apps
    let system32 =
        PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string()))
            .join("System32");
    let builtins = [
        (
            "Notepad",
            system32.join("notepad.exe"),
            "Productivity & Development",
        ),
        (
            "Calculator",
            system32.join("calc.exe"),
            "Productivity & Development",
        ),
        (
            "Paint",
            system32.join("mspaint.exe"),
            "Media, Design & Games",
        ),
        (
            "Command Prompt",
            system32.join("cmd.exe"),
            "Productivity & Development",
        ),
        (
            "PowerShell",
            system32.join("WindowsPowerShell\\v1.0\\powershell.exe"),
            "Productivity & Development",
        ),
    ];
    for (name, exe_path, app_type) in builtins {
        if exe_path.exists() {
            apps.push(AppInfo {
                name: name.to_string(),
                app_type: app_type.to_string(),
                executable: exe_path.to_string_lossy().to_string(),
                path: system32.to_string_lossy().to_string(),
                publisher: "Microsoft Windows".to_string(),
                category: None,
            });
        }
    }

    // 3. Start Menu shortcuts (.lnk)
    let app_data = std::env::var("APPDATA").unwrap_or_default();
    let program_data = std::env::var("ProgramData").unwrap_or_default();
    let start_menus = [
        PathBuf::from(&app_data).join("Microsoft\\Windows\\Start Menu\\Programs"),
        PathBuf::from(&program_data).join("Microsoft\\Windows\\Start Menu\\Programs"),
    ];
    for base in start_menus {
        if base.exists() {
            scan_shortcut_dir(&base, 0, &mut apps);
        }
    }

    // 4. Registry Uninstall keys
    let reg_roots = [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];
    for (hive, subkey_path) in reg_roots {
        if let Ok(root_key) = RegKey::predef(hive).open_subkey_with_flags(subkey_path, KEY_READ) {
            for sub_name in root_key.enum_keys().flatten() {
                if let Ok(subkey) = root_key.open_subkey_with_flags(&sub_name, KEY_READ) {
                    let sys_comp: u32 = subkey.get_value("SystemComponent").unwrap_or(0);
                    let parent_key: Result<String, _> = subkey.get_value("ParentKeyName");
                    if sys_comp == 1 || parent_key.is_ok() {
                        continue;
                    }
                    let display_name: String = match subkey.get_value("DisplayName") {
                        Ok(n) => n,
                        Err(_) => continue,
                    };
                    let publisher: String = subkey
                        .get_value("Publisher")
                        .unwrap_or_else(|_| "Installed Application".to_string());
                    let raw_icon: String = subkey.get_value("DisplayIcon").unwrap_or_default();
                    let icon_exe = raw_icon
                        .split(',')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_matches('"')
                        .to_string();
                    let exe = if icon_exe.to_lowercase().ends_with(".exe")
                        && Path::new(&icon_exe).exists()
                    {
                        icon_exe
                    } else {
                        String::new()
                    };
                    let install_loc: String = subkey
                        .get_value("InstallLocation")
                        .unwrap_or_default()
                        .trim()
                        .trim_matches('"')
                        .to_string();
                    let path = if !install_loc.is_empty() && Path::new(&install_loc).exists() {
                        install_loc
                    } else {
                        String::new()
                    };

                    apps.push(AppInfo {
                        name: display_name,
                        app_type: "Installed Application".to_string(),
                        executable: exe,
                        path,
                        publisher,
                        category: None,
                    });
                }
            }
        }
    }

    // 5. Chrome & Edge PWAs
    let pwa_dirs = [
        PathBuf::from(&app_data).join("Microsoft\\Windows\\Start Menu\\Programs\\Chrome Apps"),
        PathBuf::from(&app_data).join("Microsoft\\Windows\\Start Menu\\Programs\\Edge Apps"),
    ];
    for pwa_dir in pwa_dirs {
        if let Ok(entries) = std::fs::read_dir(&pwa_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("lnk"))
                    .unwrap_or(false)
                {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        apps.push(AppInfo {
                            name: stem.to_string(),
                            app_type: "Progressive Web App (PWA)".to_string(),
                            executable: p.to_string_lossy().to_string(),
                            path: pwa_dir.to_string_lossy().to_string(),
                            publisher: "PWA".to_string(),
                            category: None,
                        });
                    }
                }
            }
        }
    }

    // 6. Currently running processes with interactive windows
    let skip_running = [
        "electron",
        "locked-in",
        "locked-in-focus",
        "antigravity ide",
        "explorer",
        "shellexperiencehost",
        "searchapp",
        "systemsettings",
        "taskhostw",
        "applicationframehost",
        "svchost",
        "conhost",
    ];
    for proc in get_running_processes() {
        let lower = proc.name.to_lowercase();
        if skip_running.contains(&lower.as_str()) {
            continue;
        }
        let title_tail = proc
            .title
            .rsplit(" - ")
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let display_name = if title_tail.len() > 2 && title_tail.len() < 30 {
            title_tail
        } else {
            proc.name.clone()
        };
        apps.push(AppInfo {
            name: display_name,
            app_type: "Running Application".to_string(),
            executable: proc.image,
            path: String::new(),
            publisher: "Active Application".to_string(),
            category: None,
        });
    }

    // Enumerate packaged Windows apps, which do not have traditional install entries.
    if let Ok(output) = Command::new("powershell.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Get-StartApps | Select-Object Name, AppID | ConvertTo-Json -Compress",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if output.status.success() {
            let json = String::from_utf8_lossy(&output.stdout);
            let parsed: Result<serde_json::Value, _> = serde_json::from_str(&json);
            if let Ok(value) = parsed {
                let entries = value.as_array().cloned().unwrap_or_else(|| vec![value]);
                for entry in entries {
                    let name = entry
                        .get("Name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let app_id = entry
                        .get("AppID")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    if name.is_empty() || app_id.is_empty() {
                        continue;
                    }
                    apps.push(AppInfo {
                        name: name.to_string(),
                        app_type: "Windows Packaged Application".to_string(),
                        executable: format!("shell:AppsFolder\\{app_id}"),
                        path: app_id.to_string(),
                        publisher: "Windows App Package".to_string(),
                        category: None,
                    });
                }
            }
        }
    }

    apps
}

fn scan_shortcut_dir(dir: &Path, depth: usize, apps: &mut Vec<AppInfo>) {
    if depth > 4 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_shortcut_dir(&path, depth + 1, apps);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false)
        {
            if let Some(raw_name) = path.file_stem().and_then(|s| s.to_str()) {
                let lower = raw_name.to_lowercase();
                if lower.contains("uninstall")
                    || lower.contains("documentation")
                    || lower.contains("help")
                    || lower.contains("read me")
                    || lower.contains("website")
                    || lower.contains("release notes")
                    || lower.contains("troubleshoot")
                    || lower.contains("diagnostics")
                {
                    continue;
                }
                let app_type = if [
                    "word",
                    "excel",
                    "powerpoint",
                    "outlook",
                    "onenote",
                    "teams",
                    "access",
                    "publisher",
                    "office",
                    "visio",
                    "project",
                ]
                .iter()
                .any(|kw| lower.contains(kw))
                {
                    "Microsoft Office & Business"
                } else {
                    "Installed Application"
                };
                apps.push(AppInfo {
                    name: raw_name.to_string(),
                    app_type: app_type.to_string(),
                    executable: path.to_string_lossy().to_string(),
                    path: dir.to_string_lossy().to_string(),
                    publisher: "Local Machine".to_string(),
                    category: None,
                });
            }
        }
    }
}
