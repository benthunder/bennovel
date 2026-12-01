-- A chapter's number as the book shows it, as major.minor ("1.2": 1 and 2), so a chapter
-- can be added between two others and "1.10" stays apart from "1.1". `number` stays the
-- reading order. display_number is read into them once and no longer used.
alter table chapters add column number_major integer;
alter table chapters add column number_minor integer not null default 0;
update chapters
set number_major = cast(display_number as integer),
    number_minor = cast(round((display_number - cast(display_number as integer)) * 10) as integer)
where display_number is not null;
