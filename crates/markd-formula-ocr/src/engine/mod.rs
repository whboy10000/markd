//! 公式识别核心引擎（独立于界面，便于后续性能优化与模型替换）。

pub mod download;
pub mod infer;
pub mod postprocess;
pub mod preprocess;
pub mod service;
pub mod tokenizer;

use std::fmt;

/// 公式识别错误分类；界面按类型给出友好提示。
#[derive(Debug, Clone)]
pub enum OcrError {
    Image(String),
    Model(String),
    Runtime(String),
    Recognition(String),
    Download(String),
    Cancelled,
}

impl fmt::Display for OcrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OcrError::Image(m)
            | OcrError::Model(m)
            | OcrError::Runtime(m)
            | OcrError::Recognition(m)
            | OcrError::Download(m) => f.write_str(m),
            OcrError::Cancelled => f.write_str("已取消"),
        }
    }
}

impl std::error::Error for OcrError {}
