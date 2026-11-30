/// Now as the library stores times: `2026-11-30T07:44:45.123Z` (like SQLite's
/// `strftime('%Y-%m-%dT%H:%M:%fZ', 'now')`).
pub fn now_iso() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_sqlite_format() {
        let now = now_iso();
        assert_eq!(now.len(), "2026-11-30T07:44:45.123Z".len());
        assert_eq!(&now[10..11], "T");
        assert!(now.ends_with('Z'));
    }
}
