use super::{GlobalEntry, GlobalFields, GlobalHits, GlobalInput, GlobalWikiRepo};
use crate::shared::{embed, now_ms, AppError};

/// What the vectors are made with (`embed`); rows made another way are made again.
const VEC_MODEL: &str = "trigram-256-source";

/// Use cases of the global wiki.
pub struct GlobalWikiService<R: GlobalWikiRepo> {
    repo: R,
}

impl<R: GlobalWikiRepo> GlobalWikiService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    pub async fn list(&self) -> Result<Vec<GlobalEntry>, AppError> {
        self.repo.list().await
    }

    /// Adds or edits a row. One source and language pair is one row: saving it again
    /// (or bringing back a removed one) edits it, and another row can't take it.
    pub async fn save(&self, input: GlobalInput) -> Result<GlobalEntry, AppError> {
        let fields = GlobalFields::from_input(&input)?;
        let now = now_ms();
        let same = self
            .repo
            .find_uid(&fields.source, &fields.lang_source, &fields.lang_dest)
            .await?;
        let uid = match (input.uid.filter(|u| !u.is_empty()), same) {
            (Some(uid), Some(other)) if uid != other => return Err(invalid("global-wiki-taken")),
            (Some(uid), _) | (None, Some(uid)) => {
                if !self.repo.update(&uid, &fields, now).await? {
                    return Err(invalid("global-wiki-missing"));
                }
                uid
            }
            (None, None) => self.repo.insert(&fields, now).await?,
        };
        self.repo
            .get(&uid)
            .await?
            .ok_or_else(|| invalid("global-wiki-missing"))
    }

    pub async fn remove(&self, uid: &str) -> Result<(), AppError> {
        self.repo.remove(uid, now_ms()).await
    }

    /// The rows `text` names, into `lang_dest`, for a text in `lang_source` (a row of
    /// another source language is another word; "" or "auto" matches any).
    pub async fn hits(
        &self,
        text: &str,
        lang_source: &str,
        lang_dest: &str,
    ) -> Result<GlobalHits, AppError> {
        self.index().await?;
        let src = Some(lang_source).filter(|s| !s.is_empty() && *s != "auto");
        let rows = self.repo.vectored(src, lang_dest, VEC_MODEL).await?;
        Ok(GlobalHits::find(&rows, text, lang_dest == "vi"))
    }

    /// Gives the rows without a vector one, made from the source on the device.
    async fn index(&self) -> Result<(), AppError> {
        for (uid, source) in self.repo.unvectored(VEC_MODEL).await? {
            self.repo
                .set_vector(&uid, &embed(&source), VEC_MODEL)
                .await?;
        }
        Ok(())
    }
}

fn invalid(code: &str) -> AppError {
    AppError::Invalid(code.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeGlobalWikiRepo;

    fn input(source: &str, dest: &str, lang_dest: &str) -> GlobalInput {
        GlobalInput {
            source: source.into(),
            dest: dest.into(),
            lang_source: "en".into(),
            lang_dest: lang_dest.into(),
            kind: "faction".into(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn the_same_source_and_languages_edit_one_row() {
        let s = GlobalWikiService::new(FakeGlobalWikiRepo::default());
        let a = s.save(input("Wudang", "Võ Đang phái", "vi")).await.unwrap();
        let b = s.save(input("Wudang", "Phái Võ Đang", "vi")).await.unwrap();
        assert_eq!(a.uid, b.uid);
        assert_eq!(b.dest, "Phái Võ Đang");
        s.save(input("Wudang", "Wudang", "en")).await.unwrap();
        assert_eq!(s.list().await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_removed_row_comes_back_when_saved_again() {
        let s = GlobalWikiService::new(FakeGlobalWikiRepo::default());
        let a = s.save(input("Wudang", "Võ Đang", "vi")).await.unwrap();
        s.remove(&a.uid).await.unwrap();
        assert!(s.list().await.unwrap().is_empty());
        let b = s.save(input("Wudang", "Võ Đang", "vi")).await.unwrap();
        assert_eq!(a.uid, b.uid);
        assert_eq!(s.list().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn another_row_cannot_take_a_source() {
        let s = GlobalWikiService::new(FakeGlobalWikiRepo::default());
        s.save(input("Wudang", "Võ Đang", "vi")).await.unwrap();
        let b = s.save(input("Emei", "Nga My", "vi")).await.unwrap();
        let mut edit = input("Wudang", "x", "vi");
        edit.uid = Some(b.uid);
        assert_eq!(
            s.save(edit).await.unwrap_err().to_string(),
            "global-wiki-taken"
        );
    }

    #[tokio::test]
    async fn editing_a_missing_row_fails() {
        let s = GlobalWikiService::new(FakeGlobalWikiRepo::default());
        let mut edit = input("Wudang", "x", "vi");
        edit.uid = Some("nope".into());
        assert_eq!(
            s.save(edit).await.unwrap_err().to_string(),
            "global-wiki-missing"
        );
    }

    #[tokio::test]
    async fn hits_find_rows_of_the_text_languages() {
        let s = GlobalWikiService::new(FakeGlobalWikiRepo::default());
        s.save(input("Wudang Sect", "Phái Võ Đang", "vi"))
            .await
            .unwrap();
        let text = "He left for the WUDANG Sect.";
        let p = s.hits(text, "en", "vi").await.unwrap().prompt(text);
        assert!(
            p.contains("Wudang Sect / WUDANG Sect → Phái Võ Đang"),
            "{p}"
        );
        assert!(!s
            .hits(text, "auto", "vi")
            .await
            .unwrap()
            .prompt(text)
            .is_empty());
        // Another source language is another word.
        assert_eq!(s.hits(text, "ko", "vi").await.unwrap().prompt(text), "");
    }
}
