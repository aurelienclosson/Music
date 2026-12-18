#!/usr/bin/env bash
set -euo pipefail

CHANNEL="${1:-ptb}"
case "${CHANNEL}" in
  ptb|canary|release) ;;
  *) echo "Invalid channel: ${CHANNEL} (expected ptb, canary or release)" >&2; exit 2 ;;
esac

SRC_TARBALL="${SEAOW_LINUX_SRC_TARBALL:?SEAOW_LINUX_SRC_TARBALL must point to the source archive}"
OUT_DIR="${SEAOW_LINUX_OUT_DIR:-$(pwd)/out/${CHANNEL}}"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf -- "${WORK_DIR}"' EXIT

mkdir -p "${OUT_DIR}"
tar -xzf "${SRC_TARBALL}" -C "${WORK_DIR}"

mkdir -p "${WORK_DIR}/apps/desktop/shell/playback"
sed -i 's/pnpm --dir ..\/web build/true/g' "${WORK_DIR}/apps/desktop/shell/tauri.conf.json"
sed -i 's/"createUpdaterArtifacts": true/"createUpdaterArtifacts": false/g' "${WORK_DIR}/apps/desktop/shell/tauri.conf.json"

docker run --rm \
  -v "${WORK_DIR}:/work" \
  -v "${OUT_DIR}:/out" \
  -v seaow_linux_cargo_registry:/root/.cargo/registry \
  -v seaow_linux_cargo_git:/root/.cargo/git \
  -v seaow_linux_target_cache:/work/target \
  -e "BUILD_CHANNEL=${CHANNEL}" \
  -w /work/apps/desktop/shell \
  seaow-linux-builder:latest bash -c '
    set -euo pipefail
    cp -f /opt/seaow-playback/* /work/apps/desktop/shell/playback/
    args=(build --ci --bundles deb,rpm)
    binary=seaow-music
    if [[ "${BUILD_CHANNEL}" != release ]]; then
      args+=(--config "/work/apps/desktop/shell/tauri.${BUILD_CHANNEL}.conf.json")
      binary="seaow-music-${BUILD_CHANNEL}"
    fi
    build_start="$(mktemp)"
    trap "rm -f -- \"${build_start}\"" EXIT
    touch "${build_start}"
    cargo tauri "${args[@]}"
    for format in deb rpm; do
      mapfile -d "" packages < <(find "/work/target/release/bundle/${format}" -maxdepth 1 -type f -name "*.${format}" -newer "${build_start}" -print0)
      if [[ "${#packages[@]}" != 1 ]]; then
        echo "Expected one newly built ${format} package; found ${#packages[@]}." >&2
        exit 1
      fi
      cp -f "${packages[0]}" "/out/SeaowMusic_latest_x86_64.${format}"
    done
    cp -f "/work/target/release/${binary}" /out/seaow-music-linux-x86_64
    rm -f /out/seaow-music-linux-x86_64.sig
    chmod 0755 /out/seaow-music-linux-x86_64
    ls -lh /out/
  '
