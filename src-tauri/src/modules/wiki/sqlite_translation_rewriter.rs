use crate::library::smart_merge;
use crate::shared::{sqlite_err, with_library};
use bennovel_core::modules::replace_rules::Rule;
use bennovel_core::modules::wiki::TranslationRewriter;
use bennovel_core::shared::AppError;
use std::path::PathBuf;

/// `TranslationRewriter` on the library file (legacy `smart_merge::rewrite`).
// why: segments and chapter translations aren't SeaORM entities yet; they move with
// the translator.
pub struct SqliteTranslationRewriter {
    db_path: PathBuf,
}

impl SqliteTranslationRewriter {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

impl TranslationRewriter for SqliteTranslationRewriter {
    async fn rewrite(&self, novel_id: i64, rules: &[Rule]) -> Result<usize, AppError> {
        let rules = rules.to_vec();
        with_library(self.db_path.clone(), move |conn| {
            smart_merge::rewrite(conn, novel_id, &rules).map_err(sqlite_err)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::db;

    #[tokio::test]
    async fn a_book_without_translations_changes_nothing() {
        let path = crate::book::test_dir().join(format!("rewriter-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&path);
        db::open(&path).unwrap();
        let rule = Rule {
            find: "Lâm Động".into(),
            replace: "Lâm Đông".into(),
        };
        let n = SqliteTranslationRewriter::new(path)
            .rewrite(1, &[rule])
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn a_merge_writes_the_kept_name_into_the_translations_only() {
        use super::super::SqliteNameIndex;
        use crate::library::translate::tests::book;
        use crate::library::{rules, wiki};
        use bennovel_core::modules::wiki::{MergePick, WikiMergeService};
        use bennovel_infra::modules::wiki::{SeaOrmChapterFactsRepo, SeaOrmWikiRepo};

        let (conn, novel) = book("rewriter-merge");
        conn.execute_batch(
            r#"insert into chapter_translations (chapter_id, lang, style, source, state, title, content, updated_at)
                 values (10, 'vi', 'natural', 'ai', 'published', 'Chương 1: Tuyết Hui', '', '2020-01-01T00:00:00.000Z');
               insert into segments (chapter_id, lang, style, position, type, content) values
                 (10, 'vi', 'natural', 0, 'text', '["Tuyết Hui cười.","Seol Hwi đi, Tuyết Huiên ở lại."]'),
                 (10, 'en', '', 0, 'text', '["Seol Hwi smiled."]');"#,
        )
        .unwrap();
        let add = |raw: &str, vi: &str| {
            let e = wiki::save(
                &conn,
                novel,
                wiki::EntryInput {
                    uid: None,
                    kind: "character".into(),
                    name: raw.into(),
                    names: [("vi".to_string(), vi.to_string())].into(),
                    aliases: vec![],
                    summaries: Default::default(),
                    rank: None,
                    meta: Default::default(),
                },
            )
            .unwrap();
            e.uid
        };
        let a = add("Seol-Hwi", "Tuyết Huy");
        let b = add("Seolhwi", "Tuyết Hui");
        let c = add("Seol Hwi", "Seol Hwi");
        let path = std::path::PathBuf::from(conn.path().unwrap());
        let db = crate::shared::open_library(&path).await.unwrap();
        let service = WikiMergeService::new(
            SeaOrmWikiRepo::new(db.clone()),
            SeaOrmChapterFactsRepo::new(db),
            SqliteNameIndex::new(path.clone()),
            SqliteTranslationRewriter::new(path),
        );
        let pick = |f: &str, i: &str| MergePick {
            from_uid: f.into(),
            into_uid: i.into(),
        };
        // The last pair is already done through `c`.
        let picks = [pick(&b, &c), pick(&c, &a), pick(&b, &a)];
        let done = service.apply_kept(novel, &picks, &[]).await.unwrap();
        assert_eq!(done.merged, 2);
        assert!(done.rules > 0);
        let text = |lang: &str| -> String {
            conn.query_row(
                "select content from segments where chapter_id = 10 and lang = ?1",
                [lang],
                |r| r.get(0),
            )
            .unwrap()
        };
        // "Tuyết Hui" became "Seol Hwi", then followed it to "Tuyết Huy"; a longer word
        // holding the name and the original text stay as they were.
        assert_eq!(
            text("vi"),
            r#"["Tuyết Huy cười.","Tuyết Huy đi, Tuyết Huiên ở lại."]"#
        );
        assert_eq!(text("en"), r#"["Seol Hwi smiled."]"#);
        let (title, at): (String, String) = conn
            .query_row(
                "select title, updated_at from chapter_translations where chapter_id = 10 and lang = 'vi'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(title, "Chương 1: Tuyết Huy");
        assert!(at.as_str() > "2020-01-01T00:00:00.000Z");
        assert_eq!(rules::get(&conn, novel, "vi").unwrap(), None);
        assert_eq!(wiki::entries(&conn, novel).unwrap().len(), 1);
    }
}
