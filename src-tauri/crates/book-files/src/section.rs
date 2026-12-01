use serde::Serialize;

#[derive(Debug, Serialize, PartialEq)]
pub struct Section {
    pub index: usize,
    pub paragraphs: Vec<String>,
}
