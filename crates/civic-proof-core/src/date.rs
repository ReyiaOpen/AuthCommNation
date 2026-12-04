//! Minimal UTC calendar date.
//!
//! The protocol deliberately uses day granularity for every public timestamp: coarse
//! dates are enough for validity policy and leak less timing metadata than instants.

use crate::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// A proleptic Gregorian calendar date, serialized as `YYYY-MM-DD`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

fn is_leap(year: u16) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
    }
}

impl Date {
    /// Creates a date, validating the calendar.
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, Error> {
        if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) {
            return Err(Error::Date);
        }
        if day == 0 || day > days_in_month(year, month) {
            return Err(Error::Date);
        }
        Ok(Self { year, month, day })
    }

    /// Parses a strict `YYYY-MM-DD` string.
    pub fn parse(s: &str) -> Result<Self, Error> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return Err(Error::Date);
        }
        let num = |r: std::ops::Range<usize>| -> Result<u16, Error> {
            let part = &b[r];
            if !part.iter().all(u8::is_ascii_digit) {
                return Err(Error::Date);
            }
            Ok(part.iter().fold(0u16, |acc, d| acc * 10 + u16::from(d - b'0')))
        };
        Self::new(num(0..4)?, num(5..7)? as u8, num(8..10)? as u8)
    }

    /// The UTC date of a Unix timestamp in seconds.
    pub fn from_unix_seconds(secs: u64) -> Result<Self, Error> {
        // Howard Hinnant's civil-from-days algorithm.
        let z = (secs / 86_400) as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = yoe + era * 400 + i64::from(month <= 2);
        let year = u16::try_from(year).map_err(|_| Error::Date)?;
        Self::new(year, month, day)
    }

    /// Today's date in UTC according to the system clock.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn today_utc() -> Self {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self::from_unix_seconds(secs).unwrap_or(Self { year: 1970, month: 1, day: 1 })
    }

    /// The first day of this date's month.
    pub fn first_of_month(self) -> Self {
        Self { day: 1, ..self }
    }

    /// The last day of the month following this date's month.
    pub fn end_of_next_month(self) -> Self {
        let (year, month) = if self.month == 12 { (self.year + 1, 1) } else { (self.year, self.month + 1) };
        Self {
            year,
            month,
            day: days_in_month(year, month),
        }
    }

    /// Year component.
    pub fn year(self) -> u16 {
        self.year
    }
    /// Month component (1–12).
    pub fn month(self) -> u8 {
        self.month
    }
    /// Day component (1–31).
    pub fn day(self) -> u8 {
        self.day
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl std::str::FromStr for Date {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        Self::parse(s)
    }
}

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_orders() {
        let a = Date::parse("2026-12-04").unwrap();
        let b = Date::parse("2027-01-31").unwrap();
        assert!(a < b);
        assert_eq!(a.to_string(), "2026-12-04");
        assert_eq!(a.first_of_month().to_string(), "2026-12-01");
        assert_eq!(a.end_of_next_month(), b);
        assert_eq!(Date::parse("2027-01-15").unwrap().end_of_next_month().to_string(), "2027-02-28");
        assert_eq!(Date::parse("2028-01-15").unwrap().end_of_next_month().to_string(), "2028-02-29");
    }

    #[test]
    fn rejects_malformed() {
        for bad in [
            "2026-13-01",
            "2026-02-30",
            "2026-2-03",
            "2026/12/04",
            "",
            "2026-12-04T00",
            "20a6-12-04",
            "+026-12-04",
        ] {
            assert!(Date::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn from_unix() {
        assert_eq!(Date::from_unix_seconds(0).unwrap().to_string(), "1970-01-01");
        assert_eq!(Date::from_unix_seconds(1_796_342_400).unwrap().to_string(), "2026-12-04");
        assert_eq!(Date::from_unix_seconds(1_709_251_199).unwrap().to_string(), "2024-02-29");
    }
}
