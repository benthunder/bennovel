/// What a migration leaves that can be seen in the schema: the tables and indexes it
/// creates and the columns it adds ((table, Some(column)) for a column). A table built
/// to replace another (`…_new`, renamed after) is not one.
pub(crate) fn effects(sql: &str) -> Vec<(String, Option<String>)> {
    let text: String = sql
        .lines()
        .map(|l| l.split("--").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || "(),;".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    let name = |at: usize| -> Option<(String, usize)> {
        let mut k = at;
        if words.get(k) == Some(&"if") {
            k += 3;
        }
        words.get(k).map(|w| (w.trim_matches('"').to_string(), k))
    };
    let mut out = Vec::new();
    for i in 0..words.len() {
        match (words[i], words.get(i + 1).copied()) {
            ("create", Some("table")) => {
                if let Some((t, _)) = name(i + 2) {
                    if !t.ends_with("_new") {
                        out.push((t, None));
                    }
                }
            }
            ("create", Some("virtual")) => {
                if let Some((t, _)) = name(i + 3) {
                    out.push((t, None));
                }
            }
            ("create", Some("index")) => {
                if let Some((t, _)) = name(i + 2) {
                    out.push((t, None));
                }
            }
            ("create", Some("unique")) if words.get(i + 2) == Some(&"index") => {
                if let Some((t, _)) = name(i + 3) {
                    out.push((t, None));
                }
            }
            ("alter", Some("table")) => {
                let Some((t, k)) = name(i + 2) else { continue };
                if words.get(k + 1) != Some(&"add") {
                    continue;
                }
                let c = if words.get(k + 2) == Some(&"column") {
                    k + 3
                } else {
                    k + 2
                };
                if let Some(c) = words.get(c) {
                    if !t.ends_with("_new") {
                        out.push((t, Some(c.trim_matches('"').to_string())));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LEGACY_SQL;

    #[test]
    fn every_migration_with_a_table_or_column_is_seen() {
        let e = effects(LEGACY_SQL[22]);
        assert_eq!(e, vec![("wiki_merge_blocks".to_string(), None)]);
        let seen = LEGACY_SQL.iter().filter(|m| !effects(m).is_empty()).count();
        assert!(seen >= 15, "{seen}");
    }

    #[test]
    fn a_rebuilt_table_and_added_columns_are_told_apart() {
        let e = effects("create table x_new (a); alter table y add column b text; create unique index if not exists z on y (b);");
        assert_eq!(
            e,
            vec![
                ("y".to_string(), Some("b".to_string())),
                ("z".to_string(), None)
            ]
        );
    }
}
