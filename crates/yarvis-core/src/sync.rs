use crate::bootstrap::{filter_candidates, get_run_bootstrap, CandidateItemInput};
use crate::calendar::{
    detect_and_upsert_conflicts, upsert_calendar_event, UpsertAttendeeInput,
    UpsertCalendarEventInput,
};
use crate::config::get_harness_config;
use crate::docs::{match_briefs_for_events, EventBriefMatchReport};
use crate::time::{normalize_utc, today_utc_date, validate_date};
use crate::{CoreError, Result};
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactSyncedEvent {
    pub id: i64,
    pub date: String,
    pub external_id: String,
    pub title: String,
    pub start_at: String,
    pub end_at: String,
    pub event_type: String,
    pub urgency: String,
    pub attendee_count: usize,
    pub external_attendees: Vec<String>,
    pub meeting_url: Option<String>,
    pub description_snippet: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarSyncReport {
    pub today: String,
    pub tomorrow: String,
    pub active_timezone: String,
    pub events_fetched: usize,
    pub events_skipped: usize,
    pub events_synced: usize,
    pub today_count: usize,
    pub tomorrow_count: usize,
    pub conflicts_detected: usize,
    pub brief_matches: EventBriefMatchReport,
    pub events: Vec<CompactSyncedEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanGmailThread {
    pub thread_id: String,
    pub latest_message_id: String,
    pub reason: String, // "new" | "new_reply" | "unknown_timestamp"
    pub prev_at: Option<String>,
    pub subject: String,
    pub sender: String,
    pub received_at: String,
    pub message_count: usize,
    pub link_url: String,
    pub body_excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GmailDeltaReport {
    pub since: String,
    pub total_messages_listed: usize,
    pub unique_threads_checked: usize,
    pub skipped_noise: usize,
    pub skipped_unchanged: usize,
    pub kept_count: usize,
    pub truncated_threads: usize,
    pub threads: Vec<CleanGmailThread>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeltaGateReport {
    pub date: String,
    pub run_type: String,
    pub calendar_events_synced: usize,
    pub calendar_conflicts: usize,
    pub new_or_replied_emails: usize,
    pub due_topics: usize,
    pub needs_llm: bool,
    pub summary: String,
}

pub fn find_gws_binary() -> Result<PathBuf> {
    for candidate in ["/opt/homebrew/bin/gws", "/usr/local/bin/gws"] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Ok(p);
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            let p = Path::new(dir).join("gws");
            if p.is_file() {
                return Ok(p);
            }
        }
    }
    Err(CoreError::Message(
        "gws CLI not found (install via Homebrew or ensure /opt/homebrew/bin/gws is present)".into(),
    ))
}

fn run_gws_json(args: &[&str]) -> Result<Value> {
    let bin = find_gws_binary()?;
    let output = Command::new(&bin)
        .args(args)
        .output()
        .map_err(|e| CoreError::Message(format!("Failed to execute {}: {e}", bin.display())))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    // gws sometimes prints "Using keyring backend: keyring" before JSON on stdout or stderr
    let json_slice = stdout
        .find('{')
        .map(|idx| &stdout[idx..])
        .unwrap_or(stdout.as_ref());

    if !output.status.success() {
        let detail = if !json_slice.trim().is_empty() {
            json_slice.trim()
        } else {
            stderr.trim()
        };
        return Err(CoreError::Message(format!(
            "gws {} failed: {}",
            args.join(" "),
            detail.chars().take(400).collect::<String>()
        )));
    }

    let val: Value = serde_json::from_str(json_slice).map_err(|e| {
        CoreError::Message(format!(
            "Failed to parse gws JSON output ({e}): {}",
            json_slice.chars().take(240).collect::<String>()
        ))
    })?;

    if let Some(err_obj) = val.get("error") {
        return Err(CoreError::Message(format!("gws API error: {err_obj}")));
    }

    Ok(val)
}

fn extract_meeting_url(ev: &Value) -> Option<String> {
    if let Some(hl) = ev.get("hangoutLink").and_then(Value::as_str) {
        if !hl.trim().is_empty() {
            return Some(hl.trim().to_string());
        }
    }
    if let Some(entries) = ev
        .get("conferenceData")
        .and_then(|c| c.get("entryPoints"))
        .and_then(Value::as_array)
    {
        for ep in entries {
            if ep.get("entryPointType").and_then(Value::as_str) == Some("video") {
                if let Some(uri) = ep.get("uri").and_then(Value::as_str) {
                    if !uri.trim().is_empty() {
                        return Some(uri.trim().to_string());
                    }
                }
            }
        }
    }
    if let Some(loc) = ev.get("location").and_then(Value::as_str) {
        for tok in loc.split_whitespace() {
            if tok.starts_with("https://")
                && (tok.contains("zoom.us")
                    || tok.contains("meet.google.com")
                    || tok.contains("teams.microsoft.com"))
            {
                return Some(tok.trim_end_matches([',', '.', ')']).to_string());
            }
        }
    }
    None
}

fn map_rsvp_status(raw: Option<&str>) -> String {
    match raw.unwrap_or("needsAction") {
        "accepted" => "accepted",
        "tentative" => "tentative",
        "declined" => "declined",
        _ => "needs_action",
    }
    .to_string()
}

fn is_travel_event(title: &str) -> bool {
    let l = title.to_lowercase();
    l.contains("flight ") || l.contains("stay at ") || l.contains("hotel ") || l.contains("navan")
}

/// Strip HTML and Zoom / Google Meet dial-in boilerplate from a Google Calendar invite description.
pub fn clean_invite_description(raw: &str, max_chars: usize) -> Option<String> {
    let plain = strip_html_tags(raw);
    let mut kept = Vec::new();
    for line in plain.lines() {
        let t = line.trim();
        let l = t.to_lowercase();
        if l.starts_with("────────")
            || l.starts_with("--------")
            || l.starts_with("-::~:~::~")
            || l.contains("join zoom meeting")
            || l.contains("dial by your location")
            || l.contains("one tap mobile")
            || l.starts_with("meeting id:")
            || l.starts_with("passcode:")
            || l.starts_with("find your local number:")
            || l.starts_with("join with google meet")
            || l.starts_with("please do not edit this section")
        {
            break;
        }
        if t.is_empty() {
            if kept.last().map(|x: &String| !x.is_empty()).unwrap_or(false) {
                kept.push(String::new());
            }
        } else {
            kept.push(t.to_string());
        }
    }
    let joined = kept.join("\n").trim().to_string();
    if joined.is_empty() {
        return None;
    }
    if joined.chars().count() > max_chars {
        let mut s: String = joined.chars().take(max_chars).collect();
        s.push_str("...");
        Some(s)
    } else {
        Some(joined)
    }
}

/// Convert a Google Calendar event JSON object into `UpsertCalendarEventInput` (or `None` if skipped).
pub fn parse_google_calendar_event(
    ev: &Value,
    allowed_dates: &[String],
    internal_domain: &str,
    personal_keywords: &[String],
    high_priority_emails: &[String],
) -> Option<UpsertCalendarEventInput> {
    if ev.get("status").and_then(Value::as_str) == Some("cancelled") {
        return None;
    }
    let g_type = ev.get("eventType").and_then(Value::as_str).unwrap_or("default");
    if matches!(g_type, "workingLocation" | "outOfOffice" | "focusTime") {
        return None;
    }

    let external_id = ev.get("id").and_then(Value::as_str)?.trim().to_string();
    if external_id.is_empty() {
        return None;
    }
    let title = ev
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("(No title)")
        .trim()
        .to_string();
    let title_lower = title.to_lowercase();
    if personal_keywords
        .iter()
        .any(|kw| !kw.trim().is_empty() && title_lower.contains(&kw.trim().to_lowercase()))
    {
        return None;
    }

    let start_obj = ev.get("start")?;
    let end_obj = ev.get("end")?;

    let (date, start_at, end_at, is_all_day) =
        if let Some(dt_str) = start_obj.get("dateTime").and_then(Value::as_str) {
            let end_str = end_obj.get("dateTime").and_then(Value::as_str)?;
            // Logical date directly from the event's local dateTime prefix (Google returns events in calendar TZ!)
            let logical_date = dt_str.get(0..10)?.to_string();
            (logical_date, dt_str.to_string(), end_str.to_string(), false)
        } else if let Some(d_str) = start_obj.get("date").and_then(Value::as_str) {
            let logical_date = d_str.get(0..10)?.to_string();
            (
                logical_date.clone(),
                format!("{logical_date}T00:00:00Z"),
                format!("{logical_date}T23:59:59Z"),
                true,
            )
        } else {
            return None;
        };

    if !allowed_dates.contains(&date) {
        return None;
    }

    let mut attendees = Vec::new();
    let mut external_count = 0usize;
    let mut has_high_prio = false;

    if let Some(arr) = ev.get("attendees").and_then(Value::as_array) {
        for a in arr {
            if a.get("resource").and_then(Value::as_bool).unwrap_or(false) {
                continue;
            }
            let email = a
                .get("email")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_lowercase();
            if email.ends_with("resource.calendar.google.com") {
                continue;
            }
            let display = a
                .get("displayName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    email
                        .split('@')
                        .next()
                        .unwrap_or("Unknown")
                        .replace('.', " ")
                });
            let is_external = !email.is_empty() && !email.ends_with(&format!("@{internal_domain}"));
            if is_external {
                external_count += 1;
            }
            if high_priority_emails
                .iter()
                .any(|hp| !hp.is_empty() && (email == hp.to_lowercase() || display.to_lowercase().contains(&hp.to_lowercase())))
            {
                has_high_prio = true;
            }
            attendees.push(UpsertAttendeeInput {
                name: display,
                email: if email.is_empty() { None } else { Some(email) },
                rsvp_status: Some(map_rsvp_status(a.get("responseStatus").and_then(Value::as_str))),
                is_external: Some(is_external),
                is_organizer: Some(a.get("organizer").and_then(Value::as_bool).unwrap_or(false)),
                role: None,
                company: None,
                notes: None,
            });
        }
    }

    let event_type = if is_all_day {
        "all_day"
    } else if title_lower.contains("interview") || title_lower.contains("candidate") {
        "interview"
    } else if is_travel_event(&title) {
        "travel"
    } else if external_count > 0 {
        "external"
    } else if attendees.len() == 2 && (title_lower.contains("1:1") || title_lower.contains("1-1") || title_lower.contains('/')) {
        "1on1"
    } else {
        "meeting"
    };

    let urgency = if has_high_prio || title_lower.contains("diligence") || title_lower.contains("go/no-go") {
        "high"
    } else {
        "normal"
    };

    let doc_url = ev
        .get("attachments")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|a| a.get("fileUrl").and_then(Value::as_str))
        .map(str::to_string);

    let invite_notes = ev
        .get("description")
        .and_then(Value::as_str)
        .and_then(|d| clean_invite_description(d, 1200));

    Some(UpsertCalendarEventInput {
        date,
        external_id,
        series_id: ev
            .get("recurringEventId")
            .and_then(Value::as_str)
            .map(str::to_string),
        title,
        start_at,
        end_at,
        event_type: Some(event_type.into()),
        urgency: Some(urgency.into()),
        location: ev
            .get("location")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        meeting_url: extract_meeting_url(ev),
        doc_url,
        calendar_url: ev
            .get("htmlLink")
            .and_then(Value::as_str)
            .map(str::to_string),
        objective: None,
        talking_points: None,
        prior_recap: None,
        prep_doc_id: None,
        notes: invite_notes,
        attendees: Some(attendees),
        tags: None,
        deep_brief_ids: None,
    })
}

/// Deterministically sync Google Calendar (today + tomorrow) directly into SQLite via local `gws` CLI,
/// cluster conflicts, and auto-match local deep briefs & recurring prep docs at $0.00 LLM cost.
pub fn sync_calendar_gws(
    conn: &Connection,
    managed_docs_dir: &Path,
    date_override: Option<&str>,
    tz_override: Option<&str>,
) -> Result<CalendarSyncReport> {
    let cfg = get_harness_config(conn, managed_docs_dir, true)?;
    let today = match date_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => validate_date(d)?,
        None => today_utc_date(),
    };
    let today_naive = NaiveDate::parse_from_str(&today, "%Y-%m-%d")
        .unwrap_or_else(|_| Utc::now().date_naive());
    let tomorrow = (today_naive + Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    let active_timezone = tz_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if cfg.user_profile.timezone.trim().is_empty() {
                "UTC".to_string()
            } else {
                cfg.user_profile.timezone.clone()
            }
        });

    let internal_domain = cfg
        .user_profile
        .email
        .split('@')
        .nth(1)
        .unwrap_or("datadoghq.com")
        .to_lowercase();

    // Wide UTC window (today - 14h .. tomorrow + 38h) so Google returns all events in any timezone,
    // formatted in `active_timezone` via `timeZone` query param!
    let tmin = format!("{}T00:00:00Z", (today_naive - Duration::days(1)).format("%Y-%m-%d"));
    let tmax = format!("{}T23:59:59Z", (today_naive + Duration::days(2)).format("%Y-%m-%d"));

    let params_json = json!({
        "calendarId": "primary",
        "singleEvents": true,
        "orderBy": "startTime",
        "maxResults": 250,
        "timeMin": tmin,
        "timeMax": tmax,
        "timeZone": active_timezone
    })
    .to_string();

    let resp = run_gws_json(&["calendar", "events", "list", "--params", &params_json, "--format", "json"])?;
    let raw_items = resp
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let allowed_dates = vec![today.clone(), tomorrow.clone()];
    let mut parsed = Vec::new();
    let mut events_skipped = 0usize;

    for ev in &raw_items {
        match parse_google_calendar_event(
            ev,
            &allowed_dates,
            &internal_domain,
            &cfg.calendar_classification.personal_block_keywords,
            &cfg.calendar_classification.high_priority_attendees,
        ) {
            Some(item) => parsed.push(item),
            None => events_skipped += 1,
        }
    }

    // Deduplicate travel pairs (same date + start_at + both travel)
    let mut deduped: Vec<UpsertCalendarEventInput> = Vec::new();
    for ev in parsed {
        let dup_travel = ev.event_type.as_deref() == Some("travel")
            && deduped.iter().any(|prev| {
                prev.event_type.as_deref() == Some("travel")
                    && prev.date == ev.date
                    && prev.start_at == ev.start_at
            });
        if dup_travel {
            events_skipped += 1;
            continue;
        }
        deduped.push(ev);
    }

    let mut synced_events = Vec::new();
    let mut today_count = 0usize;
    let mut tomorrow_count = 0usize;

    for ev in &deduped {
        let rec = upsert_calendar_event(conn, ev)?;
        if rec.date == today {
            today_count += 1;
        } else if rec.date == tomorrow {
            tomorrow_count += 1;
        }
        let ext_names: Vec<String> = rec
            .attendees
            .iter()
            .filter(|a| a.is_external)
            .map(|a| {
                a.email
                    .clone()
                    .unwrap_or_else(|| a.name.clone())
            })
            .take(5)
            .collect();
        synced_events.push(CompactSyncedEvent {
            id: rec.id,
            date: rec.date,
            external_id: rec.external_id,
            title: rec.title,
            start_at: rec.start_at,
            end_at: rec.end_at,
            event_type: rec.event_type,
            urgency: rec.urgency,
            attendee_count: rec.attendees.len(),
            external_attendees: ext_names,
            meeting_url: rec.meeting_url,
            description_snippet: rec.notes.as_deref().map(|n| n.chars().take(320).collect()),
        });
    }

    let mut conflicts_detected = 0usize;
    conflicts_detected += detect_and_upsert_conflicts(conn, &today)?.len();
    conflicts_detected += detect_and_upsert_conflicts(conn, &tomorrow)?.len();

    let brief_matches = match_briefs_for_events(conn, managed_docs_dir, &today, true)?;

    Ok(CalendarSyncReport {
        today,
        tomorrow,
        active_timezone,
        events_fetched: raw_items.len(),
        events_skipped,
        events_synced: synced_events.len(),
        today_count,
        tomorrow_count,
        conflicts_detected,
        brief_matches,
        events: synced_events,
    })
}

// ── Gmail Pre-Collector & HTML/Quote Stripper ───────────────────────────────

pub fn decode_base64url(input: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => continue,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    out
}

pub fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    let mut in_style_or_script = false;
    let lower = raw.to_lowercase();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if lower[i..].starts_with("<style") || lower[i..].starts_with("<script") {
                in_style_or_script = true;
            } else if lower[i..].starts_with("</style") || lower[i..].starts_with("</script") {
                in_style_or_script = false;
            } else if lower[i..].starts_with("<br")
                || lower[i..].starts_with("</p")
                || lower[i..].starts_with("</div")
                || lower[i..].starts_with("</tr")
                || lower[i..].starts_with("<li")
            {
                out.push('\n');
            }
            in_tag = true;
            i += 1;
            continue;
        }
        if bytes[i] == b'>' {
            in_tag = false;
            i += 1;
            continue;
        }
        if !in_tag && !in_style_or_script {
            if let Some(ch) = raw[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
                continue;
            }
        }
        i += 1;
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// Strip quoted reply chains (`On ... wrote:`, `> ...`, `-----Original Message-----`) and signatures.
pub fn clean_email_body(raw: &str, max_chars: usize) -> String {
    let mut kept_lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if lower.starts_with("-----original message-----")
            || lower.starts_with("________________________________")
            || lower == "--"
            || (lower.starts_with("on ") && lower.ends_with("wrote:"))
            || lower.starts_with("from: ") && kept_lines.len() > 2
        {
            break;
        }
        if trimmed.starts_with('>') {
            continue;
        }
        if trimmed.is_empty() {
            if kept_lines.last().map(|l: &String| !l.is_empty()).unwrap_or(false) {
                kept_lines.push(String::new());
            }
        } else {
            kept_lines.push(trimmed.to_string());
        }
    }
    let joined = kept_lines.join("\n").trim().to_string();
    if joined.chars().count() > max_chars {
        let mut s: String = joined.chars().take(max_chars).collect();
        s.push_str("...");
        s
    } else {
        joined
    }
}

fn extract_gmail_body_from_payload(payload: &Value) -> String {
    // Prefer text/plain, fallback to text/html
    fn find_mime(node: &Value, target: &str) -> Option<String> {
        if node.get("mimeType").and_then(Value::as_str) == Some(target) {
            if let Some(data) = node
                .get("body")
                .and_then(|b| b.get("data"))
                .and_then(Value::as_str)
            {
                if !data.is_empty() {
                    let bytes = decode_base64url(data);
                    return Some(String::from_utf8_lossy(&bytes).to_string());
                }
            }
        }
        if let Some(parts) = node.get("parts").and_then(Value::as_array) {
            for p in parts {
                if let Some(found) = find_mime(p, target) {
                    return Some(found);
                }
            }
        }
        None
    }

    if let Some(plain) = find_mime(payload, "text/plain") {
        return plain;
    }
    if let Some(html) = find_mime(payload, "text/html") {
        return strip_html_tags(&html);
    }
    String::new()
}

fn get_header(payload: &Value, name: &str) -> String {
    payload
        .get("headers")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter().find(|h| {
                h.get("name")
                    .and_then(Value::as_str)
                    .map(|n| n.eq_ignore_ascii_case(name))
                    .unwrap_or(false)
            })
        })
        .and_then(|h| h.get("value").and_then(Value::as_str))
        .unwrap_or("")
        .trim()
        .to_string()
}

fn internal_date_to_rfc3339(raw: Option<&str>) -> String {
    raw.and_then(|s| s.parse::<i64>().ok())
        .and_then(|ms| Utc.timestamp_millis_opt(ms).single())
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

/// Fetch new / newly-replied Gmail threads via local `gws` CLI, run reply-safe `filter_candidates`,
/// fetch only the latest 1-2 messages per thread (zero oversized failures), strip HTML/quotes,
/// and return a compact clean text delta for LLM summarization & triage.
pub fn fetch_gmail_delta_gws(
    conn: &Connection,
    managed_docs_dir: &Path,
    since_rfc3339: Option<&str>,
    max_threads: usize,
    extra_queries: &[String],
) -> Result<GmailDeltaReport> {
    let since_utc = match since_rfc3339.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => normalize_utc(s)?,
        None => {
            let boot = get_run_bootstrap(conn, managed_docs_dir, None, None, None)?;
            boot.lookback_windows.email_since
        }
    };
    let since_epoch = DateTime::parse_from_rfc3339(&since_utc)
        .map(|dt| dt.timestamp().max(0))
        .unwrap_or_else(|_| (Utc::now() - Duration::hours(24)).timestamp());

    let mut queries = vec![format!("after:{since_epoch} -in:chats -in:drafts -in:spam -in:trash")];
    for q in extra_queries {
        let qt = q.trim();
        if !qt.is_empty() {
            queries.push(format!("{qt} after:{since_epoch} -in:chats -in:drafts"));
        }
    }

    // Step 1: Collect unique (thread_id -> ordered list of message_ids)
    let mut thread_msgs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut total_messages_listed = 0usize;
    for q in &queries {
        let params_json = json!({
            "userId": "me",
            "q": q,
            "maxResults": 80
        })
        .to_string();
        let resp = run_gws_json(&["gmail", "users", "messages", "list", "--params", &params_json, "--format", "json"])?;
        if let Some(arr) = resp.get("messages").and_then(Value::as_array) {
            total_messages_listed += arr.len();
            for m in arr {
                let Some(mid) = m.get("id").and_then(Value::as_str) else { continue };
                let Some(tid) = m.get("threadId").and_then(Value::as_str) else { continue };
                let entry = thread_msgs.entry(tid.to_string()).or_default();
                if !entry.iter().any(|x| x == mid) {
                    entry.push(mid.to_string());
                }
            }
        }
    }

    // Step 2: Fetch lightweight metadata for the newest message of each thread
    struct ThreadMeta {
        latest_msg_id: String,
        subject: String,
        sender: String,
        latest_at: String,
        msg_count: usize,
    }
    let mut metas: HashMap<String, ThreadMeta> = HashMap::new();
    let mut candidates = Vec::new();

    for (tid, mids) in &thread_msgs {
        // Gmail returns newest message first in messages.list
        let Some(latest_mid) = mids.first() else { continue };
        let params_json = json!({
            "userId": "me",
            "id": latest_mid,
            "format": "metadata",
            "metadataHeaders": ["Subject", "From", "Date"]
        })
        .to_string();
        let Ok(m_val) = run_gws_json(&["gmail", "users", "messages", "get", "--params", &params_json, "--format", "json"]) else {
            continue;
        };
        let payload = m_val.get("payload").unwrap_or(&Value::Null);
        let subject = get_header(payload, "Subject");
        let sender = get_header(payload, "From");
        let latest_at = internal_date_to_rfc3339(m_val.get("internalDate").and_then(Value::as_str));

        candidates.push(CandidateItemInput {
            external_id: tid.clone(),
            subject: Some(subject.clone()),
            sender: Some(sender.clone()),
            latest_at: Some(latest_at.clone()),
        });
        metas.insert(
            tid.clone(),
            ThreadMeta {
                latest_msg_id: latest_mid.clone(),
                subject,
                sender,
                latest_at,
                msg_count: mids.len(),
            },
        );
    }

    // Step 3: Reply-safe deterministic pre-filter
    let filtered = filter_candidates(conn, managed_docs_dir, "email", &candidates)?;
    let cap = max_threads.clamp(1, 50);
    let truncated_threads = filtered.keep.len().saturating_sub(cap);

    // Step 4: Fetch ONLY the latest 1 message body for each kept thread (clean, zero size blowup!)
    let mut clean_threads = Vec::new();
    for kept in filtered.keep.iter().take(cap) {
        let Some(meta) = metas.get(&kept.external_id) else { continue };
        let params_json = json!({
            "userId": "me",
            "id": meta.latest_msg_id,
            "format": "full"
        })
        .to_string();
        let body_excerpt = match run_gws_json(&["gmail", "users", "messages", "get", "--params", &params_json, "--format", "json"]) {
            Ok(full) => {
                let raw_body = extract_gmail_body_from_payload(full.get("payload").unwrap_or(&Value::Null));
                let fallback_snip = full
                    .get("snippet")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let cleaned = clean_email_body(if raw_body.trim().is_empty() { &fallback_snip } else { &raw_body }, 1500);
                if cleaned.is_empty() { fallback_snip } else { cleaned }
            }
            Err(_) => String::new(),
        };

        clean_threads.push(CleanGmailThread {
            thread_id: kept.external_id.clone(),
            latest_message_id: meta.latest_msg_id.clone(),
            reason: kept.reason.clone(),
            prev_at: kept.prev_at.clone(),
            subject: meta.subject.clone(),
            sender: meta.sender.clone(),
            received_at: meta.latest_at.clone(),
            message_count: meta.msg_count,
            link_url: format!("https://mail.google.com/mail/u/0/#all/{}", kept.external_id),
            body_excerpt,
        });
    }

    // Sort newest first
    clean_threads.sort_by(|a, b| b.received_at.cmp(&a.received_at));

    Ok(GmailDeltaReport {
        since: since_utc,
        total_messages_listed,
        unique_threads_checked: metas.len(),
        skipped_noise: filtered.skipped_noise,
        skipped_unchanged: filtered.skipped_unchanged,
        kept_count: clean_threads.len(),
        truncated_threads,
        threads: clean_threads,
    })
}

/// Zero-cost 2-hour delta gatekeeper: updates Calendar/Conflicts/Preps straight into SQLite,
/// counts genuinely new/replied emails and due topics, and reports whether waking an LLM is needed.
pub fn check_delta_gws(
    conn: &Connection,
    managed_docs_dir: &Path,
    date_override: Option<&str>,
    tz_override: Option<&str>,
) -> Result<DeltaGateReport> {
    let boot = get_run_bootstrap(conn, managed_docs_dir, date_override, tz_override, None)?;
    let cal = sync_calendar_gws(conn, managed_docs_dir, Some(&boot.date), Some(&boot.active_timezone))?;
    let gmail = fetch_gmail_delta_gws(
        conn,
        managed_docs_dir,
        Some(&boot.lookback_windows.email_since),
        25,
        &[],
    )?;

    let needs_llm = boot.run_type == "morning" || gmail.kept_count > 0 || !boot.due_topics.is_empty();
    let summary = format!(
        "Calendar synced ({} events, {} conflicts); {} new/replied email(s) ({} noise, {} unchanged skipped); {} due topic(s) -> needs_llm={}",
        cal.events_synced,
        cal.conflicts_detected,
        gmail.kept_count,
        gmail.skipped_noise,
        gmail.skipped_unchanged,
        boot.due_topics.len(),
        needs_llm
    );

    Ok(DeltaGateReport {
        date: boot.date,
        run_type: boot.run_type,
        calendar_events_synced: cal.events_synced,
        calendar_conflicts: cal.conflicts_detected,
        new_or_replied_emails: gmail.kept_count,
        due_topics: boot.due_topics.len(),
        needs_llm,
        summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_email_body_strips_quotes_and_html() {
        let html = "<div>Hello Stefan,<br>Please review the <b>Meticulous</b> memo.</div><div>On Mon, Dec 7, 2026 Brian wrote:<br>&gt; Old quoted thread</div>";
        let plain = strip_html_tags(html);
        let clean = clean_email_body(&plain, 500);
        assert!(clean.contains("Please review the Meticulous memo."));
        assert!(!clean.contains("Old quoted thread"));
    }

    #[test]
    fn clean_invite_description_strips_html_and_zoom_boilerplate() {
        let raw = "<p>Intro call with Rizz founders re AI security.<br>Agenda: product demo &amp; roadmap.</p><p>Join Zoom Meeting<br>https://zoom.us/j/12345<br>Meeting ID: 123 456</p>";
        let cleaned = clean_invite_description(raw, 500).unwrap();
        assert!(cleaned.contains("Intro call with Rizz founders"));
        assert!(cleaned.contains("product demo & roadmap."));
        assert!(!cleaned.contains("Meeting ID:"));
    }

    #[test]
    fn decode_base64url_works() {
        let decoded = String::from_utf8(decode_base64url("SGVsbG8gWWFydmlz")).unwrap();
        assert_eq!(decoded, "Hello Yarvis");
    }

    #[test]
    fn parse_google_calendar_event_skips_working_location_and_maps_external() {
        let wl = json!({
            "id": "wl-1",
            "eventType": "workingLocation",
            "summary": "Home",
            "start": { "date": "2026-12-07" },
            "end": { "date": "2026-12-08" }
        });
        assert!(parse_google_calendar_event(&wl, &["2026-12-07".into()], "datadoghq.com", &[], &[]).is_none());

        let ev = json!({
            "id": "g-ev-1",
            "summary": "Rizz / Datadog Diligence",
            "start": { "dateTime": "2026-12-07T16:30:00+01:00" },
            "end": { "dateTime": "2026-12-07T17:15:00+01:00" },
            "hangoutLink": "https://meet.google.com/abc-defg-hij",
            "attendees": [
                { "email": "stefan.marx@datadoghq.com", "displayName": "Stefan Marx", "responseStatus": "needsAction", "organizer": true },
                { "email": "founder@rizz.ai", "displayName": "Alex Founder", "responseStatus": "accepted" }
            ]
        });
        let parsed = parse_google_calendar_event(
            &ev,
            &["2026-12-07".into()],
            "datadoghq.com",
            &["gym".into()],
            &[],
        )
        .unwrap();
        assert_eq!(parsed.date, "2026-12-07");
        assert_eq!(parsed.event_type.as_deref(), Some("external"));
        assert_eq!(parsed.urgency.as_deref(), Some("high"));
        assert_eq!(parsed.meeting_url.as_deref(), Some("https://meet.google.com/abc-defg-hij"));
        let atts = parsed.attendees.unwrap();
        assert_eq!(atts.len(), 2);
        assert_eq!(atts[1].is_external, Some(true));
    }
}
