use bennovel_core::modules::translate::AiQueueService;
use bennovel_infra::modules::translate::SeaOrmAiQueueRepo;
use bennovel_infra::DatabaseConnection;

/// The AI translation queue on a library file.
pub type AppQueueService = AiQueueService<SeaOrmAiQueueRepo>;

pub fn queue_service(db: DatabaseConnection) -> AppQueueService {
    AiQueueService::new(SeaOrmAiQueueRepo::new(db))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{book, run};
    use bennovel_core::modules::translate::{AiJob, ChapterRequest};
    use bennovel_core::shared::AppError;
    use bennovel_core::testing::FakeTranslator;
    use rusqlite::Connection;
    use std::future::Future;

    /// Runs `work` on the queue service of the library file `conn` is on.
    fn with_queue<T: Send, Fut: Future<Output = Result<T, AppError>>>(
        conn: &Connection,
        work: impl FnOnce(AppQueueService) -> Fut + Send,
    ) -> T {
        let path = std::path::Path::new(conn.path().unwrap_or_default());
        crate::shared::block_on_library(path, |db| async move { work(queue_service(db)).await })
            .unwrap()
    }

    fn enqueue(conn: &Connection, novel_id: i64, from: usize, style: &str) -> usize {
        let style = style.to_string();
        with_queue(conn, |q| async move {
            q.enqueue(novel_id, from, "vi", &style, true).await
        })
    }

    fn claim(conn: &Connection) -> Option<AiJob> {
        with_queue(conn, |q| async move { q.claim().await })
    }

    fn finish(conn: &Connection, id: i64, error: Option<&str>) {
        let error = error.map(str::to_string);
        with_queue(
            conn,
            |q| async move { q.finish(id, error.as_deref()).await },
        )
    }

    fn statuses(conn: &Connection) -> Vec<(i64, String, Option<String>)> {
        conn.prepare("select chapter_id, status, error from ai_jobs order by chapter_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn the_panel_lists_unfinished_requests_with_their_error_and_clear_takes_them_out() {
        let (conn, novel) = book("panel");
        assert_eq!(enqueue(&conn, novel, 0, "natural"), 2);
        let all = with_queue(&conn, |q| async move { q.progress_all().await });
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].progress.total, all[0].progress.queued), (2, 2));
        assert!(!all[0].title.is_empty());
        // One fails, the other is done: the failure's reason shows.
        let a = claim(&conn).unwrap();
        finish(&conn, a.id, Some("llm-http 400: bad"));
        let b = claim(&conn).unwrap();
        finish(&conn, b.id, None);
        let all = with_queue(&conn, |q| async move { q.progress_all().await });
        assert_eq!((all[0].progress.failed, all[0].progress.done), (1, 1));
        assert_eq!(all[0].progress.error.as_deref(), Some("llm-http 400: bad"));
        // Clearing takes every row out, so nothing is listed.
        assert_eq!(
            with_queue(&conn, |q| async move { q.clear(novel).await }),
            2
        );
        assert!(with_queue(&conn, |q| async move { q.progress_all().await }).is_empty());
        // A request with every chapter done is not listed either.
        enqueue(&conn, novel, 0, "casual");
        while let Some(j) = claim(&conn) {
            finish(&conn, j.id, None);
        }
        assert!(with_queue(&conn, |q| async move { q.progress_all().await }).is_empty());
    }

    #[test]
    fn queues_works_through_and_skips_done_chapters() {
        let (conn, novel) = book("queue");
        let llm = std::sync::Arc::new(FakeTranslator::new("en"));
        let request = |chapter_id| ChapterRequest {
            novel_id: novel,
            chapter_id,
            lang: "vi".into(),
            style: "natural".into(),
            glossary: false,
        };
        // Chapter 2 already has its translation: only chapter 1 is queued.
        run(&conn, llm.clone(), request(11)).unwrap();
        assert_eq!(enqueue(&conn, novel, 0, "natural"), 1);
        // Asking again adds nothing while it waits.
        assert_eq!(enqueue(&conn, novel, 0, "natural"), 0);
        let job = claim(&conn).unwrap();
        assert_eq!(job.chapter_id, 10);
        assert!(claim(&conn).is_none());
        run(&conn, llm.clone(), job.request()).unwrap();
        finish(&conn, job.id, None);
        let p = with_queue(&conn, |q| async move { q.progress(novel).await });
        assert_eq!((p[0].total, p[0].done, p[0].queued), (1, 1, 0));
        // Everything is translated now.
        assert_eq!(enqueue(&conn, novel, 0, "natural"), 0);
        // From the second chapter on, another style.
        assert_eq!(enqueue(&conn, novel, 1, "casual"), 1);
        assert_eq!(claim(&conn).unwrap().chapter_id, 11);
        assert_eq!(with_queue(&conn, |q| async move { q.recover().await }), 1);
        assert_eq!(
            with_queue(&conn, |q| async move { q.cancel(novel).await }),
            1
        );
    }

    #[test]
    fn a_book_pauses_carries_on_and_retries() {
        let (conn, novel) = book("queue-pause");
        assert_eq!(enqueue(&conn, novel, 0, "natural"), 2);
        let job = claim(&conn).unwrap();
        let set_paused = |id| with_queue(&conn, |q| async move { q.set_paused(id).await });
        let pause = || with_queue(&conn, |q| async move { q.pause(novel).await });
        let progress = || with_queue(&conn, |q| async move { q.progress(novel).await })[0].clone();
        let recover = || with_queue(&conn, |q| async move { q.recover().await });
        // Paused: the waiting chapter waits, the running one is stopped by its flag and
        // waits too.
        assert_eq!(pause(), 1);
        set_paused(job.id);
        assert!(claim(&conn).is_none());
        let p = progress();
        assert_eq!((p.paused, p.queued, p.error.as_deref()), (2, 0, None));
        // A paused book waits when the app starts again.
        assert_eq!(recover(), 0);
        assert_eq!(
            with_queue(&conn, |q| async move { q.resume(novel).await }),
            2
        );
        assert_eq!(claim(&conn).unwrap().chapter_id, 10);

        // The LLM can't be used: everything waits with the reason, and carries on when
        // the app starts again.
        with_queue(&conn, |q| async move {
            q.hold(job.id, "llm-network: down").await
        });
        let p = progress();
        assert_eq!(
            (p.paused, p.error.as_deref()),
            (2, Some("llm-network: down"))
        );
        assert_eq!(recover(), 2);
        assert!(statuses(&conn)
            .iter()
            .all(|s| s.1 == "queued" && s.2.is_none()));

        // A failed chapter is tried again.
        let job = claim(&conn).unwrap();
        finish(&conn, job.id, Some("llm-empty"));
        assert_eq!(
            with_queue(&conn, |q| async move { q.retry(novel).await }),
            1
        );
        assert_eq!(statuses(&conn)[0], (10, "queued".to_string(), None));

        // Asking for the book again carries a paused request on.
        pause();
        assert_eq!(enqueue(&conn, novel, 0, "natural"), 0);
        assert_eq!(progress().queued, 2);

        // Stopped: running chapters go too, and a stopped chapter is not paused back.
        let job = claim(&conn).unwrap();
        assert_eq!(
            with_queue(&conn, |q| async move { q.cancel(novel).await }),
            2
        );
        set_paused(job.id);
        assert!(statuses(&conn).is_empty());
    }
}
