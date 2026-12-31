#!/bin/sh
# Herdall installer for Linux, and for macOS machines in a cloud (POSIX sh)
# Downloads the signed-checksum release tarball for this machine, verifies SHA-256,
# installs to ~/.herdall/bin/herdall (0700), and prints next steps.
# Cloud environments have this file's address in their settings, so it keeps its name.
set -eu

REPO="${HERDALL_RELEASE_REPO:-Herdall-Dev/herdall-releases}"
VERSION="${HERDALL_VERSION:-latest}"
INSTALL_DIR="${HOME}/.herdall/bin"

MACHINE="$(uname -s) $(uname -m)"
case "$MACHINE" in
  "Linux x86_64"|"Linux amd64") TARGET="linux-x86_64" ;;
  "Linux aarch64"|"Linux arm64") TARGET="linux-aarch64" ;;
  "Darwin arm64") TARGET="macos-aarch64" ;;
  *)
    echo "error: Herdall has no build for this machine: $MACHINE" >&2
    echo "       It runs on Linux (x86_64, aarch64) and on macOS with Apple silicon." >&2
    exit 1
    ;;
esac

if [ "$TARGET" = "macos-aarch64" ] && [ -d /Applications/Herdall.app ]; then
  echo "error: this Mac has the Herdall app, which installs and updates the command itself" >&2
  exit 1
fi

if ! command -v curl >/dev/null 2>&1; then
  echo "error: curl is required to download Herdall" >&2
  exit 1
fi

# A download that stands still ends, so that whoever started this can try again.
LIMITS="--connect-timeout 10 --speed-limit 1000 --speed-time 20"

if [ "$VERSION" = "latest" ]; then
  # The releases/latest redirect names the tag without the GitHub API, which is rate limited per
  # IP and refused in some cloud sandboxes. The API stays as a fallback.
  TAG="$(curl -fsSLI $LIMITS -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest" \
    | sed -n 's#.*/releases/tag/##p' || true)"
  if [ -z "$TAG" ]; then
    TAG="$(curl -fsSL $LIMITS "https://api.github.com/repos/${REPO}/releases/latest" \
      | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
  fi
  if [ -z "$TAG" ]; then
    echo "error: failed to resolve latest release tag from github.com/${REPO}" >&2
    exit 1
  fi
else
  case "$VERSION" in
    v*) TAG="$VERSION" ;;
    *)  TAG="v${VERSION}" ;;
  esac
fi

VER="${TAG#v}"
ASSET="herdall-${VER}-${TARGET}.tar.gz"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"

TMP_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

echo "Downloading ${ASSET} (${TAG})..."
curl -fsSL $LIMITS "${BASE_URL}/${ASSET}" -o "${TMP_DIR}/${ASSET}"
curl -fsSL $LIMITS "${BASE_URL}/${ASSET}.sha256" -o "${TMP_DIR}/${ASSET}.sha256"

EXPECTED_SHA="$(awk '{print $1}' "${TMP_DIR}/${ASSET}.sha256" | head -n 1)"
if [ -z "$EXPECTED_SHA" ]; then
  echo "error: empty SHA-256 checksum file" >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL_SHA="$(sha256sum "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
elif command -v shasum >/dev/null 2>&1; then
  ACTUAL_SHA="$(shasum -a 256 "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
else
  echo "error: sha256sum or shasum is required to verify download integrity" >&2
  exit 1
fi

if [ "$EXPECTED_SHA" != "$ACTUAL_SHA" ]; then
  echo "error: SHA-256 mismatch for ${ASSET} (expected ${EXPECTED_SHA}, got ${ACTUAL_SHA})" >&2
  exit 1
fi
echo "SHA-256 verified: ${ACTUAL_SHA}"

tar -xzf "${TMP_DIR}/${ASSET}" -C "$TMP_DIR"
if [ ! -f "${TMP_DIR}/herdall" ]; then
  echo "error: archive did not contain herdall binary" >&2
  exit 1
fi

UPGRADE=0
[ ! -x "${INSTALL_DIR}/herdall" ] || UPGRADE=1
mkdir -p "$INSTALL_DIR"
chmod 700 "${HOME}/.herdall" "$INSTALL_DIR"
mv "${TMP_DIR}/herdall" "${INSTALL_DIR}/herdall.tmp.$$"
chmod 700 "${INSTALL_DIR}/herdall.tmp.$$"
mv "${INSTALL_DIR}/herdall.tmp.$$" "${INSTALL_DIR}/herdall"

echo ""
echo "Installed Herdall to ${INSTALL_DIR}/herdall"
"${INSTALL_DIR}/herdall" --version
echo ""
if [ "$TARGET" = "macos-aarch64" ]; then
  echo "This is for a Mac in a cloud. The next step there: ${INSTALL_DIR}/herdall cloud install"
  echo "On a Mac of your own, use the app: https://herdall.dev"
  exit 0
fi
if [ "$UPGRADE" = 1 ]; then
  echo "Upgraded an existing install. Restart the daemon to use the new version:"
  echo "       systemctl --user restart herdall"
  exit 0
fi
echo "Next steps:"
echo "  1. Ensure ${INSTALL_DIR} is on your PATH:"
echo "       export PATH=\"\$HOME/.herdall/bin:\$PATH\""
echo "  2. Run guided headless VPS setup (E2EE Relay + hooks + systemd --user + QR):"
echo "       herdall setup --profile vps --pair"
echo "  3. Optional: keep systemd --user running after SSH logout:"
echo "       loginctl enable-linger \"\$USER\""
