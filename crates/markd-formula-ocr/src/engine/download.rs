//! 模型与运行时资源的按需下载、校验与缓存管理。
//!
//! 模型不打包进安装包：首次启用公式识别时下载到平台数据目录，缓存命中直接加载。
//! 每个文件都先写 `.part`，校验 SHA-256 后再原子重命名；失败/取消删除半成品。

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::OcrError;

pub const MODEL_REPO: &str = "strangelab/pix2text-mfr-1.5-onnx-cache-fp16-storage";
pub const MODEL_REVISION: &str = "83d989fa42628bc104e889d370ca13a07de47379";
pub const MODEL_DIR_NAME: &str = "pix2text-mfr-1.5-onnx-cache-fp16";
const HF_MIRROR: &str = "https://hf-mirror.com";
const HF_ORIGIN: &str = "https://huggingface.co";

/// ONNX Runtime 1.20.1（Intel macOS universal2 wheel，内含 x86_64+arm64 dylib）。
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const ORT_WHEEL_NAME: &str = "onnxruntime-1.20.1-cp310-cp310-macosx_13_0_universal2.whl";
const ORT_WHEEL_SIZE: u64 = 30_996_314;
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const ORT_WHEEL_SHA256: &str = "e50ba5ff7fed4f7d9253a6baf801ca2883cc08491f9d32d78a80da57256a5439";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const ORT_WHEEL_URLS: [&str; 2] = [
    "https://mirrors.huaweicloud.com/repository/pypi/packages/4e/28/99f903b0eb1cd6f3faa0e343217d9fb9f47b84bca98bd9859884631336ee/onnxruntime-1.20.1-cp310-cp310-macosx_13_0_universal2.whl",
    "https://files.pythonhosted.org/packages/4e/28/99f903b0eb1cd6f3faa0e343217d9fb9f47b84bca98bd9859884631336ee/onnxruntime-1.20.1-cp310-cp310-macosx_13_0_universal2.whl",
];
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const ORT_DYLIB_ENTRY: &str = "onnxruntime/capi/libonnxruntime.1.20.1.dylib";
const ORT_DYLIB_NAME: &str = "libonnxruntime.dylib";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const ORT_DYLIB_SHA256: &str = "f713f7fdd4201fee5c2867eb308ba67a36904fcf409a93bcbadf837df8386aa1";
const ORT_RUNTIME_VERSION: &str = "onnxruntime-1.20.1";

#[derive(Clone, Debug)]
pub struct ModelFile {
    pub name: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub const MODEL_FILES: &[ModelFile] = &[
    ModelFile {
        name: "tokenizer.json",
        size: 113_168,
        sha256: "4ffbeb2143e6a38324bb6111b7a8109530d38a076a8439aa5777535f0a32758a",
    },
    ModelFile {
        name: "encoder_model.onnx",
        size: 43_908_677,
        sha256: "f8d8123a6cbfbbf6fc3c6a128a0b22813969e6ed76e3db53afe0a380e69a844e",
    },
    ModelFile {
        name: "decoder_model_merged.onnx",
        size: 32_196_694,
        sha256: "bdaca28c930e12a3d1149cac5327047fc3e63f32ea62c3cd88f578b74199662f",
    },
    ModelFile {
        name: "LICENSE",
        size: 1_067,
        sha256: "416a9f7130fa7f1800ab3d766e3e9535a8e8951eee7abbffd2974b8e9947e47b",
    },
];

/// 是否需要运行时下载 ONNX Runtime 动态库（Intel macOS 的 ort 无预编译包）。
pub const NEEDS_RUNTIME_DOWNLOAD: bool = cfg!(all(target_os = "macos", target_arch = "x86_64"));

/// 首次下载需要传输的总字节数（模型 + Intel macOS 运行时）。
pub fn download_total_bytes() -> u64 {
    let model: u64 = MODEL_FILES.iter().map(|f| f.size).sum();
    model
        + if NEEDS_RUNTIME_DOWNLOAD {
            ORT_WHEEL_SIZE
        } else {
            0
        }
}

/// 当前本机缓存的模型与运行时占用字节数。
pub fn cached_model_bytes() -> u64 {
    let mut total = 0_u64;
    let m = model_dir();
    if m.exists() {
        total += dir_size(&m);
    }
    if NEEDS_RUNTIME_DOWNLOAD {
        let rt = runtime_dir();
        if rt.exists() {
            total += dir_size(&rt);
        }
    }
    total
}

#[derive(Clone, Debug, Default)]
pub struct DownloadProgress {
    pub label: String,
    pub done: u64,
    pub total: u64,
}

/// 平台数据目录：
/// * macOS：`~/Library/Application Support/Markd`
/// * Windows：`%APPDATA%\Markd`
/// * Linux：`$XDG_DATA_HOME/markd` 或 `~/.local/share/markd`
///
/// 可用 `MARKD_FORMULA_OCR_DATA_DIR` 覆盖（测试与便携场景）。
pub fn data_root() -> PathBuf {
    if let Ok(dir) = std::env::var("MARKD_FORMULA_OCR_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Application Support/Markd");
        }
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("Markd");
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("markd");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".local/share/markd");
        }
    }
    std::env::temp_dir().join("markd")
}

pub fn model_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("MARKD_FORMULA_OCR_MODEL_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    data_root().join("models").join(MODEL_DIR_NAME)
}

pub fn runtime_dir() -> PathBuf {
    data_root().join("runtime").join(ORT_RUNTIME_VERSION)
}

/// Intel macOS 上运行时动态库路径（环境变量优先，其次缓存目录）。
pub fn ort_runtime_lib() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("MARKD_FORMULA_OCR_ORT_LIB") {
        if !p.trim().is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    if NEEDS_RUNTIME_DOWNLOAD {
        let p = runtime_dir().join(ORT_DYLIB_NAME);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// 模型文件是否齐全（只做存在与大小检查，避免每次启动重算 76 MB 哈希）。
pub fn model_present(dir: &Path) -> bool {
    let runtime_ok = !NEEDS_RUNTIME_DOWNLOAD || ort_runtime_lib().is_some_and(|p| p.is_file());
    runtime_ok
        && MODEL_FILES.iter().all(|f| {
            std::fs::metadata(dir.join(f.name))
                .map(|m| m.is_file() && m.len() == f.size)
                .unwrap_or(false)
        })
}

/// 删除模型缓存与（Intel macOS）运行时缓存，返回释放的字节数。
pub fn remove_cached_model() -> Result<u64, OcrError> {
    let mut freed = 0_u64;
    let dir = model_dir();
    if dir.exists() {
        freed += dir_size(&dir);
        std::fs::remove_dir_all(&dir)
            .map_err(|e| OcrError::Download(format!("删除模型缓存失败：{e}")))?;
    }
    if NEEDS_RUNTIME_DOWNLOAD {
        let rt = runtime_dir();
        if rt.exists() {
            freed += dir_size(&rt);
            std::fs::remove_dir_all(&rt)
                .map_err(|e| OcrError::Download(format!("删除运行时缓存失败：{e}")))?;
        }
    }
    Ok(freed)
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total += meta.len();
                } else if meta.is_dir() {
                    total += dir_size(&entry.path());
                }
            }
        }
    }
    total
}

fn is_cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::Relaxed)
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), OcrError> {
    if is_cancelled(cancel) {
        Err(OcrError::Cancelled)
    } else {
        Ok(())
    }
}

/// 确保运行时动态库（Intel macOS）与全部模型文件都已就绪。
pub fn ensure_ready<F: FnMut(DownloadProgress)>(
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<PathBuf, OcrError> {
    let model_dir = model_dir();
    std::fs::create_dir_all(&model_dir)
        .map_err(|e| OcrError::Download(format!("创建模型缓存目录失败：{e}")))?;
    let need_runtime = NEEDS_RUNTIME_DOWNLOAD && ort_runtime_lib().is_none_or(|p| !p.is_file());
    let missing: Vec<&ModelFile> = MODEL_FILES
        .iter()
        .filter(|f| {
            std::fs::metadata(model_dir.join(f.name))
                .map(|m| !(m.is_file() && m.len() == f.size))
                .unwrap_or(true)
        })
        .collect();
    if !need_runtime && missing.is_empty() {
        on_progress(DownloadProgress {
            label: "模型已就绪".to_string(),
            done: 1,
            total: 1,
        });
        return Ok(model_dir);
    }

    let total: u64 =
        missing.iter().map(|f| f.size).sum::<u64>() + if need_runtime { ORT_WHEEL_SIZE } else { 0 };
    let mut base = 0_u64;

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    if need_runtime {
        check_cancel(cancel)?;
        prepare_ort_runtime(cancel, |done| {
            on_progress(DownloadProgress {
                label: "正在准备运行环境（ONNX Runtime 1.20.1）".to_string(),
                done: base + done,
                total,
            });
        })?;
        base += ORT_WHEEL_SIZE;
    }

    for (i, file) in missing.iter().enumerate() {
        check_cancel(cancel)?;
        let dest = model_dir.join(file.name);
        let tmp = model_dir.join(format!("{}.part", file.name));
        let resolved: Vec<String> = [HF_MIRROR, HF_ORIGIN]
            .iter()
            .map(|host| format!("{host}/{MODEL_REPO}/resolve/{MODEL_REVISION}/{}", file.name))
            .collect();
        let urls: Vec<&str> = resolved.iter().map(String::as_str).collect();
        let display = format!("正在下载模型 {}/{} · {}", i + 1, missing.len(), file.name);
        download_with_retry(
            &urls,
            &tmp,
            &dest,
            file.size,
            file.sha256,
            cancel,
            &display,
            |done| {
                on_progress(DownloadProgress {
                    label: display.clone(),
                    done: base + done,
                    total,
                });
            },
        )?;
        base += file.size;
    }
    on_progress(DownloadProgress {
        label: "模型下载完成".to_string(),
        done: total,
        total,
    });
    Ok(model_dir)
}

fn download_with_retry<F: FnMut(u64)>(
    urls: &[&str],
    tmp: &Path,
    dest: &Path,
    expected_size: u64,
    expected_sha: &str,
    cancel: &AtomicBool,
    label: &str,
    mut on_progress: F,
) -> Result<(), OcrError> {
    let mut last_err = String::from("未知错误");
    for attempt in 0..3 {
        check_cancel(cancel)?;
        for url in urls {
            if is_cancelled(cancel) {
                let _ = std::fs::remove_file(tmp);
                return Err(OcrError::Cancelled);
            }
            match stream_to_part(
                url,
                tmp,
                expected_size,
                expected_sha,
                cancel,
                &mut on_progress,
            ) {
                Ok(()) => {
                    std::fs::rename(tmp, dest).map_err(|e| {
                        let _ = std::fs::remove_file(tmp);
                        OcrError::Download(format!("保存 {label} 失败：{e}"))
                    })?;
                    return Ok(());
                }
                Err(OcrError::Cancelled) => {
                    let _ = std::fs::remove_file(tmp);
                    return Err(OcrError::Cancelled);
                }
                Err(e) => {
                    let _ = std::fs::remove_file(tmp);
                    last_err = e.to_string();
                }
            }
        }
        if attempt < 2 {
            // 镜像偶发限流（约 5 秒）或瞬时断线：退避后重试。
            let mut waited = 0;
            while waited < 1500 {
                check_cancel(cancel)?;
                std::thread::sleep(Duration::from_millis(100));
                waited += 100;
            }
        }
    }
    Err(OcrError::Download(format!(
        "{label} 失败：{last_err}。请检查网络后重试。"
    )))
}

fn stream_to_part<F: FnMut(u64)>(
    url: &str,
    tmp: &Path,
    expected_size: u64,
    expected_sha: &str,
    cancel: &AtomicBool,
    on_progress: &mut F,
) -> Result<(), OcrError> {
    let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
        .timeout_global(Some(Duration::from_secs(600)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent
        .get(url)
        .header("User-Agent", "markd/1.0 (formula-ocr model download)")
        .call()
        .map_err(|e| OcrError::Download(format!("网络请求失败：{e}")))?;
    let status = resp.status().as_u16();
    if status != 200 {
        return Err(OcrError::Download(format!("服务器返回 HTTP {status}")));
    }
    if let Some(len) = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
    {
        if len != expected_size {
            return Err(OcrError::Download(format!(
                "返回大小不符（期望 {expected_size} 字节，实际 {len} 字节）"
            )));
        }
    }
    let mut file =
        File::create(tmp).map_err(|e| OcrError::Download(format!("创建临时文件失败：{e}")))?;
    let mut hasher = Sha256::new();
    let mut reader = resp.body_mut().as_reader();
    let mut buf = vec![0_u8; 64 * 1024];
    let mut done = 0_u64;
    on_progress(0);
    loop {
        if is_cancelled(cancel) {
            return Err(OcrError::Cancelled);
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| OcrError::Download(format!("读取下载数据失败：{e}")))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > expected_size {
            return Err(OcrError::Download(format!(
                "下载数据超过期望大小（{expected_size} 字节）"
            )));
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])
            .map_err(|e| OcrError::Download(format!("写入缓存失败：{e}")))?;
        on_progress(done);
    }
    file.flush()
        .map_err(|e| OcrError::Download(format!("写入缓存失败：{e}")))?;
    drop(file);
    if done != expected_size {
        return Err(OcrError::Download(format!(
            "下载不完整（{done}/{expected_size} 字节）"
        )));
    }
    let digest = format!("{:x}", hasher.finalize());
    if digest != expected_sha {
        return Err(OcrError::Download(format!(
            "SHA-256 校验失败（得到 {digest}，期望 {expected_sha}），文件已丢弃"
        )));
    }
    Ok(())
}

/// Intel macOS：下载 universal2 wheel，提取 dylib 并校验 SHA-256。
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
fn prepare_ort_runtime<F: FnMut(u64)>(
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<(), OcrError> {
    let dir = runtime_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| OcrError::Download(format!("创建运行时缓存目录失败：{e}")))?;
    let wheel_tmp = dir.join(format!("{ORT_WHEEL_NAME}.part"));
    let wheel_dest = dir.join(ORT_WHEEL_NAME);
    let dylib_tmp = dir.join(format!("{ORT_DYLIB_NAME}.part"));
    let dylib_dest = dir.join(ORT_DYLIB_NAME);
    download_with_retry(
        &ORT_WHEEL_URLS,
        &wheel_tmp,
        &wheel_dest,
        ORT_WHEEL_SIZE,
        ORT_WHEEL_SHA256,
        cancel,
        "运行环境（ONNX Runtime）",
        &mut on_progress,
    )?;
    check_cancel(cancel)?;
    let extract_result = (|| -> Result<(), OcrError> {
        let file = File::open(&wheel_dest)
            .map_err(|e| OcrError::Download(format!("打开运行时安装包失败：{e}")))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| OcrError::Download(format!("解析运行时安装包失败：{e}")))?;
        let mut entry = archive
            .by_name(ORT_DYLIB_ENTRY)
            .map_err(|e| OcrError::Download(format!("运行时安装包缺少动态库：{e}")))?;
        let mut out = File::create(&dylib_tmp)
            .map_err(|e| OcrError::Download(format!("写入运行时缓存失败：{e}")))?;
        let mut hasher = Sha256::new();
        let mut buf = [0_u8; 64 * 1024];
        loop {
            if is_cancelled(cancel) {
                return Err(OcrError::Cancelled);
            }
            let n = entry
                .read(&mut buf)
                .map_err(|e| OcrError::Download(format!("解压运行时失败：{e}")))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])
                .map_err(|e| OcrError::Download(format!("写入运行时缓存失败：{e}")))?;
        }
        out.flush()
            .map_err(|e| OcrError::Download(format!("写入运行时缓存失败：{e}")))?;
        let digest = format!("{:x}", hasher.finalize());
        if digest != ORT_DYLIB_SHA256 {
            return Err(OcrError::Download(format!(
                "ONNX Runtime 动态库校验失败（得到 {digest}）"
            )));
        }
        drop(out);
        std::fs::rename(&dylib_tmp, &dylib_dest)
            .map_err(|e| OcrError::Download(format!("保存运行时动态库失败：{e}")))?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&wheel_tmp);
    let _ = std::fs::remove_file(&wheel_dest);
    if extract_result.is_err() {
        let _ = std::fs::remove_file(&dylib_tmp);
    }
    extract_result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_specs_are_in_expected_order_and_size() {
        assert_eq!(MODEL_FILES.len(), 4);
        assert_eq!(MODEL_FILES[0].name, "tokenizer.json");
        let total: u64 = MODEL_FILES.iter().map(|f| f.size).sum();
        assert_eq!(total, 76_219_606);
        assert!(MODEL_FILES.iter().all(|f| f.sha256.len() == 64));
    }

    #[test]
    fn model_present_requires_every_file_with_exact_size() {
        let dir = std::env::temp_dir().join(format!("markd-ocr-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 空目录：模型不齐
        assert!(!model_present(&dir));
        for f in MODEL_FILES {
            std::fs::write(dir.join(f.name), vec![0_u8; f.size as usize]).unwrap();
        }
        let present = model_present(&dir);
        if NEEDS_RUNTIME_DOWNLOAD {
            // 没有运行时动态库时仍视为未就绪
            assert_eq!(present, ort_runtime_lib().is_some_and(|p| p.is_file()));
        } else {
            assert!(present);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
