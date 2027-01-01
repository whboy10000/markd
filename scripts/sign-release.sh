#!/usr/bin/env bash
# ============================================================================
# 发布产物签名：为每个安装包生成 Ed25519 分离签名（<file>.sig）与 SHA256SUMS.txt。
#
# 用法：
#   MARKD_RELEASE_SIGNING_KEY=<32 字节 seed 的 base64 或 hex> \
#       ./scripts/sign-release.sh Markd-*.dmg Markd-*.deb ...
#
# 说明：
# - 私钥种子只从环境变量读取，绝不落盘、不写入仓库；
# - 签名写到安装包旁边（<file>.sig），校验和汇总到同目录 SHA256SUMS.txt；
# - 校验方式：markd-license-tool verify <公钥 base64> <安装包> <安装包>.sig
# ============================================================================
set -euo pipefail

if [ -z "${MARKD_RELEASE_SIGNING_KEY:-}" ]; then
  echo "未设置 MARKD_RELEASE_SIGNING_KEY，跳过发布包签名" >&2
  exit 0
fi

FILES=()
for f in "$@"; do
  [ -f "$f" ] || continue
  case "$f" in
    *.sig) continue ;;
  esac
  FILES+=("$f")
done
if [ "${#FILES[@]}" -eq 0 ]; then
  echo "用法：$0 <安装包文件>..." >&2
  exit 2
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# 构建签名工具（一次构建，本机全部产物共用）
cargo build --release --locked -p markd-license --bin markd-license-tool >/dev/null
TOOL="${CARGO_TARGET_DIR:-$ROOT/target}/release/markd-license-tool"

SUMS="$(dirname "${FILES[0]}")/SHA256SUMS.txt"
: > "$SUMS"
for f in "${FILES[@]}"; do
  "$TOOL" sign "$MARKD_RELEASE_SIGNING_KEY" "$f" 2>/dev/null >> "$SUMS"
done
echo "==> 已生成签名与校验和：$SUMS"
