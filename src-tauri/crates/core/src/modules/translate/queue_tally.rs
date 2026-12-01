use super::{JobRow, QueueProgress};

/// Queue rows counted per request (book, language, style). For one book (`all` false)
/// the newest request comes first; for every book only requests with chapters left
/// count, oldest first. The error is a paused row's, else a failed one's (the greatest).
pub fn tally(rows: &[JobRow], all: bool) -> Vec<QueueProgress> {
    let mut out: Vec<(i64, QueueProgress)> = Vec::new();
    let (mut paused_error, mut failed_error) = (Vec::new(), Vec::new());
    for r in rows {
        let at = out
            .iter()
            .position(|(_, p)| p.novel_id == r.novel_id && p.lang == r.lang && p.style == r.style);
        let i = at.unwrap_or_else(|| {
            out.push((
                r.created_at,
                QueueProgress {
                    novel_id: r.novel_id,
                    lang: r.lang.clone(),
                    style: r.style.clone(),
                    ..Default::default()
                },
            ));
            paused_error.push(None);
            failed_error.push(None);
            out.len() - 1
        });
        let (first, p) = &mut out[i];
        *first = (*first).min(r.created_at);
        p.total += 1;
        let errors = match r.status.as_str() {
            "done" => {
                p.done += 1;
                None
            }
            "failed" => {
                p.failed += 1;
                Some(&mut failed_error[i])
            }
            "queued" => {
                p.queued += 1;
                None
            }
            "running" => {
                p.running += 1;
                None
            }
            "paused" => {
                p.paused += 1;
                Some(&mut paused_error[i])
            }
            _ => None,
        };
        if let (Some(kept), Some(e)) = (errors, &r.error) {
            if kept.as_ref().is_none_or(|k: &String| e > k) {
                *kept = Some(e.clone());
            }
        }
    }
    let mut out: Vec<(i64, QueueProgress)> = out
        .into_iter()
        .enumerate()
        .map(|(i, (first, mut p))| {
            p.error = paused_error[i].take().or_else(|| failed_error[i].take());
            (first, p)
        })
        .filter(|(_, p)| !all || p.done < p.total)
        .collect();
    match all {
        true => out.sort_by_key(|(first, _)| *first),
        false => out.sort_by_key(|(first, _)| std::cmp::Reverse(*first)),
    }
    out.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(novel_id: i64, lang: &str, status: &str, error: Option<&str>, at: i64) -> JobRow {
        JobRow {
            novel_id,
            lang: lang.into(),
            style: "natural".into(),
            status: status.into(),
            error: error.map(str::to_string),
            created_at: at,
        }
    }

    #[test]
    fn counts_each_request_with_the_paused_error_first() {
        let rows = vec![
            row(1, "vi", "done", None, 1),
            row(1, "vi", "failed", Some("bad"), 1),
            row(1, "vi", "paused", Some("no key"), 1),
            row(1, "en", "done", None, 5),
        ];
        let got = tally(&rows, false);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].lang, "en");
        let vi = &got[1];
        assert_eq!((vi.total, vi.done, vi.failed, vi.paused), (3, 1, 1, 1));
        assert_eq!(vi.error.as_deref(), Some("no key"));
        // Across books, a request with every chapter done is left out.
        let all = tally(&rows, true);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].lang, "vi");
    }
}
