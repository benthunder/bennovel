//! Fakes shared by all tests (also other crates', with feature `testing`).
//! Never define a fake inside one test file.

mod fake_ai_queue_repo;
mod fake_book_memory;
mod fake_books_repo;
mod fake_chapter_facts_repo;
mod fake_chat;
mod fake_global_wiki_repo;
mod fake_library_archive;
mod fake_merge_queue_repo;
mod fake_name_index;
mod fake_original_files;
mod fake_part_cache_repo;
mod fake_part_store;
mod fake_passage_repo;
mod fake_replace_rules_repo;
mod fake_tool;
mod fake_translate_settings_repo;
mod fake_translation_repo;
mod fake_translation_rewriter;
mod fake_translator;
mod fake_wiki_repo;
mod fn_chat;
mod wiki_entry;

pub use fake_ai_queue_repo::FakeAiQueueRepo;
pub use fake_book_memory::FakeBookMemory;
pub use fake_books_repo::FakeBooksRepo;
pub use fake_chapter_facts_repo::FakeChapterFactsRepo;
pub use fake_chat::FakeChat;
pub use fake_global_wiki_repo::FakeGlobalWikiRepo;
pub use fake_library_archive::FakeLibraryArchive;
pub use fake_merge_queue_repo::FakeMergeQueueRepo;
pub use fake_name_index::FakeNameIndex;
pub use fake_original_files::FakeOriginalFiles;
pub use fake_part_cache_repo::FakePartCacheRepo;
pub use fake_part_store::FakePartStore;
pub use fake_passage_repo::FakePassageRepo;
pub use fake_replace_rules_repo::FakeReplaceRulesRepo;
pub use fake_tool::FakeTool;
pub use fake_translate_settings_repo::FakeTranslateSettingsRepo;
pub use fake_translation_repo::FakeTranslationRepo;
pub use fake_translation_rewriter::FakeTranslationRewriter;
pub use fake_translator::FakeTranslator;
pub use fake_wiki_repo::FakeWikiRepo;
pub use fn_chat::FnChat;
pub use wiki_entry::wiki_entry;
