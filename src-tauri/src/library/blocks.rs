//! A chapter's text as `chapter_translations.content` stored it before table
//! `segments`: the block format and sentences live in core (`shared::block`,
//! `shared::sentences`); this keeps the migration that converts old rows.

pub use bennovel_core::shared::block::{encode, paragraphs, slots, Block};

/// Rewrites every `content` still kept as plain text into blocks (the migration).
pub fn convert_all(conn: &rusqlite::Connection) -> rusqlite::Result<usize> {
    let mut done = 0;
    let mut after = i64::MIN;
    loop {
        let rows: Vec<(i64, String)> = conn
            .prepare(
                "select id, content from chapter_translations where id > ?1 order by id limit 200",
            )?
            .query_map([after], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let Some(last) = rows.last() else {
            return Ok(done);
        };
        after = last.0;
        let mut update =
            conn.prepare("update chapter_translations set content = ?2 where id = ?1")?;
        for (id, content) in &rows {
            if serde_json::from_str::<Vec<Option<Block>>>(content.trim_start()).is_ok() {
                continue;
            }
            update.execute(rusqlite::params![id, encode(&paragraphs(content))])?;
            done += 1;
        }
    }
}
