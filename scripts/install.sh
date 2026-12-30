#!/usr/bin/env sh
set -eu

# Zero-toolchain installer for `rndr-script` (standalone CLI + Grapheme native capability).
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/EntasisLabs/rndr-script/main/scripts/install.sh | sh
#
# Optional environment variables:
#   RNDR_SCRIPT_VERSION       Release tag to install (default: latest release)
#   RNDR_SCRIPT_BIN_DIR       CLI install directory (default: $HOME/.local/bin)
#   GRAPHEME_CAPABILITY_DIR   Grapheme capabilities directory (default: $HOME/.grapheme/capabilities)

REPO="EntasisLabs/rndr-script"
BIN_DIR="${RNDR_SCRIPT_BIN_DIR:-$HOME/.local/bin}"
CAP_BASE="${GRAPHEME_CAPABILITY_DIR:-$HOME/.grapheme/capabilities}"
CAP_DIR="${CAP_BASE}/rndr-script"

need_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "error: required command '$1' not found" >&2
    exit 1
  fi
}

need_cmd curl
need_cmd tar

OS="$(uname -s)"
ARCH="$(uname -m)"

case "${OS}:${ARCH}" in
  Darwin:arm64|Darwin:aarch64)
    TARGET="aarch64-apple-darwin"
    ;;
  Darwin:x86_64)
    TARGET="x86_64-apple-darwin"
    ;;
  Linux:x86_64|Linux:amd64)
    TARGET="x86_64-unknown-linux-gnu"
    ;;
  *)
    echo "error: unsupported platform '${OS} ${ARCH}'." >&2
    echo "Supported prebuilt targets: macOS (arm64, x86_64), Linux (x86_64), Windows (x86_64 via install.ps1)." >&2
    exit 1
    ;;
esac

if [ -n "${RNDR_SCRIPT_VERSION:-}" ]; then
  TAG="${RNDR_SCRIPT_VERSION}"
else
  TAG="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
    | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
    | head -n 1)"
  if [ -z "${TAG}" ]; then
    echo "error: could not resolve latest release tag for ${REPO}" >&2
    exit 1
  fi
fi

ARCHIVE="rndr-script-${TAG}-${TARGET}.tar.gz"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
ARCHIVE_URL="${BASE_URL}/${ARCHIVE}"
SUMS_URL="${BASE_URL}/SHA256SUMS"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading rndr-script ${TAG} (${TARGET})..."
curl -fsSL "${ARCHIVE_URL}" -o "${TMP_DIR}/${ARCHIVE}"
curl -fsSL "${SUMS_URL}" -o "${TMP_DIR}/SHA256SUMS"

EXPECTED_SHA="$(awk -v file="${ARCHIVE}" '$2 == file || $2 == "*"file { print $1; exit }' "${TMP_DIR}/SHA256SUMS")"
if [ -z "${EXPECTED_SHA}" ]; then
  echo "error: ${ARCHIVE} not listed in SHA256SUMS" >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL_SHA="$(sha256sum "${TMP_DIR}/${ARCHIVE}" | awk '{print $1}')"
elif command -v shasum >/dev/null 2>&1; then
  ACTUAL_SHA="$(shasum -a 256 "${TMP_DIR}/${ARCHIVE}" | awk '{print $1}')"
else
  echo "warning: sha256sum/shasum not found; skipping checksum verification" >&2
  ACTUAL_SHA="${EXPECTED_SHA}"
fi

if [ "${ACTUAL_SHA}" != "${EXPECTED_SHA}" ]; then
  echo "error: SHA-256 mismatch for ${ARCHIVE}" >&2
  echo "  expected: ${EXPECTED_SHA}" >&2
  echo "  actual:   ${ACTUAL_SHA}" >&2
  exit 1
fi

echo "Verified SHA-256: ${ACTUAL_SHA}"
tar -C "${TMP_DIR}" -xzf "${TMP_DIR}/${ARCHIVE}"
EXTRACTED="${TMP_DIR}/rndr-script-${TAG}-${TARGET}"

mkdir -p "${BIN_DIR}"
cp "${EXTRACTED}/bin/rndr-script" "${BIN_DIR}/rndr-script"
chmod 0755 "${BIN_DIR}/rndr-script"

mkdir -p "${CAP_BASE}"
rm -rf "${CAP_DIR}"
cp -R "${EXTRACTED}" "${CAP_DIR}"
chmod 0755 "${CAP_DIR}/bin/rndr-script"

echo ""
echo "Installed rndr-script ${TAG}:"
echo "  CLI binary:          ${BIN_DIR}/rndr-script"
echo "  Grapheme capability: ${CAP_DIR}"
echo ""

case ":${PATH}:" in
  *":${BIN_DIR}:"*) ;;
  *)
    echo "Add ${BIN_DIR} to your PATH to run 'rndr-script' directly:"
    echo "  export PATH=\"${BIN_DIR}:\$PATH\""
    echo ""
    ;;
esac

echo "Quick start:"
echo "  rndr-script run main.gr"
echo "  grapheme rndr-script run main.gr   # add '[capabilities.rndr-script] allow = [\"exec.native\"]' in grapheme.toml"
