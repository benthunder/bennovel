use super::langs::GENRES;
use super::{AiParallel, Prefs, TranslateSettingsRepo};
use crate::shared::AppError;

/// Parts of a chapter sent to the LLM at the same time, when the user has not set it.
pub const PARALLEL_DEFAULT: usize = 3;
/// The range the user can set it in (Profile → advanced settings): at least one
/// request, and not so many that the provider's rate limit turns them down.
pub const PARALLEL_MIN: usize = 1;
pub const PARALLEL_MAX: usize = 10;
/// Where the setting is kept (`sync_state`, so it goes into backups with the library).
const PARALLEL_KEY: &str = "translate_parallel";
/// Instructions the user may write for a book, in characters.
const MAX_INSTRUCTIONS: usize = 2000;

/// A book's genre and instructions, and how many parts go to the LLM at once.
pub struct TranslateSettingsService<R: TranslateSettingsRepo> {
    repo: R,
}

impl<R: TranslateSettingsRepo> TranslateSettingsService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    pub async fn prefs(&self, novel_id: i64) -> Result<Prefs, AppError> {
        Ok(self.repo.prefs(novel_id).await?.unwrap_or_default())
    }

    /// Keeps a book's genre (an unknown one is none) and instructions (trimmed, cut to
    /// `MAX_INSTRUCTIONS`).
    pub async fn set_prefs(&self, novel_id: i64, prefs: &Prefs) -> Result<(), AppError> {
        let kept = Prefs {
            genre: match GENRES.contains(&prefs.genre.as_str()) {
                true => prefs.genre.clone(),
                false => String::new(),
            },
            instructions: prefs
                .instructions
                .trim()
                .chars()
                .take(MAX_INSTRUCTIONS)
                .collect(),
        };
        self.repo.set_prefs(novel_id, &kept).await
    }

    /// The "translation threads" setting with its range; the default when not set or
    /// unreadable.
    pub async fn parallel(&self) -> Result<AiParallel, AppError> {
        let value = self
            .repo
            .setting(PARALLEL_KEY)
            .await?
            .and_then(|v| v.trim().parse::<usize>().ok())
            .map(|n| n.clamp(PARALLEL_MIN, PARALLEL_MAX))
            .unwrap_or(PARALLEL_DEFAULT);
        Ok(parallel_of(value))
    }

    /// Saves it, brought into its range; returns what was saved.
    pub async fn set_parallel(&self, n: usize) -> Result<AiParallel, AppError> {
        let n = n.clamp(PARALLEL_MIN, PARALLEL_MAX);
        self.repo.set_setting(PARALLEL_KEY, &n.to_string()).await?;
        Ok(parallel_of(n))
    }
}

fn parallel_of(value: usize) -> AiParallel {
    AiParallel {
        value,
        default: PARALLEL_DEFAULT,
        min: PARALLEL_MIN,
        max: PARALLEL_MAX,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeTranslateSettingsRepo;

    fn service() -> TranslateSettingsService<FakeTranslateSettingsRepo> {
        TranslateSettingsService::new(FakeTranslateSettingsRepo::default())
    }

    #[tokio::test]
    async fn the_translation_threads_setting_is_kept_in_its_range() {
        let s = service();
        assert_eq!(s.parallel().await.unwrap().value, PARALLEL_DEFAULT);
        assert_eq!(s.set_parallel(6).await.unwrap().value, 6);
        assert_eq!(s.parallel().await.unwrap().value, 6);
        assert_eq!(s.set_parallel(0).await.unwrap().value, PARALLEL_MIN);
        assert_eq!(s.set_parallel(99).await.unwrap().value, PARALLEL_MAX);
        assert_eq!(s.parallel().await.unwrap().value, PARALLEL_MAX);
        s.repo.set_setting(PARALLEL_KEY, "abc").await.unwrap();
        assert_eq!(s.parallel().await.unwrap().value, PARALLEL_DEFAULT);
    }

    #[tokio::test]
    async fn prefs_keep_a_known_genre_and_trimmed_instructions() {
        let s = service();
        assert_eq!(s.prefs(1).await.unwrap(), Prefs::default());
        let p = Prefs {
            genre: "xianxia".into(),
            instructions: "  Gọi là \"Lâm thiếu\".  ".into(),
        };
        s.set_prefs(1, &p).await.unwrap();
        let kept = s.prefs(1).await.unwrap();
        assert_eq!(
            (kept.genre.as_str(), kept.instructions.as_str()),
            ("xianxia", "Gọi là \"Lâm thiếu\".")
        );
        let p = Prefs {
            genre: "space opera".into(),
            instructions: "x".repeat(3000),
        };
        s.set_prefs(1, &p).await.unwrap();
        let kept = s.prefs(1).await.unwrap();
        assert_eq!((kept.genre.as_str(), kept.instructions.len()), ("", 2000));
    }
}
