mod genre_terms_file;
mod sea_orm_genre_terms_store;

#[cfg(any(test, feature = "testing"))]
pub(crate) use genre_terms_file::create_tables;
pub use genre_terms_file::GenreTermsFile;
pub use sea_orm_genre_terms_store::SeaOrmGenreTermsStore;
