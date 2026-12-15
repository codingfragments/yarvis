mod calendar_sync;
mod commands;
mod tray;
mod watcher;

use std::sync::atomic::Ordering;
use std::sync::OnceLock;
use tauri::{LogicalSize, Manager, RunEvent, WindowEvent};
use yarvis_core::activity_log::new_session_id;
use yarvis_core::db::{default_db_path, expand_tilde, open_and_migrate};
use yarvis_core::notifications::baseline_existing_notifications;

static APP_SESSION_ID: OnceLock<String> = OnceLock::new();

pub fn app_session_id() -> &'static str {
    APP_SESSION_ID.get_or_init(|| new_session_id("app")).as_str()
}

pub fn run() {
    let app = tauri::Builder::default()
        .manage(watcher::DbWatcherState::default())
        .manage(calendar_sync::CalendarSyncState::default())
        .manage(tray::AppQuitFlag::default())
        .manage(tray::TrayPopoverState::default())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let handle = app.handle();

            // 0. Size main window to 50% width x 70% height of the active monitor, centered (#11)
            if let Some(main_win) = app.get_webview_window("main") {
                let mon = main_win
                    .current_monitor()
                    .ok()
                    .flatten()
                    .or_else(|| main_win.primary_monitor().ok().flatten());
                if let Some(m) = mon {
                    let scale = m.scale_factor().max(1.0);
                    let mon_w = m.size().width as f64 / scale;
                    let mon_h = m.size().height as f64 / scale;
                    let target_w = (mon_w * 0.50).clamp(800.0, (mon_w - 40.0).max(800.0));
                    let target_h = (mon_h * 0.70).clamp(620.0, (mon_h - 60.0).max(620.0));
                    let _ = main_win.set_size(LogicalSize::new(target_w.round(), target_h.round()));
                    let _ = main_win.center();
                }
            }

            // 1. Setup macOS menu-bar tray icon + popover
            tray::setup_tray(handle)?;

            // 2. Baseline pre-existing notifications & start background SQLite WAL watcher immediately
            if let Ok(settings) = commands::settings::get_settings() {
                let db_path = if settings.db_path.trim().is_empty() {
                    default_db_path()
                } else {
                    expand_tilde(&settings.db_path)
                };
                if let Ok(conn) = open_and_migrate(&db_path) {
                    let _ = baseline_existing_notifications(&conn);
                }
                let watcher_state = app.state::<watcher::DbWatcherState>();
                let _ = watcher_state.watch(handle.clone(), db_path);
            }

            // 3. Start lightweight zero-LLM-cost background Google Calendar sync loop (default 15m)
            calendar_sync::start_calendar_sync_loop(handle.clone());

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let quitting = window
                        .app_handle()
                        .try_state::<tray::AppQuitFlag>()
                        .map(|f| f.0.load(Ordering::SeqCst))
                        .unwrap_or(false);
                    let hide_to_tray = commands::settings::get_settings()
                        .map(|s| s.hide_to_tray_on_close)
                        .unwrap_or(true);
                    if !quitting && hide_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::get_default_settings,
            commands::system::get_system_info,
            commands::system::get_python_version,
            commands::system::get_sqlite_version,
            commands::system::get_data_dir_size,
            commands::dashboard_v2::dashboard_v2_status,
            commands::dashboard_v2::dashboard_v2_overview,
            commands::dashboard_v2::dashboard_v2_related_context,
            commands::dashboard_v2::dashboard_v2_list_instructions,
            commands::dashboard_v2::dashboard_v2_create_instruction,
            commands::dashboard_v2::dashboard_v2_dismiss_instruction,
            commands::dashboard_v2::dashboard_v2_delete_instruction,
            commands::dashboard_v2::dashboard_v2_period_summary,
            commands::dashboard_v2::dashboard_v2_list_topics,
            commands::dashboard_v2::dashboard_v2_topic_detail,
            commands::dashboard_v2::dashboard_v2_upsert_topic,
            commands::dashboard_v2::dashboard_v2_set_topic_active,
            commands::dashboard_v2::dashboard_v2_reorder_topics,
            commands::dashboard_v2::dashboard_v2_delete_topic,
            commands::dashboard_v2::dashboard_v2_get_harness_config,
            commands::dashboard_v2::dashboard_v2_upsert_vip_channel,
            commands::dashboard_v2::dashboard_v2_set_vip_channel_active,
            commands::dashboard_v2::dashboard_v2_delete_vip_channel,
            commands::dashboard_v2::dashboard_v2_save_harness_rules,
            commands::dashboard_v2::dashboard_v2_import_config_yaml,
            commands::dashboard_v2::dashboard_v2_event_detail,
            commands::dashboard_v2::dashboard_v2_set_conflict_resolved,
            commands::dashboard_v2::dashboard_v2_create_action,
            commands::dashboard_v2::dashboard_v2_list_filter_presets,
            commands::dashboard_v2::dashboard_v2_save_filter_preset,
            commands::dashboard_v2::dashboard_v2_delete_filter_preset,
            commands::dashboard_v2::dashboard_v2_set_action_status,
            commands::dashboard_v2::dashboard_v2_set_action_things_key,
            commands::dashboard_v2::dashboard_v2_answer_question,
            commands::dashboard_v2::dashboard_v2_close_question,
            commands::dashboard_v2::dashboard_v2_list_all_questions,
            commands::dashboard_v2::dashboard_v2_delete_question,
            commands::dashboard_v2::dashboard_v2_purge_questions,
            commands::dashboard_v2::dashboard_v2_search,
            commands::dashboard_v2::dashboard_v2_read_document,
            commands::dashboard_v2::dashboard_v2_read_memory,
            commands::dashboard_v2::dashboard_v2_open_document,
            commands::dashboard_v2::dashboard_v2_list_tags,
            commands::dashboard_v2::dashboard_v2_set_tag_pinned,
            commands::dashboard_v2::dashboard_v2_set_tag_archived,
            commands::dashboard_v2::dashboard_v2_update_tag,
            commands::dashboard_v2::dashboard_v2_delete_tag,
            commands::dashboard_v2::dashboard_v2_reset_data,
            commands::dashboard_v2::dashboard_v2_backup_db,
            commands::dashboard_v2::dashboard_v2_list_backups,
            commands::dashboard_v2::dashboard_v2_compress_backup,
            commands::dashboard_v2::dashboard_v2_delete_backup,
            commands::dashboard_v2::dashboard_v2_backup_maintenance,
            commands::dashboard_v2::dashboard_v2_restore_db,
            commands::dashboard_v2::activity_log_query,
            commands::dashboard_v2::activity_log_prune,
            commands::dashboard_v2::dashboard_v2_export_config,
            commands::dashboard_v2::dashboard_v2_import_config,
            commands::dashboard_v2::dashboard_v2_watch,
            commands::dashboard_v2::dashboard_v2_seed_demo,
            commands::dashboard_v2::dashboard_v2_seed_midday_update,
            commands::dashboard_v2::dashboard_v2_seed_tag_stress,
            commands::learning::scan_learning_courses,
            commands::learning::get_learning_course,
            commands::learning::get_learning_progress,
            commands::learning::save_learning_progress,
            commands::learning::reset_learning_progress,
            commands::external::add_to_things,
            commands::feedback::feedback_create,
            commands::feedback::feedback_list,
            commands::feedback::feedback_counts_cmd,
            commands::feedback::feedback_update,
            commands::feedback::feedback_delete,
            commands::feedback::feedback_export_md,
            commands::feedback::feedback_capture_screenshot,
            commands::feedback::feedback_read_screenshot_data_url,
            commands::feedback::feedback_discard_screenshot,
            commands::trackers::tracker_list,
            commands::trackers::tracker_upsert,
            commands::trackers::tracker_delete,
            commands::trackers::tracker_get_state,
            commands::trackers::tracker_set_ask_triage,
            commands::trackers::tracker_set_topic_triage,
            commands::trackers::tracker_set_person_group,
            commands::trackers::tracker_import_json,
            commands::trackers::tracker_export_json,
            commands::trackers::tracker_reset_data,
            commands::trackers::db_get_domain_counts,
            commands::trackers::db_get_metadata_and_changelog,
            tray::tray_open_route,
            tray::tray_open_search_hit,
            tray::tray_hide_popover,
            tray::tray_open_feedback,
            tray::send_test_notification,
            calendar_sync::calendar_sync_now,
            calendar_sync::calendar_sync_status,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Yarvis");

    app.run(|app_handle, event| match event {
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            tray::show_main_window(app_handle);
        }
        RunEvent::ExitRequested { .. } => {
            if let Some(flag) = app_handle.try_state::<tray::AppQuitFlag>() {
                flag.0.store(true, Ordering::SeqCst);
            }
        }
        _ => {}
    });
}
