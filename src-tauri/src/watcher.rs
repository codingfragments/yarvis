use crate::commands::settings::get_settings;
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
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

fn dispatch_new_notifications(app: &AppHandle, db_path: &PathBuf) {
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
    /// Start (or retarget) a debounced file watcher on the SQLite DB + WAL/SHM files.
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
        let shm_name = format!("{target_name}-shm");

        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let mut watcher = RecommendedWatcher::new(
            move |res: notify::Result<Event>| {
                if let Ok(event) = res {
                    let relevant = event.paths.iter().any(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|name| name == target_name || name == wal_name || name == shm_name)
                            .unwrap_or(false)
                    });
                    if relevant {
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

        // Debounce rapid WAL/SHM bursts (~350ms) before notifying Svelte & firing OS alerts.
        thread::spawn(move || {
            let debounce = Duration::from_millis(350);
            while rx.recv().is_ok() {
                if gen_clone.load(Ordering::SeqCst) != 1 {
                    break;
                }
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
                let payload = DbUpdatedPayload {
                    db_path: db_path_str.clone(),
                    detected_at: now_utc(),
                };
                let _ = app.emit("dashboard:updated", payload);
                dispatch_new_notifications(&app, &db_path_for_thread);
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
