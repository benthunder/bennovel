//! Books the user imported into their on-device library (`db.rs`). Importing reads
//! the file one section at a time and stores each one as a chapter, so the file is
//! never held in memory whole; reading then loads chapters from SQLite on demand
//! through the same windowed reader as a book file (`DbBook`).

pub mod background;
pub mod blocks;
pub mod cast;
pub mod commands;
pub mod db;
pub mod folder;
pub mod genre_terms;
pub mod global_wiki;
pub mod levels;
pub mod llm;
pub mod merge_queue;
pub mod names;
pub mod ocr;
pub mod queue;
pub mod retranslate;
pub mod rules;
pub mod segments;
pub mod smart_merge;
pub mod smart_merge_ai;
pub mod sync;
pub mod translate;
pub mod wiki;

use crate::book::image::{self, Image};
use crate::book::{BookError, BookFormat, BookSource, Section, SectionMeta};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;

/// A book in the library list.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryBook {
    pub novel_id: i64,
    pub title: String,
    /// None for books whose author is not known.
    pub author: Option<String>,
    pub description: String,
    pub lang: String,
    pub format: Option<String>,
    pub source_name: Option<String>,
    pub chapter_count: i64,
    pub created_at: String,
    /// A cover picture was found in the book (served as `bookimg:` `cover/{id}/{user}`).
    pub has_cover: bool,
    pub last_read: Option<LastRead>,
}

/// Where the reader stopped, from `reading_history`.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LastRead {
    /// 0-based section index (`chapter_number - 1`).
    pub index: usize,
    /// Scroll position inside the chapter, 0..1.
    pub progress: f64,
    pub last_read_at: String,
}

/// Guesses the book language from a sample of its text: Hangul → ko, Han/kana → zh,
/// Vietnamese letters → vi, anything else → en (the languages the schema allows).
pub fn detect_lang(sample: &str) -> &'static str {
    const VI: &str = "ăâđêôơưạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ";
    let (mut letters, mut hangul, mut han, mut vi) = (0usize, 0usize, 0usize, 0usize);
    for c in sample.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        match c as u32 {
            0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F => hangul += 1,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF => han += 1,
            _ => {
                if c.to_lowercase().any(|l| VI.contains(l)) {
                    vi += 1;
                }
            }
        }
    }
    if letters == 0 {
        "en"
    } else if hangul * 5 >= letters {
        "ko"
    } else if han * 5 >= letters {
        "zh"
    } else if vi * 50 >= letters {
        "vi"
    } else {
        "en"
    }
}

/// Words for `word_count`: whitespace-separated words, with each Han/kana/Hangul
/// character counted as one (those scripts don't put spaces between words).
pub(super) fn word_count(text: &str) -> i64 {
    let mut n = 0i64;
    for word in text.split_whitespace() {
        let cjk = word
            .chars()
            .filter(|&c| matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF))
            .count();
        n += if cjk > 0 { cjk as i64 } else { 1 };
    }
    n
}

fn slug(title: &str) -> String {
    let mut s = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
        if s.len() >= 60 {
            break;
        }
    }
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let s = s.trim_matches('-');
    if s.is_empty() {
        format!("book-{millis}")
    } else {
        format!("{s}-{millis}")
    }
}

/// Copies a book into the library. `on_progress(done, total)` is called after each
/// chapter. Returns the new novel id.
///
/// Reading a book (a PDF above all) is slow, and the translation queues write to the
/// same file meanwhile, so the write lock is never held while the book is read:
/// chapters are read a batch at a time, outside any transaction, and each batch is
/// written in a short one. The book stays out of the library (`list` needs its title
/// row, written last) until every chapter is in; a failed import deletes what it
/// wrote.
pub fn import(
    conn: &mut Connection,
    format: BookFormat,
    source: &mut dyn BookSource,
    file_name: &str,
    mut on_progress: impl FnMut(usize, usize),
) -> Result<i64, BookError> {
    let sections = source.sections();
    let total = sections.len();

    // The language is decided from the first chapters before anything is written.
    let mut sample = String::new();
    let mut first = Vec::new();
    for i in 0..total.min(3) {
        let s = source.load(i)?;
        for p in &s.paragraphs {
            if sample.len() < 20_000 {
                sample.push_str(p);
                sample.push('\n');
            }
        }
        first.push(s);
    }
    let lang = detect_lang(&sample);
    let title = source
        .title()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| file_stem(file_name));
    let format_name = serde_json::to_value(format)
        .ok()
        .and_then(|v| v.as_str().map(String::from));

    let author = source.author().unwrap_or_default();
    let cover = source.cover();
    let description = source.description().unwrap_or_default();

    let novel_id = {
        let tx = write_tx(conn)?;
        let author_id = author_id(&tx, &author)?;
        tx.execute(
            "insert into novels (slug, author_id, original_lang, chapter_count, source_format, source_name, book_key)
             values (?1, ?2, ?3, ?4, ?5, ?6, lower(hex(randomblob(16))))",
            params![slug(&title), author_id, lang, total as i64, format_name, file_name],
        )?;
        let novel_id = tx.last_insert_rowid();
        if let Some(img) = &cover {
            tx.execute(
                "insert into chapter_images (novel_id, key, mime, data) values (?1, ?2, ?3, ?4)",
                params![novel_id, COVER_KEY, img.mime, img.bytes],
            )?;
        }
        tx.commit()?;
        novel_id
    };

    let result = (|| -> Result<(), BookError> {
        let mut stored = std::collections::HashSet::new();
        let mut first = first.into_iter();
        let mut batch: Vec<ImportChapter> = Vec::new();
        let mut batch_bytes = 0usize;
        for (i, meta) in sections.iter().enumerate() {
            let section = match first.next() {
                Some(s) => s,
                None => source.load(i)?,
            };
            // Pictures are copied in as they are met, one at a time; a picture the
            // book can't produce is skipped (the reader hides a missing one).
            let mut pictures = Vec::new();
            for key in section.paragraphs.iter().filter_map(|p| image::key_of(p)) {
                if stored.insert(key.to_string()) {
                    if let Ok(img) = source.image(key) {
                        batch_bytes += img.bytes.len();
                        pictures.push((key.to_string(), img));
                    }
                }
            }
            let words: i64 = section
                .paragraphs
                .iter()
                .filter(|p| image::key_of(p).is_none())
                .map(|p| word_count(p))
                .sum();
            // Titles and numbers are stored as the book gives them (its table of
            // contents, or a folder's file names); nothing is guessed from the text.
            let title = meta.label.clone().or_else(|| source.section_title(i));
            batch_bytes += section.paragraphs.iter().map(|p| p.len()).sum::<usize>();
            batch.push(ImportChapter {
                index: i,
                number: meta.number,
                pages: meta.pages,
                title: title.unwrap_or_default(),
                words,
                paragraphs: section.paragraphs,
                pictures,
            });
            if batch.len() >= IMPORT_BATCH || batch_bytes >= IMPORT_BATCH_BYTES {
                write_chapters(conn, novel_id, lang, &mut batch)?;
                batch_bytes = 0;
            }
            // The last chapter is reported once the book is in the library.
            if i + 1 < total {
                on_progress(i + 1, total);
            }
        }
        write_chapters(conn, novel_id, lang, &mut batch)?;
        // Last: this row puts the book in the library.
        let tx = write_tx(conn)?;
        tx.execute(
            "insert into novel_translations (novel_id, lang, title, description) values (?1, ?2, ?3, ?4)",
            params![novel_id, lang, title, description],
        )?;
        tx.commit()?;
        if total > 0 {
            on_progress(total, total);
        }
        Ok(())
    })();
    if let Err(e) = result {
        if let Ok(tx) = write_tx(conn) {
            let _ = tx.execute("delete from novels where id = ?1", [novel_id]);
            let _ = tx.commit();
        }
        return Err(e);
    }
    Ok(novel_id)
}

/// Chapters read before each write of an import; see `import`.
const IMPORT_BATCH: usize = 20;
const IMPORT_BATCH_BYTES: usize = 8 * 1024 * 1024;

struct ImportChapter {
    index: usize,
    number: Option<f64>,
    pages: Option<[u32; 2]>,
    title: String,
    words: i64,
    paragraphs: Vec<String>,
    pictures: Vec<(String, Image)>,
}

/// A write transaction that takes the lock at once (`BEGIN IMMEDIATE`), waiting out
/// another writer, instead of failing with "database is locked" when it writes
/// after a read.
fn write_tx(conn: &mut Connection) -> rusqlite::Result<rusqlite::Transaction<'_>> {
    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
}

fn write_chapters(
    conn: &mut Connection,
    novel_id: i64,
    lang: &str,
    batch: &mut Vec<ImportChapter>,
) -> Result<(), BookError> {
    if batch.is_empty() {
        return Ok(());
    }
    let tx = write_tx(conn)?;
    {
        let mut chapter = tx.prepare(
            "insert into chapters (novel_id, number, display_number, page_from, page_to, published_at)
             values (?1, ?2, ?3, ?4, ?5, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
        )?;
        let mut text = tx.prepare(
            "insert into chapter_translations (chapter_id, lang, source, state, title, content, word_count)
             values (?1, ?2, 'original', 'published', ?3, ?4, ?5)",
        )?;
        let mut picture = tx.prepare(
            "insert or ignore into chapter_images (novel_id, key, mime, data) values (?1, ?2, ?3, ?4)",
        )?;
        for c in batch.iter() {
            for (key, img) in &c.pictures {
                picture.execute(params![novel_id, key, img.mime, img.bytes])?;
            }
            chapter.execute(params![
                novel_id,
                c.index as i64 + 1,
                c.number,
                c.pages.map(|p| p[0]),
                c.pages.map(|p| p[1])
            ])?;
            let chapter_id = tx.last_insert_rowid();
            text.execute(params![
                chapter_id, lang, c.title,
                // The text itself goes in `segments`, one row per block.
                "", c.words
            ])?;
            segments::write(&tx, chapter_id, lang, None, &c.paragraphs)?;
        }
    }
    tx.commit()?;
    batch.clear();
    Ok(())
}

fn file_stem(name: &str) -> String {
    // `name` can be a path or a content:// URI; keep the last segment, minus extension.
    // Android document ids encode the folders too ("primary%3ANovels%2FChuong%201.txt").
    let decoded = urlish_decode(name);
    let last = decoded
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&decoded)
        .to_string();
    match last.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => last,
    }
}

/// Decodes %XX escapes (Android document URIs encode the file name).
fn urlish_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const LIST_SQL: &str = "
    select n.id, t.title, n.original_lang, n.source_format, n.source_name, n.chapter_count,
           n.created_at, h.chapter_number, h.progress, h.last_read_at,
           nullif(a.slug, 'unknown'), a.name, t.description,
           exists (select 1 from chapter_images c where c.novel_id = n.id and c.key = ':cover')
    from novels n
    join novel_translations t on t.novel_id = n.id and t.lang = n.original_lang
    join authors a on a.id = n.author_id
    left join reading_history h on h.novel_id = n.id";

fn row_to_book(r: &rusqlite::Row) -> rusqlite::Result<LibraryBook> {
    let number: Option<i64> = r.get(7)?;
    Ok(LibraryBook {
        novel_id: r.get(0)?,
        title: r.get(1)?,
        author: match r.get::<_, Option<String>>(10)? {
            Some(_) => Some(r.get(11)?),
            None => None,
        },
        description: r.get(12)?,
        lang: r.get(2)?,
        format: r.get(3)?,
        source_name: r.get(4)?,
        chapter_count: r.get(5)?,
        created_at: r.get(6)?,
        has_cover: r.get(13)?,
        last_read: match number {
            Some(n) => Some(LastRead {
                index: (n - 1).max(0) as usize,
                progress: r.get(8)?,
                last_read_at: r.get(9)?,
            }),
            None => None,
        },
    })
}

/// Library books, most recently read (or imported) first.
pub fn list(conn: &Connection) -> rusqlite::Result<Vec<LibraryBook>> {
    let sql = format!("{LIST_SQL} order by coalesce(h.last_read_at, n.created_at) desc, n.id desc");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_book)?;
    rows.collect()
}

pub fn get(conn: &Connection, novel_id: i64) -> rusqlite::Result<Option<LibraryBook>> {
    let sql = format!("{LIST_SQL} where n.id = ?1");
    conn.query_row(&sql, [novel_id], row_to_book).optional()
}

/// Records where the reader is: section `index`, scrolled `progress` (0..1) into it.
pub fn save_progress(
    conn: &Connection,
    novel_id: i64,
    index: usize,
    progress: f64,
) -> rusqlite::Result<()> {
    conn.execute(
        "insert into reading_history (novel_id, chapter_id, chapter_number, lang, progress, last_read_at)
         select n.id, c.id, c.number, n.original_lang, ?3, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         from novels n join chapters c on c.novel_id = n.id and c.number = ?2
         where n.id = ?1
         on conflict (novel_id) do update set
           chapter_id = excluded.chapter_id, chapter_number = excluded.chapter_number,
           lang = excluded.lang, progress = excluded.progress, last_read_at = excluded.last_read_at",
        params![novel_id, index as i64 + 1, progress.clamp(0.0, 1.0)],
    )?;
    Ok(())
}

/// Key of a book's cover in `chapter_images` (not a path any book uses).
pub const COVER_KEY: &str = ":cover";

/// The cover picture of library book `novel_id`.
pub fn cover(conn: &Connection, novel_id: i64) -> Result<Image, BookError> {
    conn.query_row(
        "select data from chapter_images where novel_id = ?1 and key = ?2",
        params![novel_id, COVER_KEY],
        |r| Ok(Image::sniff(r.get::<_, Vec<u8>>(0)?)),
    )
    .optional()?
    .ok_or_else(|| BookError::NoImage(COVER_KEY.into()))
}

/// The id of author `name` (the shared "Unknown" row when empty), added if new.
fn author_id(conn: &Connection, name: &str) -> rusqlite::Result<i64> {
    let name = name.trim();
    if name.is_empty() {
        conn.execute(
            "insert or ignore into authors (slug, name) values ('unknown', 'Unknown')",
            [],
        )?;
        return conn.query_row("select id from authors where slug = 'unknown'", [], |r| {
            r.get(0)
        });
    }
    let found: Option<i64> = conn
        .query_row(
            "select id from authors where name = ?1 and slug <> 'unknown' order by id limit 1",
            [name],
            |r| r.get(0),
        )
        .optional()?;
    match found {
        Some(id) => Ok(id),
        None => {
            conn.execute(
                "insert into authors (slug, name) values (?1, ?2)",
                params![slug(name), name],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }
}

/// Changes a book's title, author and description (in its original language).
/// An empty author makes it "Unknown"; authors left with no books are dropped.
pub fn update_details(
    conn: &mut Connection,
    novel_id: i64,
    title: &str,
    author: &str,
    description: &str,
) -> rusqlite::Result<Option<LibraryBook>> {
    let title = title.trim();
    let author = author.trim();
    let tx = conn.transaction()?;
    let author_id = author_id(&tx, author)?;
    tx.execute(
        "update novels set author_id = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         where id = ?1",
        params![novel_id, author_id],
    )?;
    if !title.is_empty() {
        tx.execute(
            "update novel_translations set title = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             where novel_id = ?1 and lang = (select original_lang from novels where id = ?1)",
            params![novel_id, title],
        )?;
    }
    tx.execute(
        "update novel_translations set description = ?2
         where novel_id = ?1 and lang = (select original_lang from novels where id = ?1)",
        params![novel_id, description.trim()],
    )?;
    tx.execute(
        "delete from authors where id not in (select author_id from novels)",
        [],
    )?;
    tx.commit()?;
    get(conn, novel_id)
}

/// Removes a book with its chapters, pictures and history; drops authors left with
/// no books. The caller removes a kept original file. A tombstone keeps the next
/// sync from bringing the book back from another device.
pub fn delete(conn: &Connection, novel_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "insert into tombstones (kind, key, deleted_at)
         select 'book', book_key, ?2 from novels where id = ?1 and book_key is not null
         on conflict (kind, key) do update set deleted_at = excluded.deleted_at",
        params![novel_id, db::now_ms()],
    )?;
    conn.execute(
        "delete from rule_lists where scope = 'book' and key = (select book_key from novels where id = ?1)",
        [novel_id],
    )?;
    conn.execute("delete from novels where id = ?1", [novel_id])?;
    conn.execute(
        "delete from authors where id not in (select author_id from novels)",
        [],
    )?;
    Ok(())
}

/// A stored chapter: id, title, number shown, first and last page.
type DbChapter = (i64, String, Option<f64>, Option<[u32; 2]>);

/// A library book opened for reading. Only chapter titles are read up front; each
/// chapter's text is queried when the reader's window reaches it.
pub struct DbBook {
    conn: Connection,
    novel_id: i64,
    title: String,
    lang: String,
    chapters: Vec<DbChapter>,
    /// The kept original of a PDF/DjVu book, for drawing its pages.
    original: Option<Box<dyn BookSource>>,
}

/// Folder next to the library file holding kept originals (`{novel_id}.pdf`).
pub fn originals_dir(db_path: &Path) -> std::path::PathBuf {
    db_path.with_extension("files")
}

/// Extensions of the originals kept next to the library.
pub const ORIGINAL_EXTS: [&str; 2] = ["pdf", "djvu"];

/// The kept original of a book, if there is one.
pub fn original_file(db_path: &Path, novel_id: i64) -> Option<std::path::PathBuf> {
    original_in(&originals_dir(db_path), novel_id)
}

/// The kept original of a book in the originals folder `dir`, if there is one.
pub fn original_in(dir: &Path, novel_id: i64) -> Option<std::path::PathBuf> {
    ORIGINAL_EXTS
        .iter()
        .map(|ext| dir.join(format!("{novel_id}.{ext}")))
        .find(|p| p.is_file())
}

impl DbBook {
    /// `original` is the kept PDF/DjVu file opened as a book, when there is one.
    pub fn open(
        path: &Path,
        novel_id: i64,
        original: Option<Box<dyn BookSource>>,
    ) -> Result<(BookFormat, Self), BookError> {
        let conn = db::open(path)?;
        let (title, lang, format): (String, String, Option<String>) = conn
            .query_row(
                "select t.title, n.original_lang, n.source_format from novels n
                 join novel_translations t on t.novel_id = n.id and t.lang = n.original_lang
                 where n.id = ?1",
                [novel_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| BookError::Parse(format!("book {novel_id} is not in the library")))?;
        let format = format
            .and_then(|f| serde_json::from_value(serde_json::Value::String(f)).ok())
            .unwrap_or(BookFormat::Txt);
        let chapters = {
            let mut stmt = conn.prepare(
                "select c.id, coalesce(t.title, ''), c.display_number, c.page_from, c.page_to from chapters c
                 left join chapter_translations t on t.chapter_id = c.id and t.lang = ?2 and t.source = 'original'
                 where c.novel_id = ?1 order by c.number",
            )?;
            let rows = stmt.query_map(params![novel_id, lang], |r| {
                let pages = match (r.get(3)?, r.get(4)?) {
                    (Some(a), Some(b)) => Some([a, b]),
                    _ => None,
                };
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, pages))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut chapters = chapters;
        // Books imported before page ranges were stored take them from the original
        // once, so a backup carries them.
        // Those books were cut by page count, so an original now cut by its
        // bookmarks (named sections) does not match their chapters.
        if let Some(pages) = original
            .as_ref()
            .map(|o| o.sections())
            .filter(|s| s.len() == chapters.len() && s.iter().all(|s| s.label.is_none()))
        {
            if chapters.iter().any(|c| c.3.is_none()) {
                let mut set =
                    conn.prepare("update chapters set page_from = ?2, page_to = ?3 where id = ?1")?;
                for (c, s) in chapters.iter_mut().zip(&pages) {
                    if let (None, Some(p)) = (c.3, s.pages) {
                        set.execute(params![c.0, p[0], p[1]])?;
                        c.3 = Some(p);
                    }
                }
            }
        }
        Ok((
            format,
            Self {
                conn,
                novel_id,
                title,
                lang,
                chapters,
                original,
            },
        ))
    }
}

impl BookSource for DbBook {
    fn title(&self) -> Option<String> {
        Some(self.title.clone())
    }

    fn sections(&self) -> Vec<SectionMeta> {
        self.chapters
            .iter()
            .map(|(_, title, number, pages)| SectionMeta {
                label: (!title.is_empty()).then(|| title.clone()),
                pages: *pages,
                number: *number,
            })
            .collect()
    }

    fn image(&mut self, key: &str) -> Result<Image, BookError> {
        self.conn
            .query_row(
                "select mime, data from chapter_images where novel_id = ?1 and key = ?2",
                params![self.novel_id, key],
                |r| Ok(Image::sniff(r.get::<_, Vec<u8>>(1)?)),
            )
            .optional()?
            .ok_or_else(|| BookError::NoImage(key.to_string()))
    }

    fn page_images(&self) -> bool {
        self.original.as_ref().is_some_and(|o| o.page_images())
    }

    fn render_page(&mut self, page: u32, width: u32) -> Result<Image, BookError> {
        match &mut self.original {
            Some(o) => o.render_page(page, width),
            None => Err(BookError::NoImage(format!("page {page}"))),
        }
    }

    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        let (chapter_id, _, _, _) = self
            .chapters
            .get(index)
            .ok_or(BookError::NoSection(index))?;
        // Prefer the original text; otherwise any text in the book language.
        let row: Option<(String, Option<String>)> = self
            .conn
            .query_row(
                "select content, style from chapter_translations where chapter_id = ?1 and lang = ?2
                   and (source <> 'ai' or state = 'published')
                 order by source = 'original' desc, updated_at desc limit 1",
                params![chapter_id, self.lang],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (content, style) = row.unwrap_or_default();
        Ok(Section {
            index,
            paragraphs: segments::paragraphs_or(
                &self.conn,
                *chapter_id,
                &self.lang,
                style.as_deref(),
                &content,
            )?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(Vec<(Option<&'static str>, Vec<&'static str>)>);

    impl BookSource for Fake {
        fn title(&self) -> Option<String> {
            None
        }
        fn sections(&self) -> Vec<SectionMeta> {
            self.0
                .iter()
                .map(|(l, _)| SectionMeta {
                    label: l.map(String::from),
                    pages: None,
                    number: None,
                })
                .collect()
        }
        fn load(&mut self, index: usize) -> Result<Section, BookError> {
            Ok(Section {
                index,
                paragraphs: self.0[index].1.iter().map(|p| p.to_string()).collect(),
            })
        }
        fn image(&mut self, key: &str) -> Result<Image, BookError> {
            match key {
                "a.png" => Ok(Image::sniff(b"\x89PNG".to_vec())),
                _ => Err(BookError::NoImage(key.into())),
            }
        }
    }

    fn temp_db(name: &str) -> std::path::PathBuf {
        let dir = crate::book::test_dir();
        let path = dir.join(format!("{name}-{}.sqlite3", std::process::id()));
        for ext in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
        }
        path
    }

    /// A book whose reading writes to the library from another connection that won't
    /// wait (a translation thread saving a chapter meanwhile), and can fail.
    struct Busy {
        book: Fake,
        other: Connection,
        fail_at: Option<usize>,
    }

    impl BookSource for Busy {
        fn title(&self) -> Option<String> {
            Some("Sách bận".into())
        }
        fn author(&self) -> Option<String> {
            Some("Tác giả".into())
        }
        fn sections(&self) -> Vec<SectionMeta> {
            self.book.sections()
        }
        fn load(&mut self, index: usize) -> Result<Section, BookError> {
            if self.fail_at == Some(index) {
                return Err(BookError::Parse("hỏng".into()));
            }
            self.other.execute(
                "insert into authors (slug, name) values (?1, ?1)",
                [format!("khac-{index}")],
            )?;
            self.book.load(index)
        }
        fn image(&mut self, key: &str) -> Result<Image, BookError> {
            self.book.image(key)
        }
    }

    fn busy_book(path: &Path, sections: usize, fail_at: Option<usize>) -> Busy {
        let other = db::open(path).unwrap();
        other.busy_timeout(std::time::Duration::ZERO).unwrap();
        Busy {
            book: Fake(
                (0..sections)
                    .map(|_| (Some("Chương"), vec!["Một đoạn văn."]))
                    .collect(),
            ),
            other,
            fail_at,
        }
    }

    #[test]
    fn import_leaves_the_library_writable_while_it_reads() {
        let path = temp_db("import-busy");
        let mut conn = db::open(&path).unwrap();
        let mut book = busy_book(&path, IMPORT_BATCH * 2 + 5, None);
        let id = import(&mut conn, BookFormat::Pdf, &mut book, "a.pdf", |_, _| {}).unwrap();
        let chapters: i64 = conn
            .query_row(
                "select count(*) from chapters where novel_id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(chapters, (IMPORT_BATCH * 2 + 5) as i64);
        assert_eq!(list(&conn).unwrap()[0].title, "Sách bận");
    }

    #[test]
    fn a_failed_import_leaves_nothing() {
        let path = temp_db("import-fail");
        let mut conn = db::open(&path).unwrap();
        let mut book = busy_book(&path, IMPORT_BATCH + 5, Some(IMPORT_BATCH + 2));
        let mut seen = Vec::new();
        assert!(
            import(&mut conn, BookFormat::Pdf, &mut book, "a.pdf", |d, _| seen
                .push(d))
            .is_err()
        );
        assert!(list(&conn).unwrap().is_empty());
        let left: i64 = conn
            .query_row(
                "select (select count(*) from novels) + (select count(*) from chapters)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_writer_waits_for_another_ones_lock() {
        let path = temp_db("busy-wait");
        let conn = db::open(&path).unwrap();
        let holder = db::open(&path).unwrap();
        holder.execute_batch("begin immediate").unwrap();
        let t = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            holder.execute_batch("commit").unwrap();
        });
        // Reads first, then writes: a deferred transaction would fail at once here.
        let tx = conn.unchecked_transaction().unwrap();
        let _: i64 = tx
            .query_row("select count(*) from authors", [], |r| r.get(0))
            .unwrap();
        tx.execute("insert into authors (slug, name) values ('x', 'X')", [])
            .unwrap();
        tx.commit().unwrap();
        t.join().unwrap();
    }

    #[test]
    fn detects_languages() {
        assert_eq!(detect_lang("Ngày xưa có một cô bé tên là Tấm."), "vi");
        assert_eq!(detect_lang("Once upon a time there was a girl."), "en");
        assert_eq!(detect_lang("很久很久以前，有一个女孩。"), "zh");
        assert_eq!(detect_lang("옛날 옛적에 한 소녀가 살았습니다."), "ko");
        assert_eq!(detect_lang(""), "en");
    }

    #[test]
    fn imports_reads_and_resumes() {
        let path = temp_db("library");
        let mut conn = db::open(&path).unwrap();
        let mut book = Fake(vec![
            (None, vec!["Lời nói đầu của tác giả."]),
            (
                Some("Chương 1"),
                vec!["Chương 1", "Ngày xưa có một cô bé.", "Hết chương."],
            ),
            (Some("Chương 2"), vec![]),
        ]);
        let mut seen = Vec::new();
        let id = import(
            &mut conn,
            BookFormat::Epub,
            &mut book,
            "content://x/document/T%E1%BA%A5m%20C%C3%A1m.epub",
            |d, t| seen.push((d, t)),
        )
        .unwrap();
        assert_eq!(seen, vec![(1, 3), (2, 3), (3, 3)]);

        let listed = list(&conn).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title, "Tấm Cám");
        assert_eq!(listed[0].lang, "vi");
        assert_eq!(listed[0].format.as_deref(), Some("epub"));
        assert_eq!(listed[0].chapter_count, 3);
        assert_eq!(listed[0].last_read, None);

        let (format, mut db_book) = DbBook::open(&path, id, None).unwrap();
        assert_eq!(format, BookFormat::Epub);
        // Labels are kept as the book gives them; no number is read off them.
        let sections = db_book.sections();
        let labels: Vec<_> = sections.iter().map(|s| s.label.clone()).collect();
        let numbers: Vec<_> = sections.iter().map(|s| s.number).collect();
        assert_eq!(
            labels,
            vec![None, Some("Chương 1".into()), Some("Chương 2".into())]
        );
        assert_eq!(numbers, vec![None, None, None]);
        assert_eq!(
            db_book.load(1).unwrap().paragraphs,
            vec!["Chương 1", "Ngày xưa có một cô bé.", "Hết chương."]
        );
        assert!(db_book.load(2).unwrap().paragraphs.is_empty());
        assert!(matches!(db_book.load(3), Err(BookError::NoSection(3))));

        save_progress(&conn, id, 1, 0.4).unwrap();
        save_progress(&conn, id, 2, 1.5).unwrap();
        let last = get(&conn, id).unwrap().unwrap().last_read.unwrap();
        assert_eq!((last.index, last.progress), (2, 1.0));

        assert_eq!(listed[0].author, None);
        let edited = update_details(&mut conn, id, " Tấm và Cám ", "Khuyết danh", "Truyện cổ.")
            .unwrap()
            .unwrap();
        assert_eq!(edited.title, "Tấm và Cám");
        assert_eq!(edited.author.as_deref(), Some("Khuyết danh"));
        assert_eq!(edited.description, "Truyện cổ.");
        let edited = update_details(&mut conn, id, "", "", "").unwrap().unwrap();
        assert_eq!((edited.title.as_str(), edited.author), ("Tấm và Cám", None));
        let authors: i64 = conn
            .query_row("select count(*) from authors", [], |r| r.get(0))
            .unwrap();
        assert_eq!(authors, 1); // "Khuyết danh" went with its last book

        delete(&conn, id).unwrap();
        assert!(list(&conn).unwrap().is_empty());
        let left: i64 = conn
            .query_row("select (select count(*) from chapters) + (select count(*) from authors) + (select count(*) from reading_history)", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn imports_a_txt_file() {
        let dir = crate::book::test_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("truyen-{}.txt", std::process::id()));
        let para = "Ngày xưa có một cô bé tên là Tấm, sống cùng dì ghẻ và Cám.\n";
        std::fs::write(&file, para.repeat(3000)).unwrap(); // ~190 KB: several sections
        let ctx = crate::book::OpenCtx {
            name: file.display().to_string(),
            path: Some(file.clone()),
            cache_dir: dir.clone(),
            pdfium_dirs: vec![],
        };
        let (format, mut source) =
            crate::book::open_source(std::fs::File::open(&file).unwrap(), &ctx).unwrap();
        let sections = source.sections().len();
        assert!(sections > 1);

        let path = temp_db("txt");
        let mut conn = db::open(&path).unwrap();
        let id = import(&mut conn, format, source.as_mut(), &ctx.name, |_, _| {}).unwrap();
        let book = get(&conn, id).unwrap().unwrap();
        assert_eq!(
            (book.lang.as_str(), book.chapter_count),
            ("vi", sections as i64)
        );
        assert!(book.title.starts_with("truyen-"));

        let (_, mut db_book) = DbBook::open(&path, id, None).unwrap();
        assert_eq!(
            db_book.load(0).unwrap().paragraphs,
            source.load(0).unwrap().paragraphs
        );
        std::fs::remove_file(file).unwrap();
    }

    struct WithDetails(Fake);

    impl BookSource for WithDetails {
        fn title(&self) -> Option<String> {
            Some("Sách có tác giả".into())
        }
        fn author(&self) -> Option<String> {
            Some("Nguyễn Du".into())
        }
        fn description(&self) -> Option<String> {
            Some("Truyện thơ.".into())
        }
        fn cover(&mut self) -> Option<Image> {
            Some(Image::sniff(b"\x89PNG bia".to_vec()))
        }
        fn sections(&self) -> Vec<SectionMeta> {
            self.0.sections()
        }
        fn load(&mut self, index: usize) -> Result<Section, BookError> {
            self.0.load(index)
        }
    }

    #[test]
    fn imports_author_and_description() {
        let path = temp_db("details");
        let mut conn = db::open(&path).unwrap();
        let mut book = WithDetails(Fake(vec![(None, vec!["Trăm năm trong cõi người ta"])]));
        let a = import(&mut conn, BookFormat::Epub, &mut book, "a.epub", |_, _| {}).unwrap();
        let b = import(&mut conn, BookFormat::Epub, &mut book, "b.epub", |_, _| {}).unwrap();
        let got = get(&conn, a).unwrap().unwrap();
        assert_eq!(got.author.as_deref(), Some("Nguyễn Du"));
        assert_eq!(got.description, "Truyện thơ.");
        assert!(got.has_cover);
        assert_eq!(cover(&conn, a).unwrap().bytes, b"\x89PNG bia");
        // The cover is not a picture of the text.
        let (_, mut db_book) = DbBook::open(&path, a, None).unwrap();
        assert_eq!(
            db_book.load(0).unwrap().paragraphs,
            ["Trăm năm trong cõi người ta"]
        );
        // The second book shares the author row.
        let authors: i64 = conn
            .query_row(
                "select count(distinct author_id) from novels where id in (?1, ?2)",
                [a, b],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(authors, 1);
    }

    #[test]
    fn imports_pictures_into_the_database() {
        let path = temp_db("pictures");
        let mut conn = db::open(&path).unwrap();
        let mut book = Fake(vec![
            (None, vec!["Mở đầu", "\u{FFFC}a.png", "\u{FFFC}missing.png"]),
            (None, vec!["\u{FFFC}a.png", "Hết"]),
        ]);
        let id = import(&mut conn, BookFormat::Epub, &mut book, "a.epub", |_, _| {}).unwrap();
        let (_, mut db_book) = DbBook::open(&path, id, None).unwrap();
        assert_eq!(db_book.load(0).unwrap().paragraphs[1], "\u{FFFC}a.png");
        assert_eq!(db_book.image("a.png").unwrap().mime, "image/png");
        assert!(db_book.image("missing.png").is_err());
        assert!(!db_book.page_images());
        delete(&conn, id).unwrap();
        let left: i64 = conn
            .query_row("select count(*) from chapter_images", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn migrations_run_once() {
        let path = temp_db("migrate");
        drop(db::open(&path).unwrap());
        let conn = db::open(&path).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, db::schema_version());
        let langs: i64 = conn
            .query_row("select count(*) from languages", [], |r| r.get(0))
            .unwrap();
        assert_eq!(langs, 4);
    }
}
