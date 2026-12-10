pub mod actions;
pub mod activity_log;
pub mod bootstrap;
pub mod calendar;
pub mod config;
pub mod db;
pub mod docs;
pub mod doctor;
pub mod feedback;
pub mod instructions;
pub mod maintenance;
pub mod models;
pub mod notifications;
pub mod queries;
pub mod review;
pub mod search;
pub mod seed;
pub mod streams;
pub mod sync;
pub mod tags;
pub mod time;
pub mod topics;
pub mod trackers;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Invalid UTC/RFC3339 timestamp '{input}': {reason}")]
    InvalidTimestamp { input: String, reason: String },

    #[error("Invalid date '{0}': expected YYYY-MM-DD")]
    InvalidDate(String),

    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
