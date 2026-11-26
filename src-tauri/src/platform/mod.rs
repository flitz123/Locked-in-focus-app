use crate::models::{ActiveWindowInfo, AppInfo, RunningProcess};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

pub trait PlatformBackend: Send + Sync {
    fn get_foreground_window(&self) -> Option<ActiveWindowInfo>;
    fn get_running_processes(&self) -> Vec<RunningProcess>;
    fn get_process_ancestor_ids(&self, pid: u32) -> Vec<u32>;
    fn activate_app(&self, app_name_or_process: &str) -> bool;
    fn is_process_running(
        &self,
        app_name_or_process: &str,
        running_procs: Option<&[RunningProcess]>,
    ) -> bool;
    fn kill_process(&self, app_name_or_process: &str, protected_pids: &[u32]) -> bool;
    fn kill_process_by_pid(&self, pid: u32, protected_pids: &[u32]) -> bool;
    fn close_foreground_window(&self, _pid: u32) -> bool {
        false
    }
    fn launch_app(&self, app_name_or_path: &str) -> bool;
    fn scan_installed_apps(&self) -> Vec<AppInfo>;
}

pub struct SystemPlatform;

impl PlatformBackend for SystemPlatform {
    fn get_foreground_window(&self) -> Option<ActiveWindowInfo> {
        #[cfg(target_os = "windows")]
        return windows::get_foreground_window();
        #[cfg(target_os = "macos")]
        return macos::get_foreground_window();
        #[cfg(target_os = "linux")]
        return linux::get_foreground_window();
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        None
    }

    fn get_running_processes(&self) -> Vec<RunningProcess> {
        #[cfg(target_os = "windows")]
        return windows::get_running_processes();
        #[cfg(target_os = "macos")]
        return macos::get_running_processes();
        #[cfg(target_os = "linux")]
        return linux::get_running_processes();
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        Vec::new()
    }

    fn get_process_ancestor_ids(&self, pid: u32) -> Vec<u32> {
        #[cfg(target_os = "windows")]
        return windows::get_process_ancestor_ids(pid);
        #[cfg(target_os = "macos")]
        return macos::get_process_ancestor_ids(pid);
        #[cfg(target_os = "linux")]
        return linux::get_process_ancestor_ids(pid);
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        Vec::new()
    }

    fn activate_app(&self, app_name_or_process: &str) -> bool {
        #[cfg(target_os = "windows")]
        return windows::activate_app(app_name_or_process);
        #[cfg(target_os = "macos")]
        return macos::activate_app(app_name_or_process);
        #[cfg(target_os = "linux")]
        return linux::activate_app(app_name_or_process);
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        false
    }

    fn is_process_running(
        &self,
        app_name_or_process: &str,
        running_procs: Option<&[RunningProcess]>,
    ) -> bool {
        if app_name_or_process.trim().is_empty() {
            return false;
        }
        let owned;
        let procs = match running_procs {
            Some(list) => list,
            None => {
                owned = self.get_running_processes();
                &owned
            }
        };
        is_process_running_in_list(app_name_or_process, procs)
    }

    fn kill_process(&self, app_name_or_process: &str, protected_pids: &[u32]) -> bool {
        #[cfg(target_os = "windows")]
        return windows::kill_process(app_name_or_process, protected_pids);
        #[cfg(target_os = "macos")]
        return macos::kill_process(app_name_or_process, protected_pids);
        #[cfg(target_os = "linux")]
        return linux::kill_process(app_name_or_process, protected_pids);
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        false
    }

    fn kill_process_by_pid(&self, pid: u32, protected_pids: &[u32]) -> bool {
        #[cfg(target_os = "windows")]
        return windows::kill_process_by_pid(pid, protected_pids);
        #[cfg(target_os = "macos")]
        return macos::kill_process_by_pid(pid, protected_pids);
        #[cfg(target_os = "linux")]
        return linux::kill_process_by_pid(pid, protected_pids);
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        false
    }

    fn close_foreground_window(&self, pid: u32) -> bool {
        #[cfg(target_os = "windows")]
        return windows::close_foreground_window(pid);
        #[cfg(not(target_os = "windows"))]
        {
            let _ = pid;
            false
        }
    }

    fn launch_app(&self, app_name_or_path: &str) -> bool {
        #[cfg(target_os = "windows")]
        return windows::launch_app(app_name_or_path);
        #[cfg(target_os = "macos")]
        return macos::launch_app(app_name_or_path);
        #[cfg(target_os = "linux")]
        return linux::launch_app(app_name_or_path);
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        false
    }

    fn scan_installed_apps(&self) -> Vec<AppInfo> {
        #[cfg(target_os = "windows")]
        return windows::scan_installed_apps();
        #[cfg(target_os = "macos")]
        return macos::scan_installed_apps();
        #[cfg(target_os = "linux")]
        return linux::scan_installed_apps();
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        Vec::new()
    }
}

pub fn is_process_running_in_list(
    app_name_or_process: &str,
    running_procs: &[RunningProcess],
) -> bool {
    let aliases = crate::matcher::get_known_process_names(app_name_or_process);
    for proc in running_procs {
        let proc_lower = crate::matcher::normalize_name(&proc.name);
        let title_lower = proc.title.to_lowercase();
        let proc_alpha = crate::matcher::alpha_numeric_only(&proc_lower);

        for alias in &aliases {
            let alias_lower = crate::matcher::normalize_name(alias);
            let alias_alpha = crate::matcher::alpha_numeric_only(&alias_lower);
            if proc_lower == alias_lower
                || (!proc_alpha.is_empty() && !alias_alpha.is_empty() && proc_alpha == alias_alpha)
            {
                if crate::matcher::is_generic_process_name(&alias_lower)
                    && !crate::matcher::title_matches_app(&title_lower, app_name_or_process)
                {
                    continue;
                }
                return true;
            }
        }
        if matches!(
            proc_lower.as_str(),
            "applicationframehost" | "msedge" | "chrome" | "brave" | "firefox"
        ) && crate::matcher::title_matches_app(&title_lower, app_name_or_process)
        {
            return true;
        }
    }
    false
}

pub fn is_protected_process_name(name: &str) -> bool {
    let lower = crate::matcher::normalize_name(name);
    if lower.is_empty() {
        return true;
    }
    if lower.starts_with("electron")
        || lower.contains("locked-in")
        || lower.contains("lockedinfocus")
        || lower.contains("antigravity")
    {
        return true;
    }
    matches!(
        lower.as_str(),
        // Shared / self
        "locked-in"
            | "locked-in-focus"
            | "locked-in focus"
            | "locked-in focus app"
            | "lockedinfocus"
            | "lockedinfocusapp"
            | "electron"
            | "node"
            // Windows critical
            | "explorer"
            | "csrss"
            | "smss"
            | "services"
            | "lsass"
            | "winlogon"
            | "dwm"
            | "svchost"
            | "taskhostw"
            | "sihost"
            | "system"
            | "idle"
            | "runtimebroker"
            | "shellexperiencehost"
            | "searchapp"
            | "textinputhost"
            | "conhost"
            | "windowhelper"
            // macOS critical
            | "launchd"
            | "kernel_task"
            | "windowserver"
            | "loginwindow"
            | "dock"
            | "finder"
            | "systemuiserver"
            | "controlcenter"
            | "notificationcenter"
            | "spotlight"
            // Linux critical
            | "systemd"
            | "init"
            | "dbus-daemon"
            | "gnome-shell"
            | "plasmashell"
            | "kwin_x11"
            | "kwin_wayland"
            | "xorg"
            | "xwayland"
            | "sway"
            | "hyprland"
            | "pipewire"
            | "wireplumber"
            | "pulseaudio"
    )
}

pub fn get_ancestor_pids_via_sysinfo(pid: u32) -> Vec<u32> {
    use sysinfo::{Pid, ProcessRefreshKind, RefreshKind, System};
    let mut sys =
        System::new_with_specifics(RefreshKind::new().with_processes(ProcessRefreshKind::new()));
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

    let mut parents = Vec::new();
    let mut current = Pid::from_u32(pid);
    while let Some(proc_info) = sys.process(current) {
        if let Some(parent_pid) = proc_info.parent() {
            let parent_u32 = parent_pid.as_u32();
            if parent_u32 == 0 || parent_u32 == current.as_u32() || parents.contains(&parent_u32) {
                break;
            }
            parents.push(parent_u32);
            current = parent_pid;
        } else {
            break;
        }
    }
    parents
}
