-- Smart merge suggestions the user set aside as already right (smart_merge.rs `skip`):
-- one row per set of entries (`uids`, sorted, joined by '+'), never suggested again.
create table wiki_merge_skips (
  novel_id   integer not null references novels (id) on delete cascade,
  uids       text not null,
  created_at integer not null,
  primary key (novel_id, uids)
);
