/// Where a book comes from and where it may put cache files.
pub struct OpenCtx {
    /// The path or URI as picked, used for the extension and the fallback title.
    pub name: String,
    /// A real file path, when there is one (not for Android content URIs).
    pub path: Option<std::path::PathBuf>,
    pub cache_dir: std::path::PathBuf,
    pub pdfium_dirs: Vec<std::path::PathBuf>,
}

impl OpenCtx {
    /// File name without extension, for books that carry no title.
    pub(crate) fn file_title(&self) -> Option<String> {
        if self.name.starts_with("content://") {
            return None;
        }
        let file = self.name.rsplit(['/', '\\']).next()?;
        let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
        (!stem.is_empty()).then(|| stem.to_string())
    }

    pub fn extension(&self) -> String {
        let file = self.name.rsplit(['/', '\\']).next().unwrap_or_default();
        file.rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default()
    }
}
