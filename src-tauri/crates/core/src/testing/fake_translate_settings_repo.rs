use crate::modules::translate::{Prefs, TranslateSettingsRepo};
use crate::shared::AppError;
use std::collections::HashMap;
use std::sync::Mutex;

/// In-memory `TranslateSettingsRepo`.
#[derive(Default)]
pub struct FakeTranslateSettingsRepo {
    prefs: Mutex<HashMap<i64, Prefs>>,
    settings: Mutex<HashMap<String, String>>,
}

impl TranslateSettingsRepo for FakeTranslateSettingsRepo {
    async fn prefs(&self, novel_id: i64) -> Result<Option<Prefs>, AppError> {
        Ok(self.prefs.lock().unwrap().get(&novel_id).cloned())
    }

    async fn set_prefs(&self, novel_id: i64, prefs: &Prefs) -> Result<(), AppError> {
        self.prefs.lock().unwrap().insert(novel_id, prefs.clone());
        Ok(())
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, AppError> {
        Ok(self.settings.lock().unwrap().get(key).cloned())
    }

    async fn set_setting(&self, key: &str, value: &str) -> Result<(), AppError> {
        self.settings
            .lock()
            .unwrap()
            .insert(key.into(), value.into());
        Ok(())
    }
}
