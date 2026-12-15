use crate::app_session_id;
use crate::commands::settings::get_settings;
use crate::watcher::DbWatcherState;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;
use tauri::{AppHandle, State};
use yarvis_core::actions::{
    answer_question, close_question, create_manual_action, delete_question, list_all_questions,
    purge_old_questions, set_action_status, set_action_things_key, CreateManualActionInput,
};
use yarvis_core::activity_log::{
    default_activity_log_path_for_db, new_event_id, now_utc_millis, prune_activity_log,
    query_activity_log, record_event_for_db, ActivityLogEvent, ActivityLogQuery,
    ActivityLogResponse, PruneLogOptions, PruneLogReport,
};
use yarvis_core::calendar::{get_event_detail, set_conflict_resolved};
use yarvis_core::config::{
    delete_vip_channel, export_config_json, get_harness_config, import_briefing_config_yaml,
    import_config_json, save_harness_rules, set_vip_channel_active, upsert_vip_channel,
    ConfigExportReport, ConfigImportReport, HarnessConfig, HarnessRulesInput,
    UpsertVipChannelInput, VipSlackChannel, YamlImportReport,
};
use yarvis_core::db::{
    db_status, default_db_path, default_managed_docs_dir, expand_tilde, open_and_migrate,
};
use yarvis_core::docs::{ensure_markdown_file, get_document, read_document_markdown};
use yarvis_core::instructions::{
    create_instruction, delete_instruction, dismiss_instruction, list_instructions,
    ClaudeInstruction, CreateInstructionInput,
};
use yarvis_core::maintenance::{
    backup_db_with_options, compress_backup, delete_backup, list_backups, reset_briefing_data,
    restore_db, run_backup_maintenance, BackupEntry, BackupMaintenanceReport, BackupReport,
    BackupRetentionPolicy, CompressBackupReport, ResetDataReport, RestoreReport,
};
use yarvis_core::models::{
    ActionItemPreview, CalendarEventDetail, ConflictRecord, DayOverviewResponse, DbStatus,
    DocumentContent, FilterPresetRecord, PeriodSummary, QuestionPreview, SearchHit, TagRecord,
    TrackedTopicDetail, TrackedTopicRecord,
};
use yarvis_core::queries::{get_day_overview_response, get_related_context, RelatedContext};
use yarvis_core::review::get_period_summary;
use yarvis_core::search::search_fts;
use yarvis_core::seed::{seed_demo, seed_midday_update, seed_tag_stress, SeedDemoOpts, SeedReport};
use yarvis_core::tags::{
    delete_filter_preset, delete_tag, list_filter_presets, list_tags, save_filter_preset,
    set_tag_archived, set_tag_pinned, update_tag,
};
use yarvis_core::topics::{
    delete_tracked_topic, get_tracked_topic_detail, list_tracked_topics, reorder_tracked_topics,
    set_topic_active, upsert_tracked_topic, UpsertTrackedTopicInput,
};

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
    managed_docs_dir: Option<String>,
    date: Option<String>,
    tag_ids: Option<Vec<i64>>,
) -> Result<DayOverviewResponse, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    let ids = tag_ids.unwrap_or_default();
    get_day_overview_response(&conn, &path, &docs, date.as_deref(), &ids).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_related_context(
    db_path: String,
    entity_type: String,
    entity_id: i64,
) -> Result<RelatedContext, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    get_related_context(&conn, &entity_type, entity_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_list_instructions(
    db_path: String,
    entity_type: Option<String>,
    entity_id: Option<i64>,
    status: Option<String>,
) -> Result<Vec<ClaudeInstruction>, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    list_instructions(
        &conn,
        entity_type.as_deref(),
        entity_id,
        status.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_create_instruction(
    db_path: String,
    input: CreateInstructionInput,
) -> Result<ClaudeInstruction, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    create_instruction(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_dismiss_instruction(
    db_path: String,
    id: i64,
) -> Result<ClaudeInstruction, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    dismiss_instruction(&conn, id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_delete_instruction(db_path: String, id: i64) -> Result<bool, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    delete_instruction(&conn, id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_period_summary(
    db_path: String,
    managed_docs_dir: Option<String>,
    from_date: String,
    to_date: String,
    tag_ids: Option<Vec<i64>>,
) -> Result<PeriodSummary, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    let ids = tag_ids.unwrap_or_default();
    get_period_summary(&conn, &docs, &from_date, &to_date, &ids).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_list_topics(
    db_path: String,
    managed_docs_dir: Option<String>,
    active_only: Option<bool>,
    briefs_only: Option<bool>,
) -> Result<Vec<TrackedTopicRecord>, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    list_tracked_topics(
        &conn,
        &docs,
        active_only.unwrap_or(false),
        briefs_only.unwrap_or(false),
        None,
        &[],
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_topic_detail(
    db_path: String,
    managed_docs_dir: Option<String>,
    topic_id: i64,
) -> Result<Option<TrackedTopicDetail>, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    get_tracked_topic_detail(&conn, &docs, topic_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_upsert_topic(
    db_path: String,
    managed_docs_dir: Option<String>,
    input: UpsertTrackedTopicInput,
) -> Result<TrackedTopicRecord, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    upsert_tracked_topic(&conn, &docs, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_set_topic_active(
    db_path: String,
    managed_docs_dir: Option<String>,
    topic_id: i64,
    active: bool,
) -> Result<TrackedTopicRecord, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    set_topic_active(&conn, &docs, topic_id, active).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_reorder_topics(db_path: String, ordered_ids: Vec<i64>) -> Result<(), String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    reorder_tracked_topics(&conn, &ordered_ids).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_delete_topic(db_path: String, topic_id: i64) -> Result<(), String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    delete_tracked_topic(&conn, topic_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_get_harness_config(
    db_path: String,
    managed_docs_dir: Option<String>,
    active_only: Option<bool>,
) -> Result<HarnessConfig, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    get_harness_config(&conn, &docs, active_only.unwrap_or(false)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_upsert_vip_channel(
    db_path: String,
    input: UpsertVipChannelInput,
) -> Result<VipSlackChannel, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    upsert_vip_channel(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_set_vip_channel_active(
    db_path: String,
    id: i64,
    active: bool,
) -> Result<VipSlackChannel, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    set_vip_channel_active(&conn, id, active).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_delete_vip_channel(db_path: String, id: i64) -> Result<(), String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    delete_vip_channel(&conn, id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_save_harness_rules(
    db_path: String,
    managed_docs_dir: Option<String>,
    input: HarnessRulesInput,
) -> Result<HarnessConfig, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    save_harness_rules(&conn, &docs, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_import_config_yaml(
    db_path: String,
    managed_docs_dir: Option<String>,
    yaml_path: String,
) -> Result<YamlImportReport, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    import_briefing_config_yaml(&conn, Some(&docs), &yaml_path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_event_detail(
    db_path: String,
    event_id: i64,
) -> Result<Option<CalendarEventDetail>, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    get_event_detail(&conn, event_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_set_conflict_resolved(
    db_path: String,
    conflict_id: i64,
    resolved: bool,
) -> Result<ConflictRecord, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    set_conflict_resolved(&conn, conflict_id, resolved).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_create_action(
    db_path: String,
    input: CreateManualActionInput,
) -> Result<ActionItemPreview, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    create_manual_action(&conn, &input).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_list_filter_presets(db_path: String) -> Result<Vec<FilterPresetRecord>, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    list_filter_presets(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_save_filter_preset(
    db_path: String,
    name: String,
    tag_ids: Vec<i64>,
) -> Result<FilterPresetRecord, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    save_filter_preset(&conn, &name, &tag_ids).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_delete_filter_preset(db_path: String, id: i64) -> Result<(), String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    delete_filter_preset(&conn, id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_set_action_status(
    db_path: String,
    action_id: i64,
    status: String,
) -> Result<ActionItemPreview, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    set_action_status(&conn, action_id, &status).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_set_action_things_key(
    db_path: String,
    action_id: i64,
    dedup_key: String,
) -> Result<ActionItemPreview, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    set_action_things_key(&conn, action_id, &dedup_key).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_answer_question(
    db_path: String,
    question_id: i64,
    answer: String,
) -> Result<QuestionPreview, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    answer_question(&conn, question_id, &answer).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_list_all_questions(db_path: String) -> Result<Vec<QuestionPreview>, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    list_all_questions(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_close_question(
    db_path: String,
    question_id: i64,
    status: String,
) -> Result<QuestionPreview, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    close_question(&conn, question_id, &status).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_delete_question(db_path: String, question_id: i64) -> Result<(), String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    delete_question(&conn, question_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_purge_questions(
    db_path: String,
    older_than: String,
    include_pending: Option<bool>,
) -> Result<i64, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    purge_old_questions(&conn, &older_than, include_pending.unwrap_or(false))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_search(
    db_path: String,
    query: String,
    date: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<SearchHit>, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    search_fts(&conn, &query, date.as_deref(), limit.unwrap_or(25)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_read_document(
    db_path: String,
    doc_id: i64,
) -> Result<DocumentContent, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    read_document_markdown(&conn, doc_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_read_memory(
    db_path: String,
    docs_dir: Option<String>,
) -> Result<DocumentContent, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;

    // 1. Prefer an already-registered memory document that exists on disk
    let registered = yarvis_core::docs::list_documents(&conn, Some("memory"))
        .map_err(|e| e.to_string())?;
    if let Some(doc) = registered.into_iter().find(|d| d.exists) {
        return read_document_markdown(&conn, doc.id).map_err(|e| e.to_string());
    }

    // 2. Fall back to well-known memory.md paths, auto-registering if found
    let managed_dir = docs_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(expand_tilde)
        .unwrap_or_else(yarvis_core::db::default_managed_docs_dir);

    let candidates = [
        (managed_dir.join("memory.md"), "managed"),
        (expand_tilde("~/claude-chats/memory.md"), "external"),
        (expand_tilde("~/claude-chats/briefings/memory.md"), "external"),
    ];

    for (cand, ownership) in candidates {
        if cand.is_file() {
            let reg = yarvis_core::docs::register_document(
                &conn,
                &yarvis_core::docs::RegisterDocumentInput {
                    kind: "memory".into(),
                    title: "Yarvis Memory (memory.md)".into(),
                    path: cand.to_string_lossy().to_string(),
                    ownership: ownership.into(),
                    summary: Some("Persistent briefing memory document".into()),
                },
            )
            .map_err(|e| e.to_string())?;
            return read_document_markdown(&conn, reg.id).map_err(|e| e.to_string());
        }
    }

    Err("No memory.md found yet (checked registered docs, ~/.yarvis/docs/memory.md, and ~/claude-chats/memory.md).".into())
}

#[tauri::command]
pub fn dashboard_v2_open_document(
    db_path: String,
    doc_id: i64,
    reveal: bool,
) -> Result<(), String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    let doc = get_document(&conn, doc_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Document id {doc_id} not found"))?;
    let target = expand_tilde(&doc.path);
    ensure_markdown_file(&target).map_err(|e| e.to_string())?;
    if !target.is_file() {
        return Err(format!("Document file not found on disk: {}", target.display()));
    }
    let mut cmd = Command::new("open");
    if reveal {
        cmd.arg("-R");
    }
    cmd.arg(&target);
    let status = cmd
        .status()
        .map_err(|e| format!("Failed to launch macOS open: {e}"))?;
    if !status.success() {
        return Err(format!("open exited with status {status}"));
    }
    Ok(())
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
pub fn dashboard_v2_set_tag_archived(
    db_path: String,
    tag_id: i64,
    archived: bool,
) -> Result<TagRecord, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    set_tag_archived(&conn, tag_id, archived).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_update_tag(
    db_path: String,
    tag_id: i64,
    label: Option<String>,
    color: Option<String>,
) -> Result<TagRecord, String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    let color_opt = color.map(|c| {
        let t = c.trim().to_string();
        if t.is_empty() { None } else { Some(t) }
    });
    update_tag(
        &conn,
        tag_id,
        label.as_deref(),
        color_opt.as_ref().map(|o| o.as_deref()),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_delete_tag(db_path: String, tag_id: i64) -> Result<(), String> {
    let path = resolve_db(&db_path);
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    delete_tag(&conn, tag_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_reset_data(db_path: String) -> Result<ResetDataReport, String> {
    let path = resolve_db(&db_path);
    let started = Instant::now();
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    let rep = reset_briefing_data(&conn).map_err(|e| e.to_string())?;
    record_event_for_db(
        &path,
        &ActivityLogEvent {
            id: new_event_id(),
            ts: now_utc_millis(),
            session_id: app_session_id().to_string(),
            source: "app".into(),
            client: Some("Yarvis.app".into()),
            kind: "maintenance".into(),
            name: "reset_briefing_data".into(),
            category: "system".into(),
            status: "ok".into(),
            duration_ms: Some(started.elapsed().as_millis() as u64),
            summary: Some(format!(
                "Reset briefing data ({} days, {} actions, {} questions cleared)",
                rep.days_deleted, rep.actions_deleted, rep.questions_deleted
            )),
            args: None,
            error: None,
        },
    );
    Ok(rep)
}

#[tauri::command]
pub fn dashboard_v2_backup_db(
    db_path: String,
    target_path: Option<String>,
    compress: Option<bool>,
) -> Result<BackupReport, String> {
    let path = resolve_db(&db_path);
    let started = Instant::now();
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    let target = target_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(expand_tilde);
    let want_compress = compress.unwrap_or_else(|| {
        get_settings()
            .map(|s| s.backup_compress_new)
            .unwrap_or(true)
    });
    let rep = backup_db_with_options(&conn, &path, target.as_deref(), want_compress)
        .map_err(|e| e.to_string())?;
    record_event_for_db(
        &path,
        &ActivityLogEvent {
            id: new_event_id(),
            ts: now_utc_millis(),
            session_id: app_session_id().to_string(),
            source: "app".into(),
            client: Some("Yarvis.app".into()),
            kind: "maintenance".into(),
            name: "backup_db".into(),
            category: "system".into(),
            status: "ok".into(),
            duration_ms: Some(started.elapsed().as_millis() as u64),
            summary: Some(format!(
                "Created {} backup ({} bytes, schema v{})",
                if rep.compressed { "gzip" } else { "raw" },
                rep.size_bytes,
                rep.schema_version
            )),
            args: Some(serde_json::json!({
                "backup_path": rep.backup_path,
                "compressed": rep.compressed,
                "size_bytes": rep.size_bytes,
                "uncompressed_size_bytes": rep.uncompressed_size_bytes
            })),
            error: None,
        },
    );
    Ok(rep)
}

#[tauri::command]
pub fn dashboard_v2_list_backups(db_path: String) -> Result<Vec<BackupEntry>, String> {
    let path = resolve_db(&db_path);
    list_backups(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_compress_backup(
    db_path: String,
    backup_path: String,
) -> Result<CompressBackupReport, String> {
    let path = resolve_db(&db_path);
    let started = Instant::now();
    let rep = compress_backup(&backup_path).map_err(|e| e.to_string())?;
    record_event_for_db(
        &path,
        &ActivityLogEvent {
            id: new_event_id(),
            ts: now_utc_millis(),
            session_id: app_session_id().to_string(),
            source: "app".into(),
            client: Some("Yarvis.app".into()),
            kind: "maintenance".into(),
            name: "compress_backup".into(),
            category: "system".into(),
            status: "ok".into(),
            duration_ms: Some(started.elapsed().as_millis() as u64),
            summary: Some(format!(
                "Compressed backup ({} -> {} bytes, saved {} bytes)",
                rep.size_before_bytes, rep.size_after_bytes, rep.bytes_saved
            )),
            args: Some(serde_json::json!({
                "compressed_path": rep.compressed_path,
                "bytes_saved": rep.bytes_saved
            })),
            error: None,
        },
    );
    Ok(rep)
}

#[tauri::command]
pub fn dashboard_v2_delete_backup(db_path: String, backup_path: String) -> Result<u64, String> {
    let path = resolve_db(&db_path);
    let freed = delete_backup(&path, &backup_path).map_err(|e| e.to_string())?;
    record_event_for_db(
        &path,
        &ActivityLogEvent {
            id: new_event_id(),
            ts: now_utc_millis(),
            session_id: app_session_id().to_string(),
            source: "app".into(),
            client: Some("Yarvis.app".into()),
            kind: "maintenance".into(),
            name: "delete_backup".into(),
            category: "system".into(),
            status: "ok".into(),
            duration_ms: None,
            summary: Some(format!("Deleted backup ({freed} bytes freed)")),
            args: Some(serde_json::json!({ "backup_path": backup_path, "bytes_freed": freed })),
            error: None,
        },
    );
    Ok(freed)
}

#[tauri::command]
pub fn dashboard_v2_backup_maintenance(
    db_path: String,
    keep_daily: usize,
    keep_weekly: usize,
    keep_monthly: usize,
    compress_kept: bool,
    dry_run: bool,
) -> Result<BackupMaintenanceReport, String> {
    let path = resolve_db(&db_path);
    let started = Instant::now();
    let policy = BackupRetentionPolicy {
        keep_daily,
        keep_weekly,
        keep_monthly,
        compress_kept,
    };
    let rep = run_backup_maintenance(&path, &policy, dry_run).map_err(|e| e.to_string())?;
    if !dry_run {
        record_event_for_db(
            &path,
            &ActivityLogEvent {
                id: new_event_id(),
                ts: now_utc_millis(),
                session_id: app_session_id().to_string(),
                source: "app".into(),
                client: Some("Yarvis.app".into()),
                kind: "maintenance".into(),
                name: "backup_maintenance".into(),
                category: "system".into(),
                status: "ok".into(),
                duration_ms: Some(started.elapsed().as_millis() as u64),
                summary: Some(format!(
                    "Backup maintenance: compressed {}, deleted {}, kept {} ({} bytes saved)",
                    rep.compressed_count, rep.deleted_count, rep.kept_count, rep.bytes_saved
                )),
                args: Some(serde_json::to_value(&policy).unwrap_or_default()),
                error: None,
            },
        );
    }
    Ok(rep)
}

#[tauri::command]
pub fn dashboard_v2_restore_db(
    db_path: String,
    backup_path: String,
) -> Result<RestoreReport, String> {
    let path = resolve_db(&db_path);
    let started = Instant::now();
    let rep = restore_db(&path, &backup_path).map_err(|e| e.to_string())?;
    record_event_for_db(
        &path,
        &ActivityLogEvent {
            id: new_event_id(),
            ts: now_utc_millis(),
            session_id: app_session_id().to_string(),
            source: "app".into(),
            client: Some("Yarvis.app".into()),
            kind: "maintenance".into(),
            name: "restore_db".into(),
            category: "system".into(),
            status: "ok".into(),
            duration_ms: Some(started.elapsed().as_millis() as u64),
            summary: Some(format!(
                "Restored DB from {} (schema v{})",
                rep.restored_from, rep.schema_version
            )),
            args: Some(serde_json::json!({
                "restored_from": rep.restored_from,
                "safety_backup_path": rep.safety_backup_path,
                "schema_version": rep.schema_version,
                "migrated_steps": rep.migrated_steps
            })),
            error: None,
        },
    );
    Ok(rep)
}

#[tauri::command]
pub fn activity_log_query(
    db_path: String,
    query: Option<ActivityLogQuery>,
) -> Result<ActivityLogResponse, String> {
    let path = resolve_db(&db_path);
    let log_path = default_activity_log_path_for_db(&path);
    query_activity_log(&log_path, &query.unwrap_or_default()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn activity_log_prune(
    db_path: String,
    opts: PruneLogOptions,
) -> Result<PruneLogReport, String> {
    let path = resolve_db(&db_path);
    let log_path = default_activity_log_path_for_db(&path);
    prune_activity_log(&log_path, &opts).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_export_config(
    db_path: String,
    managed_docs_dir: Option<String>,
    target_path: String,
) -> Result<ConfigExportReport, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    export_config_json(&conn, &docs, &target_path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_v2_import_config(
    db_path: String,
    managed_docs_dir: Option<String>,
    source_path: String,
) -> Result<ConfigImportReport, String> {
    let path = resolve_db(&db_path);
    let docs = resolve_docs(managed_docs_dir.as_deref().unwrap_or(""));
    let conn = open_and_migrate(&path).map_err(|e| e.to_string())?;
    import_config_json(&conn, &docs, &source_path).map_err(|e| e.to_string())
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
