//! 把 `assets/lang-icons/` 下的 devicon SVG 编译期嵌入二进制。
//!
//! 生成 `lang_icon_table.rs`：`mapping.tsv` 里每个语言写法（规范 id 或常见别名）
//! 映射到一份 `include_bytes!` 的 SVG 字节。发布包不携带资源目录，运行时也不
//! 读取工作区 `assets/`；图标在首次绘制时用 resvg 栅格化成 egui 纹理并缓存。

use std::env;
use std::fs;
use std::path::Path;

fn main() {
    let manifest = env::var("CARGO_MANIFEST_DIR").unwrap();
    let dir = Path::new(&manifest).join("assets/lang-icons");
    let mapping_path = dir.join("mapping.tsv");
    println!("cargo:rerun-if-changed={}", mapping_path.display());
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut entries: Vec<(String, String)> = Vec::new();
    for line in fs::read_to_string(&mapping_path)
        .expect("读取 mapping.tsv")
        .lines()
    {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, slug)) = line.split_once('\t') else {
            panic!("mapping.tsv 行格式应为 key<TAB>slug: {line}");
        };
        entries.push((key.trim().to_ascii_lowercase(), slug.trim().to_string()));
    }

    // 同名 slug 只 embed 一次：生成一个 `bytes_for_slug` 函数，key 表指向它。
    let mut slugs: Vec<String> = entries.iter().map(|(_, s)| s.clone()).collect();
    slugs.sort();
    slugs.dedup();
    let mut byte_fn = String::new();
    byte_fn.push_str("pub(crate) fn lang_icon_by_slug(slug: &str) -> Option<&'static [u8]> {\n    match slug {\n");
    for slug in &slugs {
        let file = dir.join(format!("{slug}.svg"));
        println!("cargo:rerun-if-changed={}", file.display());
        if !file.is_file() {
            panic!("mapping.tsv 引用了不存在的图标文件: {}", file.display());
        }
        byte_fn.push_str(&format!(
            "        {slug:?} => Some(include_bytes!({:?})),\n",
            file.to_string_lossy()
        ));
    }
    byte_fn.push_str("        _ => None,\n    }\n}\n\n");

    let mut key_fn = String::new();
    key_fn.push_str("pub(crate) fn lang_icon_key_lookup(key: &str) -> Option<&'static str> {\n    match key {\n");
    for (key, slug) in &entries {
        key_fn.push_str(&format!("        {key:?} => Some({slug:?}),\n"));
    }
    key_fn.push_str("        _ => None,\n    }\n}\n");

    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("lang_icon_table.rs");
    let mut content = String::from("// 由 build.rs 自动生成，请勿手改。\n\n");
    content.push_str(&byte_fn);
    content.push_str(&key_fn);
    fs::write(out, content).expect("写入 lang_icon_table.rs");
}
