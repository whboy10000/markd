#!/usr/bin/env python3
"""把 Excalidraw Libraries 与 draw.io 旧版 stencil XML 转成独立 SVG，供人工审查挑选。

用法:
    python3 scripts/convert_shape_libraries.py \
        --excalidraw /tmp/excalidraw-libraries/libraries \
        --drawio /tmp/drawio-stencils \
        --out assets/smart-shape-candidates

输出:
    <out>/excalidraw/<作者>/<库名>/<序号>_<名称>.svg
    <out>/drawio/<stencil名>/<序号>_<shape名>.svg
    <out>/index.html           可视化缩略图索引，浏览器打开即可浏览
    <out>/manifest.json        每个 SVG 的来源/路径/元素数清单

注意: 这是「素材审查」工具，产物不进编译流程；挑中哪些后再决定如何嵌入。
"""

import argparse
import glob
import html
import json
import math
import os
import re
import xml.etree.ElementTree as ET
from collections import Counter


def esc(s):
    return html.escape(str(s), quote=True)


def svg_color(c, default="#1e293b"):
    """Excalidraw 的 transparent 转 none；其余原样。"""
    if not c or str(c).lower() in ("transparent", "none"):
        return "none"
    return c


def sanitize(name):
    s = re.sub(r"[^\w\u4e00-\u9fff\- ]+", "_", str(name)).strip().replace(" ", "_")
    return (s or "shape")[:60]


def write_svg(path, inner, minx, miny, maxx, maxy, pad=6):
    w = max(1.0, maxx - minx) + pad * 2
    h = max(1.0, maxy - miny) + pad * 2
    head = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0f}" height="{h:.0f}" '
        f'viewBox="{minx - pad:.1f} {miny - pad:.1f} {w:.1f} {h:.1f}">'
    )
    with open(path, "w", encoding="utf-8") as f:
        f.write(head + inner + "</svg>")


# ---------------- Excalidraw (JSON) ----------------

def points_bounds(e):
    """元素在自身坐标系下的点集范围（相对 x,y）。"""
    t = e.get("type")
    if t in ("line", "draw", "arrow", "freedraw"):
        pts = e.get("points") or []
        if pts:
            xs = [p[0] for p in pts]
            ys = [p[1] for p in pts]
            return min(xs), min(ys), max(xs), max(ys)
    return 0.0, 0.0, float(e.get("width") or 0), float(e.get("height") or 0)


def excalidraw_item_svg(elements):
    """把一组 Excalidraw elements 转成一个 SVG 的 inner + 包围盒。"""
    parts = []
    bounds = []
    for e in elements:
        if not isinstance(e, dict) or e.get("isDeleted"):
            continue
        t = e.get("type")
        x = float(e.get("x") or 0)
        y = float(e.get("y") or 0)
        w = float(e.get("width") or 0)
        h = float(e.get("height") or 0)
        stroke = svg_color(e.get("strokeColor"), "#1e293b")
        fill = svg_color(e.get("backgroundColor"), "none")
        sw = float(e.get("strokeWidth") or 1)
        opacity = float(e.get("opacity") or 100) / 100.0
        angle = float(e.get("angle") or 0)
        rot = f' transform="rotate({math.degrees(angle):.1f} {x + w / 2:.1f} {y + h / 2:.1f})"' if angle else ""
        style = f' fill="{fill}" stroke="{stroke}" stroke-width="{sw:.1f}" opacity="{opacity:.2f}" stroke-linejoin="round" stroke-linecap="round"'
        bx0, by0, bx1, by1 = points_bounds(e)
        bounds.append((x + bx0, y + by0, x + bx1, y + by1))

        if t == "rectangle":
            parts.append(f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="2"{style}{rot}/>')
        elif t == "ellipse":
            parts.append(
                f'<ellipse cx="{x + w / 2:.1f}" cy="{y + h / 2:.1f}" rx="{abs(w) / 2:.1f}" ry="{abs(h) / 2:.1f}"{style}{rot}/>'
            )
        elif t == "diamond":
            pts = f"{x + w / 2:.1f},{y:.1f} {x + w:.1f},{y + h / 2:.1f} {x + w / 2:.1f},{y + h:.1f} {x:.1f},{y + h / 2:.1f}"
            parts.append(f'<polygon points="{pts}"{style}{rot}/>')
        elif t in ("line", "draw", "arrow", "freedraw"):
            pts = e.get("points") or []
            if len(pts) < 2:
                continue
            d = "M " + " L ".join(f"{x + p[0]:.1f} {y + p[1]:.1f}" for p in pts)
            extra = ""
            if t == "arrow" and e.get("endArrowhead") not in (None, "none"):
                # 简易箭头头：末端加两条短线
                ex, ey = pts[-1]
                px, py = pts[-2]
                dx, dy = ex - px, ey - py
                L = math.hypot(dx, dy) or 1
                ux, uy = dx / L, dy / L
                a = 8
                p1 = (ex - ux * a - uy * a * 0.5, ey - uy * a + ux * a * 0.5)
                p2 = (ex - ux * a + uy * a * 0.5, ey - uy * a - ux * a * 0.5)
                extra = (
                    f'<line x1="{x + ex:.1f}" y1="{y + ey:.1f}" x2="{x + p1[0]:.1f}" y2="{y + p1[1]:.1f}" stroke="{stroke}" stroke-width="{sw:.1f}"/>'
                    f'<line x1="{x + ex:.1f}" y1="{y + ey:.1f}" x2="{x + p2[0]:.1f}" y2="{y + p2[1]:.1f}" stroke="{stroke}" stroke-width="{sw:.1f}"/>'
                )
            # draw/freedraw 的填充：闭合路径用 fill，否则不填
            fstyle = f'fill="{fill}"' if t in ("draw", "freedraw") and fill != "none" else 'fill="none"'
            parts.append(
                f'<path d="{d}" stroke="{stroke}" stroke-width="{sw:.1f}" {fstyle} opacity="{opacity:.2f}" stroke-linejoin="round" stroke-linecap="round"{rot}/>' + extra
            )
        elif t == "text":
            txt = e.get("text") or ""
            fs = float(e.get("fontSize") or 16)
            parts.append(
                f'<text x="{x:.1f}" y="{y + fs:.1f}" font-size="{fs:.1f}" fill="{stroke}" opacity="{opacity:.2f}"{rot}>{esc(txt)}</text>'
            )

    if not bounds:
        return None
    minx = min(b[0] for b in bounds)
    miny = min(b[1] for b in bounds)
    maxx = max(b[2] for b in bounds)
    maxy = max(b[3] for b in bounds)
    return "".join(parts), minx, miny, maxx, maxy


def convert_excalidraw(src, out, manifest):
    libs = glob.glob(os.path.join(src, "**", "*.excalidrawlib"), recursive=True)
    count = 0
    for lib in sorted(libs):
        try:
            data = json.load(open(lib, encoding="utf-8"))
        except Exception:
            continue
        groups = data.get("library") or []
        rel = os.path.relpath(lib, src)
        author = rel.split(os.sep)[0]
        libname = os.path.splitext(os.path.basename(lib))[0]
        outdir = os.path.join(out, "excalidraw", sanitize(author), sanitize(libname))
        os.makedirs(outdir, exist_ok=True)
        for gi, grp in enumerate(groups):
            if not isinstance(grp, list) or not grp:
                continue
            # item 名称：取组内第一个 text 元素的文本
            label = ""
            for e in grp:
                if isinstance(e, dict) and e.get("type") == "text" and e.get("text"):
                    label = str(e["text"]).strip().split("\n")[0]
                    break
            name = f"{gi:03d}_{sanitize(label if label else 'item')}"
            result = excalidraw_item_svg(grp)
            if not result:
                continue
            inner, minx, miny, maxx, maxy = result
            # 过滤掉超大/超小异常 item
            if (maxx - minx) > 20000 or (maxy - miny) > 20000:
                continue
            path = os.path.join(outdir, name + ".svg")
            write_svg(path, inner, minx, miny, maxx, maxy)
            manifest.append({
                "source": "excalidraw",
                "library": rel,
                "label": label or f"item {gi}",
                "path": os.path.relpath(path, out),
                "elements": len(grp),
            })
            count += 1
    return count


# ---------------- draw.io stencil (XML) ----------------

def xml_path_to_svg(path_el):
    """把 <path> 的 move/line/curve/close 转成 SVG path d。"""
    d = []
    for child in path_el:
        tag = child.tag
        a = child.attrib
        if tag == "move":
            d.append(f"M {a.get('x', 0)} {a.get('y', 0)}")
        elif tag == "line":
            d.append(f"L {a.get('x', 0)} {a.get('y', 0)}")
        elif tag == "curve":
            # mxGraph curve: x1,y1 控制点, x2,y2 控制点, x3,y3 终点
            d.append(
                f"C {a.get('x1', 0)} {a.get('y1', 0)} "
                f"{a.get('x2', 0)} {a.get('y2', 0)} "
                f"{a.get('x3', 0)} {a.get('y3', 0)}"
            )
        elif tag == "close":
            d.append("Z")
    return " ".join(d)


def stencil_shape_svg(shape):
    """把一个 <shape> 转成 inner SVG + 包围盒。

    draw.io stencil 是一套绘制指令流：状态指令（fillcolor/strokecolor/strokewidth）
    设置画笔，几何元素（path/rect/ellipse/roundrect）定义形状，绘制指令
    （fill/stroke/fillstroke）把当前几何按当前状态输出。复合路径的镂空依赖
    evenodd 填充规则。此前只取 <path> 且固定 fill=none，导致大量图标细节丢失。
    """
    w = float(shape.get("w") or 100)
    h = float(shape.get("h") or 100)
    parts = []

    def render_region(region, default_fill, default_stroke):
        # 画笔状态；draw.io 背景默认浅色填充、前景默认深色。
        state = {
            "fill": default_fill,
            "stroke": default_stroke,
            "sw": 1.0,
            "dash": "",
        }
        stack = []
        # 当前几何：可能是 path 的 d，或 rect/ellipse 的属性。
        geo = None  # ('path', d) | ('rect', x,y,bw,bh,rx) | ('ellipse', cx,cy,rx,ry)

        def emit(fill_on, stroke_on):
            if geo is None:
                return
            f = state["fill"] if fill_on else "none"
            s = state["stroke"] if stroke_on else "none"
            sw = state["sw"]
            dash = f' stroke-dasharray="{state["dash"]}"' if state["dash"] else ""
            common = (
                f' fill="{f}" stroke="{s}" stroke-width="{sw}"{dash}'
                f' fill-rule="evenodd"'
            )
            if geo[0] == "path":
                parts.append(f'<path d="{geo[1]}"{common}/>')
            elif geo[0] == "rect":
                _, rx, ry, rw, rh, rad = geo
                parts.append(
                    f'<rect x="{rx:.2f}" y="{ry:.2f}" width="{rw:.2f}" height="{rh:.2f}"'
                    f' rx="{rad:.2f}"{common}/>'
                )
            elif geo[0] == "ellipse":
                _, ecx, ecy, erx, ery = geo
                parts.append(
                    f'<ellipse cx="{ecx:.2f}" cy="{ecy:.2f}" rx="{erx:.2f}"'
                    f' ry="{ery:.2f}"{common}/>'
                )

        for child in region:
            tag = child.tag
            a = child.attrib
            if tag == "path":
                d = xml_path_to_svg(child)
                geo = ("path", d) if d else None
            elif tag == "rect":
                geo = (
                    "rect", float(a.get("x", 0)), float(a.get("y", 0)),
                    float(a.get("w", 0)), float(a.get("h", 0)), 0.0,
                )
            elif tag == "roundrect":
                geo = (
                    "rect", float(a.get("x", 0)), float(a.get("y", 0)),
                    float(a.get("w", 0)), float(a.get("h", 0)),
                    float(a.get("r", 4)),
                )
            elif tag == "ellipse":
                geo = (
                    "ellipse", float(a.get("x", 0)), float(a.get("y", 0)),
                    float(a.get("w", 0)) / 2.0, float(a.get("h", 0)) / 2.0,
                )
            elif tag == "fillcolor":
                state["fill"] = a.get("color", state["fill"])
            elif tag == "strokecolor":
                state["stroke"] = a.get("color", state["stroke"])
            elif tag == "strokewidth":
                try:
                    state["sw"] = float(a.get("width", state["sw"]))
                except ValueError:
                    pass
            elif tag == "dashed":
                state["dash"] = a.get("pattern", "3 3")
            elif tag == "dashpattern":
                state["dash"] = a.get("pattern", state["dash"])
            elif tag == "fill":
                emit(True, False)
            elif tag == "stroke":
                emit(False, True)
            elif tag == "fillstroke":
                emit(True, True)
            elif tag == "save":
                stack.append(dict(state))
            elif tag == "restore":
                if stack:
                    state = stack.pop()

    # 背景：淡填充 + 描边；前景：默认蓝色填充/描边（颜色指令可覆盖）。
    # draw.io 原生是黑色，审查索引页统一用主题蓝，缩略图更清晰。
    for region in shape:
        if region.tag == "background":
            render_region(region, "#dbeafe", "#2563eb")
        elif region.tag == "foreground":
            render_region(region, "#2563eb", "#2563eb")

    if not parts:
        return None
    return "".join(parts), 0.0, 0.0, w, h


def convert_drawio(src, out, manifest):
    files = glob.glob(os.path.join(src, "*.xml"))
    count = 0
    for f in sorted(files):
        try:
            tree = ET.parse(f)
        except Exception:
            continue
        stencil = os.path.splitext(os.path.basename(f))[0]
        outdir = os.path.join(out, "drawio", sanitize(stencil))
        os.makedirs(outdir, exist_ok=True)
        for i, shape in enumerate(tree.getroot().findall("shape")):
            name = shape.get("name") or f"shape_{i}"
            result = stencil_shape_svg(shape)
            if not result:
                continue
            inner, minx, miny, maxx, maxy = result
            if (maxx - minx) > 4000 or (maxy - miny) > 4000:
                continue
            path = os.path.join(outdir, f"{i:04d}_{sanitize(name)}.svg")
            write_svg(path, inner, minx, miny, maxx, maxy)
            manifest.append({
                "source": "drawio",
                "library": stencil,
                "label": name,
                "path": os.path.relpath(path, out),
                "elements": len(shape.findall(".//path")),
            })
            count += 1
    return count


# ---------------- index.html ----------------

# 分组标题的中文映射（仅用于页面显示；SVG 文件名/路径保持英文原样）。
CN_STENCIL = {
    "arrows": "箭头", "atlassian": "Atlassian 图标", "aws3": "AWS 云服务",
    "aws3d": "AWS 3D 图标", "aws4": "AWS 云服务(新版)", "azure": "Azure 云服务",
    "basic": "基础图形", "bootstrap": "Bootstrap 图标", "bpmn": "BPMN 业务流程",
    "cabinets": "机柜设备", "cisco19": "Cisco 网络设备", "citrix": "Citrix 设备",
    "eip": "企业集成模式", "floorplan": "平面布置图", "flowchart": "流程图",
    "fluid_power": "流体动力", "gcp2": "GCP 云服务", "gmdl": "Google 图形库",
    "ibm": "IBM 图标", "kubernetes": "Kubernetes", "lean_mapping": "精益价值流图",
    "networks": "网络拓扑", "sitemap": "站点地图", "vvd": "VVD 图形",
    "webicons": "Web 图标", "weblogos": "Web Logo",
}
CN_WORDS = {
    "architecture": "架构", "uml-er-library": "UML/ER 图库", "yellow-box": "黄色方块",
    "emojis": "表情符号", "decision-flow-control": "决策流程控制",
    "system-design-template": "系统设计模板", "customer-journey-map": "客户旅程图",
    "cloud": "云服务", "hexagonal-architecture": "六边形架构",
    "aws-simple-icons": "AWS 简图标", "veeam": "Veeam 图标", "dropdowns": "下拉框",
    "logic-gates": "逻辑门", "music-notation": "乐谱符号", "clocks": "时钟",
    "chess-set": "国际象棋", "comms-platform-icons": "通信平台图标",
    "mockup": "界面原型", "icons": "图标集", "flowchart": "流程图",
    "network": "网络", "database": "数据库", "uml": "UML", "er": "ER 图",
    "mindmap": "思维导图", "timeline": "时间线", "diagram": "图表", "gantt": "甘特图",
    "azure": "Azure", "aws": "AWS", "gcp": "GCP", "kubernetes": "Kubernetes",
}


# 已经嵌入到程序里的库（审查时看到此标记就不要重复嵌入）。
EMBEDDED_LIBS = {
    ("excalidraw", "dbssticky/data-viz.excalidrawlib"): "已嵌入 · 智能图形",
    ("excalidraw", "BjoernKW/UML-ER-library.excalidrawlib"): "已引入 · 去重后 8 项入 UML",
    ("excalidraw", "ferminrp/gantt.excalidrawlib"): "已引入 · 甘特图分类（1 项）",
    ("drawio", "aws3"): "已引入 · 云服务分类（293 项）",
    ("drawio", "networks"): "已引入 · 网络拓扑分类（57 项）",
}


def is_embedded(key, source):
    return (source, key) in EMBEDDED_LIBS


def cn_group_title(key, source):
    """把分组标识转成中文显示名，括号里保留英文原名便于溯源。"""
    if source == "drawio":
        cn = CN_STENCIL.get(key)
        return f"{cn}（{key}）" if cn else key
    # excalidraw: 作者/库名.excalidrawlib
    if "/" in key:
        author, lib = key.rsplit("/", 1)
        lib_clean = lib.replace(".excalidrawlib", "")
        low = lib_clean.lower()
        cn = CN_WORDS.get(low)
        if not cn:
            # 粗略分词翻译：把命中的单词拼起来，未命中保留原词
            parts = re.split(r"[-_\s]+", low)
            mapped = [CN_WORDS.get(p, p) for p in parts]
            cn = "".join(mapped) if any(CN_WORDS.get(p) for p in parts) else None
        return f"{cn}（{author}/{lib_clean}）" if cn else key
    return key


def build_index(out, manifest):
    by_src = {}
    for m in manifest:
        by_src.setdefault(m["source"], []).append(m)
    sections = []
    for src, items in by_src.items():
        groups = {}
        for m in items:
            key = m["library"]
            groups.setdefault(key, []).append(m)
        blocks = []
        for key, its in sorted(groups.items()):
            cards = "\n".join(
                f'<a class="card" href="{esc(m["path"])}" target="_blank">'
                f'<img loading="lazy" src="{esc(m["path"])}" alt="{esc(m["label"])}"/>'
                f'<span>{esc(m["label"])}</span></a>'
                for m in its
            )
            title = cn_group_title(key, src)
            badge = ""
            if is_embedded(key, src):
                badge = (
                    f' <span style="background:#16a34a;color:#fff;font-size:11px;'
                    f'padding:2px 8px;border-radius:10px;margin-left:6px">'
                    f'{esc(EMBEDDED_LIBS[(src, key)])}</span>'
                )
            blocks.append(
                f'<details><summary>{esc(title)} <em>({len(its)})</em>{badge}</summary>'
                f'<div class="grid">{cards}</div></details>'
            )
        src_cn = "Excalidraw 图形库" if src == "excalidraw" else "draw.io 图形库"
        sections.append(
            f'<h2>{esc(src_cn)} · {len(items)} 个图形</h2>' + "\n".join(blocks)
        )
    doc = f"""<!doctype html><html lang="zh"><head><meta charset="utf-8">
<title>智能图形候选素材审查</title>
<style>
body{{font-family:-apple-system,sans-serif;margin:0;padding:20px;background:#f8fafc;color:#0f172a}}
h1{{font-size:22px}} h2{{font-size:18px;margin-top:28px;border-bottom:2px solid #cbd5e1;padding-bottom:6px}}
details{{margin:10px 0;background:#fff;border:1px solid #e2e8f0;border-radius:8px;padding:8px 12px}}
summary{{cursor:pointer;font-weight:600;padding:4px}} summary em{{color:#64748b;font-weight:400}}
.grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(120px,1fr));gap:10px;margin-top:10px}}
.card{{display:flex;flex-direction:column;align-items:center;text-align:center;border:1px solid #e2e8f0;
border-radius:6px;padding:8px;background:#fff;text-decoration:none;color:#334155;font-size:11px}}
.card:hover{{border-color:#3b82f6;box-shadow:0 2px 8px #93c5fd}}
.card img{{width:96px;height:72px;object-fit:contain}}
.card span{{margin-top:6px;word-break:break-all;max-width:110px}}
</style></head><body>
<h1>智能图形候选素材（共 {len(manifest)} 个 SVG）</h1>
<p>来源：Excalidraw Libraries（MIT） + draw.io stencils v19（Apache 2.0）。点缩略图可放大查看；挑好后告诉我用哪些。</p>
{''.join(sections)}
</body></html>"""
    with open(os.path.join(out, "index.html"), "w", encoding="utf-8") as f:
        f.write(doc)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--excalidraw", default="/tmp/excalidraw-libraries/libraries")
    ap.add_argument("--drawio", default="/tmp/drawio-stencils")
    ap.add_argument("--out", default="assets/smart-shape-candidates")
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)
    manifest = []
    n1 = convert_excalidraw(args.excalidraw, args.out, manifest)
    n2 = convert_drawio(args.drawio, args.out, manifest)
    build_index(args.out, manifest)
    json.dump(manifest, open(os.path.join(args.out, "manifest.json"), "w", encoding="utf-8"),
              ensure_ascii=False, indent=1)
    print(f"Excalidraw: {n1} 个 SVG")
    print(f"draw.io:    {n2} 个 SVG")
    print(f"合计:       {len(manifest)} 个 SVG -> {args.out}")


if __name__ == "__main__":
    main()
