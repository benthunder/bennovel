use bennovel_core::modules::replace_rules::{ReplaceRulesService, Rule};
use bennovel_infra::modules::replace_rules::SeaOrmReplaceRulesRepo;
use rusqlite::Connection;
use std::path::Path;

/// The book's replace rules in `lang`, through the app's service.
pub fn rules_of(conn: &Connection, novel_id: i64, lang: &str) -> Option<Vec<Rule>> {
    let path = Path::new(conn.path().unwrap());
    crate::shared::block_on_library(path, |db| async move {
        ReplaceRulesService::new(SeaOrmReplaceRulesRepo::new(db))
            .get(novel_id, lang)
            .await
    })
    .expect("read rules")
}

/// Sets the book's replace rules in `lang`, through the app's service.
pub fn set_rules(conn: &Connection, novel_id: i64, lang: &str, rules: &[Rule]) {
    let path = Path::new(conn.path().unwrap());
    crate::shared::block_on_library(path, |db| async move {
        ReplaceRulesService::new(SeaOrmReplaceRulesRepo::new(db))
            .set(novel_id, lang, rules)
            .await
    })
    .expect("set rules");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_rules_read_back() {
        let (conn, novel) = crate::testing::book("test-rules");
        assert_eq!(rules_of(&conn, novel, "vi"), None);
        let r = vec![Rule {
            find: "a".into(),
            replace: "b".into(),
        }];
        set_rules(&conn, novel, "vi", &r);
        assert_eq!(rules_of(&conn, novel, "vi"), Some(r));
    }
}
