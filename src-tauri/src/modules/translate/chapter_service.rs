use super::legacy_book_memory::LegacyBookMemory;
use bennovel_core::modules::translate::ChapterService;
use bennovel_infra::modules::translate::{
    SeaOrmPartCacheRepo, SeaOrmTranslateSettingsRepo, SeaOrmTranslationRepo,
};
use bennovel_infra::DatabaseConnection;
use std::path::Path;

/// The chapter translation on the library file at `path` (`db` opened on it).
pub(crate) type AppChapterService = ChapterService<
    SeaOrmTranslationRepo,
    SeaOrmPartCacheRepo,
    SeaOrmTranslateSettingsRepo,
    LegacyBookMemory,
>;

pub fn chapter_service(db: DatabaseConnection, path: &Path) -> AppChapterService {
    ChapterService::new(
        SeaOrmTranslationRepo::new(db.clone()),
        SeaOrmPartCacheRepo::new(db.clone()),
        SeaOrmTranslateSettingsRepo::new(db),
        LegacyBookMemory::new(path),
    )
}

#[cfg(test)]
mod tests {
    use crate::testing::{book, passage, passage_req, published, read_texts, req, run, run_with};
    use bennovel_core::ai_kit::{AiError, Chat};
    use bennovel_core::modules::translate::flows::prompts::translate_prompt;
    use bennovel_core::modules::translate::langs::{already_in, AUTO};
    use bennovel_core::modules::translate::reply_text::WIKI_MARK;
    use bennovel_core::modules::translate::{ChapterHooks, Mode, TranslationRepo, Version};
    use bennovel_core::shared::AppError;
    use bennovel_core::testing::{FakeTranslator, FnChat};
    use rusqlite::Connection;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    /// Translates like `inner` and adds the facts after the mark when the prompt asks
    /// for them.
    fn with_facts(inner: Arc<FakeTranslator>) -> Arc<FnChat> {
        Arc::new(FnChat::new(move |system, user| {
            let reply = inner.chat(system, user)?;
            Ok(match system.contains(WIKI_MARK) {
                true => format!("{reply}\n{WIKI_MARK}\n{{\"entries\": [{{\"name\": \"Lina\", \"kind\": \"character\", \"translated\": \"Lina\"}}], \"relations\": []}}"),
                false => reply,
            })
        }))
    }

    /// Translates like `FakeTranslator`, but the part with "p4" fails once the others
    /// are back.
    fn flaky() -> Arc<FnChat> {
        let inner = FakeTranslator::new("en");
        Arc::new(FnChat::new(move |system, user| {
            if user.contains("p4 ") {
                std::thread::sleep(std::time::Duration::from_millis(150));
                return Err(AiError::Http(400, "bad part".into()));
            }
            inner.chat(system, user)
        }))
    }

    /// A chapter of three parts (two long paragraphs each).
    fn long_chapter(conn: &Connection) -> i64 {
        let content: Vec<String> = (0..6)
            .map(|i| format!("p{i} {}", "x".repeat(1200)))
            .collect();
        conn.execute(
            "insert into chapters (id, novel_id, number) values (12, 1, 3)",
            [],
        )
        .unwrap();
        conn.execute(
            "insert into chapter_translations (chapter_id, lang, source, state, title, content)
             values (12, 'en', 'original', 'published', 'Chapter 3', ?1)",
            [content.join("\n\n")],
        )
        .unwrap();
        12
    }

    fn kept_parts(conn: &Connection) -> i64 {
        conn.query_row("select count(*) from ai_parts", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn translates_when_the_language_differs() {
        let (conn, _) = book("tr");
        let llm = Arc::new(FakeTranslator::new("en"));
        let out = run(&conn, llm.clone(), req(10, "vi")).unwrap();
        assert_eq!(out.mode, Mode::Translate);
        assert_eq!(
            out.paragraphs,
            vec!["[tr] Once upon a time.", "\u{FFFC}pic1", "[tr] The end."]
        );
        assert_eq!(out.title, "[tr] Chapter 1");
        // Two chunks around the picture + title: the language is not asked apart.
        assert_eq!(llm.count(), 3);
        let saved = published(&conn, 10, "vi", "natural").unwrap().unwrap();
        assert_eq!(saved.paragraphs, out.paragraphs);
        assert_eq!(saved.model.as_deref(), Some("fake-1"));
        run(&conn, llm.clone(), req(11, "vi")).unwrap();
        assert_eq!(llm.count(), 5);
        // Each chapter carries its own mark.
        assert_eq!(
            read_texts(&conn, |r| async move { r.marks(1).await })
                .iter()
                .map(|m| (m.index, m.lang.as_str()))
                .collect::<Vec<_>>(),
            vec![(0, "vi"), (1, "vi")]
        );
        assert_eq!(
            read_texts(&conn, |r| async move { r.versions(1).await }),
            vec![Version {
                lang: "vi".into(),
                style: "natural".into(),
                chapters: 2
            }]
        );
    }

    #[test]
    fn rewrites_the_original_when_the_language_matches() {
        let (conn, _) = book("re");
        let llm = Arc::new(FakeTranslator::new("en"));
        // The model finds the text is already in English and rewrites it, in the
        // same request that would translate it.
        let out = run(&conn, llm.clone(), req(11, "en")).unwrap();
        assert_eq!(out.paragraphs, vec!["[re] Second chapter."]);
        // Again: the input is still the original, not the rewrite.
        let again = run(&conn, llm.clone(), req(11, "en")).unwrap();
        assert_eq!(again.paragraphs, vec!["[re] Second chapter."]);
        // The reader's original text is untouched.
        let original: String = conn
            .query_row("select content from chapter_translations where chapter_id = 11 and source = 'original'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(original, "Second chapter.");
        // The rewrite is its own segments, with the language and style.
        assert_eq!(
            published(&conn, 11, "en", "natural")
                .unwrap()
                .unwrap()
                .paragraphs,
            vec!["[re] Second chapter."]
        );
    }

    #[test]
    fn an_llm_error_comes_out_of_the_graph_as_it_was() {
        let (conn, _) = book("err");
        match run(
            &conn,
            Arc::new(FnChat::new(|_, _| Err(AiError::Auth("bad key".into())))),
            req(10, "vi"),
        ) {
            Err(AiError::Auth(m)) => assert_eq!(m, "bad key"),
            other => panic!("{other:?}"),
        }
        assert!(published(&conn, 10, "vi", "natural").unwrap().is_none());
    }

    #[test]
    fn translates_chapter_after_chapter_from_the_app_runtime() {
        // As the app does it: each request on a blocking thread of the async runtime.
        let (conn, _) = book("rt");
        let db = conn.path().unwrap().to_string();
        let llm = Arc::new(FakeTranslator::new("en"));
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        for chapter in [10, 11, 10] {
            let (db, llm) = (db.clone(), llm.clone());
            let out = rt
                .block_on(async move {
                    tokio::task::spawn_blocking(move || {
                        let conn = crate::testing::library_conn(std::path::Path::new(&db));
                        run(&conn, llm, req(chapter, "vi"))
                    })
                    .await
                })
                .unwrap()
                .unwrap();
            assert!(out.paragraphs[0].starts_with("[tr] "));
        }
        assert_eq!(
            read_texts(&conn, |r| async move { r.marks(1).await }).len(),
            2
        );
    }

    #[test]
    fn the_wiki_goes_in_the_prompt_and_learns_from_the_chapter() {
        let (conn, _) = book("wiki");
        crate::testing::learn(&conn, |s| async move { s.set_auto(1, true).await });
        conn.execute(
            "insert into wiki_entries (uid, novel_id, kind, name, names, updated_at)
             values ('u1', 1, 'term', 'Second', '{\"vi\":\"Thứ Hai\"}', 1)",
            [],
        )
        .unwrap();
        let llm = Arc::new(FakeTranslator::new("en"));
        run(&conn, llm.clone(), req(11, "vi")).unwrap();
        let calls = llm.calls.lock().unwrap();
        let translate = calls.iter().find(|(s, _)| s.contains("dịch giả")).unwrap();
        assert!(translate.0.contains("- Second → Thứ Hai (thuật ngữ)"));
        // Fake has no tools, so the wiki was asked for as JSON after the translation.
        assert!(calls.last().unwrap().0.contains("JSON"));
        drop(calls);
        let done: i64 = conn
            .query_row(
                "select count(*) from wiki_chapters where chapter_id = 11",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(done, 1);
    }

    #[test]
    fn the_wiki_queue_learns_what_the_translation_queue_left() {
        let (conn, novel) = book("later");
        crate::testing::learn(&conn, |s| async move { s.set_auto(novel, true).await });
        let inner = Arc::new(FakeTranslator::new("en"));
        let llm = with_facts(inner.clone());
        let hooks = ChapterHooks {
            learn_found_later: true,
            ..Default::default()
        };
        run_with(&conn, llm.clone(), req(11, "vi"), hooks).unwrap();
        // The names went in as soon as the part brought them; the chapter is read in
        // by the wiki queue.
        assert_eq!(
            crate::testing::learn(&conn, |s| async move { s.entries(novel).await })[0].name,
            "Lina"
        );
        let before = inner.count();
        assert_eq!(
            crate::testing::learn(&conn, |s| async move { s.learn_pending().await }),
            vec![(novel, 1)]
        );
        assert_eq!(inner.count(), before);
        assert_eq!(
            crate::testing::learn(&conn, |s| async move { s.entries(novel).await })[0].name,
            "Lina"
        );
        // Nothing is left for the next turn.
        assert!(
            crate::testing::learn(&conn, |s| async move { s.learn_pending().await }).is_empty()
        );
    }

    #[test]
    fn the_wiki_learns_from_facts_the_translation_requests_bring() {
        let (conn, novel) = book("found");
        let inner = Arc::new(FakeTranslator::new("en"));
        let llm = with_facts(inner.clone());
        let names = || -> Vec<String> {
            crate::testing::learn(&conn, |s| async move { s.entries(novel).await })
                .into_iter()
                .map(|e| e.name)
                .collect()
        };
        // The wiki off: the facts are kept with the chapter, the wiki stays empty.
        let out = run(&conn, llm.clone(), req(11, "vi")).unwrap();
        assert_eq!(out.paragraphs, vec!["[tr] Second chapter."]);
        assert!(names().is_empty());
        // Turned on: the kept facts go in with no request.
        let before = inner.count();
        assert_eq!(
            crate::testing::learn(&conn, |s| async move { s.set_auto(novel, true).await }),
            1
        );
        assert_eq!(names(), vec!["Lina"]);
        assert_eq!(inner.count(), before);
        // On while translating: the same requests bring the facts, none is made to learn.
        let out = run(&conn, llm.clone(), req(10, "vi")).unwrap();
        assert_eq!(
            out.paragraphs,
            vec!["[tr] Once upon a time.", "\u{FFFC}pic1", "[tr] The end."]
        );
        // Two text parts and the title.
        assert_eq!(inner.count() - before, 3);
        assert_eq!(names(), vec!["Lina"]);
        let learnt: i64 = conn
            .query_row("select count(*) from wiki_chapters", [], |r| r.get(0))
            .unwrap();
        assert_eq!(learnt, 2);
    }

    #[test]
    fn a_failed_chapter_keeps_its_parts_and_carries_on_from_them() {
        let (conn, _) = book("parts");
        let chapter = long_chapter(&conn);
        let flaky = flaky();
        assert!(matches!(
            run(&conn, flaky, req(chapter, "vi")),
            Err(AiError::Http(400, _))
        ));
        // The two other parts and the title came back and are kept.
        assert_eq!(kept_parts(&conn), 3);
        assert!(published(&conn, chapter, "vi", "natural")
            .unwrap()
            .is_none());
        // Their blocks are already segments of the translation, each at the position
        // of the raw segment it translates; the failed part's two are still to come.
        let stored = |conn: &Connection| -> (String, Vec<(i64, String)>) {
            let state: String = conn
                .query_row(
                    "select state from chapter_translations where chapter_id = ?1 and source = 'ai'",
                    [chapter],
                    |r| r.get(0),
                )
                .unwrap();
            let segments = conn
                .prepare(
                    "select position, content from segments
                     where chapter_id = ?1 and lang = 'vi' and style = 'natural' order by position",
                )
                .unwrap()
                .query_map([chapter], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            (state, segments)
        };
        let (state, segments) = stored(&conn);
        assert_eq!(state, "draft");
        assert_eq!(
            segments.iter().map(|s| s.0).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
        for (position, content) in &segments {
            assert!(
                content.starts_with(&format!("[\"[tr] p{position} ")),
                "{content}"
            );
        }
        assert!(read_texts(&conn, |r| async move { r.versions(1).await }).is_empty());
        // What the reader reads live: the paragraphs back so far, each with its place.
        let (_, so_far) = read_texts(
            &conn,
            |r| async move { r.draft(chapter, "vi", "natural").await },
        )
        .unwrap();
        assert_eq!(so_far.len(), 4);
        assert_eq!(so_far[0].0, 0);
        assert!(so_far[0].1.starts_with("[tr] p0 "), "{so_far:?}");

        let llm = Arc::new(FakeTranslator::new("en"));
        let out = run(&conn, llm.clone(), req(chapter, "vi")).unwrap();
        let (state, segments) = stored(&conn);
        assert_eq!(state, "published");
        assert_eq!(
            segments.iter().map(|s| s.0).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4, 5]
        );
        // Only the failed part went to the LLM again.
        let asked: Vec<String> = llm
            .calls
            .lock()
            .unwrap()
            .iter()
            .map(|(_, user)| user.clone())
            .collect();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].starts_with("p4 "));
        assert_eq!(out.paragraphs.len(), 6);
        assert!(out.paragraphs.iter().all(|p| p.starts_with("[tr] p")));
        assert_eq!(out.title, "[tr] Chapter 3");
        // Saved: the parts are not kept any more.
        assert_eq!(kept_parts(&conn), 0);
    }

    #[test]
    fn a_stopped_chapter_sends_nothing_more() {
        let (conn, _) = book("stop");
        let chapter = long_chapter(&conn);
        let llm = Arc::new(FakeTranslator::new("en"));
        let hooks = ChapterHooks {
            stop: Some(Arc::new(AtomicBool::new(true))),
            ..Default::default()
        };
        assert!(matches!(
            run_with(&conn, llm.clone(), req(chapter, "vi"), hooks),
            Err(AiError::Stopped)
        ));
        assert!(llm.calls.lock().unwrap().is_empty());
        assert!(published(&conn, chapter, "vi", "natural")
            .unwrap()
            .is_none());
    }

    #[test]
    fn rewriting_is_for_vietnamese_only() {
        assert!(already_in(
            "en",
            "The old man poured him another cup of tea and smiled."
        ));
        assert!(!already_in(
            "en",
            "Ông lão rót thêm cho hắn một chén trà rồi mỉm cười."
        ));
        assert!(!already_in("en", "老人又给他倒了一杯茶。"));
        assert!(!already_in("vi", "Ông lão rót thêm cho hắn một chén trà."));
        // An English book asked for English is not sent, as a chapter or a passage.
        let (conn, _) = book("vi-only");
        let llm = Arc::new(FakeTranslator::new("en"));
        assert!(matches!(
            run(&conn, llm.clone(), req(10, "en")),
            Err(AiError::RewriteViOnly)
        ));
        let mut en = passage_req(vec![2], false);
        en.lang = "en".into();
        assert!(matches!(
            passage(&conn, llm.clone(), &en),
            Err(AiError::RewriteViOnly)
        ));
        let path = std::path::Path::new(conn.path().unwrap());
        let queued = crate::shared::block_on_library(path, |db| async move {
            crate::modules::translate::translation_service(db)
                .check_request(1, 0, "en", "natural")
                .await
        });
        assert!(matches!(queued, Err(AppError::Ai(AiError::RewriteViOnly))));
        assert!(llm.calls.lock().unwrap().is_empty());
        // Into Vietnamese it goes on.
        assert!(passage(&conn, llm.clone(), &passage_req(vec![2], false)).is_ok());
        let en_prompt = translate_prompt(AUTO, "en", "natural", &[], "");
        assert!(!en_prompt.contains("rewrite it so it reads"));
    }
}
