use super::relation_kind::{rel_kind_in, rel_type};
use super::{NewRelation, WikiReader, WikiRelationStore};
use crate::shared::{now_ms, AppError};
use std::collections::BTreeMap;

/// Adds the relation `ask` (its `kind` is a type code or free words in `lang`), or brings
/// it back. None when the user removed it and the AI asks again.
pub(crate) async fn relate<R: WikiReader + WikiRelationStore>(
    repo: &R,
    mut ask: NewRelation,
    lang: &str,
    by_user: bool,
) -> Result<Option<String>, AppError> {
    let typed = rel_type(&ask.kind).is_some();
    let words = rel_kind_in(&ask.kind, lang);
    // A free relation is found by its words in any language.
    ask.kind = match typed {
        true => words,
        false => repo
            .relation_kind_named(&ask.from_uid, &ask.to_uid, &words)
            .await?
            .unwrap_or(words),
    };
    ask.note = ask.note.trim().to_string();
    let now = now_ms();
    match repo.relation(&ask.from_uid, &ask.to_uid, &ask.kind).await? {
        Some((_, true)) if !by_user => return Ok(None),
        Some((uid, _)) => {
            repo.revive_relation(&uid, &ask.note, now).await?;
            return Ok(Some(uid));
        }
        None => {}
    }
    ask.labels = match typed {
        true => BTreeMap::new(),
        false => BTreeMap::from([(lang.to_string(), ask.kind.clone())]),
    };
    repo.insert_relation(&ask, now).await.map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::{WikiReader, WikiRelationStore};
    use crate::testing::FakeWikiRepo;

    fn ask(kind: &str) -> NewRelation {
        NewRelation {
            novel_id: 1,
            from_uid: "a".into(),
            to_uid: "b".into(),
            kind: kind.into(),
            labels: BTreeMap::new(),
            note: " met ".into(),
            first_chapter: Some(3),
        }
    }

    fn repo() -> FakeWikiRepo {
        FakeWikiRepo::default()
            .with_entry("a", None)
            .with_entry("b", None)
    }

    #[tokio::test]
    async fn a_free_relation_keeps_its_words_as_a_label() {
        let repo = repo();
        let uid = relate(&repo, ask("giữ cửa cho"), "vi", false)
            .await
            .unwrap();
        let r = repo.relations(1).await.unwrap().remove(0);
        assert_eq!(Some(r.uid), uid);
        assert_eq!(r.labels.get("vi").map(String::as_str), Some("giữ cửa cho"));
        assert_eq!((r.note.as_str(), r.first_chapter), ("met", Some(3)));
    }

    #[tokio::test]
    async fn the_ai_never_brings_back_a_removed_relation() {
        let repo = repo().with_relation("ab", "a", "b", None);
        repo.remove_relation("ab", 0).await.unwrap();
        assert_eq!(
            relate(&repo, ask("friend_of"), "vi", false).await.unwrap(),
            None
        );
        assert_eq!(
            relate(&repo, ask("friend_of"), "vi", true).await.unwrap(),
            Some("ab".into())
        );
    }
}
