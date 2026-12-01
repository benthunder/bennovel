//! A chapter's text as `chapter_translations.content` stored it before table
//! `segments` took over: a JSON array of blocks, one per paragraph, each `type` +
//! `content`:
//!
//! ```json
//! [
//!   {"type":"text","content":["Lâm Phong mở mắt.","\"Đây là đâu?\" hắn lẩm bẩm."]},
//!   {"type":"img","content":"img_0003"}
//! ]
//! ```
//!
//! A text block holds the paragraph's sentences (plain text, no HTML); an img block the
//! key of the picture. The rest of the app works with paragraphs (`encode` /
//! `paragraphs` convert), a picture paragraph being `IMAGE_MARK + key`.

use super::image_paragraph::{image_key, image_paragraph};
use super::sentences::{join, sentences};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "content", rename_all = "lowercase")]
pub enum Block {
    /// The sentences of a paragraph.
    Text(Vec<String>),
    /// The key of a picture in `chapter_images`.
    Img(String),
}

/// The blocks of paragraphs (a picture paragraph becomes an img block).
pub fn of_paragraphs<S: AsRef<str>>(paragraphs: &[S]) -> Vec<Block> {
    paragraphs
        .iter()
        .filter_map(|p| {
            let p = p.as_ref();
            if let Some(key) = image_key(p) {
                return Some(Block::Img(key.to_string()));
            }
            let sentences = sentences(p);
            (!sentences.is_empty()).then_some(Block::Text(sentences))
        })
        .collect()
}

/// The paragraphs of a stored `content`, one per block and in its place: None for a
/// block not translated yet (`null`). For the move to table `segments`.
pub fn slots(content: &str) -> Vec<Option<String>> {
    match serde_json::from_str::<Vec<Option<Block>>>(content.trim_start()) {
        Ok(blocks) => blocks
            .into_iter()
            .map(|b| {
                Some(match b? {
                    Block::Text(s) => join(&s),
                    Block::Img(key) => image_paragraph(&key),
                })
            })
            .collect(),
        Err(_) => paragraphs(content).into_iter().map(Some).collect(),
    }
}

/// What `content` stores for these paragraphs.
pub fn encode<S: AsRef<str>>(paragraphs: &[S]) -> String {
    serde_json::to_string(&of_paragraphs(paragraphs)).unwrap_or_else(|_| "[]".into())
}

/// The paragraphs of a stored `content`. Text from before blocks (paragraphs separated
/// by a blank line) is read too.
pub fn paragraphs(content: &str) -> Vec<String> {
    match serde_json::from_str::<Vec<Option<Block>>>(content.trim_start()) {
        Ok(blocks) => blocks
            .into_iter()
            .flatten()
            .map(|b| match b {
                Block::Text(s) => join(&s),
                Block::Img(key) => image_paragraph(&key),
            })
            .filter(|p| !p.is_empty())
            .collect(),
        Err(_) => content
            .replace("\r\n", "\n")
            .split("\n\n")
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect(),
    }
}

/// A segment row (type, content) for paragraph `p`; None for an empty one.
pub fn segment_of(p: &str) -> Option<(&'static str, String)> {
    if let Some(key) = image_key(p) {
        return Some(("img", key.to_string()));
    }
    let sentences = sentences(p);
    if sentences.is_empty() {
        return None;
    }
    Some(("text", serde_json::to_string(&sentences).ok()?))
}

/// The paragraph a segment row stands for (a picture is `IMAGE_MARK + key`).
pub fn segment_paragraph(kind: &str, content: &str) -> String {
    if kind == "img" {
        return image_paragraph(content);
    }
    match serde_json::from_str::<Vec<String>>(content) {
        Ok(sentences) => join(&sentences),
        Err(_) => content.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_paragraphs_and_a_picture() {
        let paragraphs = [
            "Lâm Phong mở mắt, ánh nắng chiếu qua khe cửa. \"Đây là đâu?\" hắn lẩm bẩm.",
            "\u{FFFC}img_0003",
            "Ngoài sân, một lão giả râu bạc đang chậm rãi quét lá. Như thể ông đã đợi hắn từ lâu.",
        ];
        let stored = encode(&paragraphs);
        assert_eq!(
            stored,
            r#"[{"type":"text","content":["Lâm Phong mở mắt, ánh nắng chiếu qua khe cửa.","\"Đây là đâu?\" hắn lẩm bẩm."]},{"type":"img","content":"img_0003"},{"type":"text","content":["Ngoài sân, một lão giả râu bạc đang chậm rãi quét lá.","Như thể ông đã đợi hắn từ lâu."]}]"#
        );
        assert_eq!(super::paragraphs(&stored), paragraphs);
        // Plain text from before blocks reads the same.
        assert_eq!(super::paragraphs(&paragraphs.join("\n\n")), paragraphs);
        let zh = ["林动睁开眼睛。“这是哪里？”他喃喃道。"];
        assert_eq!(super::paragraphs(&encode(&zh)), zh);
    }

    #[test]
    fn a_chapter_half_translated_keeps_each_block_in_its_place() {
        let stored = r#"[{"type":"text","content":["Một.","Hai."]},null,{"type":"img","content":"k"},{"type":"text","content":[]}]"#;
        assert_eq!(
            slots(stored),
            vec![
                Some("Một. Hai.".to_string()),
                None,
                Some("\u{FFFC}k".into()),
                Some(String::new())
            ]
        );
        assert_eq!(paragraphs(stored), vec!["Một. Hai.", "\u{FFFC}k"]);
    }

    #[test]
    fn a_paragraph_round_trips_through_its_segment() {
        assert!(of_paragraphs(&["  ", ""]).is_empty());
        assert_eq!(segment_of(" "), None);
        for p in ["Một. Hai.", "\u{FFFC}k"] {
            let (kind, content) = segment_of(p).unwrap();
            assert_eq!(segment_paragraph(kind, &content), p);
        }
        assert_eq!(segment_paragraph("text", "plain"), "plain");
    }
}
