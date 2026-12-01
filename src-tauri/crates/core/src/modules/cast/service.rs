use super::facts::{known, parse};
use super::{Cast, CastAddress, CastPerson, CastRepo};
use crate::shared::{now_ms, AppError};

/// Keeps the cast the translation requests find and gives it back to later chapters.
pub struct CastService<R: CastRepo> {
    repo: R,
}

impl<R: CastRepo> CastService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// Keeps who the characters of a chapter are and how they address each other, as
    /// the translation into `lang` found them. A later chapter's words replace an
    /// earlier one's; what a part leaves out stays as it was. Returns the rows written.
    pub async fn keep(
        &self,
        novel_id: i64,
        chapter_id: i64,
        lang: &str,
        found: &[String],
    ) -> Result<usize, AppError> {
        let chapter = self.repo.chapter_number(chapter_id).await?;
        let now = now_ms();
        let mut n = 0;
        for facts in found.iter().filter_map(|f| parse(f)) {
            for p in facts.people {
                let person = CastPerson {
                    name: p.name.trim().into(),
                    gender: known(&p.gender).into(),
                    age: known(&p.age).into(),
                };
                if person.name.is_empty() {
                    continue;
                }
                n += self
                    .repo
                    .keep_person(novel_id, &person, chapter, now)
                    .await?;
            }
            for a in facts.address {
                let (from, to) = (a.from.trim(), a.to.trim());
                if from.is_empty() || to.is_empty() || from == to {
                    continue;
                }
                let raw = CastAddress {
                    from: from.into(),
                    to: to.into(),
                    self_term: known(&a.self_raw).into(),
                    other_term: known(&a.calls_raw).into(),
                    tone: known(&a.tone).into(),
                };
                n += self
                    .repo
                    .keep_address(novel_id, None, &raw, chapter, now)
                    .await?;
                let done = CastAddress {
                    self_term: known(&a.self_term).into(),
                    other_term: known(&a.calls).into(),
                    tone: String::new(),
                    ..raw
                };
                if done.self_term.is_empty() && done.other_term.is_empty() {
                    continue;
                }
                let lang = Some(lang);
                n += self
                    .repo
                    .keep_address(novel_id, lang, &done, chapter, now)
                    .await?;
            }
        }
        Ok(n)
    }

    /// The cast of a book that chapter `text` (its original text) names, with the words
    /// the translation into `lang` used before. Picked by the raw names.
    pub async fn load(&self, novel_id: i64, text: &str, lang: &str) -> Result<Cast, AppError> {
        let people = self.repo.people(novel_id).await?;
        let people = people
            .into_iter()
            .map(|p| (p.name, p.gender, p.age))
            .collect();
        let pairs = self.repo.pairs(novel_id, lang).await?;
        Ok(Cast::named(people, pairs, text, lang == "vi"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeCastRepo;

    fn found() -> Vec<String> {
        vec![
            r#"{"entries": [], "people": [{"name": "林动", "gender": "male", "age": "young adult"},
                {"name": "青竹", "gender": "female", "age": "unknown"}],
              "address": [{"from": "林动", "to": "青竹", "self_raw": "我", "calls_raw": "你",
                "self": "ta", "calls": "nàng", "tone": "intimate"}]}"#
                .to_string(),
            "not json".to_string(),
        ]
    }

    async fn context(s: &CastService<FakeCastRepo>, text: &str, lang: &str) -> String {
        s.load(1, text, lang).await.unwrap().prompt(text)
    }

    #[tokio::test]
    async fn keeps_the_cast_raw_and_translated_and_puts_it_back_in_prompts() {
        let s = CastService::new(FakeCastRepo::default().with_chapters(&[(10, 1), (11, 2)]));
        // Two people, the raw pair and its Vietnamese words.
        assert_eq!(s.keep(1, 11, "vi", &found()).await.unwrap(), 4);
        // An earlier chapter does not undo what a later one found.
        let earlier = vec![
            r#"{"address": [{"from": "林动", "to": "青竹", "self_raw": "在下", "self": "tại hạ"}]}"#
                .to_string(),
        ];
        assert_eq!(s.keep(1, 10, "vi", &earlier).await.unwrap(), 0);
        let vi = context(&s, "林动看着青竹。", "vi").await;
        assert!(vi.contains("- 林动: nam, thanh niên") && vi.contains("- 青竹: nữ"));
        assert!(vi.contains("- 林动 → 青竹: 我 → ta; 你 → nàng; thân mật"));
        assert!(context(&s, "Nobody here.", "vi").await.is_empty());
        // Another language: the raw words, not the Vietnamese ones.
        let en = context(&s, "林动看着青竹。", "en").await;
        assert!(en.contains("- 林动 → 青竹: 我; 你; intimate"));
    }
}
