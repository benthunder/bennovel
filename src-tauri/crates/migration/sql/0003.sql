-- Local only: the chapter number to show ("Chương 12"), from the file name for
-- folder imports or a "Chương 12: …" heading. `number` stays the reading order.
alter table chapters add column display_number real;
