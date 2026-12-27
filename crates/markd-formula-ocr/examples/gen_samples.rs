use image::RgbaImage;

fn main() {
    let out_dir = std::path::Path::new("crates/markd-formula-ocr/assets/samples");
    std::fs::create_dir_all(out_dir).unwrap();
    let samples = [
        ("sample_emc2.png", "E = mc^2"),
        (
            "sample_quadratic.png",
            "x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}",
        ),
        ("sample_euler.png", "e^{i\\pi} + 1 = 0"),
    ];
    for (name, tex) in samples {
        let math = markd_core_math::render_math_png(tex).expect("render sample");
        let img = image::load_from_memory(&math.png).unwrap().to_rgba8();
        let pad = 56;
        let mut white = RgbaImage::from_pixel(
            img.width() + pad * 2,
            img.height() + pad * 2,
            image::Rgba([255, 255, 255, 255]),
        );
        for (x, y, p) in img.enumerate_pixels() {
            if p[3] > 0 {
                let a = p[3] as u32;
                let blend = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
                white.put_pixel(
                    x + pad,
                    y + pad,
                    image::Rgba([blend(p[0]), blend(p[1]), blend(p[2]), 255]),
                );
            }
        }
        white.save(out_dir.join(name)).unwrap();
        println!("{name}: {}x{}", white.width(), white.height());
    }
}
