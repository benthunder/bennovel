use super::CastPair;
use crate::shared::Finder;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Characters put in a prompt at most.
const MAX_PEOPLE: usize = 30;
/// Forms of address put in a prompt at most.
const MAX_ADDRESS: usize = 40;

/// The cast a chapter names, loaded once and put in each part's prompt (`prompt`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Cast {
    /// Name, gender, age.
    people: Vec<(String, String, String)>,
    pairs: Vec<CastPair>,
    /// The prompt is written in Vietnamese.
    vi: bool,
}

/// A gender, age or tone word in a Vietnamese prompt.
fn word_vi(w: &str) -> &str {
    match w {
        "male" => "nam",
        "female" => "nữ",
        "unknown" => "chưa rõ",
        "child" => "trẻ con",
        "teen" => "thiếu niên",
        "young adult" => "thanh niên",
        "adult" => "trưởng thành",
        "middle-aged" => "trung niên",
        "elder" => "già",
        "respectful" => "kính trọng",
        "familiar" => "thân quen",
        "intimate" => "thân mật",
        "cold" => "lạnh nhạt",
        "hostile" => "thù địch",
        "playful" => "đùa cợt",
        w => w,
    }
}

/// Which of `names` the text has, in one pass (names.rs).
fn present<'a>(names: impl Iterator<Item = &'a str>, text: &str) -> HashSet<String> {
    let names: Vec<Vec<&str>> = names.map(|n| vec![n]).collect();
    let hits = Finder::new(&names).hits(text);
    names
        .into_iter()
        .zip(hits)
        .filter(|(_, h)| *h > 0)
        .map(|(n, _)| n[0].to_string())
        .collect()
}

impl Cast {
    /// Only the people, and the pairs with both people, `text` names; `vi` when the
    /// prompt is written in Vietnamese.
    pub fn named(
        people: Vec<(String, String, String)>,
        pairs: Vec<CastPair>,
        text: &str,
        vi: bool,
    ) -> Self {
        let names = people
            .iter()
            .map(|p| p.0.as_str())
            .chain(pairs.iter().flat_map(|p| [p.from.as_str(), p.to.as_str()]));
        let here = present(names, text);
        Self {
            people: people.into_iter().filter(|p| here.contains(&p.0)).collect(),
            pairs: pairs
                .into_iter()
                .filter(|p| here.contains(&p.from) && here.contains(&p.to))
                .collect(),
            vi,
        }
    }

    /// The cast part of the prompt for one part of the chapter: the characters it names
    /// with their gender and age, and how those pairs address each other, raw words and
    /// the words this translation used for them. Empty when nothing is known of them.
    pub fn prompt(&self, text: &str) -> String {
        let mine = Cast::named(self.people.clone(), self.pairs.clone(), text, false);
        let vi = self.vi;
        let w = |x: &'_ str| -> String {
            if vi {
                word_vi(x).to_string()
            } else {
                x.to_string()
            }
        };
        let mut s = String::new();
        if !mine.people.is_empty() {
            s.push_str(if vi {
                "\nNHÂN VẬT trong đoạn này (giữ đúng giới tính và tuổi khi chọn đại từ, xưng hô):\n"
            } else {
                "\nCharacters in this text (keep their gender and age in pronouns and forms of address):\n"
            });
            for (name, gender, age) in mine.people.iter().take(MAX_PEOPLE) {
                let about: Vec<String> = [gender.as_str(), age.as_str()]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .map(w)
                    .collect();
                s.push_str(&format!("- {name}: {}\n", about.join(", ")));
            }
        }
        if !mine.pairs.is_empty() {
            s.push_str(if vi {
                "\nCÁCH XƯNG HÔ (người nói → người nghe: người nói tự xưng; gọi người nghe; giọng), theo văn bản gốc → theo bản tiếng Việt trước đó; giữ nguyên trừ khi quan hệ trong truyện thay đổi:\n"
            } else {
                "\nHow they address each other (speaker → listener: how the speaker calls themself; how they call the listener; tone), as the original writes it → as this translation wrote it before; keep it unless the story changes their relationship:\n"
            });
            for p in mine.pairs.iter().take(MAX_ADDRESS) {
                let word = |raw: &str, done: &Option<String>| match done.as_deref() {
                    Some(t) if !t.is_empty() && !raw.is_empty() => format!("{raw} → {t}"),
                    Some(t) if !t.is_empty() => format!("→ {t}"),
                    _ if !raw.is_empty() => raw.to_string(),
                    _ => "—".into(),
                };
                let mut line = format!(
                    "- {} → {}: {}; {}",
                    p.from,
                    p.to,
                    word(&p.self_raw, &p.self_term),
                    word(&p.calls_raw, &p.calls)
                );
                if !p.tone.is_empty() {
                    line.push_str(&format!("; {}", w(&p.tone)));
                }
                s.push_str(&line);
                s.push('\n');
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> CastPair {
        CastPair {
            from: "林动".into(),
            to: "青竹".into(),
            self_raw: "我".into(),
            calls_raw: "你".into(),
            tone: "intimate".into(),
            self_term: Some("ta".into()),
            calls: Some("nàng".into()),
        }
    }

    #[test]
    fn each_part_gets_only_who_it_names() {
        let people = vec![("林动".to_string(), "male".to_string(), String::new())];
        let cast = Cast::named(people, vec![pair()], "林动看着青竹。", true);
        assert!(cast
            .prompt("林动看着青竹。")
            .contains("- 林动 → 青竹: 我 → ta; 你 → nàng; thân mật"));
        let part = cast.prompt("林动走了。");
        assert!(part.contains("- 林动: nam") && !part.contains("青竹"));
        assert!(cast.prompt("Nobody.").is_empty());
    }
}
