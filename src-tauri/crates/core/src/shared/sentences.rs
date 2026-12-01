//! Sentences, cut offline by punctuation: 。！？ end a sentence straight away (Chinese,
//! Japanese), `. ! ? …` when a space and something that is not a lowercase letter
//! follow (Vietnamese, English…). Nothing inside quotes is cut, and a quote ending a
//! sentence stays with it ("…?" hắn nói. is one sentence).

const OPENING: &[char] = &['“', '‘', '「', '『', '《', '〈', '（', '(', '«', '【'];
const CLOSING: &[char] = &['”', '’', '」', '』', '》', '〉', '）', ')', '»', '】'];
const CLOSING_CJK: &[char] = &['”', '」', '』', '》', '〉', '）', '】'];
/// End a sentence wherever they are.
const CJK_ENDS: &[char] = &['。', '！', '？', '｡'];
/// End a sentence when a space follows.
const LATIN_ENDS: &[char] = &['.', '!', '?', '…'];
/// Words that end with a dot without ending the sentence.
const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "st", "jr", "sr", "prof", "vs", "etc", "e.g", "i.e", "no", "tp",
    "ths", "ts", "gs", "pgs",
];

/// The sentences of one paragraph, trimmed; a line break always ends one.
pub fn sentences(paragraph: &str) -> Vec<String> {
    let (out, balanced) = cut(paragraph, true);
    if balanced {
        out
    } else {
        // A quote that never closes would hold the rest of the paragraph together.
        cut(paragraph, false).0
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF | 0xAC00..=0xD7AF)
}

/// Cuts `p`; with `quotes`, never inside quotes. Returns whether every quote closed.
fn cut(p: &str, quotes: bool) -> (Vec<String>, bool) {
    let chars: Vec<char> = p.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    let mut straight = false; // inside "…"
    let mut i = 0;
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        let s = cur.trim();
        if !s.is_empty() {
            out.push(s.to_string());
        }
        cur.clear();
    };
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            flush(&mut cur, &mut out);
            depth = 0;
            straight = false;
            i += 1;
            continue;
        }
        cur.push(c);
        let inside = |depth: usize, straight: bool| quotes && (depth > 0 || straight);
        let mut closed_quote = false;
        if quotes {
            if OPENING.contains(&c) {
                depth += 1;
            } else if CLOSING.contains(&c) {
                if depth > 0 {
                    depth -= 1;
                    closed_quote = depth == 0 && !straight;
                }
            } else if c == '"' {
                straight = !straight;
                closed_quote = !straight && depth == 0;
            }
        }
        if closed_quote {
            // "…?" / “…！”: the sentence ends with the quote unless it carries on.
            let before = cur.chars().rev().nth(1);
            if before.is_some_and(|b| CJK_ENDS.contains(&b) || LATIN_ENDS.contains(&b)) {
                let mut j = i + 1;
                while j < chars.len() && CLOSING.contains(&chars[j]) {
                    cur.push(chars[j]);
                    j += 1;
                }
                i = j;
                if starts_new(&chars, i, true) {
                    flush(&mut cur, &mut out);
                }
                continue;
            }
            i += 1;
            continue;
        }
        if !inside(depth, straight) && (CJK_ENDS.contains(&c) || LATIN_ENDS.contains(&c)) {
            // Take the whole run: "?!", "...", "。」".
            let mut j = i + 1;
            while j < chars.len()
                && (CJK_ENDS.contains(&chars[j])
                    || LATIN_ENDS.contains(&chars[j])
                    || CLOSING.contains(&chars[j]))
            {
                cur.push(chars[j]);
                j += 1;
            }
            let run: String = chars[i..j].iter().collect();
            i = j;
            let ends = if run.chars().any(|r| CJK_ENDS.contains(&r)) {
                true
            } else if (j < chars.len() && !chars[j].is_whitespace())
                || (run == "." && abbreviation(&cur))
            {
                false // 3.14, "…không", "Mr."
            } else {
                starts_new(&chars, j, false)
            };
            if ends {
                flush(&mut cur, &mut out);
            }
            continue;
        }
        i += 1;
    }
    flush(&mut cur, &mut out);
    (out, depth == 0 && !straight)
}

/// Whether what comes from `at` (after spaces) starts a new sentence.
fn starts_new(chars: &[char], at: usize, after_quote: bool) -> bool {
    let next = chars[at.min(chars.len())..]
        .iter()
        .find(|c| !c.is_whitespace() || **c == '\n');
    match next {
        None | Some('\n') => true,
        Some(&c) if c.is_lowercase() => false,
        // “走吧！”他说。 is one sentence.
        Some(&c) if after_quote && is_cjk(c) => false,
        Some(_) => true,
    }
}

/// Whether the text ends with "Mr." or an initial ("J.").
fn abbreviation(text: &str) -> bool {
    let word = text
        .trim_end_matches('.')
        .rsplit(|c: char| c.is_whitespace() || OPENING.contains(&c) || c == '"')
        .next()
        .unwrap_or("");
    let mut letters = word.chars();
    if let (Some(first), None) = (letters.next(), letters.next()) {
        return first.is_uppercase();
    }
    ABBREVIATIONS.contains(&word.to_lowercase().as_str())
}

/// A paragraph from its sentences: a space between them, none after Chinese/Japanese.
pub fn join(sentences: &[String]) -> String {
    let mut out = String::new();
    for s in sentences {
        let tight = out
            .chars()
            .last()
            .is_some_and(|c| is_cjk(c) || CJK_ENDS.contains(&c) || CLOSING_CJK.contains(&c))
            && s.chars()
                .next()
                .is_some_and(|c| is_cjk(c) || OPENING.contains(&c));
        if !out.is_empty() && !tight {
            out.push(' ');
        }
        out.push_str(s);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese() {
        assert_eq!(
            sentences("林动睁开眼睛。“这是哪里？”他喃喃道。“走吧！”“好！”"),
            vec![
                "林动睁开眼睛。",
                "“这是哪里？”他喃喃道。",
                "“走吧！”",
                "“好！”"
            ]
        );
        assert_eq!(
            sentences("窗外下着雨……他沉默了。真的吗？！是的。"),
            vec!["窗外下着雨……他沉默了。", "真的吗？！", "是的。"]
        );
    }

    #[test]
    fn english_and_vietnamese() {
        assert_eq!(
            sentences("Mr. Smith paid 3.5 dollars... then left! Did he? “Yes,” she said. Hắn… không biết. Cuối cùng."),
            vec!["Mr. Smith paid 3.5 dollars... then left!", "Did he?", "“Yes,” she said.", "Hắn… không biết.", "Cuối cùng."]
        );
        assert_eq!(
            sentences("“Ngươi là ai? Từ đâu tới?” Lão giả hỏi. Hắn im lặng"),
            vec!["“Ngươi là ai? Từ đâu tới?”", "Lão giả hỏi.", "Hắn im lặng"]
        );
    }

    #[test]
    fn an_open_quote_does_not_hold_everything() {
        assert_eq!(
            sentences("\"Đi thôi. Trời tối rồi. Mau lên."),
            vec!["\"Đi thôi.", "Trời tối rồi.", "Mau lên."]
        );
        assert_eq!(
            sentences("Dòng một\nDòng hai"),
            vec!["Dòng một", "Dòng hai"]
        );
    }

    #[test]
    fn joins_sentences_tight_after_chinese() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(join(&s(&["Một.", "Hai."])), "Một. Hai.");
        assert_eq!(
            join(&s(&["林动睁开眼睛。", "“这是哪里？”"])),
            "林动睁开眼睛。“这是哪里？”"
        );
    }
}
