//! Input kinds and value conversion for the query parameters prompt.

use std::collections::HashSet;

use cellar_core::{query::DetectedParameter, schema::Database, value::CellValue};

/// The control kind a detected parameter gets, which decides how its text is
/// parsed into a cell value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParamKind {
    Text,
    Number,
    Boolean,
    Date,
    Null,
}

impl ParamKind {
    /// The kind the type button cycles to.
    pub fn next(self) -> Self {
        match self {
            Self::Text => Self::Number,
            Self::Number => Self::Boolean,
            Self::Boolean => Self::Date,
            Self::Date => Self::Null,
            Self::Null => Self::Text,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Number => "Number",
            Self::Boolean => "Boolean",
            Self::Date => "Date",
            Self::Null => "NULL",
        }
    }
}

/// The kind a column type maps to when a parameter names a known column.
pub fn param_kind_for_type(data_type: &str) -> ParamKind {
    let kind = data_type.to_ascii_lowercase();
    if matches!(kind.as_str(), "bool" | "boolean") {
        ParamKind::Boolean
    } else if kind == "date" {
        ParamKind::Date
    } else if [
        "int", "serial", "oid", "float", "double", "real", "numeric", "decimal", "money",
    ]
    .iter()
    .any(|needle| kind.contains(needle))
        && !kind.contains("interval")
    {
        ParamKind::Number
    } else {
        ParamKind::Text
    }
}

/// Infers a kind from the columns a parameter's hint names, across the
/// connection's databases. An ambiguous or unknown hint stays Text.
pub fn infer_param_kind(
    parameter: &DetectedParameter,
    databases: &[Database],
    database: Option<&str>,
) -> ParamKind {
    let Some(hint) = parameter.column_hint.as_deref() else {
        return ParamKind::Text;
    };
    let mut kinds = HashSet::new();
    for db in databases
        .iter()
        .filter(|db| database.is_none_or(|name| db.name == name))
    {
        for schema in &db.schemas {
            for table in &schema.tables {
                for column in &table.columns {
                    if column.name.eq_ignore_ascii_case(hint) {
                        kinds.insert(param_kind_for_type(&column.data_type));
                    }
                }
            }
        }
    }
    if kinds.len() == 1 {
        *kinds.iter().next().expect("one inferred kind")
    } else {
        ParamKind::Text
    }
}

/// Converts the prompt's raw text into the typed value the driver binds.
pub fn parameter_value(kind: ParamKind, placeholder: &str, raw: &str) -> Result<CellValue, String> {
    match kind {
        ParamKind::Text if raw.is_empty() => {
            Err(format!("Enter a value for {placeholder} or choose NULL"))
        }
        ParamKind::Text => Ok(CellValue::Text(raw.to_owned())),
        ParamKind::Number => {
            let value = raw.trim();
            if let Ok(value) = value.parse::<i64>() {
                Ok(CellValue::Int(value))
            } else {
                value
                    .parse::<f64>()
                    .map(CellValue::Float)
                    .map_err(|_| format!("{placeholder} needs a valid number"))
            }
        }
        ParamKind::Boolean => raw
            .trim()
            .parse::<bool>()
            .map(CellValue::Bool)
            .map_err(|_| format!("{placeholder} must be true or false")),
        ParamKind::Date => chrono::NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
            .map(CellValue::Date)
            .map_err(|_| format!("{placeholder} must use YYYY-MM-DD")),
        ParamKind::Null => Ok(CellValue::Null),
    }
}

#[cfg(test)]
mod tests {
    use cellar_core::{
        query::{DetectedParameter, ParameterStyle},
        schema::{Column, Database, Schema, Table},
        value::CellValue,
    };

    use super::{infer_param_kind, param_kind_for_type, parameter_value, ParamKind};

    fn parameter(hint: Option<&str>) -> DetectedParameter {
        DetectedParameter {
            name: hint.unwrap_or("1").to_owned(),
            placeholder: hint.map_or_else(|| "$1".into(), |hint| format!("${hint}")),
            style: ParameterStyle::Named,
            ordinal: 1,
            column_hint: hint.map(str::to_owned),
        }
    }

    fn database(name: &str, is_default: bool, columns: &[(&str, &str)]) -> Database {
        Database {
            name: name.into(),
            is_default,
            schemas: vec![Schema {
                name: "public".into(),
                tables: vec![Table {
                    name: "users".into(),
                    schema: "public".into(),
                    row_count: None,
                    columns: columns
                        .iter()
                        .map(|(name, data_type)| Column {
                            name: (*name).into(),
                            data_type: (*data_type).into(),
                            nullable: true,
                            default: None,
                            is_primary_key: false,
                            ordinal: 1,
                            comment: None,
                        })
                        .collect(),
                    primary_key: Vec::new(),
                    foreign_keys: Vec::new(),
                    indexes: Vec::new(),
                }],
                views: Vec::new(),
            }],
        }
    }

    #[test]
    fn infers_safe_parameter_kinds_from_database_types() {
        assert_eq!(param_kind_for_type("int8"), ParamKind::Number);
        assert_eq!(param_kind_for_type("boolean"), ParamKind::Boolean);
        assert_eq!(param_kind_for_type("date"), ParamKind::Date);
        assert_eq!(param_kind_for_type("interval"), ParamKind::Text);
        assert_eq!(param_kind_for_type("money"), ParamKind::Number);
    }

    #[test]
    fn kinds_cycle_through_every_prompt_kind() {
        assert_eq!(ParamKind::Text.next(), ParamKind::Number);
        assert_eq!(ParamKind::Number.next(), ParamKind::Boolean);
        assert_eq!(ParamKind::Boolean.next(), ParamKind::Date);
        assert_eq!(ParamKind::Date.next(), ParamKind::Null);
        assert_eq!(ParamKind::Null.next(), ParamKind::Text);
        assert_eq!(ParamKind::Null.label(), "NULL");
    }

    #[test]
    fn hints_infer_a_kind_only_when_unambiguous() {
        let databases = [
            database("app", true, &[("id", "int8"), ("created", "date")]),
            database("other", false, &[("id", "uuid")]),
        ];
        assert_eq!(
            infer_param_kind(&parameter(Some("created")), &databases, None),
            ParamKind::Date
        );
        assert_eq!(
            infer_param_kind(&parameter(Some("id")), &databases, None),
            ParamKind::Text
        );
        assert_eq!(
            infer_param_kind(&parameter(Some("id")), &databases, Some("app")),
            ParamKind::Number
        );
        assert_eq!(
            infer_param_kind(&parameter(Some("missing")), &databases, None),
            ParamKind::Text
        );
        assert_eq!(
            infer_param_kind(&parameter(None), &databases, None),
            ParamKind::Text
        );
    }

    #[test]
    fn prompt_text_becomes_typed_cell_values() {
        assert_eq!(
            parameter_value(ParamKind::Text, "$1", "abc"),
            Ok(CellValue::Text("abc".into()))
        );
        assert!(parameter_value(ParamKind::Text, "$1", "").is_err());
        assert_eq!(
            parameter_value(ParamKind::Number, "$1", " 42 "),
            Ok(CellValue::Int(42))
        );
        assert_eq!(
            parameter_value(ParamKind::Number, "$1", "1.5"),
            Ok(CellValue::Float(1.5))
        );
        assert_eq!(
            parameter_value(ParamKind::Number, "$1", "nope"),
            Err("$1 needs a valid number".into())
        );
        assert_eq!(
            parameter_value(ParamKind::Boolean, "$1", "true"),
            Ok(CellValue::Bool(true))
        );
        assert!(parameter_value(ParamKind::Boolean, "$1", "yes").is_err());
        assert_eq!(
            parameter_value(ParamKind::Date, "$1", "2026-01-31"),
            Ok(CellValue::Date(
                chrono::NaiveDate::from_ymd_opt(2026, 1, 31).expect("date")
            ))
        );
        assert_eq!(
            parameter_value(ParamKind::Date, "$1", "31/01/2026"),
            Err("$1 must use YYYY-MM-DD".into())
        );
        assert_eq!(
            parameter_value(ParamKind::Null, "$1", "x"),
            Ok(CellValue::Null)
        );
    }
}
