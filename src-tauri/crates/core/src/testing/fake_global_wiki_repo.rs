use crate::modules::global_wiki::{GlobalEntry, GlobalFields, GlobalVector, GlobalWikiRepo};
use crate::shared::AppError;
use std::collections::HashMap;
use std::sync::Mutex;

/// In-memory `GlobalWikiRepo`; uids are "g1", "g2", ...
#[derive(Default)]
pub struct FakeGlobalWikiRepo {
    /// (row, removed).
    rows: Mutex<Vec<(GlobalEntry, bool)>>,
    /// uid → (vector, model).
    vectors: Mutex<HashMap<String, (Vec<f32>, String)>>,
}

fn entry(uid: &str, f: &GlobalFields, at: i64) -> GlobalEntry {
    GlobalEntry {
        uid: uid.into(),
        source: f.source.clone(),
        dest: f.dest.clone(),
        lang_source: f.lang_source.clone(),
        lang_dest: f.lang_dest.clone(),
        kind: f.kind.clone(),
        extra_info: f.extra_info.clone(),
        updated_at: at,
    }
}

impl GlobalWikiRepo for FakeGlobalWikiRepo {
    async fn list(&self) -> Result<Vec<GlobalEntry>, AppError> {
        let mut live: Vec<GlobalEntry> = self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, removed)| !removed)
            .map(|(e, _)| e.clone())
            .collect();
        live.sort_by(|a, b| {
            (a.source.to_lowercase(), &a.lang_dest).cmp(&(b.source.to_lowercase(), &b.lang_dest))
        });
        Ok(live)
    }

    async fn get(&self, uid: &str) -> Result<Option<GlobalEntry>, AppError> {
        let rows = self.rows.lock().unwrap();
        Ok(rows
            .iter()
            .find(|(e, _)| e.uid == uid)
            .map(|(e, _)| e.clone()))
    }

    async fn find_uid(
        &self,
        source: &str,
        lang_source: &str,
        lang_dest: &str,
    ) -> Result<Option<String>, AppError> {
        let rows = self.rows.lock().unwrap();
        Ok(rows
            .iter()
            .find(|(e, _)| {
                e.source == source && e.lang_source == lang_source && e.lang_dest == lang_dest
            })
            .map(|(e, _)| e.uid.clone()))
    }

    async fn update(&self, uid: &str, fields: &GlobalFields, at: i64) -> Result<bool, AppError> {
        let mut rows = self.rows.lock().unwrap();
        let Some(row) = rows.iter_mut().find(|(e, _)| e.uid == uid) else {
            return Ok(false);
        };
        *row = (entry(uid, fields, at), false);
        self.vectors.lock().unwrap().remove(uid);
        Ok(true)
    }

    async fn insert(&self, fields: &GlobalFields, at: i64) -> Result<String, AppError> {
        let mut rows = self.rows.lock().unwrap();
        let uid = format!("g{}", rows.len() + 1);
        rows.push((entry(&uid, fields, at), false));
        Ok(uid)
    }

    async fn remove(&self, uid: &str, at: i64) -> Result<(), AppError> {
        let mut rows = self.rows.lock().unwrap();
        if let Some((e, removed)) = rows.iter_mut().find(|(e, _)| e.uid == uid) {
            e.updated_at = at;
            *removed = true;
        }
        Ok(())
    }

    async fn unvectored(&self, model: &str) -> Result<Vec<(String, String)>, AppError> {
        let vectors = self.vectors.lock().unwrap();
        Ok(self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|(e, removed)| !removed && vectors.get(&e.uid).is_none_or(|(_, m)| m != model))
            .map(|(e, _)| (e.uid.clone(), e.source.clone()))
            .collect())
    }

    async fn set_vector(&self, uid: &str, vector: &[f32], model: &str) -> Result<(), AppError> {
        self.vectors
            .lock()
            .unwrap()
            .insert(uid.into(), (vector.to_vec(), model.into()));
        Ok(())
    }

    async fn vectored(
        &self,
        lang_source: Option<&str>,
        lang_dest: &str,
        model: &str,
    ) -> Result<Vec<GlobalVector>, AppError> {
        let vectors = self.vectors.lock().unwrap();
        Ok(self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|(e, removed)| {
                !removed
                    && e.lang_dest == lang_dest
                    && lang_source.is_none_or(|l| e.lang_source == l)
            })
            .filter_map(|(e, _)| {
                let (v, m) = vectors.get(&e.uid)?;
                (m == model).then(|| GlobalVector {
                    source: e.source.clone(),
                    dest: e.dest.clone(),
                    kind: e.kind.clone(),
                    extra_info: e.extra_info.clone(),
                    vector: v.clone(),
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(source: &str) -> GlobalFields {
        GlobalFields {
            source: source.into(),
            dest: "d".into(),
            lang_source: "en".into(),
            lang_dest: "vi".into(),
            kind: "term".into(),
            extra_info: String::new(),
        }
    }

    #[tokio::test]
    async fn lists_live_rows_by_source() {
        let repo = FakeGlobalWikiRepo::default();
        repo.insert(&fields("b"), 1).await.unwrap();
        let a = repo.insert(&fields("A"), 1).await.unwrap();
        repo.insert(&fields("c"), 1).await.unwrap();
        repo.remove("g3", 2).await.unwrap();
        let sources: Vec<String> = repo
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.source)
            .collect();
        assert_eq!(sources, vec!["A", "b"]);
        assert_eq!(a, "g2");
    }
}
