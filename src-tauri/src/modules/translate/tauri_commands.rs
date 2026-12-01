//! Inbound adapter: Tauri commands of the AI translation (settings, texts, queue).

use super::{
    chapter_service, passage_service, queue_service, settings_service, translation_service,
};
use super::{StatusEvent, TranslationQueue};
use crate::shared::{block_on_library, open_library, user_db, user_db_path, user_llm};
use bennovel_core::ai_kit::{AiError, Chat};
use bennovel_core::modules::translate::parts::Progress;
use bennovel_core::modules::translate::{
    AiDraft, AiParallel, BookProgress, ChapterHooks, ChapterRequest, Live, Manual, Mark, Mode,
    OnStage, Passage, PassageRequest, Prefs, QueueProgress, RunBoard, Stage, Translated, Version,
};
use bennovel_core::shared::AppError;
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

/// The "translation threads" setting (advanced settings in Profile).
#[tauri::command]
pub async fn ai_parallel_get<R: Runtime>(
    app: AppHandle<R>,
    user: String,
) -> Result<AiParallel, AppError> {
    settings_service(user_db(&app, &user).await?)
        .parallel()
        .await
}

/// Saves it, brought into its range; the next chapter translated uses it.
#[tauri::command]
pub async fn ai_parallel_set<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    value: usize,
) -> Result<AiParallel, AppError> {
    settings_service(user_db(&app, &user).await?)
        .set_parallel(value)
        .await
}

/// A book's genre and the user's own instructions for its prompts.
#[tauri::command]
pub async fn ai_prefs_get<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Prefs, AppError> {
    settings_service(user_db(&app, &user).await?)
        .prefs(novel_id)
        .await
}

#[tauri::command]
pub async fn ai_prefs_set<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    prefs: Prefs,
) -> Result<(), AppError> {
    settings_service(user_db(&app, &user).await?)
        .set_prefs(novel_id, &prefs)
        .await
}

/// The AI text of a chapter, if it was made.
#[tauri::command]
pub async fn ai_chapter<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    index: usize,
    lang: String,
    style: String,
) -> Result<Option<Translated>, AppError> {
    translation_service(user_db(&app, &user).await?)
        .chapter(novel_id, index, &lang, &style)
        .await
}

/// The draft of a chapter being translated: the parts back so far.
#[tauri::command]
pub async fn ai_chapter_draft<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    index: usize,
    lang: String,
    style: String,
) -> Result<Option<AiDraft>, AppError> {
    translation_service(user_db(&app, &user).await?)
        .draft(novel_id, index, &lang, &style)
        .await
}

/// Which chapters have an AI version, and in which languages and styles.
#[tauri::command]
pub async fn ai_marks<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Vec<Mark>, AppError> {
    translation_service(user_db(&app, &user).await?)
        .marks(novel_id)
        .await
}

/// The AI versions of a book (language, style, chapters done).
#[tauri::command]
pub async fn ai_versions<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Vec<Version>, AppError> {
    translation_service(user_db(&app, &user).await?)
        .versions(novel_id)
        .await
}

/* ---------- Running the AI with the user's own LLM ---------- */

/// Blocking work off the async runtime: the LLM answers through blocking HTTP.
async fn ai_blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AiError> + Send + 'static,
) -> Result<T, AiError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AiError::Other(e.to_string()))?
}

/// The library file's LLM from blocking code; an error when none is set up.
fn llm_for(path: &Path) -> Result<Arc<dyn Chat>, AiError> {
    Ok(tauri::async_runtime::block_on(user_llm(
        path.to_path_buf(),
    ))?)
}

/// How far a chapter translated from the reader is: parts done of all its parts.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChapterProgress {
    novel_id: i64,
    index: usize,
    done: usize,
    total: usize,
}

/// Translates (or, in the book's own language, rewrites) one chapter now and returns
/// it; a chapter done before comes back as it is unless `again`. Progress goes out as
/// `ai-chapter-progress`; the wiki learns from it in the background after the save.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn ai_translate_chapter<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    index: usize,
    lang: String,
    style: String,
    glossary: bool,
    again: bool,
) -> Result<Translated, AiError> {
    let path = user_db_path(&app, &user)?;
    let at = index as i64;
    let db_file = path.clone();
    let (app2, user2) = (app.clone(), user.clone());
    // The run's stop flag, once it is on the panel.
    let (flag_tx, flag_rx) = std::sync::mpsc::channel::<Arc<AtomicBool>>();
    let work = tauri::async_runtime::spawn_blocking(move || {
        let (lang2, style2) = (lang.clone(), style.clone());
        let (chapter_id, done, title) = block_on_library(&db_file, |db| async move {
            let texts = translation_service(db.clone());
            let id = texts.chapter_id(novel_id, index).await?;
            let done = match again {
                true => None,
                false => texts.get(id, &lang2, &style2).await?,
            };
            let title = queue_service(db).book_title(novel_id).await?;
            Ok((id, done, title))
        })?;
        if let Some(t) = done {
            return Ok(t);
        }
        let model = llm_for(&db_file)?;
        let board = app.state::<RunBoard>();
        // Listed in the pipeline panel while it runs, and after it if it fails or is stopped.
        let stop = board.manual_begin(
            &db_file,
            Manual {
                live: Live {
                    novel_id,
                    lang: lang.clone(),
                    style: style.clone(),
                    index: at,
                    stage: Stage::Detect,
                    parts_done: 0,
                    parts_total: 0,
                },
                title: title.unwrap_or_default(),
                glossary,
                error: None,
                stopped: false,
            },
        );
        let _ = flag_tx.send(stop.clone());
        StatusEvent::send(&app, &user);
        let progress: Progress = {
            let (app, user, db) = (app.clone(), user.clone(), db_file.clone());
            Arc::new(move |done, total| {
                app.state::<RunBoard>()
                    .manual_update(&db, novel_id, at, |l| {
                        (l.parts_done, l.parts_total) = (done, total);
                    });
                StatusEvent::send(&app, &user);
                let _ = app.emit(
                    "ai-chapter-progress",
                    ChapterProgress {
                        novel_id,
                        index,
                        done,
                        total,
                    },
                );
            })
        };
        let stage: OnStage = {
            let (app, user, db) = (app.clone(), user.clone(), db_file.clone());
            Arc::new(move |stage| {
                app.state::<RunBoard>()
                    .manual_update(&db, novel_id, at, |l| {
                        (l.stage, l.parts_done, l.parts_total) = (stage, 0, 0);
                    });
                StatusEvent::send(&app, &user);
            })
        };
        let req = ChapterRequest {
            novel_id,
            chapter_id,
            lang,
            style,
            glossary,
        };
        let hooks = ChapterHooks {
            progress: Some(progress),
            stage: Some(stage),
            learn_in_background: true,
            stop: Some(stop),
            ..Default::default()
        };
        let file: &Path = &db_file;
        Ok(block_on_library(file, |db| async move {
            chapter_service(db, file).run(model, req, hooks).await
        })?)
    });
    // Stopped: the answer comes at once. The parts already asked for finish on their
    // own and are kept for the next try; nothing more is asked and nothing is saved.
    let mut work = work;
    let mut flag: Option<Arc<AtomicBool>> = None;
    let result = loop {
        if flag.is_none() {
            flag = flag_rx.try_recv().ok();
        }
        if flag.as_ref().is_some_and(|f| f.load(Ordering::SeqCst)) {
            break Err(AiError::Stopped);
        }
        tokio::select! {
            r = &mut work => break r.map_err(|e| AiError::Other(e.to_string())).and_then(|r| r),
            _ = tokio::time::sleep(std::time::Duration::from_millis(150)) => {}
        }
    };
    if let Some(flag) = &flag {
        let (error, stopped) = match &result {
            Ok(_) => (None, false),
            Err(AiError::Stopped) => (None, true),
            Err(e) => (Some(e.to_string()), false),
        };
        app2.state::<RunBoard>()
            .manual_end(&path, novel_id, at, flag, error, stopped);
    }
    StatusEvent::send(&app2, &user2);
    if result.is_ok() {
        app2.state::<crate::modules::wiki::MergeQueue>()
            .check(path, user2, novel_id)
            .await;
    }
    result
}

/// Translates the paragraphs selected in the reader right away: `shown` are their
/// places in the list the reader shows, the raw text's or (`from_ai`) the AI text's in
/// `lang` and `style`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn ai_translate_passage<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    index: usize,
    lang: String,
    style: String,
    glossary: bool,
    shown: Vec<usize>,
    from_ai: bool,
) -> Result<Passage, AiError> {
    let path = user_db_path(&app, &user)?;
    ai_blocking(move || {
        let chapter_id = block_on_library(&path, |db| async move {
            translation_service(db).chapter_id(novel_id, index).await
        })?;
        let model = llm_for(&path)?;
        let req = PassageRequest {
            novel_id,
            chapter_id,
            lang,
            style,
            glossary,
            shown,
            from_ai,
        };
        let file: &Path = &path;
        Ok(block_on_library(file, |db| async move {
            passage_service(db, file).run(model, req).await
        })?)
    })
    .await
}

/// Everything the pipeline panel shows: the queue's requests of every book, the
/// chapter it is on, and the chapters translated from the reader.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    books: Vec<BookProgress>,
    live: Option<Live>,
    chapters: Vec<Manual>,
}

#[tauri::command]
pub async fn ai_status<R: Runtime>(
    app: AppHandle<R>,
    board: State<'_, RunBoard>,
    user: String,
) -> Result<AiStatus, AiError> {
    let path = user_db_path(&app, &user)?;
    let books = queue_service(open_library(&path).await?)
        .progress_all()
        .await?;
    Ok(AiStatus {
        books,
        live: board.live(&path),
        chapters: board.manual(&path),
    })
}

/// Stops a chapter translated from the reader at once; it stays on the panel, to
/// carry on from the parts it has or to remove.
#[tauri::command]
pub fn ai_chapter_stop<R: Runtime>(
    app: AppHandle<R>,
    board: State<'_, RunBoard>,
    user: String,
    novel_id: i64,
    index: i64,
) -> Result<bool, AiError> {
    let found = board.manual_stop(&user_db_path(&app, &user)?, novel_id, index);
    StatusEvent::send(&app, &user);
    Ok(found)
}

/// Takes a chapter translated from the reader off the panel, stopping it if it runs.
/// The parts it has are kept for the next try.
#[tauri::command]
pub fn ai_chapter_remove<R: Runtime>(
    app: AppHandle<R>,
    board: State<'_, RunBoard>,
    user: String,
    novel_id: i64,
    index: i64,
) -> Result<bool, AiError> {
    let found = board.manual_remove(&user_db_path(&app, &user)?, novel_id, index);
    StatusEvent::send(&app, &user);
    Ok(found)
}

/// Takes a book's request out of the queue altogether (the chapter being translated
/// stops); the chapters translated so far stay.
#[tauri::command]
pub async fn ai_clear<R: Runtime>(
    app: AppHandle<R>,
    board: State<'_, RunBoard>,
    user: String,
    novel_id: i64,
) -> Result<usize, AiError> {
    let path = user_db_path(&app, &user)?;
    let n = queue_service(open_library(&path).await?)
        .clear(novel_id)
        .await?;
    board.stop(&path, novel_id);
    StatusEvent::send(&app, &user);
    Ok(n)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Queued {
    queued: usize,
    mode: Mode,
}

/// Queues the chapters from `from_index` on for the background translation. The
/// model finds the book's language itself, so the queue always says it translates.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn ai_translate_book<R: Runtime>(
    app: AppHandle<R>,
    queue: State<'_, TranslationQueue>,
    user: String,
    novel_id: i64,
    from_index: usize,
    lang: String,
    style: String,
    glossary: bool,
    ui_lang: Option<String>,
) -> Result<Queued, AiError> {
    let path = user_db_path(&app, &user)?;
    let db = open_library(&path).await?;
    translation_service(db.clone())
        .check_request(novel_id, from_index, &lang, &style)
        .await?;
    user_llm(path.clone()).await?;
    let queued = queue_service(db)
        .enqueue(novel_id, from_index, &lang, &style, glossary)
        .await?;
    if queued > 0 {
        queue.kick(path, user, ui_lang);
    }
    Ok(Queued {
        queued,
        mode: Mode::Translate,
    })
}

/// A book's background translations: per language and style, chapters done and waiting.
#[tauri::command]
pub async fn ai_progress<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Vec<QueueProgress>, AiError> {
    Ok(queue_service(user_db(&app, &user).await?)
        .progress(novel_id)
        .await?)
}

/// The chapter the background queue is on right now, and where in the pipeline it is.
#[tauri::command]
pub fn ai_live<R: Runtime>(
    app: AppHandle<R>,
    board: State<'_, RunBoard>,
    user: String,
) -> Result<Option<Live>, AiError> {
    Ok(board.live(&user_db_path(&app, &user)?))
}

/// Stops a book's background translation: the chapter being translated stops at the
/// parts it has, the waiting ones are taken out (chapters done so far stay).
#[tauri::command]
pub async fn ai_cancel<R: Runtime>(
    app: AppHandle<R>,
    board: State<'_, RunBoard>,
    user: String,
    novel_id: i64,
) -> Result<usize, AiError> {
    let path = user_db_path(&app, &user)?;
    let n = queue_service(open_library(&path).await?)
        .cancel(novel_id)
        .await?;
    board.stop(&path, novel_id);
    Ok(n)
}

/// Pauses a book's background translation: the chapter being translated stops and
/// keeps the parts it has, the others wait until `ai_resume_book`.
#[tauri::command]
pub async fn ai_pause<R: Runtime>(
    app: AppHandle<R>,
    board: State<'_, RunBoard>,
    user: String,
    novel_id: i64,
) -> Result<usize, AiError> {
    let path = user_db_path(&app, &user)?;
    let n = queue_service(open_library(&path).await?)
        .pause(novel_id)
        .await?;
    Ok(n + board.stop(&path, novel_id) as usize)
}

/// Carries on a book's paused translation (paused by the user or by an LLM error) and,
/// with `failed`, tries its failed chapters again; each starts from the parts it has.
#[tauri::command]
pub async fn ai_resume_book<R: Runtime>(
    app: AppHandle<R>,
    queue: State<'_, TranslationQueue>,
    user: String,
    novel_id: i64,
    failed: bool,
    ui_lang: Option<String>,
) -> Result<usize, AiError> {
    let path = user_db_path(&app, &user)?;
    let q = queue_service(open_library(&path).await?);
    let retried = match failed {
        true => q.retry(novel_id).await?,
        false => 0,
    };
    let n = q.resume(novel_id).await? + retried;
    if n > 0 {
        queue.kick(path, user, ui_lang);
    }
    Ok(n)
}

/// Carries on a queue left waiting: after the app starts, a new LLM key, a connection back.
#[tauri::command]
pub async fn ai_resume<R: Runtime>(
    app: AppHandle<R>,
    queue: State<'_, TranslationQueue>,
    user: String,
    ui_lang: Option<String>,
) -> Result<(), AiError> {
    let path = user_db_path(&app, &user)?;
    let db = open_library(&path).await?;
    queue_service(db.clone()).recover().await?;
    crate::modules::wiki::merge_queue_service(db)
        .recover()
        .await
        .map_err(|e| AiError::Other(e.to_string()))?;
    app.state::<crate::modules::wiki::MergeQueue>()
        .kick(path.clone(), user.clone());
    queue.kick(path, user, ui_lang);
    Ok(())
}
