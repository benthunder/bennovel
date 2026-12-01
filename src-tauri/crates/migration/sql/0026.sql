-- Words the user unlinked from a wiki entry (wiki.rs `unlink`), as a JSON array: never
-- an alias of it again, whoever merges or extracts, and never marked as it in the
-- reader. `wiki::drop_pieces_all` runs after this one: aliases that are only one word of
-- the entry's longer name ("Minh" of "Cố Tông Minh") go, then `wiki::tidy_vi_all`:
-- relations kept as English codes ("ally_of") and original names left in notes
-- ("Seol-Hwi") are written in Vietnamese.
alter table wiki_entries add column blocked text not null default '[]';
