-- What places a level in its ladder and a character on it (wiki.rs `Meta`), as JSON:
-- a level's ladder (`system`, beside its `rank`) and stage, a character's current level
-- and stage. Copied into the vector table so the prompt and the merge can use it.
alter table wiki_entries add column meta text not null default '{}';
alter table wiki_names add column meta text not null default '{}';
