//! 手动验证：在干净的缓存目录里走一遍「运行时 + 模型下载 → 校验 → 加载 → 识别」。
//!
//! 用法：
//! `MARKD_FORMULA_OCR_DATA_DIR=/tmp/ocr-download-test cargo run -p markd-formula-ocr --example fetch_model`

use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let mut last_print = 0_u64;
    let dir = match markd_formula_ocr::engine::download::ensure_ready(&cancel, |p| {
        let now = start.elapsed().as_millis() as u64;
        // 每 400ms 最多打印一次，避免刷屏。
        if now >= last_print + 400 || p.done == p.total {
            last_print = now;
            let pct = if p.total > 0 {
                p.done as f64 / p.total as f64 * 100.0
            } else {
                0.0
            };
            println!(
                "[{:6.1}s] {:>5.1}% {} ({}/{})",
                start.elapsed().as_secs_f64(),
                pct,
                p.label,
                p.done,
                p.total
            );
        }
    }) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("ensure_ready 失败: {e}");
            std::process::exit(1);
        }
    };
    println!("模型目录: {}", dir.display());
    let lib = markd_formula_ocr::engine::download::ort_runtime_lib();
    println!("运行时: {:?}", lib);
    let mut rec = match markd_formula_ocr::engine::infer::Recognizer::from_dir(&dir, lib.as_deref())
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("加载失败: {e}");
            std::process::exit(2);
        }
    };
    markd_formula_ocr::engine::infer::warm_up(&mut rec);
    let png = include_bytes!("../assets/samples/sample_emc2.png");
    let prep =
        markd_formula_ocr::engine::preprocess::prepare_image_bytes(png).expect("preprocess sample");
    let t0 = Instant::now();
    match rec.recognize(&prep.tensor) {
        Ok(latex) => println!(
            "识别结果: {:?}，耗时 {} ms",
            latex.trim(),
            t0.elapsed().as_millis()
        ),
        Err(e) => {
            eprintln!("识别失败: {e}");
            std::process::exit(3);
        }
    }
}
