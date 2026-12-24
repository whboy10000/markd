//! Author: aurelianus <aurelianus@126.com>
//! 图片 Data URI 编解码：Base64 内联图片与本地图片之间转换共用。

use base64::Engine as _;

/// 解码后的 data URI 内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedDataUri {
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// 是否为 `data:image/...` 图片地址。
pub fn is_data_image(url: &str) -> bool {
    url.trim_start().starts_with("data:image/")
}

/// 根据文件名或 URL 推断图片 MIME；识别不了统一回退 `image/png`。
pub fn mime_for_name(name: &str) -> &'static str {
    let clean = name.split(['?', '#']).next().unwrap_or(name);
    let lower = clean.to_ascii_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".jpe") {
        "image/jpeg"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".bmp") {
        "image/bmp"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".avif") {
        "image/avif"
    } else if lower.ends_with(".ico") {
        "image/x-icon"
    } else {
        "image/png"
    }
}

/// MIME 对应的本地文件扩展名（还原 Base64 图片到磁盘时用）。
pub fn ext_for_mime(mime: &str) -> &'static str {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/jpeg" | "image/jpg" | "image/pjpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" | "image/x-ms-bmp" => "bmp",
        "image/svg+xml" | "image/svg" => "svg",
        "image/avif" => "avif",
        "image/x-icon" | "image/vnd.microsoft.icon" => "ico",
        _ => "png",
    }
}

/// 按图片原始字节猜 MIME；未知时回退传入的文件名推断。
pub fn mime_for_bytes_or_name(bytes: &[u8], name: &str) -> &'static str {
    match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => "image/png",
        Ok(image::ImageFormat::Jpeg) => "image/jpeg",
        Ok(image::ImageFormat::Gif) => "image/gif",
        Ok(image::ImageFormat::WebP) => "image/webp",
        Ok(image::ImageFormat::Bmp) => "image/bmp",
        Ok(image::ImageFormat::Avif) => "image/avif",
        Ok(image::ImageFormat::Ico) => "image/x-icon",
        _ => mime_for_name(name),
    }
}

/// 把图片字节编码成 `data:<mime>;base64,...`。
pub fn encode_data_uri(mime: &str, bytes: &[u8]) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{mime};base64,{encoded}")
}

/// 解码 `data:<mime>[;base64],<payload>`；不是合法图片 data URI 时返回 None。
pub fn decode_data_uri(uri: &str) -> Option<DecodedDataUri> {
    let rest = uri.trim().strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let is_base64 = meta
        .split(';')
        .any(|part| part.eq_ignore_ascii_case("base64"));
    let mime = meta
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let mime = if mime.is_empty() {
        "image/png".to_string()
    } else {
        mime
    };
    if !mime.starts_with("image/") {
        return None;
    }
    let bytes = if is_base64 {
        let compact: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD
            .decode(compact.as_bytes())
            .or_else(|_| {
                // 兼容 URL-safe Base64 与缺失填充的写法。
                base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .decode(compact.trim_end_matches('=').as_bytes())
            })
            .ok()?
    } else {
        markd_core_ast::percent_decode(payload).into_bytes()
    };
    if bytes.is_empty() {
        return None;
    }
    Some(DecodedDataUri { mime, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_and_decode_roundtrip() {
        let bytes = b"\x89PNG\r\n\x1a\nfake-image-bytes";
        let uri = encode_data_uri("image/png", bytes);
        assert!(is_data_image(&uri));
        let decoded = decode_data_uri(&uri).expect("应能解码 data URI");
        assert_eq!(decoded.mime, "image/png");
        assert_eq!(decoded.bytes, bytes);
        assert_eq!(ext_for_mime(&decoded.mime), "png");
    }

    #[test]
    fn decode_supports_percent_and_rejects_non_image() {
        let plain = "data:image/svg+xml,%3Csvg%3E%3C%2Fsvg%3E";
        let decoded = decode_data_uri(plain).expect("百分号编码 SVG 应能解码");
        assert_eq!(decoded.mime, "image/svg+xml");
        assert_eq!(decoded.bytes, b"<svg></svg>");
        assert!(decode_data_uri("data:text/plain;base64,aGk=").is_none());
        assert!(!is_data_image("imgs/a.png"));
    }

    #[test]
    fn mime_detection() {
        assert_eq!(mime_for_name("a.JPG?x=1"), "image/jpeg");
        assert_eq!(mime_for_name("pic.webp"), "image/webp");
        assert_eq!(mime_for_name("unknown.bin"), "image/png");
        assert_eq!(ext_for_mime("image/jpeg"), "jpg");
    }
}
