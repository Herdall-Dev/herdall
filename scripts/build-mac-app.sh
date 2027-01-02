#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="${ROOT_DIR}/dist"
APP_BUNDLE="${DIST_DIR}/Herdall.app"
CONTENTS_DIR="${APP_BUNDLE}/Contents"
MACOS_DIR="${CONTENTS_DIR}/MacOS"
HELPERS_DIR="${CONTENTS_DIR}/Helpers"
RESOURCES_DIR="${CONTENTS_DIR}/Resources"
VERSION="${HERDALL_VERSION:-1.7.0}"
VERSION="${VERSION#v}"
SIGN_IDENTITY="${APPLE_DEVELOPER_ID:--}"
UNIVERSAL="${UNIVERSAL:-0}"

# Without this and `strip` below the programs name the folders, and with them the user, of this Mac.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${HOME}=/build"

echo "==> [1/5] Building Rust herdall release binary (UNIVERSAL=${UNIVERSAL})..."
if [[ "${UNIVERSAL}" == "1" ]]; then
    (cd "${ROOT_DIR}" && cargo build --release --target aarch64-apple-darwin && cargo build --release --target x86_64-apple-darwin)
    mkdir -p "${ROOT_DIR}/target/universal-release"
    RUST_BIN="${ROOT_DIR}/target/universal-release/herdall"
    lipo -create \
        "${ROOT_DIR}/target/aarch64-apple-darwin/release/herdall" \
        "${ROOT_DIR}/target/x86_64-apple-darwin/release/herdall" \
        -output "${RUST_BIN}"
else
    (cd "${ROOT_DIR}" && cargo build --release)
    RUST_BIN="${ROOT_DIR}/target/release/herdall"
fi

echo "==> [2/5] Building Swift HerdallMac release binary (UNIVERSAL=${UNIVERSAL})..."
if [[ "${UNIVERSAL}" == "1" ]]; then
    (cd "${ROOT_DIR}/mac/HerdallMac" && swift build -c release --arch arm64 --arch x86_64)
    SWIFT_BIN_DIR="$(cd "${ROOT_DIR}/mac/HerdallMac" && swift build -c release --arch arm64 --arch x86_64 --show-bin-path)"
else
    (cd "${ROOT_DIR}/mac/HerdallMac" && swift build -c release)
    SWIFT_BIN_DIR="$(cd "${ROOT_DIR}/mac/HerdallMac" && swift build -c release --show-bin-path)"
fi
SWIFT_BIN="${SWIFT_BIN_DIR}/HerdallMac"

echo "==> [3/5] Generating Herdall AppIcon.icns..."
rm -rf "${APP_BUNDLE}"
mkdir -p "${MACOS_DIR}" "${HELPERS_DIR}" "${RESOURCES_DIR}"
"${ROOT_DIR}/scripts/generate-app-icons.sh" --icns "${RESOURCES_DIR}/AppIcon.icns"

echo "==> [4/5] Assembling ${APP_BUNDLE}..."
cp "${SWIFT_BIN}" "${MACOS_DIR}/Herdall"
strip -S "${MACOS_DIR}/Herdall"
chmod 755 "${MACOS_DIR}/Herdall"

cp "${RUST_BIN}" "${HELPERS_DIR}/herdall"
chmod 755 "${HELPERS_DIR}/herdall"

cat > "${CONTENTS_DIR}/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>Herdall</string>
    <key>CFBundleExecutable</key>
    <string>Herdall</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>dev.herdall.mac</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Herdall</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>24</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSBonjourServices</key>
    <array>
        <string>_herdall._tcp</string>
    </array>
    <key>NSLocalNetworkUsageDescription</key>
    <string>Herdall streams live coding agent status to your paired iPhone or Android over local Wi-Fi.</string>
    <key>NSAppleEventsUsageDescription</key>
    <string>Optional: allows Herdall to jump directly to a specific iTerm2 or Terminal.app tab when you opt into exact tab scripting in Settings.</string>
    <key>NSHumanReadableCopyright</key>
    <string>Copyright © 2026 Herdall Contributors</string>
</dict>
</plist>
PLIST

plutil -lint "${CONTENTS_DIR}/Info.plist"

echo "==> [5/5] Code signing inside-out (${SIGN_IDENTITY})..."
if [[ "${SIGN_IDENTITY}" == "-" ]]; then
    codesign --force --sign - "${HELPERS_DIR}/herdall"
    codesign --force --entitlements "${ROOT_DIR}/packaging/macos/Herdall.entitlements" --sign - "${APP_BUNDLE}"
else
    codesign --force --options runtime --timestamp --sign "${SIGN_IDENTITY}" "${HELPERS_DIR}/herdall"
    codesign --force --options runtime --timestamp --entitlements "${ROOT_DIR}/packaging/macos/Herdall.entitlements" --sign "${SIGN_IDENTITY}" "${APP_BUNDLE}"
fi

codesign --verify --deep --strict "${APP_BUNDLE}"
if grep -rqaF "${HOME}/" "${APP_BUNDLE}"; then
    echo "error: ${APP_BUNDLE} contains the path of your home folder" >&2
    exit 1
fi
echo "==> Done: ${APP_BUNDLE}"
