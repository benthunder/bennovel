use super::*;

impl<R: WikiRepo, F: ChapterFactsRepo> WikiLearnService<R, F> {
    /// Turns the book's wiki learning on or off; turned on, the facts kept so far go in
    /// now. Returns the changes made.
    pub async fn set_auto(&self, novel_id: i64, auto: bool) -> Result<usize, AppError> {
        self.repo.set_auto(novel_id, auto).await?;
        match auto {
            true => self.learn_kept(novel_id).await,
            false => Ok(0),
        }
    }

    /// Whether translating the book updates its wiki.
    pub async fn learns(&self, novel_id: i64) -> Result<bool, AppError> {
        Ok(self.repo.state(novel_id).await?.0)
    }

    /// Keeps (or clears) the book's last learning error, for its wiki screen.
    pub async fn note_error(&self, novel_id: i64, error: Option<&str>) -> Result<(), AppError> {
        self.repo.set_error(novel_id, error).await
    }

    /// For every book whose wiki learns, the facts kept for chapters not read yet.
    /// Returns (book, changes) per book done; a book's failure is kept for its screen.
    pub async fn learn_pending(&self) -> Result<Vec<(i64, usize)>, AppError> {
        let mut done = Vec::new();
        for novel_id in self.facts.pending_books().await? {
            if !self.repo.state(novel_id).await?.0 {
                continue;
            }
            match self.learn_kept(novel_id).await {
                Ok(n) => {
                    self.repo.set_error(novel_id, None).await?;
                    done.push((novel_id, n));
                }
                Err(e) => self.repo.set_error(novel_id, Some(&e.to_string())).await?,
            }
        }
        Ok(done)
    }

    /// Fills the wiki from the facts kept for the book's chapters not read yet, in
    /// reading order, with no request; returns the changes made.
    pub async fn learn_kept(&self, novel_id: i64) -> Result<usize, AppError> {
        let mut changes = 0;
        for kept in self.facts.kept(novel_id).await? {
            let found = self
                .learn_found(novel_id, kept.chapter_id, &kept.lang, &kept.found)
                .await?;
            changes += found.unwrap_or(0);
        }
        Ok(changes)
    }

    /// Puts in the wiki what a chapter's translation found. None when nothing in
    /// `found` reads as an answer, so the chapter is learnt another way.
    pub async fn learn_found(
        &self,
        novel_id: i64,
        chapter_id: i64,
        lang: &str,
        found: &[String],
    ) -> Result<Option<usize>, AppError> {
        let answers: Vec<AiAnswer> = found.iter().filter_map(|f| AiAnswer::parse(f)).collect();
        if answers.is_empty() {
            return Ok(None);
        }
        if self.facts.learnt(chapter_id).await? {
            return Ok(Some(0));
        }
        let chapter = self.facts.chapter_number(chapter_id).await?;
        // All entries first, so a relation can name an entry from a later part.
        let (entries, relations): (Vec<_>, Vec<_>) = answers
            .into_iter()
            .map(|a| (a.entries, a.relations))
            .unzip();
        let mut changes = 0;
        for item in entries.into_iter().flatten() {
            if self.upsert(novel_id, lang, chapter, item).await?.is_some() {
                changes += 1;
            }
        }
        for item in relations.iter().flatten() {
            if self.relate(novel_id, lang, chapter, item).await?.is_ok() {
                changes += 1;
            }
        }
        self.facts.mark_learnt(chapter_id, now_ms()).await?;
        Ok(Some(changes))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    #[tokio::test]
    async fn learns_the_kept_facts_once_entries_before_relations() {
        let facts = FakeChapterFactsRepo::default()
            .with_facts(
                3,
                "vi",
                &[
                    r#"{"relations":[{"from":"Lin","to":"Mo","relation":"friend_of"}]}"#,
                    r#"x {"entries":[{"name":"Lin","kind":"character"},{"name":"Mo","kind":"character"}]}"#,
                ],
            )
            .with_facts(4, "vi", &["no json"]);
        let s = WikiLearnService::new(FakeWikiRepo::default(), facts);
        assert_eq!(s.learn_pending().await.unwrap(), vec![(1, 3)]);
        assert_eq!(s.facts.learnt_chapters(), vec![3]);
        assert_eq!(s.repo.relations(1).await.unwrap().len(), 1);
        assert_eq!(s.learn_kept(1).await.unwrap(), 0);
        assert_eq!(s.repo.error(), None);
    }

    #[tokio::test]
    async fn turning_learning_on_reads_the_kept_facts_and_off_skips_the_book() {
        let facts = FakeChapterFactsRepo::default().with_facts(
            2,
            "vi",
            &[r#"{"entries":[{"name":"Lin","kind":"character"}]}"#],
        );
        let s = WikiLearnService::new(FakeWikiRepo::default(), facts);
        assert_eq!(s.set_auto(1, false).await.unwrap(), 0);
        assert!(s.learn_pending().await.unwrap().is_empty());
        assert_eq!(s.set_auto(1, true).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn found_facts_without_json_are_learnt_another_way() {
        let s = service(FakeWikiRepo::default());
        assert_eq!(
            s.learn_found(1, 1, "vi", &["plain".into()]).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn notes_the_book_s_learning_state_and_error() {
        let repo = FakeWikiRepo::default();
        let s = WikiLearnService::new(repo, FakeChapterFactsRepo::default());
        assert!(s.learns(1).await.unwrap());
        s.set_auto(1, false).await.unwrap();
        assert!(!s.learns(1).await.unwrap());
        s.note_error(1, Some("boom")).await.unwrap();
        assert_eq!(s.repo.error(), Some("boom".into()));
    }
}
