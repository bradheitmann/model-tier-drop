use std::fmt;

const SECONDS_PER_DAY: i64 = 86_400;
const LATEST_YEAR: i64 = 9999;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcInstant {
    seconds: i64,
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

fn digits(text: &str, range: std::ops::Range<usize>) -> Option<u32> {
    let part = text.get(range)?;
    if part.bytes().all(|b| b.is_ascii_digit()) {
        part.parse().ok()
    } else {
        None
    }
}

fn parse_date(text: &str) -> Result<i64, String> {
    let shape = text.len() == 10 && text.as_bytes()[4] == b'-' && text.as_bytes()[7] == b'-';
    let (Some(year), Some(month), Some(day)) = (
        digits(text, 0..4).filter(|_| shape),
        digits(text, 5..7),
        digits(text, 8..10),
    ) else {
        return Err(format!("`{text}` is not a date of the form YYYY-MM-DD"));
    };
    let year = i64::from(year);
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return Err(format!("`{text}` names no calendar day"));
    }
    Ok(days_from_civil(year, month, day))
}

pub fn utc_day(date: &str) -> Result<i64, String> {
    parse_date(date)
}

pub fn date_of_day(day: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    format!("{y:04}-{m:02}-{d:02}")
}

impl UtcInstant {
    pub fn parse(text: &str) -> Result<UtcInstant, String> {
        let refused = |why: &str| {
            Err(format!(
                "`{text}` is not an RFC 3339 UTC instant of the form YYYY-MM-DDTHH:MM:SS[.fraction]Z: {why}"
            ))
        };
        let bytes = text.as_bytes();
        if bytes.len() < 20 || bytes[10] != b'T' {
            return refused("expected a date, an upper-case `T` and a time");
        }
        let day = match parse_date(&text[..10]) {
            Ok(day) => day,
            Err(why) => return refused(&why),
        };
        let time = &text[11..];
        let clock_shape =
            time.len() >= 9 && time.as_bytes()[2] == b':' && time.as_bytes()[5] == b':';
        let (Some(hour), Some(minute), Some(second)) = (
            digits(time, 0..2).filter(|_| clock_shape),
            digits(time, 3..5),
            digits(time, 6..8),
        ) else {
            return refused("expected HH:MM:SS");
        };
        if hour > 23 || minute > 59 || second > 59 {
            return refused("the time of day is out of range (a leap second 60 is not accepted)");
        }
        let rest = &time[8..];
        let zone = match rest.strip_prefix('.') {
            Some(fraction) => {
                let n = fraction.bytes().take_while(u8::is_ascii_digit).count();
                if n == 0 {
                    return refused("a `.` must be followed by fraction digits");
                }
                &fraction[n..]
            }
            None => rest,
        };
        match zone {
            "Z" => {}
            "z" => return refused("the UTC designator must be an upper-case `Z`"),
            "" => return refused("the instant has no `Z`; a time without a zone is local time"),
            offset => {
                return refused(&format!(
                    "`{offset}` is a UTC offset; write the same instant in UTC with a `Z` suffix"
                ))
            }
        }
        Ok(UtcInstant {
            seconds: day * SECONDS_PER_DAY
                + i64::from(hour) * 3600
                + i64::from(minute) * 60
                + i64::from(second),
        })
    }

    pub fn from_unix_seconds(seconds: u64) -> Result<UtcInstant, String> {
        let latest = days_from_civil(LATEST_YEAR, 12, 31) * SECONDS_PER_DAY + SECONDS_PER_DAY - 1;
        match i64::try_from(seconds) {
            Ok(s) if s <= latest => Ok(UtcInstant { seconds: s }),
            _ => Err(format!(
                "{seconds} seconds after 1970-01-01T00:00:00Z is later than {LATEST_YEAR}-12-31T23:59:59Z"
            )),
        }
    }

    pub fn day(self) -> i64 {
        self.seconds.div_euclid(SECONDS_PER_DAY)
    }

    pub fn date(self) -> String {
        date_of_day(self.day())
    }
}

impl fmt::Display for UtcInstant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rem = self.seconds.rem_euclid(SECONDS_PER_DAY);
        write!(
            f,
            "{}T{:02}:{:02}:{:02}Z",
            self.date(),
            rem / 3600,
            (rem % 3600) / 60,
            rem % 60
        )
    }
}

impl std::str::FromStr for UtcInstant {
    type Err = String;

    fn from_str(text: &str) -> Result<UtcInstant, String> {
        UtcInstant::parse(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_instant_round_trips_whole_seconds_and_dates() {
        for text in [
            "1970-01-01T00:00:00Z",
            "2000-02-29T23:59:59Z",
            "2026-12-16T12:00:00Z",
            "9999-12-31T23:59:59Z",
        ] {
            assert_eq!(UtcInstant::parse(text).unwrap().to_string(), text);
        }
        let fractional = UtcInstant::parse("2026-12-16T12:00:00.987654Z").unwrap();
        assert_eq!(fractional.to_string(), "2026-12-16T12:00:00Z");
        assert_eq!(
            UtcInstant::from_unix_seconds(1_792_400_461)
                .unwrap()
                .to_string(),
            "2026-10-19T09:01:01Z"
        );
        assert!(UtcInstant::from_unix_seconds(u64::MAX).is_err());
        assert_eq!(utc_day("1970-01-02"), Ok(1));
        assert_eq!(date_of_day(utc_day("2024-02-29").unwrap()), "2024-02-29");
    }

    #[test]
    fn utc_instant_refuses_malformed_text() {
        for text in [
            "",
            "2026-12-16",
            "2026-12-16 12:00:00Z",
            "2026-12-16t12:00:00Z",
            "2026-12-16T12:00:00z",
            "2026-12-16T12:00:00",
            "2026-12-16T24:00:00Z",
            "2026-12-16T12:60:00Z",
            "2026-12-16T12:00:60Z",
            "2026-02-29T12:00:00Z",
            "2026-13-01T12:00:00Z",
            "2026-12-16T12:00:00.Z",
            "2026-12-16T12:00Z",
            "+2026-12-16T12:00:00Z",
            "2026-12-16T12:00:00ZZ",
        ] {
            assert!(UtcInstant::parse(text).is_err(), "`{text}` parsed");
        }
        assert!(utc_day("2026-12-32").is_err());
        assert!(utc_day("2026/12/16").is_err());
    }
}
