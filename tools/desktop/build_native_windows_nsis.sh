#!/usr/bin/env bash
# ==============================================================================
# Seaow Music — Linux-Host Pure-Rust Native Windows NSIS Installer Builder
#
# Packages ONLY the single pure-Rust Windows executable (`seaow-music.exe`)
# and channel-specific app icon (`icons/icon.ico`) into
# `SeaowMusic_<version>_x64-setup.exe` using `makensis`.
#
# Enforces:
#   - Strict refusal of forbidden legacy runtime files (`libmpv-2.dll`,
#     `mpv-2.dll`, `WebView2Loader.dll`, `MicrosoftEdgeWebview2Setup.exe`,
#     `deno.exe`, `yt-dlp.exe`)
#   - Isolated temporary staging tree containing strictly the 2 native files
#   - Zero network access, zero mutation of tracked repository files
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"
NSI_SCRIPT="${SCRIPT_DIR}/native_installer.nsi"
DEFAULT_ICON="${ROOT_DIR}/apps/desktop/shell/icons/icon.ico"

EXE_PATH=""
VERSION=""
OUT_DIR=""
CHANNEL="release"
ICON_PATH=""

usage() {
  cat >&2 <<'EOF'
Usage: build_native_windows_nsis.sh \
  --exe <path> \
  --version <semver> \
  --out <dir> \
  [--channel release|beta|nightly] \
  [--icon <path>]
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --exe)
      [[ $# -ge 2 ]] || { echo "--exe requires a file path" >&2; exit 2; }
      EXE_PATH="$2"
      shift 2
      ;;
    --exe=*)
      EXE_PATH="${1#*=}"
      shift
      ;;
    --version)
      [[ $# -ge 2 ]] || { echo "--version requires a semantic version" >&2; exit 2; }
      VERSION="$2"
      shift 2
      ;;
    --version=*)
      VERSION="${1#*=}"
      shift
      ;;
    --out)
      [[ $# -ge 2 ]] || { echo "--out requires an output directory" >&2; exit 2; }
      OUT_DIR="$2"
      shift 2
      ;;
    --out=*)
      OUT_DIR="${1#*=}"
      shift
      ;;
    --channel)
      [[ $# -ge 2 ]] || { echo "--channel requires release, beta or nightly" >&2; exit 2; }
      CHANNEL="$2"
      shift 2
      ;;
    --channel=*)
      CHANNEL="${1#*=}"
      shift
      ;;
    --icon)
      [[ $# -ge 2 ]] || { echo "--icon requires an icon file path" >&2; exit 2; }
      ICON_PATH="$2"
      shift 2
      ;;
    --icon=*)
      ICON_PATH="${1#*=}"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage
      exit 2
      ;;
  esac
done

case "${CHANNEL}" in
  release|beta|nightly) ;;
  *)
    echo "Invalid channel: ${CHANNEL} (expected release, beta or nightly)" >&2
    exit 2
    ;;
esac

if [[ -z "${ICON_PATH}" ]]; then
  CHANNEL_ICON="${ROOT_DIR}/apps/flutter/assets/icons/channels/${CHANNEL}/icon.ico"
  if [[ -s "${CHANNEL_ICON}" ]]; then
    ICON_PATH="${CHANNEL_ICON}"
  else
    ICON_PATH="${DEFAULT_ICON}"
  fi
fi

if [[ -z "${EXE_PATH}" || -z "${VERSION}" || -z "${OUT_DIR}" ]]; then
  echo "Missing required arguments." >&2
  usage
  exit 2
fi

if [[ ! "${VERSION}" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "Invalid semantic version: ${VERSION}" >&2
  exit 2
fi
VI_VERSION="${BASH_REMATCH[1]}.${BASH_REMATCH[2]}.${BASH_REMATCH[3]}.0"

FORBIDDEN_NAMES=(
  "libmpv-2.dll"
  "mpv-2.dll"
  "WebView2Loader.dll"
  "MicrosoftEdgeWebview2Setup.exe"
  "deno.exe"
  "yt-dlp.exe"
)

assert_not_forbidden_path() {
  local path_arg="$1"
  local base_name
  base_name="$(basename "${path_arg}")"
  local lower_name="${base_name,,}"
  for forbidden in "${FORBIDDEN_NAMES[@]}"; do
    if [[ "${lower_name}" == "${forbidden,,}" ]]; then
      echo "Refusing forbidden legacy artifact: ${path_arg}" >&2
      exit 1
    fi
  done
  if [[ "${lower_name}" =~ (libmpv|mpv-2|webview2|webkit2gtk|deno|yt-dlp) ]]; then
    echo "Refusing forbidden non-native artifact: ${path_arg}" >&2
    exit 1
  fi
}

assert_dir_free_of_forbidden() {
  local dir_path="$1"
  [[ -d "${dir_path}" ]] || return 0
  local match
  match="$(find "${dir_path}" -type f -iregex '.*\(libmpv-2\.dll\|mpv-2\.dll\|WebView2Loader\.dll\|MicrosoftEdgeWebview2Setup\.exe\|deno\.exe\|yt-dlp\.exe\|webview2\|webkit2gtk\|yt-dlp\).*' -print -quit)"
  if [[ -n "${match}" ]]; then
    echo "Refusing directory containing forbidden legacy file: ${match}" >&2
    exit 1
  fi
}

for candidate in "${EXE_PATH}" "${ICON_PATH}"; do
  assert_not_forbidden_path "${candidate}"
  if [[ ! -s "${candidate}" ]]; then
    echo "Required input file missing or empty: ${candidate}" >&2
    exit 1
  fi
done

if [[ ! -f "${NSI_SCRIPT}" ]]; then
  echo "NSIS script missing: ${NSI_SCRIPT}" >&2
  exit 1
fi
if grep -Eqi 'File[[:space:]]+.*libmpv|WebView2Loader\.dll|MicrosoftEdgeWebview2Setup\.exe|deno\.exe|yt-dlp\.exe|WEBVIEW2' "${NSI_SCRIPT}"; then
  echo "Refusing NSIS script referencing forbidden legacy runtime artifacts: ${NSI_SCRIPT}" >&2
  exit 1
fi
if ! command -v makensis >/dev/null 2>&1; then
  echo "makensis CLI is required on PATH." >&2
  exit 1
fi

mkdir -p "${OUT_DIR}"
assert_dir_free_of_forbidden "${OUT_DIR}"

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf -- "${STAGE_DIR}"' EXIT

install -d -m 0755 "${STAGE_DIR}/icons"
install -m 0644 "${EXE_PATH}" "${STAGE_DIR}/seaow-music.exe"
install -m 0644 "${ICON_PATH}" "${STAGE_DIR}/icons/icon.ico"

assert_dir_free_of_forbidden "${STAGE_DIR}"

STAGED_LIST="$(cd "${STAGE_DIR}" && find . -type f | LC_ALL=C sort)"
EXPECTED_LIST=$'./icons/icon.ico\n./seaow-music.exe'
if [[ "${STAGED_LIST}" != "${EXPECTED_LIST}" ]]; then
  echo "Unexpected staging payload in ${STAGE_DIR}:" >&2
  echo "${STAGED_LIST}" >&2
  exit 1
fi

OUT_DIR_ABS="$(cd "${OUT_DIR}" && pwd)"
OUT_EXE="${OUT_DIR_ABS}/SeaowMusic_${VERSION}_x64-setup.exe"

echo "==> Building Seaow Music Pure-Rust Native Windows NSIS installer (${CHANNEL}, ${VERSION}) -> ${OUT_EXE}"
makensis -V2 \
  -DPRODUCT_VERSION="${VERSION}" \
  -DVI_VERSION="${VI_VERSION}" \
  -DSTAGE_DIR="${STAGE_DIR}" \
  -DICON_FILE="${STAGE_DIR}/icons/icon.ico" \
  -DOUT_FILE="${OUT_EXE}" \
  "${NSI_SCRIPT}"

if [[ ! -s "${OUT_EXE}" ]]; then
  echo "Expected non-empty NSIS installer at: ${OUT_EXE}" >&2
  exit 1
fi

echo "==> Native Windows NSIS installer ready:"
sha256sum "${OUT_EXE}"
