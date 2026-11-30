//! Legacy glue for the merge queue (`merge_queue.rs`): the book's records read with
//! rusqlite and one block asked. The logic lives in the core (`MergeRecords`,
//! `merge_groups`, `flows::merge_flow`).

use super::llm::{AiError, Chat};
use super::smart_merge;
use super::wiki::{self, Entry, WIKI_LANG};
use bennovel_core::modules::wiki::flows::prompts::merge_prompt;
use bennovel_core::modules::wiki::merge_groups;
use rusqlite::Connection;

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

/// The whole wiki cut in blocks, as entry uids: what the merge queue stores.
pub fn wiki_blocks(conn: &Connection, novel_id: i64) -> rusqlite::Result<Vec<Vec<String>>> {
    let rec = records(conn, novel_id)?;
    let pairs = smart_merge::suggest(conn, novel_id)?;
    Ok(merge_groups::wiki_blocks(&rec, &pairs))
}
