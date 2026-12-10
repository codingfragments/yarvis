use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomeGridPos {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomeShortcut {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    pub target: String,
    #[serde(default = "default_shortcut_icon")]
    pub icon: String,
    #[serde(default = "default_shortcut_accent")]
    pub accent: String,
}

fn default_shortcut_icon() -> String {
    "link".to_string()
}

fn default_shortcut_accent() -> String {
    "#8aadf4".to_string()
}

fn data_dir() -> PathBuf {
    dirs::home_dir()
        .expect("Could not find home directory")
        .join(".yarvis")
}

fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

fn ensure_data_dir() {
    let dir = data_dir();
    if !dir.exists() {
        fs::create_dir_all(&dir).expect("Failed to create ~/.yarvis directory");
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub theme: String,
    pub accent_color: String,
    pub data_directory: String,
    pub pixel_font_headings: bool,
    pub window_opacity: f64,
    pub launch_at_startup: bool,
    pub python_path: String,
    pub briefings_dir: String,
    pub briefings_max_days: u32,
    pub learning_dir: String,
    #[serde(default = "default_daily_dir")]
    pub daily_dir: String,
    #[serde(default = "default_daily_src_dir")]
    pub daily_src_dir: String,
    #[serde(default = "default_auto_refresh_enabled")]
    pub auto_refresh_enabled: bool,
    #[serde(default = "default_auto_refresh_interval_minutes")]
    pub auto_refresh_interval_minutes: u32,
    #[serde(default = "default_action_done_grace_seconds")]
    pub action_done_grace_seconds: u32,
    #[serde(default = "default_db_path")]
    pub db_path: String,
    #[serde(default = "default_managed_docs_dir")]
    pub managed_docs_dir: String,
    #[serde(default = "default_timezone_mode")]
    pub timezone_mode: String,
    #[serde(default = "default_pinned_timezone")]
    pub pinned_timezone: String,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default = "default_true")]
    pub notify_critical_actions: bool,
    #[serde(default = "default_true")]
    pub notify_vip_messages: bool,
    #[serde(default = "default_true")]
    pub notify_conflicts: bool,
    #[serde(default = "default_true")]
    pub hide_to_tray_on_close: bool,
    #[serde(default = "default_true")]
    pub calendar_sync_enabled: bool,
    #[serde(default = "default_calendar_sync_interval")]
    pub calendar_sync_interval_minutes: u32,
    #[serde(default)]
    pub home_grid_layout: HashMap<String, HomeGridPos>,
    #[serde(default)]
    pub home_shortcuts: Vec<HomeShortcut>,
    #[serde(default = "default_true")]
    pub backup_compress_new: bool,
    #[serde(default = "default_backup_keep_daily")]
    pub backup_keep_daily: u32,
    #[serde(default = "default_backup_keep_weekly")]
    pub backup_keep_weekly: u32,
    #[serde(default = "default_backup_keep_monthly")]
    pub backup_keep_monthly: u32,
    #[serde(default = "default_true")]
    pub update_log_enabled: bool,
}

fn default_daily_dir() -> String {
    dirs::home_dir()
        .map(|h| h.join("claude-chats/briefings/daily").to_string_lossy().to_string())
        .unwrap_or_default()
}

fn default_daily_src_dir() -> String {
    dirs::home_dir()
        .map(|h| h.join("claude-chats/src/daily").to_string_lossy().to_string())
        .unwrap_or_default()
}

fn default_auto_refresh_enabled() -> bool {
    true
}

fn default_auto_refresh_interval_minutes() -> u32 {
    5
}

fn default_action_done_grace_seconds() -> u32 {
    3
}

fn default_db_path() -> String {
    yarvis_core::db::default_db_path()
        .to_string_lossy()
        .to_string()
}

fn default_managed_docs_dir() -> String {
    yarvis_core::db::default_managed_docs_dir()
        .to_string_lossy()
        .to_string()
}

fn default_timezone_mode() -> String {
    "local".to_string()
}

fn default_pinned_timezone() -> String {
    "UTC".to_string()
}

fn default_true() -> bool {
    true
}

fn default_calendar_sync_interval() -> u32 {
    15
}

fn default_backup_keep_daily() -> u32 {
    7
}

fn default_backup_keep_weekly() -> u32 {
    4
}

fn default_backup_keep_monthly() -> u32 {
    6
}

impl Default for Settings {
    fn default() -> Self {
        let python_path = which_python().unwrap_or_else(|| "python3".to_string());
        Self {
            theme: "dark".to_string(),
            accent_color: "mauve".to_string(),
            data_directory: data_dir().to_string_lossy().to_string(),
            pixel_font_headings: true,
            window_opacity: 0.95,
            launch_at_startup: false,
            python_path,
            briefings_dir: dirs::home_dir()
                .map(|h| h.join("claude-chats/briefings").to_string_lossy().to_string())
                .unwrap_or_default(),
            briefings_max_days: 5,
            learning_dir: dirs::home_dir()
                .map(|h| h.join("claude-chats/learning").to_string_lossy().to_string())
                .unwrap_or_default(),
            daily_dir: default_daily_dir(),
            daily_src_dir: default_daily_src_dir(),
            auto_refresh_enabled: default_auto_refresh_enabled(),
            auto_refresh_interval_minutes: default_auto_refresh_interval_minutes(),
            action_done_grace_seconds: default_action_done_grace_seconds(),
            db_path: default_db_path(),
            managed_docs_dir: default_managed_docs_dir(),
            timezone_mode: default_timezone_mode(),
            pinned_timezone: default_pinned_timezone(),
            notifications_enabled: true,
            notify_critical_actions: true,
            notify_vip_messages: true,
            notify_conflicts: true,
            hide_to_tray_on_close: true,
            calendar_sync_enabled: true,
            calendar_sync_interval_minutes: default_calendar_sync_interval(),
            home_grid_layout: HashMap::new(),
            home_shortcuts: Vec::new(),
            backup_compress_new: true,
            backup_keep_daily: default_backup_keep_daily(),
            backup_keep_weekly: default_backup_keep_weekly(),
            backup_keep_monthly: default_backup_keep_monthly(),
            update_log_enabled: true,
        }
    }
}

fn which_python() -> Option<String> {
    for cmd in &["python3", "python"] {
        if let Ok(output) = std::process::Command::new("which").arg(cmd).output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path.is_empty() {
                    return Some(path);
                }
            }
        }
    }
    None
}

#[tauri::command]
pub fn get_default_settings() -> Settings {
    Settings::default()
}

#[tauri::command]
pub fn get_settings() -> Result<Settings, String> {
    ensure_data_dir();
    let path = settings_path();

    if !path.exists() {
        let defaults = Settings::default();
        let json = serde_json::to_string_pretty(&defaults).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())?;
        return Ok(defaults);
    }

    let contents = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let settings: Settings = serde_json::from_str(&contents).map_err(|e| e.to_string())?;
    Ok(settings)
}

#[tauri::command]
pub fn save_settings(settings: Settings) -> Result<(), String> {
    ensure_data_dir();
    let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    fs::write(settings_path(), json).map_err(|e| e.to_string())?;
    Ok(())
}
