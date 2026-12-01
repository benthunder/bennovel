use super::*;

impl<R, F, N, T> WikiMergeService<R, F, N, T>
where
    R: WikiRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    /// What the book knows about its entries, for the smart merge AI.
    pub async fn records(&self, novel_id: i64) -> Result<MergeRecords, AppError> {
        load_records(&self.repo, &self.facts, novel_id).await
    }

    /// The AI's groups for one entry: the entry, the candidates found on the device and
    /// the closest names of its kind go in one request. Groups set aside are left out.
    pub async fn ai_for_entry(
        &self,
        llm: Arc<dyn Chat>,
        novel_id: i64,
        uid: &str,
    ) -> Result<Vec<MergeGroup>, AppError> {
        let rec = self.records(novel_id).await?;
        let local = self.for_entry(novel_id, uid).await?;
        let block = merge_groups::entry_block(&rec, uid, &local);
        let skips = self.repo.skips(novel_id).await?;
        Ok(ask_block(llm, &rec, &block, true)
            .await?
            .iter()
            .filter_map(|a| merge_groups::build(&rec, a))
            .filter(|g| !skips.contains(&g.key()))
            .collect())
    }

    /// Applies what the user kept from smart merge: the pairs, then the AI groups, sharing
    /// where each merged entry went; the names table follows.
    pub async fn apply_kept(
        &self,
        novel_id: i64,
        picks: &[MergePick],
        groups: &[MergeGroupPick],
    ) -> Result<MergeApplied, AppError> {
        let mut moved = HashMap::new();
        let mut done = self.apply(novel_id, picks, &mut moved).await?;
        done.add(&self.apply_groups(novel_id, groups, &mut moved).await?);
        self.names.reindex(novel_id, WIKI_LANG).await?;
        Ok(done)
    }

    /// Applies the AI groups the user kept, after the pairs (`apply`) already merged:
    /// each group's entries go into the kept one (following earlier merges), it takes
    /// the final name and the right original name, and its old names are written over
    /// in the translations.
    pub async fn apply_groups(
        &self,
        novel_id: i64,
        picks: &[MergeGroupPick],
        moved: &mut HashMap<String, String>,
    ) -> Result<MergeApplied, AppError> {
        let mut done = MergeApplied::default();
        for g in picks {
            let (name, raw) = (g.name.trim(), g.raw.trim());
            let rec = self.records(novel_id).await?;
            let mut into_uid = follow(moved, &g.into_uid);
            if name.is_empty() || rec.get(&into_uid).is_none() {
                continue;
            }
            let mut from: Vec<String> = Vec::new();
            for f in &g.from_uids {
                let f = follow(moved, f);
                if f != into_uid && rec.get(&f).is_some() && !from.contains(&f) {
                    from.push(f);
                }
            }
            // The member already named with the right original name is the one kept: a
            // merged entry's row keeps its name, so no other could take it after.
            let named_right =
                |f: &String| !raw.is_empty() && rec.get(f).is_some_and(|e| e.name.trim() == raw);
            if let Some(at) = from.iter().position(named_right) {
                let old = std::mem::replace(&mut into_uid, from.remove(at));
                from.push(old);
            }
            let Some(into) = rec.get(&into_uid) else {
                continue;
            };
            let members: Vec<&WikiEntry> = from.iter().filter_map(|f| rec.get(f)).collect();
            let rules = rec.rules(&members, into, name);
            let mut kept = into.clone();
            for f in &from {
                kept = self.merge(f, &into_uid, true).await?;
                moved.insert(f.clone(), into_uid.clone());
                done.merged += 1;
            }
            let fix = !raw.is_empty()
                && raw != kept.name.trim()
                && self.take_name(novel_id, raw, &into_uid).await?;
            let renamed = kept.shown() != name;
            if renamed || fix {
                let mut names = kept.names.clone();
                names.insert(WIKI_LANG.to_string(), name.to_string());
                let mut aliases = kept.aliases.clone();
                // The wrong name stays as an alias: a chapter that writes it again finds
                // this entry instead of making a new one.
                if fix {
                    aliases.push(kept.name.clone());
                }
                let input = WikiEntryInput {
                    uid: Some(kept.uid.clone()),
                    kind: kept.kind.clone(),
                    name: if fix {
                        raw.to_string()
                    } else {
                        kept.name.clone()
                    },
                    names,
                    aliases,
                    summaries: kept.summaries.clone(),
                    rank: kept.rank,
                    meta: kept.meta.clone(),
                };
                store_user_entry(&self.repo, novel_id, input).await?;
                done.renamed += usize::from(renamed);
                done.fixed += usize::from(fix);
            }
            done.rules += self.rewriter.rewrite(novel_id, &rules).await?;
        }
        Ok(done)
    }

    /// Whether entry `uid` can take original name `raw`: no other live entry has it. A
    /// removed or merged row holding it lets it go, else the fix never happens and the
    /// group is suggested again each time.
    async fn take_name(&self, novel_id: i64, raw: &str, uid: &str) -> Result<bool, AppError> {
        match self.repo.name_holder(novel_id, raw, uid).await? {
            None => Ok(true),
            Some((_, false)) => Ok(false),
            Some((holder, true)) => {
                self.repo.free_name(&holder, now_ms()).await?;
                Ok(true)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    fn group(into: &str, from: &[&str], name: &str, raw: &str) -> MergeGroupPick {
        MergeGroupPick {
            into_uid: into.into(),
            from_uids: from.iter().map(|f| f.to_string()).collect(),
            name: name.into(),
            raw: raw.into(),
        }
    }

    #[tokio::test]
    async fn a_group_merges_takes_the_final_name_and_rewrites_old_names() {
        let s = service(pair());
        let done = s
            .apply_groups(
                1,
                &[group("b", &["a"], "Tuyết Huy Mới", "")],
                &mut HashMap::new(),
            )
            .await
            .unwrap();
        assert_eq!((done.merged, done.renamed, done.fixed), (1, 1, 0));
        let (_, kept) = s.repo.entry("b").await.unwrap().unwrap();
        assert_eq!(kept.shown(), "Tuyết Huy Mới");
        assert_eq!(kept.source, "user");
        let finds: Vec<String> = s.rewriter.calls()[0]
            .1
            .iter()
            .map(|r| r.find.clone())
            .collect();
        assert!(finds.contains(&"Tuyết Hui".to_string()), "{finds:?}");
    }

    #[tokio::test]
    async fn the_member_with_the_right_original_name_is_kept() {
        let s = service(
            FakeWikiRepo::default()
                .with(entry("a", "Chích Minh", "Chích Minh", None))
                .with(entry("b", "Cheok Myeong", "Chích Minh", None)),
        );
        let done = s
            .apply_groups(
                1,
                &[group("a", &["b"], "Chích Minh", "Cheok Myeong")],
                &mut HashMap::new(),
            )
            .await
            .unwrap();
        assert_eq!(done.merged, 1);
        let live = s.repo.entries(1).await.unwrap();
        assert_eq!(live.len(), 1);
        assert_eq!(
            (live[0].uid.as_str(), live[0].name.as_str()),
            ("b", "Cheok Myeong")
        );
        assert!(live[0].aliases.contains(&"Chích Minh".to_string()));
    }

    #[tokio::test]
    async fn an_entry_alone_takes_its_right_original_name() {
        let s = service(pair());
        let done = s
            .apply_groups(1, &[group("c", &[], "Mặc", "Muk")], &mut HashMap::new())
            .await
            .unwrap();
        assert_eq!((done.fixed, done.renamed), (1, 0));
        let (_, e) = s.repo.entry("c").await.unwrap().unwrap();
        assert_eq!(
            (e.name.as_str(), e.aliases.clone()),
            ("Muk", vec!["Mo".to_string()])
        );
    }

    #[tokio::test]
    async fn a_removed_rows_name_is_freed_and_a_live_ones_is_not_taken() {
        let s = service(pair());
        s.merge("a", "b", true).await.unwrap();
        let done = s
            .apply_groups(
                1,
                &[group("c", &[], "Mặc", "Seol-Hwi")],
                &mut HashMap::new(),
            )
            .await
            .unwrap();
        assert_eq!(done.fixed, 1);
        let (_, a) = s.repo.entry("a").await.unwrap().unwrap();
        assert_eq!(a.name, "Seol-Hwi #a");
        let done = s
            .apply_groups(
                1,
                &[group("c", &[], "Mặc", "Seol Hwi")],
                &mut HashMap::new(),
            )
            .await
            .unwrap();
        assert_eq!((done.fixed, done.renamed), (0, 0));
    }

    #[tokio::test]
    async fn kept_pairs_and_groups_share_the_moves_and_reindex() {
        let s = service(pair());
        let pick = MergePick {
            from_uid: "a".into(),
            into_uid: "b".into(),
        };
        let done = s
            .apply_kept(1, &[pick], &[group("a", &["c"], "Tuyết Huy", "")])
            .await
            .unwrap();
        assert_eq!(done.merged, 2);
        assert_eq!(s.repo.entries(1).await.unwrap()[0].uid, "b");
        assert_eq!(s.names.calls(), vec![(1, "vi".to_string())]);
    }

    #[tokio::test]
    async fn the_ai_groups_for_an_entry_leave_out_set_aside_ones() {
        let s = service(pair());
        let reply = r#"{"groups":[{"ids":[1,2],"keep":1,"name":"Tuyết Huy Mới","why":"một"}]}"#;
        let llm = Arc::new(crate::testing::FakeChat::new(vec![
            reply.into(),
            reply.into(),
        ]));
        let groups = s.ai_for_entry(llm.clone(), 1, "a").await.unwrap();
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!(groups[0].into.uid, "a");
        assert_eq!(groups[0].name, "Tuyết Huy Mới");
        s.repo.add_skip(1, &groups[0].key(), 1).await.unwrap();
        assert!(s.ai_for_entry(llm, 1, "a").await.unwrap().is_empty());
    }
}
