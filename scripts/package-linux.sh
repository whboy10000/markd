#!/bin/bash
# Linux 发布打包：一条命令产出 .deb / .rpm / .tar.gz / Arch .pkg.tar.zst（本地与 CI 共用同一份逻辑）。
#
# 用法：
#   MARKD_VERSION=2026.12.31 ./scripts/package-linux.sh
#   （不设 MARKD_VERSION 时回落到 Cargo.toml 的 version；架构由 uname -m 自动识别，
#    也可用 MARKD_ARCH=x86_64/amd64/aarch64/arm64 显式指定）
#
# 前置条件：
#   - 已构建 target/release/markd 与 target/release/markd-agent（native，非交叉编译）
#   - 系统已安装 dpkg-deb、rpmbuild、bsdtar 与 zstd
#     （Ubuntu/Debian：sudo apt-get install -y rpm libarchive-tools zstd）
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="${MARKD_VERSION:-$(awk -F'"' '/^version/{print $2; exit}' Cargo.toml)}"
MACHINE="${MARKD_ARCH:-$(uname -m)}"

case "$MACHINE" in
  x86_64|amd64)
    PLATFORM_ARCH="amd64"
    DEB_ARCH="amd64"
    RPM_ARCH="x86_64"
    ARCH_ARCH="x86_64"
    ;;
  aarch64|arm64)
    PLATFORM_ARCH="arm64"
    DEB_ARCH="arm64"
    RPM_ARCH="aarch64"
    ARCH_ARCH="aarch64"
    ;;
  *)
    echo "不支持的 Linux 架构：$MACHINE（支持 x86_64/amd64 与 aarch64/arm64）" >&2
    exit 1
    ;;
esac

if [[ ! -x target/release/markd || ! -x target/release/markd-agent ]]; then
  echo "缺少 target/release/markd 或 target/release/markd-agent，请先执行 cargo build --release --locked -p markd -p markd-ai-agent-bin" >&2
  exit 1
fi
for tool in dpkg-deb rpmbuild bsdtar zstd tar; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "缺少依赖命令：$tool（Ubuntu/Debian：sudo apt-get install -y rpm libarchive-tools zstd）" >&2
    exit 1
  fi
done

# 只清理 Linux 打包自己的临时目录，避免顺手删掉 dist/ 下 macOS 的产物。
rm -rf dist/deb dist/tarball dist/rpmroot dist/rpmbuild dist/archroot

# ---------------- .deb ----------------
PKG="dist/deb/markd_${VERSION}_${DEB_ARCH}"
mkdir -p "$PKG/usr/bin" "$PKG/usr/share/applications" "$PKG/DEBIAN" "$PKG/usr/lib/markd/agent"
install -Dm755 target/release/markd "$PKG/usr/bin/markd"
install -Dm755 target/release/markd-agent "$PKG/usr/lib/markd/agent/markd-agent"
install -Dm644 THIRD-PARTY-NOTICES \
  "$PKG/usr/share/markd/licenses/THIRD-PARTY-NOTICES"
install -Dm644 agent/LICENSE \
  "$PKG/usr/share/markd/licenses/agent/LICENSE"
install -Dm644 agent/THIRD-PARTY-NOTICES \
  "$PKG/usr/share/markd/licenses/agent/THIRD-PARTY-NOTICES"
install -Dm644 assets/app-icon/icon.png "$PKG/usr/share/icons/hicolor/256x256/apps/markd.png"
cp packaging/linux/markd.desktop "$PKG/usr/share/applications/"
cat > "$PKG/DEBIAN/control" <<EOF
Package: markd
Version: ${VERSION}
Section: editors
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: Markd <noreply@example.com>
Description: Markd - a Rust + egui Markdown editor
EOF
dpkg-deb --build --root-owner-group "$PKG" "Markd-${VERSION}-linux-${PLATFORM_ARCH}.deb"

# ---------------- .tar.gz ----------------
# 解压即用，第三方声明与智能体许可证放在 licenses/。
mkdir -p dist/tarball/agent dist/tarball/licenses/agent
cp target/release/markd dist/tarball/markd
cp target/release/markd-agent dist/tarball/agent/markd-agent
cp THIRD-PARTY-NOTICES dist/tarball/licenses/THIRD-PARTY-NOTICES
cp agent/LICENSE dist/tarball/licenses/agent/LICENSE
cp agent/THIRD-PARTY-NOTICES dist/tarball/licenses/agent/THIRD-PARTY-NOTICES
tar -czf "Markd-${VERSION}-linux-${PLATFORM_ARCH}.tar.gz" -C dist/tarball .

# ---------------- .rpm ----------------
# 先用 staged root 装好文件，再由 rpmbuild 的 %install 从那里拷进 buildroot。
# AutoReqProv=no 关掉自动依赖探测：二进制基本自包含，Ubuntu 的 rpm 工具
# 探测系统库依赖意义不大，装出来的是"单文件应用"。
RPMROOT="$PWD/dist/rpmroot"
mkdir -p "$RPMROOT/usr/bin" \
  "$RPMROOT/usr/share/applications" \
  "$RPMROOT/usr/share/icons/hicolor/256x256/apps" \
  "$RPMROOT/usr/lib/markd/agent"
install -Dm755 target/release/markd "$RPMROOT/usr/bin/markd"
install -Dm755 target/release/markd-agent "$RPMROOT/usr/lib/markd/agent/markd-agent"
install -Dm644 THIRD-PARTY-NOTICES \
  "$RPMROOT/usr/share/markd/licenses/THIRD-PARTY-NOTICES"
install -Dm644 agent/LICENSE \
  "$RPMROOT/usr/share/markd/licenses/agent/LICENSE"
install -Dm644 agent/THIRD-PARTY-NOTICES \
  "$RPMROOT/usr/share/markd/licenses/agent/THIRD-PARTY-NOTICES"
install -Dm644 assets/app-icon/icon.png \
  "$RPMROOT/usr/share/icons/hicolor/256x256/apps/markd.png"
install -Dm644 packaging/linux/markd.desktop \
  "$RPMROOT/usr/share/applications/markd.desktop"
mkdir -p dist/rpmbuild
cat > dist/rpmbuild/markd.spec <<EOF
Name:           markd
Version:        ${VERSION}
Release:        1
Summary:        Markd - a Rust + egui Markdown editor
License:        MIT
BuildArch:      ${RPM_ARCH}
AutoReqProv:    no

%description
Markdown editor built with Rust + egui (self-contained binary).

%install
mkdir -p %{buildroot}/usr/bin %{buildroot}/usr/share/applications %{buildroot}/usr/share/icons/hicolor/256x256/apps %{buildroot}/usr/lib/markd/agent
cp -r "$RPMROOT"/usr/* %{buildroot}/usr/

%files
/usr/bin/markd
/usr/lib/markd/agent/markd-agent
/usr/share/markd/licenses/THIRD-PARTY-NOTICES
/usr/share/markd/licenses/agent/LICENSE
/usr/share/markd/licenses/agent/THIRD-PARTY-NOTICES
/usr/share/applications/markd.desktop
/usr/share/icons/hicolor/256x256/apps/markd.png
EOF
rpmbuild -bb --define "_topdir $PWD/dist/rpmbuild" --define "_rpmdir $PWD" \
  dist/rpmbuild/markd.spec
mv "${RPM_ARCH}/markd-${VERSION}-1.${RPM_ARCH}.rpm" "Markd-${VERSION}-linux-${PLATFORM_ARCH}.rpm"

# ---------------- Arch (.pkg.tar.zst) ----------------
# 不需要 Docker / makepkg：直接按 Arch 包格式生成 .PKGINFO + .MTREE + 文件树。
# 文件顺序固定为 .PKGINFO、.MTREE、usr/，属主统一 root:root。
ARCHROOT="$PWD/dist/archroot"
mkdir -p "$ARCHROOT/usr/bin" "$ARCHROOT/usr/lib/markd/agent" \
  "$ARCHROOT/usr/share/applications" \
  "$ARCHROOT/usr/share/icons/hicolor/256x256/apps" \
  "$ARCHROOT/usr/share/licenses/markd/agent"
install -Dm755 target/release/markd "$ARCHROOT/usr/bin/markd"
install -Dm755 target/release/markd-agent "$ARCHROOT/usr/lib/markd/agent/markd-agent"
install -Dm644 packaging/linux/markd.desktop "$ARCHROOT/usr/share/applications/markd.desktop"
install -Dm644 assets/app-icon/icon.png "$ARCHROOT/usr/share/icons/hicolor/256x256/apps/markd.png"
install -Dm644 THIRD-PARTY-NOTICES "$ARCHROOT/usr/share/licenses/markd/THIRD-PARTY-NOTICES"
install -Dm644 agent/LICENSE "$ARCHROOT/usr/share/licenses/markd/agent/LICENSE"
install -Dm644 agent/THIRD-PARTY-NOTICES "$ARCHROOT/usr/share/licenses/markd/agent/THIRD-PARTY-NOTICES"
ARCH_SIZE="$(du -sb "$ARCHROOT/usr" | awk '{print $1}')"
ARCH_BUILDDATE="$(date +%s)"
cat > "$ARCHROOT/.PKGINFO" <<EOF
pkgname = markd
pkgbase = markd
pkgver = ${VERSION}-1
pkgdesc = Markd - a Rust + egui Markdown editor
url = https://github.com/whboy10000/markd
builddate = ${ARCH_BUILDDATE}
packager = Markd <noreply@example.com>
size = ${ARCH_SIZE}
arch = ${ARCH_ARCH}
license = custom:PolyForm-Noncommercial-1.0.0
depend = glibc
depend = libgcc
depend = fontconfig
depend = libxkbcommon
depend = libxkbcommon-x11
depend = libx11
depend = libxcb
depend = libxcursor
depend = libxi
depend = libxrandr
depend = wayland
EOF
(
  cd "$ARCHROOT"
  LANG=C bsdtar -czf .MTREE --format=mtree \
    --options='!all,use-set,type,uid,gid,mode,time,size,md5,sha256,link' \
    .PKGINFO usr
)
ARCH_PKG="$PWD/Markd-${VERSION}-linux-${PLATFORM_ARCH}.pkg.tar.zst"
(
  cd "$ARCHROOT"
  tar --owner=0 --group=0 --numeric-owner --sort=name -cf - .PKGINFO .MTREE usr |
    zstd -q -19 -T0 -o "$ARCH_PKG"
)
bsdtar -tf "$ARCH_PKG" | grep -qx '.PKGINFO'

echo "==> Linux（${PLATFORM_ARCH}）打包完成：Markd-${VERSION}-linux-${PLATFORM_ARCH}.{deb,rpm,tar.gz,pkg.tar.zst}"
