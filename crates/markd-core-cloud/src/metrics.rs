//! 打开链路耗时打点（`~/.markd/cloud/metrics.log`，每行一条 JSON）。
//!
//! 设计文档 6 节要求能验证「命中 P50<20ms / P95<60ms、未缓存 P50<120ms / P95<300ms」，
//! 每次 `open_fast` 结束都追加一条 [`OpenTrace`]，排查秒开回归时直接统计这个文件即可。

use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// 一次打开链路的耗时分解（单位毫秒）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OpenTrace {
    pub file_id: String,
    pub provider_id: String,
    /// 是否命中本地工作副本（方案 A：零网络）。
    pub cache_hit: bool,
    pub total_ms: f64,
    /// 读本地索引。
    pub index_ms: f64,
    /// 校验本地文件（mtime 变化时重算哈希）。
    pub verify_ms: f64,
    /// 首个网络字节到达（未命中时）。
    pub first_byte_ms: f64,
    /// 全部字节写完并校验通过。
    pub fetch_ms: f64,
    pub bytes: u64,
    /// 是否使用了首段优先（Range 首段）。
    pub first_segment_used: bool,
    pub recorded_at_ms: i64,
}

impl OpenTrace {
    pub fn new(file_id: &str, provider_id: &str) -> Self {
        Self {
            file_id: file_id.to_string(),
            provider_id: provider_id.to_string(),
            recorded_at_ms: crate::paths::now_ms(),
            ..Default::default()
        }
    }

    /// 追加写到 metrics.log（失败静默：指标不能影响主流程）。
    pub fn record(&self, metrics_file: &Path) {
        if let Some(parent) = metrics_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut line) = serde_json::to_string(self) {
            line.push('\n');
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(metrics_file)
            {
                let _ = f.write_all(line.as_bytes());
            }
        }
    }

    /// 读取最近 `limit` 条记录（统计/诊断用）。
    pub fn read_recent(metrics_file: &Path, limit: usize) -> Vec<OpenTrace> {
        let Ok(text) = std::fs::read_to_string(metrics_file) else {
            return Vec::new();
        };
        let mut out: Vec<OpenTrace> = text
            .lines()
            .filter_map(|l| serde_json::from_str::<OpenTrace>(l).ok())
            .collect();
        if out.len() > limit {
            out.drain(..out.len() - limit);
        }
        out
    }
}

/// 计算一组耗时的分位数（毫秒）。
pub fn percentile(values: &[f64], p: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((v.len() - 1) as f64 * p.clamp(0.0, 1.0)).round() as usize;
    Some(v[idx])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_and_read_recent_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("metrics.log");
        for i in 0..5 {
            let mut t = OpenTrace::new(&format!("f{i}"), "official");
            t.total_ms = i as f64;
            t.cache_hit = i % 2 == 0;
            t.record(&file);
        }
        let all = OpenTrace::read_recent(&file, 100);
        assert_eq!(all.len(), 5);
        let last3 = OpenTrace::read_recent(&file, 3);
        assert_eq!(last3.len(), 3);
        assert_eq!(last3[0].file_id, "f2");
        let totals: Vec<f64> = all.iter().map(|t| t.total_ms).collect();
        assert_eq!(percentile(&totals, 0.5), Some(2.0));
        assert_eq!(percentile(&totals, 0.95), Some(4.0));
        assert_eq!(percentile(&[], 0.5), None);
    }
}
