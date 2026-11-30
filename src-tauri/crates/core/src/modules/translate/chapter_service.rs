use super::flows::{chapter_flow, ChapterDeps, ChapterState, STATE};
use super::langs::{check_rewrite, check_target};
use super::reply_text::split_paragraphs;
use super::{
    BookMemory, ChapterHooks, ChapterRequest, Mode, PartCacheRepo, TranslateSettingsRepo,
    TranslateSettingsService, Translated, TranslationRepo,
};
use crate::ai_kit::{AiError, Chat, FlowCtx};
use crate::shared::AppError;
use serde_json::Value;
use std::sync::Arc;

/// Translates (or rewrites) one chapter with the user's LLM and publishes it.
pub struct ChapterService<T, P, S: TranslateSettingsRepo, M> {
    texts: Arc<T>,
    parts: Arc<P>,
    settings: TranslateSettingsService<S>,
    memory: Arc<M>,
}

impl<T, P, S, M> ChapterService<T, P, S, M>
where
    T: TranslationRepo + 'static,
    P: PartCacheRepo + 'static,
    S: TranslateSettingsRepo,
    M: BookMemory + 'static,
{
    pub fn new(texts: T, parts: P, settings: S, memory: M) -> Self {
        Self {
            texts: Arc::new(texts),
            parts: Arc::new(parts),
            settings: TranslateSettingsService::new(settings),
            memory: Arc::new(memory),
        }
    }

    /// Runs the chapter flow, reporting and learning the wiki as `hooks` say.
    pub async fn run(
        &self,
        llm: Arc<dyn Chat>,
        req: ChapterRequest,
        hooks: ChapterHooks,
    ) -> Result<Translated, AppError> {
        let state = self.load(req).await?;
        let model = llm.model().to_string();
        let flow = chapter_flow(ChapterDeps {
            texts: self.texts.clone(),
            parts: self.parts.clone(),
            memory: self.memory.clone(),
            llm,
            hooks,
        });
        let mut ctx = FlowCtx::new().with(STATE, to_value(&state)?);
        flow.run(&mut ctx).await?;
        let out: ChapterState = serde_json::from_value(ctx.get(STATE).cloned().unwrap_or_default())
            .map_err(|e| AppError::Other(e.to_string()))?;
        if out.out.is_empty() && !out.paragraphs.is_empty() {
            return Err(AiError::Other("translation flow did not finish".into()).into());
        }
        Ok(Translated {
            title: out.out_title,
            // `out` has a place for every block; the reader gets those with text.
            paragraphs: out.out.into_iter().filter(|p| !p.is_empty()).collect(),
            mode: out.mode.unwrap_or(Mode::Translate),
            model: Some(model),
        })
    }

    /// Whether the chapter already has its published AI text in the request's language
    /// and style.
    pub async fn is_published(&self, req: &ChapterRequest) -> Result<bool, AppError> {
        Ok(self
            .texts
            .published(req.chapter_id, &req.lang, &req.style)
            .await?
            .is_some())
    }

    /// The flow's state before it runs: the chapter's own text, the glossary, the
    /// book's prefs and how many parts go at once.
    async fn load(&self, req: ChapterRequest) -> Result<ChapterState, AppError> {
        check_target(&req.lang, &req.style)?;
        let source = self
            .texts
            .source(req.chapter_id)
            .await?
            .ok_or_else(|| AiError::Other("chapter has no text".into()))?;
        let blocks: Vec<&str> = source.blocks.iter().map(|(_, p)| p.as_str()).collect();
        let content = blocks.join("\n\n");
        check_rewrite(&req.lang, &content)?;
        let terms = match req.glossary {
            true => self.texts.glossary(req.novel_id, &req.lang).await?,
            false => Vec::new(),
        };
        let prefs = self.settings.prefs(req.novel_id).await?;
        let parallel = self.settings.parallel().await?.value;
        Ok(ChapterState {
            req,
            mode: None,
            terms,
            genre: prefs.genre,
            instructions: prefs.instructions,
            notes: Value::Null,
            title: source.title,
            paragraphs: split_paragraphs(&content),
            out_title: String::new(),
            out: Vec::new(),
            found: Vec::new(),
            parallel,
        })
    }
}

fn to_value(state: &ChapterState) -> Result<Value, AppError> {
    serde_json::to_value(state).map_err(|e| AppError::Other(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::translate::Stage;
    use crate::testing::{
        FakeBookMemory, FakePartCacheRepo, FakeTranslateSettingsRepo, FakeTranslationRepo, FnChat,
    };
    use std::sync::atomic::AtomicBool;
    use std::sync::Mutex;

    type Service = ChapterService<
        FakeTranslationRepo,
        FakePartCacheRepo,
        FakeTranslateSettingsRepo,
        FakeBookMemory,
    >;

    fn service(memory: FakeBookMemory) -> Service {
        let texts = FakeTranslationRepo::default()
            .with_chapters(&[7])
            .with_source(7, "Chapter 1", &["Lin came.", "\u{FFFC}img", "Lin left."]);
        ChapterService::new(
            texts,
            FakePartCacheRepo::default(),
            FakeTranslateSettingsRepo::default(),
            memory,
        )
    }

    fn req(lang: &str) -> ChapterRequest {
        ChapterRequest {
            novel_id: 1,
            chapter_id: 7,
            lang: lang.into(),
            style: "natural".into(),
            glossary: false,
        }
    }

    /// Translates each paragraph as "[vi] …"; the parts bring a fact.
    fn llm() -> Arc<FnChat> {
        Arc::new(FnChat::new(|_, user| {
            let text: Vec<String> = user.split("\n\n").map(|p| format!("[vi] {p}")).collect();
            Ok(format!(
                "{}\n<<<WIKI>>>\n{{\"entries\":[]}}",
                text.join("\n\n")
            ))
        }))
    }

    fn chat_model() -> String {
        llm().model().to_string()
    }

    #[tokio::test]
    async fn translates_publishes_and_learns_a_chapter() {
        let s = service(FakeBookMemory::default());
        let stages = Arc::new(Mutex::new(Vec::new()));
        let into = stages.clone();
        let hooks = ChapterHooks {
            stage: Some(Arc::new(move |st| into.lock().unwrap().push(st))),
            ..Default::default()
        };
        let out = s.run(llm(), req("vi"), hooks).await.unwrap();
        assert_eq!(
            out.paragraphs,
            vec!["[vi] Lin came.", "\u{FFFC}img", "[vi] Lin left."]
        );
        assert_eq!(out.title, "[vi] Chapter 1");
        assert_eq!(
            *stages.lock().unwrap(),
            vec![
                Stage::Detect,
                Stage::Recall,
                Stage::Translate,
                Stage::Save,
                Stage::Learn
            ]
        );
        assert_eq!(*s.memory.learnt.lock().unwrap(), 1);
        assert!(!s.memory.kept.lock().unwrap().is_empty());
        let saved = s.texts.published(7, "vi", "natural").await.unwrap();
        assert_eq!(saved.unwrap().model.as_deref(), Some(chat_model().as_str()));
        assert!(s.is_published(&req("vi")).await.unwrap());
        assert!(!s.is_published(&req("en")).await.unwrap());
    }

    #[tokio::test]
    async fn names_the_parts_wrote_their_own_way_are_settled() {
        let memory = FakeBookMemory {
            settled: vec![("Lin".into(), "Lâm".into())],
            ..Default::default()
        };
        let out = service(memory)
            .run(llm(), req("vi"), ChapterHooks::default())
            .await
            .unwrap();
        assert_eq!(out.paragraphs[0], "[vi] Lâm came.");
    }

    #[tokio::test]
    async fn facts_left_to_the_wiki_queue_are_not_learnt_here() {
        let s = service(FakeBookMemory::default());
        let hooks = ChapterHooks {
            learn_found_later: true,
            ..Default::default()
        };
        s.run(llm(), req("vi"), hooks).await.unwrap();
        assert_eq!(*s.memory.learnt.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn a_stopped_chapter_sends_nothing() {
        let s = service(FakeBookMemory::default());
        let chat = llm();
        let hooks = ChapterHooks {
            stop: Some(Arc::new(AtomicBool::new(true))),
            ..Default::default()
        };
        let err = s.run(chat.clone(), req("vi"), hooks).await.unwrap_err();
        assert!(matches!(err, AppError::Ai(AiError::Stopped)));
        assert!(chat.calls().is_empty());
    }

    #[tokio::test]
    async fn a_chapter_without_text_fails() {
        let mut r = req("vi");
        r.chapter_id = 99;
        let err = service(FakeBookMemory::default())
            .run(llm(), r, ChapterHooks::default())
            .await
            .unwrap_err();
        assert!(err.to_string().ends_with("chapter has no text"));
    }
}
