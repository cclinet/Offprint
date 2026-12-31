use std::future::Future;
use std::path::PathBuf;

/// Reserved abstraction for future paper translation (multi-language, markdown or PDF output).
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TranslationRequest {
    pub source_path: PathBuf,
    pub source_lang: Option<String>,
    pub target_lang: String,
    pub output_path: PathBuf,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TranslationResult {
    pub output_path: PathBuf,
}

#[allow(dead_code)]
pub trait PaperTranslator: Send + Sync {
    fn translate(
        &self,
        req: TranslationRequest,
    ) -> impl Future<Output = Result<TranslationResult, String>> + Send;
}
