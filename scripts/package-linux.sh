#!/usr/bin/env bash
# Builds dist/herdall-<version>-linux-<arch>.tar.gz + .sha256, the files install-linux.sh downloads.
# Usage: scripts/package-linux.sh [x86_64|aarch64 ...]   (default: both; needs Docker)
#
# The binary is linked statically against musl, so one file runs on any distribution, however old
# its glibc. The version comes from Cargo.toml; HERDALL_VERSION, if set, must agree with it.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="${ROOT_DIR}/dist"
VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "${ROOT_DIR}/Cargo.toml" | head -n 1)"
WANTED="${HERDALL_VERSION:-${VERSION}}"
if [[ "${WANTED#v}" != "${VERSION}" ]]; then
    echo "error: HERDALL_VERSION=${WANTED} but Cargo.toml says ${VERSION}" >&2
    exit 1
fi
[[ $# -gt 0 ]] || set -- x86_64 aarch64
mkdir -p "${DIST_DIR}"

for ARCH in "$@"; do
    case "${ARCH}" in
        x86_64) PLATFORM="linux/amd64" ;;
        aarch64) PLATFORM="linux/arm64" ;;
        *) echo "error: unsupported architecture: ${ARCH} (x86_64, aarch64)" >&2; exit 1 ;;
    esac
    TARBALL="herdall-${VERSION}-linux-${ARCH}.tar.gz"
    echo "==> Building ${TARBALL} (${PLATFORM})..."
    rm -f "${DIST_DIR}/${TARBALL}" "${DIST_DIR}/${TARBALL}.sha256"
    # Only the crate is mounted, read-only. The named volume keeps later builds incremental.
    docker run --rm --platform "${PLATFORM}" \
        -v "${ROOT_DIR}/Cargo.toml:/crate/Cargo.toml:ro" \
        -v "${ROOT_DIR}/Cargo.lock:/crate/Cargo.lock:ro" \
        -v "${ROOT_DIR}/src:/crate/src:ro" \
        -v "${DIST_DIR}:/dist" \
        -v "herdall-linux-build-${ARCH}:/build" \
        -e CARGO_TARGET_DIR=/build/target -e CARGO_HOME=/build/cargo \
        -e CARGO_PROFILE_RELEASE_STRIP=symbols \
        -e VERSION="${VERSION}" -e ARCH="${ARCH}" -e TARBALL="${TARBALL}" \
        -w /crate rust:1-alpine sh -euc '
            apk add -q musl-dev
            test "$(uname -m)" = "$ARCH"
            # Every checkout mounts at /crate and shares this volume, so an older source file could
            # pass for unchanged. Always rebuild the crate itself; dependencies stay cached.
            cargo clean --release --locked -p herdall
            cargo build --release --locked
            BIN=/build/target/release/herdall
            test "$("$BIN" --version)" = "herdall $VERSION"
            if readelf -l "$BIN" 2>/dev/null | grep -q INTERP; then
                echo "error: $BIN is not statically linked" >&2
                exit 1
            fi
            tar -czf "/dist/$TARBALL" -C "$(dirname "$BIN")" herdall
            cd /dist && sha256sum "$TARBALL" > "$TARBALL.sha256"
        '
    echo "==> SHA-256: $(cat "${DIST_DIR}/${TARBALL}.sha256")"
done
