//! Smart merge's AI step in the background: a task woken per library file runs
//! `PARALLEL` workers over the queued blocks and sends `wiki-merge-progress` with the
//! book's counts after each block.

use super::merge_queue_service;
use crate::shared::{open_library, user_llm};
use bennovel_core::ai_kit::AiError;
use bennovel_core::modules::wiki::MergeRun;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Runtime};
use tokio::sync::mpsc;

/// Requests at the same time for the whole wiki.
const PARALLEL: usize = 3;

struct Wake {
    db: PathBuf,
    user: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent {
    user: String,
    #[serde(flatten)]
    run: MergeRun,
}

/// The merge queue's handle, kept in the app's state.
pub struct MergeQueue {
    tx: mpsc::UnboundedSender<Wake>,
}

impl MergeQueue {
    /// Starts the task that empties a library's queued blocks each time it is woken.
    pub fn start<R: Runtime>(app: AppHandle<R>) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<Wake>();
        tauri::async_runtime::spawn(async move {
            while let Some(wake) = rx.recv().await {
                let mut wakes = vec![wake];
                // Wakes that came meanwhile for the same file are one turn.
                while let Ok(w) = rx.try_recv() {
                    if !wakes.iter().any(|x| x.db == w.db) {
                        wakes.push(w);
                    }
                }
                for w in wakes {
                    if let Err(e) = work(&app, &w).await {
                        eprintln!("merge queue: {e}");
                    }
                }
            }
        });
        Self { tx }
    }

    pub fn kick(&self, db: PathBuf, user: String) {
        let _ = self.tx.send(Wake { db, user });
    }

    /// After a chapter: queues the book's new name clashes for the LLM and wakes the
    /// task when there are any. A failure is only logged.
    pub async fn check(&self, db: PathBuf, user: String, novel_id: i64) {
        let added = match open_library(&db).await {
            Ok(conn) => merge_queue_service(conn).queue_new(novel_id).await,
            Err(e) => Err(e),
        };
        match added {
            Ok(0) => {}
            Ok(_) => self.kick(db, user),
            Err(e) => eprintln!("merge check: {e}"),
        }
    }
}

async fn work<R: Runtime>(
    app: &AppHandle<R>,
    wake: &Wake,
) -> Result<(), bennovel_core::shared::AppError> {
    let tell = |run: MergeRun| {
        let user = wake.user.clone();
        let _ = app.emit("wiki-merge-progress", ProgressEvent { user, run });
    };
    let db = open_library(&wake.db).await?;
    let llm = match user_llm(wake.db.clone()).await {
        Ok(llm) => llm,
        Err(_) => {
            let service = merge_queue_service(db);
            for run in service.hold_all(&AiError::NotSet.to_string()).await? {
                tell(run);
            }
            return Ok(());
        }
    };
    let workers: Vec<_> = (0..PARALLEL)
        .map(|_| {
            let (db, llm, app, user) = (db.clone(), llm.clone(), app.clone(), wake.user.clone());
            // why: `Chat` blocks on HTTP, so each worker has a thread of its own.
            tauri::async_runtime::spawn_blocking(move || {
                tauri::async_runtime::block_on(async move {
                    let service = merge_queue_service(db);
                    let mut books = HashMap::new();
                    loop {
                        match service.work_next(llm.clone(), &mut books).await {
                            Ok(Some(run)) => {
                                let user = user.clone();
                                let _ =
                                    app.emit("wiki-merge-progress", ProgressEvent { user, run });
                            }
                            Ok(None) => break,
                            Err(e) => {
                                eprintln!("merge queue: {e}");
                                break;
                            }
                        }
                    }
                })
            })
        })
        .collect();
    for w in workers {
        let _ = w.await;
    }
    Ok(())
}
