use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};

/// The `library-import` event: chapters of the book `name` stored so far.
#[derive(Clone, Serialize)]
pub struct ImportProgress<'a> {
    name: &'a str,
    done: usize,
    total: usize,
}

impl ImportProgress<'_> {
    /// Reports each stored chapter of the book `name` to the app's windows.
    pub fn emitter<R: Runtime>(
        app: &AppHandle<R>,
        name: &str,
    ) -> impl FnMut(usize, usize) + Send + 'static {
        let app = app.clone();
        let name = name.to_string();
        move |done, total| {
            let _ = app.emit(
                "library-import",
                ImportProgress {
                    name: &name,
                    done,
                    total,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_its_counts() {
        let p = ImportProgress {
            name: "a",
            done: 1,
            total: 2,
        };
        assert_eq!(serde_json::to_value(&p).unwrap()["total"], 2);
    }
}
