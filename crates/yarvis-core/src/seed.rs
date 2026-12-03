use crate::search::rebuild_search_index;
use crate::time::{normalize_utc, now_utc, today_utc_date, validate_date};
use crate::topics::{
    upsert_topic_update, upsert_tracked_topic, UpsertTopicUpdateInput, UpsertTrackedTopicInput,
};
use crate::models::TopicSourceLink;
use crate::{CoreError, Result};
use chrono::{Duration, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct SeedDemoOpts {
    pub days: usize,
    pub tags: usize,
    pub write_sample_docs: bool,
    pub reset: bool,
    pub anchor_date: Option<String>,
}

impl Default for SeedDemoOpts {
    fn default() -> Self {
        Self {
            days: 5,
            tags: 40,
            write_sample_docs: false,
            reset: false,
            anchor_date: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedReport {
    pub scenario: String,
    pub dates_seeded: Vec<String>,
    pub tags_ensured: usize,
    pub events_inserted: usize,
    pub updates_inserted: usize,
    pub docs_written: usize,
}

const DEAL_SEEDS: &[(&str, &str, &str, &str, bool)] = &[
    ("acme-corp", "Acme Corp", "#8aadf4", "Technical Evaluation", true),
    ("globex", "Globex", "#a6da95", "Proposal", true),
    ("nordic-bank", "Nordic Bank", "#eed49f", "Discovery", false),
    ("helios-ai", "Helios AI", "#f5a97f", "Security Review", false),
    ("kestrel-health", "Kestrel Health", "#c6a0f6", "Procurement", false),
    ("velox-cloud", "Velox Cloud", "#8bd5ca", "Renewal", false),
    ("cobalt-retail", "Cobalt Retail", "#ed8796", "Expansion", false),
    ("stratos-fin", "Stratos FinTech", "#91d7e3", "Qualification", false),
    ("meridian-bio", "Meridian Bio", "#f5bde6", "Pilot", false),
    ("apex-logistics", "Apex Logistics", "#b7bdf8", "Negotiation", false),
];

const TOPIC_SEEDS: &[(&str, &str, bool)] = &[
    ("q4-planning", "Q4 Planning", true),
    ("security-review", "Security Review", false),
    ("hiring", "Hiring", true),
    ("observability", "Observability", false),
    ("ai-agents", "AI Agents", false),
    ("architecture", "Architecture", false),
    ("pricing", "Pricing", false),
    ("enablement", "Enablement", false),
    ("compliance", "Compliance", false),
    ("roadmap", "Roadmap", false),
    ("incident-followup", "Incident Follow-up", false),
    ("executive-briefing", "Executive Briefing", false),
];

const PERSON_SEEDS: &[(&str, &str)] = &[
    ("elena-rostova", "Elena Rostova"),
    ("marcus-chen", "Marcus Chen"),
    ("maya-lin", "Maya Lin"),
    ("jonas-berg", "Jonas Berg"),
    ("priya-nair", "Priya Nair"),
    ("david-keller", "David Keller"),
    ("sofia-alvarez", "Sofia Alvarez"),
    ("tom-wright", "Tom Wright"),
];

const CATEGORY_SEEDS: &[(&str, &str)] = &[
    ("market-intel", "Market Intel"),
    ("competitor-watch", "Competitor Watch"),
    ("product-launch", "Product Launch"),
    ("engineering-blog", "Engineering Blog"),
    ("regulatory", "Regulatory"),
    ("customer-signal", "Customer Signal"),
];

const CUSTOM_SEEDS: &[(&str, &str)] = &[
    ("deep-work", "Deep Work"),
    ("prep-needed", "Prep Needed"),
    ("travel-week", "Travel Week"),
    ("follow-up", "Follow-up"),
    ("exec-vis", "Exec Visibility"),
    ("blocked", "Blocked"),
];

fn clear_all_data(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "DELETE FROM search_fts;
         DELETE FROM entity_tags;
         DELETE FROM deep_brief_docs;
         DELETE FROM event_deep_briefs;
         DELETE FROM event_updates;
         DELETE FROM event_conflicts;
         DELETE FROM event_attendees;
         DELETE FROM action_items;
         DELETE FROM questions;
         DELETE FROM email_items;
         DELETE FROM slack_messages;
         DELETE FROM slack_channels;
         DELETE FROM slack_dms;
         DELETE FROM topic_updates;
         DELETE FROM tracked_topics;
         DELETE FROM intel_items;
         DELETE FROM intel_categories;
         DELETE FROM calendar_events;
         DELETE FROM deep_briefs;
         DELETE FROM documents;
         DELETE FROM briefing_runs;
         DELETE FROM briefing_days;
         DELETE FROM tags;",
    )?;
    Ok(())
}

fn ensure_tag(
    conn: &Connection,
    namespace: &str,
    slug: &str,
    label: &str,
    color: Option<&str>,
    metadata_json: &str,
    pinned: bool,
    now: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO tags (namespace, slug, label, color, metadata_json, pinned, archived, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?7)
         ON CONFLICT(namespace, slug) DO UPDATE SET
            label = excluded.label,
            color = COALESCE(tags.color, excluded.color),
            metadata_json = excluded.metadata_json,
            updated_at = excluded.updated_at",
        params![
            namespace,
            slug,
            label,
            color,
            metadata_json,
            if pinned { 1 } else { 0 },
            now
        ],
    )?;
    let id: i64 = conn.query_row(
        "SELECT id FROM tags WHERE namespace = ?1 AND slug = ?2",
        params![namespace, slug],
        |r| r.get(0),
    )?;
    Ok(id)
}

fn attach_tag(conn: &Connection, entity_type: &str, entity_id: i64, tag_id: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO entity_tags (entity_type, entity_id, tag_id) VALUES (?1, ?2, ?3)",
        params![entity_type, entity_id, tag_id],
    )?;
    Ok(())
}

fn ensure_seed_tags(conn: &Connection, target_count: usize, now: &str) -> Result<Vec<(String, String, i64)>> {
    let mut created = Vec::new();

    for &(slug, label, color, stage, pinned) in DEAL_SEEDS {
        let meta = serde_json::json!({ "stage": stage }).to_string();
        let id = ensure_tag(conn, "deal", slug, label, Some(color), &meta, pinned, now)?;
        created.push(("deal".into(), slug.into(), id));
    }
    for &(slug, label, pinned) in TOPIC_SEEDS {
        let id = ensure_tag(conn, "topic", slug, label, None, "{}", pinned, now)?;
        created.push(("topic".into(), slug.into(), id));
    }
    for &(slug, label) in PERSON_SEEDS {
        let id = ensure_tag(conn, "person", slug, label, None, "{}", false, now)?;
        created.push(("person".into(), slug.into(), id));
    }
    for &(slug, label) in CATEGORY_SEEDS {
        let id = ensure_tag(conn, "category", slug, label, None, "{}", false, now)?;
        created.push(("category".into(), slug.into(), id));
    }
    for &(slug, label) in CUSTOM_SEEDS {
        let id = ensure_tag(conn, "custom", slug, label, None, "{}", false, now)?;
        created.push(("custom".into(), slug.into(), id));
    }

    // Generate deterministic extra tags across namespaces if target_count exceeds base (~42).
    let namespaces = ["deal", "topic", "person", "category", "custom"];
    let mut extra_idx = 1usize;
    while created.len() < target_count {
        let ns = namespaces[(extra_idx - 1) % namespaces.len()];
        let slug = format!("{ns}-extra-{extra_idx:02}");
        let label = match ns {
            "deal" => format!("Account {extra_idx:02}"),
            "topic" => format!("Initiative {extra_idx:02}"),
            "person" => format!("Contact {extra_idx:02}"),
            "category" => format!("Stream {extra_idx:02}"),
            _ => format!("Tag {extra_idx:02}"),
        };
        let color = if ns == "deal" { Some("#8aadf4") } else { None };
        let id = ensure_tag(conn, ns, &slug, &label, color, "{}", false, now)?;
        created.push((ns.into(), slug, id));
        extra_idx += 1;
    }

    Ok(created)
}

fn find_tag_id(tags: &[(String, String, i64)], ns: &str, slug: &str) -> Option<i64> {
    tags.iter()
        .find(|(n, s, _)| n == ns && s == slug)
        .map(|(_, _, id)| *id)
}

/// Seed a rich multi-day v2-native dataset (UTC timestamps everywhere).
pub fn seed_demo(
    conn: &Connection,
    managed_docs_dir: &Path,
    opts: &SeedDemoOpts,
) -> Result<SeedReport> {
    let now = now_utc();
    let days_count = opts.days.max(1);
    let anchor_str = match &opts.anchor_date {
        Some(d) => validate_date(d)?,
        None => today_utc_date(),
    };
    let anchor = NaiveDate::parse_from_str(&anchor_str, "%Y-%m-%d")
        .map_err(|_| CoreError::InvalidDate(anchor_str.clone()))?;

    if opts.reset {
        clear_all_data(conn)?;
    }

    let mut docs_written = 0usize;
    if opts.write_sample_docs {
        fs::create_dir_all(managed_docs_dir)?;
    }

    let tx = conn.unchecked_transaction()?;

    // Intel categories
    let categories = [
        ("ai-infra", "AI & Infrastructure", 1, "Model platforms, agent runtimes, inference shifts"),
        ("competitors", "Competitor Moves", 2, "Product launches, pricing shifts, field intel"),
        ("accounts", "Account Signals", 3, "Hiring spikes, funding rounds, leadership changes"),
    ];
    for (slug, label, order, desc) in categories {
        tx.execute(
            "INSERT INTO intel_categories (slug, label, sort_order, description)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(slug) DO UPDATE SET label = excluded.label, sort_order = excluded.sort_order, description = excluded.description",
            params![slug, label, order, desc],
        )?;
    }

    let tags = ensure_seed_tags(&tx, opts.tags, &now)?;

    // Managed & external documents
    let acme_prep_path = managed_docs_dir
        .join(format!("prep-{anchor_str}-acme-architecture.md"))
        .to_string_lossy()
        .to_string();
    let acme_brief_path = managed_docs_dir
        .join("deep-brief-acme-corp.md")
        .to_string_lossy()
        .to_string();
    let maya_brief_path = managed_docs_dir
        .join("deep-brief-maya-lin.md")
        .to_string_lossy()
        .to_string();
    let memory_path = managed_docs_dir
        .join("memory.md")
        .to_string_lossy()
        .to_string();

    if opts.write_sample_docs {
        let files = [
            (
                &acme_prep_path,
                "# Meeting Prep — Acme Corp Architecture Review\n\n## Objective\nAlign on hybrid deployment topology and sign off on data-residency requirements.\n\n## Key Talking Points\n- Multi-region ingestion latency targets (< 120ms p95)\n- SOC2 Type II & EU-only log retention boundary\n- Commercial milestone before Q4 procurement freeze\n",
            ),
            (
                &acme_brief_path,
                "# Deep Brief — Acme Corp\n\n- **Stage:** Technical Evaluation (~$420k ARR)\n- **Recent Signal:** Announced EU fintech expansion; VP Platform Elena Rostova owns the consolidation mandate.\n- **Risks:** Incumbent contract renews in 45 days; InfoSec asked for VPC peering proof.\n",
            ),
            (
                &maya_brief_path,
                "# Candidate Deep Brief — Maya Lin (Staff Distributed Systems)\n\n- **Background:** 9 yrs building low-latency telemetry pipelines; led Rust ingestion rewrite.\n- **Focus Areas:** Probe cross-team technical leadership, production incident ownership, and trade-offs on schema evolution.\n",
            ),
            (
                &memory_path,
                "# Yarvis Briefing Memory\n\n- Prefer UTC in backend storage; display in local or pinned timezone.\n- Always surface external attendees and company/candidate deep briefs directly in the Calendar Inspector.\n",
            ),
        ];
        for (p, content) in files {
            fs::write(p, content)?;
            docs_written += 1;
        }
    }

    let upsert_doc = |kind: &str, title: &str, path: &str, ownership: &str, summary: &str| -> Result<i64> {
        tx.execute(
            "INSERT INTO documents (kind, title, path, ownership, summary, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(path) DO UPDATE SET title = excluded.title, summary = excluded.summary, updated_at = excluded.updated_at",
            params![kind, title, path, ownership, summary, now],
        )?;
        let id: i64 = tx.query_row("SELECT id FROM documents WHERE path = ?1", params![path], |r| r.get(0))?;
        Ok(id)
    };

    let acme_prep_doc_id = upsert_doc(
        "prep",
        "Acme Corp — Architecture Review Prep",
        &acme_prep_path,
        "managed",
        "Alignment notes on EU data residency, VPC peering proof, and procurement timing.",
    )?;
    let acme_brief_doc_id = upsert_doc(
        "deep_brief",
        "Deep Brief: Acme Corp",
        &acme_brief_path,
        "managed",
        "Series D fintech expanding in EU; $420k ARR consolidation opportunity led by Elena Rostova.",
    )?;
    let maya_brief_doc_id = upsert_doc(
        "deep_brief",
        "Candidate Deep Brief: Maya Lin",
        &maya_brief_path,
        "external",
        "Staff Systems candidate with Rust ingestion background; probe leadership & schema trade-offs.",
    )?;
    let _memory_doc_id = upsert_doc(
        "memory",
        "Briefing Memory",
        &memory_path,
        "external",
        "Persistent preferences and context carried across briefing runs.",
    )?;

    // Deep briefs
    tx.execute(
        "INSERT INTO deep_briefs (subject_type, subject_name, summary, doc_id, external_url, updated_at)
         VALUES ('company', 'Acme Corp', ?1, ?2, 'https://example.com/briefs/acme-corp', ?3)
         ON CONFLICT(subject_type, subject_name) DO UPDATE SET summary = excluded.summary, doc_id = excluded.doc_id, updated_at = excluded.updated_at",
        params![
            "Series D fintech scaling EU operations; consolidating 3 monitoring stacks ($420k ARR). Key blocker: InfoSec VPC peering sign-off before Q4 freeze.",
            acme_brief_doc_id,
            now
        ],
    )?;
    let acme_db_id: i64 = tx.query_row(
        "SELECT id FROM deep_briefs WHERE subject_type = 'company' AND subject_name = 'Acme Corp'",
        [],
        |r| r.get(0),
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO deep_brief_docs (deep_brief_id, doc_id, sort_order) VALUES (?1, ?2, 0)",
        params![acme_db_id, acme_brief_doc_id],
    )?;

    tx.execute(
        "INSERT INTO deep_briefs (subject_type, subject_name, summary, doc_id, external_url, updated_at)
         VALUES ('candidate', 'Maya Lin', ?1, ?2, 'https://example.com/candidates/maya-lin', ?3)
         ON CONFLICT(subject_type, subject_name) DO UPDATE SET summary = excluded.summary, doc_id = excluded.doc_id, updated_at = excluded.updated_at",
        params![
            "Staff Distributed Systems candidate (9 yrs). Led Rust telemetry pipeline rewrite cutting p99 latency by 62%. Strong systems depth; verify cross-org leadership.",
            maya_brief_doc_id,
            now
        ],
    )?;
    let maya_db_id: i64 = tx.query_row(
        "SELECT id FROM deep_briefs WHERE subject_type = 'candidate' AND subject_name = 'Maya Lin'",
        [],
        |r| r.get(0),
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO deep_brief_docs (deep_brief_id, doc_id, sort_order) VALUES (?1, ?2, 0)",
        params![maya_db_id, maya_brief_doc_id],
    )?;

    let mut dates_seeded = Vec::new();
    let mut events_inserted = 0usize;
    let mut updates_inserted = 0usize;

    for offset in (0..days_count).rev() {
        let d = anchor - Duration::days(offset as i64);
        let date_str = d.format("%Y-%m-%d").to_string();
        let is_latest = offset == 0;
        dates_seeded.push(date_str.clone());

        let greeting = if is_latest {
            "Sharp morning — 2 high-stakes external sessions and one overlapping slot to resolve before noon."
        } else {
            "Steady execution day — customer architecture follow-ups and Q4 planning prep."
        };
        let focus = if is_latest {
            "Unblock Acme Corp VPC peering sign-off before 14:00 UTC and calibrate Maya Lin’s final-round interview notes."
        } else {
            "Close Globex security questionnaire and finalize Q4 observability capacity plan."
        };

        tx.execute(
            "INSERT INTO briefing_days (date, greeting, focus_text, calendar_summary, fun_fact, fun_joke, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(date) DO UPDATE SET
                greeting = excluded.greeting,
                focus_text = excluded.focus_text,
                calendar_summary = excluded.calendar_summary,
                updated_at = excluded.updated_at",
            params![
                date_str,
                greeting,
                focus,
                "5 events (2 external, 1 unresolved conflict) with a 90m focus window late morning.",
                "SQLite’s WAL mode lets readers and writers run concurrently without blocking each other.",
                "Why do distributed systems engineers love UTC? Because nobody wants to debug DST at 02:30 twice.",
                now
            ],
        )?;

        // Morning run
        let run_started = normalize_utc(&format!("{date_str}T06:45:00Z"))?;
        let run_done = normalize_utc(&format!("{date_str}T06:47:12Z"))?;
        tx.execute(
            "INSERT INTO briefing_runs (date, run_type, started_at, completed_at, status, summary)
             VALUES (?1, 'morning', ?2, ?3, 'completed', 'Morning briefing synthesized across Calendar, Email, Slack, and Intel.')",
            params![date_str, run_started, run_done],
        )?;
        let morning_run_id = tx.last_insert_rowid();

        // Events (canonical UTC timestamps!)
        let ev_specs = [
            (
                "ev-standup",
                "Core Platform Standup",
                format!("{date_str}T08:30:00Z"),
                format!("{date_str}T09:00:00Z"),
                "internal",
                "normal",
                None,
                None,
                Some("Sync blockers on Q4 release train and review incident follow-ups."),
            ),
            (
                "ev-acme",
                "Acme Corp — Architecture & Security Review",
                format!("{date_str}T10:00:00Z"),
                format!("{date_str}T11:00:00Z"),
                "customer",
                "high",
                Some(acme_prep_doc_id),
                Some(acme_db_id),
                Some("Sign off on EU residency & VPC peering proof to unlock procurement."),
            ),
            (
                "ev-conflict-sync",
                "Globex Pricing Escalation Sync",
                format!("{date_str}T10:30:00Z"),
                format!("{date_str}T11:15:00Z"),
                "customer",
                "high",
                None,
                None,
                Some("Overlaps with Acme Corp review — delegate or shift to 13:00 UTC."),
            ),
            (
                "ev-interview",
                "Final Panel: Maya Lin (Staff Distributed Systems)",
                format!("{date_str}T13:30:00Z"),
                format!("{date_str}T14:30:00Z"),
                "interview",
                "high",
                None,
                Some(maya_db_id),
                Some("Deep dive on systems architecture trade-offs and cross-org technical leadership."),
            ),
            (
                "ev-q4-roadmap",
                "Q4 Observability & AI Agents Roadmap",
                format!("{date_str}T15:30:00Z"),
                format!("{date_str}T16:15:00Z"),
                "internal",
                "normal",
                None,
                None,
                Some("Lock milestone priorities for Q4 planning review."),
            ),
        ];

        let mut acme_ev_id: Option<i64> = None;
        let mut conflict_ev_id: Option<i64> = None;

        for (ext_id, title, start_raw, end_raw, ev_type, urgency, prep_id, db_id, objective) in ev_specs {
            let start_at = normalize_utc(&start_raw)?;
            let end_at = normalize_utc(&end_raw)?;
            let tp = serde_json::json!([
                "Confirm success criteria in first 5 minutes",
                "Review open risks and explicit owners"
            ])
            .to_string();

            tx.execute(
                "INSERT INTO calendar_events (
                    date, external_id, title, start_at, end_at, event_type, urgency,
                    meeting_url, doc_url, calendar_url, objective, talking_points_json,
                    prior_recap, prep_doc_id, notes, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                 ON CONFLICT(date, external_id) DO UPDATE SET
                    title = excluded.title, start_at = excluded.start_at, end_at = excluded.end_at,
                    urgency = excluded.urgency, objective = excluded.objective, updated_at = excluded.updated_at",
                params![
                    date_str,
                    ext_id,
                    title,
                    start_at,
                    end_at,
                    ev_type,
                    urgency,
                    "https://zoom.us/j/5550101234",
                    "https://docs.example.com/notes",
                    "https://calendar.google.com/event?eid=demo",
                    objective,
                    tp,
                    if ext_id == "ev-acme" {
                        Some("Last session aligned on ingestion throughput; InfoSec requested VPC peering diagram.")
                    } else {
                        None
                    },
                    prep_id,
                    if ext_id == "ev-acme" {
                        Some("VP Platform joining live; bring latency benchmark deck.")
                    } else {
                        None
                    },
                    now
                ],
            )?;

            let ev_id: i64 = tx.query_row(
                "SELECT id FROM calendar_events WHERE date = ?1 AND external_id = ?2",
                params![date_str, ext_id],
                |r| r.get(0),
            )?;
            events_inserted += 1;

            if ext_id == "ev-acme" {
                acme_ev_id = Some(ev_id);
                // Attendees
                tx.execute("DELETE FROM event_attendees WHERE event_id = ?1", params![ev_id])?;
                let attendees = [
                    ("Elena Rostova", "elena@acmecorp.example", "accepted", 1, 0, "VP Platform", "Acme Corp"),
                    ("Jonas Berg", "jonas@acmecorp.example", "tentative", 1, 0, "Principal Security Eng", "Acme Corp"),
                    ("Marcus Chen", "marcus@company.example", "accepted", 0, 1, "Solutions Architect", "Internal"),
                    ("Priya Nair", "priya@company.example", "accepted", 0, 0, "Account Executive", "Internal"),
                ];
                for (name, email, rsvp, ext, org, role, comp) in attendees {
                    tx.execute(
                        "INSERT INTO event_attendees (event_id, name, email, rsvp_status, is_external, is_organizer, role, company)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![ev_id, name, email, rsvp, ext, org, role, comp],
                    )?;
                }
                if let Some(tid) = find_tag_id(&tags, "deal", "acme-corp") {
                    attach_tag(&tx, "calendar_event", ev_id, tid)?;
                }
                if let Some(tid) = find_tag_id(&tags, "topic", "security-review") {
                    attach_tag(&tx, "calendar_event", ev_id, tid)?;
                }
                if let Some(tid) = find_tag_id(&tags, "person", "elena-rostova") {
                    attach_tag(&tx, "calendar_event", ev_id, tid)?;
                }
                // Initial Slack update on latest day
                if is_latest {
                    let upd_ts = normalize_utc(&format!("{date_str}T08:12:00Z"))?;
                    tx.execute(
                        "INSERT INTO event_updates (event_id, run_id, source, title, summary, link_url, created_at)
                         VALUES (?1, ?2, 'slack', '#deal-acme-corp update', ?3, 'https://slack.com/archives/C01ACME/p1700001', ?4)",
                        params![
                            ev_id,
                            morning_run_id,
                            "Priya confirmed Acme InfoSec reviewed the VPC peering diagram overnight and only has 1 question on KMS key rotation.",
                            upd_ts
                        ],
                    )?;
                    updates_inserted += 1;
                }
            } else if ext_id == "ev-conflict-sync" {
                conflict_ev_id = Some(ev_id);
                if let Some(tid) = find_tag_id(&tags, "deal", "globex") {
                    attach_tag(&tx, "calendar_event", ev_id, tid)?;
                }
                if let Some(tid) = find_tag_id(&tags, "topic", "pricing") {
                    attach_tag(&tx, "calendar_event", ev_id, tid)?;
                }
            } else if ext_id == "ev-interview" {
                tx.execute("DELETE FROM event_attendees WHERE event_id = ?1", params![ev_id])?;
                tx.execute(
                    "INSERT INTO event_attendees (event_id, name, email, rsvp_status, is_external, is_organizer, role, company)
                     VALUES (?1, 'Maya Lin', 'maya.lin@candidate.example', 'accepted', 1, 0, 'Staff Candidate', 'External')",
                    params![ev_id],
                )?;
                tx.execute(
                    "INSERT INTO event_attendees (event_id, name, email, rsvp_status, is_external, is_organizer, role, company)
                     VALUES (?1, 'David Keller', 'david@company.example', 'accepted', 0, 1, 'Engineering Manager', 'Internal')",
                    params![ev_id],
                )?;
                if let Some(tid) = find_tag_id(&tags, "topic", "hiring") {
                    attach_tag(&tx, "calendar_event", ev_id, tid)?;
                }
                if let Some(tid) = find_tag_id(&tags, "person", "maya-lin") {
                    attach_tag(&tx, "calendar_event", ev_id, tid)?;
                }
            } else if ext_id == "ev-q4-roadmap" {
                if let Some(tid) = find_tag_id(&tags, "topic", "q4-planning") {
                    attach_tag(&tx, "calendar_event", ev_id, tid)?;
                }
                if let Some(tid) = find_tag_id(&tags, "topic", "ai-agents") {
                    attach_tag(&tx, "calendar_event", ev_id, tid)?;
                }
            }

            if let Some(brief_id) = db_id {
                tx.execute(
                    "INSERT OR IGNORE INTO event_deep_briefs (event_id, deep_brief_id) VALUES (?1, ?2)",
                    params![ev_id, brief_id],
                )?;
            }

            tx.execute(
                "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
                 VALUES ('calendar_event', ?1, ?2, ?3, ?4, '')",
                params![ev_id, date_str, title, objective.unwrap_or("")],
            )?;
        }

        // Conflict between Acme and Globex sync
        if let (Some(a_id), Some(b_id)) = (acme_ev_id, conflict_ev_id) {
            let c_time = normalize_utc(&format!("{date_str}T10:30:00Z"))?;
            tx.execute(
                "INSERT INTO event_conflicts (date, event_a_id, event_b_id, conflict_time, description, action_needed, resolved, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'Globex Pricing Escalation overlaps the second half of Acme Corp Architecture Review.', 'Ask Priya to move Globex sync to 13:00 UTC or delegate.', 0, ?5)",
                params![date_str, a_id, b_id, c_time, now],
            )?;
        }

        // Emails
        let email_rows = [
            (
                "em-acme-kms",
                "act_today",
                "Re: Acme Corp VPC Peering + KMS rotation question",
                "Jonas Berg <jonas@acmecorp.example>",
                "Asked whether customer-managed KMS keys support 90-day automated rotation without ingestion downtime.",
                Some("Confirm zero-downtime rotation before 10:00 UTC review"),
                "high",
                ("deal", "acme-corp"),
            ),
            (
                "em-globex-order",
                "act_today",
                "Globex multi-year discount guardrails",
                "Priya Nair <priya@company.example>",
                "Finance approved 12% ramp discount if 3-year commit is signed before Dec 15.",
                Some("Approve redline language in thread"),
                "normal",
                ("deal", "globex"),
            ),
            (
                "em-nordic-fyi",
                "fyi",
                "Nordic Bank discovery notes & next steps",
                "Sofia Alvarez <sofia@company.example>",
                "Summary of technical discovery; sandbox trial starts next Monday.",
                None,
                "low",
                ("deal", "nordic-bank"),
            ),
        ];
        for (ext_id, bucket, subj, sender, summary, action, urg, (tns, tslug)) in email_rows {
            let recv = normalize_utc(&format!("{date_str}T07:20:00Z"))?;
            tx.execute(
                "INSERT INTO email_items (date, external_id, bucket, subject, sender, summary, action_needed, urgency, link_url, received_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'https://mail.google.com/mail/u/0/#inbox', ?9, ?10)
                 ON CONFLICT(date, external_id) DO UPDATE SET summary = excluded.summary, updated_at = excluded.updated_at",
                params![date_str, ext_id, bucket, subj, sender, summary, action, urg, recv, now],
            )?;
            let em_id: i64 = tx.query_row(
                "SELECT id FROM email_items WHERE date = ?1 AND external_id = ?2",
                params![date_str, ext_id],
                |r| r.get(0),
            )?;
            if let Some(tid) = find_tag_id(&tags, tns, tslug) {
                attach_tag(&tx, "email_item", em_id, tid)?;
            }
            tx.execute(
                "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
                 VALUES ('email_item', ?1, ?2, ?3, ?4, '')",
                params![em_id, date_str, subj, summary],
            )?;
        }

        // Slack channels + messages + DMs
        let slack_specs = [
            (
                "#deal-acme-corp",
                "busy",
                "InfoSec cleared VPC peering diagram; 1 KMS rotation question remains before call.",
                6,
                ("deal", "acme-corp"),
            ),
            (
                "#q4-planning",
                "normal",
                "Draft headcount & agent tooling milestones shared for 15:30 UTC roadmap review.",
                4,
                ("topic", "q4-planning"),
            ),
            (
                "#hiring-staff-eng",
                "normal",
                "Maya Lin take-home review scored Strong Hire; panel focus areas assigned.",
                3,
                ("topic", "hiring"),
            ),
            (
                "#general-announcements",
                "quiet",
                "No notable announcements today.",
                0,
                ("topic", "q4-planning"),
            ),
        ];
        for (cname, level, summary, msg_count, (tns, tslug)) in slack_specs {
            tx.execute(
                "INSERT INTO slack_channels (date, channel_name, activity_level, summary, message_count, link_url, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'https://slack.com/archives/C01DEMO', ?6)
                 ON CONFLICT(date, channel_name) DO UPDATE SET summary = excluded.summary, message_count = excluded.message_count, updated_at = excluded.updated_at",
                params![date_str, cname, level, summary, msg_count, now],
            )?;
            let ch_id: i64 = tx.query_row(
                "SELECT id FROM slack_channels WHERE date = ?1 AND channel_name = ?2",
                params![date_str, cname],
                |r| r.get(0),
            )?;
            if let Some(tid) = find_tag_id(&tags, tns, tslug) {
                attach_tag(&tx, "slack_channel", ch_id, tid)?;
            }
            if msg_count > 0 {
                let posted = normalize_utc(&format!("{date_str}T07:55:00Z"))?;
                tx.execute(
                    "INSERT INTO slack_messages (channel_id, external_ts, author, summary, urgency, link_url, posted_at)
                     VALUES (?1, '1700001.000100', 'Priya Nair', ?2, 'high', 'https://slack.com/archives/C01DEMO/p1700001', ?3)
                     ON CONFLICT(channel_id, external_ts) DO UPDATE SET summary = excluded.summary",
                    params![ch_id, summary, posted],
                )?;
                let msg_id: i64 = tx.query_row(
                    "SELECT id FROM slack_messages WHERE channel_id = ?1 AND external_ts = '1700001.000100'",
                    params![ch_id],
                    |r| r.get(0),
                )?;
                if let Some(tid) = find_tag_id(&tags, tns, tslug) {
                    attach_tag(&tx, "slack_message", msg_id, tid)?;
                }
            }
        }

        let dm_posted = normalize_utc(&format!("{date_str}T08:05:00Z"))?;
        tx.execute(
            "INSERT INTO slack_dms (date, external_id, sender, summary, action_needed, urgency, link_url, posted_at)
             VALUES (?1, 'dm-david-panel', 'David Keller', 'Can you own the systems trade-off rubric for Maya Lin at 13:30 UTC?', 'Reply yes in Slack', 'normal', 'https://slack.com/archives/D01DEMO', ?2)
             ON CONFLICT(date, external_id) DO UPDATE SET summary = excluded.summary",
            params![date_str, dm_posted],
        )?;
        let dm_id: i64 = tx.query_row(
            "SELECT id FROM slack_dms WHERE date = ?1 AND external_id = 'dm-david-panel'",
            params![date_str],
            |r| r.get(0),
        )?;
        if let Some(tid) = find_tag_id(&tags, "topic", "hiring") {
            attach_tag(&tx, "slack_dm", dm_id, tid)?;
        }

        // Intel items
        let intel_specs = [
            (
                "int-sqlite-wal",
                "ai-infra",
                "Local-first agent state patterns converge on SQLite WAL + typed MCP tools",
                "Recent benchmarks highlight sub-millisecond reads and zero lock contention for desktop + agent sidecars.",
                "Engineering Digest",
                ("topic", "ai-agents"),
            ),
            (
                "int-acme-eu",
                "accounts",
                "Acme Corp announces Frankfurt engineering hub expansion",
                "Public press release confirms EU data residency is now a board-level Q4 deliverable.",
                "Fintech Wire",
                ("deal", "acme-corp"),
            ),
        ];
        for (ext_id, cat, title, summary, src, (tns, tslug)) in intel_specs {
            let pub_at = normalize_utc(&format!("{date_str}T06:00:00Z"))?;
            tx.execute(
                "INSERT INTO intel_items (date, external_id, category_slug, title, summary, source_name, link_url, published_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'https://example.com/intel', ?7, ?8)
                 ON CONFLICT(date, external_id) DO UPDATE SET summary = excluded.summary, updated_at = excluded.updated_at",
                params![date_str, ext_id, cat, title, summary, src, pub_at, now],
            )?;
            let intel_id: i64 = tx.query_row(
                "SELECT id FROM intel_items WHERE date = ?1 AND external_id = ?2",
                params![date_str, ext_id],
                |r| r.get(0),
            )?;
            if let Some(tid) = find_tag_id(&tags, tns, tslug) {
                attach_tag(&tx, "intel_item", intel_id, tid)?;
            }
        }
    }

    // Durable cross-day action items (respecting user-state preservation on conflict!)
    let first_day = dates_seeded.first().cloned().unwrap_or_else(|| anchor_str.clone());
    let latest_day = dates_seeded.last().cloned().unwrap_or_else(|| anchor_str.clone());
    let latest_acme_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM calendar_events WHERE date = ?1 AND external_id = 'ev-acme'",
            params![latest_day],
            |r| r.get(0),
        )
        .optional()?;

    let actions = [
        (
            "act-acme-kms",
            "Confirm zero-downtime KMS key rotation for Acme Corp InfoSec",
            "email",
            "high",
            Some(latest_day.as_str()),
            latest_acme_id,
            first_day.as_str(),
            ("deal", "acme-corp"),
        ),
        (
            "act-globex-move",
            "Resolve 10:30 UTC overlap between Acme Review and Globex Pricing Sync",
            "calendar",
            "high",
            Some(latest_day.as_str()),
            None,
            latest_day.as_str(),
            ("deal", "globex"),
        ),
        (
            "act-maya-rubric",
            "Review Maya Lin deep brief & prepare systems trade-off questions",
            "slack",
            "normal",
            Some(latest_day.as_str()),
            None,
            latest_day.as_str(),
            ("topic", "hiring"),
        ),
        (
            "act-q4-headcount",
            "Sign off on Q4 observability roadmap milestones",
            "briefing",
            "normal",
            None,
            None,
            first_day.as_str(),
            ("topic", "q4-planning"),
        ),
    ];

    for (ext_key, title, source, urg, due, ev_id, seen, (tns, tslug)) in actions {
        tx.execute(
            "INSERT INTO action_items (external_key, title, source, urgency, status, due_date, event_id, first_seen_date, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'open', ?5, ?6, ?7, ?8)
             ON CONFLICT(external_key) DO UPDATE SET
                title = excluded.title,
                urgency = excluded.urgency,
                due_date = excluded.due_date,
                event_id = COALESCE(excluded.event_id, action_items.event_id),
                updated_at = excluded.updated_at",
            params![ext_key, title, source, urg, due, ev_id, seen, now],
        )?;
        let act_id: i64 = tx.query_row(
            "SELECT id FROM action_items WHERE external_key = ?1",
            params![ext_key],
            |r| r.get(0),
        )?;
        if let Some(tid) = find_tag_id(&tags, tns, tslug) {
            attach_tag(&tx, "action_item", act_id, tid)?;
        }
    }

    // Durable questions (preserving user answers on conflict)
    let q_specs = [
        (
            "q-globex-delegate",
            "Should Marcus represent you in the Globex pricing sync if Acme runs long?",
            "Both calls overlap from 10:30–11:00 UTC today.",
            "pending",
            None,
            latest_day.as_str(),
            ("deal", "globex"),
        ),
        (
            "q-eu-residency-tier",
            "Are we offering EU-only log residency in standard Enterprise or as an add-on?",
            "Acme Corp InfoSec will likely ask during today's architecture review.",
            "answered",
            Some("Included in Enterprise tier; dedicated KMS add-on is priced separately."),
            first_day.as_str(),
            ("deal", "acme-corp"),
        ),
    ];
    for (ext_key, title, ctx, status, ans, asked, (tns, tslug)) in q_specs {
        let answered_at = if ans.is_some() { Some(now.as_str()) } else { None };
        tx.execute(
            "INSERT INTO questions (external_key, title, context, status, answer, asked_date, answered_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(external_key) DO UPDATE SET
                context = excluded.context,
                updated_at = excluded.updated_at",
            params![ext_key, title, ctx, status, ans, asked, answered_at, now],
        )?;
        let q_id: i64 = tx.query_row(
            "SELECT id FROM questions WHERE external_key = ?1",
            params![ext_key],
            |r| r.get(0),
        )?;
        if let Some(tid) = find_tag_id(&tags, tns, tslug) {
            attach_tag(&tx, "question", q_id, tid)?;
        }
    }

    rebuild_search_index(&tx)?;
    tx.commit()?;

    // Seed 3 realistic Tracked Topics with multi-day updates and living `.md` briefs
    let acme_tag_id = find_tag_id(&tags, "deal", "acme-corp");
    let compliance_tag_id = find_tag_id(&tags, "topic", "compliance");
    let ai_tag_id = find_tag_id(&tags, "topic", "ai-agents");

    let topic_specs = [
        (
            "eu-ai-act",
            "EU AI Act Compliance",
            "Enforcement guidance, GPAI documentation rules, and enterprise customer compliance asks.",
            compliance_tag_id,
            "Track EU AI Office guidance, Annex IV templates, and any customer procurement questions referencing EU AI Act.",
            "daily",
            "managed",
            None,
        ),
        (
            "acme-competitive-landscape",
            "Acme Corp Competitive Landscape",
            "Incumbent moves, EU data-residency positioning, and InfoSec blockers around Acme Corp.",
            acme_tag_id,
            "Surface Slack chatter, customer emails, and press releases affecting our Acme Corp evaluation.",
            "every_run",
            "managed",
            None,
        ),
        (
            "local-first-agent-architecture",
            "Local-First Agent & MCP Patterns",
            "SQLite WAL, typed MCP servers, and desktop-plus-agent sidecar best practices.",
            ai_tag_id,
            "Highlight notable engineering blogs, benchmarks, and MCP spec updates relevant to Yarvis.",
            "weekly",
            "managed",
            None,
        ),
    ];

    for (slug, title, desc, tag_id, prompt, cadence, ownership, override_p) in topic_specs {
        let _ = upsert_tracked_topic(
            conn,
            managed_docs_dir,
            &UpsertTrackedTopicInput {
                slug: Some(slug.into()),
                title: title.into(),
                kind: Some("topic".into()),
                description: Some(desc.into()),
                tag_id,
                tracking_prompt: Some(prompt.into()),
                sources_json: Some(
                    r#"{"slack":true,"email":true,"calendar":true,"web":true,"notes":""}"#.into(),
                ),
                cadence: Some(cadence.into()),
                active: Some(true),
                generate_brief: Some(true),
                doc_ownership: Some(ownership.into()),
                doc_path_override: override_p,
                ..Default::default()
            },
        )?;
    }

    // Seed chronological updates (prior day + latest day) + living `.md` files
    let prev_day = dates_seeded
        .first()
        .cloned()
        .unwrap_or_else(|| anchor_str.clone());

    let eu_md = "# EU AI Act Compliance — Living Brief\n\n## Current State\nThe EU AI Office published finalized Annex IV technical documentation templates for general-purpose AI models.\n\n## Enterprise Impact\n- Procurement teams are adding Annex IV checklists to Q4 vendor questionnaires.\n- Acme Corp InfoSec asked whether our audit trail export aligns with Article 12 logging.\n\n## Recent Changelog\n- **Latest:** Final GPAI template published; Acme Corp question logged.\n";
    let acme_md = "# Acme Corp Competitive Landscape — Living Brief\n\n## Positioning\nAcme is consolidating three monitoring stacks ($420k ARR) ahead of their Frankfurt hub launch.\n\n## Key Battleground\n- Incumbent lacks native EU-only log residency without a separate regional cluster.\n- Remaining blocker is InfoSec sign-off on automated 90-day customer-managed KMS rotation.\n";
    let local_md = "# Local-First Agent & MCP Patterns — Living Brief\n\n## Architecture Takeaways\n- SQLite WAL + typed MCP domain tools eliminate JSON overwrite races across desktop UI and agent sidecars.\n- Embedded `yarvis://docs/*` MCP resources keep external agent prompts thin and maintainable.\n";

    if prev_day != latest_day {
        upsert_topic_update(
            conn,
            managed_docs_dir,
            &UpsertTopicUpdateInput {
                topic_slug: "eu-ai-act".into(),
                date: Some(prev_day.clone()),
                headline: "Draft Annex IV checklist circulated to working group".into(),
                delta_note: Some("Early draft signaled tighter audit-log retention wording".into()),
                bullets: Some(vec![
                    "Draft highlights 6-month immutable audit logs".into(),
                    "Final template expected within days".into(),
                ]),
                signal_level: Some("quiet".into()),
                sources: Some(vec![TopicSourceLink {
                    label: "Policy Brief".into(),
                    url: "https://example.com/eu-ai-draft".into(),
                }]),
                long_markdown: None,
                run_id: None,
                created_at: Some(normalize_utc(&format!("{prev_day}T07:00:00Z"))?),
            },
        )?;
    }

    upsert_topic_update(
        conn,
        managed_docs_dir,
        &UpsertTopicUpdateInput {
            topic_slug: "eu-ai-act".into(),
            date: Some(latest_day.clone()),
            headline: "EU AI Office publishes final Annex IV technical docs template".into(),
            delta_note: Some("Final GPAI documentation template is now live — directly relevant to Q4 security reviews".into()),
            bullets: Some(vec![
                "Annex IV technical documentation template finalized for GPAI deployments".into(),
                "Acme Corp InfoSec referenced Article 12 audit trail export in pre-call email".into(),
                "No breaking changes to EU-only log residency boundary".into(),
            ]),
            signal_level: Some("notable".into()),
            sources: Some(vec![
                TopicSourceLink {
                    label: "EU AI Office Release".into(),
                    url: "https://example.com/eu-ai-annex-iv".into(),
                },
                TopicSourceLink {
                    label: "Acme Email Thread".into(),
                    url: "https://mail.google.com/mail/u/0/#inbox".into(),
                },
            ]),
            long_markdown: if opts.write_sample_docs {
                Some(eu_md.to_string())
            } else {
                None
            },
            run_id: None,
            created_at: Some(normalize_utc(&format!("{latest_day}T06:48:00Z"))?),
        },
    )?;

    upsert_topic_update(
        conn,
        managed_docs_dir,
        &UpsertTopicUpdateInput {
            topic_slug: "acme-competitive-landscape".into(),
            date: Some(latest_day.clone()),
            headline: "Acme Frankfurt hub press release accelerates EU residency timeline".into(),
            delta_note: Some("Board-level Q4 deadline raises urgency on today's 10:00 UTC KMS sign-off".into()),
            bullets: Some(vec![
                "Public announcement confirms Frankfurt engineering hub launch this quarter".into(),
                "Incumbent cannot meet EU-only log residency without costly cluster migration".into(),
                "Action needed: confirm zero-downtime 90-day KMS rotation before call".into(),
            ]),
            signal_level: Some("action_needed".into()),
            sources: Some(vec![TopicSourceLink {
                label: "Fintech Wire".into(),
                url: "https://example.com/acme-frankfurt".into(),
            }]),
            long_markdown: if opts.write_sample_docs {
                Some(acme_md.to_string())
            } else {
                None
            },
            run_id: None,
            created_at: Some(normalize_utc(&format!("{latest_day}T06:50:00Z"))?),
        },
    )?;

    upsert_topic_update(
        conn,
        managed_docs_dir,
        &UpsertTopicUpdateInput {
            topic_slug: "local-first-agent-architecture".into(),
            date: Some(latest_day.clone()),
            headline: "Steady week — SQLite WAL + typed MCP tools gaining adoption".into(),
            delta_note: Some("Two new desktop benchmark posts reinforce WAL sidecar architecture".into()),
            bullets: Some(vec![
                "Sub-millisecond FTS5 lookups confirmed across 50k+ local briefing rows".into(),
                "Self-documenting MCP resources cut agent prompt size by ~40%".into(),
            ]),
            signal_level: Some("quiet".into()),
            sources: Some(vec![TopicSourceLink {
                label: "Engineering Digest".into(),
                url: "https://example.com/local-first-mcp".into(),
            }]),
            long_markdown: if opts.write_sample_docs {
                Some(local_md.to_string())
            } else {
                None
            },
            run_id: None,
            created_at: Some(normalize_utc(&format!("{latest_day}T06:52:00Z"))?),
        },
    )?;

    if opts.write_sample_docs {
        docs_written += 3;
    }

    Ok(SeedReport {
        scenario: "demo".to_string(),
        dates_seeded,
        tags_ensured: tags.len(),
        events_inserted,
        updates_inserted,
        docs_written,
    })
}

/// Simulate an incremental midday update run (tests live WAL watcher push + event_updates).
pub fn seed_midday_update(conn: &Connection, date: Option<&str>) -> Result<SeedReport> {
    let now = now_utc();
    let target_date: String = match date {
        Some(d) => validate_date(d)?,
        None => conn
            .query_row("SELECT MAX(date) FROM briefing_days", [], |r| r.get(0))
            .optional()?
            .flatten()
            .ok_or_else(|| {
                CoreError::Message(
                    "Database has no briefing days yet. Run `yarvis db seed --preset demo` first."
                        .into(),
                )
            })?,
    };

    let tx = conn.unchecked_transaction()?;

    tx.execute(
        "INSERT INTO briefing_runs (date, run_type, started_at, completed_at, status, summary)
         VALUES (?1, 'update', ?2, ?2, 'completed', 'Midday update: attached fresh Slack summary to upcoming meeting and logged urgent follow-up.')",
        params![target_date, now],
    )?;
    let run_id = tx.last_insert_rowid();

    // Attach a new Slack update to the Acme event (or first event of the day)
    let event_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM calendar_events WHERE date = ?1
             ORDER BY CASE WHEN external_id = 'ev-acme' THEN 0 ELSE 1 END, start_at ASC LIMIT 1",
            params![target_date],
            |r| r.get(0),
        )
        .optional()?;

    let mut updates_inserted = 0usize;
    if let Some(ev_id) = event_id {
        let count_existing: i64 = tx.query_row(
            "SELECT COUNT(*) FROM event_updates WHERE event_id = ?1",
            params![ev_id],
            |r| r.get(0),
        )?;
        let n = count_existing + 1;
        tx.execute(
            "INSERT INTO event_updates (event_id, run_id, source, title, summary, link_url, created_at)
             VALUES (?1, ?2, 'slack', ?3, ?4, 'https://slack.com/archives/C01ACME/p1700999', ?5)",
            params![
                ev_id,
                run_id,
                format!("#deal-acme-corp live update #{n}"),
                format!("Midday Slack summary #{n}: Elena shared updated EU latency targets (< 95ms p95) and confirmed Legal is ready to review redlines right after the call."),
                now
            ],
        )?;
        updates_inserted += 1;
    }

    // Add a fresh urgent email & action item
    let email_ext = format!("em-midday-{}", run_id);
    tx.execute(
        "INSERT INTO email_items (date, external_id, bucket, subject, sender, summary, action_needed, urgency, link_url, received_at, updated_at)
         VALUES (?1, ?2, 'act_today', ?3, 'Elena Rostova <elena@acmecorp.example>', ?4, 'Review attached benchmark slide before call', 'high', 'https://mail.google.com/mail/u/0/#inbox', ?5, ?5)",
        params![
            target_date,
            email_ext,
            format!("Updated EU latency benchmark slide (update #{run_id})"),
            "Shared revised EU cluster load profile ahead of the architecture review.",
            now
        ],
    )?;

    let act_ext = format!("act-midday-{}", run_id);
    tx.execute(
        "INSERT INTO action_items (external_key, title, source, urgency, status, due_date, event_id, first_seen_date, updated_at)
         VALUES (?1, ?2, 'slack', 'high', 'open', ?3, ?4, ?3, ?5)",
        params![
            act_ext,
            format!("Check Elena’s updated EU latency target (< 95ms) from midday update #{run_id}"),
            target_date,
            event_id,
            now
        ],
    )?;

    tx.execute(
        "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
        params![now, target_date],
    )?;

    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(SeedReport {
        scenario: "midday-update".to_string(),
        dates_seeded: vec![target_date],
        tags_ensured: 0,
        events_inserted: 0,
        updates_inserted,
        docs_written: 0,
    })
}

/// Seed a high-scale tag stress dataset (e.g. 80+ tags across all 5 namespaces).
pub fn seed_tag_stress(conn: &Connection, tag_count: usize) -> Result<SeedReport> {
    let now = now_utc();
    let tx = conn.unchecked_transaction()?;
    let tags = ensure_seed_tags(&tx, tag_count.max(50), &now)?;

    // Attach tags across existing latest-day events, emails, slack channels, and intel so per-day counts are rich across tabs
    let latest_date: Option<String> = tx
        .query_row("SELECT MAX(date) FROM briefing_days", [], |r| r.get(0))
        .optional()?
        .flatten();

    if let Some(ref d) = latest_date {
        let mut stmt = tx.prepare("SELECT id FROM calendar_events WHERE date = ?1 ORDER BY id ASC")?;
        let ev_ids: Vec<i64> = stmt
            .query_map(params![d], |r| r.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut em_stmt = tx.prepare("SELECT id FROM email_items WHERE date = ?1 ORDER BY id ASC")?;
        let em_ids: Vec<i64> = em_stmt
            .query_map(params![d], |r| r.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut sc_stmt = tx.prepare("SELECT id FROM slack_channels WHERE date = ?1 ORDER BY id ASC")?;
        let sc_ids: Vec<i64> = sc_stmt
            .query_map(params![d], |r| r.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut in_stmt = tx.prepare("SELECT id FROM intel_items WHERE date = ?1 ORDER BY id ASC")?;
        let in_ids: Vec<i64> = in_stmt
            .query_map(params![d], |r| r.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        for (idx, (_, _, tag_id)) in tags.iter().enumerate() {
            if !ev_ids.is_empty() {
                attach_tag(&tx, "calendar_event", ev_ids[idx % ev_ids.len()], *tag_id)?;
            }
            if !em_ids.is_empty() && idx % 2 == 0 {
                attach_tag(&tx, "email_item", em_ids[idx % em_ids.len()], *tag_id)?;
            }
            if !sc_ids.is_empty() && idx % 3 == 0 {
                attach_tag(&tx, "slack_channel", sc_ids[idx % sc_ids.len()], *tag_id)?;
            }
            if !in_ids.is_empty() && idx % 4 == 0 {
                attach_tag(&tx, "intel_item", in_ids[idx % in_ids.len()], *tag_id)?;
            }
        }
    }

    tx.commit()?;

    Ok(SeedReport {
        scenario: "tag-stress".to_string(),
        dates_seeded: latest_date.into_iter().collect(),
        tags_ensured: tags.len(),
        events_inserted: 0,
        updates_inserted: 0,
        docs_written: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};
    use crate::queries::get_day_overview;
    use tempfile::tempdir;

    #[test]
    fn seed_demo_and_midday_update_end_to_end() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs = tempdir().unwrap();

        let rep = seed_demo(
            &conn,
            docs.path(),
            &SeedDemoOpts {
                days: 5,
                tags: 45,
                write_sample_docs: true,
                reset: true,
                anchor_date: Some("2026-12-01".to_string()),
            },
        )
        .unwrap();
        assert_eq!(rep.dates_seeded.len(), 5);
        assert!(rep.tags_ensured >= 45);
        assert_eq!(rep.docs_written, 7);

        let before = get_day_overview(&conn, Some("2026-12-01"), &[]).unwrap().unwrap();
        assert_eq!(before.day.date, "2026-12-01");
        assert_eq!(before.runs.len(), 1);
        assert_eq!(before.counts.calendar, 5);
        assert_eq!(before.counts.conflicts, 1);
        assert!(before.counts.total_tags >= 45);
        assert!(before.calendar_events.iter().all(|e| e.start_at.ends_with('Z')));

        // Simulate midday update
        let upd = seed_midday_update(&conn, Some("2026-12-01")).unwrap();
        assert_eq!(upd.updates_inserted, 1);

        let after = get_day_overview(&conn, Some("2026-12-01"), &[]).unwrap().unwrap();
        assert_eq!(after.runs.len(), 2);
        assert_eq!(after.runs[0].run_type, "update");
        assert_eq!(after.counts.email, before.counts.email + 1);
        assert_eq!(after.counts.open_actions, before.counts.open_actions + 1);
    }

    #[test]
    fn seed_demo_preserves_user_done_and_answered_state() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs = tempdir().unwrap();

        let opts = SeedDemoOpts {
            days: 2,
            tags: 40,
            write_sample_docs: false,
            reset: false,
            anchor_date: Some("2026-12-01".to_string()),
        };
        seed_demo(&conn, docs.path(), &opts).unwrap();

        // Simulate user marking an action done and answering a question
        conn.execute(
            "UPDATE action_items SET status = 'done', completed_at = '2026-12-01T09:00:00Z' WHERE external_key = 'act-acme-kms'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE questions SET status = 'answered', answer = 'Yes, Marcus can cover.' WHERE external_key = 'q-globex-delegate'",
            [],
        )
        .unwrap();

        // Re-seed without reset (simulating a rerun upsert)
        seed_demo(&conn, docs.path(), &opts).unwrap();

        let status: String = conn
            .query_row(
                "SELECT status FROM action_items WHERE external_key = 'act-acme-kms'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "done");

        let answer: Option<String> = conn
            .query_row(
                "SELECT answer FROM questions WHERE external_key = 'q-globex-delegate'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(answer.as_deref(), Some("Yes, Marcus can cover."));
    }
}
