//! The user's own wiki for every book (`global_wiki`): names and terms written one way
//! whatever the book, as source → dest pairs with both languages, a type and extra
//! information. Unlike the shared terms that come with the app (genre_terms.rs), the
//! user adds, edits and removes these; one wins over a shared term with the same
//! source.
//!
//! Before a chapter or a passage is translated (the recall node, translate.rs), the
//! text is searched for these sources: exactly (names.rs), then through the vector
//! table (letter trigrams of the source, `genre_terms::embed`, read by sqlite-vec) for
//! a source written another way ("Vo Dang" for "Võ Đang"). Each part of the text then
//! gets only the rows it names (`Hits::prompt`).
//!
//! A row is one source in one source language for one target language: saving the same
//! source and lang_source again for that lang_dest edits that row, whatever its dest.

#[cfg(test)]
use rusqlite::OptionalExtension;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

/// What the vectors are made with (`genre_terms::embed`); rows made another way are
/// made again.
const VEC_MODEL: &str = "trigram-256-source";
/// A phrase counts as another spelling of a source closer than this (cosine distance).
const NEAR: f64 = 0.12;
/// Phrases of a text looked up in the vector table at most.
const FIND_MAX: usize = 64;
/// Rows a part's prompt takes at most.
const PROMPT_MAX: usize = 60;

#[cfg(test)]
const TYPES: &[&str] = &[
    "character",
    "place",
    "faction",
    "item",
    "level",
    "skill",
    "term",
    "other",
];

#[cfg(test)]
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GlobalEntry {
    pub uid: String,
    pub source: String,
    pub dest: String,
    pub lang_source: String,
    pub lang_dest: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub extra_info: String,
    pub updated_at: i64,
}

#[cfg(test)]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalInput {
    pub uid: Option<String>,
    pub source: String,
    pub dest: String,
    pub lang_source: String,
    pub lang_dest: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub extra_info: String,
}

#[cfg(test)]
const COLS: &str = "uid, source, dest, lang_source, lang_dest, type, extra_info, updated_at";

#[cfg(test)]
fn row(r: &rusqlite::Row) -> rusqlite::Result<GlobalEntry> {
    Ok(GlobalEntry {
        uid: r.get(0)?,
        source: r.get(1)?,
        dest: r.get(2)?,
        lang_source: r.get(3)?,
        lang_dest: r.get(4)?,
        kind: r.get(5)?,
        extra_info: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

#[cfg(test)]
/// Every live row, by source.
pub fn list(conn: &Connection) -> rusqlite::Result<Vec<GlobalEntry>> {
    let mut stmt = conn.prepare(&format!(
        "select {COLS} from global_wiki where deleted = 0 order by source collate nocase, lang_dest"
    ))?;
    let out = stmt.query_map([], row)?.collect();
    out
}

#[cfg(test)]
fn by_uid(conn: &Connection, uid: &str) -> rusqlite::Result<Option<GlobalEntry>> {
    conn.query_row(
        &format!("select {COLS} from global_wiki where uid = ?1"),
        [uid],
        row,
    )
    .optional()
}

#[cfg(test)]
fn kind_of(kind: &str) -> &'static str {
    let k = kind.trim().to_ascii_lowercase();
    TYPES.iter().find(|x| **x == k).copied().unwrap_or("term")
}

#[cfg(test)]
/// Adds or edits a row. The same source and lang_source for the same lang_dest is one
/// row: saving it again (or bringing back a removed one) edits it.
pub fn save(conn: &Connection, input: GlobalInput) -> Result<GlobalEntry, String> {
    let source = input.source.trim().to_string();
    let dest = input.dest.trim().to_string();
    let lang_source = input.lang_source.trim().to_lowercase();
    let lang_dest = input.lang_dest.trim().to_lowercase();
    if source.is_empty() || dest.is_empty() {
        return Err("global-wiki-empty".into());
    }
    if lang_source.is_empty() || lang_dest.is_empty() {
        return Err("global-wiki-lang".into());
    }
    let kind = kind_of(&input.kind);
    let extra = input.extra_info.trim().to_string();
    let now = super::db::now_ms();
    let e = |e: rusqlite::Error| e.to_string();
    let same: Option<String> = conn
        .query_row(
            "select uid from global_wiki where source = ?1 and lang_source = ?2 and lang_dest = ?3",
            params![source, lang_source, lang_dest],
            |r| r.get(0),
        )
        .optional()
        .map_err(e)?;
    let uid = match (input.uid.filter(|u| !u.is_empty()), same) {
        (Some(uid), Some(other)) if uid != other => return Err("global-wiki-taken".into()),
        (Some(uid), _) | (None, Some(uid)) => {
            let n = conn
                .execute(
                    "update global_wiki set source = ?2, dest = ?3, lang_source = ?4, lang_dest = ?5,
                       type = ?6, extra_info = ?7, deleted = 0, updated_at = ?8,
                       embedding = null, model = null
                     where uid = ?1",
                    params![uid, source, dest, lang_source, lang_dest, kind, extra, now],
                )
                .map_err(e)?;
            if n == 0 {
                return Err("global-wiki-missing".into());
            }
            uid
        }
        (None, None) => {
            let uid: String = conn
                .query_row("select lower(hex(randomblob(16)))", [], |r| r.get(0))
                .map_err(e)?;
            conn.execute(
                "insert into global_wiki (uid, source, dest, lang_source, lang_dest, type,
                   extra_info, updated_at) values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![uid, source, dest, lang_source, lang_dest, kind, extra, now],
            )
            .map_err(e)?;
            uid
        }
    };
    index(conn).map_err(e)?;
    by_uid(conn, &uid)
        .map_err(e)?
        .ok_or_else(|| "global-wiki-missing".into())
}

#[cfg(test)]
/// Removes a row; the removal is synced.
pub fn remove(conn: &Connection, uid: &str) -> rusqlite::Result<()> {
    conn.execute(
        "update global_wiki set deleted = 1, updated_at = ?2 where uid = ?1",
        params![uid, super::db::now_ms()],
    )?;
    Ok(())
}

fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// Gives the rows without a vector one, made from the source on the device.
pub fn index(conn: &Connection) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare(
        "select id, source from global_wiki
         where deleted = 0 and (embedding is null or model is not ?1)",
    )?;
    let todo: Vec<(i64, String)> = stmt
        .query_map([VEC_MODEL], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, source) in &todo {
        conn.execute(
            "update global_wiki set embedding = ?2, model = ?3 where id = ?1",
            params![id, to_blob(&super::genre_terms::embed(source)), VEC_MODEL],
        )?;
    }
    Ok(todo.len())
}

/// The rows a text names, ready for each part's prompt.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Hits {
    vi: bool,
    /// (what finds the row in a part: its source and the text's other spellings, line).
    items: Vec<(Vec<String>, String)>,
}

impl Hits {
    /// The (source, dest) pairs found, for leaving the shared terms that say otherwise
    /// out (`genre_terms::Terms::without`).
    pub fn pairs(&self) -> Vec<(String, String)> {
        self.items
            .iter()
            .filter_map(|(terms, line)| {
                let dest = line.split(" → ").nth(1)?.split(" (").next()?;
                Some((terms.first()?.clone(), dest.trim().to_string()))
            })
            .collect()
    }

    /// The global wiki part of the prompt for one part: only the rows it names.
    pub fn prompt(&self, part: &str) -> String {
        if self.items.is_empty() {
            return String::new();
        }
        let finder = bennovel_core::shared::Finder::new(
            &self
                .items
                .iter()
                .map(|(t, _)| t.clone())
                .collect::<Vec<_>>(),
        );
        let lines: Vec<&str> = finder
            .hits(part)
            .into_iter()
            .zip(&self.items)
            .filter(|(h, _)| *h > 0)
            .map(|(_, (_, l))| l.as_str())
            .take(PROMPT_MAX)
            .collect();
        if lines.is_empty() {
            return String::new();
        }
        let mut s = String::from(if self.vi {
            "\nWIKI CHUNG của người dùng (tên gốc → cách viết trong bản dịch, loại: ghi chú). Chỗ nào văn bản viết đúng tên gốc đó thì viết đúng như vậy; dòng này thắng mọi danh sách khác:\n"
        } else {
            "\nThe user's global wiki (source → as this translation writes it, type: note). Where the text writes one of these sources, write it this way; these lines win over any other list:\n"
        });
        for l in lines {
            s.push_str(l);
        }
        s
    }
}

/// The rows of the global wiki `text` names, into `lang_dest`, for a text whose source
/// language is `lang_source` (a row of another source language is another word; a
/// book whose language is not known matches any): by exact source first, then by the
/// vector search for a capitalised phrase spelled another way.
pub fn hits(
    conn: &Connection,
    text: &str,
    lang_source: &str,
    lang_dest: &str,
) -> rusqlite::Result<Hits> {
    index(conn)?;
    let any_src = lang_source.is_empty() || lang_source == "auto";
    let mut stmt = conn.prepare(
        "select source, dest, type, extra_info, embedding from global_wiki
         where deleted = 0 and lang_dest = ?1 and (?2 or lang_source = ?3) and model = ?4",
    )?;
    let rows: Vec<(String, String, String, String, Vec<u8>)> = stmt
        .query_map(params![lang_dest, any_src, lang_source, VEC_MODEL], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let vi = lang_dest == "vi";
    if rows.is_empty() {
        return Ok(Hits {
            vi,
            items: Vec::new(),
        });
    }
    let finder = bennovel_core::shared::Finder::new(
        &rows.iter().map(|r| vec![r.0.as_str()]).collect::<Vec<_>>(),
    );
    let exact: Vec<usize> = finder
        .hits(text)
        .into_iter()
        .enumerate()
        .filter(|(_, h)| *h > 0)
        .map(|(i, _)| i)
        .collect();
    let mut spelled: Vec<Vec<String>> = vec![Vec::new(); rows.len()];
    let vectors: Vec<Vec<f32>> = rows
        .iter()
        .map(|r| {
            r.4.chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect()
        })
        .collect();
    let words = |s: &str| {
        s.split(|c: char| c.is_whitespace() || c == '-')
            .filter(|w| !w.is_empty())
            .count()
    };
    for p in super::wiki::name_phrases(text)
        .into_iter()
        .filter(|p| p.chars().count() >= 3)
        .take(FIND_MAX)
    {
        if rows.iter().any(|r| r.0 == p || r.0.contains(p.as_str())) {
            continue;
        }
        let v = super::genre_terms::embed(&p);
        let best = vectors
            .iter()
            .enumerate()
            .filter(|(i, rv)| rv.len() == v.len() && words(&rows[*i].0) == words(&p))
            .map(|(i, rv)| {
                let dot: f32 = rv.iter().zip(&v).map(|(a, b)| a * b).sum();
                (i, 1.0 - dot as f64)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, d)) = best {
            if d < NEAR && !spelled[i].contains(&p) {
                spelled[i].push(p);
            }
        }
    }
    let mut items = Vec::new();
    for (i, (source, dest, kind, extra, _)) in rows.iter().enumerate() {
        if !exact.contains(&i) && spelled[i].is_empty() {
            continue;
        }
        let shown = if spelled[i].is_empty() {
            source.clone()
        } else {
            format!("{source} / {}", spelled[i].join(" / "))
        };
        let mut line = format!("- {shown} → {dest} ({kind})");
        if !extra.is_empty() {
            line.push_str(&format!(": {extra}"));
        }
        line.push('\n');
        let terms: Vec<String> = std::iter::once(source.clone())
            .chain(spelled[i].iter().cloned())
            .collect();
        items.push((terms, line));
    }
    Ok(Hits { vi, items })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::translate::tests::book;

    fn input(source: &str, dest: &str, ls: &str, ld: &str) -> GlobalInput {
        GlobalInput {
            uid: None,
            source: source.into(),
            dest: dest.into(),
            lang_source: ls.into(),
            lang_dest: ld.into(),
            kind: "faction".into(),
            extra_info: "Một môn phái lớn.".into(),
        }
    }

    #[test]
    fn rows_are_one_per_source_and_languages_and_found_in_a_text() {
        let (conn, _) = book("global-wiki");
        let a = save(&conn, input("Wudang Sect", "Võ Đang phái", "en", "vi")).unwrap();
        // The same source and languages again edits that row, whatever its dest.
        let b = save(&conn, input("Wudang Sect", "Phái Võ Đang", "en", "vi")).unwrap();
        assert_eq!(a.uid, b.uid);
        assert_eq!(list(&conn).unwrap().len(), 1);
        // Another target language is another row.
        save(&conn, input("Wudang Sect", "Wudang Sect", "en", "en")).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 2);
        assert!(save(&conn, input(" ", "x", "en", "vi")).is_err());

        let h = hits(&conn, "He left for the Wudang Sect at dawn.", "en", "vi").unwrap();
        let p = h.prompt("He left for the Wudang Sect at dawn.");
        assert!(
            p.contains("- Wudang Sect → Phái Võ Đang (faction): Một môn phái lớn.\n"),
            "{p}"
        );
        assert_eq!(h.prompt("Nothing here."), "");
        assert_eq!(
            h.pairs(),
            vec![("Wudang Sect".into(), "Phái Võ Đang".into())]
        );
        // Another spelling of the source, found through the vector search.
        let h = hits(&conn, "He left for the WUDANG Sect.", "en", "vi").unwrap();
        let p = h.prompt("the WUDANG Sect");
        assert!(
            p.contains("Wudang Sect / WUDANG Sect → Phái Võ Đang"),
            "{p}"
        );
        // Another source language is another word.
        let h = hits(&conn, "He left for the Wudang Sect.", "ko", "vi").unwrap();
        assert_eq!(h.prompt("the Wudang Sect"), "");
        // Removed, it is found no more.
        remove(&conn, &b.uid).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 1);
        let h = hits(&conn, "the Wudang Sect", "en", "vi").unwrap();
        assert_eq!(h.prompt("the Wudang Sect"), "");
    }
}
