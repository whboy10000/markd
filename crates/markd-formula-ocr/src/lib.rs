//! Markd 公式识别（Pix2Text-MFR 1.5 / ONNX Runtime CPU）。
//!
//! * [`engine`]：模型下载、图片预处理、ONNX 推理与 LaTeX 后处理；
//! * [`FormulaOcrState`] 与 [`show`]：弹窗状态与界面绘制（宿主应用每帧调用 [`show`]）。

mod dialog;
pub mod engine;
mod state;

pub use dialog::show;
pub use state::{FormulaOcrState, InsertMode, OcrOutcome};
