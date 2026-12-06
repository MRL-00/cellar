//! Command palette entries: grouping, ranking, and query filtering.

use crate::theme_tokens::{DynamicColor, FG_TERTIARY, WARN};

/// How many entries the palette shows for an empty query.
pub const MAX_EMPTY_RESULTS: usize = 80;
/// How many entries the palette shows for a query.
pub const MAX_QUERY_RESULTS: usize = 120;

/// One command palette row. `A` is the front end's action type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteEntry<A> {
    pub group: &'static str,
    pub label: String,
    pub hint: String,
    /// Lower-cased haystack the query is matched against.
    pub search: String,
    /// Keycaps the row shows, e.g. `&["⌘", ","]`.
    pub kbd: &'static [&'static str],
    pub action: A,
}

impl<A> PaletteEntry<A> {
    pub fn new(
        group: &'static str,
        label: impl Into<String>,
        hint: impl Into<String>,
        action: A,
    ) -> Self {
        let label = label.into();
        let hint = hint.into();
        Self {
            search: format!("{label} {hint}").to_ascii_lowercase(),
            group,
            label,
            hint,
            kbd: &[],
            action,
        }
    }

    pub fn with_kbd(mut self, kbd: &'static [&'static str]) -> Self {
        self.kbd = kbd;
        self
    }

    /// Extends the haystack with extra words the row should answer to.
    pub fn with_search(mut self, search: impl AsRef<str>) -> Self {
        self.search.push(' ');
        self.search.push_str(&search.as_ref().to_ascii_lowercase());
        self
    }

    pub fn matches(&self, query: &str) -> bool {
        query.is_empty() || self.search.contains(query)
    }
}

/// Sort weight of a group, so Actions stay on top and everything unknown sinks.
pub fn group_rank(group: &str) -> usize {
    match group {
        "Actions" => 0,
        "Templates" => 1,
        "Tabs" => 2,
        "Connections" => 3,
        "Catalog" => 4,
        "Columns" => 5,
        "View" => 6,
        _ => 7,
    }
}

/// The icon and tint a group's rows use.
pub fn group_icon(group: &str) -> (&'static str, DynamicColor) {
    match group {
        "Actions" => ("icons/bolt.svg", WARN),
        "Templates" => ("icons/star.svg", FG_TERTIARY),
        "Catalog" => ("icons/table.svg", FG_TERTIARY),
        "Columns" => ("icons/bracket.svg", FG_TERTIARY),
        "Connections" => ("icons/database.svg", FG_TERTIARY),
        "Tabs" => ("icons/terminal.svg", FG_TERTIARY),
        _ => ("icons/layout.svg", FG_TERTIARY),
    }
}

/// Moves the highlighted row by `delta`, staying inside the visible list.
pub fn step_palette_index(current: usize, len: usize, delta: isize) -> usize {
    current
        .saturating_add_signed(delta)
        .min(len.saturating_sub(1))
}

/// The rows the palette shows for `query`: grouped in rank order, filtered, and
/// capped.
pub fn visible_entries<A>(mut entries: Vec<PaletteEntry<A>>, query: &str) -> Vec<PaletteEntry<A>> {
    let query = query.trim().to_lowercase();
    entries.sort_by_key(|entry| group_rank(entry.group));
    entries
        .into_iter()
        .filter(|entry| entry.matches(&query))
        .take(if query.is_empty() {
            MAX_EMPTY_RESULTS
        } else {
            MAX_QUERY_RESULTS
        })
        .collect()
}

/// The "no matches" line under the palette input.
pub fn empty_message(query: &str) -> String {
    format!("No matches for “{query}”")
}

/// The footer's match count.
pub fn match_count_label(count: usize) -> String {
    format!("{count} matches")
}

#[cfg(test)]
mod tests {
    use super::{
        empty_message, group_icon, group_rank, match_count_label, step_palette_index,
        visible_entries, PaletteEntry, MAX_QUERY_RESULTS,
    };

    fn entry(group: &'static str, label: &str, hint: &str) -> PaletteEntry<u8> {
        PaletteEntry::new(group, label, hint, 0)
    }

    #[test]
    fn palette_selection_stays_inside_visible_results() {
        assert_eq!(step_palette_index(0, 3, -1), 0);
        assert_eq!(step_palette_index(1, 3, 1), 2);
        assert_eq!(step_palette_index(2, 3, 1), 2);
        assert_eq!(step_palette_index(0, 0, 1), 0);
        assert!(group_rank("Actions") < group_rank("Tabs"));
        assert!(group_rank("Catalog") < group_rank("View"));
        assert_eq!(group_rank("Unknown"), 7);
    }

    #[test]
    fn groups_keep_their_icons_and_rank_order() {
        let entries = visible_entries(
            vec![
                entry("View", "Open settings", ""),
                entry(
                    "Actions",
                    "New connection",
                    "create a saved database connection",
                ),
                entry("Catalog", "public.users", "Prod · table"),
            ],
            "",
        );
        assert_eq!(
            entries.iter().map(|entry| entry.group).collect::<Vec<_>>(),
            ["Actions", "Catalog", "View"]
        );
        assert_eq!(
            group_icon("Actions"),
            ("icons/bolt.svg", crate::theme_tokens::WARN)
        );
        assert_eq!(group_icon("Other").0, "icons/layout.svg");
    }

    #[test]
    fn queries_filter_the_haystack_case_insensitively() {
        let entries = vec![
            entry("Catalog", "public.users", "Prod · table").with_search("prod app table"),
            entry("Columns", "public.users.email", "text"),
            entry("View", "Open settings", "").with_kbd(&["⌘", ","]),
        ];
        let found = visible_entries(entries.clone(), "  EMAIL ");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].label, "public.users.email");
        assert_eq!(visible_entries(entries.clone(), "prod app").len(), 1);
        assert!(visible_entries(entries, "nothing").is_empty());
        assert_eq!(empty_message("nothing"), "No matches for “nothing”");
        assert_eq!(match_count_label(2), "2 matches");
    }

    #[test]
    fn bulky_lists_are_capped_per_query_kind() {
        let entries = (0..MAX_QUERY_RESULTS + 20)
            .map(|index| entry("Catalog", &format!("table-{index}"), ""))
            .collect::<Vec<_>>();
        assert_eq!(
            visible_entries(entries.clone(), "table").len(),
            MAX_QUERY_RESULTS
        );
        assert_eq!(visible_entries(entries, "").len(), super::MAX_EMPTY_RESULTS);
    }
}
