//! Inbound (Tauri commands) and outbound (SeaORM) adapters.

mod sea_orm_replace_rules_repo;
pub mod tauri_commands;

pub use sea_orm_replace_rules_repo::SeaOrmReplaceRulesRepo;
