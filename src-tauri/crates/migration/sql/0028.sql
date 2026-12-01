-- The wiki keeps only proper nouns, aliases and translated names included: the AI now
-- says whether a name is proper or common. `wiki::drop_common_all` runs after this one:
-- aliases such as "tên này", "hắn", "the old man" and translated names such as "đường"
-- go, then the AI's entries that are not proper nouns.
select 1;
