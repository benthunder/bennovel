-- Local only: online novels the reader saved or read, so favourites and
-- history show without a connection. Ids are server novel ids, a separate space
-- from the imported books in `novels`; `data` is the app's snapshot of the catalog
-- row (title, author, cover…) as JSON.
create table online_novels (
  id         integer primary key,
  data       text not null,
  updated_at text not null default (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- Favourites and reading history for online novels. Times are
-- epoch milliseconds, as the app keeps them.
create table online_favorites (
  novel_id   integer primary key references online_novels (id) on delete cascade,
  position   integer not null
);

create table online_history (
  novel_id       integer primary key references online_novels (id) on delete cascade,
  chapter_number integer not null check (chapter_number > 0),
  last_read_at   integer not null
);
