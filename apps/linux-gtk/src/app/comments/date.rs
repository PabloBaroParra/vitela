//! A comment's date as its card shows it (comments panel spec §3.3):
//! "Today, 22:07", "Yesterday", "12 Dec", "12 Dec 2025" — relative to now,
//! in local time.

use gtk::glib;
use pdf_document::{PdfDate, PdfDateOffset};

use crate::app::i18n::{tr, tr_args};

/// A wall-clock reading in the local time zone, to the minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Civil {
    pub(crate) year: i32,
    /// 1-12.
    pub(crate) month: u8,
    /// 1-31.
    pub(crate) day: u8,
    pub(crate) hour: u8,
    pub(crate) minute: u8,
}

/// How far back a date is, as the card words it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// Earlier today: the time.
    Today {
        hour: u8,
        minute: u8,
    },
    Yesterday,
    /// Any other day this year — a date ahead of now too.
    ThisYear {
        day: u8,
        month: u8,
    },
    Other {
        day: u8,
        month: u8,
        year: i32,
    },
}

/// Classifies `date` against `now`, both local.
pub(crate) fn classify(date: Civil, now: Civil) -> Shown {
    let (date_day, now_day) = (day_number(date), day_number(now));
    if date_day == now_day {
        Shown::Today {
            hour: date.hour,
            minute: date.minute,
        }
    } else if date_day + 1 == now_day {
        Shown::Yesterday
    } else if date.year == now.year {
        Shown::ThisYear {
            day: date.day,
            month: date.month,
        }
    } else {
        Shown::Other {
            day: date.day,
            month: date.month,
            year: date.year,
        }
    }
}

/// The card's text for `shown`, in the active language.
pub(crate) fn label(shown: Shown) -> String {
    match shown {
        Shown::Today { hour, minute } => tr_args(
            "comments-date-today",
            &[("time", format!("{hour:02}:{minute:02}").into())],
        ),
        Shown::Yesterday => tr("comments-date-yesterday"),
        Shown::ThisYear { day, month } => tr_args(
            "comments-date-day",
            &[
                ("day", i64::from(day).into()),
                ("month", month_name(month).into()),
            ],
        ),
        Shown::Other { day, month, year } => tr_args(
            "comments-date-day-year",
            &[
                ("day", i64::from(day).into()),
                ("month", month_name(month).into()),
                ("year", year.to_string().into()),
            ],
        ),
    }
}

fn month_name(month: u8) -> String {
    tr_args("comments-month", &[("month", i64::from(month).into())])
}

/// Days since 1970-01-01 in the proleptic Gregorian calendar (Howard
/// Hinnant's `days_from_civil`), so "the day before" crosses months, years
/// and leap days without a calendar library.
fn day_number(civil: Civil) -> i64 {
    let month = i64::from(civil.month);
    let year = i64::from(civil.year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year =
        (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(civil.day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// `date` in the local time zone, or `None` when it names no real moment
/// (a malformed day such as February 30th).
pub(crate) fn local(date: PdfDate) -> Option<Civil> {
    let (sign, hours, minutes) = match date.offset {
        PdfDateOffset::Utc => (1, 0, 0),
        PdfDateOffset::Plus { hours, minutes } => (1, hours, minutes),
        PdfDateOffset::Minus { hours, minutes } => (-1, hours, minutes),
    };
    let offset = sign * (i32::from(hours) * 3600 + i32::from(minutes) * 60);
    let zone = glib::TimeZone::from_offset(offset);
    let moment = glib::DateTime::new(
        &zone,
        i32::from(date.year),
        i32::from(date.month),
        i32::from(date.day),
        i32::from(date.hour),
        i32::from(date.minute),
        f64::from(date.second),
    )
    .ok()?
    .to_local()
    .ok()?;
    Some(civil(&moment))
}

/// Now, in the local time zone.
pub(crate) fn now() -> Option<Civil> {
    glib::DateTime::now_local().ok().map(|now| civil(&now))
}

fn civil(moment: &glib::DateTime) -> Civil {
    Civil {
        year: moment.year(),
        month: moment.month() as u8,
        day: moment.day_of_month() as u8,
        hour: moment.hour() as u8,
        minute: moment.minute() as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::i18n::{speak, Language};

    const NOW: Civil = Civil {
        year: 2026,
        month: 12,
        day: 16,
        hour: 23,
        minute: 30,
    };

    fn at(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> Civil {
        Civil {
            year,
            month,
            day,
            hour,
            minute,
        }
    }

    #[test]
    fn earlier_today_shows_the_time() {
        assert_eq!(
            classify(at(2026, 12, 16, 22, 7), NOW),
            Shown::Today {
                hour: 22,
                minute: 7
            }
        );
    }

    #[test]
    fn the_day_before_is_yesterday_whatever_the_hour() {
        assert_eq!(classify(at(2026, 12, 15, 0, 1), NOW), Shown::Yesterday);
        assert_eq!(classify(at(2026, 12, 15, 23, 59), NOW), Shown::Yesterday);
    }

    #[test]
    fn yesterday_crosses_a_month_and_a_year() {
        let new_year = at(2027, 1, 1, 9, 0);
        assert_eq!(
            classify(at(2026, 12, 31, 18, 0), new_year),
            Shown::Yesterday
        );
        let march = at(2028, 3, 1, 9, 0);
        assert_eq!(classify(at(2028, 2, 29, 18, 0), march), Shown::Yesterday);
    }

    #[test]
    fn older_days_this_year_show_the_day_and_month() {
        assert_eq!(
            classify(at(2026, 12, 12, 10, 0), NOW),
            Shown::ThisYear { day: 12, month: 12 }
        );
        assert_eq!(
            classify(at(2026, 1, 3, 10, 0), NOW),
            Shown::ThisYear { day: 3, month: 1 }
        );
    }

    #[test]
    fn another_year_adds_the_year() {
        assert_eq!(
            classify(at(2025, 12, 12, 10, 0), NOW),
            Shown::Other {
                day: 12,
                month: 12,
                year: 2025
            }
        );
    }

    #[test]
    fn a_date_ahead_of_now_shows_its_day() {
        assert_eq!(
            classify(at(2026, 12, 20, 10, 0), NOW),
            Shown::ThisYear { day: 20, month: 12 }
        );
        assert_eq!(
            classify(at(2026, 12, 16, 23, 45), NOW),
            Shown::Today {
                hour: 23,
                minute: 45
            },
            "later today is still today"
        );
    }

    #[test]
    fn labels_read_in_english() {
        assert_eq!(
            label(Shown::Today {
                hour: 22,
                minute: 7
            }),
            "Today, 22:07"
        );
        assert_eq!(label(Shown::Today { hour: 9, minute: 5 }), "Today, 09:05");
        assert_eq!(label(Shown::Yesterday), "Yesterday");
        assert_eq!(label(Shown::ThisYear { day: 12, month: 12 }), "12 Dec");
        assert_eq!(
            label(Shown::Other {
                day: 3,
                month: 5,
                year: 2025
            }),
            "3 May 2025"
        );
    }

    #[test]
    fn labels_read_in_spanish() {
        let _spanish = speak(Language::Spanish);
        assert_eq!(
            label(Shown::Today {
                hour: 22,
                minute: 7
            }),
            "Hoy, 22:07"
        );
        assert_eq!(label(Shown::Yesterday), "Ayer");
        assert_eq!(label(Shown::ThisYear { day: 12, month: 12 }), "12 dic");
        assert_eq!(
            label(Shown::Other {
                day: 3,
                month: 5,
                year: 2025
            }),
            "3 may 2025"
        );
    }

    #[test]
    fn every_month_has_a_name_in_both_languages() {
        for language in [Language::English, Language::Spanish] {
            let _guard = speak(language);
            let names: Vec<String> = (1..=12)
                .map(|month| label(Shown::ThisYear { day: 1, month }))
                .collect();
            for (index, name) in names.iter().enumerate() {
                assert!(
                    !names[index + 1..].contains(name),
                    "{language:?}: {names:?}"
                );
            }
        }
    }

    #[test]
    fn a_pdf_date_reads_in_the_local_zone() {
        let date = PdfDate {
            year: 2026,
            month: 12,
            day: 10,
            hour: 9,
            minute: 30,
            second: 0,
            offset: PdfDateOffset::Utc,
        };
        let expected = glib::DateTime::from_utc(2026, 12, 10, 9, 30, 0.0)
            .and_then(|moment| moment.to_local())
            .expect("a clock");
        assert_eq!(local(date), Some(civil(&expected)));
        let plus_two = PdfDate {
            hour: 11,
            offset: PdfDateOffset::Plus {
                hours: 2,
                minutes: 0,
            },
            ..date
        };
        assert_eq!(local(plus_two), local(date), "the same instant");
    }

    #[test]
    fn an_impossible_date_is_left_out() {
        let date = PdfDate {
            year: 2026,
            month: 2,
            day: 30,
            hour: 0,
            minute: 0,
            second: 0,
            offset: PdfDateOffset::Utc,
        };
        assert_eq!(local(date), None);
    }
}
