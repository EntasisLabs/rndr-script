#!/usr/bin/env bash
set -euo pipefail

# Package a prebuilt `rndr-script` binary into a self-contained Grapheme native capability
# archive (`grapheme.capability/v1`) suitable for:
#   - Standalone CLI install (bin/rndr-script)
#   - Direct Grapheme capability install (`grapheme install <archive-or-dir>`)
#   - GitHub Releases (`SHA256SUMS` verified)
#
# Usage:
#   scripts/package-capability.sh <binary-path> <target-triple> <version> <out-dir> [catalog-bin]
#
# Example:
#   scripts/package-capability.sh target/release/rndr-script x86_64-unknown-linux-gnu v0.4.0 dist/release

if [[ $# -lt 4 ]]; then
  echo "usage: $0 <binary-path> <target-triple> <version> <out-dir> [catalog-bin]" >&2
  exit 1
fi

BIN_PATH="$1"
TARGET="$2"
RAW_VERSION="$3"
OUT_DIR="$4"
CATALOG_BIN="${5:-$BIN_PATH}"

VERSION="${RAW_VERSION#v}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CAP_SRC="${ROOT_DIR}/capabilities/rndr"

if [[ ! -f "$BIN_PATH" ]]; then
  echo "error: binary not found at '$BIN_PATH'" >&2
  exit 1
fi

IS_WINDOWS=0
BIN_NAME="rndr-script"
if [[ "$TARGET" == *windows* || "$BIN_PATH" == *.exe ]]; then
  IS_WINDOWS=1
  BIN_NAME="rndr-script.exe"
fi

ARCHIVE_STEM="rndr-script-v${VERSION}-${TARGET}"
STAGE_ROOT="$(mktemp -d)"
trap 'rm -rf "$STAGE_ROOT"' EXIT
PKG_DIR="${STAGE_ROOT}/${ARCHIVE_STEM}"

mkdir -p "${PKG_DIR}/bin" "${PKG_DIR}/templates" "${OUT_DIR}"

cp "$BIN_PATH" "${PKG_DIR}/bin/${BIN_NAME}"
if [[ "$IS_WINDOWS" -eq 0 ]]; then
  chmod 0755 "${PKG_DIR}/bin/${BIN_NAME}"
fi

cp "${CAP_SRC}/syntax.gr" "${PKG_DIR}/syntax.gr"
cp -R "${CAP_SRC}/templates/." "${PKG_DIR}/templates/"
cp "${ROOT_DIR}/LICENSE" "${PKG_DIR}/LICENSE" 2>/dev/null || true
cp "${ROOT_DIR}/README.md" "${PKG_DIR}/README.md" 2>/dev/null || true

# Emit precompiled grapheme-syntax/1 SyntaxCatalog JSON using host-runnable binary.
"${CATALOG_BIN}" catalog > "${PKG_DIR}/syntax.catalog.json"

# Compute SHA-256 digest of the native binary for capability manifest integrity verification.
if command -v sha256sum >/dev/null 2>&1; then
  BIN_SHA256="$(sha256sum "${PKG_DIR}/bin/${BIN_NAME}" | awk '{print $1}')"
elif command -v shasum >/dev/null 2>&1; then
  BIN_SHA256="$(shasum -a 256 "${PKG_DIR}/bin/${BIN_NAME}" | awk '{print $1}')"
else
  BIN_SHA256="$(python3 -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "${PKG_DIR}/bin/${BIN_NAME}")"
fi

# Render platform-specific capability.json with exact version, native_bin, and content_sha256.
python3 - "${CAP_SRC}/capability.json" "${PKG_DIR}/capability.json" "${VERSION}" "bin/${BIN_NAME}" "${BIN_SHA256}" <<'PY'
import json, sys

src, dst, version, native_bin, sha = sys.argv[1:6]
with open(src, "r", encoding="utf-8") as f:
    manifest = json.load(f)

manifest["version"] = version
manifest["runtime"]["kind"] = "native"
manifest["runtime"]["native_bin"] = native_bin
manifest["runtime"]["content_sha256"] = sha

with open(dst, "w", encoding="utf-8") as f:
    json.dump(manifest, f, indent=2)
    f.write("\n")
PY

TAR_PATH="${OUT_DIR}/${ARCHIVE_STEM}.tar.gz"
tar -C "${STAGE_ROOT}" -czf "${TAR_PATH}" "${ARCHIVE_STEM}"
echo "Packaged ${TAR_PATH} ($(du -h "${TAR_PATH}" | awk '{print $1}'))"

if [[ "$IS_WINDOWS" -eq 1 ]]; then
  ZIP_PATH="${OUT_DIR}/${ARCHIVE_STEM}.zip"
  python3 - "${STAGE_ROOT}" "${ARCHIVE_STEM}" "${ZIP_PATH}" <<'PY'
import os, sys, zipfile

stage_root, stem, zip_path = sys.argv[1:4]
base = os.path.join(stage_root, stem)
with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    for root, _, files in os.walk(base):
        for name in sorted(files):
            full = os.path.join(root, name)
            rel = os.path.relpath(full, stage_root)
            zf.write(full, rel)
PY
  echo "Packaged ${ZIP_PATH} ($(du -h "${ZIP_PATH}" | awk '{print $1}'))"
fi
