//! Which schemas the sidebar shows, per connection and database.

use std::collections::{HashMap, HashSet};

use cellar_core::schema::Schema;
use serde::{Deserialize, Serialize};

/// Explicit visibility choices for one connection/database pair.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaVisibilityPrefs {
    #[serde(default)]
    pub hidden: HashSet<String>,
    /// Show empty schemas instead of hiding them automatically.
    #[serde(default)]
    pub show_hidden: bool,
}

/// Saved visibility preferences keyed by [`schema_visibility_key`].
pub type SchemaVisibility = HashMap<String, SchemaVisibilityPrefs>;

/// Key under which a connection/database pair stores its visibility prefs.
pub fn schema_visibility_key(connection_id: &str, database: &str) -> String {
    format!("{connection_id}::{database}")
}

/// Whether a schema holds anything worth listing.
pub fn schema_has_objects(schema: &Schema) -> bool {
    !schema.tables.is_empty() || !schema.views.is_empty()
}

/// Empty schemas hide automatically while the database has real ones and the
/// user has not asked to see everything.
pub fn auto_hide_empty(schemas: &[Schema], prefs: &SchemaVisibilityPrefs) -> bool {
    schemas.iter().any(schema_has_objects) && !prefs.show_hidden
}

pub fn schema_is_visible(
    schema: &Schema,
    prefs: &SchemaVisibilityPrefs,
    auto_hide_empty: bool,
) -> bool {
    !prefs.hidden.contains(&schema.name) && (!auto_hide_empty || schema_has_objects(schema))
}

/// The schemas the sidebar lists, in catalog order.
pub fn visible_schemas<'a>(
    schemas: &'a [Schema],
    prefs: &SchemaVisibilityPrefs,
) -> Vec<&'a Schema> {
    let auto_hide_empty = auto_hide_empty(schemas, prefs);
    schemas
        .iter()
        .filter(|schema| schema_is_visible(schema, prefs, auto_hide_empty))
        .collect()
}

/// How many schemas the sidebar lists, for the "N/M visible" footer.
pub fn visible_count(schemas: &[Schema], prefs: &SchemaVisibilityPrefs) -> usize {
    visible_schemas(schemas, prefs).len()
}

/// Case-insensitive substring filter over schema names.
pub fn filter_schemas<'a>(schemas: &'a [Schema], filter: &str) -> Vec<&'a Schema> {
    let filter = filter.trim().to_lowercase();
    schemas
        .iter()
        .filter(|schema| filter.is_empty() || schema.name.to_lowercase().contains(&filter))
        .collect()
}

/// Bulk selection buttons in the schema visibility dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaPreset {
    All,
    None,
    NonEmpty,
    Empty,
}

/// The schema names a preset selects.
pub fn preset_names(schemas: &[Schema], preset: SchemaPreset) -> HashSet<String> {
    schemas
        .iter()
        .filter(|schema| match preset {
            SchemaPreset::All => true,
            SchemaPreset::None => false,
            SchemaPreset::NonEmpty => schema_has_objects(schema),
            SchemaPreset::Empty => !schema_has_objects(schema),
        })
        .map(|schema| schema.name.clone())
        .collect()
}

/// Hides or shows one schema. Hiding also stops the automatic empty-schema
/// hiding so the choice sticks.
pub fn set_schema_hidden(prefs: &mut SchemaVisibilityPrefs, schema: &str, hidden: bool) {
    if hidden {
        prefs.hidden.insert(schema.to_owned());
        prefs.show_hidden = false;
    } else {
        prefs.hidden.remove(schema);
    }
}

/// Replaces the whole selection with `visible` (everything else is hidden).
pub fn set_schema_selection(
    prefs: &mut SchemaVisibilityPrefs,
    schemas: &[Schema],
    visible: &HashSet<String>,
) {
    prefs.hidden = schemas
        .iter()
        .map(|schema| schema.name.clone())
        .filter(|name| !visible.contains(name))
        .collect();
    prefs.show_hidden = true;
}

/// Flips one schema, keeping empty schemas shown from then on.
pub fn toggle_schema_visibility(prefs: &mut SchemaVisibilityPrefs, schema: &str) {
    prefs.show_hidden = true;
    if !prefs.hidden.remove(schema) {
        prefs.hidden.insert(schema.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use cellar_core::schema::{Schema, Table};

    use super::{
        filter_schemas, preset_names, schema_visibility_key, set_schema_hidden,
        set_schema_selection, toggle_schema_visibility, visible_count, visible_schemas,
        SchemaPreset, SchemaVisibilityPrefs,
    };

    fn schema(name: &str, tables: usize) -> Schema {
        Schema {
            name: name.into(),
            tables: (0..tables)
                .map(|index| Table {
                    name: format!("t{index}"),
                    schema: name.into(),
                    row_count: None,
                    columns: Vec::new(),
                    primary_key: Vec::new(),
                    foreign_keys: Vec::new(),
                    indexes: Vec::new(),
                })
                .collect(),
            views: Vec::new(),
        }
    }

    fn catalogue() -> Vec<Schema> {
        vec![schema("public", 2), schema("empty", 0), schema("audit", 1)]
    }

    #[test]
    fn visibility_respects_explicit_and_automatic_hiding() {
        let schemas = vec![schema("empty", 0)];
        let prefs = SchemaVisibilityPrefs::default();
        // A database whose every schema is empty hides nothing automatically.
        assert_eq!(visible_schemas(&schemas, &prefs).len(), 1);
        let prefs = SchemaVisibilityPrefs {
            hidden: HashSet::new(),
            show_hidden: true,
        };
        assert_eq!(visible_schemas(&schemas, &prefs).len(), 1);
        let prefs = SchemaVisibilityPrefs {
            hidden: HashSet::from(["empty".into()]),
            show_hidden: true,
        };
        assert!(visible_schemas(&schemas, &prefs).is_empty());
    }

    #[test]
    fn empty_schemas_hide_only_while_objects_exist() {
        let prefs = SchemaVisibilityPrefs::default();
        let schemas = catalogue();
        let names = visible_schemas(&schemas, &prefs)
            .into_iter()
            .map(|schema| schema.name.clone())
            .collect::<Vec<_>>();
        assert_eq!(names, ["public", "audit"]);
        assert_eq!(visible_count(&catalogue(), &prefs), 2);
        let hidden = SchemaVisibilityPrefs {
            hidden: HashSet::from(["public".into()]),
            show_hidden: false,
        };
        assert_eq!(visible_count(&catalogue(), &hidden), 1);
    }

    #[test]
    fn hiding_a_schema_sticks_and_showing_clears_it() {
        let mut prefs = SchemaVisibilityPrefs::default();
        set_schema_hidden(&mut prefs, "public", true);
        assert!(prefs.hidden.contains("public"));
        assert!(!prefs.show_hidden);
        set_schema_hidden(&mut prefs, "public", false);
        assert!(prefs.hidden.is_empty());
    }

    #[test]
    fn selection_presets_and_bulk_assignment_track_the_catalogue() {
        let schemas = catalogue();
        assert_eq!(preset_names(&schemas, SchemaPreset::All).len(), 3);
        assert!(preset_names(&schemas, SchemaPreset::None).is_empty());
        assert_eq!(
            preset_names(&schemas, SchemaPreset::NonEmpty),
            HashSet::from(["public".to_owned(), "audit".to_owned()])
        );
        assert_eq!(
            preset_names(&schemas, SchemaPreset::Empty),
            HashSet::from(["empty".to_owned()])
        );

        let mut prefs = SchemaVisibilityPrefs::default();
        set_schema_selection(
            &mut prefs,
            &schemas,
            &preset_names(&schemas, SchemaPreset::NonEmpty),
        );
        assert_eq!(prefs.hidden, HashSet::from(["empty".to_owned()]));
        assert!(prefs.show_hidden);
        set_schema_selection(&mut prefs, &schemas, &HashSet::new());
        assert_eq!(prefs.hidden.len(), 3);
    }

    #[test]
    fn toggling_flips_one_schema_and_keeps_empty_ones_shown() {
        let mut prefs = SchemaVisibilityPrefs::default();
        toggle_schema_visibility(&mut prefs, "public");
        assert!(prefs.hidden.contains("public"));
        assert!(prefs.show_hidden);
        toggle_schema_visibility(&mut prefs, "public");
        assert!(prefs.hidden.is_empty());
        toggle_schema_visibility(&mut prefs, "private");
        assert!(prefs.hidden.contains("private"));
    }

    #[test]
    fn keys_and_name_filters_are_stable() {
        assert_eq!(
            schema_visibility_key("primary", "analytics"),
            "primary::analytics"
        );
        let schemas = catalogue();
        assert_eq!(filter_schemas(&schemas, "").len(), 3);
        assert_eq!(filter_schemas(&schemas, "  PUB ").len(), 1);
        assert_eq!(filter_schemas(&schemas, "aud").len(), 1);
        assert!(filter_schemas(&schemas, "zzz").is_empty());
    }
}
