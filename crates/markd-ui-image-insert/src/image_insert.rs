//! Author: aurelianus <aurelianus@126.com>

//! 插入图片：把图片放进文档旁边的资源目录，并生成 Markdown 图片链接。
//!
//! 默认把图片复制到 `<文档目录>/<资源目录>/`（资源目录默认 `imgs`），
//! 文档里写相对路径（如 `imgs/a.png`）；未保存的文档回退到当前工作目录。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_ASSETS: &str = "imgs";

/// 直接 Ctrl+V 粘贴剪贴板图片时的默认资源目录名。
/// 对齐用户约定：自动在文档旁创建 `images/` 并把图片副本存进去，文档链接指回该副本。
pub const CLIPBOARD_ASSETS_DIR: &str = "images";

/// 剪贴板图片文件名的进程内自增序号：避免同一毫秒内多次粘贴产生同名文件。
static PASTE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 插入结果：Markdown 链接 + 本地文件位置（上传图床时读这里的字节）。
pub struct InsertedImage {
    /// 可直接插入文档的 `![alt](url)`。
    pub markdown: String,
    /// 图片替代文字（文件名去扩展名）。
    pub alt: String,
    /// 文档里实际写入的 URL（已做 Markdown 转义）；上传完成后用它做替换。
    pub url: String,
    /// 本地落盘位置；引用原文件时就是原文件。用于后台上传图床。
    pub path: Option<PathBuf>,
}

/// 未保存文档 / 不可写目录的回退位置：`~/.markd/assets`。
///
/// 不能用 `current_dir()`：从 Finder 启动 `.app` 时工作目录是 `/`（只读），
/// 往那里复制图片或写剪贴板图片都会报「Read-only file system」。
fn fallback_dir() -> PathBuf {
    crate::workspace::Config::dir().join("assets")
}

/// 文档是否有可用的所在目录（未命名文档没有）。
fn has_doc_dir(doc_path: Option<&Path>) -> bool {
    doc_path
        .and_then(|p| p.parent())
        .is_some_and(|p| !p.as_os_str().is_empty())
}

/// 文档所在目录；未保存的文档回退到 `~/.markd/assets`。
pub fn doc_dir(doc_path: Option<&Path>) -> PathBuf {
    doc_path
        .and_then(|p| p.parent())
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(fallback_dir)
}

/// 资源目录名：设置为空时回退到默认的 `imgs`。
fn assets_name(dir: &str) -> &str {
    let d = dir.trim();
    if d.is_empty() { DEFAULT_ASSETS } else { d }
}

/// 插入磁盘上的图片文件，返回可直接插进文档的 Markdown（`![alt](url)`）。
///
/// - `copy = true`：复制到文档旁的资源目录，链接指向复制后的文件；
/// - `copy = false`：不复制，直接引用原文件。
///
/// 文档目录不可写（只读磁盘、权限不足）时自动回退到 `~/.markd/assets`，
/// 并用绝对路径引用，保证插图/上传不会失败。
pub fn from_file(
    src: &Path,
    doc_path: Option<&Path>,
    copy: bool,
    assets: &str,
    relative: bool,
) -> std::io::Result<InsertedImage> {
    let has_doc = has_doc_dir(doc_path);
    let relative = relative && has_doc;
    match file_into(src, &doc_dir(doc_path), copy, assets, relative) {
        Ok(v) => Ok(v),
        Err(e) if has_doc => file_into(src, &fallback_dir(), copy, assets, false).map_err(|_| e),
        Err(e) => Err(e),
    }
}

fn file_into(
    src: &Path,
    base: &Path,
    copy: bool,
    assets: &str,
    relative: bool,
) -> std::io::Result<InsertedImage> {
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "image.png".to_string());
    let (link, alt, path) = if copy {
        let assets = assets_name(assets);
        let dir = base.join(assets);
        std::fs::create_dir_all(&dir)?;
        let (dest, dest_name) = unique_path(&dir, &name);
        std::fs::copy(src, &dest)?;
        let link = if relative {
            format!("{}/{}", assets.replace('\\', "/"), dest_name)
        } else {
            dest.to_string_lossy().to_string()
        };
        (link, stem(&dest_name), Some(dest))
    } else {
        let link = if relative {
            relative_to(base, src)
        } else {
            src.to_string_lossy().to_string()
        };
        (link, stem(&name), Some(src.to_path_buf()))
    };
    Ok(inserted(alt, link, path))
}

/// 把解码后的图片字节（例如 Base64 内联图片还原）写进文档旁的资源目录，
/// 返回可直接替换回文档的本地链接。只写副本，不覆盖已有文件。
pub fn from_bytes(
    bytes: &[u8],
    ext: &str,
    doc_path: Option<&Path>,
    assets: &str,
    relative: bool,
) -> std::io::Result<InsertedImage> {
    let ext = ext
        .trim_start_matches('.')
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    let ext = if ext.is_empty() {
        "png".to_string()
    } else {
        ext
    };
    let has_doc = has_doc_dir(doc_path);
    let relative = relative && has_doc;
    let base = doc_dir(doc_path);
    match bytes_into(bytes, &ext, &base, assets, relative) {
        Ok(v) => Ok(v),
        Err(e) if has_doc => bytes_into(bytes, &ext, &fallback_dir(), assets, false).map_err(|_| e),
        Err(e) => Err(e),
    }
}

fn bytes_into(
    bytes: &[u8],
    ext: &str,
    base: &Path,
    assets: &str,
    relative: bool,
) -> std::io::Result<InsertedImage> {
    let assets = assets_name(assets);
    let dir = base.join(assets);
    std::fs::create_dir_all(&dir)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = PASTE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (dest, name) = unique_path(&dir, &format!("inline-{stamp}-{seq}.{ext}"));
    crate::optimize::write_bytes_atomic(&dest, bytes)?;
    let link = if relative {
        format!("{}/{}", assets.replace('\\', "/"), name)
    } else {
        dest.to_string_lossy().to_string()
    };
    Ok(inserted(stem(&name), link, Some(dest)))
}

/// 把剪贴板图片（RGBA）存进文档旁的资源目录，返回 Markdown 图片链接。
/// 剪贴板图片没有原始文件，所以总是落盘；目录不可写时回退到用户目录。
pub fn from_clipboard(
    size: [usize; 2],
    pixels: &[egui::Color32],
    doc_path: Option<&Path>,
    assets: &str,
    relative: bool,
) -> std::io::Result<InsertedImage> {
    let (w, h) = (size[0], size[1]);
    let mut buf = Vec::with_capacity(w * h * 4);
    for p in pixels {
        // Color32 是预乘 alpha；写进 PNG 前要还原为非预乘 RGBA，否则半透明像素会发黑。
        buf.extend_from_slice(&p.to_srgba_unmultiplied());
    }
    let rgba = image::RgbaImage::from_raw(w as u32, h as u32, buf).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "剪贴板图片尺寸与像素数不一致",
        )
    })?;
    let has_doc = has_doc_dir(doc_path);
    let relative = relative && has_doc;
    match clipboard_into(&rgba, &doc_dir(doc_path), assets, relative) {
        Ok(v) => Ok(v),
        Err(e) if has_doc => clipboard_into(&rgba, &fallback_dir(), assets, false).map_err(|_| e),
        Err(e) => Err(e),
    }
}

/// 异步粘贴剪贴板图片的预备结果：链接与落盘位置已确定，PNG 编码与写盘交给后台线程。
pub struct PendingClipboardImage {
    /// 按最终路径生成的 Markdown 链接（若后台回退到用户目录，完成后用实际结果替换）。
    pub image: InsertedImage,
    dest: PathBuf,
    file_name: String,
    doc_has_dir: bool,
    assets: String,
    width: u32,
    height: u32,
    raw_rgba: Vec<u8>,
}

/// 立即准备剪贴板图片的落盘任务：像素转成非预乘 RGBA，算出 `images/image-*.png`
/// 目标路径并生成可马上插入文档的 Markdown；真正的建目录、PNG 编码与写盘由
/// [`finish_clipboard_image`] 在后台线程完成。
pub fn prepare_clipboard_image(
    size: [usize; 2],
    pixels: &[egui::Color32],
    doc_path: Option<&Path>,
    assets: &str,
    relative: bool,
) -> std::io::Result<PendingClipboardImage> {
    let (w, h) = (size[0], size[1]);
    if w == 0 || h == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "剪贴板图片尺寸为空",
        ));
    }
    let mut raw_rgba = Vec::with_capacity(w * h * 4);
    for p in pixels {
        raw_rgba.extend_from_slice(&p.to_srgba_unmultiplied());
    }
    if raw_rgba.len() != w.saturating_mul(h).saturating_mul(4) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "剪贴板图片尺寸与像素数不一致",
        ));
    }
    let has_doc = has_doc_dir(doc_path);
    let relative = relative && has_doc;
    let base = if has_doc {
        doc_dir(doc_path)
    } else {
        fallback_dir()
    };
    let assets = assets_name(assets).to_string();
    let dir = base.join(&assets);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = PASTE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file_name = format!("image-{stamp}-{seq}.png");
    let dest = dir.join(&file_name);
    let link = if relative {
        format!("{}/{}", assets.replace('\\', "/"), file_name)
    } else {
        dest.to_string_lossy().to_string()
    };
    Ok(PendingClipboardImage {
        image: inserted(stem(&file_name), link, Some(dest.clone())),
        dest,
        file_name,
        doc_has_dir: has_doc,
        assets,
        width: w as u32,
        height: h as u32,
        raw_rgba,
    })
}

/// 在后台线程完成剪贴板图片落盘：自动创建 `images/`，编码 PNG 并原子写入。
/// 文档目录不可写时自动回退到 `~/.markd/assets/images/` 并返回绝对路径链接。
pub fn finish_clipboard_image(mut job: PendingClipboardImage) -> std::io::Result<InsertedImage> {
    let rgba = image::RgbaImage::from_raw(job.width, job.height, std::mem::take(&mut job.raw_rgba))
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "剪贴板图片尺寸与像素数不一致",
            )
        })?;
    match write_png_atomic(&rgba, &job.dest) {
        Ok(()) => Ok(job.image),
        Err(e) if job.doc_has_dir => {
            let dir = fallback_dir().join(&job.assets);
            let (dest, name) = unique_path(&dir, &job.file_name);
            write_png_atomic(&rgba, &dest).map_err(|_| e)?;
            let link = dest.to_string_lossy().to_string();
            Ok(inserted(stem(&name), link, Some(dest)))
        }
        Err(e) => Err(e),
    }
}

/// 先编码成最佳压缩 PNG，再原子写入，避免渲染线程在 PNG 只写了一半时读到损坏文件。
/// 压缩在后台线程里跑（直接粘贴走 [`finish_clipboard_image`]），不会卡住 UI。
fn write_png_atomic(rgba: &image::RgbaImage, dest: &Path) -> std::io::Result<()> {
    let bytes = crate::optimize::encode_png_rgba(rgba)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    crate::optimize::write_bytes_atomic(dest, &bytes)
}

fn clipboard_into(
    rgba: &image::RgbaImage,
    base: &Path,
    assets: &str,
    relative: bool,
) -> std::io::Result<InsertedImage> {
    let assets = assets_name(assets);
    let dir = base.join(assets);
    std::fs::create_dir_all(&dir)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    // 同一毫秒内多次粘贴时文件名会撞车，unique_path 的「先查后写」在并发下
    // 也可能同时选中同一个名字；补一个进程内自增序号，保证每次都唯一。
    let seq = PASTE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (dest, name) = unique_path(&dir, &format!("image-{stamp}-{seq}.png"));
    write_png_atomic(rgba, &dest)?;
    let link = if relative {
        format!("{}/{}", assets.replace('\\', "/"), name)
    } else {
        dest.to_string_lossy().to_string()
    };
    Ok(inserted(stem(&name), link, Some(dest)))
}

/// 资源目录里已有同名文件时追加 `-1`、`-2`…，不覆盖用户已有图片。
fn unique_path(dir: &Path, name: &str) -> (PathBuf, String) {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return (candidate, name.to_string());
    }
    let p = Path::new(name);
    let base = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "image".to_string());
    let ext = p.extension().map(|e| e.to_string_lossy().to_string());
    for n in 1..10_000 {
        let name = match &ext {
            Some(e) => format!("{base}-{n}.{e}"),
            None => format!("{base}-{n}"),
        };
        let q = dir.join(&name);
        if !q.exists() {
            return (q, name);
        }
    }
    (candidate, name.to_string())
}

fn stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "image".to_string())
}

fn markdown(alt: &str, link: &str) -> String {
    let alt = alt.replace('[', "").replace(']', "");
    format!("![{}]({})", alt, escape_link(link))
}

/// 组装插入结果：markdown 里的 URL 与 `url` 字段保持同一份转义结果，
/// 图床上传完成后可以直接按字符串替换。
fn inserted(alt: String, link: String, path: Option<PathBuf>) -> InsertedImage {
    let url = escape_link(&link);
    InsertedImage {
        markdown: markdown(&alt, &link),
        alt,
        url,
        path,
    }
}

/// Markdown 的链接里空格/括号要转义，否则解析器会把地址截断。
fn escape_link(link: &str) -> String {
    link.replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29")
}

/// 计算 `target` 相对 `base` 的路径（写文档里用相对链接）。
/// 附件插入本地文件时同样用它，保证资源相对文档存放。
pub fn relative_to(base: &Path, target: &Path) -> String {
    let base = base.canonicalize().unwrap_or_else(|_| base.to_path_buf());
    let target = target
        .canonicalize()
        .unwrap_or_else(|_| target.to_path_buf());
    let mut b = base.components().peekable();
    let mut t = target.components().peekable();
    while b.peek().is_some() && b.peek() == t.peek() {
        b.next();
        t.next();
    }
    let mut out = PathBuf::new();
    for _ in b {
        out.push("..");
    }
    for c in t {
        out.push(c.as_os_str());
    }
    if out.as_os_str().is_empty() {
        ".".to_string()
    } else {
        out.to_string_lossy().replace('\\', "/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试结束自动删除临时目录，避免 /tmp 下残留 markd-img-*。
    struct TempDirGuard(PathBuf);
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("markd-img-{tag}-{stamp}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 插入磁盘图片：复制到 `<文档目录>/imgs/`，Markdown 用相对路径。
    #[test]
    fn copies_file_into_imgs_and_links_relatively() {
        let root = temp_dir("copy");
        let _dir_guard = TempDirGuard(root.clone());
        let doc = root.join("note.md");
        std::fs::write(&doc, "").unwrap();
        let src = root.join("a.png");
        std::fs::write(&src, b"fake").unwrap();

        let img = from_file(&src, Some(&doc), true, "imgs", true).unwrap();
        assert_eq!(img.markdown, "![a](imgs/a.png)");
        assert_eq!(img.url, "imgs/a.png");
        assert!(
            img.path
                .as_deref()
                .is_some_and(|p| p.ends_with("imgs/a.png"))
        );
        assert_eq!(
            std::fs::read(root.join("imgs/a.png")).unwrap(),
            b"fake",
            "图片应被复制到资源目录"
        );

        // 同名文件不覆盖，自动改名。
        let img = from_file(&src, Some(&doc), true, "imgs", true).unwrap();
        assert_eq!(img.markdown, "![a-1](imgs/a-1.png)");
        assert!(root.join("imgs/a-1.png").is_file());
    }

    /// 不复制时直接引用原文件的相对路径。
    #[test]
    fn links_original_file_when_not_copying() {
        let root = temp_dir("link");
        let _dir_guard = TempDirGuard(root.clone());
        let doc = root.join("note.md");
        std::fs::write(&doc, "").unwrap();
        let src = root.join("pics/b c.jpg");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&src, b"x").unwrap();

        let img = from_file(&src, Some(&doc), false, "imgs", true).unwrap();
        assert_eq!(img.markdown, "![b c](pics/b%20c.jpg)");
        assert_eq!(img.url, "pics/b%20c.jpg");
    }

    /// 剪贴板图片落盘成 png，并返回相对链接。
    #[test]
    fn clipboard_image_is_saved_as_png() {
        let root = temp_dir("paste");
        let _dir_guard = TempDirGuard(root.clone());
        let doc = root.join("note.md");
        std::fs::write(&doc, "").unwrap();
        let pixels = vec![egui::Color32::from_rgb(255, 0, 0); 4];

        let img = from_clipboard([2, 2], &pixels, Some(&doc), "imgs", true).unwrap();
        assert!(img.markdown.starts_with("![image-"), "{}", img.markdown);
        assert!(
            img.markdown.contains("](imgs/image-") && img.markdown.ends_with(".png)"),
            "{}",
            img.markdown
        );
        let file = img
            .markdown
            .split("](")
            .nth(1)
            .unwrap()
            .trim_end_matches(')')
            .to_string();
        let bytes = std::fs::read(root.join(&file)).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "应写成合法 PNG");
    }

    /// 异步粘贴：准备阶段立刻给出 `images/` 相对链接，后台完成时自动建目录并写出 PNG。
    #[test]
    fn prepared_clipboard_image_creates_images_dir_and_png() {
        let root = temp_dir("paste-async");
        let _dir_guard = TempDirGuard(root.clone());
        let doc = root.join("note.md");
        std::fs::write(&doc, "").unwrap();
        let pixels = vec![egui::Color32::from_rgb(12, 200, 80); 4];

        let job = prepare_clipboard_image([2, 2], &pixels, Some(&doc), CLIPBOARD_ASSETS_DIR, true)
            .unwrap();
        assert!(
            job.image.markdown.starts_with("![image-"),
            "{}",
            job.image.markdown
        );
        assert!(
            job.image.markdown.contains("](images/image-") && job.image.markdown.ends_with(".png)"),
            "{}",
            job.image.markdown
        );
        // 准备阶段还没写文件（真正建目录/存盘在后台）。
        assert!(!root.join("images").exists());

        let img = finish_clipboard_image(job).unwrap();
        assert!(root.join("images").is_dir(), "应自动创建 images 目录");
        let path = img.path.expect("应返回落盘路径");
        assert!(path.is_file(), "PNG 应真的落盘：{path:?}");
        assert_eq!(
            img.markdown,
            format!(
                "![{}](images/{})",
                img.alt,
                path.file_name().unwrap().to_string_lossy()
            )
        );
        let decoded = image::open(&path).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (2, 2));
        // 不残留临时文件。
        let leftovers: Vec<_> = std::fs::read_dir(root.join("images"))
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty(), "不应残留 .part 临时文件");
    }

    /// 未保存文档：图片落到 `~/.markd/assets`，链接用绝对路径。
    /// 回归：以前回退到 current_dir，Finder 启动的 .app 工作目录是只读的 `/`。
    #[test]
    fn unsaved_doc_uses_home_fallback() {
        let dir = doc_dir(None);
        assert!(
            dir.starts_with(crate::workspace::Config::dir()),
            "未保存文档应回退到用户目录：{dir:?}"
        );
        let pixels = vec![egui::Color32::from_rgb(1, 2, 3); 4];
        let img = from_clipboard([2, 2], &pixels, None, "imgs", true).unwrap();
        assert!(
            Path::new(&img.url).is_absolute(),
            "未保存文档应写绝对路径：{}",
            img.url
        );
        let path = img.path.clone().unwrap();
        assert!(path.is_file(), "图片应真的落盘：{path:?}");
        let _ = std::fs::remove_file(&path);
    }

    /// 文档目录不可写（只读磁盘/权限不足）时，自动回退到用户目录。
    #[cfg(unix)]
    #[test]
    fn readonly_doc_dir_falls_back_to_home() {
        use std::os::unix::fs::PermissionsExt;

        let root = temp_dir("readonly");
        let _dir_guard = TempDirGuard(root.clone());
        let doc = root.join("note.md");
        std::fs::write(&doc, "").unwrap();
        let mut perms = std::fs::metadata(&root).unwrap().permissions();
        perms.set_mode(0o555);
        std::fs::set_permissions(&root, perms).unwrap();

        let pixels = vec![egui::Color32::from_rgb(9, 9, 9); 4];
        let img = from_clipboard([2, 2], &pixels, Some(&doc), "imgs", true);
        // 恢复权限，保证后续清理能做。
        let mut perms = std::fs::metadata(&root).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&root, perms).unwrap();

        let img = img.expect("只读目录不应导致插图失败");
        assert!(
            Path::new(&img.url).is_absolute(),
            "应回退为绝对路径：{}",
            img.url
        );
        assert!(
            img.path
                .clone()
                .unwrap()
                .starts_with(crate::workspace::Config::dir()),
            "应写到用户目录：{:?}",
            img.path
        );
        let _ = std::fs::remove_file(img.path.unwrap());
        let _ = std::fs::remove_dir_all(root);
    }
}
