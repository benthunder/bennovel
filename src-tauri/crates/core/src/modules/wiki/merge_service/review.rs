use super::*;

impl<R, F, N, T> WikiMergeService<R, F, N, T>
where
    R: WikiRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    /// The book's live entries that look like one, for the user to review.
    pub async fn suggest(&self, novel_id: i64) -> Result<Vec<MergeSuggestion>, AppError> {
        let all = self.repo.entries(novel_id).await?;
        let skips = self.repo.skips(novel_id).await?;
        Ok(merge_sets::suggest(&all, &skips))
    }

    /// Smart merge for one entry: the original names translated as its name, and the
    /// entries that look like it.
    pub async fn for_entry(&self, novel_id: i64, uid: &str) -> Result<EntryMerge, AppError> {
        load_entry_merge(&self.repo, &self.facts, novel_id, uid).await
    }

    /// The user allowed the merge found for an entry (`for_entry`): every entry of
    /// `from_uids` goes into `into_uid`, and the original names `raws` with no entry of
    /// their own become its aliases, their spellings written over with its name.
    pub async fn allow(
        &self,
        novel_id: i64,
        into_uid: &str,
        from_uids: &[String],
        raws: &[RawName],
    ) -> Result<AllowedMerge, AppError> {
        let picks: Vec<MergePick> = from_uids
            .iter()
            .filter(|u| u.as_str() != into_uid)
            .map(|u| MergePick {
                from_uid: u.clone(),
                into_uid: into_uid.to_string(),
            })
            .collect();
        let mut applied = self.apply(novel_id, &picks, &mut HashMap::new()).await?;
        let all = self.repo.entries(novel_id).await?;
        let into = all
            .iter()
            .find(|e| e.uid == into_uid)
            .cloned()
            .ok_or_else(|| invalid("wiki-entry-missing"))?;
        let to = into.shown().to_string();
        let taken = |name: &str| {
            all.iter().any(|o| {
                o.uid != into.uid
                    && (o.name.trim() == name || o.aliases.iter().any(|a| a.trim() == name))
            })
        };
        let mut aliases = into.aliases.clone();
        let mut rules: Vec<Rule> = Vec::new();
        let mut adopted = 0;
        for r in raws {
            let raw = r.raw.trim();
            if raw.is_empty() || taken(raw) {
                continue;
            }
            if raw != into.name.trim() && !aliases.iter().any(|a| a.trim() == raw) {
                aliases.push(raw.to_string());
                adopted += 1;
            }
            let tr = r.translated.trim();
            let other_name = all.iter().any(|o| o.uid != into.uid && o.shown() == tr);
            if !other_name
                && safe_find(tr, &to)
                && rule_ok(tr, &to)
                && !rules.iter().any(|x| x.find == tr)
            {
                rules.push(Rule {
                    find: tr.to_string(),
                    replace: to.clone(),
                });
            }
        }
        let entry = match aliases != into.aliases {
            true => {
                let input = WikiEntryInput {
                    uid: Some(into.uid.clone()),
                    kind: into.kind.clone(),
                    name: into.name.clone(),
                    names: into.names.clone(),
                    aliases,
                    summaries: into.summaries.clone(),
                    rank: into.rank,
                    meta: into.meta.clone(),
                };
                store_user_entry(&self.repo, novel_id, input).await?
            }
            false => into,
        };
        applied.rules += self.rewriter.rewrite(novel_id, &rules).await?;
        self.names.reindex(novel_id, WIKI_LANG).await?;
        Ok(AllowedMerge {
            entry,
            applied,
            adopted,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    #[tokio::test]
    async fn allowing_merges_the_set_and_adopts_loose_names() {
        let s = service(pair());
        let raw = RawName {
            raw: "Seolhwi".into(),
            translated: "Tuyết Hwi".into(),
            ..Default::default()
        };
        let done = s
            .allow(1, "b", &["a".into(), "b".into()], &[raw])
            .await
            .unwrap();
        assert_eq!((done.applied.merged, done.adopted), (1, 1));
        assert_eq!(done.entry.aliases, vec!["Seol-Hwi", "Seolhwi"]);
        assert_eq!(done.entry.source, "user");
        let finds: Vec<String> = s
            .rewriter
            .calls()
            .iter()
            .flat_map(|c| c.1.iter().map(|r| r.find.clone()))
            .collect();
        assert!(finds.contains(&"Tuyết Hwi".to_string()));
    }

    #[tokio::test]
    async fn for_entry_lists_names_the_chapters_wrote() {
        let facts = FakeChapterFactsRepo::default().with_facts(
            2,
            "vi",
            &[r#"{"entries":[{"name":"Seol Hwi","translated":"Tuyết Huy"}]}"#],
        );
        let s = WikiMergeService::new(
            pair(),
            facts,
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let m = s.for_entry(1, "b").await.unwrap();
        let raw = m.raws.iter().find(|r| r.chapters == vec![2]).unwrap();
        assert_eq!((raw.raw.as_str(), raw.exact), ("Seol Hwi", true));
        assert!(!s.suggest(1).await.unwrap().is_empty());
    }
}
