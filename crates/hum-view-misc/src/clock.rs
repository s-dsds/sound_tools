//! The time of day where the user is. The standard library only knows seconds since 1970; the rest is in the
//! system's time zone file.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// Year, month, day, hour, minute, second.
pub type Date = (i64, u32, u32, u32, u32, u32);

/// A moment as "2026-12-27 14:03", in local time.
pub fn day_and_time(at: SystemTime) -> String {
    let (year, month, day, hour, minute, _) = local(at);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// A moment as "14:03:22", in local time.
pub fn time(at: SystemTime) -> String {
    let (.., hour, minute, second) = local(at);
    format!("{hour:02}:{minute:02}:{second:02}")
}

fn local(at: SystemTime) -> Date {
    static ZONE: OnceLock<Zone> = OnceLock::new();
    let zone = ZONE.get_or_init(|| std::fs::read("/etc/localtime").ok().and_then(|bytes| Zone::read(&bytes)).unwrap_or_default());
    let seconds = match at.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    };
    date(seconds + zone.offset(seconds))
}

/// Seconds since 1970 as a date (the calendar repeats every 400 years, which are 146097 days).
fn date(seconds: i64) -> Date {
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400) as u32);
    // Counted from the first of March of the year 0, so that the leap day is the last of a year.
    let shifted = days + 719_468;
    let (era, day) = (shifted.div_euclid(146_097), shifted.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month + 2) / 5 + 1) as u32;
    let month = if month < 10 { month + 3 } else { month - 9 } as u32;
    (era * 400 + year + i64::from(month <= 2), month, day, rest / 3600, rest / 60 % 60, rest % 60)
}

/// How far local time is ahead, from when on.
#[derive(Debug, Default, PartialEq)]
struct Zone {
    /// Before the first change.
    first: i64,
    changes: Vec<(i64, i64)>,
}

impl Zone {
    fn offset(&self, at: i64) -> i64 {
        let after = self.changes.partition_point(|(from, _)| *from <= at);
        after.checked_sub(1).map_or(self.first, |i| self.changes[i].1)
    }

    /// Reads a time zone file as RFC 8536 describes it: a part with short times, then one with long times. Its
    /// last line, a rule for the years after the table, is not read: the table of a Linux system goes to 2037.
    fn read(bytes: &[u8]) -> Option<Self> {
        let header = |at: usize| -> Option<[usize; 6]> {
            let head = bytes.get(at..at + 44).filter(|head| head.starts_with(b"TZif"))?;
            Some(std::array::from_fn(|i| u32::from_be_bytes(head[20 + 4 * i..24 + 4 * i].try_into().unwrap()) as usize))
        };
        let size = |counts: [usize; 6], time: usize| {
            let [utc, standard, leaps, times, kinds, names] = counts;
            times * (time + 1) + kinds * 6 + names + leaps * (time + 4) + standard + utc
        };
        let (mut start, mut width, mut counts) = (44, 4, header(0)?);
        if bytes[4] >= b'2' {
            let second = 44 + size(counts, 4);
            (start, width, counts) = (second + 44, 8, header(second)?);
        }
        let [.., times, kinds, _] = counts;
        let part = bytes.get(start..start + size(counts, width))?;
        let (moments, rest) = part.split_at(times * width);
        let (which, rest) = rest.split_at(times);
        let offset = |kind: usize| -> Option<i64> {
            let bytes = rest.get(kind * 6..kind * 6 + 4).filter(|_| kind < kinds)?;
            Some(i64::from(i32::from_be_bytes(bytes.try_into().ok()?)))
        };
        let moment = |bytes: &[u8]| match width {
            4 => i64::from(i32::from_be_bytes(bytes.try_into().unwrap())),
            _ => i64::from_be_bytes(bytes.try_into().unwrap()),
        };
        let changes = moments.chunks_exact(width).zip(which);
        let changes = changes.map(|(at, kind)| Some((moment(at), offset(usize::from(*kind))?))).collect::<Option<Vec<_>>>()?;
        Some(Self { first: offset(0)?, changes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_since_1970_become_dates() {
        assert_eq!(date(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(date(951_782_400), (2000, 2, 29, 0, 0, 0), "a leap day");
        assert_eq!(date(1_798_380_202), (2026, 12, 27, 14, 3, 22));
        assert_eq!(date(-1), (1969, 12, 31, 23, 59, 59));
    }

    /// A file with an empty old part and two changes in the new one.
    fn file() -> Vec<u8> {
        let head = |counts: [u32; 6]| {
            let mut head = b"TZif2".to_vec();
            head.extend([0; 15]);
            head.extend(counts.iter().flat_map(|count| count.to_be_bytes()));
            head
        };
        let mut bytes = head([0, 0, 0, 0, 1, 1]);
        bytes.extend([0; 7]);
        bytes.extend(head([0, 0, 0, 2, 2, 4]));
        bytes.extend([1000i64, 2000].iter().flat_map(|at| at.to_be_bytes()));
        bytes.extend([1, 0]);
        for offset in [3600i32, 7200] {
            bytes.extend(offset.to_be_bytes());
            bytes.extend([0, 0]);
        }
        bytes.extend(b"CET\0");
        bytes
    }

    #[test]
    fn the_time_zone_file_says_when_the_clocks_change() {
        let zone = Zone::read(&file()).unwrap();
        assert_eq!([999, 1000, 1999, 2000].map(|at| zone.offset(at)), [3600, 7200, 7200, 3600]);
    }

    #[test]
    fn a_broken_time_zone_file_is_refused_and_not_fatal() {
        let file = file();
        for end in 0..file.len() {
            assert_eq!(Zone::read(&file[..end]), None, "{end} bytes");
        }
        assert_eq!(Zone::read(b"something else altogether, long enough to hold a header of 44 bytes"), None);
    }
}
