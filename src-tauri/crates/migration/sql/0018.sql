-- `chapter_translations.content` becomes a JSON array of blocks and sentences
-- (blocks.rs): [{"type":"text","content":["…","…"]},{"type":"img","content":"img_0003"}].
-- The rows kept as plain text are rewritten by `blocks::convert_all` (see `migrate`).
select 1;
