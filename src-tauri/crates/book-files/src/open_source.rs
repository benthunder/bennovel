use crate::{chm, detect, djvu, epub, extract, html, markdown, mobi, pdf, rtf, txt, xmldoc};
use crate::{BookError, BookFormat, BookSource, OpenCtx};

/// Opens a book in any supported format.
pub fn open_source(
    file: std::fs::File,
    ctx: &OpenCtx,
) -> Result<(BookFormat, Box<dyn BookSource>), BookError> {
    use std::io::{BufReader, Read, Seek, SeekFrom};
    let mut file = file;
    let mut head = vec![0u8; 4096];
    let mut n = 0;
    while n < head.len() {
        match file.read(&mut head[n..])? {
            0 => break,
            k => n += k,
        }
    }
    head.truncate(n);
    file.seek(SeekFrom::Start(0))?;

    let format = detect(&ctx.extension(), &head)?;
    let title = ctx.file_title();
    let cache = &ctx.cache_dir;
    // Folder that relative picture links in HTML/Markdown files point into.
    let base = ctx.path.as_deref().and_then(|p| p.parent());
    // CHM and DjVu readers need a file path; content URIs are copied to the cache first.
    let local = |file: std::fs::File,
                 ext: &str|
     -> Result<(std::path::PathBuf, Option<extract::TempCopy>), BookError> {
        match &ctx.path {
            Some(p) => Ok((p.clone(), None)),
            None => {
                let copy = extract::TempCopy::of(file, cache, ext)?;
                Ok((copy.0.clone(), Some(copy)))
            }
        }
    };
    let source: Box<dyn BookSource> = match format {
        BookFormat::Pdf => Box::new(pdf::PdfBook::open(file, &ctx.pdfium_dirs)?),
        BookFormat::Epub => epub::open_file(file, cache)?,
        BookFormat::Txt => Box::new(txt::TxtBook::open(file, title)?),
        BookFormat::Html => Box::new(html::extract_html(file, cache, title, base)?),
        BookFormat::Mht => Box::new(html::extract_mht(file, cache, title)?),
        BookFormat::Markdown => Box::new(markdown::extract_markdown(file, cache, title, base)?),
        BookFormat::Fb2 => Box::new(xmldoc::extract_fb2(file, cache, title)?),
        BookFormat::Docx => Box::new(xmldoc::extract_docx(BufReader::new(file), cache, title)?),
        BookFormat::Odt => Box::new(xmldoc::extract_odt(BufReader::new(file), cache, title)?),
        BookFormat::Rtf => Box::new(rtf::extract_rtf(file, cache, title)?),
        BookFormat::Mobi => Box::new(mobi::extract_mobi(BufReader::new(file), cache, title)?),
        BookFormat::Chm => {
            let (path, copy) = local(file, "chm")?;
            Box::new(chm::ChmBook::open(&path, copy, title)?)
        }
        BookFormat::Djvu => {
            let (path, copy) = local(file, "djvu")?;
            Box::new(djvu::DjvuBook::open(&path, copy, title)?)
        }
    };
    Ok((format, source))
}
