//! A picture inside a chapter's text is the paragraph `IMAGE_MARK + key`.

/// Starts a paragraph that stands for a picture (U+FFFC OBJECT REPLACEMENT CHARACTER).
pub const IMAGE_MARK: char = '\u{FFFC}';

/// The paragraph standing for picture `key` (line breaks are not allowed in keys).
pub fn image_paragraph(key: &str) -> String {
    let mut p = String::with_capacity(key.len() + 3);
    p.push(IMAGE_MARK);
    p.extend(
        key.chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c }),
    );
    p
}

/// The picture key of a paragraph that stands for one.
pub fn image_key(paragraph: &str) -> Option<&str> {
    paragraph.strip_prefix(IMAGE_MARK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_paragraph_round_trips_its_key() {
        let p = image_paragraph("img\n1");
        assert_eq!(image_key(&p), Some("img 1"));
        assert_eq!(image_key("text"), None);
    }
}
