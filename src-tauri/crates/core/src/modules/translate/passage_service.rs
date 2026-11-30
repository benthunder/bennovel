use super::flows::{passage_flow, PassageState, STATE};
use super::langs::{check_rewrite, check_target};
use super::reply_text::{context_of, IMAGE_MARK};
use super::{
    BookMemory, Passage, PassageRequest, TranslateSettingsRepo, TranslateSettingsService,
    TranslationRepo,
};
use crate::ai_kit::{AiError, Chat, FlowCtx};
use crate::shared::AppError;
use serde_json::Value;
use std::sync::Arc;

/// Translates the paragraphs the reader selected, at once, with the prompt a chapter
/// gets and the paragraph before them as context. The original is always what is sent,
/// even when the reader shows the AI text. When the chapter has a published AI text in
/// that language and style, the new paragraphs replace those at their positions.
pub struct PassageService<T, S: TranslateSettingsRepo, M> {
    texts: Arc<T>,
    settings: TranslateSettingsService<S>,
    memory: Arc<M>,
}

impl<T, S, M> PassageService<T, S, M>
where
    T: TranslationRepo + 'static,
    S: TranslateSettingsRepo,
    M: BookMemory + 'static,
{
    pub fn new(texts: T, settings: S, memory: M) -> Self {
        Self {
            texts: Arc::new(texts),
            settings: TranslateSettingsService::new(settings),
            memory: Arc::new(memory),
        }
    }

    pub async fn run(&self, llm: Arc<dyn Chat>, req: PassageRequest) -> Result<Passage, AppError> {
        let state = self.load(req).await?;
        let flow = passage_flow(self.texts.clone(), self.memory.clone(), llm);
        let value = serde_json::to_value(&state).map_err(|e| AppError::Other(e.to_string()))?;
        let mut ctx = FlowCtx::new().with(STATE, value);
        flow.run(&mut ctx).await?;
        let out: PassageState = serde_json::from_value(ctx.get(STATE).cloned().unwrap_or_default())
            .map_err(|e| AppError::Other(e.to_string()))?;
        if out.out.is_empty() {
            return Err(AiError::Other("passage flow did not finish".into()).into());
        }
        Ok(Passage {
            positions: out.positions,
            paragraphs: out.out,
            saved: out.saved,
        })
    }

    /// The selected text blocks of the original with their positions, the paragraph
    /// before them, the glossary and the book's prefs.
    async fn load(&self, req: PassageRequest) -> Result<PassageState, AppError> {
        check_target(&req.lang, &req.style)?;
        let raw = self
            .texts
            .source(req.chapter_id)
            .await?
            .ok_or_else(|| AiError::Other("chapter has no text".into()))?
            .blocks;
        // The reader's list → positions: the AI text's rows skip the blocks it has none for.
        let shown: Vec<i64> = match req.from_ai {
            true => {
                self.texts
                    .positions(req.chapter_id, &req.lang, &req.style)
                    .await?
            }
            false => raw.iter().map(|(at, _)| *at).collect(),
        };
        let mut positions: Vec<i64> = req
            .shown
            .iter()
            .filter_map(|&k| shown.get(k).copied())
            .collect();
        positions.sort_unstable();
        positions.dedup();
        let is_text = |p: &str| !p.starts_with(IMAGE_MARK) && !p.trim().is_empty();
        // Text blocks only: a picture stays as it is.
        let picked: Vec<&(i64, String)> = raw
            .iter()
            .filter(|(at, p)| positions.contains(at) && is_text(p))
            .collect();
        let Some(first) = picked.first().map(|(at, _)| *at) else {
            return Err(AiError::Other("nothing to translate".into()).into());
        };
        // Told from the whole chapter: a short selection says too little of its language.
        let whole: Vec<&str> = raw
            .iter()
            .filter(|(_, p)| !p.starts_with(IMAGE_MARK))
            .map(|(_, p)| p.as_str())
            .collect();
        check_rewrite(&req.lang, &whole.join("\n\n"))?;
        let before = raw
            .iter()
            .take_while(|(at, _)| *at < first)
            .filter(|(_, p)| is_text(p))
            .last()
            .map(|(_, p)| context_of(p));
        let terms = match req.glossary {
            true => self.texts.glossary(req.novel_id, &req.lang).await?,
            false => Vec::new(),
        };
        let prefs = self.settings.prefs(req.novel_id).await?;
        Ok(PassageState {
            positions: picked.iter().map(|(at, _)| *at).collect(),
            paras: picked.iter().map(|(_, p)| p.clone()).collect(),
            req,
            before,
            terms,
            genre: prefs.genre,
            instructions: prefs.instructions,
            notes: Value::Null,
            out: Vec::new(),
            saved: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::translate::PublishedText;
    use crate::testing::{FakeBookMemory, FakeTranslateSettingsRepo, FakeTranslationRepo, FnChat};

    type Service = PassageService<FakeTranslationRepo, FakeTranslateSettingsRepo, FakeBookMemory>;

    fn service(texts: FakeTranslationRepo) -> Service {
        PassageService::new(
            texts,
            FakeTranslateSettingsRepo::default(),
            FakeBookMemory::default(),
        )
    }

    fn texts() -> FakeTranslationRepo {
        FakeTranslationRepo::default()
            .with_chapters(&[7])
            .with_source(
                7,
                "T",
                &["Lin came.", "\u{FFFC}img", "Lin sat.", "Lin left."],
            )
    }

    fn req(shown: Vec<usize>) -> PassageRequest {
        PassageRequest {
            novel_id: 1,
            chapter_id: 7,
            lang: "vi".into(),
            style: "natural".into(),
            glossary: false,
            shown,
            from_ai: false,
        }
    }

    /// Translates each paragraph as "[vi] …" and records the system prompts.
    fn llm() -> Arc<FnChat> {
        Arc::new(FnChat::new(|_, user| {
            let text: Vec<String> = user.split("\n\n").map(|p| format!("[vi] {p}")).collect();
            Ok(text.join("\n\n"))
        }))
    }

    #[tokio::test]
    async fn translates_the_selected_text_blocks_with_the_one_before_as_context() {
        let chat = llm();
        let out = service(texts())
            .run(chat.clone(), req(vec![1, 2, 3]))
            .await
            .unwrap();
        // The picture is left out; nothing published, so nothing saved.
        assert_eq!(out.positions, vec![2, 3]);
        assert_eq!(out.paragraphs, vec!["[vi] Lin sat.", "[vi] Lin left."]);
        assert!(!out.saved);
        assert_eq!(chat.calls(), vec!["Lin sat.\n\nLin left."]);
    }

    #[tokio::test]
    async fn a_published_text_gets_the_new_paragraphs() {
        let published = PublishedText {
            title: "T".into(),
            paragraphs: vec!["a".into(), "b".into(), "c".into(), "d".into()],
            model: None,
            source_lang: String::new(),
        };
        let s = service(texts().with_published(7, "vi", "natural", published));
        let mut r = req(vec![3]);
        r.from_ai = true;
        let out = s.run(llm(), r).await.unwrap();
        assert!(out.saved);
        let text = s
            .texts
            .published(7, "vi", "natural")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(text.paragraphs[3], "[vi] Lin left.");
    }

    #[tokio::test]
    async fn a_picture_alone_is_nothing_to_translate() {
        let err = service(texts()).run(llm(), req(vec![1])).await.unwrap_err();
        assert!(err.to_string().ends_with("nothing to translate"));
    }
}
