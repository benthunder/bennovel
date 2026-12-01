use super::manual_run::ManualRun;
use super::{Live, Manual, Running};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// What is being translated now, per library file: the queue's chapter with its stop
/// flag, and the chapters translated from the reader.
#[derive(Default)]
pub struct RunBoard {
    /// Language of the notification texts (the app's UI language).
    ui_lang: Mutex<HashMap<PathBuf, String>>,
    live: Mutex<HashMap<PathBuf, Live>>,
    stops: Mutex<HashMap<PathBuf, Arc<AtomicBool>>>,
    manual: Mutex<HashMap<PathBuf, Vec<ManualRun>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // why: a panic while holding the lock leaves plain data; keep serving it.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl RunBoard {
    pub fn set_ui_lang(&self, db: &Path, lang: String) {
        lock(&self.ui_lang).insert(db.to_path_buf(), lang);
    }

    pub fn ui_lang(&self, db: &Path) -> String {
        lock(&self.ui_lang)
            .get(db)
            .cloned()
            .unwrap_or_else(|| "vi".into())
    }

    /// The queue's chapter moved, or (None) the worker stopped.
    pub fn set_live(&self, db: &Path, live: Option<Live>) {
        let mut map = lock(&self.live);
        match live {
            Some(l) => map.insert(db.to_path_buf(), l),
            None => map.remove(db),
        };
    }

    /// The queue's chapter in this library file, if any.
    pub fn live(&self, db: &Path) -> Option<Live> {
        lock(&self.live).get(db).cloned()
    }

    /// A new stop flag for the queue's next chapter, so a stop meant for one never
    /// stops the next.
    pub fn next_stop(&self, db: &Path) -> Arc<AtomicBool> {
        let stop = Arc::new(AtomicBool::new(false));
        lock(&self.stops).insert(db.to_path_buf(), stop.clone());
        stop
    }

    /// Stops the queue's chapter if it is one of this book's; returns whether one was.
    pub fn stop(&self, db: &Path, novel_id: i64) -> bool {
        if self.live(db).is_none_or(|l| l.novel_id != novel_id) {
            return false;
        }
        match lock(&self.stops).get(db) {
            Some(flag) => {
                flag.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// A chapter from the reader starts (again): listed with no error, and the flag
    /// that stops it.
    pub fn manual_begin(&self, db: &Path, info: Manual) -> Arc<AtomicBool> {
        let stop = Arc::new(AtomicBool::new(false));
        let mut map = lock(&self.manual);
        let list = map.entry(db.to_path_buf()).or_default();
        list.retain(|m| !m.info.live.is(info.live.novel_id, info.live.index));
        list.push(ManualRun {
            info,
            stop: stop.clone(),
        });
        stop
    }

    /// Changes a chapter from the reader as it moves through the flow.
    pub fn manual_update(&self, db: &Path, novel_id: i64, index: i64, f: impl FnOnce(&mut Live)) {
        if let Some(m) = lock(&self.manual)
            .get_mut(db)
            .and_then(|l| l.iter_mut().find(|m| m.info.live.is(novel_id, index)))
        {
            f(&mut m.info.live);
        }
    }

    /// A chapter from the reader is over: done (off the list), failed or stopped (it
    /// stays, to carry on or remove). `run` is its stop flag: a run that was started
    /// again since is left alone.
    pub fn manual_end(
        &self,
        db: &Path,
        novel_id: i64,
        index: i64,
        run: &Arc<AtomicBool>,
        error: Option<String>,
        stopped: bool,
    ) {
        let mut map = lock(&self.manual);
        let Some(list) = map.get_mut(db) else { return };
        let Some(at) = list
            .iter()
            .position(|m| m.info.live.is(novel_id, index) && Arc::ptr_eq(&m.stop, run))
        else {
            return;
        };
        if stopped {
            list[at].info.stopped = true;
        } else if let Some(e) = error {
            list[at].info.error = Some(e);
        } else {
            list.remove(at);
        }
    }

    /// Stops a chapter from the reader at once: it shows as stopped right away, keeps
    /// the parts it has and stays on the list. Returns whether there was one.
    pub fn manual_stop(&self, db: &Path, novel_id: i64, index: i64) -> bool {
        let mut map = lock(&self.manual);
        let Some(m) = map
            .get_mut(db)
            .and_then(|l| l.iter_mut().find(|m| m.info.live.is(novel_id, index)))
        else {
            return false;
        };
        m.stop.store(true, Ordering::SeqCst);
        if m.info.error.is_none() {
            m.info.stopped = true;
        }
        true
    }

    /// Stops a chapter from the reader if it runs and takes it off the list. Returns
    /// whether there was one.
    pub fn manual_remove(&self, db: &Path, novel_id: i64, index: i64) -> bool {
        let mut map = lock(&self.manual);
        let Some(list) = map.get_mut(db) else {
            return false;
        };
        let before = list.len();
        list.retain(|m| {
            let it = m.info.live.is(novel_id, index);
            if it {
                m.stop.store(true, Ordering::SeqCst);
            }
            !it
        });
        list.len() != before
    }

    /// The chapters from the reader of this library file: running, or ended with an error.
    pub fn manual(&self, db: &Path) -> Vec<Manual> {
        lock(&self.manual)
            .get(db)
            .map(|l| l.iter().map(|m| m.info.clone()).collect())
            .unwrap_or_default()
    }

    /// Everything being translated now: the queue's chapter of each library file first,
    /// then the chapters from the reader that still run (with their book's title).
    pub fn running(&self) -> Vec<Running> {
        let mut out: Vec<Running> = lock(&self.live)
            .iter()
            .map(|(db, live)| Running {
                db: db.clone(),
                live: live.clone(),
                manual_title: None,
            })
            .collect();
        for (db, list) in lock(&self.manual).iter() {
            out.extend(
                list.iter()
                    .filter(|m| m.info.error.is_none() && !m.stop.load(Ordering::SeqCst))
                    .map(|m| Running {
                        db: db.clone(),
                        live: m.info.live.clone(),
                        manual_title: Some(m.info.title.clone()),
                    }),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::translate::Stage;

    fn live(index: i64) -> Live {
        Live {
            novel_id: 1,
            lang: "vi".into(),
            style: "natural".into(),
            index,
            stage: Stage::Detect,
            parts_done: 0,
            parts_total: 0,
        }
    }

    fn info(index: i64) -> Manual {
        Manual {
            live: live(index),
            title: "Book".into(),
            glossary: true,
            error: None,
            stopped: false,
        }
    }

    #[test]
    fn a_chapter_from_the_reader_is_listed_until_done_and_its_error_until_cleared() {
        let q = RunBoard::default();
        let db = PathBuf::from("lib.db");
        let stop = q.manual_begin(&db, info(3));
        q.manual_update(&db, 1, 3, |l| {
            (l.stage, l.parts_done, l.parts_total) = (Stage::Translate, 1, 4)
        });
        let listed = q.manual(&db);
        assert_eq!(
            (
                listed.len(),
                listed[0].live.stage,
                listed[0].live.parts_done
            ),
            (1, Stage::Translate, 1)
        );
        // Stopping sets the flag the run checks and shows at once; the chapter stays,
        // to carry on or remove.
        assert!(q.manual_stop(&db, 1, 3));
        assert!(stop.load(Ordering::SeqCst));
        assert!(q.manual(&db)[0].stopped);
        q.manual_end(&db, 1, 3, &stop, None, true);
        assert!(q.manual(&db)[0].stopped);
        // Carried on: a new run takes its place, and the old one ending leaves it alone.
        let again = q.manual_begin(&db, info(3));
        assert!(!q.manual(&db)[0].stopped);
        q.manual_end(&db, 1, 3, &stop, None, true);
        assert!(!q.manual(&db)[0].stopped);
        q.manual_end(&db, 1, 3, &again, None, false);
        assert!(q.manual(&db).is_empty());
        // A failed one stays with its error until it is removed.
        let failed = q.manual_begin(&db, info(4));
        q.manual_end(&db, 1, 4, &failed, Some("llm-auth".into()), false);
        assert_eq!(q.manual(&db)[0].error.as_deref(), Some("llm-auth"));
        assert!(q.manual_remove(&db, 1, 4));
        assert!(q.manual(&db).is_empty());
        // Removing a running one stops it too.
        let running = q.manual_begin(&db, info(5));
        assert!(q.manual_remove(&db, 1, 5));
        assert!(running.load(Ordering::SeqCst));
        assert!(q.manual(&db).is_empty());
    }

    #[test]
    fn stops_the_queue_chapter_only_for_its_book() {
        let q = RunBoard::default();
        let db = PathBuf::from("lib.db");
        assert!(!q.stop(&db, 1));
        let flag = q.next_stop(&db);
        q.set_live(&db, Some(live(0)));
        assert!(!q.stop(&db, 2));
        assert!(q.stop(&db, 1));
        assert!(flag.load(Ordering::SeqCst));
        // The next chapter gets a flag of its own.
        assert!(!q.next_stop(&db).load(Ordering::SeqCst));
        q.set_live(&db, None);
        assert!(q.live(&db).is_none());
    }

    #[test]
    fn lists_the_queue_chapter_first_then_running_reader_chapters() {
        let q = RunBoard::default();
        let db = PathBuf::from("lib.db");
        q.set_live(&db, Some(live(0)));
        q.manual_begin(&db, info(2));
        let failed = q.manual_begin(&db, info(3));
        q.manual_end(&db, 1, 3, &failed, Some("x".into()), false);
        let all = q.running();
        assert_eq!(all.len(), 2);
        assert_eq!(
            (all[0].live.index, all[0].manual_title.as_deref()),
            (0, None)
        );
        assert_eq!(
            (all[1].live.index, all[1].manual_title.as_deref()),
            (2, Some("Book"))
        );
        assert_eq!(q.ui_lang(&db), "vi");
        q.set_ui_lang(&db, "en".into());
        assert_eq!(q.ui_lang(&db), "en");
    }
}
