use crate::window::WindowCache;
use crate::{image, BookError, BookFormat, BookInfo, BookSource, Section};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Sections kept before the current one.
pub const KEEP_BEHIND: usize = 1;
/// Sections loaded ahead of the current one.
pub const KEEP_AHEAD: usize = 2;

/// An open book: the file handle plus the few sections around the reading position.
pub struct OpenBook {
    pub info: BookInfo,
    source: Mutex<Box<dyn BookSource>>,
    cache: Mutex<WindowCache<Section>>,
    center: AtomicUsize,
}

impl OpenBook {
    pub fn new(id: u32, format: BookFormat, source: Box<dyn BookSource>) -> Self {
        let info = BookInfo {
            id,
            format,
            title: source.title(),
            sections: source.sections(),
            page_images: source.page_images(),
        };
        Self {
            info,
            source: Mutex::new(source),
            cache: Mutex::new(WindowCache::new(KEEP_BEHIND, KEEP_AHEAD)),
            center: AtomicUsize::new(0),
        }
    }

    fn len(&self) -> usize {
        self.info.sections.len()
    }

    /// Returns section `index`, moves the reading window there and starts loading the
    /// neighbours in the background.
    pub fn section(self: &Arc<Self>, index: usize) -> Result<Arc<Section>, BookError> {
        if index >= self.len() {
            return Err(BookError::NoSection(index));
        }
        self.center.store(index, Ordering::SeqCst);
        self.cache.lock().unwrap().retain_around(index, self.len());
        let section = self.get_or_load(index)?;

        let book = Arc::clone(self);
        std::thread::spawn(move || book.prefetch(index));
        Ok(section)
    }

    fn prefetch(&self, center: usize) {
        let order = self
            .cache
            .lock()
            .unwrap()
            .prefetch_order(center, self.len());
        for i in order {
            // The reader moved on; the new request starts its own prefetch.
            if self.center.load(Ordering::SeqCst) != center {
                return;
            }
            // A broken neighbour only matters once the reader opens it.
            let _ = self.get_or_load(i);
        }
    }

    fn get_or_load(&self, index: usize) -> Result<Arc<Section>, BookError> {
        if let Some(s) = self.cache.lock().unwrap().get(index) {
            return Ok(s);
        }
        let mut source = self.source.lock().unwrap();
        // Another thread may have loaded it while we waited for the file.
        if let Some(s) = self.cache.lock().unwrap().get(index) {
            return Ok(s);
        }
        let section = Arc::new(source.load(index)?);
        drop(source);

        let mut cache = self.cache.lock().unwrap();
        let center = self.center.load(Ordering::SeqCst);
        if cache.window(center, self.len()).contains(&index) {
            cache.insert(index, Arc::clone(&section));
        }
        Ok(section)
    }

    /// A picture of the book; read from the file each time (the webview caches it).
    pub fn image(&self, key: &str) -> Result<image::Image, BookError> {
        self.source.lock().unwrap().image(key)
    }

    pub fn render_page(&self, page: u32, width: u32) -> Result<image::Image, BookError> {
        self.source.lock().unwrap().render_page(page, width)
    }

    #[cfg(test)]
    pub(crate) fn cached(&self) -> Vec<usize> {
        self.cache.lock().unwrap().cached()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::CountingBook;
    use std::time::{Duration, Instant};

    fn wait_for(book: &OpenBook, want: Vec<usize>) {
        let start = Instant::now();
        while book.cached() != want {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "cached {:?}, want {want:?}",
                book.cached()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn keeps_only_the_window_around_the_reader() {
        let loads = Arc::new(AtomicUsize::new(0));
        let book = Arc::new(OpenBook::new(
            1,
            BookFormat::Epub,
            Box::new(CountingBook::new(10, loads.clone())),
        ));

        // Reading part 2 (index 1): parts 1-4 end up in memory, nothing else.
        assert_eq!(book.section(1).unwrap().paragraphs, vec!["part 1"]);
        wait_for(&book, vec![0, 1, 2, 3]);

        // Moving to the next part reuses what was prefetched and drops part 1.
        let before = loads.load(Ordering::SeqCst);
        book.section(2).unwrap();
        wait_for(&book, vec![1, 2, 3, 4]);
        assert_eq!(
            loads.load(Ordering::SeqCst),
            before + 1,
            "only part 5 should be read from the file"
        );

        // Jumping far away drops everything from before.
        book.section(8).unwrap();
        wait_for(&book, vec![7, 8, 9]);
    }

    #[test]
    fn rejects_missing_section() {
        let book = Arc::new(OpenBook::new(
            1,
            BookFormat::Epub,
            Box::new(CountingBook::new(10, Default::default())),
        ));
        assert!(matches!(book.section(10), Err(BookError::NoSection(10))));
    }
}
