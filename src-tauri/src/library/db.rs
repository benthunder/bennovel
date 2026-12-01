//! The on-device library: one SQLite file per user, holding the imported books, their
//! chapters and translations, history, replace rules and the wiki.

use rusqlite::Connection;
use std::path::Path;

/// The schema steps (`bennovel_migration`); `PRAGMA user_version` records what ran.
const MIGRATIONS: &[&str] = &bennovel_migration::LEGACY_SQL;

/// The migration (1-based) after which `content` holds blocks.
const BLOCKS_VERSION: usize = 18;
/// The migration (1-based) that moves `content` into table `segments`.
const SEGMENTS_VERSION: usize = 19;
/// The migration (1-based) after which the wiki only keeps proper nouns: common nouns
/// and chapter headings older versions let in are cleaned out by `wiki::tidy_all`.
const TIDY_VERSION: usize = 24;
/// The migration (1-based) after which aliases that are a piece of the entry's name are
/// cleaned out by `wiki::drop_pieces_all`.
const PIECES_VERSION: usize = 26;
/// The migration (1-based) after which common nouns among aliases and translated names
/// are cleaned out by `wiki::drop_common_all`.
const COMMON_VERSION: usize = 28;

pub use bennovel_core::shared::now_ms;

/// Schema version this app writes (`PRAGMA user_version` after migrating).
pub fn schema_version() -> i64 {
    MIGRATIONS.len() as i64
}

/// Builds sqlite-vec (`vec_distance_cosine`…) into every connection opened from here
/// on; it is compiled into the app, so it works on Android too.
fn load_vec() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        #[allow(clippy::missing_transmute_annotations)]
        rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
            sqlite_vec::sqlite3_vec_init as *const (),
        )));
    });
}

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    load_vec();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut conn = Connection::open(path)?;
    // Many connections write this file at once (the translation threads, wiki and
    // merge queues, imports, the commands): a writer waits for the lock instead of
    // failing with "database is locked" after rusqlite's 5 seconds, and every
    // transaction takes the write lock when it begins, since a deferred one that
    // reads first can't wait when it later writes (SQLITE_BUSY at once in WAL).
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    {
        // Turning a new file to WAL and migrating it, one connection at a time.
        let _one = MIGRATING.lock().unwrap_or_else(|e| e.into_inner());
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut conn)?;
    }
    Ok(conn)
}

pub use bennovel_infra::BUSY_TIMEOUT;

/// One migration at a time in this process: the app opens the library file from many
/// tasks at once (the queues, the commands), and two of them migrating together left
/// some libraries with tables a schema version below what they have (`effective`).
static MIGRATING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let version = |c: &Connection| -> rusqlite::Result<usize> {
        Ok(c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize)
    };
    let mut done = version(conn)?;
    if done >= MIGRATIONS.len() {
        return Ok(());
    }
    // A library whose version went back below the tables it has (two connections
    // migrating at once, in an older app) goes on from what it really has.
    let real = effective(conn)?;
    if real > done {
        conn.pragma_update(None, "user_version", real as i64)?;
        done = real;
    }
    // Some migrations rebuild a table; with foreign keys on, dropping the old one would
    // delete the rows that point at it.
    conn.pragma_update(None, "foreign_keys", false)?;
    let result = (|| {
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(done) {
            // Taken before anything is read, so another process can't migrate meanwhile;
            // a migration already made by one is skipped.
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            if version(&tx)? > i {
                continue;
            }
            tx.execute_batch(sql)?;
            if i + 1 == BLOCKS_VERSION {
                super::blocks::convert_all(&tx)?;
            }
            if i + 1 == SEGMENTS_VERSION {
                super::segments::migrate_all(&tx)?;
            }
            // Run on the latest schema, which the wiki's code reads.
            if i + 1 == MIGRATIONS.len() && done < TIDY_VERSION {
                super::wiki::tidy_all(&tx)?;
            }
            if i + 1 == MIGRATIONS.len() && done < PIECES_VERSION {
                super::wiki::drop_pieces_all(&tx)?;
                super::wiki::tidy_vi_all(&tx)?;
            }
            if i + 1 == MIGRATIONS.len() && done < COMMON_VERSION {
                super::wiki::drop_common_all(&tx)?;
            }
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(())
    })();
    conn.pragma_update(None, "foreign_keys", true)?;
    result
}

/// What a migration leaves that can be seen in the schema: the tables and indexes it
/// creates and the columns it adds ((table, Some(column)) for a column). A table built
/// to replace another (`…_new`, renamed after) is not one.
fn effects(sql: &str) -> Vec<(String, Option<String>)> {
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

/// The schema version a library really has: the last migration all of whose tables,
/// indexes and columns are there (0 for a new file).
fn effective(conn: &Connection) -> rusqlite::Result<usize> {
    let has = |(t, c): &(String, Option<String>)| -> rusqlite::Result<bool> {
        Ok(match c {
            None => {
                conn.query_row(
                    "select count(*) from sqlite_master where name = ?1",
                    [t],
                    |r| r.get::<_, i64>(0),
                )? > 0
            }
            Some(c) => {
                conn.query_row(
                    "select count(*) from pragma_table_info(?1) where name = ?2",
                    [t, c],
                    |r| r.get::<_, i64>(0),
                )? > 0
            }
        })
    };
    let mut real = 0;
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let seen = effects(sql);
        if seen.is_empty() {
            continue;
        }
        let mut all = true;
        for e in &seen {
            if !has(e)? {
                all = false;
                break;
            }
        }
        if all {
            real = i + 1;
        }
    }
    Ok(real)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seaorm_migrator_builds_the_same_schema() {
        use bennovel_migration::{Migrator, MigratorTrait};
        let dir = crate::book::test_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = dir.join(format!("schema-legacy-{}.sqlite3", std::process::id()));
        let seaorm = dir.join(format!("schema-seaorm-{}.sqlite3", std::process::id()));
        for p in [&legacy, &seaorm] {
            let _ = std::fs::remove_file(p);
        }
        let schema = |conn: &Connection| -> Vec<(String, Option<String>)> {
            conn.prepare(
                "select name, sql from sqlite_master
                 where name not like 'sqlite_%' and name <> 'seaql_migrations' order by name",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
        };
        let want = schema(&open(&legacy).unwrap());
        let path = seaorm.clone();
        crate::shared::block_on(|| async move {
            let db = bennovel_infra::connect(&path).await?;
            Migrator::up(&db, None)
                .await
                .map_err(|e| bennovel_core::shared::AppError::Db(e.to_string()))
        })
        .unwrap();
        assert_eq!(schema(&Connection::open(&seaorm).unwrap()), want);
    }

    #[test]
    fn old_plain_text_becomes_blocks() {
        assert!(MIGRATIONS[BLOCKS_VERSION - 1].contains("blocks::convert_all"));
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..BLOCKS_VERSION - 1] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", BLOCKS_VERSION as i64 - 1)
            .unwrap();
        conn.execute_batch(
            "insert into authors (id, slug, name) values (1, 'a', 'A');
             insert into novels (id, slug, author_id, original_lang, book_key) values (1, 'n', 1, 'vi', 'k');
             insert into chapters (id, novel_id, number) values (1, 1, 1);
             insert into chapter_translations (chapter_id, lang, source, title, content)
               values (1, 'vi', 'original', 'C1', 'Câu một. Câu hai.' || char(10, 10, 65532) || 'img_1');",
        )
        .unwrap();
        // An older app's AI text, half way: its second block was still to come.
        conn.execute(
            "insert into chapter_translations (chapter_id, lang, style, source, state, title, content)
             values (1, 'en', 'natural', 'ai', 'draft', 'C1', ?1)",
            [r#"[null,{"type":"img","content":"img_1"}]"#],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert!(MIGRATIONS[SEGMENTS_VERSION - 1].contains("create table segments"));
        let rows: Vec<(String, String, i64, String, String)> = conn
            .prepare("select lang, style, position, type, content from segments order by lang desc, position")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            rows,
            vec![
                (
                    "vi".into(),
                    "".into(),
                    0,
                    "text".into(),
                    r#"["Câu một.","Câu hai."]"#.into()
                ),
                ("vi".into(), "".into(), 1, "img".into(), "img_1".into()),
                (
                    "en".into(),
                    "natural".into(),
                    1,
                    "img".into(),
                    "img_1".into()
                ),
            ]
        );
        let left: i64 = conn
            .query_row(
                "select count(*) from chapter_translations where content <> ''",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn the_multilingual_wiki_keeps_older_entries_and_relations() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for sql in &MIGRATIONS[..9] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 9).unwrap();
        conn.execute_batch(
            "insert into authors (id, slug, name) values (1, 'a', 'A');
             insert into novels (id, slug, author_id, original_lang, book_key) values (1, 'n', 1, 'zh', 'k');
             insert into wiki_entries (id, uid, novel_id, kind, name, names, summary, updated_at) values
               (1, 'a', 1, 'character', '林动', '{\"vi\":\"Lâm Động\"}', 'Nhân vật chính.', 1),
               (2, 'b', 1, 'place', '炎城', '{}', 'A city.', 1),
               (3, 'c', 1, 'term', '元力', '{}', '', 1);
             insert into wiki_relations (uid, novel_id, from_uid, to_uid, kind, updated_at)
               values ('r', 1, 'a', 'b', 'sống ở', 1);
             insert into wiki_vectors (entry_id, model, text, embedding) values (1, 'm', 't', x'00');",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        let rows: Vec<(String, String)> = conn
            .prepare("select uid, summaries from wiki_entries order by id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows[0], ("a".into(), r#"{"vi":"Nhân vật chính."}"#.into()));
        assert_eq!(rows[1], ("b".into(), r#"{"raw":"A city."}"#.into()));
        assert_eq!(rows[2], ("c".into(), "{}".into()));
        let kept: (i64, String) = conn
            .query_row(
                "select (select count(*) from wiki_relations), (select labels from wiki_relations)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(kept, (1, "{}".into()));
        conn.execute(
            "insert into wiki_entries (uid, novel_id, kind, name, rank, updated_at) values ('d', 1, 'level', '斗师', 2, 1)",
            [],
        )
        .unwrap();
        let fk: bool = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert!(fk);
    }

    #[test]
    fn opening_a_new_library_from_many_tasks_at_once_migrates_it_once() {
        for round in 0..4 {
            let dir = std::env::temp_dir().join(format!("bennovel-race-{round}-{}", now_ms()));
            let path = dir.join("lib.sqlite3");
            let errors: Vec<String> = std::thread::scope(|s| {
                let all: Vec<_> = (0..6)
                    .map(|_| s.spawn(|| open(&path).err().map(|e| e.to_string())))
                    .collect();
                all.into_iter().filter_map(|h| h.join().unwrap()).collect()
            });
            assert!(errors.is_empty(), "{errors:?}");
            let conn = open(&path).unwrap();
            let v: i64 = conn
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(v, schema_version());
        }
    }

    #[test]
    fn a_library_whose_version_went_back_goes_on_from_the_tables_it_has() {
        let dir = std::env::temp_dir().join(format!("bennovel-back-{}", now_ms()));
        let path = dir.join("lib.sqlite3");
        let conn = open(&path).unwrap();
        conn.execute_batch(
            "insert into authors (id, slug, name) values (1, 'a', 'A');
             insert into novels (id, slug, author_id, original_lang, book_key) values (1, 'n', 1, 'en', 'k');",
        )
        .unwrap();
        // As the race in older apps left it: the tables of every migration, the version of the 6th.
        conn.pragma_update(None, "user_version", 6).unwrap();
        drop(conn);
        let conn = open(&path).unwrap();
        let v: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, schema_version());
        let books: i64 = conn
            .query_row("select count(*) from novels", [], |r| r.get(0))
            .unwrap();
        assert_eq!(books, 1);
        // Only the last migration missing: it alone runs.
        conn.execute_batch(
            "drop view novel_wiki; drop view novel_wiki_relation; drop table global_wiki;
             alter table wiki_entries drop column lang_source;
             alter table wiki_names drop column lang_source;
             alter table wiki_relations drop column embedding;
             alter table wiki_relations drop column model;",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 3).unwrap();
        drop(conn);
        let conn = open(&path).unwrap();
        let n: i64 = conn
            .query_row(
                "select count(*) from pragma_table_info('wiki_entries') where name = 'lang_source'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        let n: i64 = conn
            .query_row(
                "select count(*) from sqlite_master where name in ('global_wiki', 'novel_wiki')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn every_migration_with_a_table_or_column_is_seen() {
        let e = effects(MIGRATIONS[22]);
        assert_eq!(e, vec![("wiki_merge_blocks".to_string(), None)]);
        let seen = MIGRATIONS.iter().filter(|m| !effects(m).is_empty()).count();
        assert!(seen >= 15, "{seen}");
    }

    #[test]
    fn the_last_wiki_cleanup_is_the_last_migration() {
        assert_eq!(TIDY_VERSION, 24);
        assert!(MIGRATIONS[TIDY_VERSION - 1].contains("tidy_all"));
        assert_eq!(PIECES_VERSION, 26);
        assert!(MIGRATIONS[PIECES_VERSION - 1].contains("drop_pieces_all"));
        assert_eq!(COMMON_VERSION, MIGRATIONS.len());
        assert!(MIGRATIONS[COMMON_VERSION - 1].contains("drop_common_all"));
    }
}
