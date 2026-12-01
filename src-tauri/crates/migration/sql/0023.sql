-- Local only (merge_queue.rs): the AI step of a book's smart merge as a queue, like
-- ai_jobs. The wiki is cut in blocks (`uids`, a JSON array of entry uids); each block's
-- answer (`groups`, JSON, smart_merge_ai.rs `Answered`) is kept, so a run cut short by
-- closing the app or a lost connection carries on from the blocks left.
create table wiki_merge_blocks (
  novel_id   integer not null references novels (id) on delete cascade,
  idx        integer not null,
  uids       text not null,
  status     text not null default 'queued'
             check (status in ('queued', 'running', 'done', 'failed', 'paused')),
  groups     text,
  error      text,
  created_at integer not null,
  primary key (novel_id, idx)
);
