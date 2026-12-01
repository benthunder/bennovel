-- The wiki in every language (see wiki.rs). What an entry is and how entries link stays
-- the same in all languages; its words are kept per language and the reader's language
-- picks them, falling back to the raw text. Rebuilt to add the `level` kind (ranks,
-- cultivation realms), ordered by `rank`; `migrate` runs this with foreign keys off so
-- the relations and vectors keep pointing at the same rows.
create table wiki_entries_new (
  id            integer primary key,
  uid           text not null unique,
  novel_id      integer not null references novels (id) on delete cascade,
  kind          text not null check (kind in ('character', 'place', 'faction', 'item', 'level', 'term', 'other')),
  -- As written in the original text (the raw name).
  name          text not null,
  -- JSON object: the name to use per language, {"vi": "Lâm Động"}.
  names         text not null default '{}',
  -- JSON array of other names in the original text.
  aliases       text not null default '[]',
  -- Unused since the per-language `summaries`; kept for older files.
  summary       text not null default '',
  -- JSON object: the description per language; "raw" is in the book's own language.
  summaries     text not null default '{}',
  -- A level's place in its ladder, lowest first.
  rank          integer,
  first_chapter integer,
  source        text not null default 'ai' check (source in ('ai', 'user')),
  deleted       integer not null default 0,
  updated_at    integer not null,
  unique (novel_id, name)
);
-- A description was written in the language of the names the AI gave with it.
insert into wiki_entries_new (id, uid, novel_id, kind, name, names, aliases, summary, summaries,
    first_chapter, source, deleted, updated_at)
  select id, uid, novel_id, kind, name, names, aliases, '',
    case when summary = '' then '{}'
      else json_object(coalesce((select key from json_each(names) order by key = 'vi' desc limit 1), 'raw'), summary) end,
    first_chapter, source, deleted, updated_at
  from wiki_entries;
drop table wiki_entries;
alter table wiki_entries_new rename to wiki_entries;

-- `kind` is a relation type (wiki.rs REL_TYPES: master_of, member_of, located_in,
-- has_level…), shown in each language by the app; any other text is the user's or the
-- AI's own words, with `labels` holding them per language ({"vi": "nghĩa huynh"}).
alter table wiki_relations add column labels text not null default '{}';
