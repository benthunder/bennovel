use super::parts::Progress;
use super::Stage;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Called as each step of a chapter starts its work.
pub type OnStage = Arc<dyn Fn(Stage) + Send + Sync>;

/// How a chapter's run reports and finishes; the default suits the background queue.
#[derive(Default, Clone)]
pub struct ChapterHooks {
    /// Called with (parts done, parts in all) as the parts come back.
    pub progress: Option<Progress>,
    pub stage: Option<OnStage>,
    /// Learn the wiki on another thread after the save instead of before returning.
    pub learn_in_background: bool,
    /// Leave the wiki facts the requests brought (kept by the save) to the wiki queue;
    /// learn here only when they brought none.
    pub learn_found_later: bool,
    /// Set to stop the chapter: no new part goes to the LLM, the parts in flight are
    /// kept as they come back, and the run ends with `AiError::Stopped`.
    pub stop: Option<Arc<AtomicBool>>,
}

impl ChapterHooks {
    /// Tells the stage hook a step started.
    pub fn enter(&self, stage: Stage) {
        if let Some(h) = &self.stage {
            h(stage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn tells_the_stage_hook() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let into = seen.clone();
        let hooks = ChapterHooks {
            stage: Some(Arc::new(move |s| into.lock().unwrap().push(s))),
            ..Default::default()
        };
        hooks.enter(Stage::Save);
        ChapterHooks::default().enter(Stage::Save);
        assert_eq!(*seen.lock().unwrap(), vec![Stage::Save]);
    }
}
