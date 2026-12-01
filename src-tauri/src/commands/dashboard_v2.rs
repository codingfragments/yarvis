use crate::watcher::DbWatcherState;
use std::path::PathBuf;
use tauri::{AppHandle, State};
use yarvis_core::db::{
    db_status, default_db_path, default_managed_docs_dir, expand_tilde, open_and_migrate,
};
use yarvis_core::models::{DayOverviewResponse, DbStatus, TagRecord};
use yarvis_core::queries::get_day_overview_response;
use yarvis_core::seed::{seed_demo, seed_midday_update, seed_tag_stress, SeedDemoOpts, SeedReport};
use yarvis_core::tags::{list_tags, set_tag_pinned};

fn resolve_db(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        default_db_path()
    } else {
        expand_tilde(trimmed)
    }
}

fn resolve_docs(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        default_managed_docs_dir()
    } else {
        expand_tilde(trimmed)
    }
}

#[tauri::command]
pub fn dashboard_v2_status(db_path: String) -> Result<DbStatus, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    db_status(&conn, &path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_overview(
    db_path: String,
    date: Option<String>,
    tag_ids: Option<Vec<i64>>,
) -> Result<DayOverviewResponse, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    let ids = tag_ids.unwrap_or_default();
    get_day_overview_response(&conn, &path, date.as_deref(), &ids).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_list_tags(
    db_path: String,
    date: Option<String>,
    include_archived: Option<bool>,
) -> Result<Vec<TagRecord>, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    list_tags(&conn, date.as_deref(), None, include_archived.unwrap_or(false))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_set_tag_pinned(
    db_path: String,
    tag_id: i64,
    pinned: bool,
) -> Result<TagRecord, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    set_tag_pinned(&conn, tag_id, pinned).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_watch(
    app: AppHandle,
    watcher: State<'_, DbWatcherState>,
    db_path: String,
) -> Result<(), String> {
    let path = resolve_db(&db_path);
    let _ = open_and_migrate(&path).map_err(|e| e.to_string())?;
    watcher.watch(app, path)
}

#[tauri::command]
pub fn dashboard_v2_seed_demo(
    db_path: String,
    managed_docs_dir: String,
    reset: Option<bool>,
) -> Result<SeedReport, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(&managed_docs_dir);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    seed_demo(
        &conn,
        &docs,
        &SeedDemoOpts {
            days: 5,
            tags: 40,
            write_sample_docs: true,
            reset: reset.unwrap_or(false),
            anchor_date: None,
        },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_seed_midday_update(
    db_path: String,
    date: Option<String>,
) -> Result<SeedReport, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    seed_midday_update(&conn, date.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_seed_tag_stress(
    db_path: String,
    tag_count: Option<usize>,
) -> Result<SeedReport, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    seed_tag_stress(&conn, tag_count.unwrap_or(80)).map_err(|e| e.to_string())
}
