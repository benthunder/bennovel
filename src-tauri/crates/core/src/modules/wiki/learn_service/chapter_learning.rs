use super::*;

impl<R: WikiRepo, F: ChapterFactsRepo> WikiLearnService<R, F> {
    /// A translated chapter into the wiki: from what its requests found when there is
    /// something (`learn_found`), else read on its own (`learn_chapter`). Nothing when
    /// the book's wiki does not learn.
    #[allow(clippy::too_many_arguments)]
    pub async fn learn_translated(
        self: &Arc<Self>,
        llm: Arc<dyn Chat>,
        novel_id: i64,
        chapter_id: i64,
        lang: &str,
        genre: &str,
        text: (&str, &str),
        found: &[String],
    ) -> Result<usize, AppError>
    where
        R: 'static,
        F: 'static,
    {
        if !self.repo.state(novel_id).await?.0 {
            return Ok(0);
        }
        match self.learn_found(novel_id, chapter_id, lang, found).await? {
            Some(n) => Ok(n),
            None => {
                self.learn_chapter(llm, novel_id, chapter_id, lang, genre, text)
                    .await
            }
        }
    }

    /// Reads one translated chapter (`text`: original, translation) into the wiki with
    /// the wiki's tools, or as JSON when the model takes none; once per chapter.
    /// Returns the changes made.
    pub async fn learn_chapter(
        self: &Arc<Self>,
        llm: Arc<dyn Chat>,
        novel_id: i64,
        chapter_id: i64,
        lang: &str,
        genre: &str,
        (original, translated): (&str, &str),
    ) -> Result<usize, AppError>
    where
        R: 'static,
        F: 'static,
    {
        if self.facts.learnt(chapter_id).await? || original.trim().is_empty() {
            return Ok(0);
        }
        let chapter = self.facts.chapter_number(chapter_id).await?;
        let known = mentioned(self.repo.entries(novel_id).await?, original);
        let input = learn_input(&known, lang, original, translated);
        let at = LearnAt {
            novel_id,
            lang: lang.to_string(),
            chapter,
        };
        let mut ctx = FlowCtx::new().with("input", input.clone());
        let flow = learn_flow(llm.clone(), self.clone(), at.clone(), genre);
        let changes = match flow.run(&mut ctx).await {
            // A model that answers in JSON instead of calling the tools still counts.
            Ok(()) => LearnAt::changes(&ctx) + self.apply_answer(&at, ctx.str("reply")?).await?,
            Err(e) if Agent::ran_out(&e) => LearnAt::changes(&ctx),
            Err(AppError::Ai(e)) if e.refuses_tools() && !LearnAt::was_called(&ctx) => {
                let mut ctx = FlowCtx::new().with("input", input);
                let reply = match learn_json_flow(llm, lang, genre).run(&mut ctx).await {
                    Ok(()) => ctx.str("reply")?.to_string(),
                    Err(AppError::Ai(AiError::Truncated(text))) => text,
                    Err(e) => return Err(e),
                };
                self.apply_answer(&at, &reply).await?
            }
            Err(e) => return Err(e),
        };
        self.facts.mark_learnt(chapter_id, now_ms()).await?;
        Ok(changes)
    }

    /// Puts what one part of a chapter found (its `process_wiki` call, or the facts
    /// after its text) in the wiki right away, in the wiki's language, so the parts and
    /// chapters after it find those names. Nothing when the book's wiki does not learn.
    /// The names table is the caller's to bring up to date.
    pub async fn learn_part(
        &self,
        novel_id: i64,
        chapter_id: i64,
        facts: &str,
    ) -> Result<usize, AppError> {
        if !self.repo.state(novel_id).await?.0 {
            return Ok(0);
        }
        let at = LearnAt {
            novel_id,
            lang: WIKI_LANG.to_string(),
            chapter: self.facts.chapter_number(chapter_id).await?,
        };
        self.apply_answer(&at, facts).await
    }

    /// Keeps what the translation requests found in a chapter, for when the wiki learns.
    pub async fn keep_found(&self, chapter_id: i64, found: &[String]) -> Result<(), AppError> {
        if found.is_empty() {
            return Ok(());
        }
        self.facts
            .keep(chapter_id, WIKI_LANG, found, now_ms())
            .await
    }

    /// The names a chapter's parts wrote differently from the wiki: (as written, as the
    /// wiki keeps it), for the entries the parts named by their own name. Two parts that
    /// ran at the same time may each have translated a new name their own way; the first
    /// one kept wins and the chapter is made to agree with it. A pair where one name
    /// holds the other ("Lâm" and "Lâm Động") is left alone.
    pub async fn settled_names(
        &self,
        novel_id: i64,
        found: &[String],
    ) -> Result<Vec<(String, String)>, AppError> {
        let mut out: Vec<(String, String)> = Vec::new();
        let entries = self.repo.entries(novel_id).await?;
        // A name another entry is written as ("Lâm Động" of 林动) is that one's, never
        // written over for this entry.
        let others_name = |uid: &str, written: &str| {
            entries.iter().any(|o| {
                o.uid != uid
                    && o.names
                        .get(WIKI_LANG)
                        .is_some_and(|n| n.trim().eq_ignore_ascii_case(written))
            })
        };
        for answer in found.iter().filter_map(|f| AiAnswer::parse(f)) {
            for item in answer.entries {
                let (name, written) = (item.name.trim(), item.translated.trim());
                if name.is_empty() || written.chars().count() < 2 {
                    continue;
                }
                let Some((e, false)) = self.repo.entry_by_name(novel_id, name).await? else {
                    continue;
                };
                let Some(kept) = e.names.get(WIKI_LANG).map(|k| k.trim()) else {
                    continue;
                };
                let differs = e.name == name
                    && !kept.is_empty()
                    && !kept.contains(written)
                    && !written.contains(kept)
                    && !others_name(&e.uid, written);
                if differs && !out.iter().any(|(w, _)| w == written) {
                    out.push((written.to_string(), kept.to_string()));
                }
            }
        }
        Ok(out)
    }

    /// Writes an answer's entries, then its relations; returns the changes made.
    async fn apply_answer(&self, at: &LearnAt, reply: &str) -> Result<usize, AppError> {
        let Some(answer) = AiAnswer::parse(reply) else {
            return Ok(0);
        };
        let mut changes = 0;
        for item in answer.entries {
            if self
                .upsert(at.novel_id, &at.lang, at.chapter, item)
                .await?
                .is_some()
            {
                changes += 1;
            }
        }
        for item in &answer.relations {
            if self
                .relate(at.novel_id, &at.lang, at.chapter, item)
                .await?
                .is_ok()
            {
                changes += 1;
            }
        }
        Ok(changes)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    fn shared() -> Arc<WikiLearnService<FakeWikiRepo, FakeChapterFactsRepo>> {
        Arc::new(service(FakeWikiRepo::default()))
    }

    const TEXT: (&str, &str) = ("林动 来到 道宗。", "Lâm Động đến Đạo Tông.");

    #[tokio::test]
    async fn learns_a_chapter_through_tool_calls_once() {
        let s = shared();
        let llm = Arc::new(FakeChat::new(vec![
            FakeChat::tool_call("wiki_search", json!({ "query": "林动" })),
            FakeChat::tool_calls(&[
                (
                    "wiki_upsert",
                    json!({ "name": "林动", "kind": "character", "translated": "Lâm Động" }),
                ),
                (
                    "wiki_upsert",
                    json!({ "name": "道宗", "kind": "faction", "translated": "Đạo Tông" }),
                ),
                (
                    "wiki_relate",
                    json!({ "from": "林动", "to": "道宗", "relation": "đệ tử của" }),
                ),
                (
                    "wiki_relate",
                    json!({ "from": "林动", "to": "nobody", "relation": "x" }),
                ),
            ]),
            json!("DONE"),
        ]));
        let n = s
            .learn_chapter(llm.clone(), 1, 10, "vi", "", TEXT)
            .await
            .unwrap();
        assert_eq!(n, 3);
        let lin = s.repo.entry_by_name(1, "林动").await.unwrap().unwrap().0;
        assert_eq!(
            (lin.names["vi"].as_str(), lin.first_chapter),
            ("Lâm Động", Some(10))
        );
        assert_eq!(s.repo.relations(1).await.unwrap()[0].kind, "disciple_of");
        let last = llm.calls().pop().unwrap();
        let tools: Vec<_> = last
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == "tool")
            .collect();
        assert_eq!(tools.len(), 5);
        assert!(tools[4]["content"]
            .as_str()
            .unwrap()
            .contains("wiki_upsert first"));
        assert_eq!(s.facts.learnt_chapters(), vec![10]);
        let again = Arc::new(FakeChat::new(vec![]));
        assert_eq!(
            s.learn_chapter(again, 1, 10, "vi", "", TEXT).await.unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn a_model_without_tools_answers_in_json() {
        let s = shared();
        let llm = Arc::new(FnChat::new(|_, _| {
            Ok(r#"{"entries":[{"name":"林动","kind":"character"},{"name":"道宗","kind":"faction"}],"relations":[{"from":"林动","to":"道宗","relation":"disciple_of"}]}"#.into())
        }));
        let n = s.learn_chapter(llm, 1, 3, "vi", "", TEXT).await.unwrap();
        assert_eq!(n, 3);
        assert_eq!(s.facts.learnt_chapters(), vec![3]);
    }

    #[tokio::test]
    async fn a_translated_chapter_uses_its_found_facts_and_skips_a_book_that_does_not_learn() {
        let s = shared();
        let llm = Arc::new(FakeChat::new(vec![]));
        let found = [r#"{"entries":[{"name":"林动","kind":"character"}]}"#.to_string()];
        let n = s
            .learn_translated(llm.clone(), 1, 2, "vi", "", TEXT, &found)
            .await
            .unwrap();
        assert_eq!((n, llm.calls().len()), (1, 0));
        s.repo.set_auto(1, false).await.unwrap();
        let n = s
            .learn_translated(llm, 1, 4, "vi", "", TEXT, &[])
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn a_part_keeps_a_names_first_translation() {
        let s = shared();
        let part = |vi: &str| {
            format!(r#"{{"entries":[{{"name":"林动","kind":"character","translated":"{vi}"}}]}}"#)
        };
        assert_eq!(s.learn_part(1, 1, &part("Lâm Động")).await.unwrap(), 1);
        s.learn_part(1, 2, &part("Lâm Đông")).await.unwrap();
        assert_eq!(only(&s).await.names["vi"], "Lâm Động");
        s.repo.set_auto(1, false).await.unwrap();
        assert_eq!(s.learn_part(1, 3, &part("x")).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn keeps_found_facts_and_settles_a_name_written_two_ways() {
        let s = WikiLearnService::new(FakeWikiRepo::default(), FakeChapterFactsRepo::default());
        let first =
            r#"{"entries": [{"name": "地魔", "kind": "character", "translated": "Địa Ma"}]}"#;
        let other =
            r#"{"entries": [{"name": "地魔", "kind": "character", "translated": "Quỷ Đất"}]}"#;
        assert_eq!(s.learn_part(1, 3, first).await.unwrap(), 1);
        s.learn_part(1, 3, other).await.unwrap();
        assert_eq!(s.entries(1).await.unwrap()[0].names["vi"], "Địa Ma");
        let pairs = s.settled_names(1, &[other.to_string()]).await.unwrap();
        assert_eq!(pairs, vec![("Quỷ Đất".to_string(), "Địa Ma".to_string())]);
        assert!(s
            .settled_names(1, &[first.to_string()])
            .await
            .unwrap()
            .is_empty());

        // Written as another entry's own name: that is the other one, left alone.
        let ruin =
            r#"{"entries": [{"name": "林冬", "kind": "character", "translated": "Lâm Đông"}]}"#;
        let mixed =
            r#"{"entries": [{"name": "林东", "kind": "character", "translated": "Lâm Đông"}]}"#;
        s.learn_part(1, 3, ruin).await.unwrap();
        s.learn_part(
            1,
            3,
            r#"{"entries": [{"name": "林东", "kind": "character", "translated": "Lâm Đồng"}]}"#,
        )
        .await
        .unwrap();
        assert!(s
            .settled_names(1, &[mixed.to_string()])
            .await
            .unwrap()
            .is_empty());

        s.keep_found(3, &[]).await.unwrap();
        assert!(s.facts.kept(1).await.unwrap().is_empty());
        s.keep_found(3, &[first.to_string()]).await.unwrap();
        assert_eq!(
            s.facts.kept(1).await.unwrap()[0].found,
            vec![first.to_string()]
        );
    }
}
