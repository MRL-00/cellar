use std::collections::{HashMap, HashSet};

use cellar_core::value::ColumnMeta;
use serde::{Deserialize, Serialize};

use super::widths::{MAX_COLUMN_WIDTH, MIN_COLUMN_WIDTH};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GridLayout {
    columns: Vec<LayoutColumn>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PortableGridLayout {
    pub order: Vec<String>,
    pub widths: HashMap<String, f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LayoutColumn {
    name: String,
    occurrence: usize,
    width: f32,
    /// Whether `width` is a width the user chose. Layouts saved before columns
    /// fit their content have no flag, so their fixed widths are treated as
    /// defaults and the column fits its data again.
    #[serde(default)]
    exact: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ColumnKey {
    name: String,
    occurrence: usize,
}

/// Column moves and pinned widths needed to apply a saved [`GridLayout`] to a
/// freshly loaded result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutPlan {
    /// `(source, target)` moves to apply in order, as with a column drag.
    pub moves: Vec<(usize, usize)>,
    /// Column index (after every move) and the user-chosen width to pin.
    pub widths: Vec<(usize, f32)>,
}

impl GridLayout {
    /// Captures the grid's current order and widths. `user_set` holds the
    /// column indices whose width the user chose explicitly.
    pub fn capture(columns: &[ColumnMeta], widths: &[f32], user_set: &HashSet<usize>) -> Self {
        Self {
            columns: column_keys(columns)
                .into_iter()
                .enumerate()
                .map(|(index, key)| LayoutColumn {
                    name: key.name,
                    occurrence: key.occurrence,
                    width: widths.get(index).copied().unwrap_or(160.),
                    exact: user_set.contains(&index),
                })
                .collect(),
        }
    }

    /// Plans the column moves and pinned widths that make `columns` match this
    /// layout. Columns the layout does not know keep their relative order.
    pub fn plan(&self, columns: &[ColumnMeta]) -> LayoutPlan {
        let mut current = column_keys(columns);
        let mut plan = LayoutPlan::default();
        let mut target = 0;
        for column in &self.columns {
            let key = ColumnKey {
                name: column.name.clone(),
                occurrence: column.occurrence,
            };
            let Some(source) = current.iter().position(|candidate| *candidate == key) else {
                continue;
            };
            if target < current.len() {
                if source != target {
                    let moved = current.remove(source);
                    current.insert(target, moved);
                    plan.moves.push((source, target));
                }
                target += 1;
            }
        }
        let widths = self
            .columns
            .iter()
            .filter(|column| column.exact)
            .map(|column| {
                (
                    ColumnKey {
                        name: column.name.clone(),
                        occurrence: column.occurrence,
                    },
                    column.width.clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH),
                )
            })
            .collect::<HashMap<_, _>>();
        plan.widths = current
            .iter()
            .enumerate()
            .filter_map(|(index, key)| widths.get(key).map(|width| (index, *width)))
            .collect();
        plan
    }
    pub fn portable(&self) -> PortableGridLayout {
        PortableGridLayout {
            order: self
                .columns
                .iter()
                .map(|column| column.name.clone())
                .collect(),
            widths: self
                .columns
                .iter()
                .map(|column| (column.name.clone(), column.width))
                .collect(),
        }
    }

    pub fn from_portable(layout: PortableGridLayout) -> Self {
        let mut occurrences = HashMap::<String, usize>::new();
        let columns = layout
            .order
            .into_iter()
            .map(|name| {
                let occurrence = occurrences.entry(name.clone()).or_default();
                // A transferred layout only pins columns it recorded a width
                // for; the rest fit their content like a fresh grid.
                let recorded = layout.widths.get(&name).copied();
                let column = LayoutColumn {
                    width: recorded
                        .unwrap_or(160.)
                        .clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH),
                    name,
                    occurrence: *occurrence,
                    exact: recorded.is_some(),
                };
                *occurrence += 1;
                column
            })
            .collect();
        Self { columns }
    }
}

fn column_keys(columns: &[ColumnMeta]) -> Vec<ColumnKey> {
    let mut occurrences = HashMap::<&str, usize>::new();
    columns
        .iter()
        .map(|column| {
            let occurrence = occurrences.entry(&column.name).or_default();
            let key = ColumnKey {
                name: column.name.clone(),
                occurrence: *occurrence,
            };
            *occurrence += 1;
            key
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use cellar_core::value::ColumnMeta;

    use super::column_keys;

    #[test]
    fn duplicate_columns_keep_stable_layout_identities() {
        let columns = ["id", "name", "id"].map(|name| ColumnMeta {
            name: name.into(),
            data_type: "text".into(),
            nullable: true,
        });
        let keys = column_keys(&columns);
        assert_eq!(keys[0].occurrence, 0);
        assert_eq!(keys[2].occurrence, 1);
    }

    #[test]
    fn portable_layouts_accept_the_classic_name_based_format() {
        let layout = super::GridLayout::from_portable(super::PortableGridLayout {
            order: vec!["id".into(), "name".into()],
            widths: [("id".into(), 82.)].into_iter().collect(),
        });
        let portable = layout.portable();
        assert_eq!(portable.order, ["id", "name"]);
        assert_eq!(portable.widths["id"], 82.);
        assert_eq!(portable.widths["name"], 160.);
        // Only the column the portable layout recorded a width for is pinned;
        // `name` keeps fitting its content.
        assert!(layout.columns[0].exact);
        assert!(!layout.columns[1].exact);
    }

    #[test]
    fn layouts_saved_before_content_fit_do_not_pin_widths() {
        let layout: super::GridLayout =
            serde_json::from_str(r#"{"columns":[{"name":"id","occurrence":0,"width":160.0}]}"#)
                .unwrap();
        assert!(!layout.columns[0].exact);
    }

    #[test]
    fn layouts_round_trip_explicit_widths() {
        let layout: super::GridLayout = serde_json::from_str(
            r#"{"columns":[{"name":"id","occurrence":0,"width":82.0,"exact":true}]}"#,
        )
        .unwrap();
        assert!(layout.columns[0].exact);
        assert_eq!(layout.columns[0].width, 82.);
    }

    fn meta(name: &str) -> ColumnMeta {
        ColumnMeta {
            name: name.into(),
            data_type: "text".into(),
            nullable: true,
        }
    }

    #[test]
    fn plans_reorder_and_pin_only_user_widths() {
        let saved = [meta("b"), meta("a"), meta("c")];
        let user_set = [0].into_iter().collect();
        let layout = super::GridLayout::capture(&saved, &[90., 120., 130.], &user_set);
        let fresh = [meta("a"), meta("b"), meta("c"), meta("d")];
        let plan = layout.plan(&fresh);
        assert_eq!(plan.moves, vec![(1, 0)]);
        assert_eq!(plan.widths, vec![(0, 90.)]);
    }
}
