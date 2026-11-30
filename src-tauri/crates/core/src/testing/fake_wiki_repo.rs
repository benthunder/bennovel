use crate::modules::wiki::{WikiEntry, WikiMeta, WikiNote, WikiRelation, WikiRepo};
use crate::shared::AppError;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// In-memory `WikiRepo` for one book; removal drops rows (sync isn't modelled).
#[derive(Default)]
pub struct FakeWikiRepo {
    entries: Mutex<Vec<WikiEntry>>,
    relations: Mutex<Vec<WikiRelation>>,
    notes: Vec<WikiNote>,
}

impl FakeWikiRepo {
    pub fn with_entry(self, uid: &str, first_chapter: Option<i64>) -> Self {
        self.entries.lock().unwrap().push(WikiEntry {
            uid: uid.into(),
            kind: "character".into(),
            name: uid.into(),
            names: BTreeMap::new(),
            aliases: vec![],
            blocked: vec![],
            summaries: BTreeMap::from([("vi".to_string(), format!("about {uid}"))]),
            rank: None,
            meta: WikiMeta::default(),
            first_chapter,
            first_chapter_shown: None,
            source: "ai".into(),
            updated_at: 0,
        });
        self
    }

    pub fn with_relation(self, uid: &str, from: &str, to: &str, first: Option<i64>) -> Self {
        self.relations.lock().unwrap().push(WikiRelation {
            uid: uid.into(),
            from_uid: from.into(),
            to_uid: to.into(),
            kind: "friend_of".into(),
            labels: BTreeMap::new(),
            note: String::new(),
            first_chapter: first,
            first_chapter_shown: None,
        });
        self
    }

    pub fn with_note(mut self, entry_uid: &str, lang: &str, chapter: i64, summary: &str) -> Self {
        self.notes.push(WikiNote {
            entry_uid: entry_uid.into(),
            lang: lang.into(),
            chapter,
            summary: summary.into(),
        });
        self
    }
}

impl WikiRepo for FakeWikiRepo {
    async fn entries(&self, _novel_id: i64) -> Result<Vec<WikiEntry>, AppError> {
        Ok(self.entries.lock().unwrap().clone())
    }

    async fn relations(&self, _novel_id: i64) -> Result<Vec<WikiRelation>, AppError> {
        Ok(self.relations.lock().unwrap().clone())
    }

    async fn state(&self, _novel_id: i64) -> Result<(bool, Option<String>), AppError> {
        Ok((true, None))
    }

    async fn notes(&self, _novel_id: i64) -> Result<Vec<WikiNote>, AppError> {
        Ok(self.notes.clone())
    }

    async fn remove_entries(&self, uids: &[String], _at: i64) -> Result<usize, AppError> {
        let mut entries = self.entries.lock().unwrap();
        let before = entries.len();
        entries.retain(|e| !uids.contains(&e.uid));
        self.relations
            .lock()
            .unwrap()
            .retain(|r| !uids.contains(&r.from_uid) && !uids.contains(&r.to_uid));
        Ok(before - entries.len())
    }

    async fn remove_relation(&self, uid: &str, _at: i64) -> Result<(), AppError> {
        self.relations.lock().unwrap().retain(|r| r.uid != uid);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn remove_entries_counts_what_it_removed() {
        let repo = FakeWikiRepo::default().with_entry("a", None);
        assert_eq!(
            repo.remove_entries(&["a".into(), "b".into()], 0)
                .await
                .unwrap(),
            1
        );
        assert!(repo.entries(1).await.unwrap().is_empty());
    }
}
