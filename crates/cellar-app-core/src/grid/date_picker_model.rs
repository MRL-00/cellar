//! Calendar state and temporal parsing for the grid's inline date/time editor.

use chrono::{Datelike, Local, NaiveDate};

/// Which temporal controls the inline editor shows for a column type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateEditorKind {
    Date,
    DateTime,
    Time,
}

impl DateEditorKind {
    /// Whether the editor also exposes a free-form time input.
    pub fn has_time(self) -> bool {
        matches!(self, Self::DateTime | Self::Time)
    }

    /// Height the popover needs, in logical pixels.
    pub fn picker_height(self) -> f32 {
        match self {
            Self::Time => 112.,
            Self::DateTime => 328.,
            Self::Date => 284.,
        }
    }
}

/// Month cursor and current pick for an open date editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateEditor {
    pub kind: DateEditorKind,
    /// First day of the month being shown.
    pub month: NaiveDate,
    pub selected: Option<NaiveDate>,
}

impl DateEditor {
    /// Opens the editor for a raw column value, defaulting to today.
    pub fn new(kind: DateEditorKind, raw: &str) -> Self {
        let selected = parse_date(raw);
        let base = selected.unwrap_or_else(|| Local::now().date_naive());
        Self {
            kind,
            month: base.with_day(1).expect("valid date has a first day"),
            selected,
        }
    }

    /// Moves the visible month by `delta`, wrapping across years.
    pub fn shift_month(&mut self, delta: i32) {
        let month = self.month.month0() as i32 + delta;
        let year = self.month.year() + month.div_euclid(12);
        let month = month.rem_euclid(12) as u32 + 1;
        self.month = NaiveDate::from_ymd_opt(year, month, 1).expect("normalized month is valid");
    }

    /// The value the editor commits, given the time input's text.
    pub fn value(&self, time: &str) -> Option<String> {
        match self.kind {
            DateEditorKind::Date => self
                .selected
                .map(|date| date.format("%Y-%m-%d").to_string()),
            DateEditorKind::DateTime => self
                .selected
                .map(|date| format!("{}T{}", date.format("%Y-%m-%d"), normalized_time(time))),
            DateEditorKind::Time => Some(normalized_time(time)),
        }
    }

    /// The six-week day grid drawn for the visible month. The first date is the
    /// Monday on or before the first of the month.
    pub fn month_days(&self) -> Vec<NaiveDate> {
        let offset = self.month.weekday().num_days_from_monday() as i64;
        let first = self.month - chrono::Duration::days(offset);
        (0..42)
            .map(|index| first + chrono::Duration::days(index))
            .collect()
    }

    /// Whether a calendar cell is part of the visible month.
    pub fn in_month(&self, date: NaiveDate) -> bool {
        date.month() == self.month.month()
    }
}

/// The editor kind a column's engine-native type calls for.
pub fn date_editor_kind(data_type: &str) -> Option<DateEditorKind> {
    let kind = data_type.trim().to_ascii_lowercase();
    if kind == "date" {
        Some(DateEditorKind::Date)
    } else if kind.starts_with("timestamp") || kind.contains("datetime") {
        Some(DateEditorKind::DateTime)
    } else if kind == "time" || kind.starts_with("time(") || kind.starts_with("time ") {
        Some(DateEditorKind::Time)
    } else {
        None
    }
}

/// Seeds a time input from any text holding `HH:MM`, defaulting to midnight.
pub fn parse_time(raw: &str) -> String {
    raw.as_bytes()
        .windows(5)
        .position(|window| {
            window[0].is_ascii_digit()
                && window[1].is_ascii_digit()
                && window[2] == b':'
                && window[3].is_ascii_digit()
                && window[4].is_ascii_digit()
        })
        .map_or_else(
            || "00:00:00".into(),
            |start| {
                let end = (start + 8).min(raw.len());
                let value = &raw[start..end];
                if value.len() >= 8 && value.as_bytes().get(5) == Some(&b':') {
                    value[..8].to_owned()
                } else {
                    format!("{}:00", &raw[start..start + 5])
                }
            },
        )
}

fn parse_date(raw: &str) -> Option<NaiveDate> {
    (raw.len() >= 10)
        .then(|| &raw[..10])
        .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
}

fn normalized_time(raw: &str) -> String {
    let parsed = parse_time(raw);
    let mut parts = parsed
        .split(':')
        .filter_map(|part| part.parse::<u32>().ok());
    let hour = parts.next().unwrap_or(0).min(23);
    let minute = parts.next().unwrap_or(0).min(59);
    let second = parts.next().unwrap_or(0).min(59);
    format!("{hour:02}:{minute:02}:{second:02}")
}

#[cfg(test)]
mod tests {
    use super::{date_editor_kind, parse_time, DateEditor, DateEditorKind};

    #[test]
    fn date_editor_recognizes_and_formats_classic_temporal_types() {
        assert_eq!(date_editor_kind("date"), Some(DateEditorKind::Date));
        assert_eq!(
            date_editor_kind("timestamp with time zone"),
            Some(DateEditorKind::DateTime)
        );
        assert_eq!(date_editor_kind("time(6)"), Some(DateEditorKind::Time));
        assert_eq!(date_editor_kind("int4"), None);
        assert_eq!(parse_time("2026-08-15T05:04"), "05:04:00");
        assert_eq!(parse_time("nothing"), "00:00:00");
        let editor = DateEditor::new(DateEditorKind::DateTime, "2026-08-15 05:04:03");
        assert_eq!(
            editor.value("25:99:99").as_deref(),
            Some("2026-08-15T23:59:59")
        );
        let date = DateEditor::new(DateEditorKind::Date, "2026-08-15");
        assert_eq!(date.value(""), Some("2026-08-15".into()));
        let time = DateEditor::new(DateEditorKind::Time, "");
        assert_eq!(time.value("07:05").as_deref(), Some("07:05:00"));
    }

    #[test]
    fn month_navigation_wraps_and_covers_six_weeks() {
        let mut editor = DateEditor::new(DateEditorKind::Date, "2026-01-31");
        assert_eq!(editor.month.to_string(), "2026-01-01");
        editor.shift_month(-1);
        assert_eq!(editor.month.to_string(), "2025-12-01");
        editor.shift_month(13);
        assert_eq!(editor.month.to_string(), "2027-01-01");
        let days = editor.month_days();
        assert_eq!(days.len(), 42);
        assert_eq!(days[0].to_string(), "2026-12-28");
        assert!(editor.in_month(days[4]));
        assert!(!editor.in_month(days[0]));
        assert_eq!(DateEditorKind::Date.picker_height(), 284.);
        assert_eq!(DateEditorKind::DateTime.picker_height(), 328.);
        assert_eq!(DateEditorKind::Time.picker_height(), 112.);
        assert!(DateEditorKind::Time.has_time());
        assert!(!DateEditorKind::Date.has_time());
    }
}
