use crate::modules::ocr::ScanSource;
use crate::shared::AppError;

/// `ScanSource` of chapters by page range; listed pages are scans (no text layer).
#[derive(Clone)]
pub struct FakeScanSource {
    chapters: Vec<[u32; 2]>,
    scans: Vec<u32>,
}

impl FakeScanSource {
    pub fn new(chapters: Vec<[u32; 2]>, scans: &[u32]) -> Self {
        Self {
            chapters,
            scans: scans.to_vec(),
        }
    }
}

impl ScanSource for FakeScanSource {
    fn chapters(&self) -> Vec<Option<[u32; 2]>> {
        self.chapters.iter().copied().map(Some).collect()
    }

    fn page_text(&mut self, page: u32) -> Result<Option<String>, AppError> {
        Ok(Some(match self.scans.contains(&page) {
            true => format!("  {page} "),
            false => {
                format!("Trang {page} có lớp chữ đầy đủ, đủ dài để không phải nhận dạng lại.")
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_not_listed_has_text() {
        let mut s = FakeScanSource::new(vec![[1, 1]], &[]);
        assert!(s.page_text(1).unwrap().unwrap().len() > 40);
    }
}
