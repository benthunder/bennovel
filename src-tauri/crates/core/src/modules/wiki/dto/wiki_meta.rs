use crate::shared::head;
use serde::{Deserialize, Serialize};

/// Where a level stands in its ladder and where a character stands on one. A level
/// keeps its place in `WikiEntry::rank`; `system` names the ladder (a story can have
/// several: cultivation, alchemy, star ranks), so levels only compare within one. A
/// character's `level` is the name of its current level, and `stage` the step inside a
/// level (early 1, middle 2, late 3, peak 4) for either.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiMeta {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub system: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub level: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<i64>,
    #[serde(
        default,
        alias = "stage_name",
        skip_serializing_if = "String::is_empty"
    )]
    pub stage_name: String,
    /// A character's profile, in the wiki's language, one or two sentences each: what
    /// it is like, how old it is, where it comes from, what it is good at (beside the
    /// named skills it is linked to by `has_skill`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub personality: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub age: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub abilities: String,
    /// A skill's grade as the story ranks techniques ("Thiên giai", "Huyền cấp thượng
    /// phẩm") and how hard it is to learn or use, in the wiki's language.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub grade: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub difficulty: String,
}

impl WikiMeta {
    /// Only what fits `kind` (a ladder for a level, a current level for a character),
    /// trimmed and short.
    pub fn for_kind(self, kind: &str) -> Self {
        let t = |s: String| head(s.trim(), 60);
        let long = |s: String| head(s.trim(), 400);
        let stage = self.stage.filter(|s| (1..=20).contains(s));
        match kind {
            "level" => WikiMeta {
                system: t(self.system),
                stage,
                stage_name: t(self.stage_name),
                ..Default::default()
            },
            "character" => WikiMeta {
                level: t(self.level),
                stage,
                stage_name: t(self.stage_name),
                personality: long(self.personality),
                age: t(self.age),
                origin: long(self.origin),
                abilities: long(self.abilities),
                ..Default::default()
            },
            "skill" => WikiMeta {
                grade: t(self.grade),
                difficulty: long(self.difficulty),
                ..Default::default()
            },
            _ => WikiMeta::default(),
        }
    }

    /// `new`'s fields where it has them, else these.
    pub fn merged(self, new: WikiMeta) -> Self {
        let pick = |a: String, b: String| if b.is_empty() { a } else { b };
        WikiMeta {
            system: pick(self.system, new.system),
            level: pick(self.level, new.level),
            stage: new.stage.or(self.stage),
            stage_name: pick(self.stage_name, new.stage_name),
            personality: pick(self.personality, new.personality),
            age: pick(self.age, new.age),
            origin: pick(self.origin, new.origin),
            abilities: pick(self.abilities, new.abilities),
            grade: pick(self.grade, new.grade),
            difficulty: pick(self.difficulty, new.difficulty),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn for_kind_keeps_only_what_fits() {
        let m = WikiMeta {
            system: "Tu tiên".into(),
            level: "Kim Đan".into(),
            grade: "Thiên giai".into(),
            stage: Some(99),
            ..Default::default()
        };
        let level = m.clone().for_kind("level");
        assert_eq!(
            (level.system.as_str(), level.level.as_str()),
            ("Tu tiên", "")
        );
        assert_eq!(level.stage, None);
        let ch = m.clone().for_kind("character");
        assert_eq!((ch.system.as_str(), ch.level.as_str()), ("", "Kim Đan"));
        assert_eq!(m.clone().for_kind("skill").grade, "Thiên giai");
        assert_eq!(m.for_kind("place"), WikiMeta::default());
    }

    #[test]
    fn merged_takes_new_fields_where_set() {
        let old = WikiMeta {
            level: "A".into(),
            age: "15".into(),
            stage: Some(1),
            ..Default::default()
        };
        let new = WikiMeta {
            level: "B".into(),
            ..Default::default()
        };
        let m = old.merged(new);
        assert_eq!(
            (m.level.as_str(), m.age.as_str(), m.stage),
            ("B", "15", Some(1))
        );
    }

    #[test]
    fn reads_stage_name_in_either_case() {
        let m: WikiMeta = serde_json::from_str(r#"{"stage_name":"sơ kỳ"}"#).unwrap();
        assert_eq!(m.stage_name, "sơ kỳ");
        assert_eq!(serde_json::to_string(&WikiMeta::default()).unwrap(), "{}");
    }
}
