#!/usr/bin/env sh
set -eu

VERSION="${NAKKASH_SHOWCASE_VERSION:-v1.0.0}"
ARCHIVE="nakkash-showcase-assets-${VERSION}.tar.gz"
EXPECTED_SHA256="fcbba71bbc72ea9e5b9c2780b380643adf330f685ff35a528a65db7fa0c30d49"
BASE_URL="${NAKKASH_RELEASE_URL:-https://github.com/lefinehq/nakkash/releases/download/${VERSION}}"

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

ARCHIVE_PATH="${TMP_DIR}/${ARCHIVE}"
echo "Downloading ${BASE_URL}/${ARCHIVE}..."
curl -fL --retry 3 -o "$ARCHIVE_PATH" "${BASE_URL}/${ARCHIVE}"

if [ "$VERSION" = "v1.0.0" ] && [ -n "$EXPECTED_SHA256" ]; then
    if command -v sha256sum >/dev/null 2>&1; then
        ACTUAL_SHA256="$(sha256sum "$ARCHIVE_PATH" | awk '{print $1}')"
    elif command -v shasum >/dev/null 2>&1; then
        ACTUAL_SHA256="$(shasum -a 256 "$ARCHIVE_PATH" | awk '{print $1}')"
    else
        echo "error: neither sha256sum nor shasum found" >&2
        exit 1
    fi
    if [ "$ACTUAL_SHA256" != "$EXPECTED_SHA256" ]; then
        echo "error: SHA-256 mismatch for ${ARCHIVE}" >&2
        echo "  expected: ${EXPECTED_SHA256}" >&2
        echo "  actual:   ${ACTUAL_SHA256}" >&2
        exit 1
    fi
fi

echo "Extracting into ${SCRIPT_DIR}/assets..."
tar -xzf "$ARCHIVE_PATH" -C "$SCRIPT_DIR"
echo "Done. Try: nakkash render examples/showcase/velo.json --out velo.mp4"
