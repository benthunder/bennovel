use bennovel_core::modules::genre_terms::GenreData;

macro_rules! tsv {
    ($genre:literal, $file:literal) => {
        (
            $genre,
            concat!($genre, "/", $file),
            include_str!(concat!(
                "../../../resources/genre-terms/",
                $genre,
                "/",
                $file
            )),
        )
    };
}

/// The genre term files the app carries (`resources/genre-terms/`): `global` holds for
/// every book, and each genre folder's terms win over the global ones.
pub const GENRE_DATA: GenreData = GenreData {
    version: include_str!("../../../resources/genre-terms/version.txt"),
    sources: &[
        tsv!("global", "address.tsv"),
        tsv!("global", "sects.tsv"),
        tsv!("global", "places.tsv"),
        tsv!("global", "people.tsv"),
        tsv!("wuxia", "terms.tsv"),
        tsv!("wuxia", "people.tsv"),
        tsv!("wuxia", "skills.tsv"),
        tsv!("wuxia", "places.tsv"),
        tsv!("xianxia", "terms.tsv"),
        tsv!("supernatural", "terms.tsv"),
        tsv!("politics", "terms.tsv"),
    ],
    suffixes: (
        "global/org-suffixes.tsv",
        include_str!("../../../resources/genre-terms/global/org-suffixes.tsv"),
    ),
};

#[cfg(test)]
mod tests {
    use super::*;
    use bennovel_core::modules::genre_terms::tsv::table;
    use std::collections::HashMap;

    /// Writes the data as a readable table, for review:
    /// `GENRE_TERMS_REVIEW=out.md cargo test --lib genre_data::tests::review`.
    #[test]
    fn review() {
        let Ok(out) = std::env::var("GENRE_TERMS_REVIEW") else {
            return;
        };
        let d = GENRE_DATA;
        let mut s = format!("# Bảng thuật ngữ dùng khi dịch (version {})\n", d.version());
        let files = d
            .sources
            .iter()
            .map(|(_, f, t)| (*f, *t))
            .chain([d.suffixes]);
        for (file, tsv) in files {
            let (head, rows) = table(tsv);
            s.push_str(&format!(
                "\n## {file} ({} dòng)\n\n| {} |\n|{}\n",
                rows.len(),
                head.join(" | "),
                "---|".repeat(head.len())
            ));
            for (_, cells) in rows {
                let cells: Vec<String> = (0..head.len())
                    .map(|i| cells.get(i).copied().unwrap_or("").replace('|', " / "))
                    .collect();
                s.push_str(&format!("| {} |\n", cells.join(" | ")));
            }
        }
        std::fs::write(out, s).unwrap();
    }

    #[test]
    fn every_tsv_reads_and_no_term_means_two_things() {
        let mut seen: HashMap<(String, String, String), (String, String)> = HashMap::new();
        for (genre, file, r) in GENRE_DATA.rows().unwrap_or_else(|e| panic!("{e}")) {
            for (lang, v) in &r.values {
                let key = (genre.to_string(), r.term.to_lowercase(), lang.clone());
                if let Some((f, old)) = seen.insert(key, (file.to_string(), v.clone())) {
                    assert_eq!(
                        &old, v,
                        "{genre}: {} is {old} in {f} but {v} in {file}",
                        r.term
                    );
                }
            }
            assert!(
                r.values.iter().any(|(l, _)| l == "vi") || r.src == "en",
                "{file}: {} has no vi",
                r.term
            );
        }
        for (_, file, tsv) in GENRE_DATA.sources {
            assert!(!table(tsv).1.is_empty(), "{file} is empty");
        }
        assert!(GENRE_DATA.suffix_rows().unwrap().len() > 20);
        assert!(
            GENRE_DATA.version().parse::<u32>().is_ok(),
            "version.txt must be a number"
        );
    }
}
