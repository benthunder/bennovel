//! Inbound adapter: Tauri commands of a book's wiki.

use super::{learn_service, merge_queue_service, AppMergeService, MergeQueue, SqliteNameIndex};
use crate::shared::{run_ai, user_db, user_db_path, user_llm};
use bennovel_core::modules::wiki::{
    AllowedMerge, BookWiki, EntryMerge, JunkEntry, Ladder, MergeApplied, MergeGroup,
    MergeGroupPick, MergePick, MergeRun, MergeSuggestion, Passage, RawName, RetranslateKeep,
    RetranslateKept, RetranslateProposal, RetranslateService, RetranslateTarget, WikiEntry,
    WikiEntryInput, WikiService, WikiTranslateService,
};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::wiki::{
    SeaOrmChapterFactsRepo, SeaOrmPassageRepo, SeaOrmTranslationRewriter, SeaOrmWikiRepo,
};
use tauri::{AppHandle, Manager, Runtime};

type AppWikiService = WikiService<SeaOrmWikiRepo, SqliteNameIndex, SeaOrmTranslationRewriter>;

async fn service<R: Runtime>(app: &AppHandle<R>, user: &str) -> Result<AppWikiService, AppError> {
    let path = user_db_path(app, user)?;
    let names = SqliteNameIndex::new(path);
    let db = user_db(app, user).await?;
    let rewriter = SeaOrmTranslationRewriter::new(db.clone());
    Ok(WikiService::new(SeaOrmWikiRepo::new(db), names, rewriter))
}

/// A book's wiki: entries, relations and its settings.
#[tauri::command]
pub async fn wiki_get<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<BookWiki, AppError> {
    service(&app, &user).await?.load(novel_id).await
}

/// What the wiki knew by chapter `number` (from 1), for the reader.
#[tauri::command]
pub async fn wiki_at<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    number: i64,
) -> Result<BookWiki, AppError> {
    service(&app, &user)
        .await?
        .at_chapter(novel_id, number)
        .await
}

#[tauri::command]
pub async fn wiki_remove<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    uid: String,
) -> Result<(), AppError> {
    service(&app, &user).await?.remove(&uid).await
}

/// Removes the user's selection, all or none; returns how many.
#[tauri::command]
pub async fn wiki_remove_many<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    uids: Vec<String>,
) -> Result<usize, AppError> {
    service(&app, &user).await?.remove_many(&uids).await
}

#[tauri::command]
pub async fn wiki_unrelate<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    uid: String,
) -> Result<(), AppError> {
    service(&app, &user).await?.remove_relation(&uid).await
}

/// Unlinks a word from an entry; the AI and merges never add it back.
#[tauri::command]
pub async fn wiki_unlink<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    uid: String,
    word: String,
) -> Result<WikiEntry, AppError> {
    service(&app, &user).await?.unlink(&uid, &word).await
}

/// Lets words unlinked before be the entry's aliases again.
#[tauri::command]
pub async fn wiki_unblock<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    uid: String,
    words: Vec<String>,
) -> Result<(), AppError> {
    service(&app, &user).await?.unblock(&uid, &words).await
}

/// A relation the user added; returns its uid.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn wiki_relate<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    from_uid: String,
    to_uid: String,
    kind: String,
    lang: String,
    note: String,
) -> Result<String, AppError> {
    service(&app, &user)
        .await?
        .add_relation(novel_id, &from_uid, &to_uid, &kind, &lang, &note)
        .await
}

/// Adds or edits an entry (the user's from now on); a changed Vietnamese name is
/// written into the translated chapters too.
#[tauri::command]
pub async fn wiki_save<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    entry: WikiEntryInput,
) -> Result<WikiEntry, AppError> {
    service(&app, &user).await?.save(novel_id, entry).await
}

/// Entries whose names or notes match `query`.
#[tauri::command]
pub async fn wiki_search<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    query: String,
) -> Result<Vec<WikiEntry>, AppError> {
    service(&app, &user).await?.search(novel_id, &query).await
}

/// How much the wiki still lacks in `lang` (entries and free relations).
#[tauri::command]
pub async fn wiki_missing<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    lang: String,
) -> Result<usize, AppError> {
    service(&app, &user).await?.missing(novel_id, &lang).await
}

/// Makes `uids` (lowest first) the ladder `system`; returns the levels set.
#[tauri::command]
pub async fn wiki_levels_set<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    system: String,
    uids: Vec<String>,
) -> Result<usize, AppError> {
    service(&app, &user)
        .await?
        .set_ladder(novel_id, &system, &uids)
        .await
}

/// Sets a merge suggestion aside as already right.
#[tauri::command]
pub async fn wiki_merge_skip<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    uids: Vec<String>,
) -> Result<(), AppError> {
    service(&app, &user)
        .await?
        .skip_merge(novel_id, &uids)
        .await
}

/// Whether translating this book updates its wiki; turned on, the facts the
/// translations kept so far go in now. Returns the changes made.
#[tauri::command]
pub async fn wiki_set_auto<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    auto: bool,
) -> Result<usize, AppError> {
    let db = user_db(&app, &user).await?;
    learn_service(db).set_auto(novel_id, auto).await
}

async fn merge_service<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<AppMergeService, AppError> {
    let path = user_db_path(app, user)?;
    Ok(super::merge_service(user_db(app, user).await?, &path))
}

/// Merges `from_uid` into `into_uid` as the user asked; the translations take the kept
/// name. Returns the kept entry.
#[tauri::command]
pub async fn wiki_merge<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    from_uid: String,
    into_uid: String,
) -> Result<WikiEntry, AppError> {
    merge_service(&app, &user)
        .await?
        .merge_by_user(novel_id, &from_uid, &into_uid)
        .await
}

/// The book's entries that look like one written two ways, for the user to review.
#[tauri::command]
pub async fn wiki_merge_suggest<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Vec<MergeSuggestion>, AppError> {
    merge_service(&app, &user).await?.suggest(novel_id).await
}

/// The entries smart merge offers to remove: titles, common nouns, and entries no
/// translated chapter wrote.
#[tauri::command]
pub async fn wiki_merge_junk<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Vec<JunkEntry>, AppError> {
    merge_service(&app, &user).await?.junk(novel_id).await
}

/// Smart merge for one entry: the original names translated as its name, and the
/// entries that look like it.
#[tauri::command]
pub async fn wiki_merge_entry<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    uid: String,
) -> Result<EntryMerge, AppError> {
    merge_service(&app, &user)
        .await?
        .for_entry(novel_id, &uid)
        .await
}

/// The user allowed the merge found for one entry: `from_uids` go into `into_uid`, and
/// the original names `raws` become its aliases.
#[tauri::command]
pub async fn wiki_merge_entry_allow<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    into_uid: String,
    from_uids: Vec<String>,
    raws: Option<Vec<RawName>>,
) -> Result<AllowedMerge, AppError> {
    merge_service(&app, &user)
        .await?
        .allow(
            novel_id,
            &into_uid,
            &from_uids,
            raws.as_deref().unwrap_or_default(),
        )
        .await
}

/// Merges the pairs and AI groups the user kept from smart merge.
#[tauri::command]
pub async fn wiki_merge_apply<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    picks: Vec<MergePick>,
    groups: Option<Vec<MergeGroupPick>>,
) -> Result<MergeApplied, AppError> {
    let groups = groups.unwrap_or_default();
    let done = merge_service(&app, &user)
        .await?
        .apply_kept(novel_id, &picks, &groups)
        .await?;
    // The groups merged leave the whole wiki's AI run: else what the AI first wrote
    // for them (a name the user changed, an original name) brings them back.
    let sets: Vec<Vec<String>> = groups
        .iter()
        .map(|g| {
            std::iter::once(g.into_uid.clone())
                .chain(g.from_uids.iter().cloned())
                .collect()
        })
        .collect();
    // why: the merge queue is still legacy (rusqlite) until it moves to infra.
    merge_queue_service(user_db(&app, &user).await?)
        .drop_applied(novel_id, &sets)
        .await?;
    Ok(done)
}

/// Writes the wiki's names into the book's translations; returns the paragraphs changed.
#[tauri::command]
pub async fn wiki_apply_to_text<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<usize, AppError> {
    merge_service(&app, &user).await?.apply_wiki(novel_id).await
}

/// The AI's groups for one entry, by the user's LLM.
#[tauri::command]
pub async fn wiki_merge_entry_ai<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    uid: String,
) -> Result<Vec<MergeGroup>, AppError> {
    let llm = user_llm(user_db_path(&app, &user)?).await?;
    let service = merge_service(&app, &user).await?;
    run_ai(async move { service.ai_for_entry(llm, novel_id, &uid).await }).await
}

/// Starts (or carries on) the AI step of smart merge for the whole wiki in the
/// background; `fresh` starts over. Returns the run's counts.
#[tauri::command]
pub async fn wiki_merge_ai_start<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    fresh: Option<bool>,
) -> Result<MergeRun, AppError> {
    let run = merge_queue_service(user_db(&app, &user).await?)
        .start(novel_id, fresh.unwrap_or(false))
        .await?;
    app.state::<MergeQueue>()
        .kick(user_db_path(&app, &user)?, user);
    Ok(run)
}

/// The AI step's run for a book, with the groups found so far.
#[tauri::command]
pub async fn wiki_merge_ai_status<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<MergeRun, AppError> {
    merge_queue_service(user_db(&app, &user).await?)
        .status(novel_id)
        .await
}

/// Pauses, carries on, tries the failed blocks again or clears a book's run.
#[tauri::command]
pub async fn wiki_merge_ai_control<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    action: String,
) -> Result<MergeRun, AppError> {
    let run = merge_queue_service(user_db(&app, &user).await?)
        .control(novel_id, &action)
        .await?;
    if matches!(action.as_str(), "resume" | "retry") {
        app.state::<MergeQueue>()
            .kick(user_db_path(&app, &user)?, user);
    }
    Ok(run)
}

/// Asks the user's LLM to order every level of the book into ladders, and sets them.
#[tauri::command]
pub async fn wiki_levels_ai<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
) -> Result<Vec<Ladder>, AppError> {
    let llm = user_llm(user_db_path(&app, &user)?).await?;
    let wiki = service(&app, &user).await?;
    run_ai(async move { wiki.order_levels_by_ai(llm, novel_id).await }).await
}

type AppRetranslateService = RetranslateService<
    SeaOrmWikiRepo,
    SeaOrmPassageRepo,
    SeaOrmChapterFactsRepo,
    SqliteNameIndex,
    SeaOrmTranslationRewriter,
>;

async fn retranslate_service<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<AppRetranslateService, AppError> {
    let path = user_db_path(app, user)?;
    let db = user_db(app, user).await?;
    Ok(RetranslateService::new(
        SeaOrmWikiRepo::new(db.clone()),
        SeaOrmPassageRepo::new(db.clone()),
        SeaOrmChapterFactsRepo::new(db.clone()),
        SqliteNameIndex::new(path),
        SeaOrmTranslationRewriter::new(db),
    ))
}

/// Asks the user's LLM to translate one name again (an entry, or words selected in a
/// chapter), with the sentences around it in the book; nothing changes yet.
#[tauri::command]
pub async fn wiki_retranslate_ask<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    target: RetranslateTarget,
) -> Result<RetranslateProposal, AppError> {
    let llm = user_llm(user_db_path(&app, &user)?).await?;
    let service = retranslate_service(&app, &user).await?;
    run_ai(async move { service.ask(llm, novel_id, &target).await }).await
}

/// Where entry `uid` stands in the book, the original beside its translation.
#[tauri::command]
pub async fn wiki_entry_passages<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    uid: String,
    max: usize,
) -> Result<Vec<Passage>, AppError> {
    retranslate_service(&app, &user)
        .await?
        .entry_passages(novel_id, &uid, max)
        .await
}

/// Keeps the name the user chose; returns the entry and what smart merge finds now.
#[tauri::command]
pub async fn wiki_retranslate_apply<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    keep: RetranslateKeep,
) -> Result<RetranslateKept, AppError> {
    retranslate_service(&app, &user)
        .await?
        .apply(novel_id, keep)
        .await
}

/// Translates what the wiki is missing in `lang` with the user's LLM; returns how many
/// entries and relations changed.
#[tauri::command]
pub async fn wiki_translate<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    novel_id: i64,
    lang: String,
) -> Result<usize, AppError> {
    let llm = user_llm(user_db_path(&app, &user)?).await?;
    let service = WikiTranslateService::new(SeaOrmWikiRepo::new(user_db(&app, &user).await?));
    run_ai(async move { service.translate(llm, novel_id, &lang).await }).await
}
