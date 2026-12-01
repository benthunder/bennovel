-- No more embeddings: the wiki is found by name (names.rs) from what the translations
-- keep in SQLite.
drop table wiki_vectors;
alter table llm_config drop column embed_model;
