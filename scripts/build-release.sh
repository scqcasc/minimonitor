#!/usr/bin/env bash
set -euo pipefail

VERSION=$(grep -E '^version\s*=' Cargo.toml | head -n1 | cut -d'"' -f2)
DIST_DIR="dist/v${VERSION}"
TARGETS=(
  "x86_64-unknown-linux-musl"
  "aarch64-unknown-linux-musl"
)

rm -rf "${DIST_DIR}"
mkdir -p "${DIST_DIR}"

for target in "${TARGETS[@]}"; do
  echo "==> Building ${target} (v${VERSION})..."
  cargo build --release --target "${target}"

  PKG_NAME="minimonitor-v${VERSION}-${target}"
  STAGE_DIR="${DIST_DIR}/${PKG_NAME}"
  mkdir -p "${STAGE_DIR}"

  cp "target/${target}/release/minimonitor" "${STAGE_DIR}/minimonitor"
  cp "scripts/install.sh" "${STAGE_DIR}/install.sh"
  chmod 0755 "${STAGE_DIR}/minimonitor" "${STAGE_DIR}/install.sh"
  [[ -f README.md ]] && cp README.md "${STAGE_DIR}/"

  tar -C "${DIST_DIR}" -czf "${DIST_DIR}/${PKG_NAME}.tar.gz" "${PKG_NAME}"
  rm -rf "${STAGE_DIR}"
done

(
  cd "${DIST_DIR}"
  sha256sum *.tar.gz > SHA256SUMS
)

echo "Release artifacts ready in ${DIST_DIR}:"
ls -lh "${DIST_DIR}"
