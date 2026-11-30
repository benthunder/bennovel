//! Legacy rusqlite access to replace rules, kept for the legacy modules' tests until they
//! move to `modules::replace_rules`.

pub use bennovel_core::modules::replace_rules::Rule;

#[cfg(test)]
use rusqlite::{params, Connection, OptionalExtension};

#[cfg(test)]
fn book_key(conn: &Connection, id: i64) -> rusqlite::Result<Option<String>> {
    Ok(conn
        .query_row("select book_key from novels where id = ?1", [id], |r| {
            r.get::<_, Option<String>>(0)
        })
        .optional()?
        .flatten())
}

#[cfg(test)]
pub fn get(conn: &Connection, id: i64, lang: &str) -> rusqlite::Result<Option<Vec<Rule>>> {
    let Some(key) = book_key(conn, id)? else {
        return Ok(None);
    };
    let json: Option<String> = conn
        .query_row(
            "select rules from rule_lists where scope = 'book' and key = ?1 and lang = ?2",
            params![key, lang],
            |r| r.get(0),
        )
        .optional()?;
    Ok(json.map(|j| serde_json::from_str(&j).unwrap_or_default()))
}

#[cfg(test)]
pub fn set(conn: &Connection, id: i64, lang: &str, rules: &[Rule]) -> rusqlite::Result<()> {
    let Some(key) = book_key(conn, id)? else {
        return Ok(());
    };
    conn.execute(
        "insert into rule_lists (scope, key, lang, rules, updated_at) values ('book', ?1, ?2, ?3, ?4)
         on conflict (scope, key, lang) do update set rules = excluded.rules, updated_at = excluded.updated_at",
        params![key, lang, serde_json::to_string(rules).unwrap(), super::db::now_ms()],
    )?;
    Ok(())
}
