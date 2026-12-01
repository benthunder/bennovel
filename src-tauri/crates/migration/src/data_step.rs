use bennovel_core::shared::block::{encode, paragraphs, segment_of, slots, Block};
use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{ConnectionTrait, Statement, Value};

/// Rows read at a time when a step rewrites a table.
const PAGE: i64 = 200;

/// Data a schema step rewrites right after its SQL, on the schema of that moment.
// why: raw statements, since the entities describe today's schema, not the one these
// steps ran on (`chapter_translations.content` held the text before `segments`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DataStep {
    /// Plain text `content` (paragraphs split by a blank line) becomes blocks.
    Blocks,
    /// Every `content` becomes rows of `segments` and is emptied.
    Segments,
}

impl DataStep {
    pub async fn run<C: ConnectionTrait>(self, db: &C) -> Result<usize, DbErr> {
        let mut done = 0;
        let mut after = i64::MIN;
        loop {
            let rows = page(db, after).await?;
            let Some(last) = rows.last() else {
                return Ok(done);
            };
            after = last.id;
            for row in &rows {
                done += match self {
                    Self::Blocks => to_blocks(db, row).await?,
                    Self::Segments => to_segments(db, row).await?,
                };
            }
        }
    }
}

struct Row {
    id: i64,
    chapter_id: i64,
    lang: String,
    style: String,
    content: String,
}

fn stmt<C: ConnectionTrait>(db: &C, sql: &str, values: Vec<Value>) -> Statement {
    Statement::from_sql_and_values(db.get_database_backend(), sql, values)
}

async fn page<C: ConnectionTrait>(db: &C, after: i64) -> Result<Vec<Row>, DbErr> {
    let sql = "select id, chapter_id, lang, coalesce(style, '') as style, content
               from chapter_translations where id > ? order by id limit ?";
    db.query_all_raw(stmt(db, sql, vec![after.into(), PAGE.into()]))
        .await?
        .iter()
        .map(|r| {
            Ok(Row {
                id: r.try_get("", "id")?,
                chapter_id: r.try_get("", "chapter_id")?,
                lang: r.try_get("", "lang")?,
                style: r.try_get("", "style")?,
                content: r.try_get("", "content")?,
            })
        })
        .collect()
}

async fn to_blocks<C: ConnectionTrait>(db: &C, row: &Row) -> Result<usize, DbErr> {
    if serde_json::from_str::<Vec<Option<Block>>>(row.content.trim_start()).is_ok() {
        return Ok(0);
    }
    let content = encode(&paragraphs(&row.content));
    let sql = "update chapter_translations set content = ? where id = ?";
    db.execute_raw(stmt(db, sql, vec![content.into(), row.id.into()]))
        .await?;
    Ok(1)
}

async fn to_segments<C: ConnectionTrait>(db: &C, row: &Row) -> Result<usize, DbErr> {
    if row.content.is_empty() {
        return Ok(0);
    }
    let key = || -> Vec<Value> {
        vec![
            row.chapter_id.into(),
            row.lang.clone().into(),
            row.style.clone().into(),
        ]
    };
    let clear = "delete from segments where chapter_id = ? and lang = ? and style = ?";
    db.execute_raw(stmt(db, clear, key())).await?;
    // A block not translated yet (null) keeps its place empty.
    for (position, block) in slots(&row.content).into_iter().enumerate() {
        let Some((kind, content)) = segment_of(&block.unwrap_or_default()) else {
            continue;
        };
        let mut values = key();
        values.extend([(position as i64).into(), kind.into(), content.into()]);
        let insert = "insert into segments (chapter_id, lang, style, position, type, content)
                      values (?, ?, ?, ?, ?, ?)";
        db.execute_raw(stmt(db, insert, values)).await?;
    }
    let empty = "update chapter_translations set content = '' where id = ?";
    db.execute_raw(stmt(db, empty, vec![row.id.into()])).await?;
    Ok(1)
}
