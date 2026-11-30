use crate::ai_kit::Chat;
use crate::modules::translate::{BookMemory, MemoryAt};
use crate::shared::AppError;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// In-memory `BookMemory`: its hints are "[hint]", every name it is asked about is
/// "[name]", and it records what it was given.
#[derive(Default)]
pub struct FakeBookMemory {
    /// (as written, as the wiki keeps it) for `settled_names`.
    pub settled: Vec<(String, String)>,
    /// Facts kept by `keep_part`, `keep_found` and `learn`, as they came.
    pub kept: Mutex<Vec<String>>,
    /// How many times the chapter was learnt.
    pub learnt: Mutex<usize>,
}

impl BookMemory for FakeBookMemory {
    fn recall(
        &self,
        _at: &MemoryAt,
        text: &str,
        _genre: &str,
        _glossary: &[(String, String)],
        _llm: Option<&dyn Chat>,
    ) -> Result<Value, AppError> {
        Ok(json!({ "text": text }))
    }

    fn hints(&self, _at: &MemoryAt, _notes: &Value, _part: &str, _fresh: bool) -> String {
        "[hint]".into()
    }

    fn facts_prompt(&self, _genre: &str) -> String {
        "[facts]".into()
    }

    fn lookup(&self, _at: &MemoryAt, _llm: &dyn Chat, name: &str) -> String {
        format!("[{name}]")
    }

    fn keep_part(&self, _at: &MemoryAt, facts: &str) {
        self.kept.lock().unwrap().push(facts.into());
    }

    fn has_facts(&self, found: &[String]) -> bool {
        found.iter().any(|f| !f.trim().is_empty())
    }

    fn settled_names(
        &self,
        _at: &MemoryAt,
        _found: &[String],
    ) -> Result<Vec<(String, String)>, AppError> {
        Ok(self.settled.clone())
    }

    fn keep_found(&self, _at: &MemoryAt, found: &[String]) -> Result<(), AppError> {
        self.kept.lock().unwrap().extend(found.iter().cloned());
        Ok(())
    }

    fn learn(
        &self,
        _at: &MemoryAt,
        _llm: Arc<dyn Chat>,
        _source: &str,
        _translated: &str,
        _found: &[String],
    ) -> Result<(), AppError> {
        *self.learnt.lock().unwrap() += 1;
        Ok(())
    }
}
