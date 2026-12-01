use super::image::{self, Image};
use super::text::{decode_entities, html_to_paragraphs};
use super::{BookError, BookSource, Section, SectionMeta};
use ::epub::doc::{EpubDoc, NavPoint};
use std::collections::HashMap;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};

/// One section: a whole spine file, or the part of it between two TOC anchors when
/// the TOC points at several chapters inside one file.
struct Part {
    spine: usize,
    /// Byte range in the file's text, when only part of it belongs here.
    range: Option<(usize, usize)>,
    label: Option<String>,
    /// Whole spine files that follow and belong to the same chapter (files the TOC
    /// does not point to, such as the second half of a chapter split in two).
    more: Vec<usize>,
}

/// A TOC entry: the file it points to (path in the ZIP), its #fragment and title.
struct TocEntry {
    path: String,
    fragment: Option<String>,
    label: String,
}

/// EPUB read chapter by chapter from the ZIP; opening reads the manifest and TOC
/// (and only the files that hold several chapters, to find where they start).
pub struct EpubBook<R: Read + Seek> {
    doc: EpubDoc<R>,
    parts: Vec<Part>,
    /// Whether `cover` may read a whole page to find its first picture.
    small_pages: bool,
}

impl<R: Read + Seek + Send> EpubBook<R> {
    pub fn open(reader: R) -> Result<Self, BookError> {
        let mut doc = open_doc(reader)?;
        let by_spine = toc_by_spine(&mut doc);
        let parts = parts(&mut doc, by_spine);
        Ok(Self {
            doc,
            parts,
            small_pages: true,
        })
    }

    /// The text of spine file `index`.
    fn spine_text(&mut self, index: usize) -> Result<(String, String), BookError> {
        let idref = self
            .doc
            .spine
            .get(index)
            .ok_or(BookError::NoSection(index))?
            .idref
            .clone();
        let (html, _mime) = self
            .doc
            .get_resource_str(&idref)
            .ok_or_else(|| BookError::Parse(format!("missing chapter {idref}")))?;
        let path = self
            .doc
            .resources
            .get(&idref)
            .map(|r| r.path.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        Ok((html, path))
    }
}

/// Spine files larger than this (uncompressed) are not read whole: the book is then
/// streamed out of the ZIP once into the cache folder, cut by its TOC and into
/// ~64 KB sections, like MOBI. Moon+ Reader also splits chapters over 1 MB.
const BIG_FILE: u64 = 1024 * 1024;

/// Opens an EPUB file: read chapter by chapter from the ZIP, or extracted when a
/// spine file is too big to read whole, or repaired when its package is broken XML.
pub fn open_file(
    file: std::fs::File,
    cache_dir: &std::path::Path,
) -> Result<Box<dyn BookSource>, BookError> {
    use std::io::BufReader;
    let copy = file.try_clone()?;
    let mut doc = match open_doc(BufReader::new(file)) {
        Ok(doc) => doc,
        // A package file that is not well-formed XML: retry with it repaired.
        Err(e @ BookError::Parse(_)) => {
            return open_repaired(BufReader::new(copy))
                .map(|b| Box::new(b) as Box<dyn BookSource>)
                .map_err(|_| e)
        }
        Err(e) => return Err(e),
    };
    let mut zip =
        zip::ZipArchive::new(BufReader::new(copy)).map_err(|e| BookError::Parse(e.to_string()))?;
    let big = (0..doc.spine.len())
        .filter_map(|i| spine_path(&doc, i))
        .any(|p| zip_entry(&mut zip, &p).is_some_and(|e| e.size() > BIG_FILE));
    let by_spine = toc_by_spine(&mut doc);
    if !big {
        let parts = parts(&mut doc, by_spine);
        return Ok(Box::new(EpubBook {
            doc,
            parts,
            small_pages: true,
        }));
    }
    let extracted = extract_big(&doc, by_spine, &mut zip, cache_dir)?;
    let mut book = EpubBook {
        doc,
        parts: Vec::new(),
        small_pages: false,
    };
    Ok(Box::new(BigEpub {
        title: book.title(),
        author: book.author(),
        description: book.description(),
        cover: book.cover(),
        text: extracted,
    }))
}

/// The ZIP entry at `path`, also when the manifest percent-encodes the name.
fn zip_entry<'a, Z: Read + Seek>(
    zip: &'a mut zip::ZipArchive<Z>,
    path: &str,
) -> Option<zip::read::ZipFile<'a, Z>> {
    let name = if zip.index_for_name(path).is_some() {
        path.to_string()
    } else {
        image::percent_decode(path)
    };
    zip.by_name(&name).ok()
}

/// Streams every spine file through the HTML reader into a cache text file: a new
/// section at each file and each TOC anchor (named by its entry), or at each
/// `<h1>`–`<h3>` in a file the TOC has no anchors in, and every ~64 KB.
/// Pictures are copied out after the text.
fn extract_big<Z: Read + Seek, R: Read + Seek>(
    doc: &EpubDoc<R>,
    mut by_spine: HashMap<usize, Vec<TocEntry>>,
    zip: &mut zip::ZipArchive<Z>,
    cache_dir: &std::path::Path,
) -> Result<super::extract::ExtractedBook, BookError> {
    use super::extract::Sink;
    use super::text::{Block, HtmlText};
    let mut sink = Sink::new(cache_dir)?;
    sink.title = doc.get_title();
    let mut buf = vec![0u8; 64 * 1024];
    let mut inline_pictures = 0usize;
    let has_toc = !by_spine.is_empty();
    let merge = toc_is_by_chapter(doc.spine.len(), &by_spine);
    let mut in_chapter = false;
    for i in 0..doc.spine.len() {
        let Some(path) = spine_path(doc, i) else {
            continue;
        };
        let entries = by_spine.remove(&i).unwrap_or_default();
        match entries.first() {
            Some(e) => {
                sink.start_section(Some(&e.label));
                in_chapter = true;
            }
            // A file the TOC skips continues the chapter before it.
            None if merge && in_chapter => {}
            None => sink.start_section(None),
        }
        let labels: HashMap<String, String> = entries
            .iter()
            .skip(1)
            .filter_map(|e| Some((e.fragment.clone()?, e.label.clone())))
            .collect();
        let Some(mut entry) = zip_entry(zip, &path) else {
            continue;
        };
        let mut parser = HtmlText::default();
        parser.anchors = labels.keys().cloned().collect();
        let mut err = Ok(());
        let mut emit = |b: Block| {
            if err.is_err() {
                return;
            }
            err = match b {
                Block::Text(t) => sink.paragraph(&t),
                // Without a TOC, headings start the chapters.
                Block::Heading(t) if !has_toc => sink.chapter(&t),
                Block::Heading(t) => sink.paragraph(&t),
                Block::Anchor(id) => {
                    sink.start_section(labels.get(&id).map(String::as_str));
                    Ok(())
                }
                Block::Image(src) => match image::data_uri(&src) {
                    Some(bytes) => {
                        inline_pictures += 1;
                        sink.picture(&format!("data{inline_pictures}"), &bytes)
                    }
                    None if !src.contains("://") => sink.image(&image::resolve(&path, &src)),
                    None => Ok(()),
                },
            };
        };
        let mut decoder: Option<encoding_rs::Decoder> = None;
        let mut text = String::new();
        loop {
            let n = entry.read(&mut buf)?;
            let dec = decoder.get_or_insert_with(|| {
                let (enc, _) = super::html::html_encoding(&buf[..n]);
                enc.new_decoder()
            });
            text.clear();
            text.reserve(dec.max_utf8_buffer_length(n).unwrap_or(n * 3));
            let _ = dec.decode_to_string(&buf[..n], &mut text, n == 0);
            parser.feed(&text, &mut emit);
            if n == 0 {
                parser.finish(&mut emit);
                break;
            }
        }
        err?;
    }
    for key in sink.missing_images() {
        let Some(mut entry) = zip_entry(zip, &key) else {
            continue;
        };
        if entry.size() > super::extract::MAX_IMAGE {
            continue;
        }
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut bytes)?;
        sink.save_image(&key, &bytes)?;
    }
    sink.finish()
}

/// An EPUB read from its extracted text, keeping what the package says about it.
struct BigEpub {
    title: Option<String>,
    author: Option<String>,
    description: Option<String>,
    cover: Option<Image>,
    text: super::extract::ExtractedBook,
}

impl BookSource for BigEpub {
    fn title(&self) -> Option<String> {
        self.title.clone()
    }
    fn author(&self) -> Option<String> {
        self.author.clone()
    }
    fn description(&self) -> Option<String> {
        self.description.clone()
    }
    fn cover(&mut self) -> Option<Image> {
        self.cover.clone()
    }
    fn sections(&self) -> Vec<SectionMeta> {
        self.text.sections()
    }
    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        self.text.load(index)
    }
    fn image(&mut self, key: &str) -> Result<Image, BookError> {
        self.text.image(key)
    }
}

fn open_doc<R: Read + Seek>(reader: R) -> Result<EpubDoc<R>, BookError> {
    EpubDoc::from_reader(reader).map_err(|e| BookError::Parse(e.to_string()))
}

/// The ZIP path of spine file `i`.
fn spine_path<R: Read + Seek>(doc: &EpubDoc<R>, i: usize) -> Option<String> {
    let idref = &doc.spine.get(i)?.idref;
    let path = doc
        .resources
        .get(idref)?
        .path
        .to_string_lossy()
        .replace('\\', "/");
    Some(image::resolve("", &path))
}

/// TOC entries (NCX, else the EPUB 3 navigation document) by spine position, in
/// order, without repeated anchors.
fn toc_by_spine<R: Read + Seek>(doc: &mut EpubDoc<R>) -> HashMap<usize, Vec<TocEntry>> {
    let mut toc = Vec::new();
    flatten_ncx(&doc.toc, &mut toc);
    if toc.is_empty() {
        toc = nav_toc(doc);
    }
    let spine_of: HashMap<String, usize> = (0..doc.spine.len())
        .filter_map(|i| Some((spine_path(doc, i)?, i)))
        .collect();
    let mut by_spine: HashMap<usize, Vec<TocEntry>> = HashMap::new();
    for e in toc {
        if let Some(&i) = spine_of.get(&e.path) {
            let entries = by_spine.entry(i).or_default();
            if !entries.iter().any(|x| x.fragment == e.fragment) {
                entries.push(e);
            }
        }
    }
    by_spine
}

/// Opens an EPUB whose package or TOC file is not well-formed XML (a bare `&`, an
/// HTML entity such as `&nbsp;`): the ZIP is copied into memory with those files
/// repaired. Only used after a normal open failed.
pub fn open_repaired(mut reader: impl Read + Seek) -> Result<EpubBook<Cursor<Vec<u8>>>, BookError> {
    let err = |e: zip::result::ZipError| BookError::Parse(e.to_string());
    reader.seek(SeekFrom::Start(0))?;
    let mut zip = zip::ZipArchive::new(reader).map_err(err)?;
    // The XML files the EPUB reader parses, by entry index, when repairing changed them.
    let mut fixed = HashMap::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(err)?;
        let lower = entry.name().to_ascii_lowercase();
        if !(lower.ends_with(".opf")
            || lower.ends_with(".ncx")
            || lower == "meta-inf/container.xml")
        {
            continue;
        }
        let mut text = String::new();
        if entry.read_to_string(&mut text).is_ok() {
            let repaired = fix_xml_entities(&text);
            if repaired != text {
                fixed.insert(i, repaired);
            }
        }
    }
    if fixed.is_empty() {
        return Err(BookError::Parse("broken EPUB".into()));
    }
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        match fixed.remove(&i) {
            Some(text) => {
                let name = zip.by_index_raw(i).map_err(err)?.name().to_string();
                out.start_file(name, zip::write::SimpleFileOptions::default())
                    .map_err(err)?;
                out.write_all(text.as_bytes())?;
            }
            None => out
                .raw_copy_file(zip.by_index_raw(i).map_err(err)?)
                .map_err(err)?,
        }
    }
    let bytes = out.finish().map_err(err)?.into_inner();
    EpubBook::open(Cursor::new(bytes))
}

/// `&` that does not start an XML entity becomes `&amp;`; HTML-only entities
/// (`&nbsp;`, `&hellip;`…) become their characters.
fn fix_xml_entities(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let entity = rest[1..]
            .find(';')
            .filter(|&semi| semi <= 10)
            .map(|semi| &rest[..semi + 2]);
        match entity {
            Some(e)
                if matches!(e, "&amp;" | "&lt;" | "&gt;" | "&quot;" | "&apos;")
                    || e.starts_with("&#") =>
            {
                out.push_str(e);
                rest = &rest[e.len()..];
            }
            Some(e) if decode_entities(e) != e => {
                out.push_str(&decode_entities(e));
                rest = &rest[e.len()..];
            }
            _ => {
                out.push_str("&amp;");
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The `href` of `<reference type="cover">` in the OPF `<guide>`.
fn guide_cover(opf: &str) -> Option<String> {
    let lower = opf.to_ascii_lowercase();
    lower.match_indices("<reference").find_map(|(i, _)| {
        let end = lower[i..].find('>').map_or(lower.len(), |e| i + e);
        let tag = &opf[i + 1..end];
        let kind = image::attr(tag, "type")?;
        kind.eq_ignore_ascii_case("cover")
            .then(|| image::attr(tag, "href"))
            .flatten()
    })
}

/// NCX entries in reading order, nested ones after their parent.
fn flatten_ncx(points: &[NavPoint], out: &mut Vec<TocEntry>) {
    for p in points {
        let src = p.content.to_string_lossy().replace('\\', "/");
        let (file, fragment) = split_fragment(&src);
        let label = p.label.trim();
        if !label.is_empty() {
            out.push(TocEntry {
                path: image::resolve("", file),
                fragment,
                label: label.to_string(),
            });
        }
        flatten_ncx(&p.children, out);
    }
}

fn split_fragment(link: &str) -> (&str, Option<String>) {
    match link.split_once('#') {
        Some((file, f)) if !f.is_empty() => (file, Some(image::percent_decode(f))),
        Some((file, _)) => (file, None),
        None => (link, None),
    }
}

/// Entries of the `<nav epub:type="toc">` of an EPUB 3 navigation document.
fn nav_toc<R: Read + Seek>(doc: &mut EpubDoc<R>) -> Vec<TocEntry> {
    let Some(id) = doc.get_nav_id() else {
        return Vec::new();
    };
    let Some(path) = doc
        .resources
        .get(&id)
        .map(|r| r.path.to_string_lossy().replace('\\', "/"))
    else {
        return Vec::new();
    };
    let Some((html, _)) = doc.get_resource_str(&id) else {
        return Vec::new();
    };
    nav_entries(&html, &path)
}

/// Links inside the TOC `<nav>` of navigation document `html` (at ZIP path `path`).
fn nav_entries(html: &str, path: &str) -> Vec<TocEntry> {
    let lower = html.to_ascii_lowercase();
    // The <nav> marked as the TOC, else the first <nav>.
    let navs: Vec<usize> = lower.match_indices("<nav").map(|(i, _)| i).collect();
    let start = navs
        .iter()
        .copied()
        .find(|&i| {
            let tag_end = lower[i..].find('>').map_or(lower.len(), |e| i + e);
            let tag = &lower[i..tag_end];
            tag.contains("type=\"toc\"") || tag.contains("type='toc'")
        })
        .or_else(|| navs.first().copied());
    let Some(start) = start else {
        return Vec::new();
    };
    let end = lower[start..]
        .find("</nav")
        .map_or(lower.len(), |e| start + e);
    let section = &html[start..end];
    let lower_section = &lower[start..end];

    let mut out = Vec::new();
    let mut at = 0;
    while let Some(a) = lower_section[at..].find("<a").map(|i| at + i) {
        let Some(tag_end) = section[a..].find('>').map(|e| a + e) else {
            break;
        };
        let close = lower_section[tag_end..]
            .find("</a")
            .map_or(section.len(), |e| tag_end + e);
        at = close;
        let tag = &section[a + 1..tag_end];
        // "<abbr>" and friends are not links.
        if !tag[1..].starts_with(char::is_whitespace) {
            continue;
        }
        let Some(href) = image::attr(tag, "href") else {
            continue;
        };
        let label = html_to_paragraphs(&section[tag_end + 1..close], |_| None).join(" ");
        if label.trim().is_empty() || href.contains("://") {
            continue;
        }
        let (file, fragment) = split_fragment(&href);
        let file_path = if file.is_empty() {
            path.to_string()
        } else {
            image::resolve(path, file)
        };
        out.push(TocEntry {
            path: file_path,
            fragment,
            label: label.trim().to_string(),
        });
    }
    out
}

/// Whether the TOC lists chapters (not only a few volumes or parts): it points into
/// at least two files and one in four spine files. Only then are the files it skips
/// joined to the chapter before them.
fn toc_is_by_chapter(spine: usize, by_spine: &HashMap<usize, Vec<TocEntry>>) -> bool {
    by_spine.len() >= 2 && by_spine.len() * 4 >= spine
}

/// Sections in spine order. A file the TOC points into at several anchors is cut
/// at those anchors, each piece named by its entry; any other file is one section,
/// named by the first entry pointing into it. When the TOC lists chapters, a file it
/// does not point to is joined to the chapter before it.
fn parts<R: Read + Seek>(
    doc: &mut EpubDoc<R>,
    mut by_spine: HashMap<usize, Vec<TocEntry>>,
) -> Vec<Part> {
    let merge = toc_is_by_chapter(doc.spine.len(), &by_spine);
    let mut parts: Vec<Part> = Vec::with_capacity(doc.spine.len());
    for i in 0..doc.spine.len() {
        let entries = by_spine.remove(&i).unwrap_or_default();
        if entries.is_empty() && merge {
            if let Some(last) = parts.last_mut().filter(|p| p.label.is_some()) {
                last.more.push(i);
                continue;
            }
        }
        if entries.len() >= 2 {
            let idref = doc.spine[i].idref.clone();
            if let Some((html, _)) = doc.get_resource_str(&idref) {
                let split = split_at_anchors(&html, &entries);
                if split.len() >= 2 {
                    parts.extend(split.into_iter().map(|(range, label)| Part {
                        spine: i,
                        range: Some(range),
                        label: Some(label),
                        more: Vec::new(),
                    }));
                    continue;
                }
            }
        }
        let label = entries.into_iter().next().map(|e| e.label);
        // A TOC naming the same chapter again (a chapter split over two files, or
        // listed twice) continues that chapter.
        if let Some(last) = parts
            .last_mut()
            .filter(|p| same_title(p.label.as_deref(), label.as_deref()))
        {
            last.more.push(i);
            continue;
        }
        parts.push(Part {
            spine: i,
            range: None,
            label,
            more: Vec::new(),
        });
    }
    parts
}

/// Whether two TOC titles name the same chapter (both present, equal apart from
/// spacing and case).
pub(crate) fn same_title(a: Option<&str>, b: Option<&str>) -> bool {
    let norm = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    match (a, b) {
        (Some(a), Some(b)) => !a.trim().is_empty() && norm(a) == norm(b),
        _ => false,
    }
}

/// Byte ranges of `html` starting at each entry's anchor (the first piece starts at
/// the beginning of the file), keeping only anchors found in increasing order. An
/// entry with the title of the one before is the same chapter, and a piece with no
/// text (only up to the next anchor, e.g. a title the TOC points to separately)
/// joins the next piece, which keeps its own title.
fn split_at_anchors(html: &str, entries: &[TocEntry]) -> Vec<((usize, usize), String)> {
    let mut starts: Vec<(usize, &str)> = Vec::new();
    for (n, e) in entries.iter().enumerate() {
        let pos = if n == 0 {
            Some(0)
        } else {
            e.fragment.as_deref().and_then(|f| anchor_pos(html, f))
        };
        let Some(pos) = pos.filter(|&p| starts.last().is_none_or(|&(last, _)| p > last)) else {
            continue;
        };
        if starts
            .last()
            .is_some_and(|&(_, last)| same_title(Some(last), Some(&e.label)))
        {
            continue;
        }
        starts.push((pos, &e.label));
    }
    let mut n = 0;
    while n + 1 < starts.len() {
        let piece = &html[starts[n].0..starts[n + 1].0];
        if html_to_paragraphs(piece, |_| None).is_empty() {
            starts[n + 1].0 = starts[n].0;
            starts.remove(n);
        } else {
            n += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, &(start, label))| {
            let end = starts.get(n + 1).map_or(html.len(), |&(s, _)| s);
            ((start, end), label.to_string())
        })
        .collect()
}

/// Where the tag carrying `id="fragment"` (or `name=`) starts.
fn anchor_pos(html: &str, fragment: &str) -> Option<usize> {
    for attr in ["id", "name"] {
        for q in ['"', '\''] {
            let needle = format!("{attr}={q}{fragment}{q}");
            if let Some(at) = html.match_indices(&needle).map(|(i, _)| i).find(|&i| {
                // A whole attribute name: "data-id=" is not "id=".
                html[..i].ends_with(char::is_whitespace)
            }) {
                return html[..at].rfind('<');
            }
        }
    }
    None
}

impl<R: Read + Seek + Send> BookSource for EpubBook<R> {
    fn title(&self) -> Option<String> {
        self.doc.get_title()
    }

    fn author(&self) -> Option<String> {
        let names: Vec<&str> = self
            .doc
            .metadata
            .iter()
            .filter(|m| m.property == "creator")
            .map(|m| m.value.trim())
            .filter(|v| !v.is_empty())
            .collect();
        (!names.is_empty()).then(|| names.join(", "))
    }

    fn description(&self) -> Option<String> {
        let raw = &self.doc.mdata("description")?.value;
        // Often HTML, sometimes escaped HTML.
        let html = if raw.contains("&lt;") {
            decode_entities(raw)
        } else {
            raw.clone()
        };
        let text = html_to_paragraphs(&html, |_| None).join("\n\n");
        (!text.is_empty()).then_some(text)
    }

    /// Tried in turn, as Moon+ Reader does: the EPUB 3 `cover-image` or EPUB 2
    /// `<meta name="cover">`, a manifest picture named "cover", then the first picture
    /// of the cover page (`<guide><reference type="cover">`, else the first file).
    fn cover(&mut self) -> Option<Image> {
        let picture = |bytes: Vec<u8>| {
            let img = Image::sniff(bytes);
            (img.mime.starts_with("image/") && img.bytes.len() as u64 <= super::extract::MAX_IMAGE)
                .then_some(img)
        };
        let named = self.doc.get_cover_id().or_else(|| {
            let mut ids: Vec<&String> = self
                .doc
                .resources
                .iter()
                .filter(|(id, r)| {
                    r.mime.starts_with("image/")
                        && (id.to_lowercase().contains("cover")
                            || r.path.to_string_lossy().to_lowercase().contains("cover"))
                })
                .map(|(id, _)| id)
                .collect();
            ids.sort();
            ids.first().map(|id| id.to_string())
        });
        if let Some(img) = named
            .and_then(|id| self.doc.get_resource(&id))
            .and_then(|(bytes, _)| picture(bytes))
        {
            return Some(img);
        }

        if !self.small_pages {
            return None;
        }
        let root = self.doc.root_file.to_string_lossy().replace('\\', "/");
        let page = self
            .doc
            .get_resource_str_by_path(self.doc.root_file.clone())
            .and_then(|opf| guide_cover(&opf))
            .map(|href| image::resolve(&root, &href))
            .or_else(|| {
                let first = &self.doc.spine.first()?.idref;
                let path = self
                    .doc
                    .resources
                    .get(first)?
                    .path
                    .to_string_lossy()
                    .replace('\\', "/");
                Some(path)
            })?;
        let html = self.doc.get_resource_str_by_path(&page)?;
        let key = html_to_paragraphs(&html, |src| {
            (!src.contains("://") && !src.starts_with("data:")).then(|| image::resolve(&page, src))
        })
        .iter()
        .find_map(|p| image::key_of(p).map(String::from))?;
        self.doc.get_resource_by_path(&key).and_then(picture)
    }

    fn sections(&self) -> Vec<SectionMeta> {
        self.parts
            .iter()
            .map(|p| SectionMeta {
                label: p.label.clone(),
                pages: None,
                number: None,
            })
            .collect()
    }

    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        let part = self.parts.get(index).ok_or(BookError::NoSection(index))?;
        let range = part.range;
        let files: Vec<usize> = std::iter::once(part.spine)
            .chain(part.more.iter().copied())
            .collect();
        let mut paragraphs = Vec::new();
        for (n, spine) in files.into_iter().enumerate() {
            let (html, chapter) = self.spine_text(spine)?;
            let text = match range.filter(|_| n == 0) {
                Some((start, end)) => html.get(start..end.min(html.len())).unwrap_or_default(),
                None => &html,
            };
            // Picture links are relative to the chapter file; keys are paths in the ZIP.
            paragraphs.extend(html_to_paragraphs(text, |src| {
                (!src.contains("://") && !src.starts_with("data:"))
                    .then(|| image::resolve(&chapter, src))
            }));
        }
        Ok(Section { index, paragraphs })
    }

    fn image(&mut self, key: &str) -> Result<Image, BookError> {
        self.doc
            .get_resource_by_path(key)
            .map(Image::sniff)
            .ok_or_else(|| BookError::NoImage(key.to_string()))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    /// A minimal EPUB 2 with `chapters` chapters.
    pub fn sample_epub(chapters: usize) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        let mut put = |name: &str, body: &str| {
            zip.start_file(name, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        };
        put("mimetype", "application/epub+zip");
        put(
            "META-INF/container.xml",
            r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        );
        let items: String = (1..=chapters)
            .map(|i| {
                format!(r#"<item id="c{i}" href="c{i}.xhtml" media-type="application/xhtml+xml"/>"#)
            })
            .collect();
        let spine: String = (1..=chapters)
            .map(|i| format!(r#"<itemref idref="c{i}"/>"#))
            .collect();
        put(
            "OEBPS/content.opf",
            &format!(
                r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Sách thử</dc:title><dc:identifier id="id">x</dc:identifier></metadata><manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>{items}</manifest><spine toc="ncx">{spine}</spine></package>"#
            ),
        );
        let nav: String = (1..=chapters)
            .map(|i| format!(r#"<navPoint id="n{i}" playOrder="{i}"><navLabel><text>Chương {i}</text></navLabel><content src="c{i}.xhtml#top"/></navPoint>"#))
            .collect();
        put(
            "OEBPS/toc.ncx",
            &format!(
                r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><navMap>{nav}</navMap></ncx>"#
            ),
        );
        for i in 1..=chapters {
            put(
                &format!("OEBPS/c{i}.xhtml"),
                &format!("<html><body><h1>Chương {i}</h1><p>Nội dung {i}.</p></body></html>"),
            );
        }
        put(
            "OEBPS/text/pic.xhtml",
            r#"<html><body><p>Trước</p><svg><image xlink:href="../img/cover.png"/></svg><img src="../img/a.png"/><img src="http://x/y.png"/></body></html>"#,
        );
        put("OEBPS/img/a.png", "\u{89}PNG fake");
        zip.finish().unwrap().into_inner()
    }

    /// An EPUB from `files` (path, text) plus the mimetype and a container pointing
    /// at `OEBPS/content.opf`.
    fn build(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        let mut put = |name: &str, body: &str| {
            zip.start_file(name, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        };
        put("mimetype", "application/epub+zip");
        put(
            "META-INF/container.xml",
            r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        );
        for (name, body) in files {
            put(name, body);
        }
        zip.finish().unwrap().into_inner()
    }

    fn opf(version: &str, metadata: &str, manifest: &str, spine: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="{version}" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier>{metadata}</metadata><manifest>{manifest}</manifest><spine{spine}</spine></package>"#
        )
    }

    fn labels<R: Read + Seek + Send>(book: &EpubBook<R>) -> Vec<Option<String>> {
        book.sections().into_iter().map(|s| s.label).collect()
    }

    #[test]
    fn reads_the_epub3_navigation_document() {
        let epub = build(&[
            (
                "OEBPS/content.opf",
                &opf(
                    "3.0",
                    "<dc:title>Ba</dc:title>",
                    r#"<item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/><item id="a" href="text/a.xhtml" media-type="application/xhtml+xml"/><item id="b" href="text/b.xhtml" media-type="application/xhtml+xml"/>"#,
                    r#"><itemref idref="a"/><itemref idref="b"/>"#,
                ),
            ),
            (
                "OEBPS/nav.xhtml",
                r#"<html><body><nav epub:type="landmarks"><a href="text/b.xhtml">Sai</a></nav><nav epub:type="toc"><ol><li><a href="text/a.xhtml">Chương <b>1</b></a></li><li><a href="text/b.xhtml#x">Chương 2</a></li></ol></nav></body></html>"#,
            ),
            ("OEBPS/text/a.xhtml", "<html><body><p>A</p></body></html>"),
            ("OEBPS/text/b.xhtml", "<html><body><p>B</p></body></html>"),
        ]);
        let book = EpubBook::open(Cursor::new(epub)).unwrap();
        assert_eq!(
            labels(&book),
            vec![Some("Chương 1".into()), Some("Chương 2".into())]
        );
    }

    #[test]
    fn files_the_toc_skips_join_the_chapter_before() {
        let ncx = r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><navMap><navPoint id="n1" playOrder="1"><navLabel><text>Chương 1</text></navLabel><content src="c1.xhtml"/></navPoint><navPoint id="n2" playOrder="2"><navLabel><text>Chương 2</text></navLabel><content src="c2.xhtml"/></navPoint></navMap></ncx>"#;
        let item = |id: &str| {
            format!(r#"<item id="{id}" href="{id}.xhtml" media-type="application/xhtml+xml"/>"#)
        };
        let manifest = format!(
            r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>{}{}{}{}{}"#,
            item("cover"),
            item("c1"),
            item("c1b"),
            item("c2"),
            item("c2b")
        );
        let page = |t: &str| format!("<html><body><h2>{t}</h2><p>{t}</p></body></html>");
        let epub = build(&[
            (
                "OEBPS/content.opf",
                &opf(
                    "2.0",
                    "<dc:title>T</dc:title>",
                    &manifest,
                    r#" toc="ncx"><itemref idref="cover"/><itemref idref="c1"/><itemref idref="c1b"/><itemref idref="c2"/><itemref idref="c2b"/>"#,
                ),
            ),
            ("OEBPS/toc.ncx", ncx),
            ("OEBPS/cover.xhtml", &page("Bìa")),
            ("OEBPS/c1.xhtml", &page("Một")),
            ("OEBPS/c1b.xhtml", &page("Một tiếp")),
            ("OEBPS/c2.xhtml", &page("Hai")),
            ("OEBPS/c2b.xhtml", &page("Hai tiếp")),
        ]);
        let mut book = EpubBook::open(Cursor::new(epub)).unwrap();
        assert_eq!(
            labels(&book),
            vec![None, Some("Chương 1".into()), Some("Chương 2".into())]
        );
        assert_eq!(
            book.load(1).unwrap().paragraphs,
            vec!["Một", "Một", "Một tiếp", "Một tiếp"]
        );
        assert_eq!(book.load(2).unwrap().paragraphs.len(), 4);
    }

    #[test]
    fn a_chapter_listed_twice_is_one_section() {
        // Each chapter is in the TOC twice: its file, and (nested) the title inside.
        let point = |i: usize, src: &str, inner: &str| {
            format!(
                r#"<navPoint id="n{i}{src}"><navLabel><text>Chương {i}: Tên</text></navLabel><content src="{src}"/>{inner}</navPoint>"#
            )
        };
        let nav: String = (1..=2)
            .map(|i| {
                point(
                    i,
                    &format!("c{i}.xhtml"),
                    &point(i, &format!("c{i}.xhtml#t{i}"), ""),
                )
            })
            .collect();
        let ncx = format!(
            r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><navMap>{nav}</navMap></ncx>"#
        );
        let page = |i: usize| {
            format!(
                r#"<html><head><title>Chương {i}</title></head><body><h2 id="t{i}">Chương {i}: Tên</h2><p>Nội dung {i}.</p></body></html>"#
            )
        };
        let epub = build(&[
            (
                "OEBPS/content.opf",
                &opf(
                    "2.0",
                    "<dc:title>T</dc:title>",
                    r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="c2.xhtml" media-type="application/xhtml+xml"/>"#,
                    r#" toc="ncx"><itemref idref="c1"/><itemref idref="c2"/>"#,
                ),
            ),
            ("OEBPS/toc.ncx", &ncx),
            ("OEBPS/c1.xhtml", &page(1)),
            ("OEBPS/c2.xhtml", &page(2)),
        ]);
        let mut book = EpubBook::open(Cursor::new(epub)).unwrap();
        assert_eq!(
            labels(&book),
            vec![Some("Chương 1: Tên".into()), Some("Chương 2: Tên".into())]
        );
        assert_eq!(
            book.load(0).unwrap().paragraphs,
            vec!["Chương 1: Tên", "Nội dung 1."]
        );
    }

    #[test]
    fn a_piece_with_no_text_joins_the_next() {
        let entries = |labels: &[(&str, Option<&str>)]| -> Vec<TocEntry> {
            labels
                .iter()
                .map(|&(l, f)| TocEntry {
                    path: "a.xhtml".into(),
                    fragment: f.map(String::from),
                    label: l.into(),
                })
                .collect()
        };
        let html = r#"<html><body><div id="v"></div><h2 id="c1">Chương 1</h2><p>một</p><h2 id="c2">Chương 2</h2><p>hai</p></body></html>"#;
        let got: Vec<String> = split_at_anchors(
            html,
            &entries(&[
                ("Quyển 1", None),
                ("Chương 1", Some("c1")),
                ("Chương 2", Some("c2")),
            ]),
        )
        .into_iter()
        .map(|(_, l)| l)
        .collect();
        assert_eq!(got, vec!["Chương 1", "Chương 2"]);
    }

    #[test]
    fn splits_a_file_holding_several_chapters() {
        let ncx = r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><navMap><navPoint id="n1" playOrder="1"><navLabel><text>Một</text></navLabel><content src="all.xhtml"/></navPoint><navPoint id="n2" playOrder="2"><navLabel><text>Hai</text></navLabel><content src="all.xhtml#c2"/></navPoint><navPoint id="n3" playOrder="3"><navLabel><text>Ba</text></navLabel><content src="all.xhtml#c3"/></navPoint><navPoint id="n4" playOrder="4"><navLabel><text>Bốn</text></navLabel><content src="end.xhtml"/></navPoint></navMap></ncx>"#;
        let epub = build(&[
            (
                "OEBPS/content.opf",
                &opf(
                    "2.0",
                    "<dc:title>T</dc:title>",
                    r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="all" href="all.xhtml" media-type="application/xhtml+xml"/><item id="end" href="end.xhtml" media-type="application/xhtml+xml"/>"#,
                    r#" toc="ncx"><itemref idref="all"/><itemref idref="end"/>"#,
                ),
            ),
            ("OEBPS/toc.ncx", ncx),
            (
                "OEBPS/all.xhtml",
                r#"<html><head><title>x</title></head><body><h1>Một</h1><p>một</p><h1 id="c2">Hai</h1><p>hai</p><div data-id="c3"></div><h1 id='c3'>Ba</h1><p>ba</p></body></html>"#,
            ),
            ("OEBPS/end.xhtml", "<html><body><p>hết</p></body></html>"),
        ]);
        let mut book = EpubBook::open(Cursor::new(epub)).unwrap();
        assert_eq!(
            labels(&book),
            ["Một", "Hai", "Ba", "Bốn"]
                .map(|l| Some(l.to_string()))
                .to_vec()
        );
        assert_eq!(book.load(0).unwrap().paragraphs, ["Một", "một"]);
        assert_eq!(book.load(1).unwrap().paragraphs, ["Hai", "hai"]);
        assert_eq!(book.load(2).unwrap().paragraphs, ["Ba", "ba"]);
        assert_eq!(book.load(3).unwrap().paragraphs, ["hết"]);
    }

    #[test]
    fn reads_authors_and_description() {
        let epub = build(&[
            (
                "OEBPS/content.opf",
                &opf(
                    "2.0",
                    "<dc:title>T</dc:title><dc:creator>Kim Dung</dc:creator><dc:creator>Người dịch</dc:creator><dc:description>&lt;p&gt;Đoạn một.&lt;/p&gt;&lt;p&gt;Đoạn hai.&lt;/p&gt;</dc:description>",
                    r#"<item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>"#,
                    r#"><itemref idref="a"/>"#,
                ),
            ),
            ("OEBPS/a.xhtml", "<html><body><p>A</p></body></html>"),
        ]);
        let book = EpubBook::open(Cursor::new(epub)).unwrap();
        assert_eq!(book.author().as_deref(), Some("Kim Dung, Người dịch"));
        assert_eq!(
            book.description().as_deref(),
            Some("Đoạn một.\n\nĐoạn hai.")
        );
    }

    #[test]
    fn finds_the_cover_like_moon_reader() {
        // Text bodies only: an SVG and a GIF stand for the two pictures.
        let png = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
        let jpg = "GIF89a first";
        let book = |metadata: &str, extra_manifest: &str, guide: &str| {
            let opf = format!(
                r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title>{metadata}</metadata><manifest><item id="p" href="p.xhtml" media-type="application/xhtml+xml"/><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/><item id="im" href="img/x.png" media-type="image/png"/>{extra_manifest}</manifest><spine><itemref idref="a"/></spine>{guide}</package>"#
            );
            let epub = build(&[
                ("OEBPS/content.opf", &opf),
                ("OEBPS/img/x.png", png),
                ("OEBPS/img/first.jpg", jpg),
                (
                    "OEBPS/p.xhtml",
                    r#"<html><body><img src="img/x.png"/></body></html>"#,
                ),
                (
                    "OEBPS/a.xhtml",
                    r#"<html><body><p>A</p><img src="img/first.jpg"/></body></html>"#,
                ),
            ]);
            EpubBook::open(Cursor::new(epub))
                .unwrap()
                .cover()
                .map(|i| i.mime)
        };
        // <meta name="cover">
        assert_eq!(
            book(r#"<meta name="cover" content="im"/>"#, "", ""),
            Some("image/svg+xml")
        );
        // A picture named cover in the manifest.
        assert_eq!(
            book(
                "",
                r#"<item id="cover-image" href="img/x.png" media-type="image/png"/>"#,
                ""
            ),
            Some("image/svg+xml")
        );
        // The guide's cover page.
        assert_eq!(
            book(
                "",
                "",
                r#"<guide><reference type="cover" href="p.xhtml"/></guide>"#
            ),
            Some("image/svg+xml")
        );
        // Else the first picture of the first file.
        assert_eq!(book("", "", ""), Some("image/gif"));
    }

    #[test]
    fn streams_a_chapter_file_too_big_to_read_whole() {
        let ncx = r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><navMap><navPoint id="n1" playOrder="1"><navLabel><text>Một</text></navLabel><content src="all.xhtml"/></navPoint><navPoint id="n2" playOrder="2"><navLabel><text>Hai</text></navLabel><content src="all.xhtml#c2"/></navPoint><navPoint id="n3" playOrder="3"><navLabel><text>Ba</text></navLabel><content src="end.xhtml"/></navPoint></navMap></ncx>"#;
        let para = "<p>Trời mưa rất to, hắn đứng lặng dưới mái hiên nhìn ra phố.</p>\n";
        // ~1.4 MB in one file: chapter one is long, chapter two short.
        let big = format!(
            r#"<html><body><h1>Một</h1>{}<img src="img/a.svg"/><h1 id="c2">Hai</h1><p>hai</p></body></html>"#,
            para.repeat(20_000)
        );
        let epub = build(&[
            (
                "OEBPS/content.opf",
                &opf(
                    "2.0",
                    "<dc:title>Lớn</dc:title><dc:creator>Tác giả</dc:creator>",
                    r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="all" href="all.xhtml" media-type="application/xhtml+xml"/><item id="end" href="end.xhtml" media-type="application/xhtml+xml"/><item id="cover" href="img/a.svg" media-type="image/svg+xml"/>"#,
                    r#" toc="ncx"><itemref idref="all"/><itemref idref="end"/>"#,
                ),
            ),
            ("OEBPS/toc.ncx", ncx),
            ("OEBPS/all.xhtml", &big),
            (
                "OEBPS/img/a.svg",
                "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            ),
            ("OEBPS/end.xhtml", "<html><body><p>hết</p></body></html>"),
        ]);
        let dir = crate::testing::test_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("big-{}.epub", std::process::id()));
        std::fs::write(&path, &epub).unwrap();
        let mut book = open_file(std::fs::File::open(&path).unwrap(), &dir).unwrap();

        let labels: Vec<_> = book.sections().into_iter().map(|s| s.label).collect();
        assert!(labels.len() > 10, "long chapter cut into ~64 KB parts");
        assert_eq!(labels[0].as_deref(), Some("Một"));
        assert!(labels[1..labels.len() - 2].iter().all(Option::is_none));
        assert_eq!(labels[labels.len() - 2].as_deref(), Some("Hai"));
        assert_eq!(labels[labels.len() - 1].as_deref(), Some("Ba"));
        let n = labels.len();
        assert_eq!(book.load(n - 2).unwrap().paragraphs, ["Hai", "hai"]);
        assert_eq!(book.load(n - 1).unwrap().paragraphs, ["hết"]);
        let last_of_one = book.load(n - 3).unwrap().paragraphs;
        let pic = last_of_one.last().unwrap();
        assert_eq!(image::key_of(pic), Some("OEBPS/img/a.svg"));
        assert_eq!(book.image("OEBPS/img/a.svg").unwrap().mime, "image/svg+xml");
        assert_eq!(book.title().as_deref(), Some("Lớn"));
        assert_eq!(book.author().as_deref(), Some("Tác giả"));
        assert_eq!(book.cover().unwrap().mime, "image/svg+xml");
        // Every paragraph of the book comes back once.
        let total: usize = (0..n).map(|i| book.load(i).unwrap().paragraphs.len()).sum();
        assert_eq!(total, 1 + 20_000 + 1 + 2 + 1);
        drop(book);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn repairs_a_bare_ampersand_in_the_package() {
        let epub = build(&[
            (
                "OEBPS/content.opf",
                &opf(
                    "2.0",
                    "<dc:title>Tom & Jerry&nbsp;</dc:title>",
                    r#"<item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>"#,
                    r#"><itemref idref="a"/>"#,
                ),
            ),
            ("OEBPS/a.xhtml", "<html><body><p>A</p></body></html>"),
        ]);
        assert!(EpubBook::open(Cursor::new(epub.clone())).is_err());
        let mut book = open_repaired(Cursor::new(epub)).unwrap();
        assert_eq!(book.title().as_deref().map(str::trim), Some("Tom & Jerry"));
        assert_eq!(book.load(0).unwrap().paragraphs, ["A"]);
        assert_eq!(
            fix_xml_entities("a &amp; b &#20013; &lt;"),
            "a &amp; b &#20013; &lt;"
        );
    }

    #[test]
    fn reads_chapters_on_demand() {
        let mut book = EpubBook::open(Cursor::new(sample_epub(3))).unwrap();
        assert_eq!(book.title().as_deref(), Some("Sách thử"));
        let labels: Vec<_> = book.sections().into_iter().map(|s| s.label).collect();
        assert_eq!(
            labels,
            vec![
                Some("Chương 1".into()),
                Some("Chương 2".into()),
                Some("Chương 3".into())
            ]
        );
        assert_eq!(
            book.load(1).unwrap().paragraphs,
            vec!["Chương 2", "Nội dung 2."]
        );
        assert!(matches!(book.load(3), Err(BookError::NoSection(3))));
    }

    #[test]
    fn pictures_resolve_against_the_chapter() {
        let mut book = EpubBook::open(Cursor::new(sample_epub(1))).unwrap();
        let html = book
            .doc
            .get_resource_str_by_path("OEBPS/text/pic.xhtml")
            .unwrap();
        let paras = html_to_paragraphs(&html, |src| {
            (!src.contains("://")).then(|| image::resolve("OEBPS/text/pic.xhtml", src))
        });
        assert_eq!(
            paras,
            vec![
                "Trước".to_string(),
                image::paragraph("OEBPS/img/cover.png"),
                image::paragraph("OEBPS/img/a.png")
            ]
        );
        assert!(book
            .image("OEBPS/img/a.png")
            .unwrap()
            .bytes
            .ends_with(b"PNG fake"));
        assert!(book.image("OEBPS/img/missing.png").is_err());
    }
}
