//! Table workspace helpers: preset identity, the quick filter, page labels, and
//! the small conversions the table menus and footer need.

use cellar_core::{
    query::{TableFilterClause, TableFilterOperator, TableSortClause},
    schema::Table,
    value::CellValue,
};
use serde::{Deserialize, Serialize};

use crate::model::{TabKind, TablePage, TableTarget, WorkspaceTab};

/// A saved table filter, sort, and quick filter combination.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct FilterPreset {
    pub name: String,
    pub filters: Vec<TableFilterClause>,
    pub sort: Option<TableSortClause>,
    #[serde(default)]
    pub quick_filter: String,
    #[serde(default)]
    pub quick_column: Option<usize>,
}

impl FilterPreset {
    /// Whether this preset is exactly what the tab is currently showing.
    pub fn matches(
        &self,
        filters: &[TableFilterClause],
        sort: Option<&TableSortClause>,
        quick_filter: &str,
        quick_column: Option<usize>,
    ) -> bool {
        self.filters == filters
            && self.sort.as_ref() == sort
            && self.quick_filter == quick_filter
            && self.quick_column == quick_column
    }
}

/// The saved state a table workspace is currently showing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableFilterState {
    pub filters: Vec<TableFilterClause>,
    pub sort: Option<TableSortClause>,
    pub quick_filter: String,
    pub quick_column: Option<usize>,
}

/// The name of the preset matching the current state, if any.
pub fn active_filter_preset(presets: &[FilterPreset], state: &TableFilterState) -> Option<String> {
    presets
        .iter()
        .find(|preset| {
            preset.matches(
                &state.filters,
                state.sort.as_ref(),
                &state.quick_filter,
                state.quick_column,
            )
        })
        .map(|preset| preset.name.clone())
}

/// The key saved presets and layouts are stored under.
pub fn table_key(target: &TableTarget) -> String {
    format!(
        "{}::{}.{}.{}",
        target.connection_id, target.database, target.schema, target.table
    )
}

/// The table target of `tab_id`, when that tab browses a table.
pub fn table_target(tabs: &[WorkspaceTab], tab_id: u64) -> Option<&TableTarget> {
    tabs.iter().find_map(|tab| match &tab.kind {
        TabKind::Table { target, .. } if tab.id == tab_id => Some(target),
        _ => None,
    })
}

/// Text columns get a `contains` quick filter; everything else an equality.
pub fn quick_filter_operator(data_type: &str) -> TableFilterOperator {
    let data_type = data_type.to_ascii_lowercase();
    if ["char", "text", "string", "uuid"]
        .iter()
        .any(|kind| data_type.contains(kind))
    {
        TableFilterOperator::Contains
    } else {
        TableFilterOperator::Equals
    }
}

pub fn is_text_type(data_type: &str) -> bool {
    quick_filter_operator(data_type) == TableFilterOperator::Contains
}

/// The clause a quick-filter box turns into.
///
/// A bare number filters the primary key (or a column named `id`) by equality;
/// everything else filters the chosen text column, or the first text column.
pub fn quick_filter_clause(
    table: &Table,
    value: &str,
    text_column: usize,
) -> Option<TableFilterClause> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let digits = value.strip_prefix('-').unwrap_or(value);
    if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
        let id = table.primary_key.first().or_else(|| {
            table
                .columns
                .iter()
                .find(|column| column.name.eq_ignore_ascii_case("id"))
                .map(|column| &column.name)
        });
        if let Some(column) = id {
            return Some(TableFilterClause {
                column: column.clone(),
                operator: TableFilterOperator::Equals,
                value: Some(value.into()),
            });
        }
    }
    let column = table
        .columns
        .get(text_column)
        .filter(|column| is_text_type(&column.data_type))
        .or_else(|| {
            table
                .columns
                .iter()
                .find(|column| is_text_type(&column.data_type))
        })?;
    Some(TableFilterClause {
        column: column.name.clone(),
        operator: TableFilterOperator::Contains,
        value: Some(value.into()),
    })
}

/// The footer's row-range label.
pub fn page_label(page: TablePage) -> String {
    if page.rows == 0 {
        return "0 rows".into();
    }
    let first = u64::from(page.offset) + 1;
    let last = u64::from(page.offset) + u64::from(page.rows);
    match page.total_rows {
        Some(total) => format!("{first}–{last} of {total}"),
        None => format!("{first}–{last}"),
    }
}

/// The filter bar's display text for an operator.
pub fn operator_label(operator: TableFilterOperator) -> &'static str {
    match operator {
        TableFilterOperator::Equals => "=",
        TableFilterOperator::NotEquals => "≠",
        TableFilterOperator::Contains => "contains",
        TableFilterOperator::NotContains => "not contains",
        TableFilterOperator::StartsWith => "starts with",
        TableFilterOperator::EndsWith => "ends with",
        TableFilterOperator::Like => "like",
        TableFilterOperator::IsNull => "is null",
        TableFilterOperator::IsNotNull => "is not null",
        TableFilterOperator::GreaterThan => ">",
        TableFilterOperator::GreaterThanOrEqual => "≥",
        TableFilterOperator::LessThan => "<",
        TableFilterOperator::LessThanOrEqual => "≤",
    }
}

/// Index and name of every column, sorted case-insensitively for the column
/// menus.
pub fn sorted_columns(table: &Table) -> Vec<(usize, String)> {
    let mut columns: Vec<(usize, String)> = table
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| (index, column.name.clone()))
        .collect();
    columns.sort_by_key(|column| column.1.to_lowercase());
    columns
}

/// Text form of a foreign-key cell used to filter the referenced table.
/// Booleans stay out: text filters cannot preserve native boolean binding
/// across engines.
pub fn lookup_value_text(value: &CellValue) -> Option<String> {
    match value {
        CellValue::Null | CellValue::Bool(_) => None,
        CellValue::Int(value) => Some(value.to_string()),
        CellValue::Float(value) if value.is_finite() => Some(value.to_string()),
        CellValue::Float(_) => None,
        CellValue::Numeric(value) | CellValue::Text(value) => Some(value.clone()),
        CellValue::Bytes(value) => Some(format!(
            "\\x{}",
            value
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        )),
        CellValue::Json(value) => Some(value.to_string()),
        CellValue::Uuid(value) => Some(value.to_string()),
        CellValue::Date(value) => Some(value.to_string()),
        CellValue::Time(value) => Some(value.to_string()),
        CellValue::Timestamp(value) => Some(value.to_string()),
        CellValue::TimestampTz(value) => Some(value.to_rfc3339()),
    }
}

#[cfg(test)]
mod tests {
    use cellar_core::{
        query::{TableFilterOperator, TableSortClause},
        schema::{Column, Table},
        value::CellValue,
    };

    use super::{
        active_filter_preset, lookup_value_text, operator_label, page_label, quick_filter_clause,
        quick_filter_operator, sorted_columns, table_key, table_target, FilterPreset,
        TableFilterState,
    };
    use crate::model::{TablePage, TableTarget, WorkspaceTab};

    fn column(name: &str, data_type: &str, primary: bool) -> Column {
        Column {
            name: name.into(),
            data_type: data_type.into(),
            nullable: false,
            default: None,
            is_primary_key: primary,
            ordinal: 0,
            comment: None,
        }
    }

    fn people_table() -> Table {
        Table {
            name: "people".into(),
            schema: "public".into(),
            row_count: None,
            columns: vec![
                column("id", "int8", true),
                column("name", "text", false),
                column("bio", "varchar", false),
            ],
            primary_key: vec!["id".into()],
            foreign_keys: vec![],
            indexes: vec![],
        }
    }

    fn target() -> TableTarget {
        TableTarget {
            connection_id: "c".into(),
            database: "db".into(),
            schema: "dbo".into(),
            table: "users".into(),
        }
    }

    #[test]
    fn preset_key_matches_the_classic_table_identity() {
        assert_eq!(table_key(&target()), "c::db.dbo.users");
    }

    #[test]
    fn quick_filter_matches_classic_id_and_text_routing() {
        let table = people_table();
        let numeric = quick_filter_clause(&table, "42", 1).expect("numeric clause");
        let text = quick_filter_clause(&table, "Ada", 1).expect("text clause");
        assert_eq!(
            (numeric.column.as_str(), numeric.operator),
            ("id", TableFilterOperator::Equals)
        );
        assert_eq!(
            (text.column.as_str(), text.operator),
            ("name", TableFilterOperator::Contains)
        );
        assert_eq!(quick_filter_operator("uuid"), TableFilterOperator::Contains);
        assert_eq!(quick_filter_operator("int4"), TableFilterOperator::Equals);
        assert!(quick_filter_clause(&table, "   ", 1).is_none());
        // An out-of-range or numeric hint falls back to the first text column.
        let fallback = quick_filter_clause(&table, "Ada", 0).expect("fallback clause");
        assert_eq!(fallback.column, "name");
        // Without a primary key or `id`, numbers fall through to text matching.
        let mut people = people_table();
        people.primary_key.clear();
        let by_id = quick_filter_clause(&people, "42", 1).expect("id column clause");
        assert_eq!(by_id.column, "id");
        assert_eq!(by_id.operator, TableFilterOperator::Equals);
    }

    #[test]
    fn active_preset_matches_every_part_of_the_state() {
        let preset = FilterPreset {
            name: "Admins".into(),
            filters: Vec::new(),
            sort: Some(TableSortClause {
                column: "name".into(),
                direction: cellar_core::query::SortDirection::Asc,
            }),
            quick_filter: "Ada".into(),
            quick_column: Some(1),
        };
        let state = TableFilterState {
            filters: Vec::new(),
            sort: preset.sort.clone(),
            quick_filter: "Ada".into(),
            quick_column: Some(1),
        };
        assert_eq!(
            active_filter_preset(std::slice::from_ref(&preset), &state).as_deref(),
            Some("Admins")
        );
        let drifted = TableFilterState {
            quick_filter: "Grace".into(),
            ..state
        };
        assert_eq!(active_filter_preset(&[preset], &drifted), None);
    }

    #[test]
    fn page_labels_cover_empty_first_and_total_pages() {
        assert_eq!(
            page_label(TablePage {
                offset: 0,
                limit: 500,
                rows: 0,
                total_rows: Some(0),
            }),
            "0 rows"
        );
        assert_eq!(
            page_label(TablePage {
                offset: 0,
                limit: 500,
                rows: 500,
                total_rows: None,
            }),
            "1–500"
        );
        assert_eq!(
            page_label(TablePage {
                offset: 500,
                limit: 500,
                rows: 120,
                total_rows: Some(620),
            }),
            "501–620 of 620"
        );
    }

    #[test]
    fn columns_sort_case_insensitively_and_keep_their_index() {
        let mut table = people_table();
        table.columns.push(column("Age", "int4", false));
        assert_eq!(
            sorted_columns(&table),
            vec![
                (3, "Age".to_owned()),
                (2, "bio".to_owned()),
                (0, "id".to_owned()),
                (1, "name".to_owned()),
            ]
        );
    }

    #[test]
    fn boolean_foreign_keys_cannot_be_converted_to_text_filters() {
        assert_eq!(lookup_value_text(&CellValue::Bool(true)), None);
        assert_eq!(lookup_value_text(&CellValue::Bool(false)), None);
        assert_eq!(lookup_value_text(&CellValue::Int(1)), Some("1".into()));
        assert_eq!(
            lookup_value_text(&CellValue::Text("true".into())),
            Some("true".into())
        );
        assert_eq!(lookup_value_text(&CellValue::Null), None);
        assert_eq!(
            lookup_value_text(&CellValue::Bytes(vec![1, 255])),
            Some("\\x01ff".into())
        );
    }

    #[test]
    fn operator_labels_are_the_classic_symbols() {
        assert_eq!(operator_label(TableFilterOperator::Equals), "=");
        assert_eq!(operator_label(TableFilterOperator::NotEquals), "≠");
        assert_eq!(operator_label(TableFilterOperator::Contains), "contains");
        assert_eq!(operator_label(TableFilterOperator::LessThanOrEqual), "≤");
    }

    #[test]
    fn table_target_lookup_only_matches_table_tabs() {
        let tabs = vec![WorkspaceTab {
            id: 7,
            title: "users".into(),
            pinned: false,
            kind: crate::model::TabKind::Table {
                target: target(),
                state: crate::model::TableLoadState::Loading,
                page: TablePage::default(),
            },
        }];
        assert_eq!(
            table_target(&tabs, 7).map(|target| target.table.as_str()),
            Some("users")
        );
        assert_eq!(table_target(&tabs, 8), None);
    }
}
