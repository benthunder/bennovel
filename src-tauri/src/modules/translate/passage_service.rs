use super::legacy_book_memory::LegacyBookMemory;
use bennovel_core::modules::translate::PassageService;
use bennovel_infra::modules::translate::{SeaOrmTranslateSettingsRepo, SeaOrmTranslationRepo};
use bennovel_infra::DatabaseConnection;
use std::path::Path;

/// Translating a selected passage on the library file at `path` (`db` opened on it).
pub type AppPassageService =
    PassageService<SeaOrmTranslationRepo, SeaOrmTranslateSettingsRepo, LegacyBookMemory>;

pub fn passage_service(db: DatabaseConnection, path: &Path) -> AppPassageService {
    PassageService::new(
        SeaOrmTranslationRepo::new(db.clone()),
        SeaOrmTranslateSettingsRepo::new(db),
        LegacyBookMemory::new(path),
    )
}

#[cfg(test)]
mod tests {
    use crate::testing::{book, passage, passage_req, published, req, run};
    use bennovel_core::modules::wiki::flows::learn_prompts::{PART_FACTS, PART_LOOKUP, PART_TEXT};
    use bennovel_core::testing::{FakeChat, FakeTranslator};
    use std::sync::Arc;

    #[test]
    fn a_selected_passage_is_translated_whole_from_the_original() {
        let (conn, _) = book("passage");
        let llm = Arc::new(FakeTranslator::new("en"));
        // Read raw: the third block, the paragraph before it as context; nothing is
        // written while the chapter has no AI text.
        let p = passage(&conn, llm.clone(), &passage_req(vec![2], false)).unwrap();
        assert_eq!(p.positions, vec![2]);
        assert_eq!(p.paragraphs, vec!["[tr] The end."]);
        assert!(!p.saved);
        {
            let calls = llm.calls.lock().unwrap();
            let (system, user) = calls.last().unwrap();
            assert_eq!(user, "The end.");
            assert!(system.contains("Once upon a time.") && system.contains("do not translate"));
        }
        assert!(published(&conn, 10, "vi", "natural").unwrap().is_none());
        // A picture selected with text is left as it is.
        let p = passage(&conn, llm.clone(), &passage_req(vec![0, 1, 2], false)).unwrap();
        assert_eq!(p.positions, vec![0, 2]);
        assert_eq!(
            p.paragraphs,
            vec!["[tr] Once upon a time.", "[tr] The end."]
        );
        assert!(passage(&conn, llm.clone(), &passage_req(vec![1], false)).is_err());

        // Read in the AI text: its paragraph is replaced where it stands, the original
        // being what is sent.
        run(&conn, Arc::new(FakeTranslator::new("en")), req(10, "vi")).unwrap();
        conn.execute(
            "update segments set content = '[\"Cũ.\"]' where chapter_id = 10 and lang = 'vi' and style = 'natural' and position = 2",
            [],
        )
        .unwrap();
        let p = passage(&conn, llm.clone(), &passage_req(vec![2], true)).unwrap();
        assert!(p.saved);
        assert_eq!(llm.calls.lock().unwrap().last().unwrap().1, "The end.");
        assert_eq!(
            published(&conn, 10, "vi", "natural")
                .unwrap()
                .unwrap()
                .paragraphs,
            vec!["[tr] Once upon a time.", "\u{FFFC}pic1", "[tr] The end."]
        );
    }

    #[test]
    fn a_selected_passage_goes_through_the_graph_with_the_three_tools() {
        let (conn, novel) = book("passage-tools");
        crate::testing::learn(&conn, |s| async move { s.set_auto(novel, true).await });
        let facts = serde_json::json!({ "entries": [
            { "name": "Seol-Hwi", "kind": "character", "translated": "Tuyết Huy" }
        ] });
        let llm = Arc::new(FakeChat::new(vec![
            FakeChat::tool_call(PART_LOOKUP, serde_json::json!({ "name": "Seol-Hwi" })),
            FakeChat::tool_calls(&[
                (PART_TEXT, serde_json::json!({ "paragraphs": ["Hết."] })),
                (PART_FACTS, facts),
            ]),
        ]));
        let p = passage(&conn, llm.clone(), &passage_req(vec![2], false)).unwrap();
        assert_eq!(p.positions, vec![2]);
        assert_eq!(p.paragraphs, vec!["Hết."]);
        assert!(!p.saved);
        // Two tool requests (the lookup, then the text with the facts), no text request.
        let asked = llm.calls();
        assert_eq!((asked.len(), llm.tools().len()), (2, 2));
        let system = asked[0][0]["content"].as_str().unwrap();
        assert!(system.contains("process_content") && system.contains("lookup_wiki"));
        // The lookup was answered, and the facts are in the wiki already.
        assert_eq!(asked[1].as_array().unwrap().last().unwrap()["role"], "tool");
        let wiki = crate::testing::learn(&conn, |s| async move { s.entries(novel).await });
        assert!(wiki.iter().any(|e| e.name == "Seol-Hwi"));
    }
}
