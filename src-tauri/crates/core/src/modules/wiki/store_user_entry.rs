use super::name_rules::kept_aliases;
use super::{EntryFields, WikiEntry, WikiEntryInput, WikiRepo};
use crate::shared::{now_ms, AppError};

/// Stores an entry the user wrote or edited; it is theirs from now on. A name used
/// before (even by a removed entry) brings that entry back.
pub(crate) async fn store_user_entry<R: WikiRepo>(
    repo: &R,
    novel_id: i64,
    input: WikiEntryInput,
) -> Result<WikiEntry, AppError> {
    let uid = input.uid.clone().filter(|u| !u.is_empty());
    let mut fields = EntryFields::from_user(input)?;
    let named = repo.entry_named(novel_id, &fields.name).await?;
    let own_uid = match &uid {
        Some(uid) => match repo.entry(uid).await? {
            Some((book, _)) if book == novel_id => Some(uid.clone()),
            _ => return Err(missing()),
        },
        None => named.clone(),
    };
    if named.is_some() && named != own_uid {
        return Err(AppError::Invalid("wiki-name-taken".into()));
    }
    let now = now_ms();
    let saved_uid = match own_uid {
        Some(uid) => {
            let (_, e) = repo.entry(&uid).await?.ok_or_else(missing)?;
            fields.aliases = kept_aliases(&fields.aliases, &fields.name, &fields.names, &e.blocked);
            repo.update_entry(&uid, &fields, now).await?;
            uid
        }
        None => {
            fields.aliases = kept_aliases(&fields.aliases, &fields.name, &fields.names, &[]);
            repo.insert_entry(novel_id, &fields, None, now).await?
        }
    };
    let (_, saved) = repo.entry(&saved_uid).await?.ok_or_else(missing)?;
    Ok(saved)
}

fn missing() -> AppError {
    AppError::Invalid("wiki-entry-missing".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::WikiEntryStore;
    use crate::testing::FakeWikiRepo;

    fn input(uid: Option<&str>, name: &str) -> WikiEntryInput {
        serde_json::from_value(serde_json::json!({
            "uid": uid, "kind": "character", "name": name, "aliases": ["Lin Er", "Bé Lin"]
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn an_edit_keeps_unlinked_words_out_and_becomes_the_users() {
        let repo = FakeWikiRepo::default().with_entry("a", None);
        repo.set_blocked("a", &["Bé Lin".into()]).await.unwrap();
        let e = store_user_entry(&repo, 1, input(Some("a"), "a"))
            .await
            .unwrap();
        assert_eq!(
            (e.aliases, e.source.as_str()),
            (vec!["Lin Er".into()], "user")
        );
    }

    #[tokio::test]
    async fn a_name_of_another_entry_is_taken_and_a_missing_uid_refused() {
        let repo = FakeWikiRepo::default()
            .with_entry("a", None)
            .with_entry("b", None);
        let taken = store_user_entry(&repo, 1, input(Some("a"), "b")).await;
        assert_eq!(taken.unwrap_err().to_string(), "wiki-name-taken");
        let missing = store_user_entry(&repo, 1, input(Some("z"), "z")).await;
        assert_eq!(missing.unwrap_err().to_string(), "wiki-entry-missing");
    }
}
