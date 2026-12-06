//! Messages, notices, and timestamps shown in the bottom panel.

use cellar_core::query::{DatabaseNotice, NoticeSeverity, QueryResultSummary};
use chrono::{DateTime, Local};

use crate::model::{TabKind, WorkspaceTab};
use crate::theme_tokens::{DynamicColor, ACCENT, INSERT, PROD, WARN};

/// The bottom panel's message level, which doubles as its filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MessageFilter {
    #[default]
    All,
    Success,
    Warning,
    Error,
    Info,
}

impl MessageFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Info => "info",
        }
    }

    /// Whether a message at `self` survives a `filter` selection.
    pub fn matches(self, filter: MessageFilter) -> bool {
        filter == Self::All || filter == self
    }
}

/// One line in the Messages panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelMessage {
    pub time: String,
    pub level: MessageFilter,
    pub source: &'static str,
    pub text: String,
    pub metrics: String,
}

/// The Messages lines a finished statement produces.
///
/// `query` marks a statement that ran through the query editor, which reports
/// its row limit up front; `row_limit` is that limit.
pub fn panel_messages(
    summary: &QueryResultSummary,
    query: bool,
    row_limit: u64,
) -> Vec<PanelMessage> {
    let duration = format_duration(summary.duration_ms as i64);
    let count = summary.rows_affected.unwrap_or(summary.row_count);
    let mut messages = query
        .then(|| PanelMessage {
            time: "—".into(),
            level: MessageFilter::Info,
            source: "client",
            text: format!(
                "Running statement with row limit {}.",
                format_number(row_limit)
            ),
            metrics: "-".into(),
        })
        .into_iter()
        .collect::<Vec<_>>();
    messages.push(PanelMessage {
        time: "—".into(),
        level: MessageFilter::Success,
        source: "execution",
        text: if summary.rows_affected.is_some() {
            format!("Query OK: {} affected in {duration}.", format_rows(count))
        } else {
            format!("Returned {} in {duration}.", format_rows(count))
        },
        metrics: format!("{} ms | {}", summary.duration_ms, format_rows(count)),
    });
    if summary.truncated {
        messages.push(PanelMessage {
            time: "—".into(),
            level: MessageFilter::Warning,
            source: "execution",
            text: format!(
                "Result hit row limit {}; showing first {}.",
                format_number(row_limit),
                format_rows(summary.row_count)
            ),
            metrics: format!(
                "{} ms | {}",
                summary.duration_ms,
                format_rows(summary.row_count)
            ),
        });
    }
    messages
}

/// "1 row" or "1,000 rows".
pub fn format_rows(count: u64) -> String {
    format!(
        "{} row{}",
        format_number(count),
        if count == 1 { "" } else { "s" }
    )
}

/// Thousands-grouped decimal, as the panel and status bar show counts.
pub fn format_number(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// The message filter a database notice reports into.
pub fn notice_filter(severity: &NoticeSeverity) -> MessageFilter {
    match severity {
        NoticeSeverity::Panic | NoticeSeverity::Fatal | NoticeSeverity::Error => {
            MessageFilter::Error
        }
        NoticeSeverity::Warning => MessageFilter::Warning,
        _ => MessageFilter::Info,
    }
}

/// Tint for a message level.
pub fn message_level_color(level: MessageFilter) -> DynamicColor {
    match level {
        MessageFilter::Success => INSERT,
        MessageFilter::Warning => WARN,
        MessageFilter::Error => PROD,
        MessageFilter::Info | MessageFilter::All => ACCENT,
    }
}

/// Severities present in `notices`, most severe first, capped at four so the
/// notice header stays on one line.
pub fn notice_counts(notices: &[DatabaseNotice]) -> Vec<(NoticeSeverity, usize)> {
    [
        NoticeSeverity::Panic,
        NoticeSeverity::Fatal,
        NoticeSeverity::Error,
        NoticeSeverity::Warning,
        NoticeSeverity::Notice,
        NoticeSeverity::Info,
        NoticeSeverity::Log,
        NoticeSeverity::Debug,
        NoticeSeverity::Unknown,
    ]
    .into_iter()
    .filter_map(|severity| {
        let count = notices
            .iter()
            .filter(|notice| notice.severity == severity)
            .count();
        (count > 0).then_some((severity, count))
    })
    .take(4)
    .collect()
}

/// Lowercase name of a notice severity.
pub fn notice_severity_label(severity: &NoticeSeverity) -> &'static str {
    match severity {
        NoticeSeverity::Panic => "panic",
        NoticeSeverity::Fatal => "fatal",
        NoticeSeverity::Error => "error",
        NoticeSeverity::Warning => "warning",
        NoticeSeverity::Notice => "notice",
        NoticeSeverity::Info => "info",
        NoticeSeverity::Log => "log",
        NoticeSeverity::Debug => "debug",
        NoticeSeverity::Unknown => "unknown",
    }
}

/// The notice's message plus its detail and hint, on one line.
pub fn notice_text(notice: &DatabaseNotice) -> String {
    let mut text = notice.message.clone();
    if let Some(detail) = &notice.detail {
        text.push_str("  detail: ");
        text.push_str(detail);
    }
    if let Some(hint) = &notice.hint {
        text.push_str("  hint: ");
        text.push_str(hint);
    }
    text
}

/// Local `HH:MM:SS.mmm` for a notice timestamp, falling back to the raw prefix.
pub fn format_notice_time(timestamp: &str) -> String {
    DateTime::parse_from_rfc3339(timestamp).map_or_else(
        |_| timestamp.chars().take(12).collect(),
        |time| {
            time.with_timezone(&Local)
                .format("%H:%M:%S%.3f")
                .to_string()
        },
    )
}

/// The database a tab browses, if it has one (snapshots do not).
pub fn tab_database(tab: &WorkspaceTab) -> Option<&str> {
    match &tab.kind {
        TabKind::Table { target, .. } => Some(&target.database),
        TabKind::Query { target, .. } => Some(&target.database),
        TabKind::ErDiagram { target, .. } => Some(&target.database),
        TabKind::SchemaCompare { config, .. } => config
            .target
            .database()
            .or_else(|| config.source.database()),
    }
}

/// Duration as the panel and history list show it.
pub fn format_duration(ms: i64) -> String {
    if ms < 1_000 {
        format!("{ms} ms")
    } else if ms < 10_000 {
        format!("{:.2} s", ms as f64 / 1_000.)
    } else {
        format!("{:.1} s", ms as f64 / 1_000.)
    }
}

/// Local `Mon D, HH:MM` for a history entry.
pub fn format_history_time(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).map_or_else(
        || ms.to_string(),
        |time| {
            time.with_timezone(&Local)
                .format("%b %-d, %H:%M")
                .to_string()
        },
    )
}

#[cfg(test)]
mod tests {
    use cellar_core::query::{DatabaseNotice, NoticeSeverity, QueryResultSummary};

    use super::{
        format_duration, format_number, format_rows, notice_counts, notice_filter,
        notice_severity_label, notice_text, panel_messages, MessageFilter,
    };

    fn notice(severity: NoticeSeverity, message: &str) -> DatabaseNotice {
        DatabaseNotice {
            severity,
            code: None,
            message: message.into(),
            detail: None,
            hint: None,
            timestamp: String::new(),
            connection_id: None,
            database: None,
            query_id: None,
        }
    }

    #[test]
    fn notice_severities_use_the_classic_message_filter_groups() {
        assert_eq!(notice_filter(&NoticeSeverity::Fatal), MessageFilter::Error);
        assert_eq!(
            notice_filter(&NoticeSeverity::Warning),
            MessageFilter::Warning
        );
        assert_eq!(notice_filter(&NoticeSeverity::Notice), MessageFilter::Info);
        assert!(MessageFilter::Warning.matches(MessageFilter::All));
        assert!(MessageFilter::Warning.matches(MessageFilter::Warning));
        assert!(!MessageFilter::Error.matches(MessageFilter::Warning));
        assert_eq!(MessageFilter::Success.label(), "success");
    }

    #[test]
    fn history_durations_match_the_classic_display() {
        assert_eq!(format_duration(42), "42 ms");
        assert_eq!(format_duration(1_234), "1.23 s");
        assert_eq!(format_duration(12_345), "12.3 s");
    }

    #[test]
    fn counts_group_thousands_and_pluralize() {
        assert_eq!(format_number(0), "0");
        assert_eq!(format_number(999), "999");
        assert_eq!(format_number(1_000), "1,000");
        assert_eq!(format_number(1_234_567), "1,234,567");
        assert_eq!(format_rows(1), "1 row");
        assert_eq!(format_rows(1_000), "1,000 rows");
    }

    #[test]
    fn completion_messages_match_classic_wording_and_separate_notices() {
        let messages = panel_messages(
            &QueryResultSummary {
                notices: vec![notice(NoticeSeverity::Notice, "hello")],
                notice_capture: cellar_core::query::NoticeCapture::supported(),
                rows_affected: None,
                duration_ms: 1_234,
                truncated: false,
                total_rows: None,
                row_count: 1_000,
            },
            true,
            10_000,
        );
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].text, "Running statement with row limit 10,000.");
        assert_eq!(messages[1].text, "Returned 1,000 rows in 1.23 s.");
        assert_eq!(messages[1].metrics, "1234 ms | 1,000 rows");

        let truncated = panel_messages(
            &QueryResultSummary {
                notices: Vec::new(),
                notice_capture: cellar_core::query::NoticeCapture::supported(),
                rows_affected: Some(3),
                duration_ms: 5,
                truncated: true,
                total_rows: None,
                row_count: 500,
            },
            false,
            500,
        );
        assert_eq!(truncated.len(), 2);
        assert_eq!(truncated[0].text, "Query OK: 3 rows affected in 5 ms.");
        assert_eq!(
            truncated[1].text,
            "Result hit row limit 500; showing first 500 rows."
        );
        assert_eq!(truncated[1].level, MessageFilter::Warning);
    }

    #[test]
    fn notice_header_keeps_canonical_severity_order_and_limit() {
        let counts = notice_counts(&[
            notice(NoticeSeverity::Info, ""),
            notice(NoticeSeverity::Error, ""),
            notice(NoticeSeverity::Warning, ""),
            notice(NoticeSeverity::Fatal, ""),
            notice(NoticeSeverity::Notice, ""),
        ]);
        assert_eq!(counts.len(), 4);
        assert_eq!(counts[0], (NoticeSeverity::Fatal, 1));
        assert_eq!(counts[1], (NoticeSeverity::Error, 1));
        assert_eq!(counts[2], (NoticeSeverity::Warning, 1));
        assert_eq!(counts[3], (NoticeSeverity::Notice, 1));
    }

    #[test]
    fn notice_text_appends_detail_and_hint() {
        let mut notice = notice(NoticeSeverity::Error, "boom");
        assert_eq!(notice_text(&notice), "boom");
        notice.detail = Some("stack".into());
        notice.hint = Some("retry".into());
        assert_eq!(notice_text(&notice), "boom  detail: stack  hint: retry");
        assert_eq!(notice_severity_label(&NoticeSeverity::Warning), "warning");
        assert_eq!(notice_severity_label(&NoticeSeverity::Unknown), "unknown");
    }
}
