use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum BookFormat {
    Epub,
    Pdf,
    Txt,
    Html,
    Mht,
    Markdown,
    Fb2,
    Docx,
    Odt,
    Rtf,
    Mobi,
    Chm,
    Djvu,
}
