//! Smart merge for a book's wiki: finds entries that are one person, place or thing
//! written two ways ("Seol-Hwi" and "Seol Hwi", "Tuyết Hui" and "Tuyết Huy") from their
//! names, mostly the Vietnamese ones the translation used, and lists them for the user
//! to review (`suggest`). Nothing is merged until the user picks pairs (`apply`).
//!
//! Every merge, smart or by hand (`WikiMergeService`), also writes the kept entry's name
//! into the chapters translated before (`rewrite`) where they wrote the merged one, so
//! they show it without being translated again. The user's own replace list
//! (`rules.rs`) is theirs alone: merging never adds to it.

use super::llm::AiError;
use super::rules::Rule;
use super::wiki::{self, Entry, WIKI_LANG};
pub(crate) use bennovel_core::modules::wiki::merge_rules::{key, rule_ok, safe_find};
pub use bennovel_core::modules::wiki::{merge_sets, EntryMerge};
use bennovel_core::shared::replace_words;
use rusqlite::Connection;

/// The name an entry is written with in the translation.
pub use bennovel_core::modules::wiki::skip_key;

pub(crate) fn shown(e: &Entry) -> &str {
    e.shown()
}

/// The book's live entries that look like one, for the user to review.
#[cfg(test)]
pub fn suggest(
    conn: &Connection,
    novel_id: i64,
) -> rusqlite::Result<Vec<bennovel_core::modules::wiki::MergeSuggestion>> {
    let all = wiki::entries(conn, novel_id)?;
    Ok(merge_sets::suggest(&all, &skipped(conn, novel_id)?))
}

#[cfg(test)]
/// Sets a suggestion aside as already right: the same entries are never suggested
/// together again (nor, for one entry alone, with another name).
pub fn skip(conn: &Connection, novel_id: i64, uids: &[String]) -> rusqlite::Result<()> {
    conn.execute(
        "insert or ignore into wiki_merge_skips (novel_id, uids, created_at) values (?1, ?2, ?3)",
        rusqlite::params![
            novel_id,
            skip_key(uids.iter().map(String::as_str)),
            super::db::now_ms()
        ],
    )?;
    Ok(())
}

/// The keys (`skip_key`) of the book's suggestions set aside.
pub fn skipped(
    conn: &Connection,
    novel_id: i64,
) -> rusqlite::Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare("select uids from wiki_merge_skips where novel_id = ?1")?;
    let rows = stmt.query_map([novel_id], |r| r.get(0))?;
    rows.collect()
}

/// What smart merge finds for entry `uid` (`merge_sets::for_entry`).
pub fn for_entry(conn: &Connection, novel_id: i64, uid: &str) -> rusqlite::Result<EntryMerge> {
    let all = wiki::entries(conn, novel_id)?;
    let found = wiki::found_names(conn, novel_id, WIKI_LANG)?;
    Ok(merge_sets::for_entry(
        &all,
        &skipped(conn, novel_id)?,
        &found,
        uid,
    ))
}

/// Writes the kept name into the book's Vietnamese translations where the merged names
/// were written (`new`: find → replace, longest first): every translated paragraph and
/// chapter title, as whole words. The user's replace list is not touched. Returns the
/// paragraphs and titles changed.
pub fn rewrite(conn: &Connection, novel_id: i64, new: &[Rule]) -> rusqlite::Result<usize> {
    let mut new: Vec<&Rule> = new
        .iter()
        .filter(|r| !r.find.trim().is_empty() && r.find != r.replace)
        .collect();
    if new.is_empty() {
        return Ok(0);
    }
    new.sort_by_key(|r| std::cmp::Reverse(r.find.chars().count()));
    let fix = |text: &str| -> Option<String> {
        let mut out = text.to_string();
        let mut changed = false;
        for r in &new {
            if let Some(t) = replace_words(&out, &r.find, &r.replace) {
                out = t;
                changed = true;
            }
        }
        changed.then_some(out)
    };
    let mut stmt = conn.prepare(
        "select s.id, s.chapter_id, s.style, s.content from segments s
           join chapters c on c.id = s.chapter_id
         where c.novel_id = ?1 and s.lang = ?2 and s.style <> '' and s.type = 'text'",
    )?;
    let rows: Vec<(i64, i64, String, String)> = stmt
        .query_map(rusqlite::params![novel_id, WIKI_LANG], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    let mut touched: Vec<(i64, String)> = Vec::new();
    for (id, chapter, style, content) in rows {
        let Ok(sentences) = serde_json::from_str::<Vec<String>>(&content) else {
            continue;
        };
        let mut any = false;
        let fixed: Vec<String> = sentences
            .iter()
            .map(|t| match fix(t) {
                Some(f) => {
                    any = true;
                    f
                }
                None => t.clone(),
            })
            .collect();
        if any {
            conn.execute(
                "update segments set content = ?2 where id = ?1",
                rusqlite::params![id, serde_json::to_string(&fixed).unwrap_or(content)],
            )?;
            changed += 1;
            if !touched.contains(&(chapter, style.clone())) {
                touched.push((chapter, style));
            }
        }
    }
    let mut stmt = conn.prepare(
        "select t.id, t.title from chapter_translations t join chapters c on c.id = t.chapter_id
         where c.novel_id = ?1 and t.lang = ?2",
    )?;
    let titles: Vec<(i64, String)> = stmt
        .query_map(rusqlite::params![novel_id, WIKI_LANG], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (id, title) in titles {
        if let Some(t) = fix(&title) {
            conn.execute(
                "update chapter_translations set title = ?2,
                   updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') where id = ?1",
                rusqlite::params![id, t],
            )?;
            changed += 1;
        }
    }
    // A changed translation is the newer one when the library syncs.
    for (chapter, style) in touched {
        conn.execute(
            "update chapter_translations set updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             where chapter_id = ?1 and lang = ?2 and coalesce(style, '') = ?3",
            rusqlite::params![chapter, WIKI_LANG, style],
        )?;
    }
    Ok(changed)
}

/// Saves an entry the user edited; when its Vietnamese name changed, the old name is
/// written over with the new one in the translated chapters too (`rewrite`), and the
/// names table the translation reads follows. Returns the entry and the paragraphs changed.
pub fn save_entry(
    conn: &Connection,
    novel_id: i64,
    input: wiki::EntryInput,
) -> Result<(Entry, usize), AiError> {
    let before = match input.uid.as_deref() {
        Some(uid) => wiki::entries(conn, novel_id)?
            .into_iter()
            .find(|e| e.uid == uid),
        None => None,
    };
    let saved = wiki::save(conn, novel_id, input)?;
    let mut changed = 0;
    if let Some(old) = before {
        let (from, to) = (
            shown(&old).trim().to_string(),
            shown(&saved).trim().to_string(),
        );
        if !from.is_empty()
            && !to.is_empty()
            && from != to
            && from.chars().count() >= 2
            && !to.contains(&from)
        {
            changed = rewrite(
                conn,
                novel_id,
                &[Rule {
                    find: from,
                    replace: to,
                }],
            )?;
        }
    }
    wiki::index_names(conn, None, novel_id, WIKI_LANG)?;
    Ok((saved, changed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::translate::tests::book;
    use crate::library::wiki::EntryInput;
    use std::collections::BTreeMap;

    fn add(conn: &Connection, novel: i64, kind: &str, raw: &str, vi: &str) -> String {
        let mut names = BTreeMap::new();
        names.insert("vi".to_string(), vi.to_string());
        let e = wiki::save(
            conn,
            novel,
            EntryInput {
                uid: None,
                kind: kind.into(),
                name: raw.into(),
                names,
                aliases: vec![],
                summaries: BTreeMap::new(),
                rank: None,
                meta: Default::default(),
            },
        )
        .unwrap();
        // As if the AI had written it, so two of them can be merged.
        conn.execute(
            "update wiki_entries set source = 'ai' where uid = ?1",
            [&e.uid],
        )
        .unwrap();
        e.uid
    }

    #[test]
    fn a_pair_set_aside_is_not_suggested_again() {
        let (conn, novel) = book("smart-merge-skip");
        let a = add(&conn, novel, "character", "Seol-Hwi", "Tuyết Huy");
        let b = add(&conn, novel, "character", "Seol Hwi", "Tuyết Huy");
        assert_eq!(suggest(&conn, novel).unwrap().len(), 1);
        skip(&conn, novel, &[b.clone(), a.clone()]).unwrap();
        skip(&conn, novel, &[a.clone(), b.clone()]).unwrap();
        assert!(suggest(&conn, novel).unwrap().is_empty());
        assert!(for_entry(&conn, novel, &a).unwrap().pairs.is_empty());
        assert_eq!(skipped(&conn, novel).unwrap().len(), 1);
    }

    #[test]
    fn an_edited_name_is_written_into_the_translations() {
        let (conn, novel) = book("smart-merge-edit");
        let a = add(&conn, novel, "character", "Ack Bi", "Ác Bi");
        conn.execute_batch(
            r#"insert into chapter_translations (chapter_id, lang, style, source, state, title, content)
                 values (10, 'vi', 'natural', 'ai', 'published', 'Chương 1', '');
               insert into segments (chapter_id, lang, style, position, type, content) values
                 (10, 'vi', 'natural', 0, 'text', '["Ác Bi cười, Ác Binh đứng sau."]');"#,
        )
        .unwrap();
        let e = wiki::entries(&conn, novel)
            .unwrap()
            .into_iter()
            .find(|e| e.uid == a)
            .unwrap();
        let mut names = e.names.clone();
        names.insert("vi".into(), "Ách Bi".into());
        let (saved, n) = save_entry(
            &conn,
            novel,
            wiki::EntryInput {
                uid: Some(a.clone()),
                kind: e.kind.clone(),
                name: e.name.clone(),
                names,
                aliases: e.aliases.clone(),
                summaries: e.summaries.clone(),
                rank: e.rank,
                meta: e.meta.clone(),
            },
        )
        .unwrap();
        assert_eq!(shown(&saved), "Ách Bi");
        assert_eq!(n, 1);
        let text: String = conn
            .query_row(
                "select content from segments where chapter_id = 10 and lang = 'vi'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(text, r#"["Ách Bi cười, Ác Binh đứng sau."]"#);
    }
}
