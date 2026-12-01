//! The app's genre terms file, `<app data>/rag/genre-terms.sqlite`, for sync legacy code.

use super::GENRE_DATA;
use crate::shared::block_on;
use bennovel_core::modules::genre_terms::{GenreTerms, GenreTermsService};
use bennovel_core::shared::AppError;
use bennovel_infra::modules::genre_terms::{GenreTermsFile, SeaOrmGenreTermsStore};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The file, under the app's data folder.
const FILE: &str = "rag/genre-terms.sqlite";

/// Where the app keeps the file, set once the app knows its data folder.
static PATH: OnceLock<PathBuf> = OnceLock::new();
/// Whether `PATH` was checked (and built if needed) in this run.
static READY: Mutex<bool> = Mutex::new(false);

/// Sets the app's data folder and makes the file ready, off the caller's thread.
pub fn init(app_data: &Path) {
    let _ = PATH.set(app_data.join(FILE));
    std::thread::spawn(|| {
        if let Err(e) = ready() {
            eprintln!("genre terms: {e}");
        }
    });
}

/// The file, built if needed. None before `init` (tests, or no data folder).
fn ready() -> Result<Option<&'static Path>, AppError> {
    let Some(path) = PATH.get() else {
        return Ok(None);
    };
    let mut done = READY.lock().unwrap_or_else(|e| e.into_inner());
    if !*done {
        block_on(|| async { GenreTermsFile::new(path).ensure(&GENRE_DATA).await })?;
        *done = true;
    }
    Ok(Some(path.as_path()))
}

/// Runs the service on the file at `path`.
fn with_service<T: Send>(
    path: &Path,
    work: impl AsyncFnOnce(&GenreTermsService<SeaOrmGenreTermsStore>) -> Result<T, AppError> + Send,
) -> Result<T, AppError> {
    block_on(|| async move {
        let db = GenreTermsFile::new(path).open().await?;
        let service = GenreTermsService::new(SeaOrmGenreTermsStore::new(db));
        work(&service).await
    })
}

/// The terms of `genre` (and the global ones) for a translation into `lang`. Empty
/// when the file cannot be had: a translation goes on without it.
pub fn load(genre: &str, lang: &str) -> GenreTerms {
    let r = ready().and_then(|path| match path {
        Some(path) => load_from(path, genre, lang),
        None => Ok(GenreTerms::default()),
    });
    r.unwrap_or_else(|e| {
        eprintln!("genre terms: {e}");
        GenreTerms::default()
    })
}

fn load_from(path: &Path, genre: &str, lang: &str) -> Result<GenreTerms, AppError> {
    with_service(path, async |s| s.load(genre, lang).await)
}

/// Adds the phrases of `text` the vectors find close to a term, as spellings of it.
/// Adds nothing before `init` or when the file cannot be read.
pub fn near(terms: &mut GenreTerms, text: &str) -> usize {
    let r = ready().and_then(|path| match path {
        Some(path) => near_in(path, terms, text),
        None => Ok(0),
    });
    r.unwrap_or_else(|e| {
        eprintln!("genre terms near: {e}");
        0
    })
}

fn near_in(path: &Path, terms: &mut GenreTerms, text: &str) -> Result<usize, AppError> {
    with_service(path, async |s| s.near(terms, text).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(name: &str) -> PathBuf {
        let path = bennovel_book_files::testing::test_dir()
            .join(format!("genre-terms-{name}-{}.sqlite", std::process::id()));
        block_on(|| async { GenreTermsFile::new(&path).build(&GENRE_DATA).await }).unwrap();
        path
    }

    #[test]
    fn a_part_gets_the_terms_it_names_in_every_source_language() {
        let path = built("find");
        let terms = load_from(&path, "wuxia", "vi").unwrap();
        let found = terms.found("Chưởng môn võ đang tông tới. 武当派弟子 và 师兄. 사천당가의 무당파. He left Sichuan for the Wudang Sect.");
        assert_eq!(
            found,
            vec![
                ("Võ Đang tông", "Võ Đang phái"),
                ("武当派", "Võ Đang phái"),
                ("师兄", "sư huynh"),
                ("사천당가", "Tứ Xuyên Đường gia"),
                ("무당파", "Võ Đang phái"),
                ("Sichuan", "Tứ Xuyên"),
                ("Wudang Sect", "Võ Đang phái"),
            ]
        );
        let prompt = terms.prompt("Người của Võ Đang tông tới.");
        assert!(prompt.contains("- Võ Đang tông → Võ Đang phái"), "{prompt}");
        assert!(
            prompt.contains("→ tông:"),
            "wuxia gets the suffix rules: {prompt}"
        );
        // Only the kinds the part names, and none for a part that names no organisation.
        assert!(!prompt.contains("→ bang:"), "{prompt}");
        assert!(terms.prompt("武当派弟子").contains("→ phái:"));
        assert!(terms.prompt("화산파의 검수").contains("→ phái:"));
        assert!(terms.prompt("the Wudang Sect").contains("→ phái:"));
        for plain in [
            "Hắn rút kiếm.",
            "그는 질문을 했다. 학교 앞 상점.",
            "the sect",
        ] {
            let p = terms.prompt(plain);
            assert!(!p.contains("Loại tổ chức"), "{plain}: {p}");
            assert!(p.contains("Tokyo"), "{p}");
        }
        // English, and the book's own glossary wins.
        let en = load_from(&path, "wuxia", "en").unwrap();
        assert_eq!(en.found("少林寺"), vec![("少林寺", "Shaolin Temple")]);
        let mine = en.without(&[("少林寺".into(), "Shaolin Monastery".into())]);
        assert!(mine.found("少林寺").is_empty());
        // Another genre gets the global names but not wuxia's own terms nor the suffixes.
        let romance = load_from(&path, "romance", "vi").unwrap();
        assert!(romance.found("内功").is_empty());
        assert_eq!(romance.found("四川"), vec![("四川", "Tứ Xuyên")]);
        assert!(!romance.prompt("x").contains("→ phái:"));
        let xx = load_from(&path, "xianxia", "vi").unwrap();
        assert_eq!(
            xx.found("筑基 师兄"),
            vec![("筑基", "Trúc Cơ"), ("师兄", "sư huynh")]
        );
    }

    #[test]
    fn the_vectors_find_a_spelling_the_table_does_not_have() {
        let path = built("vec");
        let mut terms = load_from(&path, "wuxia", "vi").unwrap();
        let text = "Hắn là đệ tử Vo Dang Tong, từng tới Nga Mi Tong, quen người Cái Bang và Wu-dang Sect. Võ Đang hôm nay vắng.";
        assert!(terms.found("Vo Dang Tong").is_empty());
        assert_eq!(near_in(&path, &mut terms, text).unwrap(), 3);
        let found = terms.found(text);
        assert!(
            found.contains(&("Vo Dang Tong", "Võ Đang phái")),
            "{found:?}"
        );
        assert!(
            found.contains(&("Wu-dang Sect", "Võ Đang phái")),
            "{found:?}"
        );
        assert!(found.contains(&("Nga Mi Tong", "Nga Mi phái")), "{found:?}");
    }

    #[test]
    fn nothing_before_init() {
        assert!(load("wuxia", "vi").found("师兄").is_empty());
        assert_eq!(near(&mut GenreTerms::default(), "Vo Dang Tong"), 0);
    }
}
