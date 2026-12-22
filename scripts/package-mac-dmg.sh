#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="${ROOT_DIR}/dist"
VERSION="${HERDALL_VERSION:-0.8.2}"
VERSION="${VERSION#v}"
APP_BUNDLE="${DIST_DIR}/Herdall.app"
DMG_PATH="${DIST_DIR}/Herdall-${VERSION}.dmg"
SHA_PATH="${DMG_PATH}.sha256"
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
