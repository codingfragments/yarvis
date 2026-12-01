use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use std::process::ExitCode;
use yarvis_core::db::{
    db_status, default_db_path, default_managed_docs_dir, expand_tilde, migrate, open_and_migrate,
    open_db,
};
use yarvis_core::seed::{seed_demo, seed_midday_update, seed_tag_stress, SeedDemoOpts};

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
    /// Run the stdio MCP server for agent harnesses
    Mcp,
}

#[derive(Subcommand, Debug)]
enum DbAction {
    /// Initialize the SQLite WAL database and apply all migrations
    Init,
    /// Apply any pending schema migrations
    Migrate,
    /// Show SQLite WAL health, schema version, and table counts
    Status {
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
        Commands::Mcp => {
            yarvis_mcp::run_stdio_server(&db_path)?;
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
                println!("Database {} migrated to schema v{}", db_path.display(), version);
            }
            DbAction::Status { json } => {
                let conn = open_and_migrate(&db_path)?;
                let st = db_status(&conn, &db_path)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&st)?);
                } else {
                    println!("DB:        {}", st.db_path);
                    println!("Journal:   {} (schema v{})", st.journal_mode, st.schema_version);
                    println!("Size:      {} bytes", st.file_size_bytes);
                    println!(
                        "Latest:    {} (last run: {})",
                        st.latest_date.as_deref().unwrap_or("none"),
                        st.latest_run_at.as_deref().unwrap_or("none")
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
                        return Err("Specify either --preset demo or --scenario midday-update|tag-stress".into());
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
        },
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
