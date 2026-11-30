/// Words that start with a capital letter, one to four in a row: what may be a name in
/// a text in a cased script ("Vương thành", "Lâm Động ca"). Not for Chinese and the like.
pub fn name_phrases(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |run: &[&str]| {
        for n in (1..=run.len().min(4)).rev() {
            for w in run.windows(n) {
                let p = w.join(" ");
                if p.chars().count() >= 2 && !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    };
    for sentence in text.split(|c: char| ".,;:!?…\"“”()[]「」—\n".contains(c)) {
        let mut run: Vec<&str> = Vec::new();
        for w in sentence.split_whitespace() {
            let w = w.trim_matches(|c: char| !c.is_alphanumeric());
            if w.chars().next().is_some_and(char::is_uppercase) {
                run.push(w);
            } else {
                add(&run);
                run.clear();
            }
        }
        add(&run);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitalised_runs_and_their_pieces() {
        assert_eq!(
            name_phrases("Lâm Động đi vào Vương Thành. Hắn cười."),
            vec![
                "Lâm Động",
                "Lâm",
                "Động",
                "Vương Thành",
                "Vương",
                "Thành",
                "Hắn"
            ]
        );
    }
}
