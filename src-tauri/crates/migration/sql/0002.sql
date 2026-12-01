-- Local only: pictures of imported books, named by the image paragraphs
-- (U+FFFC + key) in chapter_translations.content.
create table chapter_images (
  novel_id integer not null references novels (id) on delete cascade,
  key      text not null,
  mime     text not null,
  data     blob not null,
  primary key (novel_id, key)
);
