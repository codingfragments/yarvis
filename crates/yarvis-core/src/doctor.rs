use crate::db::{db_status, expand_tilde, open_and_migrate};
use crate::docs::default_brief_scan_roots;
use crate::sync::find_gws_binary;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const LATEST_EXPECTED_SKILL_VERSION: &str = "2.18.0";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub name: String,
    pub status: CheckStatus,
    pub summary: String,
    pub fix_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSubagentStat {
    pub description: String,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionToolErrorCount {
    pub error: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoworkSessionAnalysis {
    pub session_id: String,
    pub modified_at: String,
    pub skill_version: Option<String>,
    pub compactions: usize,
    pub subagents: Vec<SessionSubagentStat>,
    pub total_tool_calls: usize,
    pub error_count: usize,
    pub top_errors: Vec<SessionToolErrorCount>,
    pub cache_read_tokens: u64,
    pub output_tokens: u64,
    pub tool_payload_kb: u64,
    pub warnings_excerpt: Option<String>,
    pub findings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDiagnosticsReport {
    pub sessions_analyzed: usize,
    pub sessions: Vec<CoworkSessionAnalysis>,
    pub recommendations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub overall: CheckStatus,
    pub binary_version: String,
    pub expected_skill_version: String,
    pub checks: Vec<DoctorCheck>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_diagnostics: Option<SessionDiagnosticsReport>,
}

fn read_app_plist_version() -> Option<String> {
    let plist = Path::new("/Applications/Yarvis.app/Contents/Info.plist");
    if !plist.is_file() {
        return None;
    }
    let out = Command::new("/usr/libexec/PlistBuddy")
        .args(["-c", "Print :CFBundleShortVersionString", plist.to_string_lossy().as_ref()])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if v.is_empty() { None } else { Some(v) }
}

fn read_homebrew_yarvis_version() -> Option<String> {
    let p = Path::new("/opt/homebrew/bin/yarvis");
    if !p.is_file() {
        return None;
    }
    let out = Command::new(p).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    s.split_whitespace().last().map(str::to_string)
}

fn extract_skill_version(text: &str) -> Option<String> {
    for line in text.lines().take(25) {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("version:") {
            let v = rest.trim().trim_matches('"').trim_matches('\'').to_string();
            if !v.is_empty() {
                return Some(v);
            }
        }
        if let Some(idx) = trimmed.find("/daily-dashboard (v") {
            let after = &trimmed[idx + "/daily-dashboard (v".len()..];
            if let Some(end) = after.find(')') {
                return Some(after[..end].to_string());
            }
        }
    }
    None
}

fn check_database(db_path: &Path) -> DoctorCheck {
    match open_and_migrate(db_path).and_then(|conn| {
        let st = db_status(&conn, db_path)?;
        let vip_total: i64 = conn
            .query_row("SELECT COUNT(*) FROM vip_slack_channels WHERE active = 1", [], |r| r.get(0))
            .unwrap_or(0);
        let vip_cached: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM vip_slack_channels WHERE active = 1 AND resolved_channel_id IS NOT NULL AND resolved_channel_id != ''",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let watchlist: i64 = conn
            .query_row("SELECT COUNT(*) FROM tracked_topics WHERE active = 1", [], |r| r.get(0))
            .unwrap_or(0);
        Ok((st, watchlist, vip_total, vip_cached))
    }) {
        Ok((st, watchlist, vip_total, vip_cached)) => {
            let wal_ok = st.journal_mode.eq_ignore_ascii_case("wal");
            let status = if wal_ok && watchlist > 0 {
                CheckStatus::Ok
            } else {
                CheckStatus::Warn
            };
            DoctorCheck {
                name: "SQLite WAL Database".into(),
                status,
                summary: format!(
                    "{} (journal={}, schema=v{}, {} active watchlist, {}/{} VIP Slack IDs cached)",
                    db_path.display(),
                    st.journal_mode,
                    st.schema_version,
                    watchlist,
                    vip_cached,
                    vip_total
                ),
                fix_hint: if !wal_ok {
                    Some("Run `yarvis db init` to enable WAL mode.".into())
                } else {
                    None
                },
            }
        }
        Err(e) => DoctorCheck {
            name: "SQLite WAL Database".into(),
            status: CheckStatus::Fail,
            summary: format!("Failed to open {}: {e}", db_path.display()),
            fix_hint: Some("Run `yarvis db init` to initialize ~/.yarvis/yarvis.db.".into()),
        },
    }
}

fn check_versions(current_ver: &str) -> DoctorCheck {
    let app_ver = read_app_plist_version();
    let brew_ver = read_homebrew_yarvis_version();
    match (app_ver.as_deref(), brew_ver.as_deref()) {
        (Some(a), Some(b)) if a == b && a == current_ver => DoctorCheck {
            name: "Yarvis App & CLI Versions".into(),
            status: CheckStatus::Ok,
            summary: format!("Yarvis.app v{a}, /opt/homebrew/bin/yarvis v{b}, current v{current_ver} (all aligned)"),
            fix_hint: None,
        },
        (a, b) => DoctorCheck {
            name: "Yarvis App & CLI Versions".into(),
            status: CheckStatus::Warn,
            summary: format!(
                "Version mismatch: current=v{current_ver}, Yarvis.app={}, /opt/homebrew/bin/yarvis={}",
                a.unwrap_or("not installed"),
                b.unwrap_or("not installed")
            ),
            fix_hint: Some("Run `brew update; and brew upgrade --cask yarvis` then restart Claude Desktop (⌘Q).".into()),
        },
    }
}

fn check_gws(live_probe: bool) -> DoctorCheck {
    let bin = match find_gws_binary() {
        Ok(b) => b,
        Err(e) => {
            return DoctorCheck {
                name: "gws CLI (Google Calendar + Gmail)".into(),
                status: CheckStatus::Fail,
                summary: e.to_string(),
                fix_hint: Some("Install gws CLI (`brew install gws`) and run `gws auth login --readonly -s calendar,gmail`.".into()),
            };
        }
    };

    let out = Command::new(&bin).args(["auth", "status"]).output();
    let Ok(out) = out else {
        return DoctorCheck {
            name: "gws CLI (Google Calendar + Gmail)".into(),
            status: CheckStatus::Fail,
            summary: format!("Failed to execute {} auth status", bin.display()),
            fix_hint: Some("Run `gws auth status` manually to inspect error.".into()),
        };
    };

    let stdout = String::from_utf8_lossy(&out.stdout);
    let json_slice = stdout.find('{').map(|i| &stdout[i..]).unwrap_or("");
    let Ok(val) = serde_json::from_str::<Value>(json_slice) else {
        return DoctorCheck {
            name: "gws CLI (Google Calendar + Gmail)".into(),
            status: CheckStatus::Fail,
            summary: "Could not parse `gws auth status` output".into(),
            fix_hint: Some("Run `gws auth login --readonly -s calendar,gmail`.".into()),
        };
    };

    let token_valid = val.get("token_valid").and_then(Value::as_bool).unwrap_or(false);
    let user = val.get("user").and_then(Value::as_str).unwrap_or("unknown");
    let scopes: Vec<String> = val
        .get("scopes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let has_cal = scopes.iter().any(|s| s.contains("calendar"));
    let has_gmail = scopes.iter().any(|s| s.contains("gmail"));

    if !token_valid || !has_cal || !has_gmail {
        let mut missing = Vec::new();
        if !token_valid {
            missing.push("token invalid/expired");
        }
        if !has_cal {
            missing.push("missing calendar.readonly");
        }
        if !has_gmail {
            missing.push("missing gmail.readonly");
        }
        return DoctorCheck {
            name: "gws CLI (Google Calendar + Gmail)".into(),
            status: CheckStatus::Fail,
            summary: format!("gws ({user}): {}", missing.join(", ")),
            fix_hint: Some("Run `gws auth login --readonly -s calendar,gmail`.".into()),
        };
    }

    if live_probe {
        let cal_ok = Command::new(&bin)
            .args([
                "calendar",
                "events",
                "list",
                "--params",
                r#"{"calendarId":"primary","maxResults":1,"singleEvents":true}"#,
                "--format",
                "json",
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        let gmail_ok = Command::new(&bin)
            .args([
                "gmail",
                "users",
                "messages",
                "list",
                "--params",
                r#"{"userId":"me","maxResults":1}"#,
                "--format",
                "json",
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        if !cal_ok || !gmail_ok {
            return DoctorCheck {
                name: "gws CLI (Google Calendar + Gmail)".into(),
                status: CheckStatus::Fail,
                summary: format!(
                    "Live API probe failed (calendar_ok={cal_ok}, gmail_ok={gmail_ok}) for {user}"
                ),
                fix_hint: Some("Run `gws auth login --readonly -s calendar,gmail` to refresh tokens.".into()),
            };
        }
        return DoctorCheck {
            name: "gws CLI (Google Calendar + Gmail)".into(),
            status: CheckStatus::Ok,
            summary: format!(
                "{} authenticated as {user} (calendar.readonly + gmail.readonly, live API probes 200 OK)",
                bin.display()
            ),
            fix_hint: None,
        };
    }

    DoctorCheck {
        name: "gws CLI (Google Calendar + Gmail)".into(),
        status: CheckStatus::Ok,
        summary: format!(
            "{} authenticated as {user} (calendar.readonly + gmail.readonly; pass --live to probe APIs)",
            bin.display()
        ),
        fix_hint: None,
    }
}

fn check_claude_desktop_mcp() -> DoctorCheck {
    let cfg_path = expand_tilde("~/Library/Application Support/Claude/claude_desktop_config.json");
    if !cfg_path.is_file() {
        return DoctorCheck {
            name: "Claude Desktop MCP Config".into(),
            status: CheckStatus::Warn,
            summary: format!("Not found: {}", cfg_path.display()),
            fix_hint: Some("Configure `yarvis` in Claude Desktop MCP settings pointing to `/opt/homebrew/bin/yarvis mcp`.".into()),
        };
    }
    let Ok(raw) = fs::read_to_string(&cfg_path) else {
        return DoctorCheck {
            name: "Claude Desktop MCP Config".into(),
            status: CheckStatus::Fail,
            summary: "Failed to read claude_desktop_config.json".into(),
            fix_hint: None,
        };
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return DoctorCheck {
            name: "Claude Desktop MCP Config".into(),
            status: CheckStatus::Fail,
            summary: "claude_desktop_config.json is invalid JSON".into(),
            fix_hint: None,
        };
    };
    let yarvis_entry = val.get("mcpServers").and_then(|s| s.get("yarvis"));
    let cmd = yarvis_entry
        .and_then(|y| y.get("command"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if cmd.is_empty() {
        return DoctorCheck {
            name: "Claude Desktop MCP Config".into(),
            status: CheckStatus::Fail,
            summary: "No `yarvis` entry in claude_desktop_config.json".into(),
            fix_hint: Some("Add `\"yarvis\": { \"command\": \"/opt/homebrew/bin/yarvis\", \"args\": [\"mcp\"] }`.".into()),
        };
    }

    // Detect if a running `yarvis mcp` process started BEFORE `/opt/homebrew/bin/yarvis` was last upgraded!
    let mut stale_warning: Option<String> = None;
    let cmd_path = Path::new(cmd);
    if let Ok(bin_meta) = fs::metadata(cmd_path) {
        if let Ok(bin_mtime) = bin_meta.modified() {
            if let Ok(bin_epoch) = bin_mtime.duration_since(std::time::UNIX_EPOCH) {
                if let Ok(ps_out) = Command::new("ps")
                    .args(["-eo", "pid,etime,args"])
                    .output()
                {
                    let ps_txt = String::from_utf8_lossy(&ps_out.stdout);
                    let now_secs = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let bin_age_secs = now_secs.saturating_sub(bin_epoch.as_secs());
                    for line in ps_txt.lines() {
                        if line.contains("yarvis mcp") && !line.contains("disclaimer") {
                            let parts: Vec<&str> = line.split_whitespace().collect();
                            if parts.len() >= 2 {
                                if let Some(proc_age) = parse_ps_etime_secs(parts[1]) {
                                    if proc_age > bin_age_secs + 10 {
                                        stale_warning = Some(format!(
                                            "Running `yarvis mcp` PID {} is older than the installed binary on disk",
                                            parts[0]
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(warn) = stale_warning {
        DoctorCheck {
            name: "Claude Desktop MCP Config".into(),
            status: CheckStatus::Warn,
            summary: format!("Configured ({cmd}), but {warn}"),
            fix_hint: Some("Press ⌘Q to fully quit & reopen Claude Desktop so it spawns the updated `yarvis mcp`.".into()),
        }
    } else {
        DoctorCheck {
            name: "Claude Desktop MCP Config".into(),
            status: CheckStatus::Ok,
            summary: format!("Configured -> {cmd} mcp (no stale MCP process detected)"),
            fix_hint: None,
        }
    }
}

fn parse_ps_etime_secs(raw: &str) -> Option<u64> {
    // Format: [[dd-]hh:]mm:ss
    let (days, rest) = if let Some((d, r)) = raw.split_once('-') {
        (d.parse::<u64>().ok()?, r)
    } else {
        (0, raw)
    };
    let nums: Vec<u64> = rest
        .split(':')
        .map(|s| s.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    let secs = match nums.as_slice() {
        [m, s] => m * 60 + s,
        [h, m, s] => h * 3600 + m * 60 + s,
        _ => return None,
    };
    Some(days * 86400 + secs)
}

fn check_skills_and_schedule() -> DoctorCheck {
    let sched_path = expand_tilde("~/Claude/Scheduled/yarvis-daily-dashboard-sync/SKILL.md");
    let sched_ver = fs::read_to_string(&sched_path)
        .ok()
        .and_then(|t| extract_skill_version(&t));

    // Also inspect latest Cowork session's announced daily-dashboard version if present
    let latest_cowork_ver = find_latest_cowork_skill_version();

    let expected_minor = LATEST_EXPECTED_SKILL_VERSION
        .split('.')
        .take(2)
        .collect::<Vec<_>>()
        .join(".");

    let sched_ok = sched_ver
        .as_deref()
        .map(|v| v.starts_with(&expected_minor))
        .unwrap_or(false);
    let cowork_ok = latest_cowork_ver
        .as_deref()
        .map(|v| v.starts_with(&expected_minor))
        .unwrap_or(true); // don't warn if no Cowork run yet

    let mut summary = format!(
        "Expected v{LATEST_EXPECTED_SKILL_VERSION} | Scheduled SKILL.md: v{} | Latest Cowork run: {}",
        sched_ver.as_deref().unwrap_or("missing"),
        latest_cowork_ver
            .as_deref()
            .map(|v| format!("v{v}"))
            .unwrap_or_else(|| "none detected".into())
    );

    if !sched_ok {
        summary.push_str(" (scheduled task outdated)");
        return DoctorCheck {
            name: "Skills & Scheduled Task".into(),
            status: CheckStatus::Warn,
            summary,
            fix_hint: Some(format!(
                "Update {} and re-import ai/dist/daily-dashboard.skill (v{LATEST_EXPECTED_SKILL_VERSION}) in Claude Desktop.",
                sched_path.display()
            )),
        };
    }

    if !cowork_ok {
        return DoctorCheck {
            name: "Skills & Scheduled Task".into(),
            status: CheckStatus::Warn,
            summary,
            fix_hint: Some(format!(
                "Re-import ai/dist/daily-dashboard.skill (v{LATEST_EXPECTED_SKILL_VERSION}) in Claude Desktop → Settings → Capabilities / Skills, then run a fresh session."
            )),
        };
    }

    DoctorCheck {
        name: "Skills & Scheduled Task".into(),
        status: CheckStatus::Ok,
        summary,
        fix_hint: None,
    }
}

fn find_latest_cowork_skill_version() -> Option<String> {
    let base = expand_tilde("~/Library/Application Support/Claude/local-agent-mode-sessions");
    if !base.is_dir() {
        return None;
    }
    let mut audits: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
    for org in fs::read_dir(&base).ok()?.flatten() {
        if !org.path().is_dir() { continue; }
        for acct in fs::read_dir(org.path()).ok()?.flatten() {
            if !acct.path().is_dir() { continue; }
            for sess in fs::read_dir(acct.path()).ok()?.flatten() {
                let audit = sess.path().join("audit.jsonl");
                if audit.is_file() {
                    if let Ok(m) = fs::metadata(&audit).and_then(|m| m.modified()) {
                        audits.push((m, audit));
                    }
                }
            }
        }
    }
    audits.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in audits.into_iter().take(6) {
        let Ok(txt) = fs::read_to_string(&path) else { continue };
        for marker in ["Running daily-dashboard v", "daily-dashboard v"] {
            if let Some(idx) = txt.find(marker) {
                let after = &txt[idx + marker.len()..];
                let ver: String = after
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                let ver = ver.trim_end_matches('.').to_string();
                if !ver.is_empty() {
                    return Some(ver);
                }
            }
        }
    }
    None
}

fn check_brief_folders(managed_docs_dir: &Path) -> DoctorCheck {
    let roots = default_brief_scan_roots(managed_docs_dir);
    let mut parts = Vec::new();
    let mut missing = Vec::new();
    for r in &roots {
        if r.dir.is_dir() {
            let count = fs::read_dir(&r.dir).map(|d| d.count()).unwrap_or(0);
            parts.push(format!("{}={}", r.source_dir, count));
        } else if r.source_dir != "company-briefings" {
            missing.push(r.dir.display().to_string());
        }
    }
    if missing.is_empty() {
        DoctorCheck {
            name: "Local Brief & Docs Folders".into(),
            status: CheckStatus::Ok,
            summary: parts.join(", "),
            fix_hint: None,
        }
    } else {
        DoctorCheck {
            name: "Local Brief & Docs Folders".into(),
            status: CheckStatus::Warn,
            summary: format!("Found [{}]; missing: {}", parts.join(", "), missing.join(", ")),
            fix_hint: Some("Verify brief directories exist on disk.".into()),
        }
    }
}

pub fn analyze_session_dir(session_dir: &Path) -> Option<CoworkSessionAnalysis> {
    let audit_path = session_dir.join("audit.jsonl");
    let raw = fs::read_to_string(&audit_path).ok()?;
    // Only analyze sessions that actually called a yarvis MCP tool or ran daily-dashboard
    if !raw.contains("\"name\":\"mcp__yarvis__") && !raw.contains("Running daily-dashboard v") {
        return None;
    }

    let session_id = session_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let modified_at = fs::metadata(&audit_path)
        .and_then(|m| m.modified())
        .ok()
        .map(|st| {
            let dt: chrono::DateTime<chrono::Utc> = st.into();
            dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
        })
        .unwrap_or_default();

    let mut skill_version: Option<String> = None;
    let mut compactions = 0usize;
    let mut subagents: Vec<SessionSubagentStat> = Vec::new();
    let mut total_tool_calls = 0usize;
    let mut err_counts: HashMap<String, usize> = HashMap::new();
    let mut last_assistant_text = String::new();

    for line in raw.lines() {
        let Ok(ev) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if ev.get("subtype").and_then(Value::as_str) == Some("compact_boundary") {
            compactions += 1;
        }
        let etype = ev.get("type").and_then(Value::as_str).unwrap_or("");
        if let Some(content) = ev
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(Value::as_array)
        {
            for block in content {
                let bt = block.get("type").and_then(Value::as_str).unwrap_or("");
                if bt == "tool_use" {
                    total_tool_calls += 1;
                    let name = block.get("name").and_then(Value::as_str).unwrap_or("");
                    if name == "Agent" {
                        let inp = block.get("input");
                        let desc = inp
                            .and_then(|i| i.get("description"))
                            .and_then(Value::as_str)
                            .unwrap_or("subagent")
                            .to_string();
                        let model = inp
                            .and_then(|i| i.get("model"))
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        subagents.push(SessionSubagentStat { description: desc, model });
                    }
                } else if bt == "tool_result"
                    && block
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                {
                    let err_txt = match block.get("content") {
                        Some(Value::String(s)) => s.clone(),
                        Some(other) => other.to_string(),
                        None => "Unknown error".into(),
                    };
                    let clean: String = err_txt
                        .replace('\n', " ")
                        .trim()
                        .chars()
                        .take(140)
                        .collect();
                    *err_counts.entry(clean).or_insert(0) += 1;
                } else if bt == "text" && etype == "assistant" {
                    if let Some(t) = block.get("text").and_then(Value::as_str) {
                        let trimmed = t.trim();
                        if !trimmed.is_empty() {
                            if skill_version.is_none() {
                                for marker in ["Running daily-dashboard v", "daily-dashboard v"] {
                                    if let Some(idx) = trimmed.find(marker) {
                                        let after = &trimmed[idx + marker.len()..];
                                        let ver: String = after
                                            .chars()
                                            .take_while(|c| c.is_ascii_digit() || *c == '.')
                                            .collect();
                                        let ver = ver.trim_end_matches('.').to_string();
                                        if !ver.is_empty() {
                                            skill_version = Some(ver);
                                            break;
                                        }
                                    }
                                }
                            }
                            last_assistant_text = trimmed.to_string();
                        }
                    }
                }
            }
        }
    }

    // Aggregate token usage + payload bytes across main & subagent JSONLs if present
    let mut cache_read_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut tool_payload_bytes = 0u64;
    let mut jsonl_files: Vec<PathBuf> = Vec::new();
    let proj_dir = session_dir.join(".claude/projects/session");
    if let Ok(entries) = fs::read_dir(&proj_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().and_then(|x| x.to_str()) == Some("jsonl") {
                jsonl_files.push(p);
            } else if p.is_dir() {
                let sub = p.join("subagents");
                if let Ok(subs) = fs::read_dir(&sub) {
                    for se in subs.flatten() {
                        let sp = se.path();
                        if sp.is_file() && sp.extension().and_then(|x| x.to_str()) == Some("jsonl") {
                            jsonl_files.push(sp);
                        }
                    }
                }
            }
        }
    }
    for jf in jsonl_files {
        let Ok(content) = fs::read_to_string(&jf) else { continue };
        for line in content.lines() {
            let Ok(ev) = serde_json::from_str::<Value>(line) else { continue };
            if let Some(m) = ev.get("message") {
                if let Some(u) = m.get("usage") {
                    cache_read_tokens += u
                        .get("cache_read_input_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    output_tokens += u
                        .get("output_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                }
                if let Some(blocks) = m.get("content").and_then(Value::as_array) {
                    for b in blocks {
                        if b.get("type").and_then(Value::as_str) == Some("tool_result") {
                            if let Some(c) = b.get("content") {
                                tool_payload_bytes += match c {
                                    Value::String(s) => s.len() as u64,
                                    other => other.to_string().len() as u64,
                                };
                            }
                        }
                    }
                }
            }
        }
    }

    let error_count: usize = err_counts.values().sum();
    let mut top_errors: Vec<SessionToolErrorCount> = err_counts
        .into_iter()
        .map(|(error, count)| SessionToolErrorCount { error, count })
        .collect();
    top_errors.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.error.cmp(&b.error)));
    top_errors.truncate(6);

    let warnings_excerpt = last_assistant_text
        .find("Warnings")
        .map(|idx| last_assistant_text[idx..].chars().take(500).collect::<String>());

    let mut findings = Vec::new();
    let expected_minor = LATEST_EXPECTED_SKILL_VERSION
        .split('.')
        .take(2)
        .collect::<Vec<_>>()
        .join(".");
    if let Some(ref sv) = skill_version {
        if !sv.starts_with(&expected_minor) {
            findings.push(format!(
                "Outdated skill loaded (v{sv} vs expected v{LATEST_EXPECTED_SKILL_VERSION})"
            ));
        }
    }
    if compactions > 0 {
        findings.push(format!(
            "Conversation compacted {compactions} time(s) — risk of dropped context mid-run"
        ));
    }
    if error_count > 0 {
        findings.push(format!(
            "{error_count} tool error(s) recorded (top: {})",
            top_errors
                .first()
                .map(|e| e.error.as_str())
                .unwrap_or("unknown")
        ));
    }
    if total_tool_calls > 10 && subagents.is_empty() {
        findings.push("No parallel subagents spawned — single-agent sequential execution".into());
    }

    Some(CoworkSessionAnalysis {
        session_id,
        modified_at,
        skill_version,
        compactions,
        subagents,
        total_tool_calls,
        error_count,
        top_errors,
        cache_read_tokens,
        output_tokens,
        tool_payload_kb: tool_payload_bytes / 1024,
        warnings_excerpt,
        findings,
    })
}

/// Analyze the newest `limit` Cowork `daily-dashboard` sessions on this Mac so Claude or the user
/// can spot skill drift, tool timeouts, schema mismatches, and compaction regressions.
pub fn analyze_recent_cowork_sessions(limit: usize) -> SessionDiagnosticsReport {
    let base = expand_tilde("~/Library/Application Support/Claude/local-agent-mode-sessions");
    let mut dirs: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    if let Ok(orgs) = fs::read_dir(&base) {
        for org in orgs.flatten() {
            if !org.path().is_dir() { continue; }
            if let Ok(accts) = fs::read_dir(org.path()) {
                for acct in accts.flatten() {
                    if !acct.path().is_dir() { continue; }
                    if let Ok(sess) = fs::read_dir(acct.path()) {
                        for s in sess.flatten() {
                            let audit = s.path().join("audit.jsonl");
                            if audit.is_file() {
                                if let Ok(m) = fs::metadata(&audit).and_then(|m| m.modified()) {
                                    dirs.push((m, s.path()));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    dirs.sort_by(|a, b| b.0.cmp(&a.0));

    let cap = limit.clamp(1, 15);
    let mut sessions = Vec::new();
    for (_, dir) in dirs.into_iter().take(cap * 3) {
        if let Some(analysis) = analyze_session_dir(&dir) {
            sessions.push(analysis);
            if sessions.len() >= cap {
                break;
            }
        }
    }

    let mut recommendations = Vec::new();
    if sessions.iter().any(|s| s.compactions > 0) {
        recommendations.push(
            "Main-agent compaction occurred in a recent run; ensure subagents write directly via batch tools and return <= 15-line receipts.".into(),
        );
    }
    if sessions.iter().any(|s| {
        s.top_errors
            .iter()
            .any(|e| e.error.to_lowercase().contains("timed out") || e.error.contains("429"))
    }) {
        recommendations.push(
            "Transient timeout/rate-limit errors observed; ensure the skill retries up to 2 times with narrower scope before skipping.".into(),
        );
    }
    if sessions.iter().any(|s| {
        s.top_errors
            .iter()
            .any(|e| e.error.contains("Invalid arguments") || e.error.contains("missing field"))
    }) {
        recommendations.push(
            "MCP schema validation errors observed; verify Claude Desktop restarted after the latest Homebrew upgrade.".into(),
        );
    }

    SessionDiagnosticsReport {
        sessions_analyzed: sessions.len(),
        sessions,
        recommendations,
    }
}

pub fn run_doctor(db_path: &Path, managed_docs_dir: &Path, live_probe: bool) -> DoctorReport {
    run_doctor_with_sessions(db_path, managed_docs_dir, live_probe, false, 5)
}

pub fn run_doctor_with_sessions(
    db_path: &Path,
    managed_docs_dir: &Path,
    live_probe: bool,
    include_sessions: bool,
    session_limit: usize,
) -> DoctorReport {
    let current_ver = env!("CARGO_PKG_VERSION").to_string();
    let checks = vec![
        check_versions(&current_ver),
        check_database(db_path),
        check_gws(live_probe),
        check_claude_desktop_mcp(),
        check_skills_and_schedule(),
        check_brief_folders(managed_docs_dir),
    ];

    let overall = if checks.iter().any(|c| c.status == CheckStatus::Fail) {
        CheckStatus::Fail
    } else if checks.iter().any(|c| c.status == CheckStatus::Warn) {
        CheckStatus::Warn
    } else {
        CheckStatus::Ok
    };

    let session_diagnostics = if include_sessions {
        Some(analyze_recent_cowork_sessions(session_limit))
    } else {
        None
    };

    DoctorReport {
        overall,
        binary_version: current_ver,
        expected_skill_version: LATEST_EXPECTED_SKILL_VERSION.to_string(),
        checks,
        session_diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_etime_and_skill_version() {
        assert_eq!(parse_ps_etime_secs("05:10"), Some(310));
        assert_eq!(parse_ps_etime_secs("01:02:03"), Some(3723));
        assert_eq!(parse_ps_etime_secs("2-00:00:10"), Some(172810));
        assert_eq!(
            extract_skill_version("---\nname: x\nversion: 2.14.0\n---"),
            Some("2.14.0".into())
        );
        assert_eq!(
            extract_skill_version("Run /daily-dashboard (v2.14) using yarvis"),
            Some("2.14".into())
        );
    }

    #[test]
    fn analyze_session_dir_extracts_errors_compactions_and_version() {
        let dir = std::env::temp_dir().join(format!("yarvis_doc_sess_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let audit = [
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Running daily-dashboard v2.12. Run type: morning"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Agent","input":{"description":"Gmail triage","model":"sonnet"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","is_error":true,"content":"Error: Request timed out"}]}}"#,
            r#"{"type":"system","subtype":"compact_boundary"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Done.\n\nWarnings:\n- Timeout on Slack."}]}}"#,
        ]
        .join("\n");
        fs::write(dir.join("audit.jsonl"), audit).unwrap();

        let rep = analyze_session_dir(&dir).unwrap();
        assert_eq!(rep.skill_version.as_deref(), Some("2.12"));
        assert_eq!(rep.compactions, 1);
        assert_eq!(rep.error_count, 1);
        assert_eq!(rep.subagents.len(), 1);
        assert_eq!(rep.subagents[0].model.as_deref(), Some("sonnet"));
        assert!(rep.warnings_excerpt.as_deref().unwrap_or("").contains("Timeout on Slack"));
        assert!(rep.findings.iter().any(|f| f.contains("compacted")));

        let _ = fs::remove_dir_all(&dir);
    }
}
