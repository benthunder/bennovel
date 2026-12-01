-- Local only (wiki.rs `index_names`): the vector table of a book's proper nouns. One
-- row per name as the original writes it (an entry's name or one of its aliases) and
-- target language: the name the translation uses and its kind. `embedding` (float32,
-- read by sqlite-vec) is made by the embedding model set with the LLM from the raw
-- name and the translated one; null while there is none. Names that land close
-- together are the same entity written two ways, and their entries are merged.
create table wiki_names (
  id         integer primary key,
  novel_id   integer not null references novels (id) on delete cascade,
  raw        text not null,
  lang       text not null,
  translated text not null default '',
  kind       text not null,
  entry_uid  text not null,
  model      text,
  embedding  blob,
  updated_at integer not null,
  unique (novel_id, raw, lang)
);
create index wiki_names_entry on wiki_names (entry_uid);
alter table llm_config add column embed_model text not null default '';

-- Local only (translate.rs): how a book is translated besides language and style: its
-- genre (forms of address follow it) and the user's own extra instructions for the
-- prompt.
create table ai_book_prefs (
  novel_id     integer primary key references novels (id) on delete cascade,
  genre        text not null default '',
  instructions text not null default ''
);
