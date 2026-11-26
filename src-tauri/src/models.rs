use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    #[serde(rename = "type")]
    pub app_type: String,
    pub executable: String,
    pub path: String,
    pub publisher: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunningProcess {
    pub name: String,
    pub image: String,
    pub pid: u32,
    pub title: String,
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveWindowInfo {
    pub name: String,
    pub title: String,
    pub path: String,
    pub pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusSettings {
    #[serde(default = "default_check_interval")]
    pub check_interval: u64,
    #[serde(default = "default_focus_mode")]
    pub focus_mode: String,
    #[serde(default = "default_notifications")]
    pub notifications: bool,
    #[serde(default)]
    pub auto_start: bool,
}

fn default_check_interval() -> u64 {
    1500
}

fn default_focus_mode() -> String {
    "moderate".to_string()
}

fn default_notifications() -> bool {
    true
}

impl Default for FocusSettings {
    fn default() -> Self {
        Self {
            check_interval: 1500,
            focus_mode: "moderate".to_string(),
            notifications: true,
            auto_start: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStartSettings {
    pub name: Option<String>,
    pub check_interval: Option<u64>,
    pub focus_mode: Option<String>,
    pub notifications: Option<bool>,
    pub auto_start: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: String,
    pub name: String,
    pub start_time: u64,
    pub settings: FocusSettings,
    pub selected_apps: Vec<String>,
    pub allowed_apps: Vec<String>,
    pub blocked_apps: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DistractionDetail {
    pub app_name: String,
    pub time_spent: u64,
    pub attempts: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUsageDetail {
    pub app_name: String,
    pub time_spent: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub session_id: String,
    pub session_name: String,
    pub start_time: u64,
    pub end_time: u64,
    pub total_duration: u64,
    pub focused_time: u64,
    #[serde(default)]
    pub selected_apps_time: u64,
    #[serde(default)]
    pub allowed_apps_time: u64,
    pub distracted_time: u64,
    pub blocked_attempts: u64,
    pub productivity: u64,
    pub selected_apps: Vec<String>,
    pub allowed_apps: Vec<String>,
    pub blocked_apps: Vec<String>,
    pub distraction_details: Vec<DistractionDetail>,
    pub app_usage_breakdown: Vec<AppUsageDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatus {
    pub active: bool,
    pub session: Option<SessionInfo>,
    pub focused_time: u64,
    pub distracted_time: u64,
    pub blocked_attempts: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLists {
    pub selected_apps: Vec<String>,
    pub allowed_apps: Vec<String>,
    pub blocked_apps: Vec<String>,
    #[serde(default)]
    pub blocked_websites: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawPersistedData {
    #[serde(default)]
    pub selected_apps: Vec<Value>,
    #[serde(default)]
    pub allowed_apps: Vec<Value>,
    #[serde(default)]
    pub blocked_apps: Vec<Value>,
    #[serde(default)]
    pub blocked_websites: Vec<String>,
    #[serde(default)]
    pub app_launch_targets: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub session_stats: Vec<SessionSummary>,
    #[serde(default)]
    pub settings: Option<FocusSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedData {
    pub selected_apps: Vec<String>,
    pub allowed_apps: Vec<String>,
    pub blocked_apps: Vec<String>,
    #[serde(default)]
    pub blocked_websites: Vec<String>,
    #[serde(default)]
    pub app_launch_targets: std::collections::HashMap<String, String>,
    pub session_stats: Vec<SessionSummary>,
    pub settings: FocusSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebsiteBridgeStatus {
    pub available: bool,
    pub endpoint: String,
    pub extension_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUpdatePayload {
    pub active: bool,
    pub session: Option<SessionInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusUpdatePayload {
    pub app: String,
    pub status: String,
    pub focused_time: u64,
    pub distracted_time: u64,
    pub blocked_attempts: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequestPayload {
    pub request_id: String,
    pub app_name: String,
    pub blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopNotificationPayload {
    pub title: String,
    pub body: String,
    #[serde(rename = "type")]
    pub notif_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub success: bool,
    pub count: usize,
    pub apps: Vec<AppInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartSessionResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StopSessionResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<SessionSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualAppResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<ManualAppEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualAppEntry {
    pub name: String,
    #[serde(rename = "type")]
    pub app_type: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppFileResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<AppInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<FocusSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
