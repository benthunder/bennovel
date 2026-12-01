//! Folder imports: a folder of chapter files becomes one book (`FolderBook`).

use super::{import_book, walk_book_files, FolderBook, ImportProgress, Opener};
use crate::modules::reader::open_picked;
use bennovel_book_files::{open_source, BookError};
use bennovel_core::modules::books::folder_title;
use tauri::{AppHandle, Runtime};
use tauri_plugin_fs::FilePath;

/// Imports `files` (display name, file) as one book, a file per chapter.
pub fn import_files<R: Runtime>(
    app: &AppHandle<R>,
    db_file: &std::path::Path,
    title: String,
    files: Vec<(String, FilePath)>,
) -> Result<i64, BookError> {
    let (names, files): (Vec<String>, Vec<FilePath>) = files.into_iter().unzip();
    let app2 = app.clone();
    let open: Opener = Box::new(move |i| {
        let (file, ctx) = open_picked(&app2, files[i].clone())?;
        open_source(file, &ctx)
    });
    let (format, mut book) = FolderBook::new(title.clone(), &names, open)?;
    let progress = ImportProgress::emitter(app, &title);
    Ok(import_book(db_file, format, &mut book, &title, progress)?)
}

/// The book files to import and the book title (the folder's name). A folder is
/// expanded to every book file in it and its subfolders.
pub fn folder_files(paths: Vec<FilePath>) -> Result<(String, Vec<FilePath>), BookError> {
    let mut files = Vec::new();
    let mut title = None;
    for path in paths {
        match &path {
            FilePath::Path(dir) if dir.is_dir() => {
                title = dir.file_name().map(|n| n.to_string_lossy().into_owned());
                let mut found = Vec::new();
                walk_book_files(dir, &mut found)?;
                files.extend(found.into_iter().map(FilePath::Path));
            }
            _ => files.push(path),
        }
    }
    if files.is_empty() {
        return Err(BookError::Parse("no book files in this folder".into()));
    }
    let names: Vec<String> = files.iter().map(|f| f.to_string()).collect();
    Ok((folder_title(title, &names), files))
}

/// Collects the book files of a document-tree folder and its subfolders, named by
/// their path inside the picked folder ("Truyện/Quyển 1/Chương 1.txt").
#[cfg(target_os = "android")]
pub fn walk_tree<R: Runtime>(
    picker: &tauri_plugin_folder_picker::FolderPicker<R>,
    tree: &str,
    id: &str,
    path: &str,
    out: &mut Vec<(String, FilePath)>,
) -> Result<(), BookError> {
    for entry in picker.list(tree, id).map_err(BookError::Parse)? {
        if entry.name.starts_with('.') {
            continue;
        }
        let name = format!("{path}/{}", entry.name);
        if entry.dir {
            walk_tree(picker, tree, &entry.id, &name, out)?;
        } else if bennovel_core::modules::books::is_book_file(&entry.name) {
            // Parsing a path never fails (its error type is `Infallible`).
            let Ok(uri) = entry.uri.parse::<FilePath>();
            out.push((name, uri));
        }
    }
    Ok(())
}

/// Android: picks a folder in the system picker and imports the book files in it
/// and its subfolders as one book; None when the picker is cancelled.
#[cfg(target_os = "android")]
pub fn import_picked_tree<R: Runtime>(
    app: &AppHandle<R>,
    db_file: &std::path::Path,
) -> Result<Option<i64>, BookError> {
    use tauri::Manager;
    use tauri_plugin_folder_picker::FolderPicker;
    let picker = app.state::<FolderPicker<R>>();
    let Some(root) = picker.pick().map_err(BookError::Parse)? else {
        return Ok(None);
    };
    let mut files = Vec::new();
    walk_tree(&picker, &root.tree, &root.id, &root.name, &mut files)?;
    if files.is_empty() {
        return Err(BookError::Parse("no book files in this folder".into()));
    }
    let title = if root.name.is_empty() {
        let names: Vec<String> = files.iter().map(|(n, _)| n.clone()).collect();
        bennovel_core::modules::books::common_title(&names)
    } else {
        root.name.clone()
    };
    import_files(app, db_file, title, files).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_expands_to_its_book_files_and_names_the_book() {
        let dir = bennovel_book_files::testing::test_dir()
            .join(format!("folder-files-{}", std::process::id()))
            .join("Truyen");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("1.txt"), "a").unwrap();
        std::fs::write(dir.join("note.jpg"), "x").unwrap();
        let (title, files) = folder_files(vec![FilePath::Path(dir.clone())]).unwrap();
        assert_eq!(title, "Truyen");
        assert_eq!(files.len(), 1);
    }

    #[test]
    fn an_empty_folder_is_an_error() {
        assert!(folder_files(vec![]).is_err());
    }
}
