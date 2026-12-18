//! 轻量 SVG path 解析器：只支持 Remix Icon 用到的 M/L/H/V/C/Z 绝对命令。
//! 输出若干闭合多边形（24×24 坐标系），画布画 egui 多边形、SVG 输出 polygon。

use crate::prelude::*;

/// 解析 SVG path 为若干多边形（每个子路径一个）。
/// C（三次贝塞尔）按每段 8 份细分，视觉上足够平滑。
pub fn parse_ri_path(path: &str) -> Vec<Vec<Pos2>> {
    let mut polys: Vec<Vec<Pos2>> = Vec::new();
    let mut cur: Vec<Pos2> = Vec::new();
    let mut pos = Pos2::ZERO;
    let mut start = Pos2::ZERO;
    let toks = tokenize(path);
    let mut i = 0;
    while i < toks.len() {
        let cmd = &toks[i];
        i += 1;
        match cmd.as_str() {
            "M" => {
                if cur.len() >= 3 {
                    polys.push(std::mem::take(&mut cur));
                }
                if i + 1 < toks.len() {
                    pos = Pos2::new(num(&toks[i]), num(&toks[i + 1]));
                    start = pos;
                    cur.push(pos);
                    i += 2;
                }
            }
            "L" => {
                if i + 1 < toks.len() {
                    pos = Pos2::new(num(&toks[i]), num(&toks[i + 1]));
                    cur.push(pos);
                    i += 2;
                }
            }
            "H" => {
                if i < toks.len() {
                    pos.x = num(&toks[i]);
                    cur.push(pos);
                    i += 1;
                }
            }
            "V" => {
                if i < toks.len() {
                    pos.y = num(&toks[i]);
                    cur.push(pos);
                    i += 1;
                }
            }
            "C" => {
                if i + 5 < toks.len() {
                    let c1 = Pos2::new(num(&toks[i]), num(&toks[i + 1]));
                    let c2 = Pos2::new(num(&toks[i + 2]), num(&toks[i + 3]));
                    let to = Pos2::new(num(&toks[i + 4]), num(&toks[i + 5]));
                    const STEPS: usize = 8;
                    for k in 1..=STEPS {
                        let t = k as f32 / STEPS as f32;
                        let u = 1.0 - t;
                        let p = Pos2::new(
                            u * u * u * pos.x
                                + 3.0 * u * u * t * c1.x
                                + 3.0 * u * t * t * c2.x
                                + t * t * t * to.x,
                            u * u * u * pos.y
                                + 3.0 * u * u * t * c1.y
                                + 3.0 * u * t * t * c2.y
                                + t * t * t * to.y,
                        );
                        cur.push(p);
                    }
                    pos = to;
                    i += 6;
                }
            }
            "Z" => {
                if cur.len() >= 3 {
                    cur.push(start);
                    polys.push(std::mem::take(&mut cur));
                }
                pos = start;
            }
            _ => {}
        }
    }
    if cur.len() >= 3 {
        polys.push(cur);
    }
    polys
}

fn num(s: &str) -> f32 {
    s.parse::<f32>().unwrap_or(0.0)
}

/// 把 "M12 3L4 5C..." 切成 ["M","12","3","L","4","5","C",...]。
fn tokenize(path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    for ch in path.chars() {
        if "MLHVCZmlhvcZ".contains(ch) {
            if !buf.is_empty() {
                out.push(std::mem::take(&mut buf));
            }
            out.push(ch.to_string());
        } else if ch == ',' || ch.is_whitespace() {
            if !buf.is_empty() {
                out.push(std::mem::take(&mut buf));
            }
        } else {
            buf.push(ch);
        }
    }
    if !buf.is_empty() {
        out.push(buf);
    }
    out
}

/// 把 24×24 坐标映射到以 center 为中心、大小为 size 的方框内。
pub fn scale_ri(polys: &[Vec<Pos2>], center: Pos2, size: f32) -> Vec<Vec<Pos2>> {
    let s = size / 24.0;
    let off = egui::vec2(center.x - 12.0 * s, center.y - 12.0 * s);
    polys
        .iter()
        .map(|p| {
            p.iter()
                .map(|q| Pos2::new(q.x * s, q.y * s) + off)
                .collect()
        })
        .collect()
}
