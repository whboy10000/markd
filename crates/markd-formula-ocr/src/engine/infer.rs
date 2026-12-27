//! Pix2Text-MFR 1.5 ONNX 推理：DeiT 编码器 + 缓存解码器（贪心解码）。
//!
//! 模型来自 `strangelab/pix2text-mfr-1.5-onnx-cache-fp16-storage`：
//! * `encoder_model.onnx`：`pixel_values [1,3,384,384]` → `last_hidden_state [1,577,384]`
//! * `decoder_model_merged.onnx`：`input_ids`、`encoder_hidden_states`、
//!   `past_key_values.0..5.{decoder,encoder}.{key,value}`、`use_cache_branch`
//!   → `logits` + `present.0..5.{decoder,encoder}.{key,value}`

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use ort::environment::Environment;
use ort::ep;
use ort::session::Session;
use ort::session::SessionInputValue;
use ort::value::{DynValue, Tensor};

use super::OcrError;
use super::preprocess::INPUT_SIZE;
use super::tokenizer::Tokenizer;

pub const MAX_NEW_TOKENS: usize = 512;
const DECODER_START_TOKEN_ID: i64 = 1;
const EOS_TOKEN_ID: i64 = 2;
const PAD_TOKEN_ID: i64 = 0;
const NUM_LAYERS: usize = 6;
const NUM_HEADS: usize = 8;
const HEAD_DIM: usize = 32;

static ENV: OnceLock<Environment> = OnceLock::new();

fn environment(ort_lib: Option<&Path>) -> Result<&'static Environment, OcrError> {
    if let Some(env) = ENV.get() {
        return Ok(env);
    }
    // `ort::init_from` 只在 Intel macOS 的 `load-dynamic` 配置下可用；
    // 其余平台由 `download-binaries` 在构建期提供 ONNX Runtime，直接 `ort::init()`。
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    let builder = if let Some(path) = ort_lib {
        ort::init_from(path)
            .map_err(|e| OcrError::Runtime(format!("加载 ONNX Runtime 失败：{e}")))?
    } else {
        ort::init()
    };
    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    let builder = {
        let _ = ort_lib;
        ort::init()
    };
    let env = builder
        .with_execution_providers([ep::CPU::default().build()])
        .build()
        .map_err(|e| OcrError::Runtime(format!("初始化 ONNX Runtime 失败：{e}")))?;
    let _ = ENV.set(env);
    ENV.get()
        .ok_or_else(|| OcrError::Runtime("ONNX Runtime 环境初始化失败".into()))
}

pub struct Recognizer {
    encoder: Session,
    decoder: Session,
    tokenizer: Tokenizer,
    encoder_hidden_name: String,
    decoder_past_inputs: Vec<String>,
}

impl Recognizer {
    pub fn from_dir(dir: &Path, ort_lib: Option<&Path>) -> Result<Self, OcrError> {
        let env = environment(ort_lib)?;
        let encoder_path = dir.join("encoder_model.onnx");
        let decoder_path = dir.join("decoder_model_merged.onnx");
        let tokenizer_path = dir.join("tokenizer.json");
        for p in [&encoder_path, &decoder_path, &tokenizer_path] {
            if !p.is_file() {
                return Err(OcrError::Model(format!("缺少模型文件：{}", p.display())));
            }
        }
        let tokenizer_json = std::fs::read_to_string(&tokenizer_path)
            .map_err(|e| OcrError::Model(format!("读取 tokenizer.json 失败：{e}")))?;
        let tokenizer = Tokenizer::from_json_str(&tokenizer_json)?;
        let encoder = Session::builder(env)
            .map_err(|e| OcrError::Model(format!("创建编码器会话失败：{e}")))?
            .commit_from_file(&encoder_path)
            .map_err(|e| OcrError::Model(format!("加载编码器模型失败：{e}")))?;
        let decoder = Session::builder(env)
            .map_err(|e| OcrError::Model(format!("创建解码器会话失败：{e}")))?
            .commit_from_file(&decoder_path)
            .map_err(|e| OcrError::Model(format!("加载解码器模型失败：{e}")))?;

        let decoder_past_inputs: Vec<String> = decoder
            .inputs()
            .iter()
            .map(|i| i.name().to_string())
            .filter(|n| n.starts_with("past_key_values."))
            .collect();
        let decoder_past_output_count = decoder
            .outputs()
            .iter()
            .filter(|o| o.name().starts_with("present."))
            .count();
        if decoder_past_inputs.len() != NUM_LAYERS * 4
            || decoder_past_output_count != NUM_LAYERS * 4
        {
            return Err(OcrError::Model(format!(
                "解码器 KV cache 接口不符合预期：inputs={} outputs={}",
                decoder_past_inputs.len(),
                decoder_past_output_count
            )));
        }
        let encoder_input_names: Vec<String> = encoder
            .inputs()
            .iter()
            .map(|i| i.name().to_string())
            .collect();
        if !encoder_input_names.iter().any(|n| n == "pixel_values") {
            return Err(OcrError::Model(format!(
                "编码器缺少 pixel_values 输入：{encoder_input_names:?}"
            )));
        }
        Ok(Self {
            encoder,
            decoder,
            tokenizer,
            encoder_hidden_name: "last_hidden_state".to_string(),
            decoder_past_inputs,
        })
    }

    /// 对预处理好的 NCHW 张量做一次识别，返回清洗后的 LaTeX。
    pub fn recognize(&mut self, tensor_nchw: &[f32]) -> Result<String, OcrError> {
        let expected = 3 * INPUT_SIZE * INPUT_SIZE;
        if tensor_nchw.len() != expected {
            return Err(OcrError::Image(format!(
                "输入张量长度应为 {expected}，实际 {}",
                tensor_nchw.len()
            )));
        }
        let pixel = Tensor::from_array((
            [1_i64, 3, INPUT_SIZE as i64, INPUT_SIZE as i64],
            tensor_nchw.to_vec(),
        ))
        .map_err(|e| OcrError::Runtime(format!("构造 pixel_values 张量失败：{e}")))?;
        let outputs = self
            .encoder
            .run(ort::inputs!["pixel_values" => pixel])
            .map_err(|e| OcrError::Runtime(format!("编码器推理失败：{e}")))?;
        let encoder_hidden = outputs.get(&self.encoder_hidden_name).ok_or_else(|| {
            OcrError::Model(format!("编码器缺少输出 {}", self.encoder_hidden_name))
        })?;
        let (shape, hidden_data) = encoder_hidden
            .try_extract_tensor::<f32>()
            .map_err(|e| OcrError::Runtime(format!("读取编码器输出失败：{e}")))?;
        // 只保留一份 owned 的 encoder_hidden_states，每步解码复用引用，避免重复拷贝。
        let encoder_hidden_dims: Vec<i64> = shape.iter().map(|d| *d as i64).collect();
        let encoder_hidden = Tensor::from_array((encoder_hidden_dims, hidden_data.to_vec()))
            .map_err(|e| OcrError::Runtime(format!("构造 encoder_hidden_states 失败：{e}")))?;

        let mut past: Vec<(String, DynValue)> = Vec::with_capacity(NUM_LAYERS * 4);
        // merged decoder 虽然忽略 false 分支的 past，但 ONNX Runtime 要求所有输入都有合法 shape；
        // 首轮给全零 KV cache（形状 [1, 8, 1, 32]）。
        let dummy_len = NUM_HEADS * HEAD_DIM;
        let zero_data = vec![0.0_f32; dummy_len];
        for name in &self.decoder_past_inputs {
            let t = Tensor::from_array((
                [1_i64, NUM_HEADS as i64, 1, HEAD_DIM as i64],
                zero_data.clone(),
            ))
            .map_err(|e| OcrError::Runtime(format!("构造初始 KV cache 失败：{e}")))?;
            past.push((name.clone(), t.into_dyn()));
        }

        let mut generated: Vec<u32> = Vec::with_capacity(MAX_NEW_TOKENS);
        let mut last_token = DECODER_START_TOKEN_ID;
        for step in 0..MAX_NEW_TOKENS {
            let use_cache = step > 0;
            let ids = vec![last_token];
            let ids_tensor = Tensor::from_array(([1_i64, 1_i64], ids))
                .map_err(|e| OcrError::Runtime(format!("构造 input_ids 失败：{e}")))?;
            let cache_tensor = Tensor::from_array(([1_i64], vec![use_cache]))
                .map_err(|e| OcrError::Runtime(format!("构造 use_cache_branch 失败：{e}")))?;
            let mut inputs: Vec<(String, SessionInputValue)> = Vec::with_capacity(past.len() + 3);
            inputs.push(("input_ids".to_string(), SessionInputValue::from(ids_tensor)));
            inputs.push((
                "encoder_hidden_states".to_string(),
                SessionInputValue::from(&encoder_hidden),
            ));
            for (name, value) in &past {
                inputs.push((name.clone(), SessionInputValue::from(value)));
            }
            inputs.push((
                "use_cache_branch".to_string(),
                SessionInputValue::from(cache_tensor),
            ));
            let outputs = self
                .decoder
                .run(inputs)
                .map_err(|e| OcrError::Runtime(format!("解码器第 {step} 步推理失败：{e}")))?;
            let logits_value = outputs
                .get("logits")
                .ok_or_else(|| OcrError::Model("解码器缺少 logits 输出".into()))?;
            let (logit_shape, logit_data) = logits_value
                .try_extract_tensor::<f32>()
                .map_err(|e| OcrError::Runtime(format!("读取 logits 失败：{e}")))?;
            let last_dim = *logit_shape.last().unwrap_or(&(self.tokenizer.len() as i64)) as usize;
            let seq_len = logit_data.len() / last_dim.max(1);
            let last_logits = &logit_data[(seq_len.saturating_sub(1)) * last_dim..];
            let next_id = last_logits
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| a.total_cmp(b))
                .map(|(i, _)| i as u32)
                .unwrap_or(PAD_TOKEN_ID as u32);
            if next_id == EOS_TOKEN_ID as u32 {
                break;
            }
            generated.push(next_id);
            last_token = next_id as i64;

            // 把 present.* 直接作为下一轮的 past_key_values.*，不拷贝 KV cache 数据。
            let mut present: HashMap<String, DynValue> = HashMap::with_capacity(NUM_LAYERS * 4);
            for (name, value) in outputs.into_iter() {
                if name.starts_with("present.") {
                    present.insert(name.to_string(), value);
                }
            }
            // 关键：merged decoder 在 `use_cache_branch=true` 分支里，encoder KV 输出
            // 是为了满足 ONNX 输出签名而生成的空占位张量（shape 0×8×1×32），
            // 真正有效的 encoder KV 只在首轮（false 分支）产出。因此后续步只更新
            // decoder KV，encoder KV 必须一直沿用首轮的缓存。
            let mut old_past: HashMap<String, DynValue> =
                std::mem::take(&mut past).into_iter().collect();
            let mut next_past = Vec::with_capacity(NUM_LAYERS * 4);
            for input_name in &self.decoder_past_inputs {
                let is_decoder = input_name.contains(".decoder.");
                if step == 0 || is_decoder {
                    let output_name = input_name.replacen("past_key_values.", "present.", 1);
                    let value = present
                        .remove(&output_name)
                        .ok_or_else(|| OcrError::Model(format!("解码器缺少输出 {output_name}")))?;
                    next_past.push((input_name.clone(), value));
                } else {
                    let value = old_past
                        .remove(input_name)
                        .ok_or_else(|| OcrError::Model(format!("缺少上一轮缓存 {input_name}")))?;
                    next_past.push((input_name.clone(), value));
                }
            }
            past = next_past;
            if generated.len() >= MAX_NEW_TOKENS {
                break;
            }
        }
        if generated.is_empty() {
            return Err(OcrError::Recognition(
                "未能识别出公式，请换一张更清晰的图片".into(),
            ));
        }
        Ok(super::postprocess::clean_latex(
            &self.tokenizer.decode(&generated),
        ))
    }
}

/// 预热：只加载模型并跑一张白图，避免用户第一次点击时卡顿。
pub fn warm_up(recognizer: &mut Recognizer) {
    let whites = vec![1.0_f32; 3 * INPUT_SIZE * INPUT_SIZE];
    let _ = recognizer.recognize(&whites);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "需要真实模型（MARKD_FORMULA_OCR_TEST_MODEL_DIR，默认 /tmp/p2t）和 ONNX Runtime 动态库，手动运行验证端到端推理"]
    fn real_model_recognizes_simple_formula() {
        let dir =
            std::env::var("MARKD_FORMULA_OCR_TEST_MODEL_DIR").unwrap_or_else(|_| "/tmp/p2t".into());
        let ort_lib = std::env::var("MARKD_FORMULA_OCR_ORT_LIB").ok();
        let mut rec =
            Recognizer::from_dir(Path::new(&dir), ort_lib.as_deref().map(Path::new)).unwrap();
        let prepared = super::super::preprocess::prepare_image_bytes(include_bytes!(
            "../../assets/samples/sample_emc2.png"
        ))
        .unwrap();
        let start = std::time::Instant::now();
        let out = rec.recognize(&prepared.tensor).unwrap();
        eprintln!("OCR 输出：{out:?}，耗时 {:?}", start.elapsed());
        assert!(!out.is_empty());
        assert!(out.contains("E") || out.contains('='), "got {out:?}");
    }
}
