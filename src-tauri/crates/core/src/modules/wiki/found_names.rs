use super::AiAnswer;

/// The names translations found, as (original, translated, chapter number), from each
/// chapter's kept facts (`AiAnswer` replies) in reading order.
pub fn found_names(chapters: &[(i64, Vec<String>)]) -> Vec<(String, String, i64)> {
    let mut out = Vec::new();
    for (number, found) in chapters {
        for answer in found.iter().filter_map(|f| AiAnswer::parse(f)) {
            for item in answer.entries {
                let (raw, tr) = (item.name.trim(), item.translated.trim());
                if !raw.is_empty() && !tr.is_empty() {
                    out.push((raw.to_string(), tr.to_string(), *number));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_names_with_a_translation() {
        let facts = vec![(
            2,
            vec![
                r#"{"entries":[{"name":" Lin ","translated":"Lâm"},{"name":"Mo"}]}"#.to_string(),
                "not json".to_string(),
            ],
        )];
        assert_eq!(found_names(&facts), vec![("Lin".into(), "Lâm".into(), 2)]);
    }
}
