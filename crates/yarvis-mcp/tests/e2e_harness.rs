use serde_json::{json, Value};
use std::fs;
use tempfile::tempdir;
use yarvis_core::actions::{answer_question, set_action_status};
use yarvis_core::calendar::set_conflict_resolved;
use yarvis_core::db::open_and_migrate;
use yarvis_core::maintenance::{purge_old_data, vacuum_db, PurgeOptions};
use yarvis_core::queries::get_day_overview_with_docs_dir;
use yarvis_core::tags::set_tag_pinned;
use yarvis_core::topics::{upsert_tracked_topic, UpsertTrackedTopicInput};
use yarvis_mcp::handle_request_with_docs;

fn call_tool(db: &std::path::Path, docs: &std::path::Path, name: &str, args: Value) -> Value {
    let resp = handle_request_with_docs(
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }),
        db,
        docs,
    )
    .expect("MCP tool call must return a response");
    assert!(
        resp.get("error").is_none(),
        "Tool {name} failed: {}",
        resp["error"]
    );
    let text = resp["result"]["content"][0]["text"]
        .as_str()
        .expect("Tool result must carry text content");
    serde_json::from_str(text).expect("Tool result text must be valid JSON")
}

#[test]
fn full_morning_user_interaction_and_midday_update_e2e_via_mcp() {
    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("yarvis-e2e.db");
    let docs_dir = tmp.path().join("docs");
    fs::create_dir_all(&docs_dir).unwrap();

    // 1. Handshake & verify all 7 embedded documentation resources are listed
    let res_list = handle_request_with_docs(
        &json!({"jsonrpc":"2.0","id":1,"method":"resources/list"}),
        &db_path,
        &docs_dir,
    )
    .unwrap();
    let resources = res_list["result"]["resources"].as_array().unwrap();
    assert_eq!(resources.len(), 7);
    assert!(resources
        .iter()
        .any(|r| r["uri"] == "yarvis://docs/formatting-guidelines"));

    // Pre-configure a Tracked Topic (as the user does on /dashboard/topics)
    {
        let conn = open_and_migrate(&db_path).unwrap();
        upsert_tracked_topic(
            &conn,
            &docs_dir,
            &UpsertTrackedTopicInput {
                slug: Some("eu-ai-act".into()),
                title: "EU AI Act".into(),
                kind: Some("topic".into()),
                description: Some("Track enforcement dates".into()),
                tracking_prompt: Some("Watch GPAI updates".into()),
                cadence: Some("daily".into()),
                active: Some(true),
                generate_brief: Some(true),
                doc_ownership: Some("managed".into()),
                ..Default::default()
            },
        )
        .unwrap();
    }

    // 2. Morning Run purely through yarvis mcp tools
    let run = call_tool(
        &db_path,
        &docs_dir,
        "start_briefing_run",
        json!({ "date": "2026-12-01", "run_type": "morning", "summary": "Morning run started" }),
    );
    let run_id = run["id"].as_i64().unwrap();

    call_tool(
        &db_path,
        &docs_dir,
        "upsert_briefing_day",
        json!({
            "date": "2026-12-01",
            "greeting": "Ready for launch day.",
            "focus_text": "Close Acme InfoSec sign-off.",
            "calendar_summary": "2 key meetings today."
        }),
    );

    let deal_tag = call_tool(
        &db_path,
        &docs_dir,
        "upsert_tag",
        json!({ "namespace": "deal", "slug": "acme-corp", "label": "Acme Corp", "color": "#8aadf4" }),
    );
    let deal_tag_id = deal_tag["id"].as_i64().unwrap();

    let prep_file = docs_dir.join("prep-acme.md");
    fs::write(&prep_file, "# Acme Prep\nAlign on KMS rotation.").unwrap();
    let prep_doc = call_tool(
        &db_path,
        &docs_dir,
        "register_document",
        json!({
            "kind": "prep",
            "title": "Acme Prep",
            "path": prep_file.to_string_lossy(),
            "ownership": "managed"
        }),
    );

    let ev1 = call_tool(
        &db_path,
        &docs_dir,
        "upsert_calendar_event",
        json!({
            "date": "2026-12-01",
            "external_id": "gcal-acme",
            "title": "Acme Architecture Review",
            "start_at": "2026-12-01T11:00:00+01:00",
            "end_at": "2026-12-01T12:00:00+01:00",
            "urgency": "high",
            "prep_doc_id": prep_doc["id"],
            "tags": ["deal:acme-corp"],
            "attendees": [
                { "name": "Elena Rostova", "rsvp_status": "accepted", "is_external": true, "company": "Acme Corp" }
            ]
        }),
    );
    let ev1_id = ev1["id"].as_i64().unwrap();
    assert_eq!(ev1["start_at"], "2026-12-01T10:00:00Z");

    let ev2 = call_tool(
        &db_path,
        &docs_dir,
        "upsert_calendar_event",
        json!({
            "date": "2026-12-01",
            "external_id": "gcal-overlap",
            "title": "Internal Sync",
            "start_at": "2026-12-01T10:30:00Z",
            "end_at": "2026-12-01T11:00:00Z"
        }),
    );
    let ev2_id = ev2["id"].as_i64().unwrap();

    let conflict = call_tool(
        &db_path,
        &docs_dir,
        "upsert_conflict",
        json!({
            "date": "2026-12-01",
            "event_a_id": ev1_id,
            "event_b_id": ev2_id,
            "conflict_time": "2026-12-01T10:30:00Z",
            "description": "Overlaps Acme call"
        }),
    );
    let conflict_id = conflict["id"].as_i64().unwrap();

    call_tool(
        &db_path,
        &docs_dir,
        "upsert_deep_brief",
        json!({
            "subject_type": "company",
            "subject_name": "Acme Corp",
            "summary": "$420k ARR EU fintech consolidation.",
            "event_id": ev1_id
        }),
    );

    call_tool(
        &db_path,
        &docs_dir,
        "upsert_email_item",
        json!({
            "date": "2026-12-01",
            "external_id": "em-1",
            "bucket": "act_today",
            "subject": "KMS Rotation Question",
            "sender": "jonas@acme.example",
            "summary": "Confirm 90-day rotation SLA.",
            "tags": ["deal:acme-corp"]
        }),
    );

    call_tool(
        &db_path,
        &docs_dir,
        "upsert_slack_channel",
        json!({
            "date": "2026-12-01",
            "channel_name": "#deal-acme",
            "activity_level": "busy",
            "summary": "InfoSec ready to sign off.",
            "messages": [
                {
                    "external_ts": "1700.1",
                    "author": "Priya",
                    "summary": "VPC peering approved.",
                    "posted_at": "2026-12-01T08:00:00Z",
                    "tags": ["deal:acme-corp"]
                }
            ]
        }),
    );

    let act = call_tool(
        &db_path,
        &docs_dir,
        "upsert_action_item",
        json!({
            "external_key": "act-kms",
            "title": "Confirm 90-day KMS rotation",
            "urgency": "high",
            "first_seen_date": "2026-12-01",
            "event_id": ev1_id,
            "tags": ["deal:acme-corp"]
        }),
    );
    let act_id = act["id"].as_i64().unwrap();

    let q = call_tool(
        &db_path,
        &docs_dir,
        "upsert_question",
        json!({
            "external_key": "q-overlap",
            "title": "Skip internal sync?",
            "context": "Overlaps Acme.",
            "asked_date": "2026-12-01"
        }),
    );
    let q_id = q["id"].as_i64().unwrap();

    call_tool(
        &db_path,
        &docs_dir,
        "upsert_topic_update",
        json!({
            "topic_slug": "eu-ai-act",
            "date": "2026-12-01",
            "headline": "Annex IV template released",
            "delta_note": "Final template published today",
            "bullets": ["Template live"],
            "signal_level": "notable",
            "long_markdown": "# EU AI Act\n\nAnnex IV live."
        }),
    );

    call_tool(
        &db_path,
        &docs_dir,
        "finish_briefing_run",
        json!({ "run_id": run_id, "status": "completed", "summary": "Morning briefing done" }),
    );

    // 3. Simulate user actions in the Yarvis UI
    {
        let conn = open_and_migrate(&db_path).unwrap();
        set_action_status(&conn, act_id, "done").unwrap();
        answer_question(&conn, q_id, "Yes, decline internal sync.").unwrap();
        set_conflict_resolved(&conn, conflict_id, true).unwrap();
        set_tag_pinned(&conn, deal_tag_id, true).unwrap();
    }

    // 4. Midday Update Run via MCP — reads user answers, attaches Slack update, reruns upserts
    let answered = call_tool(&db_path, &docs_dir, "list_answered_questions", json!({}));
    assert_eq!(answered.as_array().unwrap().len(), 1);
    call_tool(
        &db_path,
        &docs_dir,
        "mark_question_processed",
        json!({ "question_id": q_id }),
    );

    let topics = call_tool(&db_path, &docs_dir, "list_tracked_topics", json!({ "active_only": true }));
    assert_eq!(topics.as_array().unwrap().len(), 1);
    assert!(topics[0]["doc_exists"].as_bool().unwrap());

    call_tool(
        &db_path,
        &docs_dir,
        "add_event_update",
        json!({
            "date": "2026-12-01",
            "event_external_id": "gcal-acme",
            "source": "slack",
            "title": "#deal-acme",
            "summary": "Legal cleared redlines."
        }),
    );

    // Re-upsert action, question, conflict, tag — verify NONE of the user-owned state is clobbered!
    let act_rerun = call_tool(
        &db_path,
        &docs_dir,
        "upsert_action_item",
        json!({ "external_key": "act-kms", "title": "Confirm 90-day KMS rotation" }),
    );
    assert_eq!(act_rerun["status"], "done");

    let q_rerun = call_tool(
        &db_path,
        &docs_dir,
        "upsert_question",
        json!({ "external_key": "q-overlap", "title": "Skip internal sync?" }),
    );
    assert_eq!(q_rerun["status"], "processed");
    assert_eq!(q_rerun["answer"], "Yes, decline internal sync.");

    let conflict_rerun = call_tool(
        &db_path,
        &docs_dir,
        "upsert_conflict",
        json!({
            "date": "2026-12-01",
            "event_a_id": ev1_id,
            "event_b_id": ev2_id,
            "conflict_time": "2026-12-01T10:30:00Z",
            "description": "Still overlaps"
        }),
    );
    assert!(conflict_rerun["resolved"].as_bool().unwrap());

    let tag_rerun = call_tool(
        &db_path,
        &docs_dir,
        "upsert_tag",
        json!({ "namespace": "deal", "slug": "acme-corp", "label": "Acme Corp" }),
    );
    assert!(tag_rerun["pinned"].as_bool().unwrap());

    // 5. Verify overview + maintenance purge/vacuum cleanly
    let conn = open_and_migrate(&db_path).unwrap();
    let ov = get_day_overview_with_docs_dir(&conn, &docs_dir, Some("2026-12-01"), &[])
        .unwrap()
        .unwrap();
    assert_eq!(ov.calendar_events.len(), 2);
    assert_eq!(ov.calendar_events[0].update_count, 1);
    assert_eq!(ov.tracked_topics.len(), 1);

    let dry = purge_old_data(
        &conn,
        &PurgeOptions {
            older_than: "2026-12-02".into(),
            keep_open_actions: true,
            keep_unprocessed_questions: true,
            dry_run: true,
        },
    )
    .unwrap();
    assert_eq!(dry.days_deleted, 1);
    assert!(vacuum_db(&conn, &db_path).unwrap().size_after_bytes > 0);
}
