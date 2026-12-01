use bennovel_core::modules::translate::QueueProgress;

/// A system notification of the queue: a request starts its first chapter, or its
/// last one is through.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum QueueNote {
    Started,
    Done,
}

impl QueueNote {
    /// The notification's head and body, in Vietnamese or English.
    pub fn text(self, title: &str, p: &QueueProgress, vi: bool) -> (String, String) {
        let lang = match (p.lang.as_str(), vi) {
            ("vi", true) => "tiếng Việt",
            ("en", true) => "tiếng Anh",
            ("vi", false) => "Vietnamese",
            _ => "English",
        };
        match (self, vi) {
            (Self::Started, true) => (
                format!("Đang dịch: {title}"),
                format!("{} chương sang {lang}, chạy nền.", p.total),
            ),
            (Self::Started, false) => (
                format!("Translating: {title}"),
                format!("{} chapters into {lang}, in the background.", p.total),
            ),
            (Self::Done, true) => (
                format!("Đã dịch xong: {title}"),
                if p.failed > 0 {
                    format!("{} chương sang {lang}, {} chương lỗi.", p.done, p.failed)
                } else {
                    format!("{} chương sang {lang}.", p.done)
                },
            ),
            (Self::Done, false) => (
                format!("Translation done: {title}"),
                if p.failed > 0 {
                    format!("{} chapters into {lang}, {} failed.", p.done, p.failed)
                } else {
                    format!("{} chapters into {lang}.", p.done)
                },
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(done: i64, failed: i64) -> QueueProgress {
        QueueProgress {
            novel_id: 1,
            lang: "vi".into(),
            style: "plain".into(),
            total: 12,
            done,
            failed,
            queued: 0,
            running: 0,
            paused: 0,
            error: None,
        }
    }

    #[test]
    fn says_how_many_chapters_in_the_app_language() {
        let p = progress(10, 2);
        assert_eq!(
            QueueNote::Started.text("B", &p, true),
            (
                "Đang dịch: B".into(),
                "12 chương sang tiếng Việt, chạy nền.".into()
            )
        );
        assert_eq!(
            QueueNote::Done.text("B", &p, false),
            (
                "Translation done: B".into(),
                "10 chapters into Vietnamese, 2 failed.".into()
            )
        );
        assert_eq!(
            QueueNote::Done.text("B", &progress(12, 0), true).1,
            "12 chương sang tiếng Việt."
        );
    }
}
