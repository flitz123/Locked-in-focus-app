use crate::models::{AppFileResult, AppInfo, ScanResult};
use crate::platform::PlatformBackend;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

const OFFICE_KEYWORDS: &[&str] = &[
    "Word",
    "Excel",
    "PowerPoint",
    "Outlook",
    "OneNote",
    "Teams",
    "Access",
    "Publisher",
    "Visio",
    "Project",
    "365",
    "Office",
    "LibreOffice",
];

const PRODUCTIVITY_KEYWORDS: &[&str] = &[
    "Code",
    "Visual Studio",
    "Notion",
    "Obsidian",
    "Slack",
    "Discord",
    "Zoom",
    "Trello",
    "Asana",
    "Figma",
    "Todoist",
    "Evernote",
    "Git",
    "Sublime",
    "PyCharm",
    "IntelliJ",
    "WebStorm",
    "Postman",
    "Docker",
    "Terminal",
    "PowerShell",
    "Notepad",
    "Calculator",
    "iTerm",
    "Alacritty",
    "Kitty",
    "Xcode",
];

const PWA_KEYWORDS: &[&str] = &[
    "PWA",
    "Chrome App",
    "Edge App",
    "Web App",
    "Google Docs",
    "Google Sheets",
    "Google Slides",
    "Canva",
    "WhatsApp",
    "Telegram",
    "YouTube Music",
    "Linear",
];

const BROWSER_KEYWORDS: &[&str] = &[
    "Chrome",
    "Edge",
    "Firefox",
    "Brave",
    "Opera",
    "Vivaldi",
    "Safari",
    "Chromium",
    "Tor Browser",
    "Arc",
];

const MEDIA_KEYWORDS: &[&str] = &[
    "Spotify",
    "VLC",
    "Photoshop",
    "Illustrator",
    "Premiere",
    "After Effects",
    "Blender",
    "Audacity",
    "Steam",
    "Epic Games",
    "GIMP",
    "Paint",
];

pub struct AppScanner {
    platform: Arc<dyn PlatformBackend>,
    pub detected_apps: Vec<AppInfo>,
    pub app_path_cache: HashMap<String, String>,
}

impl AppScanner {
    pub fn new(platform: Arc<dyn PlatformBackend>) -> Self {
        Self {
            platform,
            detected_apps: Vec::new(),
            app_path_cache: HashMap::new(),
        }
    }

    pub fn scan_for_apps(&mut self) -> ScanResult {
        let mut raw_apps = self.platform.scan_installed_apps();

        // Filter junk, clean names, deduplicate case-insensitively, categorize
        let mut seen = HashSet::new();
        let mut cleaned = Vec::new();

        for mut app in raw_apps.drain(..) {
            let clean_name = clean_app_name(&app.name);
            if clean_name.len() < 2 || is_junk_app_name(&clean_name) {
                continue;
            }
            let lower = clean_name.to_lowercase();
            if !seen.insert(lower) {
                continue;
            }
            app.app_type = categorize_app(&clean_name, &app.app_type);
            app.name = clean_name;
            if app.path.is_empty() && !app.executable.is_empty() {
                app.path = app.executable.clone();
            }
            if app.publisher.is_empty() {
                app.publisher = "Installed Application".to_string();
            }
            cleaned.push(app);
        }

        cleaned.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

        self.app_path_cache.clear();
        for app in &cleaned {
            let target = if !app.executable.is_empty() {
                &app.executable
            } else {
                &app.path
            };
            if !target.is_empty() {
                self.app_path_cache
                    .insert(app.name.to_lowercase(), target.clone());
            }
        }

        let count = cleaned.len();
        self.detected_apps = cleaned.clone();

        ScanResult {
            success: true,
            count,
            apps: cleaned,
            error: None,
        }
    }

    pub fn search_apps(&mut self, query: &str) -> Vec<AppInfo> {
        let result = self.scan_for_apps();
        if !result.success {
            return Vec::new();
        }
        let q = query.to_lowercase();
        result
            .apps
            .into_iter()
            .filter(|app| {
                app.name.to_lowercase().contains(&q)
                    || app.app_type.to_lowercase().contains(&q)
                    || app.publisher.to_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn add_app_from_file(&self, file_path: &str, category: &str) -> AppFileResult {
        let path = Path::new(file_path);
        match std::fs::metadata(path) {
            Ok(meta) => {
                // On macOS, .app bundles are directories
                let is_mac_bundle = cfg!(target_os = "macos")
                    && meta.is_dir()
                    && file_path.to_lowercase().ends_with(".app");
                let extension = path
                    .extension()
                    .and_then(|value| value.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let supported_file = if cfg!(target_os = "windows") {
                    matches!(extension.as_str(), "exe" | "lnk" | "bat" | "cmd")
                } else if cfg!(target_os = "macos") {
                    matches!(extension.as_str(), "app" | "command" | "sh")
                } else if cfg!(target_os = "linux") {
                    matches!(extension.as_str(), "desktop" | "appimage" | "sh")
                } else {
                    false
                };
                if (!meta.is_file() && !is_mac_bundle)
                    || (meta.is_file() && !supported_file)
                    || (meta.is_dir() && !is_mac_bundle)
                {
                    return AppFileResult {
                        success: false,
                        app: None,
                        error: Some(
                            "Selected file is not a supported application type".to_string(),
                        ),
                    };
                }

                let app_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Custom App")
                    .to_string();
                let app_type = categorize_app(&app_name, "Custom Application");
                let parent_dir = path
                    .parent()
                    .and_then(|p| p.to_str())
                    .unwrap_or("")
                    .to_string();

                AppFileResult {
                    success: true,
                    app: Some(AppInfo {
                        name: app_name,
                        app_type,
                        executable: file_path.to_string(),
                        path: parent_dir,
                        publisher: "User Uploaded".to_string(),
                        category: Some(category.to_string()),
                    }),
                    error: None,
                }
            }
            Err(err) => AppFileResult {
                success: false,
                app: None,
                error: Some(err.to_string()),
            },
        }
    }

    pub fn add_app_by_package_name(&self, package_name: &str, category: &str) -> AppFileResult {
        let app_name = package_name.trim().to_string();
        if app_name.is_empty() {
            return AppFileResult {
                success: false,
                app: None,
                error: Some("Package name cannot be empty".to_string()),
            };
        }
        let app_type = categorize_app(&app_name, "Package Application");
        AppFileResult {
            success: true,
            app: Some(AppInfo {
                name: app_name.clone(),
                app_type,
                executable: app_name,
                path: String::new(),
                publisher: "Package Manager".to_string(),
                category: Some(category.to_string()),
            }),
            error: None,
        }
    }
}

pub fn clean_app_name(name: &str) -> String {
    let mut clean = name.trim().to_string();
    for suffix in [".exe", ".EXE", ".lnk", ".LNK", ".app", ".desktop"] {
        if clean.ends_with(suffix) {
            clean.truncate(clean.len() - suffix.len());
            break;
        }
    }
    if let Ok(re) = Regex::new(r"(?i)\s*(v?\d+(\.\d+)+|x86|x64|32-bit|64-bit|setup|installer)") {
        clean = re.replace_all(&clean, "").to_string();
    }
    clean.trim().to_string()
}

pub fn is_junk_app_name(name: &str) -> bool {
    if let Ok(re) = Regex::new(
        r"(?i)^(KB\d+|Security Update|Hotfix|Update for |Windows Software Development Kit|Microsoft Visual C\+\+ 20\d\d|Microsoft \.NET Framework|DirectX|NVIDIA|Intel\(R\)|AMD|Realtek|Synaptics)",
    ) {
        return re.is_match(name);
    }
    false
}

pub fn categorize_app(app_name: &str, default_type: &str) -> String {
    let lower = app_name.to_lowercase();

    for kw in OFFICE_KEYWORDS {
        if lower.contains(&kw.to_lowercase()) {
            return "Microsoft Office & Business".to_string();
        }
    }
    for kw in PWA_KEYWORDS {
        if lower.contains(&kw.to_lowercase()) {
            return "Progressive Web App (PWA)".to_string();
        }
    }
    for kw in PRODUCTIVITY_KEYWORDS {
        if lower.contains(&kw.to_lowercase()) {
            return "Productivity & Development".to_string();
        }
    }
    for kw in BROWSER_KEYWORDS {
        if lower.contains(&kw.to_lowercase()) {
            return "Web Browser & Communication".to_string();
        }
    }
    for kw in MEDIA_KEYWORDS {
        if lower.contains(&kw.to_lowercase()) {
            return "Media, Design & Games".to_string();
        }
    }

    if default_type.trim().is_empty() {
        "Installed Application".to_string()
    } else {
        default_type.to_string()
    }
}
