use crate::{BookError, BookFormat, BookInfo, BookSource, OpenBook};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Opens a book's file again, the same way it was first opened.
pub type Reopen =
    Box<dyn Fn() -> Result<(BookFormat, Box<dyn BookSource>), BookError> + Send + Sync>;

/// Books currently open in the reader, by id.
#[derive(Default)]
pub struct OpenBooks {
    open: Mutex<HashMap<u32, Arc<OpenBook>>>,
    /// How to open each book handed out again. The reader closes its book whenever
    /// its screen goes away (the wiki is opened over it, say) and asks for sections by
    /// the same id when it comes back, so a closed book is opened again on demand.
    reopen: Mutex<HashMap<u32, Arc<Reopen>>>,
    /// Held while a closed book is opened again, so parallel requests open it once.
    reopening: Mutex<()>,
    next_id: AtomicU32,
}

impl OpenBooks {
    /// Registers an opened book and returns what the reader needs to show it.
    pub fn add(&self, format: BookFormat, source: Box<dyn BookSource>, reopen: Reopen) -> BookInfo {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let book = OpenBook::new(id, format, source);
        let info = book.info.clone();
        self.reopen.lock().unwrap().insert(id, Arc::new(reopen));
        self.open.lock().unwrap().insert(id, Arc::new(book));
        info
    }

    pub fn get(&self, id: u32) -> Result<Arc<OpenBook>, BookError> {
        self.open
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(BookError::NotOpen(id))
    }

    /// The open book `id`, opened again under the same id if it was closed. Blocks
    /// while the file is read.
    pub fn get_or_reopen(&self, id: u32) -> Result<Arc<OpenBook>, BookError> {
        if let Ok(book) = self.get(id) {
            return Ok(book);
        }
        let _one = self.reopening.lock().unwrap();
        // Another request may have opened it while this one waited.
        if let Ok(book) = self.get(id) {
            return Ok(book);
        }
        let reopen = self
            .reopen
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(BookError::NotOpen(id))?;
        let (format, source) = reopen()?;
        let book = Arc::new(OpenBook::new(id, format, source));
        self.open.lock().unwrap().insert(id, Arc::clone(&book));
        Ok(book)
    }

    pub fn close(&self, id: u32) {
        self.open.lock().unwrap().remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::CountingBook;
    use std::sync::atomic::AtomicUsize;

    fn two() -> Box<dyn BookSource> {
        Box::new(CountingBook::new(2, Default::default()))
    }

    #[test]
    fn closed_book_opens_again_under_its_id() {
        let books = OpenBooks::default();
        let opened = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&opened);
        let reopen: Reopen = Box::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
            Ok((BookFormat::Txt, two()))
        });
        let id = books.add(BookFormat::Txt, two(), reopen).id;

        books.close(id);
        assert!(matches!(books.get(id), Err(BookError::NotOpen(_))));
        let section = books.get_or_reopen(id).unwrap().section(1).unwrap();
        assert_eq!(section.paragraphs, vec!["part 1".to_string()]);
        // Open now: no second reopen.
        books.get_or_reopen(id).unwrap();
        assert_eq!(opened.load(Ordering::SeqCst), 1);
        // An id never handed out stays an error.
        assert!(matches!(
            books.get_or_reopen(id + 1),
            Err(BookError::NotOpen(_))
        ));
    }
}
