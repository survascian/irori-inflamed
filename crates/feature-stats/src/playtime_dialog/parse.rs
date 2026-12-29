//! Pure parsing and formatting helpers for the Edit Playtime & Manual Sessions dialog.

use chrono::{Datelike as _, NaiveDate};
use gpui_kit::SharedString;
use irori_services_backups::ManualSessionDate;

use crate::stats::text;

const MIN_YEAR: i32 = 1970;
const MAX_YEAR: i32 = 2100;

/// Input precision mode in the "Log sessions" tab.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ManualPrecision {
    #[default]
    Day,
    Month,
    MonthRange,
}

/// The seconds `hours` and `minutes` stand for; `None` when either is not a
/// whole number or minutes reach an hour.
pub(crate) fn parse_duration(hours: &str, minutes: &str) -> Option<u64> {
    let read = |s: &str| match s.trim() {
        "" => Some(0),
        s => s.parse::<u64>().ok(),
    };
    let (h, m) = (read(hours)?, read(minutes)?);
    (m < 60 && (h < 1_000_000 || (h == 1_000_000 && m == 0))).then(|| h * 3600 + m * 60)
}

/// Strict positive duration (`> 0`) for manual session log entries.
pub(crate) fn parse_positive_duration(hours: &str, minutes: &str) -> Option<u64> {
    parse_duration(hours, minutes).filter(|s| *s > 0)
}

fn parse_ym(raw: &str) -> Option<(i32, u32)> {
    let (y, m) = raw.trim().split_once('-')?;
    if y.len() != 4 || m.is_empty() || m.len() > 2 {
        return None;
    }
    let year = y.parse::<i32>().ok()?;
    let month = m.parse::<u32>().ok()?;
    ((MIN_YEAR..=MAX_YEAR).contains(&year) && (1..=12).contains(&month)).then_some((year, month))
}

/// Parse a user-typed `YYYY-MM-DD`, `YYYY-MM`, or `YYYY-MM..YYYY-MM` date string under `precision`.
pub(crate) fn parse_manual_date(
    precision: ManualPrecision,
    input: &str,
) -> Option<ManualSessionDate> {
    let raw = input.trim();
    match precision {
        ManualPrecision::Day => {
            let date = NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()?;
            (MIN_YEAR..=MAX_YEAR)
                .contains(&date.year())
                .then_some(ManualSessionDate::Day(date))
        }
        ManualPrecision::Month => {
            let (year, month) = parse_ym(raw)?;
            Some(ManualSessionDate::Month { year, month })
        }
        ManualPrecision::MonthRange => {
            if let Some((a, b)) = raw.split_once("..").or_else(|| raw.split_once(" to ")) {
                let (sy, sm) = parse_ym(a)?;
                let (ey, em) = parse_ym(b)?;
                if (ey, em) < (sy, sm) {
                    return None;
                }
                if (sy, sm) == (ey, em) {
                    return Some(ManualSessionDate::Month {
                        year: sy,
                        month: sm,
                    });
                }
                return Some(ManualSessionDate::MonthRange {
                    start_year: sy,
                    start_month: sm,
                    end_year: ey,
                    end_month: em,
                });
            }
            let (year, month) = parse_ym(raw)?;
            Some(ManualSessionDate::Month { year, month })
        }
    }
}

/// Format a [`ManualSessionDate`] back into its canonical editable text form.
pub(crate) fn format_date_input(date: ManualSessionDate) -> String {
    match date {
        ManualSessionDate::Day(d) => d.format("%Y-%m-%d").to_string(),
        ManualSessionDate::Month { year, month } => format!("{year:04}-{month:02}"),
        ManualSessionDate::MonthRange {
            start_year,
            start_month,
            end_year,
            end_month,
        } => format!("{start_year:04}-{start_month:02}..{end_year:04}-{end_month:02}"),
    }
}

/// Default input text for `precision` on `today`.
pub(crate) fn default_date_input(precision: ManualPrecision, today: NaiveDate) -> String {
    match precision {
        ManualPrecision::Day => today.format("%Y-%m-%d").to_string(),
        ManualPrecision::Month => format!("{:04}-{:02}", today.year(), today.month()),
        ManualPrecision::MonthRange => {
            let (sy, sm) = if today.month() == 1 {
                (today.year() - 1, 12)
            } else {
                (today.year(), today.month() - 1)
            };
            format!("{sy:04}-{sm:02}..{:04}-{:02}", today.year(), today.month())
        }
    }
}

/// Adapt the current date input string cleanly when toggling between Day, Month, and MonthRange modes.
pub(crate) fn convert_date_input(
    current: &str,
    target: ManualPrecision,
    today: NaiveDate,
) -> String {
    let trimmed = current.trim();
    match target {
        ManualPrecision::Month => {
            if let Some(ManualSessionDate::Day(d)) =
                parse_manual_date(ManualPrecision::Day, trimmed)
            {
                return format!("{:04}-{:02}", d.year(), d.month());
            }
            if let Some(ManualSessionDate::MonthRange {
                start_year,
                start_month,
                ..
            }) = parse_manual_date(ManualPrecision::MonthRange, trimmed)
            {
                return format!("{start_year:04}-{start_month:02}");
            }
            if let Some(m) = parse_manual_date(ManualPrecision::Month, trimmed) {
                return format_date_input(m);
            }
            default_date_input(ManualPrecision::Month, today)
        }
        ManualPrecision::MonthRange => {
            if let Some(r @ ManualSessionDate::MonthRange { .. }) =
                parse_manual_date(ManualPrecision::MonthRange, trimmed)
            {
                return format_date_input(r);
            }
            if let Some(ManualSessionDate::Month { year, month }) =
                parse_manual_date(ManualPrecision::Month, trimmed)
            {
                let (ey, em) = if month == 12 {
                    (year + 1, 1)
                } else {
                    (year, month + 1)
                };
                return format!("{year:04}-{month:02}..{ey:04}-{em:02}");
            }
            default_date_input(ManualPrecision::MonthRange, today)
        }
        ManualPrecision::Day => {
            if let Some(d) = parse_manual_date(ManualPrecision::Day, trimmed) {
                return format_date_input(d);
            }
            if let Some(ManualSessionDate::Month { year, month }) =
                parse_manual_date(ManualPrecision::Month, trimmed)
            {
                let day = if year == today.year() && month == today.month() {
                    today.day()
                } else {
                    1
                };
                if let Some(d) = NaiveDate::from_ymd_opt(year, month, day) {
                    return d.format("%Y-%m-%d").to_string();
                }
            }
            default_date_input(ManualPrecision::Day, today)
        }
    }
}

/// Short 3-letter English month name (`Jan`..`Dec`).
pub(crate) fn short_month(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => "",
    }
}

/// Localized display label for one logged manual session date.
pub(crate) fn format_entry_date(date: ManualSessionDate) -> SharedString {
    match date {
        ManualSessionDate::Day(d) => text::long_date(d),
        ManualSessionDate::Month { year, month } => {
            let d = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_default();
            text::month_year(d)
        }
        ManualSessionDate::MonthRange {
            start_year,
            start_month,
            end_year,
            end_month,
        } => {
            if start_year == end_year {
                format!(
                    "{} – {} {}",
                    short_month(start_month),
                    short_month(end_month),
                    start_year
                )
                .into()
            } else {
                format!(
                    "{} {} – {} {}",
                    short_month(start_month),
                    start_year,
                    short_month(end_month),
                    end_year
                )
                .into()
            }
        }
    }
}

/// Localized duration string (`2h 30m`).
pub(crate) fn format_playtime(seconds: u64) -> SharedString {
    text::duration(seconds)
}
