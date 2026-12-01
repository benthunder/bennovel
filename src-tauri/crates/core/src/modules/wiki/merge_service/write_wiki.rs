use super::*;

impl<R, F, N, T> WikiMergeService<R, F, N, T>
where
    R: WikiRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    /// Writes the wiki into the book's translations: for each entry, the other ways the
    /// chapters wrote it become its Vietnamese name. A spelling two entries claim is left
    /// as it is. Returns the paragraphs and titles changed.
    pub async fn apply_wiki(&self, novel_id: i64) -> Result<usize, AppError> {
        let rec = self.records(novel_id).await?;
        let mut to: HashMap<String, Option<String>> = HashMap::new();
        for e in &rec.all {
            let name = e.shown().trim();
            if name.is_empty() || name == e.name.trim() {
                continue;
            }
            for r in rec.rules(&[], e, name) {
                to.entry(r.find)
                    .and_modify(|t| {
                        if t.as_deref() != Some(r.replace.as_str()) {
                            *t = None;
                        }
                    })
                    .or_insert(Some(r.replace));
            }
        }
        let rules: Vec<Rule> = to
            .into_iter()
            .filter_map(|(find, replace)| replace.map(|replace| Rule { find, replace }))
            .collect();
        self.rewriter.rewrite(novel_id, &rules).await
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    #[tokio::test]
    async fn applying_the_wiki_rewrites_each_entrys_other_spellings() {
        let facts = FakeChapterFactsRepo::default().with_facts(
            2,
            "vi",
            &[r#"{"entries":[{"name":"Seol-Hwi","translated":"Tuyết Hy"},{"name":"Seol Hwi","translated":"Tuyết Hy"}]}"#],
        );
        let s = WikiMergeService::new(
            pair(),
            facts,
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        s.apply_wiki(1).await.unwrap();
        let rules = s.rewriter.calls().remove(0).1;
        let to = |find: &str| {
            rules
                .iter()
                .find(|r| r.find == find)
                .map(|r| r.replace.clone())
        };
        assert_eq!(to("Seol-Hwi"), Some("Tuyết Hui".into()));
        assert_eq!(to("Seol Hwi"), Some("Tuyết Huy".into()));
        // Two entries claim "Tuyết Hy": it is left as it is.
        assert_eq!(to("Tuyết Hy"), None);
    }
}
