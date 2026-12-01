-- The reader's replace rules (see rules.rs), one list per novel and language, synced.
-- `scope` 'online': `key` is a server novel id (no longer used); 'book': `key` is the imported
-- book's book_key. `rules` is a JSON array of {find, replace}; an emptied list stays
-- as '[]' so the removal reaches other devices. `updated_at` is epoch ms.
create table rule_lists (
  scope      text not null check (scope in ('online', 'book')),
  key        text not null,
  lang       text not null,
  rules      text not null,
  updated_at integer not null,
  primary key (scope, key, lang)
);
