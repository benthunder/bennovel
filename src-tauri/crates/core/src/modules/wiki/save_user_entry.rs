use super::store_user_entry::store_user_entry;
use super::{NameIndex, TranslationRewriter, WikiEntry, WikiEntryInput, WikiRepo, WIKI_LANG};
use crate::modules::replace_rules::Rule;
use crate::shared::AppError;

/// Saves an entry the user wrote or edited (`store_user_entry`); when a live entry's
/// shown name changed, the translations are written over with the new one, and the
/// names table follows. Returns the entry and the paragraphs changed.
pub(crate) async fn save_user_entry<R, N, T>(
    repo: &R,
    names: &N,
    rewriter: &T,
    novel_id: i64,
    input: WikiEntryInput,
) -> Result<(WikiEntry, usize), AppError>
where
    R: WikiRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    let uid = input.uid.clone().filter(|u| !u.is_empty());
    // Only an edit of a live entry renames it in the translations.
    let before = match &uid {
        Some(uid) => repo
            .entries(novel_id)
            .await?
            .into_iter()
            .find(|e| &e.uid == uid),
        None => None,
    };
    let saved = store_user_entry(repo, novel_id, input).await?;
    let changed = match before.and_then(|b| rename(&b, &saved)) {
        Some(rule) => rewriter.rewrite(novel_id, &[rule]).await?,
        None => 0,
    };
    names.reindex(novel_id, WIKI_LANG).await?;
    Ok((saved, changed))
}

fn rename(before: &WikiEntry, after: &WikiEntry) -> Option<Rule> {
    let (from, to) = (before.shown(), after.shown());
    let ok = !to.is_empty() && from != to && from.chars().count() >= 2 && !to.contains(from);
    ok.then(|| Rule {
        find: from.into(),
        replace: to.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeNameIndex, FakeTranslationRewriter, FakeWikiRepo};

    fn input(uid: Option<&str>, vi: &str) -> WikiEntryInput {
        serde_json::from_value(serde_json::json!({
            "uid": uid, "kind": "character", "name": "Ack Bi", "names": {"vi": vi}
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn a_new_shown_name_is_written_into_the_translations() {
        let (repo, names, rw) = (
            FakeWikiRepo::default(),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let (e, n) = save_user_entry(&repo, &names, &rw, 1, input(None, "Ác Bi"))
            .await
            .unwrap();
        assert_eq!(n, 0);
        let (_, n) = save_user_entry(&repo, &names, &rw, 1, input(Some(&e.uid), "Ách Bi"))
            .await
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(rw.calls()[0].1[0].find, "Ác Bi");
        assert_eq!(names.calls().len(), 2);
    }

    #[test]
    fn a_name_inside_the_new_one_is_not_rewritten() {
        let e = |vi: &str| {
            let mut e = WikiEntry::default();
            e.names.insert(WIKI_LANG.into(), vi.into());
            e
        };
        assert!(rename(&e("Lâm"), &e("Lâm Động")).is_none());
        assert!(rename(&e("X"), &e("Y")).is_none());
        assert_eq!(
            rename(&e("Lâm Đông"), &e("Lâm Động")).unwrap().find,
            "Lâm Đông"
        );
    }
}
