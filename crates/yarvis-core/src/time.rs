use crate::{CoreError, Result};
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use chrono_tz::Tz;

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

/// Parse an optional IANA timezone name (defaulting to UTC when omitted or blank).
pub fn parse_iana_tz(raw: Option<&str>) -> Result<Tz> {
    let name = raw.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("UTC");
    name.parse::<Tz>()
        .map_err(|_| CoreError::Message(format!("Invalid IANA timezone '{name}'")))
}

/// Convert an RFC 3339 timestamp into its logical `YYYY-MM-DD` date in the given IANA timezone.
pub fn local_date_for_rfc3339(rfc3339: &str, tz: Tz) -> Result<String> {
    let dt = DateTime::parse_from_rfc3339(rfc3339.trim()).map_err(|e| {
        CoreError::InvalidTimestamp {
            input: rfc3339.to_string(),
            reason: format!("must be RFC 3339 with explicit offset or Z ({e})"),
        }
    })?;
    Ok(dt.with_timezone(&tz).format("%Y-%m-%d").to_string())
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

    #[test]
    fn local_date_respects_iana_offsets_and_dst() {
        let berlin = parse_iana_tz(Some("Europe/Berlin")).unwrap();
        let la = parse_iana_tz(Some("America/Los_Angeles")).unwrap();
        let utc = parse_iana_tz(None).unwrap();

        // Winter: Berlin UTC+1 -> Dec 7 23:30Z is Dec 8 in Berlin
        assert_eq!(
            local_date_for_rfc3339("2026-12-07T23:30:00Z", berlin).unwrap(),
            "2026-12-08"
        );
        // Winter: LA UTC-8 -> Dec 8 05:30Z is Dec 7 in LA
        assert_eq!(
            local_date_for_rfc3339("2026-12-08T05:30:00Z", la).unwrap(),
            "2026-12-07"
        );
        // Summer DST: Berlin UTC+2 -> Jul 7 22:30Z is Jul 8 in Berlin
        assert_eq!(
            local_date_for_rfc3339("2026-07-07T22:30:00Z", berlin).unwrap(),
            "2026-07-08"
        );
        // Summer DST: LA UTC-7 -> Jul 8 06:30Z is Jul 7 in LA, 07:30Z is Jul 8
        assert_eq!(
            local_date_for_rfc3339("2026-07-08T06:30:00Z", la).unwrap(),
            "2026-07-07"
        );
        assert_eq!(
            local_date_for_rfc3339("2026-07-08T07:30:00Z", la).unwrap(),
            "2026-07-08"
        );
        assert_eq!(
            local_date_for_rfc3339("2026-12-07T23:30:00Z", utc).unwrap(),
            "2026-12-07"
        );
        assert!(parse_iana_tz(Some("Mars/Olympus_Mons")).is_err());
    }
}
