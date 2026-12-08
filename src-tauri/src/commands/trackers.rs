use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use yarvis_core::db::{
    default_db_path, expand_tilde, get_db_metadata, list_schema_changelog, open_and_migrate,
    SchemaChangelogEntry, LATEST_SCHEMA_VERSION,
};
use yarvis_core::maintenance::{
    get_db_domain_counts, reset_all_trackers_data, reset_tracker_data, DbDomainCounts,
    ResetTrackersReport,
};
use yarvis_core::trackers::{
    delete_ask_tracker, export_tracker_json_file, get_tracker_dashboard_data,
    import_tracker_from_path, list_ask_trackers, set_tracker_ask_triage, set_tracker_people,
    set_tracker_topic_triage, upsert_ask_tracker, AskTrackerRecord, SetTrackerAskTriageInput,
    SetTrackerTopicTriageInput, TrackerAskRecord, TrackerDashboardState, TrackerExportReport,
    TrackerImportReport, TrackerPersonInput, TrackerTopicTriageRecord, UpsertAskTrackerInput,
    DEFAULT_TRACKER_SLUG,
};

fn resolve_db(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        default_db_path()
    } else {
        expand_tilde(trimmed)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DbMetadataAndChangelog {
    pub latest_schema_version: i64,
    pub metadata: BTreeMap<String, String>,
    pub changelog: Vec<SchemaChangelogEntry>,
}

#[tauri::command]
pub fn tracker_list(
    db_path: String,
    active_only: Option<bool>,
) -> Result<Vec<AskTrackerRecord>, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    list_ask_trackers(&conn, active_only.unwrap_or(false)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_upsert(
    db_path: String,
    input: UpsertAskTrackerInput,
) -> Result<AskTrackerRecord, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    upsert_ask_tracker(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_delete(db_path: String, slug: String) -> Result<bool, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    delete_ask_tracker(&conn, &slug).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_get_state(
    db_path: String,
    tracker_slug: Option<String>,
) -> Result<TrackerDashboardState, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    get_tracker_dashboard_data(&conn, tracker_slug.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_set_ask_triage(
    db_path: String,
    input: SetTrackerAskTriageInput,
) -> Result<TrackerAskRecord, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    set_tracker_ask_triage(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_set_topic_triage(
    db_path: String,
    input: SetTrackerTopicTriageInput,
) -> Result<TrackerTopicTriageRecord, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    set_tracker_topic_triage(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_set_person_group(
    db_path: String,
    person: TrackerPersonInput,
) -> Result<usize, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    set_tracker_people(&conn, &[person]).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_import_json(
    db_path: String,
    source_dir: String,
    tracker_slug: Option<String>,
) -> Result<TrackerImportReport, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    let slug = tracker_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TRACKER_SLUG);
    import_tracker_from_path(&conn, slug, &source_dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_export_json(
    db_path: String,
    export_path: String,
    tracker_slug: Option<String>,
) -> Result<TrackerExportReport, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    let slug = tracker_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TRACKER_SLUG);
    export_tracker_json_file(&conn, slug, &export_path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tracker_reset_data(
    db_path: String,
    tracker_slug: Option<String>,
) -> Result<ResetTrackersReport, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    match tracker_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
    {
        Some(slug) => reset_tracker_data(&conn, slug).map_err(|e| e.to_string()),
        None => reset_all_trackers_data(&conn).map_err(|e| e.to_string()),
    }
}

#[tauri::command]
pub fn db_get_domain_counts(db_path: String) -> Result<DbDomainCounts, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    Ok(get_db_domain_counts(&conn))
}

#[tauri::command]
pub fn db_get_metadata_and_changelog(
    db_path: String,
    limit: Option<usize>,
) -> Result<DbMetadataAndChangelog, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    let metadata = get_db_metadata(&conn).map_err(|e| e.to_string())?;
    let changelog = list_schema_changelog(&conn, limit.unwrap_or(25)).map_err(|e| e.to_string())?;
    Ok(DbMetadataAndChangelog {
        latest_schema_version: LATEST_SCHEMA_VERSION,
        metadata,
        changelog,
    })
}
