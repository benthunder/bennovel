-- A chapter's content, one row per block (segments.rs). The book's own text (raw) has
-- style '' and `position` is the block's place in the chapter, from 0; a translation
-- is other rows with its language and AI style, each at the position of the raw
-- segment it translates. `content`: a JSON array of sentences for text, the key in
-- chapter_images for img. `chapter_translations` keeps the title, state and model;
-- its `content` is moved here by `segments::migrate_all` (see `migrate`) and left ''.
create table segments (
  id         integer primary key,
  chapter_id integer not null references chapters (id) on delete cascade,
  lang       text not null,
  style      text not null default '',
  position   integer not null check (position >= 0),
  type       text not null check (type in ('text', 'img')),
  content    text not null,
  unique (chapter_id, lang, style, position)
);
