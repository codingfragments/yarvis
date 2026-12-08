use std::path::PathBuf;
use yarvis_core::db::{default_db_path, expand_tilde, open_and_migrate};
use yarvis_core::maintenance::{
    get_db_domain_counts, reset_oli_data, reset_tracker_data, DbDomainCounts, ResetOliReport,
};
use yarvis_core::oli::{
    delete_ask_tracker, export_oli_json_file, get_oli_dashboard_data, import_oli_from_path,
    list_ask_trackers, set_oli_ask_triage, set_oli_people, set_oli_topic_triage,
    upsert_ask_tracker, AskTrackerRecord, OliAskRecord, OliDashboardState, OliExportReport,
    OliImportReport, OliPersonInput, OliSetAskTriageInput, OliSetTopicTriageInput,
    OliTopicTriageRecord, UpsertAskTrackerInput, DEFAULT_TRACKER_SLUG,
};

fn resolve_db(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        default_db_path()
    } else {
        expand_tilde(trimmed)
    }
}

#[tauri::command]
pub fn ask_tracker_list(
    db_path: String,
    active_only: Option<bool>,
) -> Result<Vec<AskTrackerRecord>, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    list_ask_trackers(&conn, active_only.unwrap_or(false)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ask_tracker_upsert(
    db_path: String,
    input: UpsertAskTrackerInput,
) -> Result<AskTrackerRecord, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    upsert_ask_tracker(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ask_tracker_delete(db_path: String, slug: String) -> Result<bool, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    delete_ask_tracker(&conn, &slug).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn oli_get_state(
    db_path: String,
    tracker_slug: Option<String>,
) -> Result<OliDashboardState, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    get_oli_dashboard_data(&conn, tracker_slug.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn oli_set_ask_triage(
    db_path: String,
    input: OliSetAskTriageInput,
) -> Result<OliAskRecord, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    set_oli_ask_triage(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn oli_set_topic_triage(
    db_path: String,
    input: OliSetTopicTriageInput,
) -> Result<OliTopicTriageRecord, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    set_oli_topic_triage(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn oli_set_person_group(
    db_path: String,
    person: OliPersonInput,
) -> Result<usize, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    set_oli_people(&conn, &[person]).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn oli_import_json_dir(
    db_path: String,
    source_dir: String,
    tracker_slug: Option<String>,
) -> Result<OliImportReport, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    let slug = tracker_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TRACKER_SLUG);
    import_oli_from_path(&conn, slug, &source_dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn oli_export_json_file(
    db_path: String,
    export_path: String,
    tracker_slug: Option<String>,
) -> Result<OliExportReport, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    let slug = tracker_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TRACKER_SLUG);
    export_oli_json_file(&conn, slug, &export_path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn oli_reset_data(
    db_path: String,
    tracker_slug: Option<String>,
) -> Result<ResetOliReport, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    match tracker_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
    {
        Some(slug) => reset_tracker_data(&conn, slug).map_err(|e| e.to_string()),
        None => reset_oli_data(&conn).map_err(|e| e.to_string()),
    }
}

#[tauri::command]
pub fn db_get_domain_counts(db_path: String) -> Result<DbDomainCounts, String> {
    let conn = open_and_migrate(&resolve_db(&db_path)).map_err(|e| e.to_string())?;
    Ok(get_db_domain_counts(&conn))
}
