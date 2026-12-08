//! Times a signature carries, as seconds since the Unix epoch.

use der::asn1::{GeneralizedTime, UtcTime};
use der::{Any, Tag, Tagged};
use x509_cert::time::Time;

/// A certificate validity bound in seconds since the Unix epoch.
pub(super) fn x509_to_unix(time: Time) -> i64 {
    i64::try_from(time.to_unix_duration().as_secs()).unwrap_or(i64::MAX)
}

/// A CMS `signingTime` attribute value (`UTCTime` or `GeneralizedTime`).
pub(super) fn cms_time_to_unix(value: &Any) -> Option<i64> {
    let duration = match value.tag() {
        Tag::UtcTime => value.decode_as::<UtcTime>().ok()?.to_unix_duration(),
        Tag::GeneralizedTime => value
            .decode_as::<GeneralizedTime>()
            .ok()?
            .to_unix_duration(),
        _ => return None,
    };
    i64::try_from(duration.as_secs()).ok()
}

/// A PDF date string (PDF 32000-1 §7.9.4, `D:YYYYMMDDHHmmSSOHH'mm'`), every
/// part after the year optional, as seconds since the Unix epoch. `None`
/// when it does not parse.
pub(super) fn pdf_date_to_unix(date: &str) -> Option<i64> {
    let date = date.trim();
    let date = date.strip_prefix("D:").unwrap_or(date).as_bytes();
    let mut cursor = 0;
    let mut field = |width: usize, default: i64| -> Option<i64> {
        let digits = date.get(cursor..cursor + width);
        match digits {
            Some(digits) if digits.iter().all(u8::is_ascii_digit) => {
                cursor += width;
                std::str::from_utf8(digits).ok()?.parse().ok()
            }
            _ => Some(default),
        }
    };
    let year = field(4, -1)?;
    if year < 0 {
        return None;
    }
    let month = field(2, 1)?;
    let day = field(2, 1)?;
    let hour = field(2, 0)?;
    let minute = field(2, 0)?;
    let second = field(2, 0)?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let offset = parse_offset(date.get(cursor..).unwrap_or_default());
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second - offset)
}

/// `Z`, `+HH'mm'`, `-HH'mm` or nothing, as seconds east of UTC.
fn parse_offset(rest: &[u8]) -> i64 {
    let sign = match rest.first() {
        Some(b'+') => 1,
        Some(b'-') => -1,
        _ => return 0,
    };
    let digits: Vec<i64> = rest[1..]
        .iter()
        .filter(|byte| byte.is_ascii_digit())
        .take(4)
        .map(|byte| i64::from(byte - b'0'))
        .collect();
    let hours = match digits.as_slice() {
        [h1, h2, ..] => h1 * 10 + h2,
        _ => 0,
    };
    let minutes = match digits.as_slice() {
        [_, _, m1, m2] => m1 * 10 + m2,
        _ => 0,
    };
    sign * (hours * 3_600 + minutes * 60)
}

/// Days from 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's
/// `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_pdf_date_in_utc_parses() {
        assert_eq!(pdf_date_to_unix("D:20000101000000Z"), Some(946_684_800));
    }

    #[test]
    fn a_pdf_date_with_an_offset_is_converted_to_utc() {
        // 02:00 at +02:00 is midnight UTC.
        assert_eq!(
            pdf_date_to_unix("D:20000101020000+02'00'"),
            Some(946_684_800)
        );
        assert_eq!(
            pdf_date_to_unix("D:19991231193000-04'30"),
            Some(946_684_800)
        );
    }

    #[test]
    fn a_pdf_date_with_only_a_year_starts_the_year() {
        assert_eq!(pdf_date_to_unix("D:2000"), Some(946_684_800));
    }

    #[test]
    fn a_leap_day_parses() {
        assert_eq!(pdf_date_to_unix("D:20240229120000Z"), Some(1_709_208_000));
    }

    #[test]
    fn garbage_dates_do_not_parse() {
        assert_eq!(pdf_date_to_unix("yesterday"), None);
        assert_eq!(pdf_date_to_unix("D:20001301"), None);
        assert_eq!(pdf_date_to_unix(""), None);
    }

    #[test]
    fn cms_signing_times_of_both_kinds_decode() {
        let utc = UtcTime::from_unix_duration(std::time::Duration::from_secs(946_684_800))
            .expect("UTCTime");
        let generalized =
            GeneralizedTime::from_unix_duration(std::time::Duration::from_secs(4_102_444_800))
                .expect("GeneralizedTime");

        assert_eq!(
            cms_time_to_unix(&Any::encode_from(&utc).expect("Any")),
            Some(946_684_800)
        );
        assert_eq!(
            cms_time_to_unix(&Any::encode_from(&generalized).expect("Any")),
            Some(4_102_444_800)
        );
        assert_eq!(cms_time_to_unix(&Any::null()), None);
    }
}
