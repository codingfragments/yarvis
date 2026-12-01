use crate::{CoreError, Result};
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};

/// Parse an offset-bearing RFC 3339 timestamp and normalize it to canonical UTC (`...Z`).
/// Rejects naive (offset-less) datetimes so timezone drift never enters SQLite.
pub fn normalize_utc(input: &str) -> Result<String> {
    let trimmed = input.trim();
    let parsed = DateTime::parse_from_rfc3339(trimmed).map_err(|e| CoreError::InvalidTimestamp {
        input: input.to_string(),
        reason: format!("must be RFC 3339 with explicit offset or Z ({e})"),
    })?;
    Ok(parsed
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Secs, true))
}

/// Validate a logical briefing date (`YYYY-MM-DD`).
pub fn validate_date(input: &str) -> Result<String> {
    let trimmed = input.trim();
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
        .map_err(|_| CoreError::InvalidDate(input.to_string()))?;
    Ok(trimmed.to_string())
}

/// Current UTC instant formatted canonically (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn now_utc() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Today's date in UTC (`YYYY-MM-DD`).
pub fn today_utc_date() -> String {
    Utc::now().format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_offsets_to_utc_z() {
        assert_eq!(
            normalize_utc("2026-12-01T15:30:00+01:00").unwrap(),
            "2026-12-01T14:30:00Z"
        );
        assert_eq!(
            normalize_utc("2026-12-01T09:00:00-05:00").unwrap(),
            "2026-12-01T14:00:00Z"
        );
        assert_eq!(
            normalize_utc("2026-12-01T14:30:00Z").unwrap(),
            "2026-12-01T14:30:00Z"
        );
    }

    #[test]
    fn rejects_naive_timestamps() {
        assert!(normalize_utc("2026-12-01T09:00:00").is_err());
        assert!(normalize_utc("2026-12-01 09:00:00").is_err());
        assert!(normalize_utc("09:00").is_err());
    }

    #[test]
    fn validates_dates() {
        assert_eq!(validate_date("2026-12-01").unwrap(), "2026-12-01");
        assert!(validate_date("2026_12_01").is_err());
        assert!(validate_date("not-a-date").is_err());
    }
}
