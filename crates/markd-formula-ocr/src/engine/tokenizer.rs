//! Pix2Text-MFR 的 GPT-2 ByteLevel BPE 解码器。
//!
//! 识别只需要「token id → 文本」，不需要词表编码；`tokenizer.json` 里保存的是
//! GPT-2 的 byte-level unicode 映射（例如 `Ġ` 代表空格字节），这里按官方
//! `ByteLevel` 解码器反查回字节，再以 UTF-8 拼出 LaTeX。

use std::collections::HashMap;

use serde_json::Value;

use super::OcrError;

pub struct Tokenizer {
    vocab: Vec<String>,
}

impl Tokenizer {
    pub fn from_json_str(json: &str) -> Result<Self, OcrError> {
        let root: Value = serde_json::from_str(json)
            .map_err(|e| OcrError::Model(format!("tokenizer.json 解析失败：{e}")))?;
        let vocab_obj = root
            .get("model")
            .and_then(|m| m.get("vocab"))
            .and_then(Value::as_object)
            .ok_or_else(|| OcrError::Model("tokenizer.json 缺少 model.vocab".into()))?;
        let mut pairs: Vec<(u32, String)> = Vec::with_capacity(vocab_obj.len());
        let mut max_id = 0_u32;
        for (piece, id) in vocab_obj {
            let id = id
                .as_u64()
                .ok_or_else(|| OcrError::Model("tokenizer.json 词表 id 非法".into()))?
                as u32;
            max_id = max_id.max(id);
            pairs.push((id, piece.clone()));
        }
        let mut vocab = vec![String::new(); max_id as usize + 1];
        for (id, piece) in pairs {
            vocab[id as usize] = piece;
        }
        Ok(Self { vocab })
    }

    pub fn len(&self) -> usize {
        self.vocab.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vocab.is_empty()
    }

    /// 把生成的 token 序列解码成字符串；跳过 `<pad>/<s>/</s>/<unk>/<mask>`。
    pub fn decode(&self, ids: &[u32]) -> String {
        let byte_map = byte_decoder();
        let mut bytes = Vec::new();
        for &id in ids {
            if id < 5 {
                continue;
            }
            let Some(piece) = self.vocab.get(id as usize) else {
                continue;
            };
            for ch in piece.chars() {
                match byte_map.get(&ch) {
                    Some(&b) => bytes.push(b),
                    None => {
                        let mut buf = [0_u8; 4];
                        bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    }
                }
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// GPT-2 `bytes_to_unicode()` 的逆映射：unicode 字符 → 原始字节。
fn byte_decoder() -> HashMap<char, u8> {
    let mut bs: Vec<u32> = (b'!' as u32..=b'~' as u32)
        .chain(0xA1..=0xAC)
        .chain(0xAE..=0xFF)
        .collect();
    let mut cs = bs.clone();
    let mut n = 0_u32;
    for b in 0..256_u32 {
        if !bs.contains(&b) {
            bs.push(b);
            cs.push(256 + n);
            n += 1;
        }
    }
    bs.into_iter()
        .zip(cs)
        .filter_map(|(b, c)| char::from_u32(c).map(|ch| (ch, b as u8)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toy_tokenizer() -> Tokenizer {
        // 手工构造：id 5 = "a", 6 = "Ġb", 7 = 中文 UTF-8 字节映射（fixture 仅用于验证映射）
        let json = r#"{"model":{"vocab":{"<pad>":0,"<s>":1,"</s>":2,"<unk>":3,"<mask>":4,"a":5,"Ġb":6,"é":7}}}"#;
        Tokenizer::from_json_str(json).unwrap()
    }

    #[test]
    fn byte_level_decodes_space_and_text() {
        let tok = toy_tokenizer();
        // 'é' 在 GPT-2 byte 映射里对应字节 0xE9？这里只验证不会 panic 且跳 special。
        let s = tok.decode(&[1, 5, 6, 2, 0, 4]);
        assert!(s.starts_with("a b"), "got {s:?}");
    }

    #[test]
    fn real_tokenizer_shape_matches_model() {
        // 真实模型词表 1868，头 5 个是特殊 token。
        let json = include_str!("../../assets/tokenizer.json");
        let tok = Tokenizer::from_json_str(json).unwrap();
        assert_eq!(tok.len(), 1868);
        let s = tok.decode(&[1, 5, 6, 2]);
        assert!(s.starts_with("!\""));
    }
}
