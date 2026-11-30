// SPDX-License-Identifier: Apache-2.0
//! Caddy HTTP/1 resource settings and duration parsing.

use crate::{ConfigError, invalid};
use serde::Deserialize;
use std::time::Duration;

/// Provisioned HTTP/1 limits, with Caddy's defaults and negative-timeout behavior.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Configured header budget; Go also permits 4096 bytes of parser slop.
    pub max_header_bytes: usize,
    /// Total header read deadline, initially measured from accept.
    pub read_header_timeout: Option<Duration>,
    /// Whole request read deadline, including the body.
    pub read_timeout: Option<Duration>,
    /// Maximum stall between body reads.
    pub read_idle_timeout: Option<Duration>,
    /// Whole response write deadline, measured after reading headers.
    pub write_timeout: Option<Duration>,
    /// Maximum stall between socket writes.
    pub write_idle_timeout: Option<Duration>,
    /// Keepalive wait for the next request.
    pub idle_timeout: Option<Duration>,
}

impl Limits {
    pub(crate) fn provision(raw: &RawLimits) -> Result<Self, ConfigError> {
        if raw.max_header_bytes > 1024 * 1024 {
            return Err(invalid(
                "max_header_bytes exceeds the preview's one MiB ceiling",
            ));
        }
        let max_header_bytes = if raw.max_header_bytes <= 0 {
            16 * 1024
        } else {
            raw.max_header_bytes as usize
        };
        if max_header_bytes > 1024 * 1024 {
            return Err(invalid(
                "max_header_bytes exceeds the preview's one MiB ceiling",
            ));
        }
        Ok(Self {
            max_header_bytes,
            read_header_timeout: raw.read_header_timeout.effective(60),
            read_timeout: raw.read_timeout.effective(0),
            read_idle_timeout: raw.read_idle_timeout.effective(60),
            write_timeout: raw.write_timeout.effective(0),
            write_idle_timeout: raw.write_idle_timeout.effective(60),
            idle_timeout: raw.idle_timeout.effective(300),
        })
    }
}

// Flattened into RawServer. Its parent rejects unknown fields after flattening.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct RawLimits {
    #[serde(default)]
    pub max_header_bytes: i64,
    #[serde(default)]
    pub read_header_timeout: DurationNanos,
    #[serde(default)]
    pub read_timeout: DurationNanos,
    #[serde(default)]
    pub read_idle_timeout: DurationNanos,
    #[serde(default)]
    pub write_timeout: DurationNanos,
    #[serde(default)]
    pub write_idle_timeout: DurationNanos,
    #[serde(default)]
    pub idle_timeout: DurationNanos,
}

#[derive(Debug, Default)]
pub(crate) struct DurationNanos(i64);

impl DurationNanos {
    fn effective(&self, default_seconds: u64) -> Option<Duration> {
        match self.0 {
            value if value < 0 => None,
            0 if default_seconds == 0 => None,
            0 => Some(Duration::from_secs(default_seconds)),
            value => Some(Duration::from_nanos(value as u64)),
        }
    }
}

impl<'de> Deserialize<'de> for DurationNanos {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Number(i64),
            Text(String),
        }
        let value = match Raw::deserialize(d)? {
            Raw::Number(value) => value,
            Raw::Text(value) => parse_duration(&value).ok_or_else(|| serde::de::Error::custom("invalid Caddy duration; use integer nanoseconds or ns/us/µs/μs/ms/s/m/h/d units"))?,
        };
        Ok(Self(value))
    }
}

fn parse_duration(value: &str) -> Option<i64> {
    if value.len() > 1024 || value.is_empty() {
        return None;
    }
    let (negative, value) = if let Some(value) = value.strip_prefix('-') {
        (true, value)
    } else {
        (false, value.strip_prefix('+').unwrap_or(value))
    };
    if value.is_empty() {
        return None;
    }
    if value == "0" {
        return Some(0);
    }
    let mut remaining = value;
    let mut total = 0_u128;
    while !remaining.is_empty() {
        let end = remaining
            .find(|ch: char| !ch.is_ascii_digit() && ch != '.')
            .unwrap_or(remaining.len());
        let number = &remaining[..end];
        if number.is_empty() || number == "." {
            return None;
        }
        remaining = &remaining[end..];
        let unit_end = remaining
            .find(|ch: char| ch.is_ascii_digit() || ch == '.')
            .unwrap_or(remaining.len());
        let factor = match &remaining[..unit_end] {
            "ns" => 1,
            "us" | "µs" | "μs" => 1_000,
            "ms" => 1_000_000,
            "s" => 1_000_000_000,
            "m" => 60_000_000_000,
            "h" => 3_600_000_000_000,
            "d" => 86_400_000_000_000_u128,
            _ => return None,
        };
        remaining = &remaining[unit_end..];
        let (integer, fraction) = number.split_once('.').unwrap_or((number, ""));
        if fraction.contains('.') {
            return None;
        }
        let integer = if integer.is_empty() {
            0
        } else {
            integer.parse::<u128>().ok()?
        };
        let precision = fraction.len().min(18);
        let fraction = if precision == 0 {
            0
        } else {
            fraction[..precision].parse::<u128>().ok()?
        };
        let component = integer
            .checked_mul(factor)?
            .checked_add(fraction.checked_mul(factor)? / 10_u128.pow(precision as u32))?;
        total = total.checked_add(component)?;
    }
    let limit = i64::MAX as u128 + u128::from(negative);
    if total > limit {
        return None;
    }
    if negative && total == limit {
        Some(i64::MIN)
    } else if negative {
        Some(-(total as i64))
    } else {
        Some(total as i64)
    }
}
