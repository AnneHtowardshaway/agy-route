#!/usr/bin/env bash
set -euo pipefail

# agy-route macOS 原生打包脚本（生成 AppIcon.icns、agy-route.app、拖拽安装 .dmg、portable.zip 与 SHA256SUMS）

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

# 若系统默认指向未同意许可的 Xcode.app，自动切换至已安装的 CommandLineTools SDK
if ! xcrun --find clang >/dev/null 2>&1; then
  if [[ -d "/Library/Developer/CommandLineTools" ]]; then
    export DEVELOPER_DIR="/Library/Developer/CommandLineTools"
  fi
fi

TARGET=""
TAG=""
SKIP_BUILD=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --target)
      TARGET="$2"
      shift 2
      ;;
    --tag)
      TAG="$2"
      shift 2
      ;;
    --skip-build)
      SKIP_BUILD=1
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

PKG_VERSION="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
if [[ -z "$PKG_VERSION" ]]; then
  PKG_VERSION="1.1.0"
fi
if [[ -z "$TAG" ]]; then
  TAG="v${PKG_VERSION}"
fi

HOST_ARCH="$(uname -m)"
if [[ -n "$TARGET" ]]; then
  case "$TARGET" in
    aarch64-apple-darwin*) ARCH_LABEL="arm64" ;;
    x86_64-apple-darwin*)  ARCH_LABEL="x86_64" ;;
    *)                     ARCH_LABEL="$TARGET" ;;
  esac
  BIN_DIR="target/${TARGET}/release"
else
  if [[ "$HOST_ARCH" == "arm64" || "$HOST_ARCH" == "aarch64" ]]; then
    ARCH_LABEL="arm64"
  else
    ARCH_LABEL="x86_64"
  fi
  BIN_DIR="target/release"
fi

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  echo "==> Building agy-route release binaries (${ARCH_LABEL})..."
  if [[ -n "$TARGET" ]]; then
    cargo build --release --locked --target "$TARGET"
  else
    cargo build --release --locked
  fi
fi

GUI_BIN="${BIN_DIR}/agy-route"
CLI_BIN="${BIN_DIR}/agy-route-cli"
if [[ ! -f "$GUI_BIN" || ! -f "$CLI_BIN" ]]; then
  echo "Error: expected release binaries not found in ${BIN_DIR}" >&2
  exit 1
fi

DIST_DIR="${ROOT_DIR}/dist"
WORK_TMP="$(mktemp -d "/tmp/agy-route-pkg.XXXXXX")"
trap 'rm -rf "$WORK_TMP"' EXIT

mkdir -p "$DIST_DIR"

# 1. 准备多分辨率 Retina AppIcon.icns（优先复用仓库 assets/icons/app.icns，缺失时动态合成）
PREBUILT_ICNS="${ROOT_DIR}/assets/icons/app.icns"
SRC_PNG="${ROOT_DIR}/assets/icons/brand-logo-128.png"
ICNS_OUT="${WORK_TMP}/AppIcon.icns"

if [[ -f "$PREBUILT_ICNS" ]]; then
  cp "$PREBUILT_ICNS" "$ICNS_OUT"
elif [[ -f "$SRC_PNG" ]] && command -v sips >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
  echo "==> Generating Retina AppIcon.icns..."
  python3 - "$SRC_PNG" "$ICNS_OUT" <<'PY'
import subprocess, struct, sys, tempfile, os
src, out = sys.argv[1], sys.argv[2]
entries = [(b"icp4", 16), (b"icp5", 32), (b"icp6", 64), (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024)]
chunks = bytearray()
with tempfile.TemporaryDirectory(dir="/tmp") as td:
    for tag, sz in entries:
        p = os.path.join(td, f"{sz}.png")
        subprocess.run(["/usr/bin/sips", "-s", "format", "png", "-z", str(sz), str(sz), src, "--out", p], check=True, stdout=subprocess.DEVNULL)
        data = open(p, "rb").read()
        chunks += tag + struct.pack(">I", 8 + len(data)) + data
with open(out, "wb") as f:
    f.write(b"icns" + struct.pack(">I", 8 + len(chunks)) + chunks)
PY
fi

# 2. 组装标准 macOS 应用包 agy-route.app（同时内嵌 agy-route 与 agy-route-cli）
APP_NAME="agy-route.app"
APP_BUNDLE="${DIST_DIR}/${APP_NAME}"
rm -rf "$APP_BUNDLE"
mkdir -p "${APP_BUNDLE}/Contents/MacOS" "${APP_BUNDLE}/Contents/Resources"

cp "$GUI_BIN" "${APP_BUNDLE}/Contents/MacOS/agy-route"
cp "$CLI_BIN" "${APP_BUNDLE}/Contents/MacOS/agy-route-cli"
chmod 755 "${APP_BUNDLE}/Contents/MacOS/agy-route" "${APP_BUNDLE}/Contents/MacOS/agy-route-cli"

if [[ -f "$ICNS_OUT" ]]; then
  cp "$ICNS_OUT" "${APP_BUNDLE}/Contents/Resources/AppIcon.icns"
fi
cp LICENSE "${APP_BUNDLE}/Contents/Resources/LICENSE.txt"
cp THIRD_PARTY_NOTICES.md "${APP_BUNDLE}/Contents/Resources/THIRD_PARTY_NOTICES.md"
cp assets/native_ui/LICENSE "${APP_BUNDLE}/Contents/Resources/LICENSE-agy-powertools.txt"

cat > "${APP_BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>zh_CN</string>
	<key>CFBundleDisplayName</key>
	<string>agy-route</string>
	<key>CFBundleExecutable</key>
	<string>agy-route</string>
	<key>CFBundleIconFile</key>
	<string>AppIcon</string>
	<key>CFBundleIdentifier</key>
	<string>com.agy-route.desktop</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>agy-route</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>${PKG_VERSION}</string>
	<key>CFBundleVersion</key>
	<string>${PKG_VERSION}</string>
	<key>LSMinimumSystemVersion</key>
	<string>12.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSHumanReadableCopyright</key>
	<string>Copyright (c) 2026 agy-route contributors. MIT License.</string>
</dict>
</plist>
EOF

# 3. 执行 ad-hoc 代码签名（Apple Silicon 运行原生应用包必需）
if command -v codesign >/dev/null 2>&1; then
  echo "==> Ad-hoc signing ${APP_NAME}..."
  codesign --force --sign - "${APP_BUNDLE}/Contents/MacOS/agy-route-cli"
  codesign --force --sign - "${APP_BUNDLE}/Contents/MacOS/agy-route"
  codesign --force --deep --sign - "$APP_BUNDLE"
fi

# 4. 打包便携版 ZIP（保留 .app 符号链接与扩展属性，同时附带顶层 CLI 与说明文档）
BASE_STEM="agy-route-${TAG}-macos-${ARCH_LABEL}"
PORTABLE_STAGE="${WORK_TMP}/${BASE_STEM}"
mkdir -p "$PORTABLE_STAGE"
ditto "$APP_BUNDLE" "${PORTABLE_STAGE}/${APP_NAME}"
cp "$CLI_BIN" "${PORTABLE_STAGE}/agy-route-cli"
chmod 755 "${PORTABLE_STAGE}/agy-route-cli"
if command -v codesign >/dev/null 2>&1; then
  codesign --force --sign - "${PORTABLE_STAGE}/agy-route-cli"
fi
cp README.md README_EN.md LICENSE THIRD_PARTY_NOTICES.md "$PORTABLE_STAGE/"
cp assets/native_ui/LICENSE "${PORTABLE_STAGE}/LICENSE-agy-powertools.txt"

ZIP_OUT="${DIST_DIR}/${BASE_STEM}-portable.zip"
rm -f "$ZIP_OUT"
echo "==> Creating portable archive: ${ZIP_OUT}"
ditto -c -k --sequesterRsrc --keepParent "$PORTABLE_STAGE" "$ZIP_OUT"

# 5. 生成标准拖拽安装 DMG（含 Applications 快捷软链）
DMG_STAGE="${WORK_TMP}/dmg-root"
mkdir -p "$DMG_STAGE"
ditto "$APP_BUNDLE" "${DMG_STAGE}/${APP_NAME}"
ln -s /Applications "${DMG_STAGE}/Applications"

DMG_OUT="${DIST_DIR}/${BASE_STEM}.dmg"
rm -f "$DMG_OUT"
echo "==> Creating macOS disk image: ${DMG_OUT}"
hdiutil create -volname "agy-route" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT" >/dev/null

# 6. 生成 SHA256SUMS 校验清单
SUMS_OUT="${DIST_DIR}/SHA256SUMS-macos-${ARCH_LABEL}.txt"
(
  cd "$DIST_DIR"
  shasum -a 256 "$(basename "$DMG_OUT")" "$(basename "$ZIP_OUT")" > "$(basename "$SUMS_OUT")"
)

echo "==> Packaging complete:"
echo "    App Bundle : ${APP_BUNDLE}"
echo "    DMG Image  : ${DMG_OUT}"
echo "    Portable   : ${ZIP_OUT}"
echo "    Checksums  : ${SUMS_OUT}"
