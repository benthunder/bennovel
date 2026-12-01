//! The queue worker's turn for a library file: chapter after chapter through
//! `QueueWorker`, with the app told as it goes.
//!
//! A book's queue can be paused and carried on: the chapter being translated stops
//! sending parts to the LLM, the parts back so far are kept, and it starts from them
//! when carried on. A chapter that fails keeps its parts the same way.
//!
//! Events: `ai-progress` after each chapter; `ai-paused` when the LLM can't be used
//! (the chapters wait as `paused` with the error, and carry on when the app starts
//! again or the user asks); `ai-stopped` when the user paused or stopped a chapter
//! half way; `ai-done` once the last chapter of a request is through; `ai-live` as
//! the chapter moves through the flow's steps (null once the worker stops). A system
//! notification shows when a request starts and when it is through.

use super::events::{DoneEvent, LiveEvent, PausedEvent, ProgressEvent, StoppedEvent};
use super::queue_note::QueueNote;
use super::translation_queue::Wake;
use super::{background_notice, queue_worker};
use crate::modules::wiki::LearnQueue;
use crate::shared::{block_on_library, user_llm};
use bennovel_core::ai_kit::{AiError, Chat};
use bennovel_core::modules::translate::{
    ChapterHooks, Live, OnStarted, QueueEvents, QueueProgress, QueueTurn, RunBoard, Stage,
};
use bennovel_core::shared::AppError;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, Runtime};

/// Where the worker's state goes: kept on the board and sent to the app.
type Report = Arc<dyn Fn(Option<Live>) + Send + Sync>;

pub(super) async fn run_queue<R: Runtime>(app: &AppHandle<R>, learn: &LearnQueue, wake: &Wake) {
    let Some(board) = app.try_state::<RunBoard>() else {
        return;
    };
    if let Some(lang) = &wake.ui_lang {
        board.set_ui_lang(&wake.db, lang.clone());
    }
    let report: Report = {
        let (app, db, user) = (app.clone(), wake.db.clone(), wake.user.clone());
        Arc::new(move |live: Option<Live>| {
            if let Some(board) = app.try_state::<RunBoard>() {
                board.set_live(&db, live.clone());
            }
            background_notice::changed();
            let user = user.clone();
            let _ = app.emit("ai-live", LiveEvent { user, live });
        })
    };
    let started: OnStarted = {
        let (app, db) = (app.clone(), wake.db.clone());
        Arc::new(move |title: String, p: QueueProgress| {
            notify(&app, &db, QueueNote::Started, &title, &p)
        })
    };
    let user = || wake.user.clone();
    loop {
        let (db_file, r, s) = (wake.db.clone(), report.clone(), started.clone());
        let stop = board.next_stop(&wake.db);
        let llm = match user_llm(wake.db.clone()).await {
            Ok(llm) => Ok(Some(llm)),
            Err(AppError::Ai(AiError::NotSet)) => Ok(None),
            Err(e) => Err(AiError::from(e)),
        };
        let step = match llm {
            Ok(llm) => {
                tauri::async_runtime::spawn_blocking(move || step(&db_file, r, s, stop, llm))
                    .await
                    .unwrap_or_else(|e| Err(AiError::Other(e.to_string())))
            }
            Err(e) => Err(e),
        };
        if !matches!(step, Ok(QueueTurn::Did(..))) {
            report(None);
        }
        match step {
            Ok(QueueTurn::Idle) => return,
            Ok(QueueTurn::Did(progress, finished)) => {
                learn.kick(wake.db.clone(), user());
                let event = ProgressEvent {
                    user: user(),
                    progress: progress.clone(),
                };
                let _ = app.emit("ai-progress", event);
                if let Some(title) = finished {
                    notify(app, &wake.db, QueueNote::Done, &title, &progress);
                    let event = DoneEvent {
                        user: user(),
                        title,
                        progress,
                    };
                    let _ = app.emit("ai-done", event);
                }
            }
            Ok(QueueTurn::Stopped(novel_id)) => {
                let event = StoppedEvent {
                    user: user(),
                    novel_id,
                };
                let _ = app.emit("ai-stopped", event);
            }
            Ok(QueueTurn::Paused(novel_id, e)) => {
                let event = PausedEvent {
                    user: user(),
                    novel_id,
                    error: e.to_string(),
                };
                let _ = app.emit("ai-paused", event);
                return;
            }
            Err(e) => {
                eprintln!("AI queue: {e}");
                return;
            }
        }
    }
}

/// Translates the next queued chapter of a library file.
fn step(
    db_file: &Path,
    report: Report,
    started: OnStarted,
    stop: Arc<AtomicBool>,
    llm: Option<Arc<dyn Chat>>,
) -> Result<QueueTurn, AiError> {
    let events = QueueEvents {
        started,
        begin: Arc::new(move |job, index| {
            let live = Arc::new(Mutex::new(Live {
                novel_id: job.novel_id,
                lang: job.lang.clone(),
                style: job.style.clone(),
                index,
                stage: Stage::Detect,
                parts_done: 0,
                parts_total: 0,
            }));
            report(Some(live.lock().unwrap().clone()));
            live_hooks(live, report.clone(), stop.clone())
        }),
    };
    Ok(block_on_library(db_file, |db| async move {
        queue_worker(db, db_file).next(llm, &events).await
    })?)
}

/// Hooks that keep `live` up to date and report it; a new node starts with no parts.
fn live_hooks(live: Arc<Mutex<Live>>, report: Report, stop: Arc<AtomicBool>) -> ChapterHooks {
    ChapterHooks {
        stage: Some({
            let (live, report) = (live.clone(), report.clone());
            Arc::new(move |stage| {
                let mut l = live.lock().unwrap();
                (l.stage, l.parts_done, l.parts_total) = (stage, 0, 0);
                report(Some(l.clone()));
            })
        }),
        progress: Some(Arc::new(move |done, total| {
            let mut l = live.lock().unwrap();
            (l.parts_done, l.parts_total) = (done, total);
            report(Some(l.clone()));
        })),
        stop: Some(stop),
        ..Default::default()
    }
}

/// Shows the note as a system notification, in the app's language.
fn notify<R: Runtime>(
    app: &AppHandle<R>,
    db: &Path,
    note: QueueNote,
    title: &str,
    p: &QueueProgress,
) {
    use tauri_plugin_notification::NotificationExt;
    let vi = app
        .try_state::<RunBoard>()
        .map(|b| b.ui_lang(db) == "vi")
        .unwrap_or(true);
    let (head, body) = note.text(title, p, vi);
    if let Err(e) = app.notification().builder().title(head).body(body).show() {
        eprintln!("notification: {e}");
    }
}
