//! The AI translation queue: "translate the whole book" (or "from this chapter on")
//! puts one row per chapter in `ai_jobs`, and one tokio task works through them, a
//! chapter at a time (`queue_runner`). Rows stay in the library file, so a queue cut
//! short by closing the app carries on the next time it starts.

use super::queue_runner::run_queue;
use crate::modules::wiki::LearnQueue;
use std::path::PathBuf;
use tauri::{AppHandle, Runtime};
use tokio::sync::mpsc;

pub(super) struct Wake {
    pub db: PathBuf,
    pub user: String,
    /// The app's UI language, for the notification texts.
    pub ui_lang: Option<String>,
}

/// The queue's handle, kept in the app's state.
pub struct TranslationQueue {
    tx: mpsc::UnboundedSender<Wake>,
    learn: LearnQueue,
}

impl TranslationQueue {
    /// Starts the worker: a tokio task that empties a library's queue each time it is
    /// woken, one chapter after another.
    pub fn start<R: Runtime>(app: AppHandle<R>, learn: LearnQueue) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<Wake>();
        let worker_learn = learn.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(wake) = rx.recv().await {
                run_queue(&app, &worker_learn, &wake).await;
            }
        });
        Self { tx, learn }
    }

    /// Wakes the worker for this library file, and the wiki queue for what is left.
    pub fn kick(&self, db: PathBuf, user: String, ui_lang: Option<String>) {
        self.learn.kick(db.clone(), user.clone());
        let _ = self.tx.send(Wake { db, user, ui_lang });
    }
}
