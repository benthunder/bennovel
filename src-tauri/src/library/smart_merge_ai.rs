//! The AI step of smart merge (`smart_merge.rs` finds candidates on the device first).
//!
//! The AI is sent everything the book knows about the entries (`Records`): their
//! translated and original names, aliases, how each chapter translated those original
//! names, a description and the relationships. It answers with groups of entries that
//! are one, the entry to keep and the final name to use (`Group`); one entry alone with a
//! better name is a group too. Nothing is merged until the user reviews the groups and
//! picks them (`WikiMergeService::apply_groups`): the entries go into the kept one, it takes the final name,
//! and every old name, as entries and chapters wrote it, is written over in the
//! translated chapters (`smart_merge::rewrite`).
//!
//! The AI also puts right an original name that is not one: the translation requests
//! sometimes wrote the Vietnamese name as the original ("Chích Minh" for "Cheok
//! Myeong"). Each record also says which original names the chapters gave for its
//! translated name, and the AI answers the right one (`raw`); applying it makes that the
//! entry's name and keeps the wrong one as an alias, so the next chapters that write it
//! again land on the same entry.
//!
//! For one entry (`for_entry`), the entry, the candidates found on the device and the
//! closest names of its kind go in one request. For the whole wiki (`for_wiki`), the
//! groups found on the device and the other entries are packed, kind by kind, into
//! blocks of about `BLOCK` letters, never cutting an entry or a group, and the blocks run
//! `PARALLEL` at a time until all are done.

use super::llm::{AiError, Chat};
use super::smart_merge;
use super::wiki::{self, Entry, WIKI_LANG};
use bennovel_core::modules::wiki::flows::prompts::merge_prompt;
use bennovel_core::modules::wiki::merge_groups;
use rusqlite::Connection;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub use bennovel_core::modules::wiki::merge_groups::build;
pub use bennovel_core::modules::wiki::{
    MergeAnswer as Answered, MergeGroup as Group, MergeRecords as Records,
};

/// Requests at the same time for the whole wiki.
pub const PARALLEL: usize = 3;

/// The book's records for the AI, read from the library.
pub fn records(conn: &Connection, novel_id: i64) -> rusqlite::Result<Records> {
    let found = wiki::found_names(conn, novel_id, WIKI_LANG)?;
    let book = wiki::book_lang(conn, novel_id).unwrap_or_default();
    Ok(Records::new(
        wiki::entries(conn, novel_id)?,
        &found,
        &wiki::relations(conn, novel_id)?,
        &book,
    ))
}

/// Asks about one block of entries (numbered from 1 in order) and reads the groups back
/// by uid. With `one`, only the group holding entry [1].
pub fn ask_block(
    rec: &Records,
    llm: &dyn Chat,
    block: &[&Entry],
    one: bool,
) -> Result<Vec<Answered>, AiError> {
    let list: Vec<String> = block
        .iter()
        .enumerate()
        .map(|(i, e)| rec.line(i + 1, e))
        .collect();
    let reply = llm.chat(&merge_prompt(one, &rec.book), &list.join("\n"))?;
    let uids: Vec<&str> = block.iter().map(|e| e.uid.as_str()).collect();
    Ok(Answered::read(&reply, &uids, one))
}

fn ask(rec: &Records, llm: &dyn Chat, block: &[&Entry], one: bool) -> Result<Vec<Group>, AiError> {
    Ok(ask_block(rec, llm, block, one)?
        .iter()
        .filter_map(|a| build(rec, a))
        .collect())
}

/// The AI's groups for one entry: the entry first, then the candidates found on the
/// device, then the closest names of its kind, as many as fit one block.
pub fn for_entry(
    conn: &Connection,
    llm: &dyn Chat,
    novel_id: i64,
    uid: &str,
) -> Result<Vec<Group>, AiError> {
    let rec = records(conn, novel_id)?;
    let local = smart_merge::for_entry(conn, novel_id, uid)?;
    let block = merge_groups::entry_block(&rec, uid, &local);
    if block.is_empty() {
        return Ok(vec![]);
    }
    let skips = smart_merge::skipped(conn, novel_id)?;
    Ok(ask(&rec, llm, &block, true)?
        .into_iter()
        .filter(|g| !skips.contains(&g.key()))
        .collect())
}

/// The whole wiki cut in blocks, as entry uids: what the merge queue stores.
pub fn wiki_blocks(conn: &Connection, novel_id: i64) -> rusqlite::Result<Vec<Vec<String>>> {
    let rec = records(conn, novel_id)?;
    let pairs = smart_merge::suggest(conn, novel_id)?;
    Ok(merge_groups::wiki_blocks(&rec, &pairs))
}

/// The AI's groups for the whole wiki, the blocks `PARALLEL` at a time. `progress` gets
/// (blocks done, blocks). A block that fails is left out when others answered; when
/// every block failed, the first error is returned.
pub fn for_wiki(
    conn: &Connection,
    llm: &dyn Chat,
    novel_id: i64,
    progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> Result<Vec<Group>, AiError> {
    let rec = records(conn, novel_id)?;
    let pairs = smart_merge::suggest(conn, novel_id)?;
    let blocks = merge_groups::blocks(&rec, &merge_groups::units(&rec, &pairs));
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Result<Vec<Group>, AiError>)>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..PARALLEL.min(blocks.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(b) = blocks.get(i) else { break };
                let entries: Vec<&Entry> = b.iter().map(|&k| &rec.all[k]).collect();
                let r = ask(&rec, llm, &entries, false);
                results.lock().unwrap().push((i, r));
                let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                if let Some(p) = progress {
                    p(d, blocks.len());
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(i, _)| *i);
    let mut out = Vec::new();
    let mut first_err = None;
    let mut answered = false;
    for (_, r) in results {
        match r {
            Ok(g) => {
                answered = true;
                out.extend(g);
            }
            Err(e) => {
                first_err.get_or_insert(e);
            }
        }
    }
    match first_err {
        Some(e) if !answered => Err(e),
        _ => Ok(out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::translate::tests::book;
    use crate::library::wiki::EntryInput;
    use std::collections::BTreeMap;

    fn add(
        conn: &Connection,
        novel: i64,
        kind: &str,
        raw: &str,
        vi: &str,
        summary: &str,
    ) -> String {
        let mut names = BTreeMap::new();
        names.insert("vi".to_string(), vi.to_string());
        let mut summaries = BTreeMap::new();
        if !summary.is_empty() {
            summaries.insert("vi".to_string(), summary.to_string());
        }
        let e = wiki::save(
            conn,
            novel,
            EntryInput {
                uid: None,
                kind: kind.into(),
                name: raw.into(),
                names,
                aliases: vec![],
                summaries,
                rank: None,
                meta: Default::default(),
            },
        )
        .unwrap();
        conn.execute(
            "update wiki_entries set source = 'ai' where uid = ?1",
            [&e.uid],
        )
        .unwrap();
        e.uid
    }

    struct Judge {
        reply: String,
        sent: Mutex<Vec<(String, String)>>,
    }

    impl Chat for Judge {
        fn chat(&self, system: &str, user: &str) -> Result<String, AiError> {
            self.sent.lock().unwrap().push((system.into(), user.into()));
            Ok(self.reply.clone())
        }
        fn model(&self) -> &str {
            "judge"
        }
    }

    fn judge(reply: &str) -> Judge {
        Judge {
            reply: reply.into(),
            sent: Default::default(),
        }
    }

    fn facts(conn: &Connection, chapter: i64, items: &[(&str, &str)]) {
        let entries: Vec<serde_json::Value> = items
            .iter()
            .map(|(n, t)| serde_json::json!({ "name": n, "translated": t }))
            .collect();
        let found = vec![serde_json::json!({ "entries": entries }).to_string()];
        conn.execute(
            "insert or replace into chapter_wiki_facts (chapter_id, lang, facts, created_at) values (?1, 'vi', ?2, 0)",
            rusqlite::params![chapter, serde_json::to_string(&found).unwrap()],
        )
        .unwrap();
    }

    #[test]
    fn one_entry_gets_its_group_and_final_name_and_everything_is_replaced() {
        let (conn, novel) = book("smart-ai-entry");
        let a = add(
            &conn,
            novel,
            "character",
            "Seol-Hwi",
            "Seol-Hwi",
            "Đệ tử Hoa Sơn.",
        );
        add(&conn, novel, "character", "Seol Hwi", "Tuyết Hui", "");
        add(&conn, novel, "character", "Gu Dae-yeom", "Cừu Đại Diễm", "");
        // Chapter 1 wrote her "Tuyết Hy".
        facts(&conn, 10, &[("Seol-Hwi", "Tuyết Hy")]);
        let j = judge(
            r#"{"groups":[{"ids":[1,2],"keep":1,"name":"Tuyết Huy","why":"cùng một người"},{"ids":[3],"name":"Cừu Đại Diễm"}]}"#,
        );
        let g = for_entry(&conn, &j, novel, &a).unwrap();
        assert_eq!(g.len(), 1, "{g:?}");
        assert_eq!(g[0].into.uid, a);
        assert_eq!(g[0].members.len(), 1);
        assert_eq!(g[0].name, "Tuyết Huy");
        // Everything the AI was told about the entry.
        let (system, user) = j.sent.lock().unwrap()[0].clone();
        assert!(system.contains("Chỉ trả về nhóm có mục số [1]"));
        let first = user.lines().next().unwrap();
        assert!(first.starts_with("[1] Seol-Hwi | gốc: Seol-Hwi"), "{first}");
        assert!(
            first.contains("các chương đã dịch thành: Tuyết Hy (chương 1)"),
            "{first}"
        );
        assert!(first.contains("mô tả: Đệ tử Hoa Sơn."), "{first}");
    }

    #[test]
    fn the_wiki_blocks_are_asked_in_parallel() {
        let (conn, novel) = book("smart-ai-wiki");
        // Long descriptions, so the characters need several blocks.
        let long = "Một mô tả dài. ".repeat(20);
        for i in 0..80 {
            add(
                &conn,
                novel,
                "character",
                &format!("Raw {i:02}"),
                &format!("Tên {i:02}"),
                &long,
            );
        }
        add(&conn, novel, "place", "Hua", "Hoa Sơn", "");
        let rec = records(&conn, novel).unwrap();
        let pairs = smart_merge::suggest(&conn, novel).unwrap();
        let bl = merge_groups::wiki_blocks(&rec, &pairs);
        assert!(bl.len() >= 3, "{}", bl.len());
        let j = judge(r#"{"groups":[]}"#);
        let seen = Mutex::new(Vec::new());
        let g = for_wiki(
            &conn,
            &j,
            novel,
            Some(&|d, n| seen.lock().unwrap().push((d, n))),
        )
        .unwrap();
        assert!(g.is_empty());
        assert_eq!(j.sent.lock().unwrap().len(), bl.len());
        assert_eq!(seen.lock().unwrap().len(), bl.len());
    }

    #[test]
    fn a_vietnamese_original_name_is_put_right_from_what_the_chapters_gave() {
        let (conn, novel) = book("smart-ai-raw");
        // The book is in English; one request wrote the Vietnamese name as the original.
        let a = add(
            &conn,
            novel,
            "character",
            "Chích Minh",
            "Chích Minh",
            "Kiếm khách.",
        );
        add(&conn, novel, "character", "Cheok Myeong", "Chích Minh", "");
        let c = add(&conn, novel, "character", "Jin Ho", "Chân Hạo", "");
        facts(&conn, 10, &[("Chích Minh", "Chích Minh")]);
        facts(&conn, 11, &[("Cheok Myeong", "Chích Minh")]);
        let j = judge(
            r#"{"groups":[{"ids":[1,2],"keep":1,"name":"Chích Minh","raw":"Cheok Myeong","why":"cùng một người, gốc ghi nhầm tiếng Việt"}]}"#,
        );
        let g = for_entry(&conn, &j, novel, &a).unwrap();
        assert_eq!(g.len(), 1, "{g:?}");
        assert_eq!(g[0].raw, "Cheok Myeong");
        let (system, user) = j.sent.lock().unwrap()[0].clone();
        assert!(system.contains("nguyên tác (English)"), "{system}");
        let first = user.lines().next().unwrap();
        assert!(
            first.contains("tên gốc các chương ghi cho tên dịch này: Cheok Myeong (chương 2)"),
            "{first}"
        );

        // A Vietnamese "raw" is no fix.
        let j = judge(r#"{"groups":[{"ids":[1],"name":"Chân Hạo","raw":"Chân Hạo"}]}"#);
        assert!(for_entry(&conn, &j, novel, &c).unwrap().is_empty());
    }

    #[test]
    fn a_right_original_name_another_live_entry_has_is_not_offered() {
        let (conn, novel) = book("smart-ai-taken-raw");
        let a = add(&conn, novel, "character", "Seol Hwi", "Tuyết Huy", "");
        add(&conn, novel, "character", "Seol-Hwi", "Tiết Huy", "");
        let rec = records(&conn, novel).unwrap();
        // Only the fix was asked, and it can't be made: nothing to show.
        let ans = Answered {
            uids: vec![a.clone()],
            keep: None,
            name: "Tuyết Huy".into(),
            raw: "Seol-Hwi".into(),
            why: String::new(),
        };
        assert!(build(&rec, &ans).is_none());
    }
}
