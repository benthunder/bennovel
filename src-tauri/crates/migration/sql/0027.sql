-- The wiki as source → dest pairs with both languages (wiki.rs):
-- - `lang_source`: the language an entry's original name (`name`, `raw`) is written in,
--   the book's own (the language the LLM found, else the import's). Two names are one
--   entry only when source and lang_source both match; the translated name never decides.
-- - `global_wiki`: the user's own wiki for every book (global_wiki.rs), with its vector
--   (letter trigrams of `source`, read by sqlite-vec).
-- - `wiki_relations` get a vector too (their words), so a relation can be searched.
-- - Views `novel_wiki` and `novel_wiki_relation` show a book's wiki in that same shape.
alter table wiki_entries add column lang_source text not null default '';
alter table wiki_names add column lang_source text not null default '';
alter table wiki_relations add column embedding blob;
alter table wiki_relations add column model text;
update wiki_entries set lang_source = coalesce((
  select case when a.source_lang is null or a.source_lang in ('', 'auto')
              then n.original_lang else a.source_lang end
  from novels n left join ai_books a on a.novel_id = n.id
  where n.id = wiki_entries.novel_id), '');
update wiki_names set lang_source = coalesce(
  (select e.lang_source from wiki_entries e where e.uid = wiki_names.entry_uid), '');
create table global_wiki (
  id          integer primary key,
  uid         text not null unique,
  source      text not null,
  dest        text not null,
  lang_source text not null,
  lang_dest   text not null,
  type        text not null default 'term',
  extra_info  text not null default '',
  model       text,
  embedding   blob,
  deleted     integer not null default 0,
  updated_at  integer not null,
  unique (source, lang_source, lang_dest)
);
create view novel_wiki as
  select n.novel_id, n.entry_uid, n.raw as source, n.translated as dest,
         n.lang_source, n.lang as lang_dest, n.kind as type,
         coalesce(json_extract(e.summaries, '$.' || n.lang), e.summary, '') as extra_info,
         n.model, n.embedding
  from wiki_names n join wiki_entries e on e.uid = n.entry_uid where e.deleted = 0;
create view novel_wiki_relation as
  select r.novel_id, r.uid, a.name as source, b.name as dest, a.lang_source,
         r.kind as type, r.note as extra_info, r.model, r.embedding
  from wiki_relations r
  join wiki_entries a on a.uid = r.from_uid join wiki_entries b on b.uid = r.to_uid
  where r.deleted = 0;
