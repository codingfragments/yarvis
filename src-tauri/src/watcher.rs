use crate::app_session_id;
use crate::commands::settings::get_settings;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
use yarvis_core::activity_log::{
    new_event_id, now_utc_millis, record_event_for_db, ActivityLogEvent,
};
use yarvis_core::db::open_and_migrate;
use yarvis_core::notifications::{collect_and_mark_new_notifications, NotificationPrefs};
use yarvis_core::time::now_utc;

#[derive(Debug, Clone, Serialize)]
pub struct DbUpdatedPayload {
    pub db_path: String,
    pub detected_at: String,
}

struct ActiveWatcher {
    watched_db: PathBuf,
    _watcher: RecommendedWatcher,
    /// Bumped to signal the debounce thread to exit when replacing the watcher.
    generation: Arc<AtomicU64>,
}

pub struct DbWatcherState {
    inner: Mutex<Option<ActiveWatcher>>,
}

impl Default for DbWatcherState {
    fn default() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }
}

/// Persistent read-only SQLite connection used solely to check `PRAGMA data_version`.
///
/// In SQLite WAL mode, opening/closing short-lived read connections triggers `-shm`
/// and `-wal` filesystem metadata/unlink events even when ZERO data changed.
/// `PRAGMA data_version` increments ONLY when another connection actually commits a
/// write transaction, completely eliminating watcher self-trigger loops.
struct DataVersionSentinel {
    db_path: PathBuf,
    conn: Option<Connection>,
    last_version: Option<i64>,
}

impl DataVersionSentinel {
    fn new(db_path: PathBuf) -> Self {
        let mut s = Self {
            db_path,
            conn: None,
            last_version: None,
        };
        let _ = s.sample();
        s
    }

    fn ensure_conn(&mut self) -> Option<&Connection> {
        if self.conn.is_none() && self.db_path.is_file() {
            let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            if let Ok(c) = Connection::open_with_flags(&self.db_path, flags) {
                let _ = c.busy_timeout(Duration::from_millis(1000));
                self.conn = Some(c);
            }
        }
        self.conn.as_ref()
    }

    fn sample(&mut self) -> Option<i64> {
        let conn = self.ensure_conn()?;
        match conn.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0)) {
            Ok(v) => {
                if self.last_version.is_none() {
                    self.last_version = Some(v);
                }
                Some(v)
            }
            Err(_) => {
                // DB may have been replaced (e.g. restore_db); reopen on next event
                self.conn = None;
                self.last_version = None;
                None
            }
        }
    }

    /// Returns `true` ONLY if another connection committed a real write since the last check.
    fn has_committed_write(&mut self) -> bool {
        let Some(current) = self.sample() else {
            return false;
        };
        match self.last_version {
            Some(prev) if current != prev => {
                self.last_version = Some(current);
                true
            }
            None => {
                self.last_version = Some(current);
                false
            }
            _ => false,
        }
    }
}

fn is_relevant_fs_event(event: &Event, target_name: &str, wal_name: &str) -> bool {
    // Ignore pure Access events and ignore `-shm` completely (SQLite touches `-shm` on reads).
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }
    event.paths.iter().any(|p: &PathBuf| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(|name| name == target_name || name == wal_name)
            .unwrap_or(false)
    })
}

fn dispatch_new_notifications(app: &AppHandle, db_path: &Path) {
    let settings = match get_settings() {
        Ok(s) => s,
        Err(_) => return,
    };
    if !settings.notifications_enabled {
        return;
    }
    let prefs = NotificationPrefs {
        enabled: settings.notifications_enabled,
        notify_critical_actions: settings.notify_critical_actions,
        notify_vip_messages: settings.notify_vip_messages,
        notify_conflicts: settings.notify_conflicts,
    };
    let Ok(conn) = open_and_migrate(db_path) else {
        return;
    };
    let Ok(alerts) = collect_and_mark_new_notifications(&conn, &prefs) else {
        return;
    };
    if alerts.is_empty() {
        return;
    }

    // Cap burst at 4 individual alerts; summarize if a large run dropped more
    if alerts.len() <= 4 {
        for alert in alerts {
            let _ = app
                .notification()
                .builder()
                .title(&alert.title)
                .body(&alert.body)
                .show();
        }
    } else {
        let preview = alerts
            .iter()
            .take(3)
            .map(|a| a.title.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        let _ = app
            .notification()
            .builder()
            .title(format!("{} Critical Yarvis Updates", alerts.len()))
            .body(format!("{preview}…"))
            .show();
    }
}

impl DbWatcherState {
    /// Start (or retarget) a debounced file watcher on the SQLite DB + WAL files.
    pub fn watch(&self, app: AppHandle, db_path: PathBuf) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
        if let Some(ref active) = *guard {
            if active.watched_db == db_path {
                return Ok(());
            }
            active.generation.fetch_add(1, Ordering::SeqCst);
        }

        let parent = db_path
            .parent()
            .ok_or_else(|| format!("Invalid db_path (no parent dir): {}", db_path.display()))?
            .to_path_buf();

        std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;

        let target_name = db_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("Invalid db_path filename: {}", db_path.display()))?
            .to_string();

        let wal_name = format!("{target_name}-wal");

        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let mut watcher = RecommendedWatcher::new(
            move |res: notify::Result<Event>| {
                if let Ok(event) = res {
                    if is_relevant_fs_event(&event, &target_name, &wal_name) {
                        let _ = tx.send(());
                    }
                }
            },
            Config::default(),
        )
        .map_err(|e| format!("Failed to initialize DB file watcher: {e}"))?;

        watcher
            .watch(&parent, RecursiveMode::NonRecursive)
            .map_err(|e| format!("Failed to watch {}: {e}", parent.display()))?;

        let generation = Arc::new(AtomicU64::new(1));
        let gen_clone = Arc::clone(&generation);
        let db_path_for_thread = db_path.clone();
        let db_path_str = db_path.to_string_lossy().to_string();

        // Debounce rapid WAL bursts (~400ms), then gate on SQLite PRAGMA data_version
        // so read-only refreshes or SHM touches NEVER emit phantom dashboard:updated events.
        // Also poll `PRAGMA data_version` every 30s as a sleep/wake fallback in case macOS
        // FSEvents drops or coalesces notifications while the machine was asleep overnight.
        thread::spawn(move || {
            let debounce = Duration::from_millis(400);
            let poll_interval = Duration::from_secs(30);
            let mut sentinel = DataVersionSentinel::new(db_path_for_thread.clone());

            loop {
                let got_fs_event = match rx.recv_timeout(poll_interval) {
                    Ok(()) => true,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => false,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                };
                if gen_clone.load(Ordering::SeqCst) != 1 {
                    break;
                }
                if got_fs_event {
                    let mut deadline = Instant::now() + debounce;
                    loop {
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        if remaining.is_zero() {
                            break;
                        }
                        match rx.recv_timeout(remaining) {
                            Ok(()) => {
                                deadline = Instant::now() + debounce;
                            }
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    if gen_clone.load(Ordering::SeqCst) != 1 {
                        break;
                    }
                }

                // Gate: only emit when another connection actually committed a write!
                if !sentinel.has_committed_write() {
                    continue;
                }

                let payload = DbUpdatedPayload {
                    db_path: db_path_str.clone(),
                    detected_at: now_utc(),
                };
                record_event_for_db(
                    &db_path_for_thread,
                    &ActivityLogEvent {
                        id: new_event_id(),
                        ts: now_utc_millis(),
                        session_id: app_session_id().to_string(),
                        source: "wal_watcher".into(),
                        client: Some("Yarvis.app".into()),
                        kind: "db_change".into(),
                        name: "sqlite_wal_commit".into(),
                        category: "sync".into(),
                        status: "ok".into(),
                        duration_ms: None,
                        summary: Some("External SQLite WAL write detected — refreshed UI".into()),
                        args: Some(serde_json::json!({ "db_path": db_path_str })),
                        error: None,
                    },
                );
                let _ = app.emit("dashboard:updated", payload);
                dispatch_new_notifications(&app, &db_path_for_thread);
                // Re-sample after dispatch_new_notifications in case it wrote to notified_events
                let _ = sentinel.has_committed_write();
            }
        });

        *guard = Some(ActiveWatcher {
            watched_db: db_path,
            _watcher: watcher,
            generation,
        });

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yarvis_core::db::open_and_migrate;

    #[test]
    fn sentinel_ignores_reads_and_fires_only_on_real_commits() {
        let tmp = std::env::temp_dir().join(format!("yarvis_watcher_test_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));

        {
            let conn = open_and_migrate(&tmp).unwrap();
            let _ = conn.query_row("SELECT COUNT(*) FROM briefing_days", [], |r| r.get::<_, i64>(0));
        }

        let mut sentinel = DataVersionSentinel::new(tmp.clone());
        assert!(!sentinel.has_committed_write());

        // Opening and reading from another connection MUST NOT trigger has_committed_write
        {
            let reader = open_and_migrate(&tmp).unwrap();
            let _: i64 = reader
                .query_row("SELECT COUNT(*) FROM briefing_days", [], |r| r.get(0))
                .unwrap();
        }
        assert!(!sentinel.has_committed_write());

        // Committing a real write from another connection MUST trigger exactly once
        {
            let writer = open_and_migrate(&tmp).unwrap();
            writer
                .execute(
                    "INSERT INTO briefing_days (date, greeting, focus_text, calendar_summary, updated_at) VALUES ('2026-12-07', 'Hi', 'Focus', '', '2026-12-07T00:00:00Z')",
                    [],
                )
                .unwrap();
        }
        assert!(sentinel.has_committed_write());
        // Second check without another write MUST return false
        assert!(!sentinel.has_committed_write());

        // Committing a new day + WAL truncate checkpoint (overnight sleep/wake pattern) MUST be detected
        {
            let writer = open_and_migrate(&tmp).unwrap();
            writer
                .execute(
                    "INSERT INTO briefing_days (date, greeting, focus_text, calendar_summary, updated_at) VALUES ('2026-12-08', 'Morning', 'Next day', '', '2026-12-08T07:00:00Z')",
                    [],
                )
                .unwrap();
            let _: (i64, i64, i64) = writer
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .unwrap();
        }
        assert!(sentinel.has_committed_write());
        assert!(!sentinel.has_committed_write());

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
    }
}
