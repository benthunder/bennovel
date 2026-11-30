//! Text for scanned pages. A PDF/DjVu book keeps its original file; pages whose text
//! layer is (nearly) empty are drawn as pictures and read by Tesseract in the app, one
//! chapter at a time, and the chapter's text is replaced with the result.

mod dto;
mod ports;
mod service;

pub use dto::{OcrPage, OcrProgress, OcrTask};
pub use ports::{OcrRepo, ScanSource, ScannedBooks};
pub use service::{OcrService, OCR_WIDTH};
