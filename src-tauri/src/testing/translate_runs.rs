use crate::modules::translate::{chapter_service, passage_service, translation_service};
use crate::modules::wiki::learn_service;
use bennovel_core::ai_kit::{AiError, Chat};
use bennovel_core::modules::translate::{
    ChapterHooks, ChapterRequest, Passage, PassageRequest, Translated,
};
use bennovel_core::modules::wiki::WikiLearnService;
use bennovel_core::shared::AppError;
use bennovel_infra::modules::translate::SeaOrmTranslationRepo;
use bennovel_infra::modules::wiki::{SeaOrmChapterFactsRepo, SeaOrmWikiRepo};
use rusqlite::Connection;
use std::path::Path;
use std::sync::Arc;

/// The library file a connection is on.
fn file_of(conn: &Connection) -> &Path {
    Path::new(conn.path().unwrap_or_default())
}

/// A request for chapter `chapter_id` of the test book in `lang`, style "natural".
pub fn req(chapter_id: i64, lang: &str) -> ChapterRequest {
    ChapterRequest {
        novel_id: 1,
        chapter_id,
        lang: lang.into(),
        style: "natural".into(),
        glossary: true,
    }
}

/// A passage of chapter 10 of the test book into Vietnamese.
pub fn passage_req(shown: Vec<usize>, from_ai: bool) -> PassageRequest {
    PassageRequest {
        novel_id: 1,
        chapter_id: 10,
        lang: "vi".into(),
        style: "natural".into(),
        glossary: true,
        shown,
        from_ai,
    }
}

/// Translates a chapter through the app's adapters and saves it.
pub fn run(
    conn: &Connection,
    llm: Arc<dyn Chat>,
    req: ChapterRequest,
) -> Result<Translated, AiError> {
    run_with(conn, llm, req, ChapterHooks::default())
}

/// `run`, reporting and learning the wiki as `hooks` say.
pub fn run_with(
    conn: &Connection,
    llm: Arc<dyn Chat>,
    req: ChapterRequest,
    hooks: ChapterHooks,
) -> Result<Translated, AiError> {
    let path = file_of(conn);
    Ok(crate::shared::block_on_library(path, |db| async move {
        chapter_service(db, path).run(llm, req, hooks).await
    })?)
}

/// The published AI text of a chapter in `lang` and `style`.
pub fn published(
    conn: &Connection,
    chapter_id: i64,
    lang: &str,
    style: &str,
) -> Result<Option<Translated>, AiError> {
    Ok(crate::shared::block_on_library(
        file_of(conn),
        |db| async move { translation_service(db).get(chapter_id, lang, style).await },
    )?)
}

/// What the core translation repo reads from the library file `conn` is on.
pub fn read_texts<T: Send, Fut: std::future::Future<Output = Result<T, AppError>>>(
    conn: &Connection,
    read: impl FnOnce(SeaOrmTranslationRepo) -> Fut + Send,
) -> T {
    crate::shared::block_on_library(file_of(conn), |db| read(SeaOrmTranslationRepo::new(db)))
        .expect("read texts")
}

/// Runs wiki learning use cases on the library file `conn` is on.
pub fn learn<T: Send, Fut: std::future::Future<Output = Result<T, AppError>>>(
    conn: &Connection,
    work: impl FnOnce(WikiLearnService<SeaOrmWikiRepo, SeaOrmChapterFactsRepo>) -> Fut + Send,
) -> T {
    crate::shared::block_on_library(file_of(conn), |db| work(learn_service(db))).expect("learn")
}

/// Translates a selected passage through the app's adapters.
pub fn passage(
    conn: &Connection,
    llm: Arc<dyn Chat>,
    req: &PassageRequest,
) -> Result<Passage, AiError> {
    let (path, req) = (file_of(conn), req.clone());
    Ok(crate::shared::block_on_library(path, |db| async move {
        passage_service(db, path).run(llm, req).await
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::book;
    use bennovel_core::testing::FakeTranslator;

    #[test]
    fn a_chapter_run_is_published() {
        let (conn, _) = book("runs");
        assert!(published(&conn, 10, "vi", "natural").unwrap().is_none());
        run(&conn, Arc::new(FakeTranslator::new("en")), req(10, "vi")).unwrap();
        assert!(published(&conn, 10, "vi", "natural").unwrap().is_some());
    }
}
