#!/bin/bash
# 一条命令产出带图标的 macOS 应用与三种 DMG：./scripts/package-macos.sh
# 每个 DMG 都同时包含对应架构的 Markd 与内置 markd-agent：
# - Markd-<version>-macos-intel.dmg          英特尔（x86_64）版本
# - Markd-<version>-macos-apple-silicon.dmg  M 芯片（arm64）版本
# - Markd-<version>-macos-universal.dmg      通用版本（x86_64 + arm64，lipo 合成）
# macOS 的 Dock 图标只能来自 .app 包（Info.plist + Resources/AppIcon.icns），
# 直接运行 target/release/markd 是裸可执行文件，系统只会给通用图标。
# dist/Markd.app 保留的是通用二进制版本，本机 open 直接可用。
set -euo pipefail
cd "$(dirname "$0")/.."

# CI 在 tag 构建时会注入 MARKD_VERSION（与 Release tag 一致），优先使用；
# 本地/滚动构建回落到 Cargo.toml 的 version。
VERSION="${MARKD_VERSION:-$(awk -F'\"' '/^version/{print $2; exit}' Cargo.toml)}"

# PATH 里 /opt/local/bin 的 MacPorts rustc 排在 rustup shim 之前，会让 cargo
# 实际用 MacPorts 工具链编译（它没有交叉 target 的 std，报 can't find crate
# for `core`）。把 rustup 的 shim 提到最前，保证 rustup target add 与实际
# 编译用的是同一套工具链。
export PATH="$HOME/.cargo/bin:$PATH"

# 智能体编译需要 protoc（markd-ai-tools-api 的 proto 构建脚本）。
if [[ -z "${PROTOC:-}" && -x "$HOME/.markd-tools/protoc-29.3/bin/protoc" ]]; then
  export PROTOC="$HOME/.markd-tools/protoc-29.3/bin/protoc"
fi

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release -p markd --target aarch64-apple-darwin
cargo build --release -p markd --target x86_64-apple-darwin
if [[ "${MARKD_SKIP_AGENT:-0}" != "1" ]]; then
  # 同仓内置智能体：直接从当前 workspace 构建，不再需要外部 grok-build-main。
  cargo build --release -p markd-ai-agent-bin --bin markd-agent --target aarch64-apple-darwin
  cargo build --release -p markd-ai-agent-bin --bin markd-agent --target x86_64-apple-darwin
fi

# 随包分发 Pandoc：用户下载后直接能用全部导出格式，无需自己安装。
# 两个架构各取一份；universal 版在下面用 lipo 合成，跟主程序一致。
./scripts/fetch-pandoc.sh macos
mkdir -p vendor/macos-universal
lipo -create vendor/macos-x86_64/pandoc vendor/macos-aarch64/pandoc \
  -output vendor/macos-universal/pandoc

mkdir -p target/release
lipo -create \
  target/aarch64-apple-darwin/release/markd \
  target/x86_64-apple-darwin/release/markd \
  -output target/release/markd-universal
lipo -info target/release/markd-universal

# CI 的 macOS runner 可用磁盘有限：两个 target 的 release/deps 与 build 中间产物
# 动辄数 GB，而三份 .app + UDZO 压缩还需要数 GB 临时空间。二进制与 universal
# 产物都已生成，此时回收中间产物，避免 hdiutil 报 "No space left on device"。
# 本地构建不清理，保留增量编译缓存。
if [[ -n "${CI:-}" ]]; then
  rm -rf \
    target/aarch64-apple-darwin/release/deps \
    target/aarch64-apple-darwin/release/build \
    target/aarch64-apple-darwin/release/incremental \
    target/x86_64-apple-darwin/release/deps \
    target/x86_64-apple-darwin/release/build \
    target/x86_64-apple-darwin/release/incremental \
    target/release/deps \
    target/release/build \
    target/release/incremental
  echo "[disk] 清理编译中间产物后："
  df -h .
fi

# 定位 MarkdAI 内置智能体二进制：优先显式环境变量（按架构），其次 vendor/agent/<arch>/markd-agent。
# 可用 MARKD_AGENT_BIN 提供单份通用二进制，或 MARKD_SKIP_AGENT=1 跳过（仅本地调试）。
resolve_agent() {
  local arch="$1"
  local upper
  upper="$(echo "$arch" | tr '[:lower:]-' '[:upper:]_')"
  local var="MARKD_AGENT_BIN_${upper}"
  local candidate="${!var:-}"
  if [[ -z "$candidate" ]]; then candidate="${MARKD_AGENT_BIN:-}"; fi
  if [[ -z "$candidate" ]]; then
    local triple=""
    case "$arch" in
      intel) triple="x86_64-apple-darwin" ;;
      arm64) triple="aarch64-apple-darwin" ;;
    esac
    if [[ -n "$triple" && -f "target/$triple/release/markd-agent" ]]; then
      candidate="target/$triple/release/markd-agent"
    fi
  fi
  if [[ -z "$candidate" && -f "vendor/agent/$arch/markd-agent" ]]; then
    candidate="vendor/agent/$arch/markd-agent"
  fi
  if [[ -z "$candidate" && -f "vendor/agent/universal/markd-agent" ]]; then
    candidate="vendor/agent/universal/markd-agent"
  fi
  if [[ -z "$candidate" || ! -f "$candidate" ]]; then
    if [[ "${MARKD_SKIP_AGENT:-0}" == "1" ]]; then
      echo ""
      return 0
    fi
    echo "缺少 markd-agent（$arch）。请先 cargo build --release -p markd-ai-agent-bin --target <triple>，或设置 MARKD_AGENT_BIN_${upper} / MARKD_AGENT_BIN；本地调试可设 MARKD_SKIP_AGENT=1。" >&2
    exit 1
  fi
  echo "$candidate"
}

# 校验 Mach-O 是否包含指定架构，保证三种安装包各自是对应架构。
require_arch() {
  local file="$1" arch="$2"
  if ! lipo -archs "$file" 2>/dev/null | tr ' ' '\n' | grep -qx "$arch"; then
    echo "[error] $file 不包含架构 $arch（实际：$(lipo -archs "$file" 2>/dev/null || echo 无法读取)）" >&2
    exit 1
  fi
}

# 把单个架构的二进制打包成 .app + DMG。
pack() {
  local bin="$1" name="$2" pandoc="$3" agent="$4"
  local APP="dist/Markd-$name.app"
  local req_archs=()
  case "$name" in
    intel) req_archs=(x86_64) ;;
    apple-silicon) req_archs=(arm64) ;;
    universal) req_archs=(x86_64 arm64) ;;
  esac
  rm -rf "$APP" dist/dmg
  mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/vendor" "$APP/Contents/Resources/vendor/licenses" "$APP/Contents/Resources/agent"
  cp "$bin" "$APP/Contents/MacOS/markd"
  for arch in "${req_archs[@]}"; do require_arch "$APP/Contents/MacOS/markd" "$arch"; done
  # MarkdAI 内置智能体：运行时从 Contents/Resources/agent/markd-agent 解析（见 resolve_agent_command）。
  if [[ -n "$agent" ]]; then
    cp "$agent" "$APP/Contents/Resources/agent/markd-agent"
    chmod +x "$APP/Contents/Resources/agent/markd-agent"
    for arch in "${req_archs[@]}"; do require_arch "$APP/Contents/Resources/agent/markd-agent" "$arch"; done
  fi
  # 运行时从 Contents/MacOS/markd 找 ../Resources/vendor/pandoc（见 bundled_executable）。
  cp "$pandoc" "$APP/Contents/Resources/vendor/pandoc"
  cp packaging/third-party/PANDOC-LICENSE.md "$APP/Contents/Resources/vendor/licenses/PANDOC-LICENSE.md"
  sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
  cp assets/app-icon/morphe_aurora.icns "$APP/Contents/Resources/AppIcon.icns"
  chmod +x "$APP/Contents/MacOS/markd" "$APP/Contents/Resources/vendor/pandoc"
  codesign --force --deep --sign - "$APP" 2>/dev/null || true
  mkdir -p dist/dmg
  # -Rl 以硬链接复用 .app 内的文件（尤其几百 MB 的 pandoc），避免每做一张 DMG
  # 就再占一份完整副本；hdiutil 看到的仍是普通文件，DMG 内容不变。
  cp -Rl "$APP" dist/dmg/
  ln -sfn /Applications dist/dmg/Applications
  rm -f "Markd-$VERSION-macos-$name.dmg"
  hdiutil create -volname "Markd" -srcfolder dist/dmg -ov -format UDZO \
    "Markd-$VERSION-macos-$name.dmg" >/dev/null
  echo "安装包：Markd-$VERSION-macos-$name.dmg"
  [[ -n "${CI:-}" ]] && df -h .
}

AGENT_INTEL="$(resolve_agent intel)"
AGENT_ARM64="$(resolve_agent arm64)"
AGENT_UNIVERSAL=""
if [[ -n "$AGENT_INTEL" && -n "$AGENT_ARM64" ]]; then
  if [[ "$AGENT_INTEL" == "$AGENT_ARM64" ]]; then
    # 调用方通过 MARKD_AGENT_BIN 提供了同一份通用二进制。
    AGENT_UNIVERSAL="$AGENT_ARM64"
  else
    # 通用包必须真正同时包含 x86_64 与 arm64 的 markd-agent，不允许回退到单架构。
    mkdir -p vendor/agent/universal
    rm -f vendor/agent/universal/markd-agent
    lipo -create "$AGENT_INTEL" "$AGENT_ARM64" -output vendor/agent/universal/markd-agent
    AGENT_UNIVERSAL="vendor/agent/universal/markd-agent"
  fi
  lipo -info "$AGENT_UNIVERSAL"
fi
pack target/x86_64-apple-darwin/release/markd intel vendor/macos-x86_64/pandoc "$AGENT_INTEL"
pack target/aarch64-apple-darwin/release/markd apple-silicon vendor/macos-aarch64/pandoc "$AGENT_ARM64"
pack target/release/markd-universal universal vendor/macos-universal/pandoc "$AGENT_UNIVERSAL"

# 留一份通用 .app 作为本机直接运行的入口（对齐旧版 dist/Markd.app 习惯）
rm -rf dist/Markd.app
cp -R dist/Markd-universal.app dist/Markd.app
rm -rf dist/Markd-intel.app dist/Markd-apple-silicon.app dist/Markd-universal.app

echo "完成：dist/Markd.app（通用二进制）"
echo "可直接运行：open \"dist/Markd.app\""
