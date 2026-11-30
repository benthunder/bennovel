use crate::ai_kit::{AiError, Chat};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;

type Reply = dyn Fn(&str, &str) -> Result<String, AiError> + Send + Sync;

/// LLM answering from a function of (system, user), for calls made in any order (from
/// several threads); records the user messages and how many calls ran at once.
pub struct FnChat {
    reply: Box<Reply>,
    calls: Mutex<Vec<String>>,
    running: AtomicUsize,
    most: AtomicUsize,
    delay: Duration,
    name: String,
}

impl FnChat {
    pub fn new(
        reply: impl Fn(&str, &str) -> Result<String, AiError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            reply: Box::new(reply),
            calls: Mutex::new(Vec::new()),
            running: AtomicUsize::new(0),
            most: AtomicUsize::new(0),
            delay: Duration::ZERO,
            name: "fn".into(),
        }
    }

    /// Each call takes `ms` milliseconds, so calls made together overlap.
    pub fn slow(mut self, ms: u64) -> Self {
        self.delay = Duration::from_millis(ms);
        self
    }

    /// Reports `name` as its model.
    pub fn named(mut self, name: &str) -> Self {
        self.name = name.into();
        self
    }

    /// The user messages sent, in the order they came.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// The most calls that ran at once.
    pub fn most_at_once(&self) -> usize {
        self.most.load(SeqCst)
    }
}

impl Chat for FnChat {
    fn chat(&self, system: &str, user: &str) -> Result<String, AiError> {
        let now = self.running.fetch_add(1, SeqCst) + 1;
        self.most.fetch_max(now, SeqCst);
        std::thread::sleep(self.delay);
        self.running.fetch_sub(1, SeqCst);
        self.calls.lock().unwrap().push(user.to_string());
        (self.reply)(system, user)
    }

    fn model(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_from_the_function_and_counts_calls_at_once() {
        let llm = FnChat::new(|_, user| Ok(user.to_uppercase())).slow(20);
        std::thread::scope(|s| {
            for _ in 0..3 {
                s.spawn(|| assert_eq!(llm.chat("s", "hi").unwrap(), "HI"));
            }
        });
        assert_eq!(llm.calls().len(), 3);
        assert!(llm.most_at_once() > 1);
    }
}
