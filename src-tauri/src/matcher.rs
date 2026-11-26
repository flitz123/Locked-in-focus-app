use crate::models::ActiveWindowInfo;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const GENERIC_PROCESS_ALIASES: &[&str] = &["javaw", "msedgewebview2", "dockerd"];

/// Comprehensive cross-platform process alias mapping for common applications.
pub const KNOWN_PROCESS_MAP: &[(&str, &[&str])] = &[
    // Browsers
    ("google chrome", &["chrome", "google-chrome", "google chrome"]),
    ("chrome", &["chrome", "google-chrome", "google chrome"]),
    ("microsoft edge", &["msedge", "microsoft-edge", "microsoft edge"]),
    ("edge", &["msedge", "microsoft-edge", "microsoft edge"]),
    ("mozilla firefox", &["firefox", "firefox-bin"]),
    ("firefox", &["firefox", "firefox-bin"]),
    ("safari", &["safari"]),
    ("brave", &["brave", "brave-browser", "brave browser"]),
    ("brave browser", &["brave", "brave-browser", "brave browser"]),
    ("opera", &["opera"]),
    ("opera gx", &["opera", "opera gx"]),
    ("vivaldi", &["vivaldi", "vivaldi-bin"]),
    ("arc", &["arc"]),
    ("tor browser", &["tor", "firefox", "tor browser"]),
    ("chromium", &["chromium", "chromium-browser"]),
    ("sidekick", &["sidekick"]),
    ("waterfox", &["waterfox"]),
    // Microsoft Office & Productivity
    ("microsoft word", &["winword", "microsoft word"]),
    ("word", &["winword", "microsoft word"]),
    ("microsoft excel", &["excel", "microsoft excel"]),
    ("excel", &["excel", "microsoft excel"]),
    ("microsoft powerpoint", &["powerpnt", "powerpoint", "microsoft powerpoint"]),
    ("powerpoint", &["powerpnt", "microsoft powerpoint"]),
    ("microsoft outlook", &["outlook", "olk", "microsoft outlook"]),
    ("outlook", &["outlook", "olk", "microsoft outlook"]),
    ("microsoft onenote", &["onenote", "onenotem", "microsoft onenote"]),
    ("onenote", &["onenote", "onenotem", "microsoft onenote"]),
    ("microsoft teams", &["teams", "ms-teams", "msedgewebview2", "microsoft teams"]),
    ("teams", &["teams", "ms-teams", "microsoft teams"]),
    ("microsoft access", &["msaccess"]),
    ("access", &["msaccess"]),
    ("microsoft publisher", &["mspub"]),
    ("publisher", &["mspub"]),
    ("microsoft visio", &["visio"]),
    ("visio", &["visio"]),
    ("microsoft project", &["winproj"]),
    ("project", &["winproj"]),
    ("onedrive", &["onedrive"]),
    ("skype", &["skype", "skypeforlinux"]),
    ("libreoffice", &["soffice", "soffice.bin", "libreoffice"]),
    ("libreoffice writer", &["soffice", "soffice.bin", "swriter"]),
    ("libreoffice calc", &["soffice", "soffice.bin", "scalc"]),
    // Developer Tools & IDEs
    ("visual studio code", &["code", "code - insiders", "visual studio code"]),
    ("vs code", &["code"]),
    ("vscode", &["code"]),
    ("code", &["code"]),
    ("cursor", &["cursor"]),
    ("visual studio", &["devenv"]),
    ("xcode", &["xcode"]),
    ("intellij idea", &["idea64", "idea", "intellij idea"]),
    ("intellij", &["idea64", "idea"]),
    ("pycharm", &["pycharm64", "pycharm"]),
    ("pycharm community edition", &["pycharm64", "pycharm"]),
    ("pycharm professional", &["pycharm64", "pycharm"]),
    ("webstorm", &["webstorm64", "webstorm"]),
    ("rider", &["rider64", "rider"]),
    ("clion", &["clion64", "clion"]),
    ("goland", &["goland64", "goland"]),
    ("datagrip", &["datagrip64", "datagrip"]),
    ("android studio", &["studio64", "studio", "android studio"]),
    ("eclipse", &["eclipse"]),
    ("netbeans", &["netbeans", "netbeans64"]),
    ("sublime text", &["sublime_text", "subl", "sublime"]),
    ("sublime", &["sublime_text", "subl"]),
    ("atom", &["atom"]),
    ("notepad++", &["notepad++"]),
    ("notepad plus plus", &["notepad++"]),
    ("postman", &["postman"]),
    ("insomnia", &["insomnia"]),
    ("docker", &["docker desktop", "dockerd", "docker"]),
    ("docker desktop", &["docker desktop", "dockerd"]),
    ("gitkraken", &["gitkraken"]),
    ("github desktop", &["githubdesktop", "github desktop"]),
    ("sourcetree", &["sourcetree"]),
    ("dbeaver", &["dbeaver"]),
    ("tableplus", &["tableplus"]),
    ("beekeeper studio", &["beekeeper-studio"]),
    ("mongodb compass", &["mongodbcompass", "mongodb compass"]),
    ("wireshark", &["wireshark"]),
    ("iterm2", &["iterm2"]),
    ("alacritty", &["alacritty"]),
    ("kitty", &["kitty"]),
    ("wezterm", &["wezterm", "wezterm-gui"]),
    ("gnome terminal", &["gnome-terminal", "gnome-terminal-server"]),
    ("konsole", &["konsole"]),
    // Notes, Project Management & Docs
    ("notion", &["notion"]),
    ("obsidian", &["obsidian"]),
    ("logseq", &["logseq"]),
    ("evernote", &["evernote"]),
    ("joplin", &["joplin", "joplin-desktop"]),
    ("anytype", &["anytype"]),
    ("todoist", &["todoist"]),
    ("ticktick", &["ticktick"]),
    ("trello", &["trello"]),
    ("asana", &["asana"]),
    ("monday", &["monday"]),
    ("clickup", &["clickup"]),
    ("miro", &["miro"]),
    ("figma", &["figma", "figma-linux"]),
    ("canva", &["canva"]),
    // Communication & Social
    ("slack", &["slack"]),
    ("discord", &["discord", "discordptb", "discordcanary"]),
    ("telegram", &["telegram", "telegram-desktop", "telegram desktop"]),
    ("telegram desktop", &["telegram", "telegram-desktop"]),
    ("whatsapp", &["whatsapp", "whatsapp.root"]),
    ("zoom", &["zoom", "zoom.us"]),
    ("zoom meetings", &["zoom", "zoom.us"]),
    ("signal", &["signal", "signal-desktop"]),
    ("messenger", &["messenger"]),
    ("wechat", &["wechat"]),
    ("viber", &["viber"]),
    ("element", &["element", "element-desktop"]),
    // Audio, Video & Streaming
    ("spotify", &["spotify"]),
    ("apple music", &["applemusic", "music"]),
    ("tidal", &["tidal"]),
    ("vlc", &["vlc"]),
    ("vlc media player", &["vlc"]),
    ("windows media player", &["wmplayer"]),
    ("potplayer", &["potplayer64", "potplayer"]),
    ("mpc-hc", &["mpc-hc64", "mpc-hc"]),
    ("foobar2000", &["foobar2000"]),
    ("audacity", &["audacity"]),
    ("fl studio", &["fl64", "fl"]),
    ("ableton live", &["ableton live 11 suite", "ableton live 12 suite", "live"]),
    ("reaper", &["reaper"]),
    ("obs studio", &["obs64", "obs32", "obs"]),
    ("handbrake", &["handbrake", "ghb"]),
    ("davinci resolve", &["resolve"]),
    // Creative, 3D & Design
    ("adobe photoshop", &["photoshop"]),
    ("photoshop", &["photoshop"]),
    ("adobe illustrator", &["illustrator"]),
    ("illustrator", &["illustrator"]),
    ("adobe premiere pro", &["premiere"]),
    ("premiere", &["premiere"]),
    ("adobe after effects", &["afterfx"]),
    ("after effects", &["afterfx"]),
    ("adobe audition", &["audition"]),
    ("adobe lightroom", &["lightroom"]),
    ("adobe indesign", &["indesign"]),
    ("adobe acrobat", &["acrobat", "acrord32"]),
    ("acrobat reader", &["acrobat", "acrord32"]),
    ("blender", &["blender"]),
    ("autodesk maya", &["maya"]),
    ("autodesk 3ds max", &["3dsmax"]),
    ("autocad", &["acad"]),
    ("cinema 4d", &["cinema 4d"]),
    ("zbrush", &["zbrush"]),
    ("unity", &["unity", "unity editor"]),
    ("unreal engine", &["unrealengine", "unrealeditor"]),
    ("godot", &["godot", "godot_engine"]),
    ("gimp", &["gimp-2.10", "gimp"]),
    ("inkscape", &["inkscape"]),
    ("krita", &["krita"]),
    ("paint.net", &["paintdotnet"]),
    // Games & Gaming Launchers
    ("steam", &["steam", "steamwebhelper"]),
    ("epic games", &["epicgameslauncher"]),
    ("epic games launcher", &["epicgameslauncher"]),
    ("battle.net", &["battle.net"]),
    ("ea app", &["eadesktop"]),
    ("origin", &["origin"]),
    ("ubisoft connect", &["upc", "ubisoftconnect"]),
    ("gog galaxy", &["gog galaxy"]),
    ("riot client", &["riotclientux", "riotclientservices"]),
    ("roblox", &["robloxplayerbeta"]),
    ("minecraft", &["minecraft", "javaw"]),
    ("league of legends", &["leagueclient", "leagueclientux"]),
    ("valorant", &["valorant"]),
    // OS Built-in Tools
    ("notepad", &["notepad", "gedit", "gnome-text-editor", "kate", "textedit"]),
    ("textedit", &["textedit"]),
    ("calculator", &["calc", "calculatorapp", "calculator", "gnome-calculator", "kcalc"]),
    ("paint", &["mspaint"]),
    ("command prompt", &["cmd"]),
    ("powershell", &["powershell", "pwsh"]),
    ("windows terminal", &["windowsterminal", "wt"]),
    ("terminal", &["terminal", "windowsterminal", "wt", "gnome-terminal", "konsole"]),
    ("snipping tool", &["snippingtool", "screensketch"]),
    ("task manager", &["taskmgr"]),
    ("file explorer", &["explorer", "nautilus", "dolphin", "thunar"]),
    ("finder", &["finder"]),
];

pub fn normalize_name(name: &str) -> String {
    let mut s = name.trim().to_lowercase();
    for ext in [".exe", ".app", ".desktop", ".lnk"] {
        if s.ends_with(ext) {
            s.truncate(s.len() - ext.len());
            break;
        }
    }
    s.trim().to_string()
}

pub fn alpha_numeric_only(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

pub fn is_generic_process_name(process_name: &str) -> bool {
    let lower = process_name.to_lowercase();
    GENERIC_PROCESS_ALIASES.contains(&lower.as_str())
}

pub fn get_known_process_names(app_name: &str) -> Vec<String> {
    if app_name.trim().is_empty() {
        return Vec::new();
    }
    let clean = normalize_name(app_name);
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |val: String| {
        if !val.is_empty() && seen.insert(val.clone()) {
            names.push(val);
        }
    };

    push(clean.clone());

    let alpha = alpha_numeric_only(&clean);
    if alpha.len() > 2 {
        push(alpha.clone());
    }

    for (key, aliases) in KNOWN_PROCESS_MAP {
        if *key == clean {
            for a in *aliases {
                push((*a).to_string());
            }
        }
    }

    for (key, aliases) in KNOWN_PROCESS_MAP {
        if clean == *key || (key.len() >= 8 && clean.starts_with(&format!("{key} "))) {
            for a in *aliases {
                push((*a).to_string());
            }
        }
        let key_alpha = alpha_numeric_only(key);
        if key_alpha.len() >= 8 && alpha.starts_with(&key_alpha) {
            for a in *aliases {
                push((*a).to_string());
            }
        }
    }

    if let Some(first_word) = clean.split([' ', '-', '_']).next() {
        if first_word.len() > 2 {
            push(first_word.to_string());
        }
    }

    names
}

pub fn get_preferred_process_names(app_name: &str) -> Vec<String> {
    let clean = normalize_name(app_name);
    for (key, aliases) in KNOWN_PROCESS_MAP {
        if *key == clean {
            return aliases.iter().map(|s| (*s).to_string()).collect();
        }
    }
    for (key, aliases) in KNOWN_PROCESS_MAP {
        if key.len() >= 8 && clean.starts_with(&format!("{key} ")) {
            return aliases.iter().map(|s| (*s).to_string()).collect();
        }
    }
    Vec::new()
}

pub fn title_matches_app(title: &str, app_name: &str) -> bool {
    let normalized_title = title.to_lowercase();
    let normalized_name = normalize_name(app_name);
    if normalized_name.len() < 3 {
        return false;
    }
    let escaped = regex::escape(&normalized_name);
    let pattern = format!(r"(?i)(^|[^a-z0-9]){escaped}([^a-z0-9]|$)");
    Regex::new(&pattern)
        .map(|re| re.is_match(&normalized_title))
        .unwrap_or(false)
}

fn title_has_name(active_title: &str, name: &str) -> bool {
    if name.len() < 3 || active_title.is_empty() {
        return false;
    }
    let escaped = regex::escape(name);
    let pattern = format!(r"(?i)(^|[^a-z0-9]){escaped}([^a-z0-9]|$)");
    Regex::new(&pattern)
        .map(|re| re.is_match(active_title))
        .unwrap_or(false)
}

fn path_basename(p: &str) -> String {
    if p.is_empty() {
        return String::new();
    }
    // Handle both Windows and Unix separators cleanly in cross-platform logic/tests
    let normalized = p.replace('\\', "/");
    Path::new(&normalized)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

pub fn matches_app(
    active_info: &ActiveWindowInfo,
    target_app_name: &str,
    app_path_cache: &HashMap<String, String>,
) -> bool {
    let target_norm = normalize_name(target_app_name);
    if target_norm.is_empty() {
        return false;
    }
    let target_alpha = alpha_numeric_only(&target_norm);

    let active_proc_name = normalize_name(&active_info.name);
    let active_title = active_info.title.to_lowercase();
    let active_path = active_info.path.to_lowercase();

    let active_proc_alpha = alpha_numeric_only(&active_proc_name);
    let active_path_name = normalize_name(&path_basename(&active_path));
    let active_path_alpha = alpha_numeric_only(&active_path_name);

    // 1. Exact process or alphanumeric match
    if !active_proc_name.is_empty() && active_proc_name == target_norm {
        return true;
    }
    if !target_alpha.is_empty() && !active_proc_alpha.is_empty() && active_proc_alpha == target_alpha {
        return true;
    }
    if !active_path_name.is_empty() && active_path_name == target_norm {
        return true;
    }
    if !target_alpha.is_empty() && !active_path_alpha.is_empty() && active_path_alpha == target_alpha {
        return true;
    }

    // 2. Known process aliases
    let known_aliases = get_known_process_names(target_app_name);
    for alias in known_aliases {
        let alias_norm = normalize_name(&alias);
        let alias_alpha = alpha_numeric_only(&alias_norm);
        let generic = is_generic_process_name(&alias_norm);

        let title_ok = !generic || title_has_name(&active_title, &target_norm) || title_has_name(&active_title, &target_alpha);

        if !active_proc_name.is_empty() && active_proc_name == alias_norm && title_ok {
            return true;
        }
        if !alias_alpha.is_empty() && !active_proc_alpha.is_empty() && active_proc_alpha == alias_alpha && title_ok {
            return true;
        }
        if !active_path_name.is_empty()
            && (active_path_name == alias_norm || active_path_alpha == alias_alpha)
            && title_ok
        {
            return true;
        }
    }

    // 3. Cached executable path from AppScanner
    let cached = app_path_cache
        .get(&target_norm)
        .or_else(|| app_path_cache.get(&target_app_name.to_lowercase()));
    if let Some(cached_path) = cached {
        let exe_base = normalize_name(&path_basename(cached_path));
        let exe_alpha = alpha_numeric_only(&exe_base);
        if !exe_base.is_empty() && !active_proc_name.is_empty() && active_proc_name == exe_base {
            return true;
        }
        if !exe_alpha.is_empty() && !active_proc_alpha.is_empty() && exe_alpha == active_proc_alpha {
            return true;
        }
    }

    // 4. Window title matching
    if !active_title.is_empty() {
        if title_has_name(&active_title, &target_norm)
            || (!target_alpha.is_empty() && title_has_name(&active_title, &target_alpha))
        {
            return true;
        }
    }

    false
}

pub fn matches_app_name(
    first_name: &str,
    second_name: &str,
    app_path_cache: &HashMap<String, String>,
) -> bool {
    let info = ActiveWindowInfo {
        name: first_name.to_string(),
        title: String::new(),
        path: String::new(),
        pid: 0,
    };
    matches_app(&info, second_name, app_path_cache)
}

pub fn apps_match(
    first: &str,
    second: &str,
    app_path_cache: &HashMap<String, String>,
) -> bool {
    if normalize_name(first) == normalize_name(second) {
        return true;
    }
    matches_app_name(first, second, app_path_cache)
        || matches_app_name(second, first, app_path_cache)
}

pub fn find_matching_app_in_set(
    set: &HashSet<String>,
    active_info: &ActiveWindowInfo,
    app_path_cache: &HashMap<String, String>,
) -> Option<String> {
    for item in set {
        if matches_app(active_info, item, app_path_cache) {
            return Some(item.clone());
        }
    }
    None
}

pub fn is_focus_app(active_app: &ActiveWindowInfo, focus_pids: &[u32]) -> bool {
    if active_app.pid > 0 && focus_pids.contains(&active_app.pid) {
        return true;
    }
    let proc_name = normalize_name(&active_app.name);
    let window_title = active_app.title.to_lowercase();
    let matches_proc = matches!(
        proc_name.as_str(),
        "locked-in"
            | "locked-in focus"
            | "locked-in focus app"
            | "locked-in-focus"
            | "locked-in-focus-app"
            | "lockedinfocus"
            | "lockedinfocusapp"
            | "electron"
    );
    let matches_title = window_title.contains("locked-in focus app")
        || window_title.contains("locked in focus app");
    matches_proc && matches_title
}

pub fn is_system_shell(active_name: &str) -> bool {
    let norm = normalize_name(active_name);
    matches!(
        norm.as_str(),
        // Windows
        "explorer"
            | "taskhostw"
            | "dwm"
            | "searchapp"
            | "shellexperiencehost"
            | "textinputhost"
            | "applicationframehost"
            | "systemsettings"
            // macOS
            | "dock"
            | "systemuiserver"
            | "controlcenter"
            | "notificationcenter"
            | "spotlight"
            | "loginwindow"
            | "windowserver"
            | "coreautha"
            | "usernotificationcenter"
            // Linux
            | "gnome-shell"
            | "plasmashell"
            | "kwin_x11"
            | "kwin_wayland"
            | "xfdesktop"
            | "xfce4-panel"
            | "waybar"
            | "polybar"
            | "rofi"
            | "wofi"
            | "xdg-desktop-portal"
            | "xdg-desktop-portal-gtk"
            | "xdg-desktop-portal-kde"
    )
}
