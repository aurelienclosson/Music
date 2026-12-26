#!/usr/bin/env bash
# ==============================================================================
# Seaow Music — Linux-Host Flutter Windows NSIS Installer Builder
#
# Packages the complete Flutter Windows x64 release bundle (`seaow-music.exe`,
# `flutter_windows.dll`, `seaowcore.dll`, `libmpv-2.dll`, `libmpv-source.txt`,
# any additional runtime DLLs, recursive `data/`, and `icons/icon.ico`) into
# `SeaowMusic_<version>_x64-setup.exe` using `makensis`.
#
# Enforces:
#   - Strict refusal of forbidden legacy runtime files (`WebView2Loader.dll`,
#     `MicrosoftEdgeWebview2Setup.exe`, `deno.exe`, `yt-dlp.exe`)
#   - Verification of required Flutter AOT & Rust/mpv runtime payloads
#   - Isolated temporary staging tree, zero network access, zero repo mutation
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"
NSI_SCRIPT="${SCRIPT_DIR}/flutter_installer.nsi"
DEFAULT_ICON="${ROOT_DIR}/apps/desktop/shell/icons/icon.ico"

CHANNEL="release"
BUNDLE_DIR=""
SEAOWCORE_PATH=""
LIBMPV_PATH=""
LIBMPV_SOURCE_PATH=""
VERSION=""
OUT_DIR=""
ICON_PATH=""

usage() {
  cat >&2 <<'EOF'
Usage: build_flutter_windows_nsis.sh \
  --bundle <flutter_windows_release_dir> \
  --version <semver> \
  --out <dir> \
  [--channel release|beta|nightly] \
  [--seaowcore <path/to/seaowcore.dll>] \
  [--libmpv <path/to/libmpv-2.dll>] \
  [--libmpv-source <path/to/libmpv-source.txt>] \
  [--icon <path/to/icon.ico>]
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --channel)
      [[ $# -ge 2 ]] || { echo "--channel requires release, beta or nightly" >&2; exit 2; }
      CHANNEL="$2"
      shift 2
      ;;
    --channel=*)
      CHANNEL="${1#*=}"
      shift
      ;;
    --bundle)
      [[ $# -ge 2 ]] || { echo "--bundle requires a directory path" >&2; exit 2; }
      BUNDLE_DIR="$2"
      shift 2
      ;;
    --bundle=*)
      BUNDLE_DIR="${1#*=}"
      shift
      ;;
    --seaowcore)
      [[ $# -ge 2 ]] || { echo "--seaowcore requires a file path" >&2; exit 2; }
      SEAOWCORE_PATH="$2"
      shift 2
      ;;
    --seaowcore=*)
      SEAOWCORE_PATH="${1#*=}"
      shift
      ;;
    --libmpv)
      [[ $# -ge 2 ]] || { echo "--libmpv requires a file path" >&2; exit 2; }
      LIBMPV_PATH="$2"
      shift 2
      ;;
    --libmpv=*)
      LIBMPV_PATH="${1#*=}"
      shift
      ;;
    --libmpv-source)
      [[ $# -ge 2 ]] || { echo "--libmpv-source requires a file path" >&2; exit 2; }
      LIBMPV_SOURCE_PATH="$2"
      shift 2
      ;;
    --libmpv-source=*)
      LIBMPV_SOURCE_PATH="${1#*=}"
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

if [[ -z "${BUNDLE_DIR}" || -z "${VERSION}" || -z "${OUT_DIR}" ]]; then
  echo "Missing required arguments." >&2
  usage
  exit 2
fi

if [[ ! "${VERSION}" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "Invalid semantic version: ${VERSION}" >&2
  exit 2
fi
VI_VERSION="${BASH_REMATCH[1]}.${BASH_REMATCH[2]}.${BASH_REMATCH[3]}.0"

case "${CHANNEL}" in
  release)
    PRODUCT_NAME="Seaow Music"
    APP_EXE="seaow-music.exe"
    APP_REG_KEY="Software\\Seaow\\Music"
    SETUP_STEM="SeaowMusic"
    ;;
  beta)
    PRODUCT_NAME="Seaow Music Beta"
    APP_EXE="seaow-music-beta.exe"
    APP_REG_KEY="Software\\Seaow\\Music Beta"
    SETUP_STEM="SeaowMusic-Beta"
    ;;
  nightly)
    PRODUCT_NAME="Seaow Music Nightly"
    APP_EXE="seaow-music-nightly.exe"
    APP_REG_KEY="Software\\Seaow\\Music Nightly"
    SETUP_STEM="SeaowMusic-Nightly"
    ;;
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

if [[ ! -d "${BUNDLE_DIR}" ]]; then
  echo "Flutter Windows bundle directory not found: ${BUNDLE_DIR}" >&2
  exit 1
fi

FORBIDDEN_NAMES=(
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
  if [[ "${lower_name}" =~ (webview2|webkit2gtk|deno|yt-dlp) ]]; then
    echo "Refusing forbidden non-native artifact: ${path_arg}" >&2
    exit 1
  fi
}

assert_dir_free_of_forbidden() {
  local dir_path="$1"
  [[ -d "${dir_path}" ]] || return 0
  local match
  match="$(find "${dir_path}" -type f -iregex '.*\(WebView2Loader\.dll\|MicrosoftEdgeWebview2Setup\.exe\|deno\.exe\|yt-dlp\.exe\|webview2\|webkit2gtk\|yt-dlp\).*' -print -quit)"
  if [[ -n "${match}" ]]; then
    echo "Refusing directory containing forbidden legacy file: ${match}" >&2
    exit 1
  fi
}

assert_dir_free_of_forbidden "${BUNDLE_DIR}"

RESOLVED_SEAOWCORE="${SEAOWCORE_PATH:-${BUNDLE_DIR}/seaowcore.dll}"
RESOLVED_LIBMPV="${LIBMPV_PATH:-${BUNDLE_DIR}/libmpv-2.dll}"
RESOLVED_LIBMPV_SOURCE="${LIBMPV_SOURCE_PATH:-${BUNDLE_DIR}/libmpv-source.txt}"

for candidate in \
  "${BUNDLE_DIR}/seaow-music.exe" \
  "${BUNDLE_DIR}/flutter_windows.dll" \
  "${BUNDLE_DIR}/data/app.so" \
  "${BUNDLE_DIR}/data/icudtl.dat" \
  "${RESOLVED_SEAOWCORE}" \
  "${RESOLVED_LIBMPV}" \
  "${RESOLVED_LIBMPV_SOURCE}" \
  "${ICON_PATH}"; do
  assert_not_forbidden_path "${candidate}"
  if [[ ! -s "${candidate}" ]]; then
    echo "Required input file missing or empty: ${candidate}" >&2
    exit 1
  fi
done

if [[ ! -d "${BUNDLE_DIR}/data/flutter_assets" ]] || [[ -z "$(find "${BUNDLE_DIR}/data/flutter_assets" -type f -print -quit)" ]]; then
  echo "Required Flutter assets directory missing or empty: ${BUNDLE_DIR}/data/flutter_assets" >&2
  exit 1
fi
if [[ "$(basename "${RESOLVED_SEAOWCORE}")" != "seaowcore.dll" ]]; then
  echo "Expected --seaowcore filename to be seaowcore.dll, got: ${RESOLVED_SEAOWCORE}" >&2
  exit 1
fi
if [[ "$(basename "${RESOLVED_LIBMPV}")" != "libmpv-2.dll" ]]; then
  echo "Expected --libmpv filename to be libmpv-2.dll, got: ${RESOLVED_LIBMPV}" >&2
  exit 1
fi
if [[ "$(basename "${RESOLVED_LIBMPV_SOURCE}")" != "libmpv-source.txt" ]]; then
  echo "Expected --libmpv-source filename to be libmpv-source.txt, got: ${RESOLVED_LIBMPV_SOURCE}" >&2
  exit 1
fi
if [[ ! -f "${NSI_SCRIPT}" ]]; then
  echo "NSIS script missing: ${NSI_SCRIPT}" >&2
  exit 1
fi
if grep -Eqi 'WebView2Loader\.dll|MicrosoftEdgeWebview2Setup\.exe|deno\.exe|yt-dlp\.exe|WEBVIEW2' "${NSI_SCRIPT}"; then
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
install -m 0644 "${BUNDLE_DIR}/seaow-music.exe" "${STAGE_DIR}/${APP_EXE}"
install -m 0644 "${BUNDLE_DIR}/flutter_windows.dll" "${STAGE_DIR}/flutter_windows.dll"

while IFS= read -r -d '' dll_file; do
  assert_not_forbidden_path "${dll_file}"
  install -m 0644 "${dll_file}" "${STAGE_DIR}/$(basename "${dll_file}")"
done < <(find "${BUNDLE_DIR}" -maxdepth 1 -type f -iname '*.dll' -print0)

install -m 0644 "${RESOLVED_SEAOWCORE}" "${STAGE_DIR}/seaowcore.dll"
install -m 0644 "${RESOLVED_LIBMPV}" "${STAGE_DIR}/libmpv-2.dll"
install -m 0644 "${RESOLVED_LIBMPV_SOURCE}" "${STAGE_DIR}/libmpv-source.txt"
install -m 0644 "${ICON_PATH}" "${STAGE_DIR}/icons/icon.ico"
cp -R "${BUNDLE_DIR}/data" "${STAGE_DIR}/data"

assert_dir_free_of_forbidden "${STAGE_DIR}"

OUT_DIR_ABS="$(cd "${OUT_DIR}" && pwd)"
OUT_EXE="${OUT_DIR_ABS}/${SETUP_STEM}_${VERSION}_x64-setup.exe"

echo "==> Building ${PRODUCT_NAME} Flutter Windows NSIS installer (${VERSION}) -> ${OUT_EXE}"
makensis -V2 \
  -DPRODUCT_NAME="${PRODUCT_NAME}" \
  -DAPP_EXE="${APP_EXE}" \
  -DAPP_REG_KEY="${APP_REG_KEY}" \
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

echo "==> Flutter Windows NSIS installer ready:"
sha256sum "${OUT_EXE}"
