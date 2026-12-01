//! The two shapes of genre term file (README.md of `resources/genre-terms/`):
//! - a term file (header has `term`): one source spelling per row, one column per target
//!   language;
//! - a name file (header has no `term`): one sect / place / person per row, its target
//!   names (`vi`, `en`) and its spellings in each source language (`zh`, `ko`, `ja`, `en`,
//!   `convert` = Vietnamese convert text), several split by `|`.

use super::scan::script;
use super::TermRow;

/// Target languages a name file has a column for.
const TARGETS: &[&str] = &["vi", "en"];
/// Source columns of a name file besides the targets, and the language each stands for.
const SOURCE_COLS: &[(&str, &str)] = &[("zh", "zh"), ("ko", "ko"), ("ja", "ja"), ("convert", "vi")];

/// The header's columns, then the lines that are not empty or comments with their
/// line numbers.
pub fn table(tsv: &str) -> (Vec<String>, Vec<(usize, Vec<&str>)>) {
    let mut lines = tsv
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let head = lines
        .next()
        .map(|(_, h)| h.split('\t').map(|c| c.trim().to_string()).collect())
        .unwrap_or_default();
    let rows = lines
        .map(|(n, l)| (n + 1, l.split('\t').map(str::trim).collect()))
        .collect();
    (head, rows)
}

/// Reads one TSV file of either shape into terms.
pub fn parse(file: &str, tsv: &str) -> Result<Vec<TermRow>, String> {
    let (head, lines) = table(tsv);
    if head.is_empty() {
        return Ok(Vec::new());
    }
    let col = |name: &str| head.iter().position(|h| h == name);
    let mut rows = Vec::new();
    for (n, cells) in lines {
        if cells.len() > head.len() {
            return Err(format!("{file} line {n}: too many columns"));
        }
        let cell = |i: Option<usize>| i.and_then(|i| cells.get(i)).copied().unwrap_or("");
        let kind = match cell(col("kind")) {
            "" => "term",
            k => k,
        }
        .to_string();
        let note = cell(col("note")).to_string();
        let at = format!("{file} line {n}");
        match col("term") {
            Some(term_col) => rows.push(term_line(&head, &cells, term_col, kind, note, &at)?),
            None => rows.extend(name_line(&head, &cells, kind, note, &at)?),
        }
    }
    Ok(rows)
}

/// A term file's line: the term, then a column per target language.
fn term_line(
    head: &[String],
    cells: &[&str],
    term_col: usize,
    kind: String,
    note: String,
    at: &str,
) -> Result<TermRow, String> {
    let cell = |i: usize| cells.get(i).copied().unwrap_or("");
    let term = cell(term_col);
    if term.is_empty() {
        return Err(format!("{at}: no term"));
    }
    let values: Vec<(String, String)> = head
        .iter()
        .enumerate()
        .filter(|(_, h)| !matches!(h.as_str(), "term" | "kind" | "note"))
        .map(|(i, h)| (h.clone(), cell(i).to_string()))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    if values.is_empty() {
        return Err(format!("{at}: {term} has no translation"));
    }
    Ok(TermRow {
        term: term.to_string(),
        src: script(term).to_string(),
        kind,
        note,
        values,
    })
}

/// A name file's line: the names to use, then the spellings of the sources.
fn name_line(
    head: &[String],
    cells: &[&str],
    kind: String,
    note: String,
    at: &str,
) -> Result<Vec<TermRow>, String> {
    let cell = |c: &str| {
        head.iter()
            .position(|h| h == c)
            .and_then(|i| cells.get(i))
            .copied()
            .unwrap_or("")
    };
    let spellings = |c: &str| -> Vec<String> {
        cell(c)
            .split('|')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    };
    let targets: Vec<(String, String)> = TARGETS
        .iter()
        .filter_map(|t| Some((t.to_string(), spellings(t).into_iter().next()?)))
        .collect();
    let Some((_, vi)) = targets.iter().find(|(t, _)| t == "vi") else {
        return Err(format!("{at}: no vi name"));
    };
    let row = |term: String, src: &str, values: Vec<(String, String)>| TermRow {
        term,
        src: src.to_string(),
        kind: kind.clone(),
        note: note.clone(),
        values,
    };
    let mut rows = Vec::new();
    for (c, src) in SOURCE_COLS {
        for term in spellings(c) {
            if term.to_lowercase() != vi.to_lowercase() {
                rows.push(row(term, src, targets.clone()));
            }
        }
    }
    // English spellings, for an English book read in Vietnamese.
    for term in spellings("en") {
        rows.push(row(term, "en", vec![("vi".into(), vi.clone())]));
    }
    if rows.is_empty() {
        return Err(format!("{at}: {vi} has no source spelling"));
    }
    Ok(rows)
}

/// The organisation ending rows: (vi, en, zh, ko, ja, meaning).
pub fn suffixes(file: &str, tsv: &str) -> Result<Vec<[String; 6]>, String> {
    let (head, lines) = table(tsv);
    let col = |name: &str| head.iter().position(|h| h == name);
    let cols = ["vi", "en", "zh", "ko", "ja", "meaning"].map(col);
    lines
        .into_iter()
        .map(|(n, cells)| {
            let r = cols.map(|i| {
                i.and_then(|i| cells.get(i))
                    .copied()
                    .unwrap_or("")
                    .to_string()
            });
            if r[0].is_empty() || r[2].is_empty() {
                return Err(format!("{file} line {n}: needs vi and zh"));
            }
            Ok(r)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_term_file() {
        let rows = parse(
            "x",
            "term\tkind\ten\tvi\n# c\n\nA tông\tsect\tA Sect\tA phái\n",
        )
        .unwrap();
        assert_eq!(
            rows,
            vec![TermRow {
                term: "A tông".into(),
                src: "vi".into(),
                kind: "sect".into(),
                note: "".into(),
                values: vec![
                    ("en".into(), "A Sect".into()),
                    ("vi".into(), "A phái".into())
                ],
            }]
        );
        assert!(parse("x", "term\tvi\nA\t\n").is_err());
        assert!(parse("x", "term\tvi\nA\tb\tc\n").is_err());
    }

    #[test]
    fn reads_a_name_file() {
        let rows = parse(
            "x",
            "kind\tvi\ten\tzh\tko\tja\tconvert\nsect\tVõ Đang phái\tWudang Sect|Wudang Clan\t武当派|武當派\t무당파\t武当派\tVõ Đang tông\n",
        )
        .unwrap();
        type Got<'a> = (&'a str, &'a str, Vec<(&'a str, &'a str)>);
        let got: Vec<Got> = rows
            .iter()
            .map(|r| {
                let values = r
                    .values
                    .iter()
                    .map(|(a, b)| (a.as_str(), b.as_str()))
                    .collect();
                (r.term.as_str(), r.src.as_str(), values)
            })
            .collect();
        let both = vec![("vi", "Võ Đang phái"), ("en", "Wudang Sect")];
        assert_eq!(
            got,
            vec![
                ("武当派", "zh", both.clone()),
                ("武當派", "zh", both.clone()),
                ("무당파", "ko", both.clone()),
                ("武当派", "ja", both.clone()),
                ("Võ Đang tông", "vi", both.clone()),
                ("Wudang Sect", "en", vec![("vi", "Võ Đang phái")]),
                ("Wudang Clan", "en", vec![("vi", "Võ Đang phái")]),
            ]
        );
        assert!(parse("x", "kind\tvi\tzh\nsect\t\t武当派\n").is_err());
        assert!(parse("x", "kind\tvi\tzh\nsect\tA\t\n").is_err());
    }

    #[test]
    fn suffix_rows_need_vi_and_zh() {
        let tsv = "vi\ten\tzh\tko\tja\tmeaning\nphái\tSect\t派\t파\t派\tmột môn phái\n";
        assert_eq!(suffixes("s", tsv).unwrap()[0][2], "派");
        assert!(suffixes("s", "vi\tzh\nphái\t\n").is_err());
    }
}
