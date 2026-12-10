use crate::app_session_id;
use crate::commands::settings::get_settings;
use serde::Serialize;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use yarvis_core::activity_log::{
    new_event_id, now_utc_millis, record_event_for_db, ActivityLogEvent,
};
use yarvis_core::db::{default_db_path, default_managed_docs_dir, expand_tilde, open_and_migrate};
use yarvis_core::sync::sync_calendar_gws;
use yarvis_core::time::now_utc;

#[derive(Debug, Clone, Serialize, Default)]
pub struct CalendarSyncStatus {
    pub running: bool,
    pub last_sync_at: Option<String>,
    pub last_events_synced: usize,
    pub last_conflicts: usize,
    pub last_error: Option<String>,
}

pub struct CalendarSyncState(pub Mutex<CalendarSyncStatus>);

impl Default for CalendarSyncState {
    fn default() -> Self {
        Self(Mutex::new(CalendarSyncStatus::default()))
    }
}

pub fn run_calendar_sync_once(
    app: &AppHandle,
    tz_override: Option<String>,
) -> Result<CalendarSyncStatus, String> {
    let state = app.state::<CalendarSyncState>();
    {
        let mut guard = state.0.lock().map_err(|e| e.to_string())?;
        if guard.running {
            return Ok(guard.clone());
        }
        guard.running = true;
    }

    let settings = get_settings().unwrap_or_default();
    let db_path = if settings.db_path.trim().is_empty() {
        default_db_path()
    } else {
        expand_tilde(&settings.db_path)
    };
    let docs_dir = if settings.managed_docs_dir.trim().is_empty() {
        default_managed_docs_dir()
    } else {
        expand_tilde(&settings.managed_docs_dir)
    };

    let effective_tz = tz_override.or_else(|| {
        if settings.timezone_mode == "pinned" && !settings.pinned_timezone.trim().is_empty() {
            Some(settings.pinned_timezone.clone())
        } else {
            None
        }
    });

    // Determine today in local OS timezone (falls back to UTC inside sync_calendar_gws if needed)
    let local_today = chrono::Local::now().format("%Y-%m-%d").to_string();

    let started = Instant::now();
    let result = open_and_migrate(&db_path)
        .and_then(|conn| sync_calendar_gws(&conn, &docs_dir, Some(&local_today), effective_tz.as_deref()))
        .map_err(|e| e.to_string());
    let duration_ms = started.elapsed().as_millis() as u64;

    match &result {
        Ok(rep) => {
            record_event_for_db(
                &db_path,
                &ActivityLogEvent {
                    id: new_event_id(),
                    ts: now_utc_millis(),
                    session_id: app_session_id().to_string(),
                    source: "calendar_sync".into(),
                    client: Some("Yarvis.app".into()),
                    kind: "sync".into(),
                    name: "sync_calendar_gws".into(),
                    category: "sync".into(),
                    status: "ok".into(),
                    duration_ms: Some(duration_ms),
                    summary: Some(format!(
                        "Synced {} events ({} conflicts)",
                        rep.events_synced, rep.conflicts_detected
                    )),
                    args: Some(serde_json::json!({
                        "date": local_today,
                        "events_synced": rep.events_synced,
                        "conflicts_detected": rep.conflicts_detected
                    })),
                    error: None,
                },
            );
        }
        Err(err) => {
            record_event_for_db(
                &db_path,
                &ActivityLogEvent {
                    id: new_event_id(),
                    ts: now_utc_millis(),
                    session_id: app_session_id().to_string(),
                    source: "calendar_sync".into(),
                    client: Some("Yarvis.app".into()),
                    kind: "sync".into(),
                    name: "sync_calendar_gws".into(),
                    category: "sync".into(),
                    status: "error".into(),
                    duration_ms: Some(duration_ms),
                    summary: Some("Background Google Calendar sync failed".into()),
                    args: Some(serde_json::json!({ "date": local_today })),
                    error: Some(err.clone()),
                },
            );
        }
    }

    let snapshot = {
        let mut guard = state.0.lock().map_err(|e| e.to_string())?;
        guard.running = false;
        match &result {
            Ok(rep) => {
                guard.last_sync_at = Some(now_utc());
                guard.last_events_synced = rep.events_synced;
                guard.last_conflicts = rep.conflicts_detected;
                guard.last_error = None;
            }
            Err(err) => {
                guard.last_error = Some(err.clone());
            }
        }
        guard.clone()
    };

    let _ = app.emit("calendar:synced", snapshot.clone());
    match result {
        Ok(_) => Ok(snapshot),
        Err(err) => Err(err),
    }
}

/// Start the lightweight zero-LLM-cost background Google Calendar sync loop inside Yarvis.app.
/// Runs even when the main window is hidden in the macOS menu-bar tray; writes straight to SQLite WAL
/// so Dashboard, Tray Popover, and Conflict System Notifications stay live automatically.
pub fn start_calendar_sync_loop(app: AppHandle) {
    thread::spawn(move || {
        // Initial grace delay after app startup so launch stays snappy
        thread::sleep(Duration::from_secs(20));

        let mut last_attempt: Option<Instant> = None;

        loop {
            let settings = get_settings().unwrap_or_default();
            if settings.calendar_sync_enabled {
                let interval_mins = settings.calendar_sync_interval_minutes.clamp(5, 60) as u64;
                let interval = Duration::from_secs(interval_mins * 60);
                let due = last_attempt
                    .map(|t| t.elapsed() >= interval)
                    .unwrap_or(true);
                if due {
                    last_attempt = Some(Instant::now());
                    let _ = run_calendar_sync_once(&app, None);
                }
            }
            // Check settings every 15s so interval or toggle changes apply quickly
            thread::sleep(Duration::from_secs(15));
        }
    });
}

#[tauri::command]
pub fn calendar_sync_now(
    app: AppHandle,
    tz: Option<String>,
) -> Result<CalendarSyncStatus, String> {
    run_calendar_sync_once(&app, tz)
}

#[tauri::command]
pub fn calendar_sync_status(
    state: State<'_, CalendarSyncState>,
) -> Result<CalendarSyncStatus, String> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    Ok(guard.clone())
}
