#!/usr/bin/env bash
# Builds dist/Herdall-<version>.dmg, and dist/herdall-<version>-macos-aarch64.tar.gz, which
# install-linux.sh downloads on macOS machines in a cloud. Each with a .sha256.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="${ROOT_DIR}/dist"
VERSION="${HERDALL_VERSION:-1.7.0}"
VERSION="${VERSION#v}"
APP_BUNDLE="${DIST_DIR}/Herdall.app"
DMG_PATH="${DIST_DIR}/Herdall-${VERSION}.dmg"
SHA_PATH="${DMG_PATH}.sha256"
TARBALL="herdall-${VERSION}-macos-aarch64.tar.gz"
STAGE_DIR="$(mktemp -d)"

cleanup() {
    rm -rf "${STAGE_DIR}"
}
trap cleanup EXIT

echo "==> Building Herdall.app (version=${VERSION}, UNIVERSAL=${UNIVERSAL:-0})..."
HERDALL_VERSION="${VERSION}" "${ROOT_DIR}/scripts/build-mac-app.sh"

echo "==> Creating drag-to-Applications DMG (${DMG_PATH})..."
ditto "${APP_BUNDLE}" "${STAGE_DIR}/Herdall.app"
ln -s /Applications "${STAGE_DIR}/Applications"

rm -f "${DMG_PATH}" "${SHA_PATH}"
hdiutil create \
    -volname "Herdall ${VERSION}" \
    -srcfolder "${STAGE_DIR}" \
    -ov \
    -format UDZO \
    "${DMG_PATH}"

if [[ -n "${APPLE_DEVELOPER_ID:-}" && "${APPLE_DEVELOPER_ID}" != "-" ]]; then
    echo "==> Signing DMG with ${APPLE_DEVELOPER_ID}..."
    codesign --force --timestamp --sign "${APPLE_DEVELOPER_ID}" "${DMG_PATH}"
fi

if [[ -n "${APPLE_NOTARY_PROFILE:-}" ]]; then
    echo "==> Submitting DMG to Apple Notary Service (profile=${APPLE_NOTARY_PROFILE})..."
    NOTARY_ARGS=(submit "${DMG_PATH}" --keychain-profile "${APPLE_NOTARY_PROFILE}" --wait)
    if [[ -n "${APPLE_NOTARY_KEYCHAIN:-}" ]]; then
        NOTARY_ARGS+=(--keychain "${APPLE_NOTARY_KEYCHAIN}")
    fi
    xcrun notarytool "${NOTARY_ARGS[@]}"
    xcrun stapler staple "${DMG_PATH}"
    xcrun stapler validate "${DMG_PATH}"
fi

SHA256="$(shasum -a 256 "${DMG_PATH}" | awk '{print $1}')"
printf "%s  %s\n" "${SHA256}" "$(basename "${DMG_PATH}")" > "${SHA_PATH}"
echo "==> DMG ready: ${DMG_PATH}"
echo "==> SHA-256  : ${SHA256} (written to ${SHA_PATH})"

# The app's own signed command. Apple notarized it with the DMG.
rm -f "${DIST_DIR}/${TARBALL}" "${DIST_DIR}/${TARBALL}.sha256"
COPYFILE_DISABLE=1 tar --no-xattrs --uid 0 --gid 0 --uname root --gname root -czf "${DIST_DIR}/${TARBALL}" -C "${APP_BUNDLE}/Contents/Helpers" herdall
(cd "${DIST_DIR}" && shasum -a 256 "${TARBALL}" > "${TARBALL}.sha256")
echo "==> Command  : ${DIST_DIR}/${TARBALL}"
