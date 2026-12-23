//! Date and work-calendar helpers.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Weekday};

/// First day of the month `months` months after the month containing `day`.
pub fn add_months(day: NaiveDate, months: i32) -> NaiveDate {
    let total = day.year() * 12 + day.month0() as i32 + months;
    let year = total.div_euclid(12);
    let month0 = total.rem_euclid(12);
    NaiveDate::from_ymd_opt(year, month0 as u32 + 1, 1).expect("valid month arithmetic")
}

/// Monday through Sunday of the week containing `day`.
pub fn week_bounds(day: NaiveDate) -> (NaiveDate, NaiveDate) {
    let monday = day - Duration::days(day.weekday().num_days_from_monday() as i64);
    (monday, monday + Duration::days(6))
}

/// The work year runs from 1 August through 31 July of the next year.
pub fn work_year_bounds(day: NaiveDate) -> (NaiveDate, NaiveDate) {
    let start_year = if day.month() >= 8 {
        day.year()
    } else {
        day.year() - 1
    };
    let start = NaiveDate::from_ymd_opt(start_year, 8, 1).expect("valid work-year start");
    let end = add_months(start, 12) - Duration::days(1);
    (start, end)
}

/// Quarterly boundaries based on the August-starting work year.
/// Returns `(start, end, quarter_number)` where quarter_number is 1..=4.
pub fn quarter_bounds(day: NaiveDate) -> (NaiveDate, NaiveDate, u32) {
    let (year_start, _) = work_year_bounds(day);
    let months = (day.year() - year_start.year()) * 12 + day.month() as i32 - 8;
    let quarter = months.div_euclid(3) as u32;
    let start = add_months(year_start, (quarter as i32) * 3);
    let end = add_months(start, 3) - Duration::days(1);
    (start, end, quarter + 1)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuarterOption {
    pub label: String,
    pub year: i32,
    pub quarter: u32,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

/// The same 16 choices offered by the original app: the four quarters before
/// the current work-year label, the current year's four, and the next two
/// work-year labels.
pub fn quarter_options(today: NaiveDate) -> Vec<QuarterOption> {
    let base_year = today.year() - 1;
    let mut options = Vec::with_capacity(16);
    for year in base_year..base_year + 4 {
        let year_start = NaiveDate::from_ymd_opt(year, 8, 1).expect("valid quarter year");
        for quarter in 1u32..=4 {
            let start = add_months(year_start, (quarter as i32 - 1) * 3);
            let end = add_months(start, 3) - Duration::days(1);
            options.push(QuarterOption {
                label: format!("{}年第{}季度（{} 至 {}）", year, quarter, start, end),
                year,
                quarter,
                start,
                end,
            });
        }
    }
    options
}

/// Default index of the current quarter inside `quarter_options(today)`.
pub fn current_quarter_option_index(today: NaiveDate) -> usize {
    let (start, end, _) = quarter_bounds(today);
    quarter_options(today)
        .iter()
        .position(|option| option.start == start && option.end == end)
        .unwrap_or(0)
}

/// Parse the date formats accepted by JSON imports and legacy records.
pub fn parse_date(value: &str) -> Option<NaiveDate> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    for format in ["%Y-%m-%d", "%Y/%m/%d", "%Y.%m.%d", "%Y年%m月%d日"] {
        if let Ok(date) = NaiveDate::parse_from_str(text, format) {
            return Some(date);
        }
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(datetime) = NaiveDateTime::parse_from_str(text, format) {
            return Some(datetime.date());
        }
    }
    if let Ok(datetime) = chrono::DateTime::parse_from_rfc3339(text) {
        return Some(datetime.date_naive());
    }
    if text.len() >= 10 && text.as_bytes().get(4) == Some(&b'-') {
        if let Ok(date) = NaiveDate::parse_from_str(&text[..10], "%Y-%m-%d") {
            return Some(date);
        }
    }
    None
}

/// Convert an Excel 1900-system serial number to a date.
pub fn excel_serial_date(serial: f64) -> Option<NaiveDate> {
    if !serial.is_finite() || serial < 1.0 || serial > 2_958_465.0 {
        return None;
    }
    let days = serial.floor() as i64;
    // Excel treats 1900 as a leap year. The conventional epoch 1899-12-30
    // compensates for that for all modern dates.
    let epoch = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    epoch.checked_add_signed(Duration::days(days))
}

/// Weekday is kept here so downstream modules do not need a chrono import for
/// display helpers and tests.
pub fn is_weekend(day: NaiveDate) -> bool {
    matches!(day.weekday(), Weekday::Sat | Weekday::Sun)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(value: &str) -> NaiveDate {
        NaiveDate::parse_from_str(value, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn months_and_weeks_handle_year_rollover() {
        assert_eq!(add_months(d("2026-11-15"), 3), d("2027-02-01"));
        let (monday, sunday) = week_bounds(d("2026-12-23"));
        assert_eq!(monday, d("2026-12-21"));
        assert_eq!(sunday, d("2026-12-27"));
        assert!(is_weekend(sunday));
    }

    #[test]
    fn work_year_starts_in_august() {
        assert_eq!(
            work_year_bounds(d("2026-12-23")),
            (d("2026-08-01"), d("2027-07-31"))
        );
        assert_eq!(
            work_year_bounds(d("2027-03-01")),
            (d("2026-08-01"), d("2027-07-31"))
        );
    }

    #[test]
    fn quarters_follow_the_work_year() {
        assert_eq!(
            quarter_bounds(d("2026-12-23")),
            (d("2026-11-01"), d("2027-01-31"), 2)
        );
        assert_eq!(
            quarter_bounds(d("2026-08-03")),
            (d("2026-08-01"), d("2026-10-31"), 1)
        );
        assert_eq!(
            quarter_bounds(d("2027-07-15")),
            (d("2027-05-01"), d("2027-07-31"), 4)
        );
    }

    #[test]
    fn quarter_options_cover_four_labelled_years() {
        let options = quarter_options(d("2026-12-23"));
        assert_eq!(options.len(), 16);
        assert!(options[0].label.starts_with("2025年第1季度"));
        assert!(options[15].label.starts_with("2028年第4季度"));
        let current = current_quarter_option_index(d("2026-12-23"));
        assert_eq!(
            options[current].label,
            "2026年第2季度（2026-11-01 至 2027-01-31）"
        );
    }

    #[test]
    fn parses_legacy_date_formats() {
        for text in [
            "2026-08-03",
            "2026/08/03",
            "2026.08.03",
            "2026年08月03日",
            "2026-08-03T12:30:00",
            "2026-08-03T12:30:00+08:00",
        ] {
            assert_eq!(parse_date(text), Some(d("2026-08-03")), "{text}");
        }
        assert_eq!(parse_date("not a date"), None);
        assert_eq!(excel_serial_date(46247.0), Some(d("2026-08-13")));
    }
}
