use crate::db::{db_status, expand_tilde, open_and_migrate};
use crate::docs::default_brief_scan_roots;
use crate::sync::find_gws_binary;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;

pub const LATEST_EXPECTED_SKILL_VERSION: &str = "2.14.0";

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
pub struct DoctorReport {
    pub overall: CheckStatus,
    pub binary_version: String,
    pub expected_skill_version: String,
    pub checks: Vec<DoctorCheck>,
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

pub fn run_doctor(db_path: &Path, managed_docs_dir: &Path, live_probe: bool) -> DoctorReport {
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

    DoctorReport {
        overall,
        binary_version: current_ver,
        expected_skill_version: LATEST_EXPECTED_SKILL_VERSION.to_string(),
        checks,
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
}
