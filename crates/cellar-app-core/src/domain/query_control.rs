//! Confirmation gates for the query controls.

/// How many confirmations a statement needs before it runs.
///
/// Production connections and destructive SQL each add one, so the worst case
/// asks twice.
pub fn required_confirmations(production: bool, destructive: bool) -> u8 {
    u8::from(production) + u8::from(destructive)
}

/// Analyze/explain always asks exactly once, whatever the connection.
pub fn required_analyze_confirmations(_production: bool, _destructive: bool) -> u8 {
    1
}

#[cfg(test)]
mod tests {
    use super::{required_analyze_confirmations, required_confirmations};

    #[test]
    fn production_adds_a_confirmation_to_the_destructive_gate() {
        assert_eq!(required_confirmations(false, false), 0);
        assert_eq!(required_confirmations(false, true), 1);
        assert_eq!(required_confirmations(true, false), 1);
        assert_eq!(required_confirmations(true, true), 2);
    }

    #[test]
    fn analyze_always_uses_the_canonical_single_confirmation() {
        assert_eq!(required_analyze_confirmations(false, false), 1);
        assert_eq!(required_analyze_confirmations(false, true), 1);
        assert_eq!(required_analyze_confirmations(true, false), 1);
        assert_eq!(required_analyze_confirmations(true, true), 1);
    }
}
