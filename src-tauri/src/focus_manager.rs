use crate::matcher;
use crate::models::{
    ActionResult, ActiveWindowInfo, AppLists, ApprovalRequestPayload, ApprovalResult,
    DesktopNotificationPayload, DistractionDetail, FocusSettings, FocusUpdatePayload,
    ManualAppEntry, ManualAppResult, PersistedData, RawPersistedData, SessionInfo,
    SessionStartSettings, SessionStatus, SessionSummary, SessionUpdatePayload, SettingsResult,
    AppUsageDetail,
};
use crate::platform::PlatformBackend;
use crate::scanner::AppScanner;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub trait UiBridge: Send + Sync {
    fn emit_session_update(&self, payload: SessionUpdatePayload);
    fn emit_focus_update(&self, payload: FocusUpdatePayload);
    fn emit_session_summary(&self, payload: SessionSummary);
    fn emit_approval_request(&self, payload: ApprovalRequestPayload);
    fn emit_desktop_notification(&self, payload: DesktopNotificationPayload, show_native: bool);
    fn minimize_window(&self);
    fn restore_and_focus_window(&self);
}

#[derive(Debug, Clone)]
pub struct PendingApproval {
    pub app_name: String,
    pub app_key: String,
    pub blocked: bool,
    pub launch_target: String,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Default)]
pub struct DistractionCounter {
    pub time_spent: f64,
    pub attempts: u64,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn parse_app_list(list: &[Value]) -> Vec<String> {
    list.iter()
        .filter_map(|v| {
            if let Some(s) = v.as_str() {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            } else if let Some(name) = v.get("name").and_then(|n| n.as_str()) {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            } else {
                None
            }
        })
        .collect()
}

pub struct FocusManager {
    pub platform: Arc<dyn PlatformBackend>,
    pub ui: Arc<dyn UiBridge>,
    pub scanner: AppScanner,

    pub session_active: bool,
    pub current_session: Option<SessionInfo>,
    pub selected_apps: HashSet<String>,
    pub allowed_apps: HashSet<String>,
    pub blocked_apps: HashSet<String>,
    pub session_stats: Vec<SessionSummary>,
    pub pending_approvals: HashMap<String, PendingApproval>,
    pub pending_approval_apps: HashMap<String, String>,
    pub temporary_allowed_apps: HashSet<String>,
    pub parent_process_ids: HashSet<u32>,
    pub settings: FocusSettings,

    pub notification_cooldowns: HashMap<String, u64>,
    pub last_global_notification_time: u64,

    pub data_path: PathBuf,
    pub fallback_data_path: Option<PathBuf>,

    pub session_start_time: Option<u64>,
    pub focused_time: f64,
    pub distracted_time: f64,
    pub blocked_attempts: u64,
    pub last_window_check_ms: Option<u64>,
    pub current_active_app: Option<String>,
    pub distraction_apps: HashMap<String, DistractionCounter>,
    pub app_usage_time: HashMap<String, f64>,
    pub last_active_app_name: Option<String>,
    pub session_generation: u64,
}

impl FocusManager {
    pub fn new(
        platform: Arc<dyn PlatformBackend>,
        ui: Arc<dyn UiBridge>,
        data_path: PathBuf,
        fallback_data_path: Option<PathBuf>,
    ) -> Self {
        let scanner = AppScanner::new(Arc::clone(&platform));
        Self {
            platform,
            ui,
            scanner,
            session_active: false,
            current_session: None,
            selected_apps: HashSet::new(),
            allowed_apps: HashSet::new(),
            blocked_apps: HashSet::new(),
            session_stats: Vec::new(),
            pending_approvals: HashMap::new(),
            pending_approval_apps: HashMap::new(),
            temporary_allowed_apps: HashSet::new(),
            parent_process_ids: HashSet::new(),
            settings: FocusSettings::default(),
            notification_cooldowns: HashMap::new(),
            last_global_notification_time: 0,
            data_path,
            fallback_data_path,
            session_start_time: None,
            focused_time: 0.0,
            distracted_time: 0.0,
            blocked_attempts: 0,
            last_window_check_ms: None,
            current_active_app: None,
            distraction_apps: HashMap::new(),
            app_usage_time: HashMap::new(),
            last_active_app_name: None,
            session_generation: 0,
        }
    }

    pub fn get_focus_app_process_ids(&self) -> Vec<u32> {
        let mut pids = vec![std::process::id()];
        for &ppid in &self.parent_process_ids {
            if !pids.contains(&ppid) {
                pids.push(ppid);
            }
        }
        pids
    }

    pub fn is_app_blocked(&self, active_info: &ActiveWindowInfo) -> bool {
        matcher::find_matching_app_in_set(
            &self.blocked_apps,
            active_info,
            &self.scanner.app_path_cache,
        )
        .is_some()
    }

    pub fn is_app_name_blocked(&self, app_name: &str) -> bool {
        let info = ActiveWindowInfo {
            name: app_name.to_string(),
            title: String::new(),
            path: String::new(),
            pid: 0,
        };
        self.is_app_blocked(&info)
    }

    pub fn load_data(&mut self) -> ActionResult {
        let content_opt = if self.data_path.exists() {
            std::fs::read_to_string(&self.data_path).ok()
        } else if let Some(ref fb) = self.fallback_data_path {
            if fb.exists() {
                std::fs::read_to_string(fb).ok()
            } else {
                None
            }
        } else {
            None
        };

        if let Some(content) = content_opt {
            match serde_json::from_str::<RawPersistedData>(&content) {
                Ok(raw) => {
                    self.selected_apps = parse_app_list(&raw.selected_apps).into_iter().collect();
                    self.allowed_apps = parse_app_list(&raw.allowed_apps).into_iter().collect();
                    self.blocked_apps = parse_app_list(&raw.blocked_apps).into_iter().collect();
                    self.session_stats = raw.session_stats;
                    if let Some(s) = raw.settings {
                        self.settings = s;
                    }
                    return ActionResult {
                        success: true,
                        error: None,
                        message: None,
                    };
                }
                Err(_) => {
                    self.initialize_default_data();
                    let _ = self.save_data();
                    return ActionResult {
                        success: true,
                        error: None,
                        message: None,
                    };
                }
            }
        }

        self.initialize_default_data();
        ActionResult {
            success: true,
            error: None,
            message: None,
        }
    }

    pub fn initialize_default_data(&mut self) {
        self.selected_apps.clear();
        self.allowed_apps.clear();
        self.blocked_apps.clear();
        self.session_stats.clear();
        self.settings = FocusSettings::default();
    }

    pub fn save_data(&self) -> ActionResult {
        let mut selected: Vec<String> = self.selected_apps.iter().cloned().collect();
        let mut allowed: Vec<String> = self.allowed_apps.iter().cloned().collect();
        let mut blocked: Vec<String> = self.blocked_apps.iter().cloned().collect();
        selected.sort();
        allowed.sort();
        blocked.sort();

        let data = PersistedData {
            selected_apps: selected,
            allowed_apps: allowed,
            blocked_apps: blocked,
            session_stats: self.session_stats.clone(),
            settings: self.settings.clone(),
        };

        if let Some(parent) = self.data_path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                return ActionResult {
                    success: false,
                    error: Some(e.to_string()),
                    message: None,
                };
            }
        }

        match serde_json::to_string_pretty(&data) {
            Ok(json) => match std::fs::write(&self.data_path, json) {
                Ok(_) => ActionResult {
                    success: true,
                    error: None,
                    message: None,
                },
                Err(e) => ActionResult {
                    success: false,
                    error: Some(e.to_string()),
                    message: None,
                },
            },
            Err(e) => ActionResult {
                success: false,
                error: Some(e.to_string()),
                message: None,
            },
        }
    }

    pub fn save_settings(&mut self, new_settings: FocusSettings) -> SettingsResult {
        self.settings = new_settings;
        let save_res = self.save_data();
        if !save_res.success {
            return SettingsResult {
                success: false,
                settings: None,
                error: save_res.error,
            };
        }
        SettingsResult {
            success: true,
            settings: Some(self.settings.clone()),
            error: None,
        }
    }

    pub fn get_settings(&self) -> FocusSettings {
        self.settings.clone()
    }

    pub fn get_app_lists(&self) -> AppLists {
        let mut selected: Vec<String> = self.selected_apps.iter().cloned().collect();
        let mut allowed: Vec<String> = self.allowed_apps.iter().cloned().collect();
        let mut blocked: Vec<String> = self.blocked_apps.iter().cloned().collect();
        selected.sort();
        allowed.sort();
        blocked.sort();
        AppLists {
            selected_apps: selected,
            allowed_apps: allowed,
            blocked_apps: blocked,
        }
    }

    pub fn get_session_stats(&self) -> Vec<SessionSummary> {
        self.session_stats.clone()
    }

    pub fn get_session_status(&self) -> SessionStatus {
        SessionStatus {
            active: self.session_active,
            session: self.current_session.clone(),
            focused_time: self.focused_time.round() as u64,
            distracted_time: self.distracted_time.round() as u64,
            blocked_attempts: self.blocked_attempts,
        }
    }

    pub fn send_desktop_notification(
        &mut self,
        title: &str,
        body: &str,
        notif_type: &str,
        app_key: Option<&str>,
        force: bool,
    ) -> bool {
        let now = now_ms();
        let key = app_key.unwrap_or(title).to_lowercase().trim().to_string();

        if !force {
            if now.saturating_sub(self.last_global_notification_time) < 8000 {
                return false;
            }
            if let Some(&last_app_time) = self.notification_cooldowns.get(&key) {
                if now.saturating_sub(last_app_time) < 45000 {
                    return false;
                }
            }
        }

        self.last_global_notification_time = now;
        if !key.is_empty() {
            self.notification_cooldowns.insert(key, now);
        }

        self.ui.emit_desktop_notification(
            DesktopNotificationPayload {
                title: title.to_string(),
                body: body.to_string(),
                notif_type: notif_type.to_string(),
            },
            true,
        );
        true
    }

    pub fn start_session(&mut self, start_settings: SessionStartSettings) -> (StartSessionResult, Option<(u64, u64)>) {
        if self.session_active {
            return (
                StartSessionResult {
                    success: false,
                    session_id: None,
                    session: None,
                    message: None,
                    error: Some("Session is already active".to_string()),
                },
                None,
            );
        }

        if self.selected_apps.is_empty() {
            return (
                StartSessionResult {
                    success: false,
                    session_id: None,
                    session: None,
                    message: None,
                    error: Some("Please select at least one application before starting the focus session".to_string()),
                },
                None,
            );
        }

        let has_focusable = self
            .selected_apps
            .iter()
            .chain(self.allowed_apps.iter())
            .any(|app_name| !self.is_app_name_blocked(app_name));

        if !has_focusable {
            return (
                StartSessionResult {
                    success: false,
                    session_id: None,
                    session: None,
                    message: None,
                    error: Some("All selected and allowed applications are blocked".to_string()),
                },
                None,
            );
        }

        let mut merged = self.settings.clone();
        if let Some(ci) = start_settings.check_interval {
            merged.check_interval = ci;
        }
        if let Some(fm) = start_settings.focus_mode {
            merged.focus_mode = fm;
        }
        if let Some(n) = start_settings.notifications {
            merged.notifications = n;
        }
        if let Some(a) = start_settings.auto_start {
            merged.auto_start = a;
        }

        if !matches!(
            merged.focus_mode.as_str(),
            "aggressive" | "moderate" | "lenient"
        ) {
            merged.focus_mode = "moderate".to_string();
        }

        let ancestors = self.platform.get_process_ancestor_ids(std::process::id());
        self.parent_process_ids = ancestors.into_iter().filter(|&p| p > 0).collect();

        let now = now_ms();
        self.session_active = true;
        self.session_generation += 1;
        let gen = self.session_generation;
        self.session_start_time = Some(now);
        self.focused_time = 0.0;
        self.distracted_time = 0.0;
        self.blocked_attempts = 0;
        self.last_window_check_ms = Some(now);
        self.distraction_apps.clear();
        self.app_usage_time.clear();
        self.temporary_allowed_apps.clear();
        self.pending_approvals.clear();
        self.pending_approval_apps.clear();
        self.notification_cooldowns.clear();
        self.last_global_notification_time = 0;
        self.current_active_app = None;
        self.last_active_app_name = None;

        let session_name = start_settings
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "Focus Session".to_string());

        let mut selected: Vec<String> = self.selected_apps.iter().cloned().collect();
        let mut allowed: Vec<String> = self.allowed_apps.iter().cloned().collect();
        let mut blocked: Vec<String> = self.blocked_apps.iter().cloned().collect();
        selected.sort();
        allowed.sort();
        blocked.sort();

        let session = SessionInfo {
            id: now.to_string(),
            name: session_name,
            start_time: now,
            settings: merged.clone(),
            selected_apps: selected.clone(),
            allowed_apps: allowed,
            blocked_apps: blocked,
        };
        self.current_session = Some(session.clone());

        if merged.focus_mode == "aggressive" || merged.focus_mode == "moderate" {
            self.close_blocked_apps();
        }

        self.initial_launch_apps();
        self.ui.minimize_window();

        let requested_interval = merged.check_interval.max(500);
        let check_interval = if merged.focus_mode == "aggressive" {
            requested_interval.min(500)
        } else {
            requested_interval
        };

        if merged.notifications {
            let preview: Vec<String> = selected.into_iter().take(3).collect();
            self.send_desktop_notification(
                "Focus Session Started (Locked In)",
                &format!(
                    "Mode: {}. Locked into: {}",
                    merged.focus_mode,
                    preview.join(", ")
                ),
                "success",
                None,
                true,
            );
        }

        self.ui.emit_session_update(SessionUpdatePayload {
            active: true,
            session: Some(session.clone()),
        });

        (
            StartSessionResult {
                success: true,
                session_id: Some(session.id.clone()),
                session: Some(session),
                message: Some("Focus session started successfully".to_string()),
                error: None,
            },
            Some((check_interval, gen)),
        )
    }

    pub fn stop_session(&mut self) -> StopSessionResult {
        if !self.session_active {
            return StopSessionResult {
                success: false,
                summary: None,
                message: None,
                error: Some("No active session to stop".to_string()),
            };
        }

        self.session_active = false;
        self.session_generation += 1;
        self.temporary_allowed_apps.clear();
        self.pending_approvals.clear();
        self.pending_approval_apps.clear();

        let end_time = now_ms();
        let start_time = self.session_start_time.unwrap_or(end_time);
        let total_duration = ((end_time.saturating_sub(start_time) as f64) / 1000.0)
            .round()
            .max(1.0) as u64;
        let focused_sec = self.focused_time.round() as u64;
        let distracted_sec = self.distracted_time.round() as u64;
        let total_tracked = focused_sec + distracted_sec;
        let productivity = if total_tracked > 0 {
            (((focused_sec as f64 / total_tracked as f64) * 100.0).round() as u64).min(100)
        } else {
            100
        };

        let mut distraction_details: Vec<DistractionDetail> = self
            .distraction_apps
            .iter()
            .map(|(app_name, data)| DistractionDetail {
                app_name: app_name.clone(),
                time_spent: data.time_spent.round() as u64,
                attempts: data.attempts.max(1),
            })
            .collect();
        distraction_details.sort_by(|a, b| b.time_spent.cmp(&a.time_spent));

        let mut app_usage_breakdown: Vec<AppUsageDetail> = self
            .app_usage_time
            .iter()
            .map(|(app_name, time)| AppUsageDetail {
                app_name: app_name.clone(),
                time_spent: time.round() as u64,
            })
            .collect();
        app_usage_breakdown.sort_by(|a, b| b.time_spent.cmp(&a.time_spent));

        let (session_id, session_name) = match &self.current_session {
            Some(s) => (s.id.clone(), s.name.clone()),
            None => (end_time.to_string(), "Focus Session".to_string()),
        };

        let summary = SessionSummary {
            session_id,
            session_name,
            start_time,
            end_time,
            total_duration,
            focused_time: focused_sec,
            distracted_time: distracted_sec,
            blocked_attempts: self.blocked_attempts,
            productivity,
            selected_apps: self.selected_apps.iter().cloned().collect(),
            allowed_apps: self.allowed_apps.iter().cloned().collect(),
            blocked_apps: self.blocked_apps.iter().cloned().collect(),
            distraction_details,
            app_usage_breakdown,
        };

        self.session_stats.insert(0, summary.clone());
        let _ = self.save_data();

        if self.settings.notifications {
            self.send_desktop_notification(
                "Focus Session Complete!",
                &format!(
                    "Productivity Score: {}%. Focused: {}m {}s",
                    productivity,
                    focused_sec / 60,
                    focused_sec % 60
                ),
                "success",
                None,
                true,
            );
        }

        self.ui.restore_and_focus_window();
        self.ui.emit_session_update(SessionUpdatePayload {
            active: false,
            session: None,
        });
        self.ui.emit_session_summary(summary.clone());

        self.current_session = None;
        self.session_start_time = None;

        StopSessionResult {
            success: true,
            summary: Some(summary),
            message: Some("Session ended successfully".to_string()),
            error: None,
        }
    }

    pub fn run_monitoring_tick(&mut self, default_interval_ms: u64) {
        if !self.session_active {
            return;
        }

        let now = now_ms();
        let delta_seconds = match self.last_window_check_ms {
            Some(prev) => ((now.saturating_sub(prev)) as f64 / 1000.0).max(0.01),
            None => (default_interval_ms as f64) / 1000.0,
        };
        self.last_window_check_ms = Some(now);

        let (mode, notifications_enabled) = match &self.current_session {
            Some(s) => (s.settings.focus_mode.clone(), s.settings.notifications),
            None => (self.settings.focus_mode.clone(), self.settings.notifications),
        };

        // 1. Snapshot running processes & enforce blocked apps in background
        let running_procs = self.platform.get_running_processes();
        let protected_pids = self.get_focus_app_process_ids();

        if !self.blocked_apps.is_empty() && (mode == "aggressive" || mode == "moderate") {
            let blocked_list: Vec<String> = self.blocked_apps.iter().cloned().collect();
            for blocked_app in blocked_list {
                if self
                    .platform
                    .is_process_running(&blocked_app, Some(&running_procs))
                {
                    let terminated = self.platform.kill_process(&blocked_app, &protected_pids);
                    if notifications_enabled {
                        let title = if terminated {
                            "Application Blocked"
                        } else {
                            "Blocked App Still Running"
                        };
                        let body = if terminated {
                            format!("🔒 \"{blocked_app}\" is blocked during your focus session and has been closed.")
                        } else {
                            format!("\"{blocked_app}\" could not be closed. Focus enforcement will continue.")
                        };
                        self.send_desktop_notification(
                            title,
                            &body,
                            "error",
                            Some(&blocked_app),
                            false,
                        );
                    }
                }
            }
        }

        // 2. Detect active foreground window
        let active_app = match self.platform.get_foreground_window() {
            Some(fg) if !fg.name.is_empty() || !fg.title.is_empty() => fg,
            _ => {
                self.last_active_app_name = None;
                return;
            }
        };

        let active_name = if !active_app.name.is_empty() {
            active_app.name.clone()
        } else {
            active_app.title.clone()
        };

        let is_self = matcher::is_focus_app(&active_app, &protected_pids);
        let matched_selected = matcher::find_matching_app_in_set(
            &self.selected_apps,
            &active_app,
            &self.scanner.app_path_cache,
        );
        let matched_allowed = matcher::find_matching_app_in_set(
            &self.allowed_apps,
            &active_app,
            &self.scanner.app_path_cache,
        );
        let matched_temp_allowed = matcher::find_matching_app_in_set(
            &self.temporary_allowed_apps,
            &active_app,
            &self.scanner.app_path_cache,
        );
        let matched_blocked = matcher::find_matching_app_in_set(
            &self.blocked_apps,
            &active_app,
            &self.scanner.app_path_cache,
        );
        let is_shell = matcher::is_system_shell(&active_name);
        let is_new_distraction = self.last_active_app_name.as_deref() != Some(active_name.as_str());

        if is_self {
            self.focused_time += delta_seconds;
            self.current_active_app = Some("Locked-In Focus App".to_string());
            self.send_focus_update("Locked-In Focus App", "focused");
        } else if let Some(blocked_name) = matched_blocked {
            self.distracted_time += delta_seconds;
            self.current_active_app = Some(blocked_name.clone());
            if is_new_distraction {
                self.blocked_attempts += 1;
            }
            let entry = self
                .distraction_apps
                .entry(blocked_name.clone())
                .or_default();
            entry.time_spent += delta_seconds;
            if is_new_distraction {
                entry.attempts += 1;
            }

            if mode == "aggressive" || mode == "moderate" {
                self.close_active_application(&active_app);
                if is_new_distraction {
                    self.bring_selected_apps_to_foreground();
                    self.request_app_approval(&blocked_name, true, &blocked_name);
                }
            } else if mode == "lenient" && notifications_enabled && is_new_distraction {
                let key = format!("blocked_{}", matcher::normalize_name(&blocked_name));
                self.send_desktop_notification(
                    "Blocked App Activity (Lenient Mode)",
                    &format!("\"{blocked_name}\" is blocked in your app list, but Lenient mode only tracks activity."),
                    "warning",
                    Some(&key),
                    false,
                );
            }
            self.send_focus_update(&blocked_name, "blocked");
        } else if let Some(display_name) = matched_selected
            .or(matched_allowed)
            .or(matched_temp_allowed)
        {
            self.focused_time += delta_seconds;
            self.current_active_app = Some(display_name.clone());
            *self.app_usage_time.entry(display_name.clone()).or_insert(0.0) += delta_seconds;
            self.send_focus_update(&display_name, "focused");
        } else if is_shell {
            // OS shell navigation, ignore
        } else {
            let distraction_name = if active_name.is_empty() {
                "Unauthorized Window".to_string()
            } else {
                active_name.clone()
            };
            self.current_active_app = Some(distraction_name.clone());
            let attempt_key = matcher::normalize_name(&distraction_name);
            self.distracted_time += delta_seconds;
            if is_new_distraction {
                self.blocked_attempts += 1;
            }
            let entry = self
                .distraction_apps
                .entry(distraction_name.clone())
                .or_default();
            entry.time_spent += delta_seconds;
            if is_new_distraction {
                entry.attempts += 1;
            }

            let first_selected = self
                .selected_apps
                .iter()
                .next()
                .cloned()
                .unwrap_or_else(|| "Selected Task".to_string());

            if mode == "aggressive" {
                self.close_active_application(&active_app);
                self.bring_selected_apps_to_foreground();
                if notifications_enabled && is_new_distraction {
                    let key = format!("distraction_{attempt_key}");
                    self.send_desktop_notification(
                        "Application Blocked (Aggressive Mode)",
                        &format!("\"{distraction_name}\" is not part of your focus session and has been closed."),
                        "warning",
                        Some(&key),
                        false,
                    );
                }
            } else if mode == "moderate" {
                if is_new_distraction {
                    self.close_active_application(&active_app);
                    self.bring_selected_apps_to_foreground();
                    let launch_target = if !active_app.path.is_empty() {
                        active_app.path.clone()
                    } else if !active_app.name.is_empty() {
                        active_app.name.clone()
                    } else {
                        distraction_name.clone()
                    };
                    self.request_app_approval(&distraction_name, false, &launch_target);
                }
            } else if mode == "lenient" && notifications_enabled && is_new_distraction {
                let key = format!("distraction_{attempt_key}");
                self.send_desktop_notification(
                    "Focus Check (Lenient Mode)",
                    &format!("Currently in \"{distraction_name}\". Remember your focus goal: {first_selected}"),
                    "info",
                    Some(&key),
                    false,
                );
            }

            self.send_focus_update(&distraction_name, "distracted");
        }

        self.last_active_app_name = Some(active_name);
    }

    fn send_focus_update(&self, app_name: &str, status: &str) {
        self.ui.emit_focus_update(FocusUpdatePayload {
            app: app_name.to_string(),
            status: status.to_string(),
            focused_time: self.focused_time.round() as u64,
            distracted_time: self.distracted_time.round() as u64,
            blocked_attempts: self.blocked_attempts,
        });
    }

    pub fn initial_launch_apps(&self) {
        let mut selected: Vec<String> = self.selected_apps.iter().cloned().collect();
        selected.sort();
        for app_name in selected {
            if self.is_app_name_blocked(&app_name) {
                continue;
            }
            let running = self.platform.is_process_running(&app_name, None);
            if running {
                if !self.platform.activate_app(&app_name) {
                    let _ = self.open_app(&app_name);
                }
            } else {
                let _ = self.open_app(&app_name);
            }
        }
    }

    pub fn bring_selected_apps_to_foreground(&self) -> bool {
        let mut selected: Vec<String> = self.selected_apps.iter().cloned().collect();
        selected.sort();
        for app_name in selected {
            if self.is_app_name_blocked(&app_name) {
                continue;
            }
            if self.platform.activate_app(&app_name) || self.open_app(&app_name) {
                return true;
            }
        }

        let mut allowed: Vec<String> = self.allowed_apps.iter().cloned().collect();
        allowed.sort();
        for app_name in allowed {
            if self.is_app_name_blocked(&app_name) {
                continue;
            }
            if self.platform.activate_app(&app_name) || self.open_app(&app_name) {
                return true;
            }
        }

        false
    }

    pub fn close_active_application(&self, active_app: &ActiveWindowInfo) -> bool {
        let protected_pids = self.get_focus_app_process_ids();
        if matcher::is_focus_app(active_app, &protected_pids) {
            return false;
        }
        let mut closed = if active_app.pid > 0 {
            self.platform
                .kill_process_by_pid(active_app.pid, &protected_pids)
        } else {
            false
        };
        if !closed && !protected_pids.contains(&active_app.pid) && !active_app.name.is_empty() {
            closed = self
                .platform
                .kill_process(&active_app.name, &protected_pids);
        }
        closed
    }

    pub fn close_blocked_apps(&self) {
        let protected_pids = self.get_focus_app_process_ids();
        for app_name in &self.blocked_apps {
            let _ = self.platform.kill_process(app_name, &protected_pids);
        }
    }

    pub fn open_app(&self, app_name_or_path: &str) -> bool {
        if app_name_or_path.trim().is_empty() {
            return false;
        }
        let norm = matcher::normalize_name(app_name_or_path);
        if let Some(cached) = self
            .scanner
            .app_path_cache
            .get(&norm)
            .or_else(|| self.scanner.app_path_cache.get(&app_name_or_path.to_lowercase()))
        {
            if Path::new(cached).exists() {
                return self.platform.launch_app(cached);
            }
        }

        for app in &self.scanner.detected_apps {
            if matcher::normalize_name(&app.name) == norm
                || app.name.eq_ignore_ascii_case(app_name_or_path)
            {
                let target = if !app.executable.is_empty() {
                    &app.executable
                } else {
                    &app.path
                };
                if !target.is_empty() && Path::new(target).exists() {
                    return self.platform.launch_app(target);
                }
            }
        }

        self.platform.launch_app(app_name_or_path)
    }

    pub fn request_app_approval(&mut self, app_name: &str, blocked: bool, launch_target: &str) {
        let app_key = matcher::normalize_name(app_name);
        let now = now_ms();

        if let Some(existing_id) = self.pending_approval_apps.get(&app_key).cloned() {
            if let Some(existing_req) = self.pending_approvals.get(&existing_id) {
                if now.saturating_sub(existing_req.created_at_ms) < 120_000 {
                    self.ui.restore_and_focus_window();
                    self.ui.emit_approval_request(ApprovalRequestPayload {
                        request_id: existing_id,
                        app_name: existing_req.app_name.clone(),
                        blocked: existing_req.blocked,
                    });
                    return;
                }
            }
            self.pending_approvals.remove(&existing_id);
            self.pending_approval_apps.remove(&app_key);
        }

        let request_id = format!("{now}-{}", self.pending_approvals.len() + 1);
        self.pending_approvals.insert(
            request_id.clone(),
            PendingApproval {
                app_name: app_name.to_string(),
                app_key: app_key.clone(),
                blocked,
                launch_target: launch_target.to_string(),
                created_at_ms: now,
            },
        );
        self.pending_approval_apps
            .insert(app_key, request_id.clone());

        self.ui.restore_and_focus_window();
        self.ui.emit_approval_request(ApprovalRequestPayload {
            request_id,
            app_name: app_name.to_string(),
            blocked,
        });
    }

    pub fn handle_app_approval_response(
        &mut self,
        request_id: &str,
        approved: bool,
    ) -> ApprovalResult {
        let req = match self.pending_approvals.remove(request_id) {
            Some(r) => r,
            None => {
                return ApprovalResult {
                    success: false,
                    allowed: None,
                    error: Some("Approval request expired".to_string()),
                }
            }
        };

        if self
            .pending_approval_apps
            .get(&req.app_key)
            .map(|id| id == request_id)
            .unwrap_or(false)
        {
            self.pending_approval_apps.remove(&req.app_key);
        }

        if req.blocked {
            self.bring_selected_apps_to_foreground();
            self.ui.minimize_window();
            return ApprovalResult {
                success: true,
                allowed: Some(false),
                error: None,
            };
        }

        if approved {
            self.temporary_allowed_apps.insert(req.app_name.clone());
            let target = if req.launch_target.is_empty() {
                &req.app_name
            } else {
                &req.launch_target
            };
            if !self.open_app(target) {
                self.temporary_allowed_apps.remove(&req.app_name);
                return ApprovalResult {
                    success: false,
                    allowed: None,
                    error: Some(format!("Could not open {}", req.app_name)),
                };
            }
            self.ui.minimize_window();
            return ApprovalResult {
                success: true,
                allowed: Some(true),
                error: None,
            };
        }

        self.bring_selected_apps_to_foreground();
        self.ui.minimize_window();
        ApprovalResult {
            success: true,
            allowed: Some(false),
            error: None,
        }
    }

    pub fn add_app_manually(
        &mut self,
        app_name: &str,
        app_type: &str,
        category: &str,
    ) -> ManualAppResult {
        let clean_name = app_name.trim().to_string();
        if clean_name.is_empty() {
            return ManualAppResult {
                success: false,
                app: None,
                error: Some("App name cannot be empty".to_string()),
            };
        }

        let cache = &self.scanner.app_path_cache;
        self.selected_apps
            .retain(|a| !matcher::apps_match(a, &clean_name, cache));
        self.allowed_apps
            .retain(|a| !matcher::apps_match(a, &clean_name, cache));
        self.blocked_apps
            .retain(|a| !matcher::apps_match(a, &clean_name, cache));

        match category {
            "selected" => {
                self.selected_apps.insert(clean_name.clone());
            }
            "allowed" => {
                self.allowed_apps.insert(clean_name.clone());
            }
            "blocked" => {
                self.blocked_apps.insert(clean_name.clone());
            }
            _ => {
                return ManualAppResult {
                    success: false,
                    app: None,
                    error: Some(format!("Unknown category: {category}")),
                };
            }
        }

        let _ = self.save_data();
        ManualAppResult {
            success: true,
            app: Some(ManualAppEntry {
                name: clean_name,
                app_type: app_type.to_string(),
                category: category.to_string(),
            }),
            error: None,
        }
    }

    pub fn remove_app(&mut self, app_name: &str) -> ActionResult {
        let clean = app_name.trim();
        let cache = &self.scanner.app_path_cache;
        let prev_total =
            self.selected_apps.len() + self.allowed_apps.len() + self.blocked_apps.len();

        self.selected_apps
            .retain(|a| !matcher::apps_match(a, clean, cache));
        self.allowed_apps
            .retain(|a| !matcher::apps_match(a, clean, cache));
        self.blocked_apps
            .retain(|a| !matcher::apps_match(a, clean, cache));

        let new_total =
            self.selected_apps.len() + self.allowed_apps.len() + self.blocked_apps.len();
        if new_total < prev_total {
            let _ = self.save_data();
            ActionResult {
                success: true,
                error: None,
                message: None,
            }
        } else {
            ActionResult {
                success: false,
                error: Some("Application not found in any list".to_string()),
                message: None,
            }
        }
    }

    pub fn clear_all_data(&mut self) -> ActionResult {
        self.initialize_default_data();
        self.save_data()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AppInfo, RunningProcess};
    use std::sync::Mutex;

    struct MockPlatform {
        foreground: Mutex<Option<ActiveWindowInfo>>,
        running_procs: Mutex<Vec<RunningProcess>>,
        ancestors: Mutex<Vec<u32>>,
        activate_returns: Mutex<bool>,
        launch_returns: Mutex<bool>,
        killed_pids: Mutex<Vec<(u32, Vec<u32>)>>,
        killed_names: Mutex<Vec<String>>,
        activated_apps: Mutex<Vec<String>>,
        launched_apps: Mutex<Vec<String>>,
    }

    impl MockPlatform {
        fn new() -> Self {
            Self {
                foreground: Mutex::new(None),
                running_procs: Mutex::new(Vec::new()),
                ancestors: Mutex::new(vec![1010, 2020]),
                activate_returns: Mutex::new(true),
                launch_returns: Mutex::new(true),
                killed_pids: Mutex::new(Vec::new()),
                killed_names: Mutex::new(Vec::new()),
                activated_apps: Mutex::new(Vec::new()),
                launched_apps: Mutex::new(Vec::new()),
            }
        }
    }

    impl PlatformBackend for MockPlatform {
        fn get_foreground_window(&self) -> Option<ActiveWindowInfo> {
            self.foreground.lock().unwrap().clone()
        }
        fn get_running_processes(&self) -> Vec<RunningProcess> {
            self.running_procs.lock().unwrap().clone()
        }
        fn get_process_ancestor_ids(&self, _pid: u32) -> Vec<u32> {
            self.ancestors.lock().unwrap().clone()
        }
        fn activate_app(&self, app_name_or_process: &str) -> bool {
            self.activated_apps
                .lock()
                .unwrap()
                .push(app_name_or_process.to_string());
            *self.activate_returns.lock().unwrap()
        }
        fn is_process_running(
            &self,
            _app_name_or_process: &str,
            _running_procs: Option<&[RunningProcess]>,
        ) -> bool {
            false
        }
        fn kill_process(&self, app_name_or_process: &str, _protected_pids: &[u32]) -> bool {
            self.killed_names
                .lock()
                .unwrap()
                .push(app_name_or_process.to_string());
            true
        }
        fn kill_process_by_pid(&self, pid: u32, protected_pids: &[u32]) -> bool {
            self.killed_pids
                .lock()
                .unwrap()
                .push((pid, protected_pids.to_vec()));
            true
        }
        fn launch_app(&self, app_name_or_path: &str) -> bool {
            self.launched_apps
                .lock()
                .unwrap()
                .push(app_name_or_path.to_string());
            *self.launch_returns.lock().unwrap()
        }
        fn scan_installed_apps(&self) -> Vec<AppInfo> {
            Vec::new()
        }
    }

    struct MockUi {
        session_updates: Mutex<Vec<SessionUpdatePayload>>,
        focus_updates: Mutex<Vec<FocusUpdatePayload>>,
        approval_requests: Mutex<Vec<ApprovalRequestPayload>>,
        minimized_count: Mutex<u32>,
        restored_count: Mutex<u32>,
    }

    impl MockUi {
        fn new() -> Self {
            Self {
                session_updates: Mutex::new(Vec::new()),
                focus_updates: Mutex::new(Vec::new()),
                approval_requests: Mutex::new(Vec::new()),
                minimized_count: Mutex::new(0),
                restored_count: Mutex::new(0),
            }
        }
    }

    impl UiBridge for MockUi {
        fn emit_session_update(&self, payload: SessionUpdatePayload) {
            self.session_updates.lock().unwrap().push(payload);
        }
        fn emit_focus_update(&self, payload: FocusUpdatePayload) {
            self.focus_updates.lock().unwrap().push(payload);
        }
        fn emit_session_summary(&self, _payload: SessionSummary) {}
        fn emit_approval_request(&self, payload: ApprovalRequestPayload) {
            self.approval_requests.lock().unwrap().push(payload);
        }
        fn emit_desktop_notification(&self, _payload: DesktopNotificationPayload, _show: bool) {}
        fn minimize_window(&self) {
            *self.minimized_count.lock().unwrap() += 1;
        }
        fn restore_and_focus_window(&self) {
            *self.restored_count.lock().unwrap() += 1;
        }
    }

    fn create_manager(mode: &str) -> (FocusManager, Arc<MockPlatform>, Arc<MockUi>) {
        let platform = Arc::new(MockPlatform::new());
        let ui = Arc::new(MockUi::new());
        let tmp = std::env::temp_dir().join(format!(
            "locked_in_test_{}_{}.json",
            std::process::id(),
            now_ms()
        ));
        let mut manager = FocusManager::new(
            Arc::clone(&platform) as Arc<dyn PlatformBackend>,
            Arc::clone(&ui) as Arc<dyn UiBridge>,
            tmp,
            None,
        );
        manager.session_active = true;
        manager.selected_apps.insert("Notepad".to_string());
        manager.settings.focus_mode = mode.to_string();
        manager.settings.notifications = false;
        manager.current_session = Some(SessionInfo {
            id: "1".to_string(),
            name: "Test".to_string(),
            start_time: now_ms(),
            settings: manager.settings.clone(),
            selected_apps: vec!["Notepad".to_string()],
            allowed_apps: vec![],
            blocked_apps: vec![],
        });
        (manager, platform, ui)
    }

    #[test]
    fn aggressive_mode_never_terminates_focus_app_process() {
        let (mut manager, platform, ui) = create_manager("aggressive");
        *platform.foreground.lock().unwrap() = Some(ActiveWindowInfo {
            name: "locked-in-focus".to_string(),
            title: "Locked-In Focus App".to_string(),
            path: String::new(),
            pid: std::process::id(),
        });

        manager.run_monitoring_tick(500);

        assert!(platform.killed_pids.lock().unwrap().is_empty());
        assert!(platform.killed_names.lock().unwrap().is_empty());
        assert!(manager.focused_time > 0.0);
        assert_eq!(ui.focus_updates.lock().unwrap().last().unwrap().status, "focused");
    }

    #[test]
    fn missing_focus_app_window_is_relaunched_when_restoring_focus() {
        let (manager, platform, _) = create_manager("moderate");
        *platform.activate_returns.lock().unwrap() = false;

        let restored = manager.bring_selected_apps_to_foreground();

        assert!(restored);
        assert_eq!(*platform.launched_apps.lock().unwrap(), vec!["Notepad"]);
    }

    #[test]
    fn starting_session_keeps_window_alive_and_minimizes_it() {
        let (mut manager, _, ui) = create_manager("aggressive");
        manager.session_active = false;
        manager.current_session = None;

        let (res, loop_cfg) = manager.start_session(SessionStartSettings {
            focus_mode: Some("aggressive".to_string()),
            notifications: Some(false),
            ..Default::default()
        });

        assert!(res.success);
        assert!(loop_cfg.is_some());
        assert!(manager.session_active);
        assert_eq!(*ui.minimized_count.lock().unwrap(), 1);
        assert!(manager.parent_process_ids.contains(&1010));
        assert!(manager.parent_process_ids.contains(&2020));
    }

    #[test]
    fn launcher_process_ancestors_are_protected_from_termination() {
        let (mut manager, platform, _) = create_manager("aggressive");
        manager.parent_process_ids.insert(5050);

        let closed = manager.close_active_application(&ActiveWindowInfo {
            name: "Code".to_string(),
            title: "Visual Studio Code".to_string(),
            path: String::new(),
            pid: 5050,
        });

        assert!(!closed);
        assert!(platform.killed_pids.lock().unwrap().is_empty());
        assert!(platform.killed_names.lock().unwrap().is_empty());
    }

    #[test]
    fn unavailable_foreground_window_does_not_trigger_enforcement() {
        let (mut manager, platform, ui) = create_manager("moderate");
        manager.run_monitoring_tick(500);

        assert!(platform.killed_pids.lock().unwrap().is_empty());
        assert!(platform.killed_names.lock().unwrap().is_empty());
        assert!(manager.pending_approvals.is_empty());
        assert!(ui.approval_requests.lock().unwrap().is_empty());
    }

    #[test]
    fn aggressive_mode_closes_unauthorized_apps_without_approval() {
        let (mut manager, platform, _) = create_manager("aggressive");
        *platform.foreground.lock().unwrap() = Some(ActiveWindowInfo {
            name: "example".to_string(),
            title: "Example Document".to_string(),
            path: String::new(),
            pid: 5050,
        });

        manager.run_monitoring_tick(500);

        let killed = platform.killed_pids.lock().unwrap();
        assert_eq!(killed[0].0, 5050);
        assert!(killed[0].1.contains(&std::process::id()));
        assert_eq!(*platform.activated_apps.lock().unwrap(), vec!["Notepad"]);
        assert!(manager.pending_approvals.is_empty());
    }

    #[test]
    fn lenient_mode_tracks_unauthorized_apps_without_killing() {
        let (mut manager, platform, _) = create_manager("lenient");
        *platform.foreground.lock().unwrap() = Some(ActiveWindowInfo {
            name: "example".to_string(),
            title: "Example Document".to_string(),
            path: String::new(),
            pid: 5050,
        });

        manager.run_monitoring_tick(500);

        assert!(platform.killed_pids.lock().unwrap().is_empty());
        assert!(platform.killed_names.lock().unwrap().is_empty());
        assert!(manager.distraction_apps.contains_key("example"));
        assert!(manager.pending_approvals.is_empty());
    }

    #[test]
    fn moderate_approval_reopens_executable_and_minimizes_window() {
        let (mut manager, platform, ui) = create_manager("moderate");
        let exe_path = r"C:\Apps\Example\Example.exe";
        *platform.foreground.lock().unwrap() = Some(ActiveWindowInfo {
            name: "example".to_string(),
            title: "Example Document".to_string(),
            path: exe_path.to_string(),
            pid: 5050,
        });

        manager.run_monitoring_tick(500);

        assert_eq!(platform.killed_pids.lock().unwrap()[0].0, 5050);
        assert_eq!(ui.approval_requests.lock().unwrap().len(), 1);
        let req_id = manager.pending_approvals.keys().next().unwrap().clone();

        let res = manager.handle_app_approval_response(&req_id, true);
        assert!(res.success);
        assert_eq!(res.allowed, Some(true));
        assert_eq!(*platform.launched_apps.lock().unwrap(), vec![exe_path]);
        assert!(manager.temporary_allowed_apps.contains("example"));
        assert_eq!(*ui.minimized_count.lock().unwrap(), 1);
    }

    #[test]
    fn declining_moderate_approval_restores_focus_and_minimizes() {
        let (mut manager, platform, ui) = create_manager("moderate");
        *platform.foreground.lock().unwrap() = Some(ActiveWindowInfo {
            name: "example".to_string(),
            title: "Example Document".to_string(),
            path: String::new(),
            pid: 5050,
        });

        manager.run_monitoring_tick(500);

        let req_id = manager.pending_approvals.keys().next().unwrap().clone();
        let res = manager.handle_app_approval_response(&req_id, false);

        assert!(res.success);
        assert_eq!(res.allowed, Some(false));
        assert_eq!(
            *platform.activated_apps.lock().unwrap(),
            vec!["Notepad", "Notepad"]
        );
        assert_eq!(*ui.minimized_count.lock().unwrap(), 1);
        assert!(manager.temporary_allowed_apps.is_empty());
    }

    #[test]
    fn blocked_app_cannot_be_approved_in_moderate_mode() {
        let (mut manager, platform, ui) = create_manager("moderate");
        manager.blocked_apps.insert("Discord".to_string());
        *platform.foreground.lock().unwrap() = Some(ActiveWindowInfo {
            name: "discord".to_string(),
            title: "Discord".to_string(),
            path: String::new(),
            pid: 7777,
        });

        manager.run_monitoring_tick(500);

        assert_eq!(ui.approval_requests.lock().unwrap()[0].blocked, true);
        let req_id = manager.pending_approvals.keys().next().unwrap().clone();
        let res = manager.handle_app_approval_response(&req_id, true);

        assert!(res.success);
        assert_eq!(res.allowed, Some(false));
        assert!(manager.temporary_allowed_apps.is_empty());
    }
}
