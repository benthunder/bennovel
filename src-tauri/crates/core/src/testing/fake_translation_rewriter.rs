use crate::modules::replace_rules::Rule;
use crate::modules::wiki::TranslationRewriter;
use crate::shared::AppError;
use std::sync::Mutex;

/// Records each `rewrite` as (novel_id, rules); reports one change per rule.
#[derive(Default)]
pub struct FakeTranslationRewriter {
    calls: Mutex<Vec<(i64, Vec<Rule>)>>,
}

impl FakeTranslationRewriter {
    pub fn calls(&self) -> Vec<(i64, Vec<Rule>)> {
        self.calls.lock().unwrap().clone()
    }
}

impl TranslationRewriter for FakeTranslationRewriter {
    async fn rewrite(&self, novel_id: i64, rules: &[Rule]) -> Result<usize, AppError> {
        self.calls.lock().unwrap().push((novel_id, rules.to_vec()));
        Ok(rules.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn records_calls() {
        let r = FakeTranslationRewriter::default();
        let rule = Rule {
            find: "a".into(),
            replace: "b".into(),
        };
        assert_eq!(r.rewrite(1, std::slice::from_ref(&rule)).await.unwrap(), 1);
        assert_eq!(r.calls(), vec![(1, vec![rule])]);
    }
}
