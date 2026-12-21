#!/usr/bin/env python3
"""把 VS Code Material Icon Theme 的映射规则生成成 Rust 查表代码。

用法：python3 scripts/generate_material_icons.py
输入：assets/vscode-material-icon-theme-main/src/core/icons/{fileIcons,folderIcons}.ts
输出：crates/markd-ui-icons/src/material_map.rs
"""
from __future__ import annotations

import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "assets/vscode-material-icon-theme-main"
ICONS = ROOT / "assets/file-icons"
OUT = ROOT / "crates/markd-ui-icons/src/material_map.rs"


def strip_comments(text: str) -> str:
    out, i, n, quote = [], 0, len(text), None
    while i < n:
        c = text[i]
        if quote:
            out.append(c)
            if c == "\\" and i + 1 < n:
                out.append(text[i + 1])
                i += 2
                continue
            if c == quote:
                quote = None
            i += 1
            continue
        if c in "'\"`":
            quote = c
            out.append(c)
            i += 1
            continue
        if text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
            continue
        if text.startswith("/*", i):
            j = text.find("*/", i + 2)
            i = n if j < 0 else j + 2
            continue
        out.append(c)
        i += 1
    return "".join(out)


def extract_array(text: str, needle: str) -> str:
    i = text.index(needle) + len(needle)
    start, depth, quote, j = i, 1, None, i
    while j < len(text):
        c = text[j]
        if quote:
            if c == "\\":
                j += 2
                continue
            if c == quote:
                quote = None
        else:
            if c in "'\"`":
                quote = c
            elif c == "[":
                depth += 1
            elif c == "]":
                depth -= 1
                if depth == 0:
                    return text[start:j]
        j += 1
    raise ValueError("没有找到数组结尾")


def top_objects(body: str) -> list[str]:
    objs, i, n = [], 0, len(body)
    while i < n:
        if body[i] != "{":
            i += 1
            continue
        start, depth, quote, j = i, 1, None, i + 1
        while j < n and depth:
            c = body[j]
            if quote:
                if c == "\\":
                    j += 2
                    continue
                if c == quote:
                    quote = None
            else:
                if c in "'\"`":
                    quote = c
                elif c == "{":
                    depth += 1
                elif c == "}":
                    depth -= 1
            j += 1
        objs.append(body[start:j])
        i = j
    return objs


def parse_strings(chunk: str) -> list[str]:
    return [a or b for a, b in re.findall(r"'((?:\\.|[^'\\])*)'|\"((?:\\.|[^\"\\])*)\"", chunk)]


def cosmiconfig(key: str) -> list[str]:
    exts = ["json", "jsonc", "json5", "yaml", "yml", "toml", "js", "mjs", "cjs", "ts", "mts", "cts"]
    out = [f".{key}rc"] + [f".{key}rc.{e}" for e in exts]
    out += [f".config/{key}rc"] + [f".config/{key}rc.{e}" for e in exts]
    out += [f"{key}.config.{e}" for e in exts]
    return out


PATTERNS = {
    "Ecmascript": lambda k: [f"{k}.{e}" for e in ["js", "mjs", "cjs", "ts", "mts", "cts"]],
    "Configuration": lambda k: [f"{k}.{e}" for e in ["json", "jsonc", "json5", "yaml", "yml", "toml"]],
    "NodeEcosystem": lambda k: [
        f"{k}.{e}"
        for e in ["js", "mjs", "cjs", "ts", "mts", "cts", "json", "jsonc", "json5", "yaml", "yml", "toml"]
    ],
    "Cosmiconfig": cosmiconfig,
    "Yaml": lambda k: [f"{k}.yaml", f"{k}.yml"],
    "Dotfile": lambda k: [f".{k}", k],
}


def icon_name(entry: str) -> str | None:
    m = re.search(r"\bname\s*:\s*['\"]([^'\"]+)", entry)
    if not m:
        return None
    name = m.group(1)
    clone = re.search(r"\bclone\s*:\s*\{([^}]*)\}", entry)
    if clone:
        base = re.search(r"base\s*:\s*['\"]([^'\"]+)", clone.group(1))
        if base:
            name = base.group(1)
    return name


def main() -> None:
    have = {p.stem for p in ICONS.glob("*.svg")}

    # 文件：完整文件名 / 扩展名（含复合扩展名）。
    file_text = strip_comments((SRC / "src/core/icons/fileIcons.ts").read_text())
    body = extract_array(file_text, "icons: parseByPattern([")
    names: dict[str, str] = {}
    exts: dict[str, str] = {}
    for entry in top_objects(body):
        name = icon_name(entry)
        if not name or name not in have or "enabledFor" in entry:
            continue
        for m in re.finditer(r"\bfileNames\s*:\s*\[([^\]]*)\]", entry):
            for item in parse_strings(m.group(1)):
                names.setdefault(item.lower(), name)
        for m in re.finditer(r"\bfileExtensions\s*:\s*\[([^\]]*)\]", entry):
            for item in parse_strings(m.group(1)):
                exts.setdefault(item.lower(), name)
        m = re.search(r"\bpatterns\s*:\s*\{([^}]*)\}", entry)
        if m:
            for key, kind in re.findall(r"['\"]([^'\"]+)['\"]\s*:\s*FileNamePattern\.(\w+)", m.group(1)):
                for item in PATTERNS[kind](key):
                    names.setdefault(item.lower(), name)

    simple_exts = {k: v for k, v in exts.items() if "." not in k}
    compound_exts = {k: v for k, v in exts.items() if "." in k}

    # 文件夹：去掉开头的点再匹配（.git -> git），官方别名表里都是不带点的目录名。
    folder_text = strip_comments((SRC / "src/core/icons/folderIcons.ts").read_text())
    folder_body = extract_array(folder_text, "icons: [")
    folders: dict[str, str] = {}
    for entry in top_objects(folder_body):
        if "folderNames" not in entry:
            continue
        name = icon_name(entry)
        if not name or name not in have:
            continue
        m = re.search(r"\bfolderNames\s*:\s*\[([^\]]*)\]", entry)
        if not m:
            continue
        for item in parse_strings(m.group(1)):
            if "/" not in item:
                folders.setdefault(item.lower(), name)

    def rust_str(s: str) -> str:
        return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'

    def table(fn: str, mapping: dict[str, str], doc: str) -> str:
        lines = [f"/// {doc}", f"pub(crate) fn {fn}(key: &str) -> Option<&'static str> {{", "    match key {"]
        for key in sorted(mapping):
            lines.append(f"        {rust_str(key)} => Some({rust_str(mapping[key])}),")
        lines += ["        _ => None,", "    }", "}", ""]
        return "\n".join(lines)

    out = [
        "// @generated by scripts/generate_material_icons.py — 请勿手工编辑",
        "// 数据来源：assets/vscode-material-icon-theme-main（MIT License）。",
        "// 调用方会先把文件名/扩展名转成小写，这里只做精确查表。",
        "",
        table("file_name_icon", names, "完整文件名（小写）→ 图标 key。"),
        table("file_ext_icon", simple_exts, "单段扩展名（小写）→ 图标 key。"),
        table("compound_ext_icon", compound_exts, "复合扩展名后缀（如 `d.ts`）→ 图标 key。"),
        table("folder_name_icon", folders, "文件夹名（小写、不含开头点）→ 图标 key。"),
    ]
    OUT.write_text("\n".join(out))
    print(
        f"wrote {OUT.relative_to(ROOT)}: {len(names)} names, "
        f"{len(simple_exts)} ext, {len(compound_exts)} compound, {len(folders)} folders"
    )


if __name__ == "__main__":
    main()
