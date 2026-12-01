use bennovel_core::modules::books::ChapterNo;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct SectionMeta {
    /// Title from the table of contents, when the book has one for this section.
    pub label: Option<String>,
    /// First and last page (1-based) for PDF sections.
    pub pages: Option<[u32; 2]>,
    /// Chapter number to show ("Chương 12"), when the book knows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<ChapterNo>,
}
