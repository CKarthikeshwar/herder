//! Whether the search box's query finds a thing: every word of it, in any order and any case,
//! somewhere in the thing's title or detail.

/// Whether every word of `query` is in `title` or `detail`; an empty query finds everything.
pub fn matches(query: &str, title: &str, detail: &str) -> bool {
    let haystack = format!("{title} {detail}").to_lowercase();
    query
        .split_whitespace()
        .all(|word| haystack.contains(&word.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn every_word_is_found_in_any_order_and_case() {
        assert!(matches("", "Upgrade date-fns", "Needs you · devbox"));
        assert!(matches("devbox upgrade", "Upgrade date-fns", "Needs you · devbox"));
        assert!(matches("NEEDS", "Upgrade date-fns", "Needs you · devbox"));
        assert!(!matches("laptop upgrade", "Upgrade date-fns", "Needs you · devbox"));
    }
}
