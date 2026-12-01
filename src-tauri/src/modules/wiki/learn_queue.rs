//! The wiki's own queue: the translation keeps each chapter's wiki facts and goes on,
//! while this task reads the kept facts into the wiki (`WikiLearnService::learn_pending`,
//! no LLM request), then sends `wiki-updated`.

use super::learn_service;
use super::wiki_updated_event::WikiUpdatedEvent;
use crate::shared::open_library;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Runtime};
use tokio::sync::mpsc;

struct Wake {
    db: PathBuf,
    user: String,
}

/// The wiki learn queue's handle.
#[derive(Clone)]
pub struct LearnQueue {
    tx: mpsc::UnboundedSender<Wake>,
}

impl LearnQueue {
    /// Starts the task that learns a library's kept facts each time it is woken.
    pub fn start<R: Runtime>(app: AppHandle<R>) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<Wake>();
        tauri::async_runtime::spawn(async move {
            while let Some(wake) = rx.recv().await {
                // Wakes for the same file that came meanwhile are one turn.
                while let Ok(w) = rx.try_recv() {
                    if w.db != wake.db {
                        learn(&app, &w).await;
                    }
                }
                learn(&app, &wake).await;
            }
        });
        Self { tx }
    }

    pub fn kick(&self, db: PathBuf, user: String) {
        let _ = self.tx.send(Wake { db, user });
    }
}

async fn learn<R: Runtime>(app: &AppHandle<R>, wake: &Wake) {
    let done = match open_library(&wake.db).await {
        Ok(db) => learn_service(db).learn_pending().await,
        Err(e) => Err(e),
    };
    match done {
        Ok(done) => {
            for (novel_id, changes) in done.into_iter().filter(|d| d.1 > 0) {
                let user = wake.user.clone();
                let event = WikiUpdatedEvent {
                    user,
                    novel_id,
                    changes,
                };
                let _ = app.emit("wiki-updated", event);
            }
        }
        Err(e) => eprintln!("wiki queue: {e}"),
    }
}
