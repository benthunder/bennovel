-- Sync (see sync.rs): the library file is merged with another copy of it.
-- A book is the same on every device by its key, since ids are only local.
alter table novels add column book_key text;
update novels set book_key = lower(hex(randomblob(16)));
create unique index novels_book_key on novels (book_key);

-- When a favourite was added (epoch ms; 0 for those saved before sync existed).
alter table online_favorites add column added_at integer not null default 0;

-- Removals, so a merge doesn't bring back what was removed on another device.
-- `key` is the novel id (fav, history) or book_key (book); time in epoch ms.
create table tombstones (
  kind       text not null check (kind in ('fav', 'history', 'book')),
  key        text not null,
  deleted_at integer not null,
  primary key (kind, key)
);

-- Local only: sync bookkeeping (last synced version, reading_rev…).
create table sync_state (
  key   text primary key,
  value text not null
);
