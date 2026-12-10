use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use std::process::ExitCode;
use yarvis_core::actions::{
    answer_question, delete_question, list_answered_questions, list_open_actions,
    mark_question_processed, purge_old_questions, set_action_status,
};
use yarvis_core::activity_log::{
    default_activity_log_path_for_db, new_event_id, new_session_id, now_utc_millis,
    prune_activity_log, query_activity_log, record_event_for_db, ActivityLogEvent, ActivityLogQuery,
    PruneLogOptions,
};
use yarvis_core::calendar::{add_event_update, AddEventUpdateInput};
use yarvis_core::config::{
    export_config_json, get_harness_config, import_briefing_config_yaml, import_config_json,
};
use yarvis_core::db::{
    db_status, default_db_path, default_managed_docs_dir, expand_tilde, get_db_metadata,
    list_schema_changelog, migrate, open_and_migrate, open_db,
};
use yarvis_core::docs::{list_documents, register_document, RegisterDocumentInput};
use yarvis_core::doctor::{run_doctor_with_sessions, CheckStatus};
use yarvis_core::feedback::{
    export_feedback_markdown, get_feedback, list_feedback, update_feedback, UpdateFeedbackInput,
};
use yarvis_core::instructions::{
    create_instruction, dismiss_instruction, list_instructions, CreateInstructionInput,
};
use yarvis_core::sync::{check_delta_gws, fetch_gmail_delta_gws, sync_calendar_gws};
use yarvis_core::maintenance::{
    backup_db_with_options, list_backups, prune_broken_docs, purge_old_data,
    reset_all_trackers_data, reset_briefing_data, reset_tracker_data, restore_db,
    run_backup_maintenance, vacuum_db, BackupRetentionPolicy, PurgeOptions,
};
use yarvis_core::trackers::{
    export_tracker_json_file, get_tracker_recheck, get_tracker_status, import_tracker_from_path,
    list_ask_trackers, list_tracker_asks_filtered, list_tracker_unknown_people,
    set_tracker_people_with_backfill, ListTrackerAsksFilter, TrackerPersonInput,
};
use yarvis_core::review::get_period_summary;
use yarvis_core::search::search_fts;
use yarvis_core::time::today_utc_date;
use yarvis_core::seed::{seed_demo, seed_midday_update, seed_tag_stress, SeedDemoOpts};
use yarvis_core::tags::{
    delete_tag, list_tags, resolve_tag_spec, set_tag_archived, set_tag_pinned, upsert_tag,
    UpsertTagInput,
};
use yarvis_core::topics::{
    list_tracked_topics, set_topic_active, upsert_topic_update, upsert_tracked_topic,
    UpsertTopicUpdateInput, UpsertTrackedTopicInput,
};

#[derive(Parser, Debug)]
#[command(
    name = "yarvis",
    version,
    about = "Yarvis Dashboard v2 — SQLite CLI & MCP server"
)]
struct Cli {
    /// Path to SQLite database (defaults to ~/.yarvis/yarvis.db)
    #[arg(long, global = true)]
    db: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Database lifecycle, status, and deterministic mockup seeders
    Db {
        #[command(subcommand)]
        action: DbAction,
    },
    /// Manage unified namespaced tags (deal, topic, person, category, custom)
    Tags {
        #[command(subcommand)]
        action: TagsAction,
    },
    /// Calendar event helpers (e.g. attach live Slack updates)
    Calendar {
        #[command(subcommand)]
        action: CalendarAction,
    },
    /// Manage hybrid Markdown document links (managed & external)
    Docs {
        #[command(subcommand)]
        action: DocsAction,
    },
    /// Inspect and update durable cross-day action items
    Actions {
        #[command(subcommand)]
        action: ActionsAction,
    },
    /// Inspect, answer, or mark briefing questions processed
    Questions {
        #[command(subcommand)]
        action: QuestionsAction,
    },
    /// Full-text search across briefings, attendees, deep briefs, actions & docs (SQLite FTS5)
    Search {
        /// Search query
        query: String,
        /// Scope to a single YYYY-MM-DD date (default: all history unless --date given)
        #[arg(long)]
        date: Option<String>,
        /// Maximum hits to return
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Manage Tracked Topics watchlist and publish structured/Markdown updates
    Topics {
        #[command(subcommand)]
        action: TopicsAction,
    },
    /// Manage SQLite briefing configuration (projects/deals, VIP Slack channels, rules)
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Inspect, triage, and export contextual in-app feedback & feature requests
    Feedback {
        #[command(subcommand)]
        action: FeedbackAction,
    },
    /// Run health & alignment checks (versions, SQLite WAL, gws OAuth/scopes, Claude Desktop MCP & skills)
    Doctor {
        /// Run live read-only Google Calendar & Gmail API probes via gws
        #[arg(long)]
        live: bool,
        /// Also analyze the newest N Cowork daily-dashboard sessions for errors, compactions & skill drift
        #[arg(long)]
        sessions: Option<usize>,
        /// Optional managed Markdown docs directory
        #[arg(long)]
        docs_dir: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Manage per-item instructions for Claude's next scheduled briefing run
    Instructions {
        #[command(subcommand)]
        action: InstructionsAction,
    },
    /// Deterministic local Google Calendar & Gmail pre-collector via gws ($0 LLM cost)
    Sync {
        #[command(subcommand)]
        action: SyncAction,
    },
    /// Manage multi-principal Executive Ask Trackers (oli, bharat, alexis, sesh, erhan, ...)
    Tracker {
        #[command(subcommand)]
        action: TrackerAction,
    },
    /// Aggregate multi-day / weekly review rollup (meetings, actions, questions, Watchlist deltas)
    Review {
        /// Number of trailing days (used when --from/--to omitted)
        #[arg(long, default_value_t = 7)]
        days: i64,
        /// Explicit inclusive start date (YYYY-MM-DD)
        #[arg(long)]
        from: Option<String>,
        /// Explicit inclusive end date (YYYY-MM-DD)
        #[arg(long)]
        to: Option<String>,
        /// Optional managed Markdown docs directory
        #[arg(long)]
        docs_dir: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Inspect and prune the app-level JSONL update / MCP activity log
    Log {
        #[command(subcommand)]
        action: LogAction,
    },
    /// Run the stdio MCP server for agent harnesses
    Mcp {
        /// Optional managed Markdown docs directory (defaults to ~/.yarvis/docs)
        #[arg(long)]
        docs_dir: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum DbAction {
    /// Initialize the SQLite WAL database and apply all migrations
    Init,
    /// Apply any pending schema migrations
    Migrate,
    /// Show SQLite WAL health, schema version, metadata, and table counts
    Status {
        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,
    },
    /// Show DB metadata (global & per-domain versions) and schema_changelog migration/restore history
    History {
        /// Max changelog entries to display
        #[arg(long, default_value_t = 30)]
        limit: usize,
        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,
    },
    /// Seed deterministic v2-native mockup fixtures for vertical testing
    Seed {
        /// Seed a full preset dataset (e.g. demo)
        #[arg(long, value_enum)]
        preset: Option<SeedPreset>,
        /// Trigger an incremental scenario (e.g. midday-update, tag-stress)
        #[arg(long, value_enum)]
        scenario: Option<SeedScenario>,
        /// Number of consecutive briefing days to seed (demo preset)
        #[arg(long, default_value_t = 5)]
        days: usize,
        /// Target number of tags across all 5 namespaces
        #[arg(long, default_value_t = 40)]
        tags: usize,
        /// Logical date override (YYYY-MM-DD)
        #[arg(long)]
        date: Option<String>,
        /// Directory for Yarvis-managed sample markdown files
        #[arg(long)]
        docs_dir: Option<String>,
        /// Write real sample .md prep/deep-brief files to docs_dir
        #[arg(long)]
        write_sample_docs: bool,
        /// Clear existing rows before seeding (demo preset only)
        #[arg(long)]
        reset: bool,
        /// Output JSON report
        #[arg(long)]
        json: bool,
    },
    /// Purge briefing history older than Nd (e.g. 30d) or YYYY-MM-DD
    Purge {
        /// Retention cutoff: relative duration (e.g. 30d, 14d) or YYYY-MM-DD
        #[arg(long)]
        older_than: String,
        /// Keep still-open durable action items even if older than cutoff
        #[arg(long, default_value_t = true)]
        keep_open_actions: bool,
        /// Keep pending/unprocessed questions even if older than cutoff
        #[arg(long, default_value_t = true)]
        keep_unprocessed_questions: bool,
        /// Preview what would be deleted without modifying the DB
        #[arg(long)]
        dry_run: bool,
        /// Output JSON report
        #[arg(long)]
        json: bool,
    },
    /// Checkpoint WAL and vacuum SQLite to reclaim disk space
    Vacuum {
        /// Output JSON report
        #[arg(long)]
        json: bool,
    },
    /// Delete ALL briefing data while keeping Watchlist, VIP Slack, Rules & linked tags intact
    ResetData {
        /// Required safety confirmation flag
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Create an online WAL-safe SQLite backup (defaults to gzip-compressed ~/.yarvis/backups/yarvis-<ts>.db.gz)
    Backup {
        /// Optional destination path
        path: Option<String>,
        /// Write an uncompressed .db file instead of .db.gz
        #[arg(long)]
        no_compress: bool,
        #[arg(long)]
        json: bool,
    },
    /// List saved SQLite backups in ~/.yarvis/backups/
    Backups {
        #[arg(long)]
        json: bool,
    },
    /// Compress kept backups (.db -> .db.gz) and prune older backups using daily/weekly/monthly retention
    BackupsPrune {
        /// Keep newest backup per day for this many distinct days
        #[arg(long, default_value_t = 7)]
        keep_daily: usize,
        /// Keep newest backup per ISO week for this many distinct weeks
        #[arg(long, default_value_t = 4)]
        keep_weekly: usize,
        /// Keep newest backup per month for this many distinct months
        #[arg(long, default_value_t = 6)]
        keep_monthly: usize,
        /// Skip gzip-compressing kept uncompressed .db backups
        #[arg(long)]
        no_compress: bool,
        /// Preview what would be compressed/deleted without modifying files
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Restore SQLite from a backup file (.db or .db.gz; takes an automatic pre-restore safety snapshot first)
    Restore {
        /// Path to backup .db or .db.gz file
        path: String,
        /// Required safety confirmation flag
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum LogAction {
    /// Show recent entries from ~/.yarvis/logs/update-log.jsonl
    Tail {
        /// Maximum entries to return
        #[arg(long, default_value_t = 50)]
        limit: usize,
        /// Filter by source: mcp | calendar_sync | wal_watcher | cli | app
        #[arg(long)]
        source: Option<String>,
        /// Filter by category: write | read | sync | system | protocol
        #[arg(long)]
        category: Option<String>,
        /// Show only error entries
        #[arg(long)]
        errors_only: bool,
        /// Include low-level MCP protocol calls (initialize, tools/list, ping)
        #[arg(long)]
        include_protocol: bool,
        /// Free-text search across name, summary, session, args, error
        #[arg(long)]
        search: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Prune old entries or clear ~/.yarvis/logs/update-log.jsonl
    Prune {
        /// Delete entries older than N days
        #[arg(long)]
        older_than_days: Option<u32>,
        /// Keep only the newest N entries
        #[arg(long)]
        keep_last: Option<usize>,
        /// Clear the entire log file
        #[arg(long)]
        clear: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum TagsAction {
    /// List tags with per-day and total item counts
    List {
        /// Logical date (YYYY-MM-DD) for day counts (defaults to latest briefing day)
        #[arg(long)]
        date: Option<String>,
        /// Filter to a single namespace (deal, topic, person, category, custom)
        #[arg(long)]
        namespace: Option<String>,
        /// Include archived tags
        #[arg(long)]
        include_archived: bool,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Create or update a tag
    Add {
        /// Namespace: deal, topic, person, category, custom
        namespace: String,
        /// Stable slug (kebab-case)
        slug: String,
        /// Human-readable display label
        label: String,
        /// Optional hex color (e.g. #8aadf4)
        #[arg(long)]
        color: Option<String>,
        /// Pin this tag to the quick-access strip
        #[arg(long)]
        pinned: bool,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Pin a tag (e.g. deal:acme-corp or numeric id)
    Pin { spec: String },
    /// Unpin a tag
    Unpin { spec: String },
    /// Archive (hide) a tag
    Archive { spec: String },
    /// Unarchive (show) a tag
    Unarchive { spec: String },
    /// Permanently delete a tag (e.g. topic:old-tag or numeric id)
    Delete { spec: String },
}

#[derive(Subcommand, Debug)]
enum CalendarAction {
    /// Attach a live context update (e.g. Slack summary) to a calendar event
    AddUpdate {
        /// Numeric event id (alternative to --external-id)
        #[arg(long)]
        event_id: Option<i64>,
        /// Event external_id (e.g. ev-acme)
        #[arg(long)]
        external_id: Option<String>,
        /// Logical briefing date (YYYY-MM-DD, defaults to latest day)
        #[arg(long)]
        date: Option<String>,
        /// Source: slack, email, calendar, note
        #[arg(long, default_value = "slack")]
        source: String,
        /// Short title (e.g. #deal-acme-corp)
        #[arg(long)]
        title: String,
        /// Concise update summary
        #[arg(long)]
        summary: String,
        /// Optional deep link URL
        #[arg(long)]
        link: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum DocsAction {
    /// List registered managed & external Markdown documents
    List {
        /// Optional kind filter: prep, deep_brief, memory, note
        #[arg(long)]
        kind: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Register a managed or external Markdown document
    Register {
        /// Kind: prep, deep_brief, memory, note
        #[arg(long)]
        kind: String,
        /// Document title
        #[arg(long)]
        title: String,
        /// File path on disk
        #[arg(long)]
        path: String,
        /// Ownership: managed or external
        #[arg(long, default_value = "external")]
        ownership: String,
        /// Optional short summary
        #[arg(long)]
        summary: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Detect (and optionally remove) registered documents whose file is missing on disk
    PruneBroken {
        /// Preview missing documents without deleting rows
        #[arg(long)]
        dry_run: bool,
        /// Output JSON report
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum ActionsAction {
    /// List open durable action items
    List {
        #[arg(long)]
        json: bool,
    },
    /// Mark an action item done by id
    Done { id: i64 },
    /// Reopen a done/dismissed action item by id
    Reopen { id: i64 },
}

#[derive(Subcommand, Debug)]
enum QuestionsAction {
    /// List answered questions awaiting harness processing
    Answered {
        #[arg(long)]
        include_processed: bool,
        #[arg(long)]
        json: bool,
    },
    /// Answer a question by id
    Answer { id: i64, text: String },
    /// Mark an answered question processed by id
    Process { id: i64 },
    /// Permanently delete a question/answer by id
    Delete { id: i64 },
    /// Purge answered/processed questions older than Nd (e.g. 30d) or YYYY-MM-DD
    Purge {
        #[arg(long)]
        older_than: String,
        #[arg(long)]
        include_pending: bool,
    },
}

#[derive(Subcommand, Debug)]
enum TrackerAction {
    /// List configured executive ask trackers
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show counts, cursors & last run for a tracker (default: oli)
    Status {
        #[arg(default_value = "oli")]
        slug: String,
        #[arg(long)]
        json: bool,
    },
    /// Output recheck payload (identity, cursors, live asks, unseen notes, known_ids) for a tracker
    Recheck {
        #[arg(default_value = "oli")]
        slug: String,
        #[arg(long)]
        include_stale: bool,
        #[arg(long)]
        json: bool,
    },
    /// Export a single tracker's asks, triage, updates, people & runs to JSON
    Export {
        slug: String,
        #[arg(default_value = "~/.yarvis/tracker-backup.json")]
        path: String,
        #[arg(long)]
        json: bool,
    },
    /// Import asks/updates/people into a tracker from JSON bundle or legacy state/ dir
    Import {
        slug: String,
        path: String,
        #[arg(long)]
        json: bool,
    },
    /// Audit a tracker for asks missing ask_date, unresolved owner_group='other', or open with replies
    Audit {
        #[arg(default_value = "oli")]
        slug: String,
        #[arg(long)]
        json: bool,
    },
    /// List people referenced across trackers without a group assignment
    UnknownPeople {
        #[arg(long)]
        json: bool,
    },
    /// Assign a group to a person (corpdev|product|eng|sales|other|exec) & backfill asks
    SetPerson {
        name: String,
        group: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        basis: Option<String>,
    },
    /// Wipe ONLY a single tracker's asks, updates, runs & cursors (or pass 'all' to wipe all trackers)
    Reset {
        slug: String,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum InstructionsAction {
    /// List Claude instructions (default: all)
    List {
        /// Filter by status: pending | applied | dismissed | all
        #[arg(long)]
        status: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Add an instruction for Claude on a specific entity or globally
    Add {
        /// Instruction text for Claude
        instruction: String,
        /// Target entity type: calendar_event | email_item | slack_channel | slack_message | slack_dm | tracked_topic | action_item | global
        #[arg(long, default_value = "global")]
        entity_type: String,
        /// Optional target entity ID
        #[arg(long)]
        entity_id: Option<i64>,
        /// Optional human-readable entity title
        #[arg(long)]
        title: Option<String>,
        /// Scope: next_run (one-shot) | recurring (always)
        #[arg(long, default_value = "next_run")]
        scope: String,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Dismiss an instruction so Claude stops applying it
    Dismiss {
        /// Instruction ID
        id: i64,
    },
}

#[derive(Subcommand, Debug)]
enum SyncAction {
    /// Sync today + tomorrow Google Calendar events, clustered conflicts & local brief/prep links via gws
    Calendar {
        /// Logical date YYYY-MM-DD (default: today UTC)
        #[arg(long)]
        date: Option<String>,
        /// Active IANA timezone (e.g. Europe/Berlin)
        #[arg(long)]
        tz: Option<String>,
        /// Optional managed Markdown docs directory
        #[arg(long)]
        docs_dir: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Fetch reply-safe, noise-filtered, quote-stripped Gmail delta via gws
    Gmail {
        /// RFC 3339 lower bound (defaults to bootstrap email_since)
        #[arg(long)]
        since: Option<String>,
        /// Max kept threads to fetch bodies for
        #[arg(long, default_value_t = 25)]
        max_threads: usize,
        /// Optional managed Markdown docs directory
        #[arg(long)]
        docs_dir: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Zero-cost 2-hour gatekeeper: sync Calendar live and report whether waking an LLM is needed
    CheckDelta {
        /// Logical date YYYY-MM-DD
        #[arg(long)]
        date: Option<String>,
        /// Active IANA timezone
        #[arg(long)]
        tz: Option<String>,
        /// Optional managed Markdown docs directory
        #[arg(long)]
        docs_dir: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum FeedbackAction {
    /// List captured feedback items (default: all open/approved or filter by --status)
    List {
        /// Filter by status: new | approved | in_progress | shipped | dismissed | all
        #[arg(long)]
        status: Option<String>,
        /// Filter by kind: feature | bug | polish | idea | all
        #[arg(long)]
        kind: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Show full details & screen context for a single feedback item
    Show {
        /// Feedback item ID
        id: i64,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Update status (and optional resolution note) for a feedback item
    SetStatus {
        /// Feedback item ID
        id: i64,
        /// New status: new | approved | in_progress | shipped | dismissed
        status: String,
        /// Optional resolution note (e.g. PR link or decision)
        #[arg(long)]
        note: Option<String>,
        /// Output JSON
        #[arg(long)]
        json: bool,
    },
    /// Export feedback items as an agent-ready Markdown prompt block
    Export {
        /// Filter by status (default: approved)
        #[arg(long, default_value = "approved")]
        status: String,
        /// Optional kind filter
        #[arg(long)]
        kind: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum TopicsAction {
    /// List configured Tracked Topics
    List {
        #[arg(long)]
        all: bool,
        #[arg(long)]
        docs_dir: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Add or update a Tracked Topic
    Add {
        title: String,
        #[arg(long)]
        slug: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long, default_value = "daily")]
        cadence: String,
        #[arg(long, default_value = "managed")]
        ownership: String,
        #[arg(long)]
        doc_path: Option<String>,
        #[arg(long)]
        docs_dir: Option<String>,
    },
    /// Pause a Tracked Topic by id
    Pause { id: i64 },
    /// Resume a paused Tracked Topic by id
    Resume { id: i64 },
    /// Publish a structured update (and optional managed .md brief) to a Tracked Topic
    Update {
        /// Topic slug (e.g. eu-ai-act)
        slug: String,
        #[arg(long)]
        headline: String,
        #[arg(long)]
        delta: Option<String>,
        #[arg(long, default_value = "notable")]
        signal: String,
        #[arg(long = "bullet")]
        bullets: Vec<String>,
        #[arg(long)]
        markdown_file: Option<String>,
        #[arg(long)]
        docs_dir: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum ConfigAction {
    /// Export full SQLite config (Watchlist, VIP Slack, Rules & Tags) to portable JSON
    Export {
        /// Destination JSON path (e.g. ~/.yarvis/config-backup.json)
        path: String,
        #[arg(long)]
        json: bool,
    },
    /// Import a portable yarvis-config-v1 JSON file into SQLite
    Import {
        /// Source JSON path
        path: String,
        #[arg(long)]
        json: bool,
    },
    /// Import a legacy briefing_config.yaml into SQLite (idempotent)
    ImportYaml {
        /// Path to briefing_config.yaml (e.g. ~/claude-chats/src/daily/briefing_config.yaml)
        path: String,
        #[arg(long)]
        json: bool,
    },
    /// Show the current SQLite briefing configuration
    Show {
        #[arg(long)]
        include_inactive: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(ValueEnum, Clone, Debug)]
enum SeedPreset {
    Demo,
}

#[derive(ValueEnum, Clone, Debug)]
enum SeedScenario {
    MiddayUpdate,
    TagStress,
}

fn resolve_db_path(raw: Option<String>) -> PathBuf {
    match raw {
        Some(p) => expand_tilde(&p),
        None => default_db_path(),
    }
}

fn resolve_docs_dir(raw: Option<String>) -> PathBuf {
    match raw {
        Some(p) => expand_tilde(&p),
        None => default_managed_docs_dir(),
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let db_path = resolve_db_path(cli.db);

    match cli.command {
        Commands::Mcp { docs_dir } => {
            let docs = docs_dir.map(|d| expand_tilde(&d));
            yarvis_mcp::run_stdio_server(&db_path, docs.as_deref())?;
        }
        Commands::Review {
            days,
            from,
            to,
            docs_dir,
            json,
        } => {
            let conn = open_and_migrate(&db_path)?;
            let docs = resolve_docs_dir(docs_dir);
            let to_str = to.unwrap_or_else(today_utc_date);
            let from_str = match from {
                Some(f) => f,
                None => {
                    let end = chrono::NaiveDate::parse_from_str(&to_str, "%Y-%m-%d")?;
                    let span = days.max(1) - 1;
                    (end - chrono::Duration::days(span))
                        .format("%Y-%m-%d")
                        .to_string()
                }
            };
            let sum = get_period_summary(&conn, &docs, &from_str, &to_str, &[])?;
            if json {
                println!("{}", serde_json::to_string_pretty(&sum)?);
            } else {
                let hrs = sum.stats.total_meeting_minutes as f64 / 60.0;
                println!("Review {} .. {} ({} briefed days)", sum.from_date, sum.to_date, sum.stats.days_covered);
                println!(
                    "Meetings:  {} ({:.1}h, {} external) | Conflicts open: {}",
                    sum.stats.total_meetings, hrs, sum.stats.external_meetings, sum.stats.conflicts_unresolved
                );
                println!(
                    "Actions:   {} completed | {} open carryover | Questions answered: {}",
                    sum.stats.actions_completed, sum.stats.actions_open_carryover, sum.stats.questions_answered
                );
                println!("Deltas:    {} watchlist updates", sum.stats.topic_deltas_count);
                if !sum.by_tag.is_empty() {
                    println!("\nTop Deals / Projects / Topics:");
                    for row in sum.by_tag.iter().take(8) {
                        println!(
                            "  {:<26} {:>2} mtgs ({:>4.1}h)  open={}  done={}  deltas={}",
                            format!("{}:{}", row.namespace, row.slug),
                            row.meeting_count,
                            row.meeting_minutes as f64 / 60.0,
                            row.open_actions,
                            row.completed_actions,
                            row.topic_deltas
                        );
                    }
                }
            }
        }
        Commands::Config { action } => {
            let conn = open_and_migrate(&db_path)?;
            let docs = default_managed_docs_dir();
            match action {
                ConfigAction::Export { path, json } => {
                    let rep = export_config_json(&conn, &docs, &path)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "Exported config to {} (watchlist={}, vip_channels={}, tags={})",
                            rep.export_path, rep.watchlist_count, rep.vip_channels_count, rep.tags_count
                        );
                    }
                }
                ConfigAction::Import { path, json } => {
                    let rep = import_config_json(&conn, &docs, &path)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "Imported config from {} (watchlist={}, vip_channels={}, tags={})",
                            rep.source_path, rep.watchlist_imported, rep.vip_channels_imported, rep.tags_imported
                        );
                    }
                }
                ConfigAction::ImportYaml { path, json } => {
                    let rep = import_briefing_config_yaml(&conn, None, &path)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "Imported {} -> watchlist={}, vip_channels={}, intel_categories={}, email_patterns={}",
                            rep.source_path,
                            rep.watchlist_imported,
                            rep.vip_channels_imported,
                            rep.intel_categories_imported,
                            rep.email_patterns_imported,
                        );
                    }
                }
                ConfigAction::Show {
                    include_inactive,
                    json,
                } => {
                    let docs = default_managed_docs_dir();
                    let cfg = get_harness_config(&conn, &docs, !include_inactive)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&cfg)?);
                    } else {
                        println!(
                            "User:      {} <{}> ({}, {})",
                            cfg.user_profile.name,
                            cfg.user_profile.email,
                            cfg.user_profile.role,
                            cfg.user_profile.company
                        );
                        println!(
                            "Lookbacks: email={}h slack={}h intel={}d",
                            cfg.briefing_schedule.email_lookback_hours,
                            cfg.briefing_schedule.slack_lookback_hours,
                            cfg.briefing_schedule.intelligence_lookback_days
                        );
                        println!(
                            "Watchlist: {} total ({} deals, {} projects/topics, {} with living briefs)",
                            cfg.watchlist.len(),
                            cfg.watchlist.iter().filter(|w| w.kind == "deal").count(),
                            cfg.watchlist.iter().filter(|w| w.kind != "deal").count(),
                            cfg.watchlist.iter().filter(|w| w.generate_brief).count(),
                        );
                        println!("VIP Slack: {} channel/pattern rules", cfg.vip_slack_channels.len());
                        println!("Intel cat: {} categories", cfg.intel_search_categories.len());
                        println!("Auto-file: {} email patterns", cfg.email_auto_file_patterns.len());
                    }
                }
            }
        }
        Commands::Topics { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                TopicsAction::List {
                    all,
                    docs_dir,
                    json,
                } => {
                    let docs = resolve_docs_dir(docs_dir);
                    let items = list_tracked_topics(&conn, &docs, !all, false, None, &[])?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&items)?);
                    } else if items.is_empty() {
                        println!("No watchlist items configured.");
                    } else {
                        for t in &items {
                            let state = if t.active { "active" } else { "paused" };
                            let brief = if t.generate_brief {
                                if t.doc_exists { "brief:ok" } else { "brief:new" }
                            } else {
                                "routing-only"
                            };
                            println!(
                                "{:>3}  [{:<6}] {:<7} {:<28} ({:<12}, {} kw, {} upd)  {}",
                                t.id,
                                state,
                                t.kind,
                                t.slug,
                                brief,
                                t.keywords.len(),
                                t.update_count,
                                t.title
                            );
                        }
                    }
                }
                TopicsAction::Add {
                    title,
                    slug,
                    description,
                    prompt,
                    cadence,
                    ownership,
                    doc_path,
                    docs_dir,
                } => {
                    let docs = resolve_docs_dir(docs_dir);
                    let rec = upsert_tracked_topic(
                        &conn,
                        &docs,
                        &UpsertTrackedTopicInput {
                            slug,
                            title,
                            kind: Some("topic".into()),
                            description,
                            tracking_prompt: prompt,
                            cadence: Some(cadence),
                            active: Some(true),
                            generate_brief: Some(true),
                            doc_ownership: Some(ownership),
                            doc_path_override: doc_path,
                            ..Default::default()
                        },
                    )?;
                    println!(
                        "Saved topic #{} [{}] ({}) -> {}",
                        rec.id, rec.slug, rec.cadence, rec.resolved_doc_path
                    );
                }
                TopicsAction::Pause { id } => {
                    let docs = default_managed_docs_dir();
                    let rec = set_topic_active(&conn, &docs, id, false)?;
                    println!("Paused topic #{} ({})", rec.id, rec.slug);
                }
                TopicsAction::Resume { id } => {
                    let docs = default_managed_docs_dir();
                    let rec = set_topic_active(&conn, &docs, id, true)?;
                    println!("Resumed topic #{} ({})", rec.id, rec.slug);
                }
                TopicsAction::Update {
                    slug,
                    headline,
                    delta,
                    signal,
                    bullets,
                    markdown_file,
                    docs_dir,
                } => {
                    let docs = resolve_docs_dir(docs_dir);
                    let long_markdown = match markdown_file {
                        Some(p) => Some(std::fs::read_to_string(expand_tilde(&p))?),
                        None => None,
                    };
                    let rec = upsert_topic_update(
                        &conn,
                        &docs,
                        &UpsertTopicUpdateInput {
                            topic_slug: slug,
                            date: None,
                            headline,
                            delta_note: delta,
                            bullets: if bullets.is_empty() { None } else { Some(bullets) },
                            signal_level: Some(signal),
                            sources: None,
                            long_markdown,
                            run_id: None,
                            created_at: None,
                        },
                    )?;
                    println!(
                        "Updated topic [{}] ({} total updates, doc_exists={})",
                        rec.slug, rec.update_count, rec.doc_exists
                    );
                }
            }
        }
        Commands::Search {
            query,
            date,
            limit,
            json,
        } => {
            let conn = open_and_migrate(&db_path)?;
            let hits = search_fts(&conn, &query, date.as_deref(), limit)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&hits)?);
            } else if hits.is_empty() {
                println!("No matches for '{query}'.");
            } else {
                for h in &hits {
                    println!(
                        "[{:<14}] {} ({})",
                        h.entity_type, h.title, h.subtitle
                    );
                }
            }
        }
        Commands::Actions { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                ActionsAction::List { json } => {
                    let items = list_open_actions(&conn)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&items)?);
                    } else if items.is_empty() {
                        println!("No open action items.");
                    } else {
                        for a in &items {
                            println!(
                                "{:>3}  [{:<8}] {:<10} {} (since {})",
                                a.id, a.urgency, a.source, a.title, a.first_seen_date
                            );
                        }
                    }
                }
                ActionsAction::Done { id } => {
                    let a = set_action_status(&conn, id, "done")?;
                    println!("Marked action #{} done: {}", a.id, a.title);
                }
                ActionsAction::Reopen { id } => {
                    let a = set_action_status(&conn, id, "open")?;
                    println!("Reopened action #{}: {}", a.id, a.title);
                }
            }
        }
        Commands::Questions { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                QuestionsAction::Answered {
                    include_processed,
                    json,
                } => {
                    let items = list_answered_questions(&conn, include_processed)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&items)?);
                    } else if items.is_empty() {
                        println!("No answered questions.");
                    } else {
                        for q in &items {
                            println!(
                                "{:>3}  [{:<9}] {} -> {}",
                                q.id,
                                q.status,
                                q.title,
                                q.answer.as_deref().unwrap_or("")
                            );
                        }
                    }
                }
                QuestionsAction::Answer { id, text } => {
                    let q = answer_question(&conn, id, &text)?;
                    println!("Updated question #{} [{}]: {}", q.id, q.status, q.title);
                }
                QuestionsAction::Process { id } => {
                    let q = mark_question_processed(&conn, id)?;
                    println!("Marked question #{} processed: {}", q.id, q.title);
                }
                QuestionsAction::Delete { id } => {
                    delete_question(&conn, id)?;
                    println!("Deleted question #{id}");
                }
                QuestionsAction::Purge {
                    older_than,
                    include_pending,
                } => {
                    let removed = purge_old_questions(&conn, &older_than, include_pending)?;
                    println!("Purged {removed} question(s) older than {older_than}");
                }
            }
        }
        Commands::Calendar { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                CalendarAction::AddUpdate {
                    event_id,
                    external_id,
                    date,
                    source,
                    title,
                    summary,
                    link,
                    json,
                } => {
                    let upd = add_event_update(
                        &conn,
                        &AddEventUpdateInput {
                            event_id,
                            date,
                            event_external_id: external_id,
                            run_id: None,
                            source,
                            title,
                            summary,
                            link_url: link,
                            created_at: None,
                        },
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&upd)?);
                    } else {
                        println!(
                            "Added update #{} to event #{} [{}] at {}",
                            upd.id, upd.event_id, upd.source, upd.created_at
                        );
                    }
                }
            }
        }
        Commands::Docs { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                DocsAction::List { kind, json } => {
                    let docs = list_documents(&conn, kind.as_deref())?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&docs)?);
                    } else if docs.is_empty() {
                        println!("No registered documents.");
                    } else {
                        for d in &docs {
                            let ok = if d.exists { "ok" } else { "MISSING" };
                            println!(
                                "{:>3}  [{:<10}] ({:<8}) {:<7}  {}  -> {}",
                                d.id, d.kind, d.ownership, ok, d.title, d.path
                            );
                        }
                    }
                }
                DocsAction::Register {
                    kind,
                    title,
                    path,
                    ownership,
                    summary,
                    json,
                } => {
                    let doc = register_document(
                        &conn,
                        &RegisterDocumentInput {
                            kind,
                            title,
                            path,
                            ownership,
                            summary,
                        },
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&doc)?);
                    } else {
                        println!(
                            "Registered doc #{} [{} / {}] {} (exists={})",
                            doc.id, doc.kind, doc.ownership, doc.path, doc.exists
                        );
                    }
                }
                DocsAction::PruneBroken { dry_run, json } => {
                    let rep = prune_broken_docs(&conn, dry_run)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else if rep.broken_found == 0 {
                        println!("All registered documents exist on disk.");
                    } else {
                        for b in &rep.broken {
                            println!(
                                "  MISSING #{:<3} [{} / {}] {} -> {}",
                                b.id, b.kind, b.ownership, b.title, b.path
                            );
                        }
                        if dry_run {
                            println!(
                                "Dry run: {} broken document(s) found (re-run without --dry-run to prune).",
                                rep.broken_found
                            );
                        } else {
                            println!("Pruned {} broken document row(s).", rep.pruned_count);
                        }
                    }
                }
            }
        }
        Commands::Tags { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                TagsAction::List {
                    date,
                    namespace,
                    include_archived,
                    json,
                } => {
                    let tags = list_tags(
                        &conn,
                        date.as_deref(),
                        namespace.as_deref(),
                        include_archived,
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&tags)?);
                    } else if tags.is_empty() {
                        println!("No tags found.");
                    } else {
                        for t in &tags {
                            let pin = if t.pinned { "*" } else { " " };
                            let arch = if t.archived { " [archived]" } else { "" };
                            println!(
                                "{pin} {:>3}  {:<32} {:<24} day={:<3} total={}{arch}",
                                t.id,
                                format!("{}:{}", t.namespace, t.slug),
                                t.label,
                                t.day_item_count,
                                t.total_item_count,
                            );
                        }
                        println!("Total: {} tag(s)", tags.len());
                    }
                }
                TagsAction::Add {
                    namespace,
                    slug,
                    label,
                    color,
                    pinned,
                    json,
                } => {
                    let tag = upsert_tag(
                        &conn,
                        &UpsertTagInput {
                            namespace,
                            slug,
                            label,
                            color,
                            metadata_json: None,
                            pinned: if pinned { Some(true) } else { None },
                        },
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&tag)?);
                    } else {
                        println!(
                            "Upserted tag #{} {}:{} ({})",
                            tag.id, tag.namespace, tag.slug, tag.label
                        );
                    }
                }
                TagsAction::Pin { spec } => {
                    let t = resolve_tag_spec(&conn, &spec)?;
                    let updated = set_tag_pinned(&conn, t.id, true)?;
                    println!("Pinned {}:{}", updated.namespace, updated.slug);
                }
                TagsAction::Unpin { spec } => {
                    let t = resolve_tag_spec(&conn, &spec)?;
                    let updated = set_tag_pinned(&conn, t.id, false)?;
                    println!("Unpinned {}:{}", updated.namespace, updated.slug);
                }
                TagsAction::Archive { spec } => {
                    let t = resolve_tag_spec(&conn, &spec)?;
                    let updated = set_tag_archived(&conn, t.id, true)?;
                    println!("Archived {}:{}", updated.namespace, updated.slug);
                }
                TagsAction::Unarchive { spec } => {
                    let t = resolve_tag_spec(&conn, &spec)?;
                    let updated = set_tag_archived(&conn, t.id, false)?;
                    println!("Unarchived {}:{}", updated.namespace, updated.slug);
                }
                TagsAction::Delete { spec } => {
                    let t = resolve_tag_spec(&conn, &spec)?;
                    delete_tag(&conn, t.id)?;
                    println!("Deleted tag #{} {}:{}", t.id, t.namespace, t.slug);
                }
            }
        }
        Commands::Db { action } => match action {
            DbAction::Init => {
                let conn = open_and_migrate(&db_path)?;
                let st = db_status(&conn, &db_path)?;
                println!(
                    "Initialized {} (journal={}, schema=v{})",
                    st.db_path, st.journal_mode, st.schema_version
                );
            }
            DbAction::Migrate => {
                let conn = open_db(&db_path)?;
                let version = migrate(&conn)?;
                println!(
                    "Database {} migrated to schema v{}",
                    db_path.display(),
                    version
                );
            }
            DbAction::Status { json } => {
                let conn = open_and_migrate(&db_path)?;
                let st = db_status(&conn, &db_path)?;
                let meta = get_db_metadata(&conn)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "status": st,
                            "metadata": meta,
                        }))?
                    );
                } else {
                    println!("DB:        {}", st.db_path);
                    println!(
                        "Journal:   {} (schema v{}, app {})",
                        st.journal_mode,
                        st.schema_version,
                        meta.get("app_version").map(String::as_str).unwrap_or("unknown")
                    );
                    println!("Size:      {} bytes", st.file_size_bytes);
                    println!(
                        "Latest:    {} (last run: {})",
                        st.latest_date.as_deref().unwrap_or("none"),
                        st.latest_run_at.as_deref().unwrap_or("none")
                    );
                    println!(
                        "Domains:   dashboard=v{} trackers=v{} feedback=v{}",
                        meta.get("domain_version.dashboard").map(String::as_str).unwrap_or("?"),
                        meta.get("domain_version.trackers").map(String::as_str).unwrap_or("?"),
                        meta.get("domain_version.feedback").map(String::as_str).unwrap_or("?")
                    );
                    println!(
                        "Rows:      days={} runs={} tags={} events={} updates={} deep_briefs={} actions={} questions={} emails={} slack={} intel={} docs={}",
                        st.counts.days,
                        st.counts.runs,
                        st.counts.tags,
                        st.counts.calendar_events,
                        st.counts.event_updates,
                        st.counts.deep_briefs,
                        st.counts.action_items,
                        st.counts.questions,
                        st.counts.email_items,
                        st.counts.slack_channels,
                        st.counts.intel_items,
                        st.counts.documents,
                    );
                }
            }
            DbAction::History { limit, json } => {
                let conn = open_and_migrate(&db_path)?;
                let meta = get_db_metadata(&conn)?;
                let log = list_schema_changelog(&conn, limit)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "metadata": meta,
                            "changelog": log,
                        }))?
                    );
                } else {
                    println!("=== DB Metadata ===");
                    for (k, v) in &meta {
                        println!("  {:<26} {}", k, v);
                    }
                    println!("\n=== Schema Changelog (latest {}) ===", log.len());
                    for e in &log {
                        println!(
                            "  v{:<3} [{:<15}] ({:<9} / app {}) {} — {}",
                            e.schema_version, e.event_kind, e.domain, e.app_version, e.applied_at, e.summary
                        );
                    }
                }
            }
            DbAction::Seed {
                preset,
                scenario,
                days,
                tags,
                date,
                docs_dir,
                write_sample_docs,
                reset,
                json,
            } => {
                let conn = open_and_migrate(&db_path)?;
                let docs = resolve_docs_dir(docs_dir);

                let report = match (preset, scenario) {
                    (Some(SeedPreset::Demo), None) => seed_demo(
                        &conn,
                        &docs,
                        &SeedDemoOpts {
                            days,
                            tags,
                            write_sample_docs,
                            reset,
                            anchor_date: date,
                        },
                    )?,
                    (None, Some(SeedScenario::MiddayUpdate)) => {
                        seed_midday_update(&conn, date.as_deref())?
                    }
                    (None, Some(SeedScenario::TagStress)) => {
                        let count = if tags == 40 { 80 } else { tags };
                        seed_tag_stress(&conn, count)?
                    }
                    (None, None) => {
                        return Err(
                            "Specify either --preset demo or --scenario midday-update|tag-stress"
                                .into(),
                        );
                    }
                    (Some(_), Some(_)) => {
                        return Err("Specify either --preset or --scenario, not both".into());
                    }
                };

                if json {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    println!(
                        "Seeded [{}] into {} — dates={:?}, tags={}, events={}, updates={}, docs_written={}",
                        report.scenario,
                        db_path.display(),
                        report.dates_seeded,
                        report.tags_ensured,
                        report.events_inserted,
                        report.updates_inserted,
                        report.docs_written,
                    );
                }
            }
            DbAction::Purge {
                older_than,
                keep_open_actions,
                keep_unprocessed_questions,
                dry_run,
                json,
            } => {
                let conn = open_and_migrate(&db_path)?;
                let rep = purge_old_data(
                    &conn,
                    &PurgeOptions {
                        older_than,
                        keep_open_actions,
                        keep_unprocessed_questions,
                        dry_run,
                    },
                )?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    let prefix = if rep.dry_run { "Dry run — would purge" } else { "Purged" };
                    println!(
                        "{prefix} data older than {}: days={}, topic_updates={}, actions={}, questions={}",
                        rep.cutoff_date,
                        rep.days_deleted,
                        rep.topic_updates_deleted,
                        rep.actions_deleted,
                        rep.questions_deleted,
                    );
                }
            }
            DbAction::Vacuum { json } => {
                let conn = open_and_migrate(&db_path)?;
                let rep = vacuum_db(&conn, &db_path)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    println!(
                        "Vacuumed {}: {} -> {} bytes (reclaimed {} bytes)",
                        rep.db_path, rep.size_before_bytes, rep.size_after_bytes, rep.bytes_reclaimed
                    );
                }
            }
            DbAction::ResetData { yes, json } => {
                if !yes {
                    return Err("Refusing to wipe briefing data without --yes".into());
                }
                let conn = open_and_migrate(&db_path)?;
                let rep = reset_briefing_data(&conn)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    println!(
                        "Cleared briefing data (days={}, actions={}, questions={}, deltas={}, deep_briefs={}, unlinked_tags={}). Preserved watchlist={} & vip_channels={}.",
                        rep.days_deleted,
                        rep.actions_deleted,
                        rep.questions_deleted,
                        rep.topic_updates_deleted,
                        rep.deep_briefs_deleted,
                        rep.unlinked_tags_deleted,
                        rep.watchlist_preserved,
                        rep.vip_channels_preserved
                    );
                }
            }
            DbAction::Backup {
                path,
                no_compress,
                json,
            } => {
                let conn = open_and_migrate(&db_path)?;
                let target = path.map(|p| expand_tilde(&p));
                let rep = backup_db_with_options(&conn, &db_path, target.as_deref(), !no_compress)?;
                record_event_for_db(
                    &db_path,
                    &ActivityLogEvent {
                        id: new_event_id(),
                        ts: now_utc_millis(),
                        session_id: new_session_id("cli"),
                        source: "cli".into(),
                        client: Some("yarvis-cli".into()),
                        kind: "maintenance".into(),
                        name: "db_backup".into(),
                        category: "system".into(),
                        status: "ok".into(),
                        duration_ms: None,
                        summary: Some(format!(
                            "Backup created: {} ({} bytes{})",
                            rep.backup_path,
                            rep.size_bytes,
                            if rep.compressed { ", gzip" } else { "" }
                        )),
                        args: Some(serde_json::json!({
                            "compressed": rep.compressed,
                            "schema_version": rep.schema_version
                        })),
                        error: None,
                    },
                );
                if json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    println!(
                        "Backed up to {} ({} bytes{})",
                        rep.backup_path,
                        rep.size_bytes,
                        if rep.compressed { ", gzip" } else { "" }
                    );
                }
            }
            DbAction::Backups { json } => {
                let items = list_backups(&db_path)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&items)?);
                } else if items.is_empty() {
                    println!("No backups found.");
                } else {
                    for b in &items {
                        let flags = match (b.compressed, b.locked) {
                            (true, true) => "[gz,LOCKED]",
                            (true, false) => "[gz]       ",
                            (false, true) => "[LOCKED]   ",
                            (false, false) => "[raw]      ",
                        };
                        println!(
                            "{}  {:>9} B  {}  {}",
                            b.modified_at, b.size_bytes, flags, b.path
                        );
                    }
                }
            }
            DbAction::BackupsPrune {
                keep_daily,
                keep_weekly,
                keep_monthly,
                no_compress,
                dry_run,
                json,
            } => {
                let policy = BackupRetentionPolicy {
                    keep_daily,
                    keep_weekly,
                    keep_monthly,
                    compress_kept: !no_compress,
                };
                let rep = run_backup_maintenance(&db_path, &policy, dry_run)?;
                if !dry_run {
                    record_event_for_db(
                        &db_path,
                        &ActivityLogEvent {
                            id: new_event_id(),
                            ts: now_utc_millis(),
                            session_id: new_session_id("cli"),
                            source: "cli".into(),
                            client: Some("yarvis-cli".into()),
                            kind: "maintenance".into(),
                            name: "db_backups_prune".into(),
                            category: "system".into(),
                            status: "ok".into(),
                            duration_ms: None,
                            summary: Some(format!(
                                "Pruned backups: compressed {}, deleted {}, kept {} ({} bytes saved)",
                                rep.compressed_count,
                                rep.deleted_count,
                                rep.kept_count,
                                rep.bytes_saved
                            )),
                            args: Some(serde_json::to_value(&policy).unwrap_or_default()),
                            error: None,
                        },
                    );
                }
                if json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    let prefix = if dry_run { "[DRY RUN] " } else { "" };
                    println!(
                        "{}Backups: {} -> {} kept ({} compressed, {} deleted, {} locked; {} bytes saved)",
                        prefix,
                        rep.total_before,
                        rep.kept_count,
                        rep.compressed_count,
                        rep.deleted_count,
                        rep.locked_count,
                        rep.bytes_saved
                    );
                    for item in &rep.items {
                        println!(
                            "  [{:<8}] {:>9} B  {}  ({})",
                            item.action,
                            item.size_bytes,
                            item.filename,
                            item.reasons.join(", ")
                        );
                    }
                }
            }
            DbAction::Restore { path, yes, json } => {
                if !yes {
                    return Err("Refusing to overwrite live DB without --yes".into());
                }
                let rep = restore_db(&db_path, &path)?;
                record_event_for_db(
                    &db_path,
                    &ActivityLogEvent {
                        id: new_event_id(),
                        ts: now_utc_millis(),
                        session_id: new_session_id("cli"),
                        source: "cli".into(),
                        client: Some("yarvis-cli".into()),
                        kind: "maintenance".into(),
                        name: "db_restore".into(),
                        category: "system".into(),
                        status: "ok".into(),
                        duration_ms: None,
                        summary: Some(format!(
                            "Restored DB from {} (schema v{})",
                            rep.restored_from, rep.schema_version
                        )),
                        args: Some(serde_json::json!({
                            "restored_from": rep.restored_from,
                            "schema_version": rep.schema_version,
                            "migrated_steps": rep.migrated_steps
                        })),
                        error: None,
                    },
                );
                if json {
                    println!("{}", serde_json::to_string_pretty(&rep)?);
                } else {
                    println!(
                        "Restored {} (schema v{}; safety snapshot: {})",
                        rep.restored_from,
                        rep.schema_version,
                        rep.safety_backup_path.as_deref().unwrap_or("none")
                    );
                }
            }
        },
        Commands::Log { action } => {
            let log_path = default_activity_log_path_for_db(&db_path);
            match action {
                LogAction::Tail {
                    limit,
                    source,
                    category,
                    errors_only,
                    include_protocol,
                    search,
                    json,
                } => {
                    let res = query_activity_log(
                        &log_path,
                        &ActivityLogQuery {
                            source,
                            category,
                            status: if errors_only { Some("error".into()) } else { None },
                            session_id: None,
                            search,
                            hide_protocol: !include_protocol,
                            limit: Some(limit),
                        },
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&res)?);
                    } else if res.entries.is_empty() {
                        println!("No matching log entries in {}", res.stats.log_path);
                    } else {
                        for e in res.entries.iter().rev() {
                            let dur = e
                                .duration_ms
                                .map(|ms| format!(" {ms}ms"))
                                .unwrap_or_default();
                            let detail = e
                                .error
                                .as_deref()
                                .or(e.summary.as_deref())
                                .unwrap_or("");
                            println!(
                                "{} [{:<13}] [{:<6}] [{:<5}] {}{}  {}",
                                e.ts, e.source, e.category, e.status, e.name, dur, detail
                            );
                        }
                    }
                }
                LogAction::Prune {
                    older_than_days,
                    keep_last,
                    clear,
                    json,
                } => {
                    if !clear && older_than_days.is_none() && keep_last.is_none() {
                        return Err(
                            "Specify --older-than-days <N>, --keep-last <N>, or --clear".into(),
                        );
                    }
                    let rep = prune_activity_log(
                        &log_path,
                        &PruneLogOptions {
                            older_than_days,
                            keep_last_entries: keep_last,
                            clear_all: clear,
                        },
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "Pruned {}: removed {} entries ({} -> {} remaining, {} -> {} bytes)",
                            rep.log_path,
                            rep.entries_removed,
                            rep.entries_before,
                            rep.entries_after,
                            rep.bytes_before,
                            rep.bytes_after
                        );
                    }
                }
            }
        }
        Commands::Feedback { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                FeedbackAction::List { status, kind, json } => {
                    let items = list_feedback(&conn, status.as_deref(), kind.as_deref(), None)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&items)?);
                    } else if items.is_empty() {
                        println!("No matching feedback items.");
                    } else {
                        for item in items {
                            println!(
                                "#{:<4} [{:<11}] [{:<7}] [{:<6}] {}  ({})",
                                item.id, item.status, item.kind, item.priority, item.title, item.route
                            );
                        }
                    }
                }
                FeedbackAction::Show { id, json } => {
                    let Some(item) = get_feedback(&conn, id)? else {
                        return Err(format!("Feedback item #{id} not found").into());
                    };
                    if json {
                        println!("{}", serde_json::to_string_pretty(&item)?);
                    } else {
                        println!("#{} [{} · {} · {}] {}", item.id, item.kind, item.priority, item.status, item.title);
                        println!("Route:      {}", item.route);
                        println!("Captured:   {} (app v{})", item.created_at, item.app_version);
                        if !item.notes.is_empty() {
                            println!("Notes:      {}", item.notes);
                        }
                        if !item.context_json.is_empty() && item.context_json != "{}" {
                            println!("Context:    {}", item.context_json);
                        }
                        if let Some(shot) = item.screenshot_path {
                            println!("Screenshot: {shot}");
                        }
                        if !item.resolution_note.is_empty() {
                            println!("Resolution: {}", item.resolution_note);
                        }
                    }
                }
                FeedbackAction::SetStatus { id, status, note, json } => {
                    let updated = update_feedback(
                        &conn,
                        id,
                        &UpdateFeedbackInput {
                            status: Some(status),
                            resolution_note: note,
                            ..Default::default()
                        },
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&updated)?);
                    } else {
                        println!("#{} → {} ({})", updated.id, updated.status, updated.title);
                    }
                }
                FeedbackAction::Export { status, kind } => {
                    let md = export_feedback_markdown(&conn, Some(&status), kind.as_deref())?;
                    print!("{md}");
                }
            }
        }
        Commands::Doctor {
            live,
            sessions,
            docs_dir,
            json,
        } => {
            let docs_path = docs_dir
                .as_deref()
                .map(expand_tilde)
                .unwrap_or_else(default_managed_docs_dir);
            let include_sessions = sessions.is_some();
            let rep = run_doctor_with_sessions(
                &db_path,
                &docs_path,
                live,
                include_sessions,
                sessions.unwrap_or(5),
            );
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Yarvis Doctor (binary v{}, expected skill v{})\n",
                    rep.binary_version, rep.expected_skill_version
                );
                for c in &rep.checks {
                    let badge = match c.status {
                        CheckStatus::Ok => "[OK]  ",
                        CheckStatus::Warn => "[WARN]",
                        CheckStatus::Fail => "[FAIL]",
                    };
                    println!("{badge} {:<34} {}", c.name, c.summary);
                    if let Some(ref hint) = c.fix_hint {
                        println!("       -> Fix: {hint}");
                    }
                }
                if let Some(ref sd) = rep.session_diagnostics {
                    println!("\nRecent Cowork Sessions ({} analyzed):", sd.sessions_analyzed);
                    for s in &sd.sessions {
                        println!(
                            "  {}  {}  skill=v{}  subs={}  errs={}  compacts={}  payload={}KB",
                            s.session_id,
                            &s.modified_at[..s.modified_at.len().min(19)],
                            s.skill_version.as_deref().unwrap_or("?"),
                            s.subagents.len(),
                            s.error_count,
                            s.compactions,
                            s.tool_payload_kb
                        );
                        for f in &s.findings {
                            println!("     - {f}");
                        }
                    }
                    if !sd.recommendations.is_empty() {
                        println!("\nRecommendations:");
                        for r in &sd.recommendations {
                            println!("  * {r}");
                        }
                    }
                }
            }
            if rep.overall == CheckStatus::Fail {
                return Err("One or more doctor checks failed".into());
            }
        }
        Commands::Instructions { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                InstructionsAction::List { status, json } => {
                    let items = list_instructions(&conn, None, None, status.as_deref())?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&items)?);
                    } else if items.is_empty() {
                        println!("No matching Claude instructions.");
                    } else {
                        for it in items {
                            println!(
                                "#{:<3} [{:<9}] [{:<9}] ({}{}) {}",
                                it.id,
                                it.status,
                                it.scope,
                                it.entity_type,
                                if it.entity_title.is_empty() {
                                    String::new()
                                } else {
                                    format!(": {}", it.entity_title)
                                },
                                it.instruction
                            );
                        }
                    }
                }
                InstructionsAction::Add {
                    instruction,
                    entity_type,
                    entity_id,
                    title,
                    scope,
                    json,
                } => {
                    let created = create_instruction(
                        &conn,
                        &CreateInstructionInput {
                            entity_type,
                            entity_id,
                            entity_title: title,
                            date: None,
                            instruction,
                            scope: Some(scope),
                        },
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&created)?);
                    } else {
                        println!(
                            "Added instruction #{} [{}] ({})",
                            created.id, created.scope, created.entity_type
                        );
                    }
                }
                InstructionsAction::Dismiss { id } => {
                    let updated = dismiss_instruction(&conn, id)?;
                    println!("#{} → {} ({})", updated.id, updated.status, updated.instruction);
                }
            }
        }
        Commands::Sync { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                SyncAction::Calendar { date, tz, docs_dir, json } => {
                    let docs_path = docs_dir
                        .as_deref()
                        .map(expand_tilde)
                        .unwrap_or_else(default_managed_docs_dir);
                    let rep = sync_calendar_gws(&conn, &docs_path, date.as_deref(), tz.as_deref())?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "Calendar synced ({} & {}, {}): {} events ({} today, {} tomorrow; {} skipped), {} conflicts, {} events matched local briefs",
                            rep.today,
                            rep.tomorrow,
                            rep.active_timezone,
                            rep.events_synced,
                            rep.today_count,
                            rep.tomorrow_count,
                            rep.events_skipped,
                            rep.conflicts_detected,
                            rep.brief_matches.matched_events.len()
                        );
                    }
                }
                SyncAction::Gmail { since, max_threads, docs_dir, json } => {
                    let docs_path = docs_dir
                        .as_deref()
                        .map(expand_tilde)
                        .unwrap_or_else(default_managed_docs_dir);
                    let rep = fetch_gmail_delta_gws(
                        &conn,
                        &docs_path,
                        since.as_deref(),
                        max_threads,
                        &[],
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "Gmail delta since {}: {} kept ({} noise skipped, {} unchanged skipped, {} total threads checked)",
                            rep.since,
                            rep.kept_count,
                            rep.skipped_noise,
                            rep.skipped_unchanged,
                            rep.unique_threads_checked
                        );
                        for t in &rep.threads {
                            println!(
                                "  [{}] {} | {} ({})",
                                t.reason,
                                t.received_at,
                                t.subject,
                                t.sender
                            );
                        }
                    }
                }
                SyncAction::CheckDelta { date, tz, docs_dir, json } => {
                    let docs_path = docs_dir
                        .as_deref()
                        .map(expand_tilde)
                        .unwrap_or_else(default_managed_docs_dir);
                    let rep = check_delta_gws(&conn, &docs_path, date.as_deref(), tz.as_deref())?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!("{}", rep.summary);
                    }
                }
            }
        }
        Commands::Tracker { action } => {
            let conn = open_and_migrate(&db_path)?;
            match action {
                TrackerAction::List { json } => {
                    let list = list_ask_trackers(&conn, false)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else {
                        for t in list {
                            println!(
                                "{:<10} {:<16} {:<18} asks={:<4} open={:<3} home={} active={}",
                                t.slug, t.display_name, t.person_name, t.ask_count, t.open_count, t.show_on_home, t.active
                            );
                        }
                    }
                }
                TrackerAction::Status { slug, json } => {
                    let st = get_tracker_status(&conn, Some(&slug))?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!(
                            "Tracker '{}': {} asks ({:?}), {} updates, {} shared people, {} unseen notes | cursors={:?}",
                            st.tracker_slug, st.total_asks, st.by_state, st.total_updates, st.total_people, st.unseen_notes_count, st.cursors
                        );
                    }
                }
                TrackerAction::Recheck { slug, include_stale, json } => {
                    let rec = get_tracker_recheck(&conn, &slug, include_stale)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rec)?);
                    } else {
                        println!(
                            "Recheck '{}' ({}): {} live asks, {} unseen notes, {} known_ids",
                            rec.tracker_slug, rec.identity.person_name, rec.live.len(), rec.unseen_notes.len(), rec.known_ids.len()
                        );
                    }
                }
                TrackerAction::Export { slug, path, json } => {
                    let rep = export_tracker_json_file(&conn, &slug, &path)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "Exported tracker '{}' to {}: {} asks, {} updates, {} people, {} runs",
                            rep.tracker_slug, rep.export_path, rep.asks_count, rep.updates_count, rep.people_count, rep.runs_count
                        );
                    }
                }
                TrackerAction::Import { slug, path, json } => {
                    let rep = import_tracker_from_path(&conn, &slug, &path)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "Imported tracker '{}' from {}: {} asks, {} updates, {} people, {} runs",
                            rep.tracker_slug, rep.source_dir, rep.asks_imported, rep.updates_imported, rep.people_imported, rep.runs_imported
                        );
                    }
                }
                TrackerAction::Audit { slug, json } => {
                    let list = list_tracker_asks_filtered(
                        &conn,
                        &ListTrackerAsksFilter {
                            tracker_slug: slug.clone(),
                            include_closed: true,
                            only_missing_fields: true,
                            ids: vec![],
                            limit: 500,
                        },
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else if list.is_empty() {
                        println!("Audit '{slug}': 0 issues (all asks have dates, groups, summaries & valid states).");
                    } else {
                        println!("Audit '{slug}': {} ask(s) need attention:", list.len());
                        for a in list {
                            let mut flags = Vec::new();
                            if a.ask_date.trim().is_empty() { flags.push("blank_date"); }
                            if a.owner_group == "other" && !a.owner.trim().is_empty() { flags.push("group=other"); }
                            if a.summary.trim().is_empty() { flags.push("blank_summary"); }
                            if a.state == "open" && !a.responses.is_empty() { flags.push("open_with_replies"); }
                            println!(
                                "  {:<28} state={:<11} date={:<10} owner={:<18} [{}]",
                                a.id,
                                a.state,
                                if a.ask_date.is_empty() { "<blank>" } else { &a.ask_date },
                                a.owner,
                                flags.join(", ")
                            );
                        }
                    }
                }
                TrackerAction::UnknownPeople { json } => {
                    let ppl = list_tracker_unknown_people(&conn)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&ppl)?);
                    } else if ppl.is_empty() {
                        println!("No unknown people.");
                    } else {
                        for p in ppl {
                            println!("  {p}");
                        }
                    }
                }
                TrackerAction::SetPerson { name, group, title, basis } => {
                    let rep = set_tracker_people_with_backfill(
                        &conn,
                        &[TrackerPersonInput {
                            name: name.clone(),
                            group: group.clone(),
                            title,
                            basis,
                            notes: None,
                        }],
                    )?;
                    println!(
                        "Set '{name}' -> {group} (saved={}, asks_backfilled={})",
                        rep.saved, rep.asks_backfilled
                    );
                }
                TrackerAction::Reset { slug, yes, json } => {
                    if !yes {
                        return Err("Refusing to wipe tracker data without --yes".into());
                    }
                    let rep = if slug.eq_ignore_ascii_case("all") {
                        reset_all_trackers_data(&conn)?
                    } else {
                        reset_tracker_data(&conn, &slug)?
                    };
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rep)?);
                    } else {
                        println!(
                            "Reset tracker '{}': {} asks, {} updates, {} people, {} runs deleted (Briefings & config preserved)",
                            slug, rep.asks_deleted, rep.updates_deleted, rep.people_deleted, rep.runs_deleted
                        );
                    }
                }
            }
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
