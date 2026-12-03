mod commands;
mod watcher;

pub fn run() {
    tauri::Builder::default()
        .manage(watcher::DbWatcherState::default())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::get_default_settings,
            commands::system::get_system_info,
            commands::system::get_python_version,
            commands::system::get_sqlite_version,
            commands::system::get_data_dir_size,
            commands::briefings::scan_briefings,
            commands::briefings::list_date_files,
            commands::briefings::read_briefing,
            commands::briefings::toggle_checkbox,
            commands::dashboard_v2::dashboard_v2_status,
            commands::dashboard_v2::dashboard_v2_overview,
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
            commands::dashboard_v2::dashboard_v2_set_action_status,
            commands::dashboard_v2::dashboard_v2_set_action_things_key,
            commands::dashboard_v2::dashboard_v2_answer_question,
            commands::dashboard_v2::dashboard_v2_search,
            commands::dashboard_v2::dashboard_v2_read_document,
            commands::dashboard_v2::dashboard_v2_open_document,
            commands::dashboard_v2::dashboard_v2_list_tags,
            commands::dashboard_v2::dashboard_v2_set_tag_pinned,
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Yarvis");
}
