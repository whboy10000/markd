//! 会话记录：把一轮对话里的事件以 JSON Lines 追加到
//! `~/.markd/acp/sessions/<session_id>.jsonl`，方便排查与回放。

use serde_json::{Value, json};
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct TranscriptWriter {
    path: PathBuf,
}

impl TranscriptWriter {
    /// 在会话目录下为 `session_id` 创建/打开记录文件。
    pub fn open(dir: &Path, session_id: &str) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let safe: String = session_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe = if safe.is_empty() {
            "session".to_string()
        } else {
            safe
        };
        Ok(Self {
            path: dir.join(format!("{safe}.jsonl")),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 追加一条带时间戳的事件。
    pub fn append(&self, kind: &str, payload: Value) -> io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        let line = json!({
            "ts": chrono::Utc::now().to_rfc3339(),
            "kind": kind,
            "payload": payload,
        });
        writeln!(file, "{line}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_jsonl_lines_and_sanitizes_name() {
        let dir = std::env::temp_dir().join(format!("markd-acp-transcript-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let writer = TranscriptWriter::open(&dir, "sess/../../x y").unwrap();
        assert!(writer.path().starts_with(&dir));
        assert_eq!(
            writer.path().file_name().unwrap().to_str(),
            Some("sess_______x_y.jsonl")
        );
        writer.append("user", json!({"text": "你好"})).unwrap();
        writer.append("agent", json!({"text": "hello"})).unwrap();
        let text = std::fs::read_to_string(writer.path()).unwrap();
        assert_eq!(text.lines().count(), 2);
        let first: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(first["kind"], "user");
        assert_eq!(first["payload"]["text"], "你好");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
