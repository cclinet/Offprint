use std::future::Future;
use std::path::{Path, PathBuf};

/// Reserved abstraction for future PDF-to-Markdown conversion (e.g. Marker, MinerU, LLM Vision).
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ConversionResult {
    pub markdown_path: PathBuf,
}

#[allow(dead_code)]
pub trait PdfToMarkdownConverter: Send + Sync {
    fn convert(
        &self,
        pdf_path: &Path,
        output_dir: &Path,
    ) -> impl Future<Output = Result<ConversionResult, String>> + Send;
}
