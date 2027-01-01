#!/usr/bin/env python3
"""Generate detailed, categorized Markdown release notes from git history.

Usage:
    python3 scripts/generate-release-notes.py --rolling --output notes.md
    python3 scripts/generate-release-notes.py --tag 2027.1.1.1 --output notes.md

The script expects a full git history with tags fetched (actions/checkout
fetch-depth: 0 + `git fetch --tags --force`).
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from collections import defaultdict


CATEGORY_ORDER = [
    ("feat", "✨ 新功能"),
    ("fix", "🐛 Bug 修复"),
    ("refactor", "♻️ 重构与性能"),
    ("docs", "📝 文档与许可"),
    ("build", "⚙️ 构建与发布"),
    ("test", "✅ 测试"),
    ("other", "🔧 其他改进"),
]

TYPE_TO_CATEGORY = {
    "feat": "feat",
    "feature": "feat",
    "fix": "fix",
    "bugfix": "fix",
    "perf": "refactor",
    "refactor": "refactor",
    "docs": "docs",
    "doc": "docs",
    "ci": "build",
    "build": "build",
    "test": "test",
}

CHINESE_KEYWORDS = [
    ("docs", ("文档", "说明", "许可", "readme", "license")),
    ("build", ("构建", "发布", "打包", "工作流", "workflow", "ci")),
    ("fix", ("修复", "修正", "解决", "bug", "fix")),
    ("feat", ("新增", "添加", "支持", "加入", "实现", "增强", "工具条", "工具栏", "菜单", "feat", "feature")),
]

CONVENTIONAL_RE = re.compile(r"^(?P<type>[A-Za-z]+)(?:\([^)]*\))?!?:\s*(?P<rest>.+)$")
VERSION_TAG_RE = re.compile(r"^v?\d+(?:\.\d+)*$")


def git(*args: str) -> str:
    return subprocess.check_output(["git", *args], text=True, stderr=subprocess.DEVNULL)


def git_ok(*args: str) -> bool:
    return subprocess.run(
        ["git", *args], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
    ).returncode == 0


def version_key(tag: str) -> tuple[int, ...]:
    raw = tag[1:] if tag.startswith("v") else tag
    return tuple(int(part) for part in raw.split("."))


def list_version_tags() -> list[str]:
    tags = []
    for tag in git("tag", "--list").splitlines():
        tag = tag.strip()
        if tag and VERSION_TAG_RE.fullmatch(tag):
            tags.append(tag)
    tags.sort(key=version_key, reverse=True)
    return tags


def reachable_tags(version_tags: list[str], ref: str) -> list[str]:
    return [tag for tag in version_tags if tag != ref and git_ok("merge-base", "--is-ancestor", tag, ref)]


def commit_count(range_spec: str) -> int:
    try:
        return int(git("rev-list", "--count", range_spec).strip())
    except subprocess.CalledProcessError:
        return 0


def resolve_repo() -> str | None:
    repo = os.environ.get("GITHUB_REPOSITORY")
    if repo:
        return repo
    try:
        url = git("remote", "get-url", "origin").strip()
    except subprocess.CalledProcessError:
        return None
    match = re.search(r"github\.com[:/]([^/]+/[^/\s]+?)(?:\.git)?$", url)
    return match.group(1) if match else None


def categorize(subject: str) -> str:
    match = CONVENTIONAL_RE.match(subject)
    if match:
        commit_type = match.group("type").lower()
        if commit_type in TYPE_TO_CATEGORY:
            return TYPE_TO_CATEGORY[commit_type]
        if commit_type in ("style", "chore", "revert"):
            return "other"
    lowered = subject.lower()
    for category, keywords in CHINESE_KEYWORDS:
        if any(keyword in lowered for keyword in keywords):
            return category
    return "other"


def clean_body(body: str) -> list[str]:
    details = []
    for line in body.splitlines():
        line = line.strip()
        if not line:
            continue
        if line.startswith(("Co-authored-by:", "Signed-off-by:", "Change-Id:")):
            continue
        line = re.sub(r"^[-*]\s+", "", line)
        if line:
            details.append(line)
    return details


def collect_commits(range_spec: str, limit: int | None = None) -> list[dict]:
    args = ["log", "--no-merges", "--format=%H%x1f%h%x1f%s%x1f%b%x1e"]
    if limit:
        args.extend(["-n", str(limit)])
    args.append(range_spec)
    raw = git(*args)
    commits = []
    for record in raw.split("\x1e"):
        record = record.strip("\n\r")
        if not record.strip():
            continue
        parts = record.split("\x1f", 3)
        if len(parts) != 4:
            continue
        full_hash, short_hash, subject, body = parts
        commits.append(
            {
                "hash": full_hash.strip(),
                "short": short_hash.strip(),
                "subject": subject.strip(),
                "details": clean_body(body),
            }
        )
    return commits


def resolve_range(args: argparse.Namespace) -> tuple[str, str | None, str, str | None, int | None]:
    """Return (range_spec, compare_from, compare_to, note, limit)."""
    version_tags = list_version_tags()

    if args.rolling:
        head = args.head or "HEAD"
        head_short = git("rev-parse", "--short=7", head).strip()
        tags = [tag for tag in version_tags if git_ok("merge-base", "--is-ancestor", tag, head)]
        latest = tags[0] if tags else None
        previous = tags[1] if len(tags) > 1 else None

        if latest and commit_count(f"{latest}..{head}") > 0:
            return f"{latest}..{head}", latest, head_short, None, None
        if latest:
            # HEAD 与最新版本标签重合（或标签之后没有新提交）时，滚动 latest 若只取
            # latest..HEAD 会得到空区间（只剩一条 compare 链接）。回退到上一版本标签，
            # 让 latest 页面始终展示当前版本包含的完整变更。
            note = f"当前 `latest` 对应版本 `{latest}`，以下为该版本包含的变更："
            if previous:
                return f"{previous}..{head}", previous, head_short, note, None
            return head, None, head_short, note, None
        return head, None, head_short, None, 20

    ref = args.tag or "HEAD"
    tags = reachable_tags(version_tags, ref)
    previous = tags[0] if tags else None
    if previous:
        return f"{previous}..{ref}", previous, ref, None, None
    return ref, None, ref, None, None


def render_notes(
    commits: list[dict],
    compare_from: str | None,
    compare_to: str,
    repo: str | None,
    note: str | None,
) -> str:
    lines = ["## 本次更新", ""]
    if note:
        lines.extend([note, ""])
    if not commits:
        lines.extend(["本次没有新的提交记录。", ""])
    else:
        lines.append(f"本次共包含 **{len(commits)}** 项变更：")
        lines.append("")

        grouped: dict[str, list[dict]] = defaultdict(list)
        for commit in commits:
            grouped[categorize(commit["subject"])].append(commit)

        for key, title in CATEGORY_ORDER:
            items = grouped.get(key)
            if not items:
                continue
            lines.append(f"### {title}")
            lines.append("")
            for commit in items:
                if repo:
                    sha = f"[`{commit['short']}`](https://github.com/{repo}/commit/{commit['hash']})"
                else:
                    sha = f"`{commit['short']}`"
                lines.append(f"- **{commit['subject']}**（{sha}）")
                for detail in commit["details"]:
                    lines.append(f"  - {detail}")
            lines.append("")

    if compare_from and repo:
        lines.append(
            f"**完整变更**：[{compare_from}...{compare_to}]"
            f"(https://github.com/{repo}/compare/{compare_from}...{compare_to})"
        )
        lines.append("")
    elif repo and compare_to:
        lines.append(
            f"**完整变更**：[{compare_to}](https://github.com/{repo}/commits/{compare_to})"
        )
        lines.append("")

    return "\n".join(lines).rstrip() + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rolling", action="store_true", help="Generate notes for the rolling `latest` release")
    parser.add_argument("--tag", help="Generate notes for a tagged release")
    parser.add_argument("--head", help="Override HEAD ref (mainly for local testing)")
    parser.add_argument("--output", default="notes.md", help="Output Markdown file, or - for stdout")
    args = parser.parse_args()

    if args.rolling and args.tag:
        parser.error("--rolling and --tag cannot be used together")

    range_spec, compare_from, compare_to, note, limit = resolve_range(args)
    commits = collect_commits(range_spec, limit)
    repo = resolve_repo()
    markdown = render_notes(commits, compare_from, compare_to, repo, note)

    if args.output == "-":
        sys.stdout.write(markdown)
    else:
        with open(args.output, "w", encoding="utf-8") as output:
            output.write(markdown)
        sys.stdout.write(markdown)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
