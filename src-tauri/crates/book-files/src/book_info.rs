use crate::{BookFormat, SectionMeta};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookInfo {
    pub id: u32,
    pub format: BookFormat,
    pub title: Option<String>,
    pub sections: Vec<SectionMeta>,
    /// Pages can be shown as pictures (PDF, DjVu).
    pub page_images: bool,
}
