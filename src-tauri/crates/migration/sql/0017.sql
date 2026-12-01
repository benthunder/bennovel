-- First and last page (1-based) of a PDF/DjVu chapter, kept with the chapter so its
-- pages are the same on a device without the kept original (a restored backup) or
-- with an app that groups pages differently.
alter table chapters add column page_from integer;
alter table chapters add column page_to integer;
