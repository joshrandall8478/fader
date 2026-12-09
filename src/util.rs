//! Small, dependency-free helpers shared across the app.

use std::time::Duration;

/// Formats a duration as `m:ss`, or `h:mm:ss` when it is an hour or longer.
pub fn format_duration(d: Duration) -> String {
    let secs = d.as_secs();
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Formats a long total, e.g. a whole album or library: `42 min`, `3 h 12 min`.
pub fn format_total(d: Duration) -> String {
    let mins = (d.as_secs() + 30) / 60;
    match (mins / 60, mins % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Pluralises a count: `plural(1, "track")` → `1 track`, `plural(3, "track")` → `3 tracks`.
pub fn plural(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// A parsed search query. Every whitespace-separated term must appear
/// (case-insensitively) somewhere in the haystack for it to match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchQuery {
    terms: Vec<String>,
}

impl SearchQuery {
    pub fn new(query: &str) -> Self {
        Self {
            terms: query.split_whitespace().map(str::to_lowercase).collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// `haystack` must already be lower-cased (see [`crate::library::Track::search_key`]).
    pub fn matches(&self, haystack: &str) -> bool {
        self.terms.iter().all(|t| haystack.contains(t.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0:00");
        assert_eq!(format_duration(Duration::from_secs(65)), "1:05");
        assert_eq!(format_duration(Duration::from_secs(3600 + 62)), "1:01:02");
        assert_eq!(format_total(Duration::from_secs(42 * 60)), "42 min");
        assert_eq!(
            format_total(Duration::from_secs(3 * 3600 + 12 * 60)),
            "3 h 12 min"
        );
        assert_eq!(format_total(Duration::from_secs(2 * 3600)), "2 h");
    }

    #[test]
    fn search_requires_all_terms() {
        let q = SearchQuery::new("  Rust  BELT ");
        assert!(q.matches("rust belt blues"));
        assert!(q.matches("belt\u{1}the rust"));
        assert!(!q.matches("rust only"));
        assert!(SearchQuery::new("   ").is_empty());
    }

    #[test]
    fn plurals() {
        assert_eq!(plural(1, "track"), "1 track");
        assert_eq!(plural(0, "track"), "0 tracks");
    }
}
