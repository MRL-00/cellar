//! Result-column enrichment from catalog metadata, plus the Structure-tab
//! summary the bottom panel shows for the active table.
//!
//! Drivers describe their result sets through `ColumnMeta`, and several of them
//! (SQL Server in particular) can only report a wire-level type: `bit`, `guid`,
//! `nvarchar`, `intn`. Where the driver's name carries no information at all the
//! catalog fills the gap.
//!
//! The merge never invents a type and never *lengthens* a usable one: a driver
//! that already says `guid`, `bit`, `nvarchar`, `datetime`, or `int` keeps that
//! exact, concise display type, which is what GPUI's headers render. Replacing
//! `guid` with `uniqueidentifier` or `nvarchar` with `nvarchar(max)` only ate
//! header space and pushed the type label out of the column.

use cellar_core::schema::{Column, Database, Table};
use cellar_core::value::ColumnMeta;

use crate::state::CellarApp;

/// Wire types that carry no information about the column's SQL type. A driver
/// that only knows this much leaves the catalog as the only real source.
const GENERIC_TYPES: &[&str] = &[
    "",
    "any",
    "unknown",
    "unknown type",
    "object",
    "string",
    "t",
    "text",
    "value",
    "variant",
];

/// Wire types that name a *nullable wrapper* rather than the column's own type:
/// tiberius' `bitn`/`intn`/... families and the catch-all UDT/variant codes.
/// These say nothing a reader can use, so the catalog's own name replaces them.
///
/// Concise-but-real names (`guid`, `nvarchar`, `datetime`, `bit`) are **not**
/// listed here: they are what GPUI renders and what the user expects to read.
const ALIAS_TYPES: &[&str] = &[
    "bitn",
    "daten",
    "datetimen",
    "floatn",
    "intn",
    "moneyn",
    "ssvariant",
    "timen",
    "udt",
];

/// How much a type name says about the column. Bigger is more specific.
///
/// The only gap that matters is *no information at all* (generic) versus a
/// usable name. A longer spelling of the same type, such as `nvarchar(max)`
/// against `nvarchar`, is not more specific: it is just wider in the header.
fn specificity(data_type: &str) -> u8 {
    let kind = data_type.trim().to_ascii_lowercase();
    if GENERIC_TYPES.contains(&kind.as_str()) {
        0
    } else if ALIAS_TYPES.contains(&kind.as_str()) {
        1
    } else {
        2
    }
}

/// Whether a driver-reported type says nothing useful about the column.
pub fn is_generic_type(data_type: &str) -> bool {
    specificity(data_type) == 0
}

/// The catalog type to use instead of `driver`, or `None` when the driver's
/// name is already at least as specific.
fn merged_type(driver: &str, catalog: &str) -> Option<String> {
    let catalog = catalog.trim();
    if catalog.is_empty() {
        return None;
    }
    if driver.trim().eq_ignore_ascii_case(catalog) {
        return None;
    }
    (specificity(catalog) > specificity(driver)).then(|| catalog.to_owned())
}

/// Sharpen every result column that the catalog knows better.
///
/// Returns how many columns changed, so a caller can tell whether the grid it
/// is about to build actually needed the catalog.
pub fn enrich_columns(columns: &mut [ColumnMeta], table: Option<&Table>) -> usize {
    enrich_from_columns(columns, table.map(|table| table.columns.as_slice()))
}

/// The same merge against a bare catalog column list (a view has no `Table`).
pub fn enrich_from_columns(columns: &mut [ColumnMeta], catalog: Option<&[Column]>) -> usize {
    let Some(catalog) = catalog else {
        return 0;
    };
    let mut changed = 0;
    for meta in columns.iter_mut() {
        let Some(column) = catalog
            .iter()
            .find(|column| column.name.eq_ignore_ascii_case(&meta.name))
        else {
            continue;
        };
        if let Some(data_type) = merged_type(&meta.data_type, &column.data_type) {
            meta.data_type = data_type;
            changed += 1;
        }
        // Result columns default to nullable; the catalog proves otherwise.
        if meta.nullable && !column.nullable {
            meta.nullable = false;
            changed += 1;
        }
    }
    changed
}

/// The relation a `select *`-shaped result set came from.
///
/// A free-form query carries no table identity, so the only safe inference is an
/// exact shape match: the catalog relation must have precisely these columns.
/// A projection, an alias, or an ambiguous shape yields `None` and leaves the
/// driver's metadata alone.
pub fn infer_relation<'a>(
    databases: &'a [Database],
    database: &str,
    columns: &[ColumnMeta],
) -> Option<&'a [Column]> {
    if columns.is_empty() {
        return None;
    }
    let meta = databases.iter().find(|item| item.name == database)?;
    let matches_shape = |catalog: &'a [Column]| {
        catalog.len() == columns.len()
            && columns.iter().all(|column| {
                catalog
                    .iter()
                    .any(|candidate| candidate.name.eq_ignore_ascii_case(&column.name))
            })
    };
    for schema in &meta.schemas {
        for table in &schema.tables {
            if matches_shape(&table.columns) {
                return Some(table.columns.as_slice());
            }
        }
        for view in &schema.views {
            if matches_shape(&view.columns) {
                return Some(view.columns.as_slice());
            }
        }
    }
    None
}

/// The Structure tab's text: column count, keys, and every column's exact type.
///
/// Kept here (not in a view) so the bridge can publish it the moment a table
/// page or a reconnect delivers fresh metadata.
pub fn structure_summary(table: &Table) -> String {
    let mut summary = format!("{}.{}", table.schema, table.name);
    let primary_key = if table.primary_key.is_empty() {
        String::new()
    } else {
        format!(", pk ({})", table.primary_key.join(", "))
    };
    summary.push_str(&format!(
        "\n{} column{}, {} index{}, {} foreign key{}{}",
        table.columns.len(),
        plural(table.columns.len()),
        table.indexes.len(),
        plural(table.indexes.len()),
        table.foreign_keys.len(),
        plural(table.foreign_keys.len()),
        primary_key
    ));
    let foreign_columns = table
        .foreign_keys
        .iter()
        .flat_map(|key| key.columns.iter().map(String::as_str))
        .collect::<Vec<_>>();
    for column in &table.columns {
        summary.push_str(&format!("\n  {} {}", column.name, column.data_type));
        if column.is_primary_key || table.primary_key.contains(&column.name) {
            summary.push_str(" [pk]");
        }
        if foreign_columns
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&column.name))
        {
            summary.push_str(" [fk]");
        }
        if !column.nullable {
            summary.push_str(" [not null]");
        }
    }
    for foreign_key in &table.foreign_keys {
        summary.push_str(&format!(
            "\n  FK {}({}) -> {}.{}({})",
            foreign_key.name,
            foreign_key.columns.join(", "),
            foreign_key.referenced_schema,
            foreign_key.referenced_table,
            foreign_key.referenced_columns.join(", ")
        ));
    }
    summary
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

impl CellarApp {
    /// Publish the active table tab's structure for the bottom panel.
    ///
    /// Returns true when the text changed, so `poll` can commit a frame.
    pub fn sync_structure_info(&mut self) -> bool {
        let summary = self
            .active_table_target()
            .and_then(|target| self.model.table(&target).map(structure_summary));
        if self.bottom.structure_info == summary {
            return false;
        }
        self.bottom.structure_info = summary;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{
        enrich_columns, enrich_from_columns, infer_relation, is_generic_type, merged_type,
        structure_summary,
    };
    use cellar_core::schema::{Column, ForeignKey, Index, Schema, Table};
    use cellar_core::value::ColumnMeta;

    fn column(name: &str, data_type: &str, nullable: bool, primary: bool) -> Column {
        Column {
            name: name.into(),
            data_type: data_type.into(),
            nullable,
            default: None,
            is_primary_key: primary,
            ordinal: 0,
            comment: None,
        }
    }

    fn compositions() -> Table {
        Table {
            name: "Compositions".into(),
            schema: "epiczone".into(),
            row_count: None,
            columns: vec![
                column("Id", "uniqueidentifier", false, true),
                column("Enabled", "bit", false, false),
                column("JsonData", "nvarchar(max)", true, false),
                column("TenantId", "uniqueidentifier", true, false),
            ],
            primary_key: vec!["Id".into()],
            foreign_keys: vec![ForeignKey {
                name: "FK_Compositions_Tenant".into(),
                columns: vec!["TenantId".into()],
                referenced_schema: "epiczone".into(),
                referenced_table: "Tenants".into(),
                referenced_columns: vec!["Id".into()],
            }],
            indexes: vec![Index {
                name: "PK_Compositions".into(),
                columns: vec!["Id".into()],
                unique: true,
                primary: true,
            }],
        }
    }

    fn meta(name: &str, data_type: &str) -> ColumnMeta {
        ColumnMeta {
            name: name.into(),
            data_type: data_type.into(),
            nullable: true,
        }
    }

    #[test]
    fn generic_driver_types_take_the_catalog_type() {
        assert!(is_generic_type(""));
        assert!(is_generic_type("unknown"));
        assert!(!is_generic_type("bit"));
        // A nullable wire wrapper is replaced by the engine's own name.
        assert_eq!(merged_type("bitn", "bit").as_deref(), Some("bit"));
        assert_eq!(merged_type("intn", "int").as_deref(), Some("int"));
        assert_eq!(merged_type("unknown", "guid").as_deref(), Some("guid"));
        // Concise driver names survive: GPUI's headers read `guid`, `nvarchar`.
        assert_eq!(merged_type("guid", "uniqueidentifier"), None);
        assert_eq!(merged_type("nvarchar", "nvarchar(max)"), None);
        assert_eq!(merged_type("datetime", "datetime2"), None);
        assert_eq!(merged_type("int", "int"), None);
        assert_eq!(merged_type("bit", ""), None);
    }

    #[test]
    fn enrich_columns_restores_exact_types_and_nullability() {
        let table = compositions();
        let mut columns = vec![
            meta("id", "guid"),
            meta("Enabled", "bitn"),
            meta("JsonData", "nvarchar"),
            meta("TenantId", "unknown"),
            meta("NotInCatalog", "text"),
        ];
        let changed = enrich_columns(&mut columns, Some(&table));
        assert_eq!(
            columns[0].data_type, "guid",
            "the driver's concise display type is preserved"
        );
        assert!(!columns[0].nullable, "the primary key is not nullable");
        assert_eq!(columns[1].data_type, "bit");
        assert_eq!(
            columns[2].data_type, "nvarchar",
            "`nvarchar(max)` would eat the header"
        );
        assert!(columns[2].nullable);
        assert_eq!(columns[3].data_type, "uniqueidentifier");
        assert_eq!(
            columns[4].data_type, "text",
            "a column absent from the catalog is left alone"
        );
        assert!(changed >= 4, "every catalog match sharpened something");

        // Without a table (a free-form query) nothing is touched.
        let mut plain = vec![meta("id", "guid")];
        assert_eq!(enrich_columns(&mut plain, None), 0);
        assert_eq!(plain[0].data_type, "guid");
    }

    #[test]
    fn a_select_star_shape_names_the_relation_it_came_from() {
        let database = cellar_core::schema::Database {
            name: "app".into(),
            is_default: true,
            schemas: vec![Schema {
                name: "epiczone".into(),
                tables: vec![compositions()],
                views: Vec::new(),
            }],
        };
        let databases = [database];
        let mut result = vec![
            meta("Id", "guid"),
            meta("Enabled", "bitn"),
            meta("JsonData", "nvarchar"),
            meta("TenantId", "unknown"),
        ];
        let catalog = infer_relation(&databases, "app", &result).expect("exact shape match");
        enrich_from_columns(&mut result, Some(catalog));
        assert_eq!(result[0].data_type, "guid");
        assert_eq!(result[1].data_type, "bit");
        assert_eq!(result[2].data_type, "nvarchar");
        assert_eq!(result[3].data_type, "uniqueidentifier");

        // A projection is not a shape match, so nothing is inferred.
        assert!(infer_relation(&databases, "app", &result[..2]).is_none());
        // An unknown database infers nothing either.
        assert!(infer_relation(&databases, "other", &result).is_none());
    }

    #[test]
    fn structure_summary_lists_exact_types_and_keys() {
        let summary = structure_summary(&compositions());
        assert!(summary.starts_with("epiczone.Compositions"));
        assert!(summary.contains("4 columns, 1 index, 1 foreign key, pk (Id)"));
        assert!(summary.contains("Id uniqueidentifier [pk] [not null]"));
        assert!(summary.contains("TenantId uniqueidentifier [fk]"));
        assert!(summary.contains("FK FK_Compositions_Tenant(TenantId)"));
    }
}
