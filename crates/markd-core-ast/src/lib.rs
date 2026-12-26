//! Author: aurelianus <aurelianus@126.com>

//! Markdown AST 解析、锚点 slug 与 HTML 内联样式解析。

pub mod anchor;
pub mod code_mask;
pub mod ast;
pub mod html_style;
pub mod inline_code;
pub mod yfm;

/// 百分号解码：`%20` → 空格，`%E4%B8%AD` → 中文字符。
///
/// 非法转义（`%zz`、截断的 `%E4`）原样保留；解出的字节不是合法 UTF-8
/// （GBK 文件名）时整串退回原文——宁可显示原始地址，也不给出乱码。
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hi = (b[i + 1] as char).to_digit(16);
            let lo = (b[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}
