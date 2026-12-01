//! What a folder's file names say about the book: its title and each chapter's.

use crate::shared::{file_stem, percent_decode};

/// Words that come before a chapter number in file names, dropped from the end of
/// the book title the names share ("Đấu Phá - Chương " → "Đấu Phá").
const CHAPTER_WORDS: &[&[&str]] = &[
    &[
        "chương", "chuong", "chapter", "chap", "ch", "hồi", "hoi", "c",
    ],
    &["tập", "tap", "episode", "ep", "phần", "phan", "part"],
];

/// The file name as the chapter title; none for Android's opaque names ("msf:1234").
pub fn chapter_title(name: &str) -> Option<String> {
    let name = name.trim();
    let opaque = name.split_once(':').is_some_and(|(k, v)| {
        !k.is_empty()
            && k.chars().all(|c| c.is_ascii_alphanumeric())
            && v.chars().all(|c| c.is_ascii_digit())
    });
    (!name.is_empty() && !opaque).then(|| name.to_string())
}

/// The folder holding every file, when the names tell (paths, and Android document
/// URIs like `…/document/primary%3ANovels%2FTruyen%2FChuong%201.txt`).
pub fn common_parent(names: &[String]) -> Option<String> {
    let parent = |name: &str| -> Option<String> {
        let name = match name.strip_prefix("content://") {
            Some(uri) => percent_decode(uri.rsplit_once("/document/")?.1),
            None => name.to_string(),
        };
        let mut parts = name.rsplit(['/', '\\']);
        parts.next()?;
        let dir = parts.next()?.rsplit(':').next()?.trim().to_string();
        (!dir.is_empty()).then_some(dir)
    };
    let first = parent(names.first()?)?;
    names[1..]
        .iter()
        .all(|n| parent(n).as_deref() == Some(&first))
        .then_some(first)
}

/// A title from what the file names share ("Đấu Phá - Chương 1", "Đấu Phá - Chương 2"
/// → "Đấu Phá"), or else the first file's name.
pub fn common_title(names: &[String]) -> String {
    let stems: Vec<String> = names.iter().map(|n| file_stem(n)).collect();
    let first = stems.first().cloned().unwrap_or_default();
    let mut prefix: Vec<char> = first.chars().collect();
    for s in stems.iter().skip(1) {
        let n = prefix
            .iter()
            .zip(s.chars())
            .take_while(|(a, b)| **a == *b)
            .count();
        prefix.truncate(n);
    }
    let prefix: String = prefix.into_iter().collect();
    // Drop a trailing chapter word and separators: "Đấu Phá - Chương " → "Đấu Phá".
    let mut title = prefix
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .to_string();
    loop {
        let trimmed = title.trim_end_matches([' ', '-', '_', '.', ':', '#', '(', '[']);
        let lower = trimmed.to_lowercase();
        let word = CHAPTER_WORDS.iter().flat_map(|w| w.iter()).find(|w| {
            lower.ends_with(*w) && !lower[..lower.len() - w.len()].ends_with(char::is_alphanumeric)
        });
        match word {
            Some(w) if trimmed.is_char_boundary(trimmed.len() - w.len()) => {
                title = trimmed[..trimmed.len() - w.len()].to_string()
            }
            _ => {
                title = trimmed.to_string();
                break;
            }
        }
    }
    if title.chars().filter(|c| c.is_alphanumeric()).count() >= 2 {
        title
    } else {
        first
    }
}

/// The title of a book made of `names`: the picked folder's name, else the folder the
/// names share, else the title the names share.
pub fn folder_title(folder: Option<String>, names: &[String]) -> String {
    folder
        .or_else(|| common_parent(names))
        .unwrap_or_else(|| common_title(names))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn opaque_names_have_no_title() {
        assert_eq!(chapter_title("msf:55"), None);
        assert_eq!(chapter_title("Chương 3: Ba"), Some("Chương 3: Ba".into()));
    }

    #[test]
    fn titles_from_names() {
        assert_eq!(
            common_parent(&names(&[
                "/a/Đấu Phá/Chương 1.txt",
                "/a/Đấu Phá/Chương 2.txt"
            ])),
            Some("Đấu Phá".into())
        );
        assert_eq!(
            common_parent(&names(&[
                "content://com.android.externalstorage.documents/document/primary%3ANovels%2FTruyen%2FC1.txt",
                "content://com.android.externalstorage.documents/document/primary%3ANovels%2FTruyen%2FC2.txt",
            ])),
            Some("Truyen".into())
        );
        assert_eq!(
            common_parent(&names(&[
                "content://x/document/msf%3A1",
                "content://x/document/msf%3A2"
            ])),
            None
        );
        assert_eq!(common_parent(&names(&["/a/x/1.txt", "/a/y/2.txt"])), None);
        assert_eq!(
            common_title(&names(&[
                "/Đấu Phá - Chương 1.txt",
                "/Đấu Phá - Chương 12.txt"
            ])),
            "Đấu Phá"
        );
        assert_eq!(
            common_title(&names(&["/Chapter 1.txt", "/Chapter 2.txt"])),
            "Chapter 1"
        );
    }

    #[test]
    fn a_folders_title_is_its_name_then_the_shared_folder() {
        let names = vec!["/a/Truyen/1.txt".to_string(), "/a/Truyen/2.txt".to_string()];
        assert_eq!(folder_title(Some("Picked".into()), &names), "Picked");
        assert_eq!(folder_title(None, &names), "Truyen");
    }
}
