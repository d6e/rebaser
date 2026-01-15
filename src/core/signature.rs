use crate::config::schema::SignatureConfig;
use crate::error::{RebaserError, Result};
use chrono::{DateTime, Utc};
use gix::actor::Signature;
use gix::bstr::BString;
use gix::date::Time;

/// Create a gix Signature from config, using defaults from an existing signature
pub fn create_signature(config: &SignatureConfig, default: &Signature) -> Result<Signature> {
    let name = config
        .name
        .as_ref()
        .map(|s| BString::from(s.as_str()))
        .unwrap_or_else(|| default.name.clone());

    let email = config
        .email
        .as_ref()
        .map(|s| BString::from(s.as_str()))
        .unwrap_or_else(|| default.email.clone());

    let time = if let Some(time_str) = &config.time {
        parse_time(time_str)?
    } else {
        default.time
    };

    Ok(Signature { name, email, time })
}

/// Parse a time string (ISO 8601 or Unix timestamp)
fn parse_time(s: &str) -> Result<Time> {
    // Try parsing as Unix timestamp first
    if let Ok(ts) = s.parse::<i64>() {
        return Ok(Time::new(ts, 0));
    }

    // Try parsing as ISO 8601
    let dt: DateTime<Utc> = s.parse().map_err(|e| RebaserError::ConfigValidation {
        message: format!("Invalid time format '{}': {}", s, e),
    })?;

    Ok(Time::new(dt.timestamp(), 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_unix_timestamp() {
        let time = parse_time("1705234567").unwrap();
        assert_eq!(time.seconds, 1705234567);
    }

    #[test]
    fn test_parse_iso8601() {
        let time = parse_time("2024-01-14T10:00:00Z").unwrap();
        assert!(time.seconds > 0);
    }
}
