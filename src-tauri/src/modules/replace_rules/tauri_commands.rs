//! Inbound adapter: Tauri commands map the request to the service and back.

use crate::shared::user_db;
use bennovel_core::modules::replace_rules::{ReplaceRulesService, Rule};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::replace_rules::SeaOrmReplaceRulesRepo;
use tauri::{AppHandle, Runtime};

async fn service<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<ReplaceRulesService<SeaOrmReplaceRulesRepo>, AppError> {
    let db = user_db(app, user).await?;
    Ok(ReplaceRulesService::new(SeaOrmReplaceRulesRepo::new(db)))
}

#[tauri::command]
pub async fn replace_rules_get<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    id: i64,
    lang: String,
) -> Result<Option<Vec<Rule>>, AppError> {
    service(&app, &user).await?.get(id, &lang).await
}

#[tauri::command]
pub async fn replace_rules_set<R: Runtime>(
    app: AppHandle<R>,
    user: String,
    id: i64,
    lang: String,
    rules: Vec<Rule>,
) -> Result<(), AppError> {
    service(&app, &user).await?.set(id, &lang, &rules).await
}
