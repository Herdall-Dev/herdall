#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IOS_DIR="${ROOT_DIR}/mobile/iosApp"
DIST_DIR="${ROOT_DIR}/dist"
ARCHIVE_PATH="${DIST_DIR}/Herdall.xcarchive"
TEAM_ID="${DEVELOPMENT_TEAM:-}"

if [[ -z "${TEAM_ID}" && -f "${IOS_DIR}/Config/LocalSigning.xcconfig" ]]; then
    TEAM_ID="$(grep -E '^DEVELOPMENT_TEAM[[:space:]]*=' "${IOS_DIR}/Config/LocalSigning.xcconfig" | head -n1 | cut -d= -f2- | tr -d '[:space:]')"
fi

if [[ -z "${TEAM_ID}" ]]; then
    echo "ERROR: Set DEVELOPMENT_TEAM=<YOUR_APPLE_TEAM_ID> or define it in mobile/iosApp/Config/LocalSigning.xcconfig" >&2
    exit 1
fi

if [[ -z "${JAVA_HOME:-}" && -d "/opt/homebrew/opt/openjdk@17" ]]; then
    export JAVA_HOME="/opt/homebrew/opt/openjdk@17"
fi

mkdir -p "${DIST_DIR}"
echo "==> Building Release KMP framework (iosArm64)..."
(cd "${ROOT_DIR}/mobile" && ./gradlew :shared:linkReleaseFrameworkIosArm64)

echo "==> Archiving Herdall iOS app (Team: ${TEAM_ID})..."
HERDALL_SKIP_GRADLE_SYNC=1 xcodebuild \
    -project "${IOS_DIR}/Herdall.xcodeproj" \
    -scheme Herdall \
    -configuration Release \
    -destination "generic/platform=iOS" \
    -archivePath "${ARCHIVE_PATH}" \
    DEVELOPMENT_TEAM="${TEAM_ID}" \
    CODE_SIGN_STYLE=Automatic \
    -allowProvisioningUpdates \
    archive

echo "==> Archive ready: ${ARCHIVE_PATH}"
echo "    Open in Xcode Organizer or run: xcodebuild -exportArchive -archivePath \"${ARCHIVE_PATH}\" ..."
