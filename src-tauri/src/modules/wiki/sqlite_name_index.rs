use crate::shared::{sqlite_err, with_library};
use bennovel_core::modules::wiki::{NameIndex, NearName, NearRelation};
use bennovel_core::shared::{embed, now_ms, AppError};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::PathBuf;

/// What the vectors are made with: letter trigrams on the device (`embed`), no
/// embedding model. Rows made another way are made again.
const VEC_MODEL: &str = "trigram-256-source";

/// `NameIndex` on the library file: the names table (`wiki_names`) and the relations'
/// vectors, searched with sqlite-vec.
// why: sqlite-vec's `vec_distance_cosine` runs in SQLite, so this adapter stays rusqlite.
pub struct SqliteNameIndex {
    db_path: PathBuf,
}

impl SqliteNameIndex {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }

    async fn with_conn<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, AppError> {
        with_library(self.db_path.clone(), move |conn| {
            f(conn).map_err(sqlite_err)
        })
        .await
    }
}

fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

fn near_name(r: &Row, at: usize) -> rusqlite::Result<NearName> {
    Ok(NearName {
        raw: r.get(at)?,
        translated: r.get(at + 1)?,
        kind: r.get(at + 2)?,
        entry_uid: r.get(at + 3)?,
    })
}

/// One row per live entry name and alias for `lang`, with the name the translation
/// uses (an alias takes its entry's) and the kind; then the rows and relations without
/// a vector get one. Returns the names given a vector.
pub(crate) fn index_names(conn: &Connection, novel_id: i64, lang: &str) -> rusqlite::Result<usize> {
    let now = now_ms();
    let mut stmt = conn.prepare(
        "select uid, kind, name, names, aliases, meta from wiki_entries
         where novel_id = ?1 and deleted = 0 order by kind, name",
    )?;
    let mut keep: Vec<(String, String, String, String, String)> = Vec::new();
    let rows = stmt.query_map([novel_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
        ))
    })?;
    for row in rows {
        let (uid, kind, name, names, aliases, meta) = row?;
        let names: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&names).unwrap_or_default();
        let aliases: Vec<String> = serde_json::from_str(&aliases).unwrap_or_default();
        let translated = names.get(lang).cloned().unwrap_or_default();
        for raw in std::iter::once(name).chain(aliases) {
            keep.push((
                raw,
                translated.clone(),
                kind.clone(),
                uid.clone(),
                meta.clone(),
            ));
        }
    }
    let tx = conn.unchecked_transaction()?;
    {
        let mut up = tx.prepare(
            "insert into wiki_names (novel_id, raw, lang, translated, kind, entry_uid, updated_at, meta,
               lang_source)
             values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
               coalesce((select lang_source from wiki_entries where uid = ?6), ''))
             on conflict (novel_id, raw, lang) do update set
               translated = excluded.translated, kind = excluded.kind, entry_uid = excluded.entry_uid,
               updated_at = excluded.updated_at, meta = excluded.meta,
               lang_source = excluded.lang_source,
               embedding = case when wiki_names.translated = excluded.translated
                 and wiki_names.kind = excluded.kind then wiki_names.embedding end,
               model = case when wiki_names.translated = excluded.translated
                 and wiki_names.kind = excluded.kind then wiki_names.model end
             where wiki_names.translated <> excluded.translated or wiki_names.kind <> excluded.kind
               or wiki_names.entry_uid <> excluded.entry_uid or wiki_names.meta <> excluded.meta
               or wiki_names.lang_source <> excluded.lang_source",
        )?;
        for (raw, translated, kind, uid, meta) in &keep {
            up.execute(params![
                novel_id, raw, lang, translated, kind, uid, now, meta
            ])?;
        }
    }
    let raws: Vec<&str> = keep.iter().map(|k| k.0.as_str()).collect();
    tx.execute(
        "delete from wiki_names where novel_id = ?1 and lang = ?2
           and raw not in (select value from json_each(?3))",
        params![
            novel_id,
            lang,
            serde_json::to_string(&raws).unwrap_or_else(|_| "[]".into())
        ],
    )?;
    tx.commit()?;
    // The source (raw name) only: a translated name never makes two names close.
    let mut stmt = conn.prepare(
        "select id, raw from wiki_names
         where novel_id = ?1 and lang = ?2 and (embedding is null or model is not ?3)",
    )?;
    let todo: Vec<(i64, String)> = stmt
        .query_map(params![novel_id, lang, VEC_MODEL], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (id, raw) in &todo {
        conn.execute(
            "update wiki_names set embedding = ?2, model = ?3 where id = ?1",
            params![id, to_blob(&embed(raw)), VEC_MODEL],
        )?;
    }
    index_relations(conn, novel_id)?;
    Ok(todo.len())
}

/// Gives the book's relations without a vector one: both ends' source names, its type
/// and its note (`novel_wiki_relation`).
fn index_relations(conn: &Connection, novel_id: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare(
        "select r.id, a.name || ' ' || r.kind || ' ' || b.name || ' ' || r.note
         from wiki_relations r
         join wiki_entries a on a.uid = r.from_uid join wiki_entries b on b.uid = r.to_uid
         where r.novel_id = ?1 and r.deleted = 0 and (r.embedding is null or r.model is not ?2)",
    )?;
    let todo: Vec<(i64, String)> = stmt
        .query_map(params![novel_id, VEC_MODEL], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, text) in &todo {
        conn.execute(
            "update wiki_relations set embedding = ?2, model = ?3 where id = ?1",
            params![id, to_blob(&embed(text)), VEC_MODEL],
        )?;
    }
    Ok(todo.len())
}

fn nearest(
    conn: &Connection,
    novel_id: i64,
    lang: &str,
    phrases: &[String],
) -> rusqlite::Result<Vec<Option<(NearName, f32)>>> {
    let mut stmt = conn.prepare(
        "select raw, translated, kind, entry_uid, vec_distance_cosine(embedding, ?3) as d
         from wiki_names
         where novel_id = ?1 and lang = ?2 and model = ?4 and embedding is not null
           and length(embedding) = length(?3)
         order by d limit 1",
    )?;
    phrases
        .iter()
        .map(|p| {
            stmt.query_row(
                params![novel_id, lang, to_blob(&embed(p)), VEC_MODEL],
                |r| Ok((near_name(r, 0)?, r.get::<_, f64>(4)? as f32)),
            )
            .optional()
        })
        .collect()
}

fn near_relations(
    conn: &Connection,
    novel_id: i64,
    query: &str,
    limit: usize,
) -> rusqlite::Result<Vec<(NearRelation, f32)>> {
    let mut stmt = conn.prepare(
        "select source, type, dest, extra_info, vec_distance_cosine(embedding, ?2) as d
         from novel_wiki_relation
         where novel_id = ?1 and model = ?3 and embedding is not null
           and length(embedding) = length(?2)
         order by d limit ?4",
    )?;
    let v = to_blob(&embed(query));
    let rows = stmt.query_map(params![novel_id, v, VEC_MODEL, limit as i64], |r| {
        let rel = NearRelation {
            from: r.get(0)?,
            kind: r.get(1)?,
            to: r.get(2)?,
            note: r.get(3)?,
        };
        Ok((rel, r.get::<_, f64>(4)? as f32))
    })?;
    rows.collect()
}

fn close_pairs(
    conn: &Connection,
    novel_id: i64,
    lang: &str,
    max: f32,
) -> rusqlite::Result<Vec<(String, String, f32)>> {
    let mut stmt = conn.prepare(
        "select a.entry_uid, b.entry_uid, vec_distance_cosine(a.embedding, b.embedding) as d
         from wiki_names a join wiki_names b
           on b.novel_id = a.novel_id and b.lang = a.lang and b.kind = a.kind
              and b.entry_uid > a.entry_uid and b.model = a.model
              -- One entry only when source and lang_source match.
              and b.lang_source = a.lang_source
              -- Two levels of different ladders are never one.
              and (coalesce(json_extract(a.meta, '$.system'), '') = ''
                   or coalesce(json_extract(b.meta, '$.system'), '') = ''
                   or json_extract(a.meta, '$.system') = json_extract(b.meta, '$.system'))
              and length(b.embedding) = length(a.embedding)
         where a.novel_id = ?1 and a.lang = ?2 and a.embedding is not null
           and vec_distance_cosine(a.embedding, b.embedding) < ?3
         order by d",
    )?;
    let rows = stmt.query_map(params![novel_id, lang, max as f64], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get::<_, f64>(2)? as f32))
    })?;
    rows.collect()
}

impl NameIndex for SqliteNameIndex {
    async fn reindex(&self, novel_id: i64, lang: &str) -> Result<usize, AppError> {
        let lang = lang.to_string();
        self.with_conn(move |conn| index_names(conn, novel_id, &lang))
            .await
    }

    async fn move_entry(&self, from: &str, into: &str) -> Result<(), AppError> {
        let (from, into) = (from.to_string(), into.to_string());
        self.with_conn(move |conn| {
            conn.execute(
                "update wiki_names set entry_uid = ?2 where entry_uid = ?1",
                [from, into],
            )?;
            Ok(())
        })
        .await
    }

    async fn nearest(
        &self,
        novel_id: i64,
        lang: &str,
        phrases: &[String],
    ) -> Result<Vec<Option<(NearName, f32)>>, AppError> {
        let (lang, phrases) = (lang.to_string(), phrases.to_vec());
        self.with_conn(move |conn| nearest(conn, novel_id, &lang, &phrases))
            .await
    }

    async fn near_relations(
        &self,
        novel_id: i64,
        query: &str,
        limit: usize,
    ) -> Result<Vec<(NearRelation, f32)>, AppError> {
        let query = query.to_string();
        self.with_conn(move |conn| near_relations(conn, novel_id, &query, limit))
            .await
    }

    async fn close_pairs(
        &self,
        novel_id: i64,
        lang: &str,
        max: f32,
    ) -> Result<Vec<(String, String, f32)>, AppError> {
        let lang = lang.to_string();
        self.with_conn(move |conn| close_pairs(conn, novel_id, &lang, max))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::{learn_service, merge_service, recall_service};
    use crate::shared::open_library;
    use crate::testing::book;
    use bennovel_core::modules::wiki::{AiEntry, AiRelation};
    use serde_json::json;
    use std::path::Path;

    fn ai(name: &str, kind: &str, translated: &str, meta: serde_json::Value) -> AiEntry {
        serde_json::from_value(json!({
            "name": name, "kind": kind, "translated": translated, "meta": meta
        }))
        .unwrap()
    }

    /// Adds entries as the AI found them, each `(chapter, entry)`; returns their uids.
    async fn upsert(path: &Path, novel: i64, items: Vec<(i64, AiEntry)>) -> Vec<String> {
        let learn = learn_service(open_library(path).await.unwrap());
        let mut uids = Vec::new();
        for (chapter, item) in items {
            let uid = learn.upsert(novel, "vi", Some(chapter), item).await;
            uids.push(uid.unwrap().unwrap());
        }
        uids
    }

    async fn merge_near(path: &Path, novel: i64) -> usize {
        let db = open_library(path).await.unwrap();
        merge_service(db, path)
            .merge_near(novel, "vi")
            .await
            .unwrap()
    }

    async fn live(path: &Path, novel: i64) -> Vec<bennovel_core::modules::wiki::WikiEntry> {
        let db = open_library(path).await.unwrap();
        learn_service(db).entries(novel).await.unwrap()
    }

    #[tokio::test]
    async fn names_written_two_ways_merge_through_the_vector_table() {
        let (conn, novel) = book("vec");
        let path = Path::new(conn.path().unwrap());
        let index = SqliteNameIndex::new(path.to_path_buf());
        let uids = upsert(
            path,
            novel,
            vec![
                (1, ai("林动", "character", "Lâm Động", json!({}))),
                // The same man under a longer form of his name, met later.
                (4, ai("林动哥", "character", "Lâm Động ca", json!({}))),
                // Another man and a place that start alike.
                (2, ai("林琅天", "character", "Lâm Lang Thiên", json!({}))),
                (2, ai("林家", "faction", "Lâm Gia", json!({}))),
            ],
        )
        .await;
        assert_eq!(index.reindex(novel, "vi").await.unwrap(), 4);
        // Embedded once: nothing more to do.
        assert_eq!(index.reindex(novel, "vi").await.unwrap(), 0);
        // A longer name that holds his is another source: not merged.
        assert_eq!(merge_near(path, novel).await, 0);
        assert_eq!(live(path, novel).await.len(), 4);
        // The same source written another way (a hyphen, case) is one entry.
        let seol = upsert(
            path,
            novel,
            vec![
                (1, ai("Seol-Hwi", "character", "Tuyết Huy", json!({}))),
                (5, ai("Seol Hwi", "character", "Tuyết Hui", json!({}))),
            ],
        )
        .await;
        index.reindex(novel, "vi").await.unwrap();
        assert_eq!(merge_near(path, novel).await, 1);
        let all = live(path, novel).await;
        assert_eq!(all.len(), 5);
        let kept = all.iter().find(|e| e.uid == seol[0]).unwrap();
        assert_eq!(kept.aliases, vec!["Seol Hwi"]);
        assert!(all.iter().any(|e| e.uid == uids[0]));
        // The vector table follows the merge.
        index.reindex(novel, "vi").await.unwrap();
        let rows: i64 = conn
            .query_row(
                "select count(*) from wiki_names where entry_uid = ?1",
                [&seol[0]],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 2);
    }

    #[tokio::test]
    async fn levels_of_two_ladders_are_not_merged() {
        let (conn, novel) = book("ladders");
        let path = Path::new(conn.path().unwrap());
        let level = |name: &str, system: &str| ai(name, "level", name, json!({ "system": system }));
        // The same source written another way: the one of the same ladder merges, the
        // other ladder's stays apart, and a name that only holds it is another source.
        upsert(
            path,
            novel,
            vec![
                (1, level("Nhất Phẩm", "Luyện đan sư")),
                (2, level("Nhất-Phẩm", "Võ giả")),
                (3, level("Nhất Phẩm Đan", "Luyện đan sư")),
                (4, level("Nhất  Phẩm", "Luyện đan sư")),
            ],
        )
        .await;
        let index = SqliteNameIndex::new(path.to_path_buf());
        index.reindex(novel, "vi").await.unwrap();
        assert_eq!(live(path, novel).await.len(), 4);
        assert_eq!(merge_near(path, novel).await, 1);
        let all = live(path, novel).await;
        assert_eq!(all.len(), 3);
        assert!(all
            .iter()
            .any(|e| e.name == "Nhất Phẩm" && e.meta.system == "Luyện đan sư"));
    }

    #[tokio::test]
    async fn lookup_answers_from_the_names_table_with_the_meta() {
        let (conn, novel) = book("lookup");
        let path = Path::new(conn.path().unwrap());
        upsert(
            path,
            novel,
            vec![
                (
                    1,
                    ai(
                        "Kim Đan",
                        "level",
                        "Kim Đan",
                        json!({ "system": "Luyện khí sĩ" }),
                    ),
                ),
                (
                    1,
                    ai(
                        "Ninh Diêu",
                        "character",
                        "Ninh Diêu",
                        json!({ "level": "Nguyên Anh" }),
                    ),
                ),
            ],
        )
        .await;
        SqliteNameIndex::new(path.to_path_buf())
            .reindex(novel, "vi")
            .await
            .unwrap();
        let meta: String = conn
            .query_row(
                "select meta from wiki_names where raw = 'Kim Đan'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(meta.contains("Luyện khí sĩ"));
        let recall = recall_service(open_library(path).await.unwrap(), path);
        let found = recall.lookup(novel, "vi", "Ninh Diêu").await.unwrap();
        assert_eq!(found[0]["meta"]["level"], "Nguyên Anh");
        assert_eq!(recall.lookup(novel, "vi", "  ").await.unwrap(), json!([]));
    }

    #[tokio::test]
    async fn relations_get_vectors_and_entries_keep_the_books_source_language() {
        let (conn, novel) = book("lang-source");
        let path = Path::new(conn.path().unwrap());
        let uids = upsert(
            path,
            novel,
            vec![
                (1, ai("Baek Ho", "character", "Bạch Hổ", json!({}))),
                (1, ai("Seol-Hwi", "character", "Tuyết Huy", json!({}))),
            ],
        )
        .await;
        let rel = AiRelation {
            from: "Baek Ho".into(),
            to: "Seol-Hwi".into(),
            relation: "master_of".into(),
            note: "Dạy võ cho hắn.".into(),
        };
        learn_service(open_library(path).await.unwrap())
            .relate(novel, "vi", Some(1), &rel)
            .await
            .unwrap()
            .unwrap();
        let index = SqliteNameIndex::new(path.to_path_buf());
        index.reindex(novel, "vi").await.unwrap();
        let (dest, ls, ld): (String, String, String) = conn
            .query_row(
                "select dest, lang_source, lang_dest from novel_wiki where entry_uid = ?1",
                [&uids[1]],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            (dest.as_str(), ls.as_str(), ld.as_str()),
            ("Tuyết Huy", "en", "vi")
        );
        let near = index
            .near_relations(novel, "Baek Ho master_of Seol-Hwi", 3)
            .await
            .unwrap();
        assert_eq!(near.len(), 1);
        assert_eq!(near[0].0.from, "Baek Ho");
        assert!(near[0].1 < 0.5, "{}", near[0].1);
        // Words far from every relation are far enough for lookup to drop them.
        let far = index.near_relations(novel, "quán trọ bên sông", 3).await;
        assert!(far.unwrap().iter().all(|(_, d)| *d >= 0.5));
    }
}
