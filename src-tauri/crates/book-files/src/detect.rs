use crate::{BookError, BookFormat};

/// Picks the format from the extension, or from the first bytes when there is none.
pub fn detect(ext: &str, head: &[u8]) -> Result<BookFormat, BookError> {
    use BookFormat::*;
    let by_ext = match ext {
        "epub" => Some(Epub),
        "pdf" => Some(Pdf),
        "txt" | "text" => Some(Txt),
        "html" | "htm" | "xhtml" => Some(Html),
        "mht" | "mhtml" => Some(Mht),
        "md" | "markdown" => Some(Markdown),
        "fb2" => Some(Fb2),
        "docx" => Some(Docx),
        "odt" => Some(Odt),
        "rtf" => Some(Rtf),
        "mobi" | "azw" | "azw3" | "prc" | "pdb" => Some(Mobi),
        "chm" => Some(Chm),
        "djvu" | "djv" => Some(Djvu),
        "umd" => return Err(BookError::NotYet("UMD")),
        _ => None,
    };
    if let Some(f) = by_ext {
        return Ok(f);
    }
    let lower = String::from_utf8_lossy(&head[..head.len().min(2048)]).to_ascii_lowercase();
    Ok(if head.starts_with(b"%PDF-") {
        Pdf
    } else if head.starts_with(b"PK") {
        zip_kind(head)
    } else if head
        .get(60..68)
        .is_some_and(|k| k == b"BOOKMOBI" || k == b"TEXtREAd")
    {
        Mobi
    } else if head.starts_with(b"ITSF") {
        Chm
    } else if head.starts_with(b"AT&TFORM") {
        Djvu
    } else if head.starts_with(&[0x89, 0x9B, 0x9A, 0xDE]) {
        return Err(BookError::NotYet("UMD"));
    } else if head.starts_with(b"{\\rtf") {
        Rtf
    } else if lower.contains("<fictionbook") {
        Fb2
    } else if lower.contains("multipart/related") || lower.starts_with("mime-version:") {
        Mht
    } else if lower.contains("<html") || lower.contains("<!doctype html") {
        Html
    } else {
        Txt
    })
}

/// EPUB and ODT start with a stored `mimetype` entry; DOCX has `word/`.
fn zip_kind(head: &[u8]) -> BookFormat {
    let name_len = head
        .get(26..28)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let extra_len = head
        .get(28..30)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
    if head.get(30..30 + name_len) == Some(b"mimetype") {
        let at = 30 + name_len + extra_len;
        if head
            .get(at..)
            .is_some_and(|m| m.starts_with(b"application/vnd.oasis.opendocument.text"))
        {
            return BookFormat::Odt;
        }
        return BookFormat::Epub;
    }
    if head.windows(5).any(|w| w == b"word/")
        || head.windows(19).any(|w| w == b"[Content_Types].xml")
    {
        return BookFormat::Docx;
    }
    BookFormat::Epub
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_format_by_extension_then_content() {
        use BookFormat::*;
        assert_eq!(detect("azw3", b"").unwrap(), Mobi);
        assert_eq!(detect("htm", b"").unwrap(), Html);
        assert!(matches!(detect("umd", b""), Err(BookError::NotYet("UMD"))));
        // Content URIs have no extension: sniff the first bytes.
        assert_eq!(detect("", b"%PDF-1.7").unwrap(), Pdf);
        assert_eq!(detect("", b"AT&TFORM\0\0").unwrap(), Djvu);
        assert_eq!(detect("", b"ITSF\x03").unwrap(), Chm);
        assert_eq!(detect("", b"{\\rtf1\\ansi").unwrap(), Rtf);
        assert_eq!(
            detect("", b"<?xml version=\"1.0\"?><FictionBook>").unwrap(),
            Fb2
        );
        assert_eq!(detect("", b"<!DOCTYPE html><html>").unwrap(), Html);
        assert_eq!(detect("", "Chương 1\nNội dung".as_bytes()).unwrap(), Txt);
        let mut mobi = vec![0u8; 78];
        mobi[60..68].copy_from_slice(b"BOOKMOBI");
        assert_eq!(detect("", &mobi).unwrap(), Mobi);
        let mut odt = b"PK\x03\x04".to_vec();
        odt.resize(26, 0);
        odt.extend_from_slice(&[8, 0, 0, 0]);
        odt.extend_from_slice(b"mimetypeapplication/vnd.oasis.opendocument.text");
        assert_eq!(detect("", &odt).unwrap(), Odt);
    }
}
