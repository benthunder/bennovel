use super::super::scan::script;
use super::super::tsv;
use super::TermRow;
use crate::shared::embed;

/// One genre term file the app carries: (genre, file name, TSV).
pub type GenreSource = (&'static str, &'static str, &'static str);

/// The genre term files the app carries, which a store is built from.
#[derive(Debug, Clone, Copy)]
pub struct GenreData {
    /// The data's version (`version.txt`), raised with every change to the files.
    pub version: &'static str,
    pub sources: &'static [GenreSource],
    /// (file name, TSV) of the organisation endings.
    pub suffixes: (&'static str, &'static str),
}

impl GenreData {
    pub fn version(&self) -> &'static str {
        self.version.trim()
    }

    /// Every term of every file, with its genre.
    pub fn rows(&self) -> Result<Vec<(&'static str, &'static str, TermRow)>, String> {
        let mut out = Vec::new();
        for (genre, file, text) in self.sources {
            for row in tsv::parse(file, text)? {
                out.push((*genre, *file, row));
            }
        }
        Ok(out)
    }

    /// The organisation ending rows: (vi, en, zh, ko, ja, meaning).
    pub fn suffix_rows(&self) -> Result<Vec<[String; 6]>, String> {
        tsv::suffixes(self.suffixes.0, self.suffixes.1)
    }

    /// The vector of each distinct Latin-script spelling among `terms`.
    pub fn vectors<'a>(terms: impl IntoIterator<Item = &'a str>) -> Vec<(String, Vec<f32>)> {
        let mut seen = std::collections::HashSet::new();
        terms
            .into_iter()
            .filter(|t| script(t) == "vi" && seen.insert(*t))
            .map(|t| (t.to_string(), embed(t)))
            .collect()
    }

    /// A hash of the files (FNV-1a), to tell a store built from older data.
    pub fn hash(&self) -> String {
        let h = self
            .sources
            .iter()
            .flat_map(|(_, f, t)| [*f, *t])
            .chain([self.suffixes.1])
            .flat_map(|s| s.bytes().chain([0]))
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
                (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
            });
        format!("{h:016x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: GenreData = GenreData {
        version: "3\n",
        sources: &[(
            "wuxia",
            "wuxia/terms.tsv",
            "term\tvi\n师兄\tsư huynh\nVo Dang\tVõ Đang\n",
        )],
        suffixes: (
            "s.tsv",
            "vi\ten\tzh\tko\tja\tmeaning\nphái\tSect\t派\t파\t派\tm\n",
        ),
    };

    #[test]
    fn reads_its_files() {
        assert_eq!(DATA.version(), "3");
        let rows = DATA.rows().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].0, rows[0].2.term.as_str()), ("wuxia", "师兄"));
        assert_eq!(DATA.suffix_rows().unwrap().len(), 1);
        assert_eq!(DATA.hash().len(), 16);
    }

    #[test]
    fn only_latin_spellings_get_a_vector() {
        let v = GenreData::vectors(["师兄", "Vo Dang", "Vo Dang"]);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].0, "Vo Dang");
    }
}
