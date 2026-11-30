//! A chapter's text as sent and as it comes back: paragraphs, parts, replies.

/// Paragraphs that stand for a picture (U+FFFC + key) pass through untouched.
pub const IMAGE_MARK: char = '\u{FFFC}';

/// Where a reply's translation ends and the wiki facts of that part begin.
pub const WIKI_MARK: &str = "<<<WIKI>>>";

pub fn split_paragraphs(content: &str) -> Vec<String> {
    content
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
}

/// A reply's paragraphs as exactly `n`, one per block sent, so each lands on the block
/// it translates: paragraphs past the last block join it (as lines), blocks the reply
/// has nothing for stay empty.
pub fn fit(mut paras: Vec<String>, n: usize) -> Vec<String> {
    if paras.len() > n && n > 0 {
        let rest = paras.split_off(n - 1);
        paras.push(rest.join("\n"));
    }
    paras.resize(n, String::new());
    paras
}

/// Characters of the part before that go with a part as context.
pub const CONTEXT_CHARS: usize = 400;

/// A paragraph shorter than this is not cut in two when its reply is cut off.
pub const MIN_SPLIT_CHARS: usize = 200;

/// The end of the paragraph a part follows, at most `CONTEXT_CHARS`.
pub fn context_of(paragraph: &str) -> String {
    let n = paragraph.chars().count();
    paragraph
        .chars()
        .skip(n.saturating_sub(CONTEXT_CHARS))
        .collect()
}

/// The paragraphs of `process_content`'s `paragraphs`: a list, as the tool asks, or that list
/// sent as a JSON string, or one string of paragraphs, as some providers send it.
/// Taking these keeps the part on the tools, not sent again as text.
pub fn paragraph_blocks(value: &serde_json::Value) -> Option<Vec<String>> {
    use serde_json::Value;
    let list = |a: &Vec<Value>| -> Vec<String> {
        a.iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    };
    match value {
        Value::Array(a) => Some(list(a)),
        Value::String(s) => match serde_json::from_str::<Value>(s.trim()) {
            Ok(Value::Array(a)) => Some(list(&a)),
            _ if !s.trim().is_empty() => Some(
                s.split("\n\n")
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(str::to_string)
                    .collect(),
            ),
            _ => None,
        },
        _ => None,
    }
}

/// Where to cut `paras` so both halves hold about as much text (1..len).
pub fn half_by_size(paras: &[&str]) -> usize {
    let total: usize = paras.iter().map(|p| p.chars().count()).sum();
    let mut size = 0;
    for (i, p) in paras.iter().enumerate() {
        size += p.chars().count();
        if size * 2 >= total {
            return (i + 1).clamp(1, paras.len() - 1);
        }
    }
    paras.len() / 2
}

/// A long paragraph cut in two at the end of the sentence nearest its middle, or
/// at a space when it has no sentence end. None when it is too short to cut.
pub fn split_sentences_half(p: &str) -> Option<(&str, &str)> {
    let n = p.chars().count();
    if n < MIN_SPLIT_CHARS {
        return None;
    }
    let mid = p.char_indices().nth(n / 2).map(|(i, _)| i)?;
    let nearest = |is_cut: &dyn Fn(char) -> bool| {
        p.char_indices()
            .filter(|&(i, c)| is_cut(c) && i > 0 && i + c.len_utf8() < p.len())
            .map(|(i, c)| i + c.len_utf8())
            .min_by_key(|&i| i.abs_diff(mid))
    };
    let cut = nearest(&|c| matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | '…'))
        .or_else(|| nearest(&char::is_whitespace))
        .unwrap_or(mid);
    let (a, b) = p.split_at(cut);
    let (a, b) = (a.trim(), b.trim());
    (!a.is_empty() && !b.is_empty()).then_some((a, b))
}

/// The text of a reply and the wiki facts after `WIKI_MARK`, if any.
pub fn split_reply(reply: &str) -> (&str, Option<&str>) {
    match reply.split_once(WIKI_MARK) {
        Some((text, facts)) => (text, Some(facts)),
        None => (reply, None),
    }
}

/// Two replies as one: the texts joined by `sep`, then the facts of both.
pub fn join_replies(a: &str, b: &str, sep: &str) -> String {
    let ((ta, fa), (tb, fb)) = (split_reply(a), split_reply(b));
    let mut out = format!("{}{sep}{}", clean(ta), clean(tb));
    let facts: Vec<&str> = [fa, fb].into_iter().flatten().map(str::trim).collect();
    if !facts.is_empty() {
        out.push_str(&format!("\n{WIKI_MARK}\n{}", facts.join("\n")));
    }
    out
}

/// The paragraphs of a part's reply, `sent` paragraphs having been sent. They should
/// be split by blank lines; some models put them on single lines instead, so when
/// that gives fewer paragraphs than were sent, the lines are used when they come
/// closer to the count.
pub fn reply_paragraphs(text: &str, sent: usize) -> Vec<String> {
    let paras = split_paragraphs(text);
    if paras.len() >= sent {
        return paras;
    }
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();
    if lines.len() > paras.len() && lines.len() <= sent {
        lines
    } else {
        paras
    }
}

/// FNV-1a: a hash that stays the same across builds, for the parts' keys.
pub fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Put in front again when a part came back as words to the user.
pub const NO_CHATTER: &str = "\n\nLAST TIME YOU ANSWERED WITH A QUESTION OR A COMMENT. DO NOT. Translate or rewrite the text exactly as given, whatever its language, and reply with the result only. / LẦN TRƯỚC BẠN ĐÃ HỎI LẠI HOẶC BÌNH LUẬN. KHÔNG ĐƯỢC LÀM VẬY. Hãy dịch hoặc viết lại đúng văn bản nhận được, bất kể ngôn ngữ nào, và chỉ trả về kết quả.";

pub const CHATTER_ERROR: &str =
    "the model answered with a question or a comment instead of the text, twice";

/// Phrases of a model talking to the user about the task instead of giving the text.
pub const CHATTER: &[&str] = &[
    "bạn có thể cung cấp",
    "vui lòng cung cấp",
    "văn bản bạn cung cấp",
    "văn bản bạn gửi",
    "bạn đã cung cấp",
    "tôi hiểu nhiệm vụ",
    "tôi cần văn bản",
    "tôi cần bản gốc",
    "bản gốc tiếng",
    "could you provide",
    "can you provide",
    "please provide",
    "the text you provided",
    "the text you've provided",
    "you have provided",
    "i understand the task",
    "i need the original",
    "as an ai",
];

/// Whether a part's text is the model talking to the user rather than the text: one
/// of the `CHATTER` phrases (that the original does not have) in a reply much
/// shorter than the part, or one that only asks.
pub fn chatter(text: &str, paras: &[&str]) -> bool {
    let reply = text.to_lowercase();
    let source = paras.join("\n").to_lowercase();
    let said = CHATTER
        .iter()
        .any(|p| reply.contains(p) && !source.contains(p));
    if !said {
        return false;
    }
    let short = reply.chars().count() * 2 < source.chars().count();
    let asks = reply.trim_end().ends_with('?') && !source.trim_end().ends_with('?');
    short || asks
}

/// A reply without the ``` fence some models put around it.
pub fn clean(reply: &str) -> String {
    let t = reply.trim();
    let t = t
        .strip_prefix("```")
        .map(|rest| rest.split_once('\n').map(|(_, body)| body).unwrap_or(""))
        .unwrap_or(t);
    t.strip_suffix("```")
        .unwrap_or(t)
        .replace("\r\n", "\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn paragraphs_sent_as_a_string_is_still_the_text() {
        let want = vec!["Một.".to_string(), "Hai.".to_string()];
        assert_eq!(
            paragraph_blocks(&json!(["Một.", "Hai."])),
            Some(want.clone())
        );
        assert_eq!(
            paragraph_blocks(&json!("[\"Một.\", \"Hai.\"]")),
            Some(want.clone())
        );
        assert_eq!(paragraph_blocks(&json!("Một.\n\nHai.")), Some(want));
        assert_eq!(paragraph_blocks(&json!("  ")), None);
        assert_eq!(paragraph_blocks(&json!(3)), None);
    }

    #[test]
    fn a_reply_that_asks_back_is_not_taken_as_the_text() {
        let src = ["Heavenly Demon Cultivation Simulation", "- 천마육성 시뮬레이션 -", "Chapter 101", "\u{201c}How did you get here?\u{201d}", "As the servants removed the body from the room, Geum Man-jang quickly handed a chair to Seol-Hwi."];
        let asked = "Tôi hiểu nhiệm vụ. Đang dịch chương 152 từ tiếng Hàn.\n\nTuy nhiên, văn bản bạn cung cấp đã là tiếng Anh.\n\nBạn có thể cung cấp bản tiếng Hàn gốc để tôi dịch không?";
        assert!(chatter(asked, &src));
        let real = "Mô phỏng tu luyện Thiên Ma\n\n- 천마육성 시뮬레이션 -\n\nChương 101\n\n“Sao ngươi tới được đây?”\n\nKhi đám người hầu khiêng thi thể ra khỏi phòng, Kim Vạn Trượng vội đưa ghế cho Tuyết Huy.";
        assert!(!chatter(real, &src));
        // A line of the story that says "you provided" is not chatter when the original says it too.
        assert!(!chatter(
            "the text you provided was a lie, he said.",
            &["the text you provided was a lie, he said."]
        ));
    }

    #[test]
    fn paragraphs_on_single_lines_are_split() {
        assert_eq!(reply_paragraphs("a\nb\nc", 3), vec!["a", "b", "c"]);
        assert_eq!(reply_paragraphs("a\n\nb", 2), vec!["a", "b"]);
        // More lines than were sent: a paragraph with line breaks, kept whole.
        assert_eq!(reply_paragraphs("a\nb\nc", 1), vec!["a\nb\nc"]);
        assert_eq!(half_by_size(&["aaaa", "b", "c", "d"]), 1);
        assert_eq!(half_by_size(&["a", "b"]), 1);
        // One paragraph per block sent, whatever the reply's count.
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(fit(p(&["a", "b", "c"]), 2), p(&["a", "b\nc"]));
        assert_eq!(fit(p(&["a"]), 3), p(&["a", "", ""]));
    }

    #[test]
    fn replies_split_join_and_lose_their_fence() {
        let a = format!("Một.\n{WIKI_MARK}\n{{\"entries\":[]}}");
        assert_eq!(split_reply(&a), ("Một.\n", Some("\n{\"entries\":[]}")));
        let joined = join_replies(&a, "Hai.", "\n\n");
        assert!(joined.starts_with("Một.\n\nHai.\n<<<WIKI>>>"));
        assert_eq!(clean("```text\nA\n```"), "A");
        assert_eq!(context_of(&"x".repeat(500)).chars().count(), CONTEXT_CHARS);
        assert!(split_sentences_half("short").is_none());
        assert_eq!(fnv1a("a"), fnv1a("a"));
        assert_eq!(split_paragraphs(" a \n\n\n b "), vec!["a", "b"]);
    }
}
