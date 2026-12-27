#!/usr/bin/env bash
# ==============================================================================
# Seaow Music — Pure-Rust Single-Process Native Linux Packaging Script
#
# Owns Linux x86_64 compilation and packaging for `seaowdesktop` (`seaowmusic`).
# Enforces:
#   - Immutable tracked source files (`Cargo.toml` versions are never mutated)
#   - Single-install OS identity (`seaow-music`, `com.seaow.music`, `Seaow Music`)
#     with channel-isolated output dirs (`release`, `beta`, `nightly`) and
#     channel-specific application icons (Espresso Dark / Crema Light / Cold Brew Midnight)
#   - Deterministic root-owned `.deb` assembly (`dpkg-deb --root-owner-group`)
#     depending strictly on `libasound2t64 | libasound2, libc6`
#   - Zero libmpv, zero WebKit2GTK, zero WebView, zero Deno, and zero yt-dlp
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"
NATIVE_MANIFEST="${ROOT_DIR}/apps/desktop/native/Cargo.toml"
DEFAULT_ICONS_DIR="${ROOT_DIR}/apps/desktop/shell/icons"

CHANNEL=""
NO_BUMP=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --channel)
      [[ $# -ge 2 ]] || { echo "--channel requires release, beta or nightly" >&2; exit 2; }
      [[ -z "${CHANNEL}" ]] || { echo "Channel specified more than once." >&2; exit 2; }
      CHANNEL="$2"
      shift 2
      ;;
    --channel=*)
      [[ -z "${CHANNEL}" ]] || { echo "Channel specified more than once." >&2; exit 2; }
      CHANNEL="${1#*=}"
      shift
      ;;
    --no-bump)
      NO_BUMP=1
      shift
      ;;
    -*)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
    *)
      [[ -z "${CHANNEL}" ]] || { echo "Unexpected positional argument: $1" >&2; exit 2; }
      CHANNEL="$1"
      shift
      ;;
  esac
done

CHANNEL="${CHANNEL:-nightly}"
case "${CHANNEL}" in
  release|beta|nightly) ;;
  *)
    echo "Invalid channel: ${CHANNEL} (expected release, beta or nightly)" >&2
    exit 2
    ;;
esac
: "${NO_BUMP}"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "This native build script requires Linux x86_64." >&2
  exit 1
fi

if [[ ! -f "${NATIVE_MANIFEST}" ]]; then
  echo "Native desktop Cargo manifest missing: ${NATIVE_MANIFEST}" >&2
  exit 1
fi

VERSION="$(awk -F'"' '/^[[:space:]]*version[[:space:]]*=[[:space:]]*"/ { print $2; exit }' "${NATIVE_MANIFEST}")"
if [[ ! "${VERSION}" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "Unable to parse a valid semantic version from ${NATIVE_MANIFEST}" >&2
  exit 1
fi
MANIFEST_SHA_BEFORE="$(sha256sum "${NATIVE_MANIFEST}" | awk '{ print $1 }')"

if [[ -n "${SEAOW_MINISIGN_KEY:-}" ]]; then
  if [[ ! -f "${SEAOW_MINISIGN_KEY}" ]]; then
    echo "SEAOW_MINISIGN_KEY file not found: ${SEAOW_MINISIGN_KEY}" >&2
    exit 1
  fi
  KEY_REAL="$(realpath "${SEAOW_MINISIGN_KEY}")"
  ROOT_REAL="$(realpath "${ROOT_DIR}")"
  if [[ "${KEY_REAL}" == "${ROOT_REAL}" || "${KEY_REAL}" == "${ROOT_REAL}/"* ]]; then
    echo "Refusing in-repository signing key: ${SEAOW_MINISIGN_KEY}" >&2
    exit 1
  fi
fi

DISCORD_ENV="${HOME}/.seaow/Seaow Music/signing/discord.env"
if [[ -z "${SEAOW_DISCORD_APP_ID:-}" && -f "${DISCORD_ENV}" ]]; then
  while IFS='=' read -r raw_key raw_val || [[ -n "${raw_key}" ]]; do
    key="${raw_key//[[:space:]]/}"
    val="${raw_val//[[:space:]]/}"
    if [[ "${key}" =~ ^SEAOW_DISCORD_(APP|CLIENT)_ID$ && "${val}" =~ ^[0-9]+$ ]]; then
      export "${key}=${val}"
    fi
  done < "${DISCORD_ENV}"
fi

# Unified single-install identity across release / beta / nightly (users switch channel in-app).
PKG_NAME="seaow-music"
BINARY_NAME="seaow-music"
DESKTOP_ID="com.seaow.music"
DISPLAY_NAME="Seaow Music"

CHANNEL_ICONS_DIR="${ROOT_DIR}/apps/flutter/assets/icons/channels/${CHANNEL}"
if [[ -d "${CHANNEL_ICONS_DIR}" ]]; then
  ICONS_DIR="${CHANNEL_ICONS_DIR}"
else
  ICONS_DIR="${DEFAULT_ICONS_DIR}"
fi

OUT_DIR="${ROOT_DIR}/apps/desktop/assets/linux/out_native/${CHANNEL}"
STAGE_TEMP="$(mktemp -d)"
trap 'rm -rf -- "${STAGE_TEMP}"' EXIT

echo "==> Building Seaow Music Pure-Rust Native for Linux x86_64 (channel: ${CHANNEL}, version: ${VERSION})"
(
  cd "${ROOT_DIR}"
  SEAOW_CHANNEL="${CHANNEL}" cargo build --release -p seaowdesktop --bin seaowmusic
)

MANIFEST_SHA_AFTER="$(sha256sum "${NATIVE_MANIFEST}" | awk '{ print $1 }')"
if [[ "${MANIFEST_SHA_BEFORE}" != "${MANIFEST_SHA_AFTER}" ]]; then
  echo "Source manifest ${NATIVE_MANIFEST} was unexpectedly modified during build." >&2
  exit 1
fi

TARGET_ROOT="${CARGO_TARGET_DIR:-${ROOT_DIR}/target}"
BUILT_BIN="${TARGET_ROOT}/release/seaowmusic"
if [[ ! -s "${BUILT_BIN}" ]]; then
  echo "Expected compiled native binary missing or empty: ${BUILT_BIN}" >&2
  exit 1
fi

DEB_ROOT="${STAGE_TEMP}/deb_root"
install -d -m 0755 \
  "${DEB_ROOT}/DEBIAN" \
  "${DEB_ROOT}/usr/bin" \
  "${DEB_ROOT}/usr/share/applications"

install -m 0755 "${BUILT_BIN}" "${DEB_ROOT}/usr/bin/${BINARY_NAME}"

declare -A ICON_SIZES=(
  ["32x32.png"]="32x32"
  ["64x64.png"]="64x64"
  ["128x128.png"]="128x128"
  ["128x128@2x.png"]="256x256"
  ["icon.png"]="512x512"
)
for ICON_FILE in "32x32.png" "64x64.png" "128x128.png" "128x128@2x.png" "icon.png"; do
  SRC_ICON="${ICONS_DIR}/${ICON_FILE}"
  if [[ ! -s "${SRC_ICON}" ]]; then
    echo "Required application icon missing: ${SRC_ICON}" >&2
    exit 1
  fi
  SIZE_DIR="${ICON_SIZES[${ICON_FILE}]}"
  DEST_ICON_DIR="${DEB_ROOT}/usr/share/icons/hicolor/${SIZE_DIR}/apps"
  install -d -m 0755 "${DEST_ICON_DIR}"
  install -m 0644 "${SRC_ICON}" "${DEST_ICON_DIR}/${BINARY_NAME}.png"
done

DESKTOP_FILE="${DEB_ROOT}/usr/share/applications/${DESKTOP_ID}.desktop"
cat > "${DESKTOP_FILE}" <<EOF
[Desktop Entry]
Type=Application
Name=${DISPLAY_NAME}
GenericName=Music Player
Comment=Single-process pure-Rust desktop music player for YouTube Music
Exec=${BINARY_NAME} %U
Icon=${BINARY_NAME}
Terminal=false
Categories=AudioVideo;Audio;Music;Player;
Keywords=music;youtube;player;audio;
StartupWMClass=${BINARY_NAME}
StartupNotify=true
EOF
chmod 0644 "${DESKTOP_FILE}"

INSTALLED_SIZE="$(du -sk "${DEB_ROOT}/usr" | awk '{ print $1 }')"
CONTROL_FILE="${DEB_ROOT}/DEBIAN/control"
cat > "${CONTROL_FILE}" <<EOF
Package: ${PKG_NAME}
Version: ${VERSION}
Section: sound
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_SIZE}
Depends: libasound2t64 | libasound2, libc6
Maintainer: Seaow <support@seaow.com>
Homepage: https://music.seaow.com
Description: ${DISPLAY_NAME} pure-Rust single-process desktop music player
 Ultra-low-memory GPU-accelerated desktop music player powered by iced,
 wgpu, engine, Symphonia, symphonia-opus, and CPAL ALSA output.
EOF
chmod 0644 "${CONTROL_FILE}"

# Enforce strict zero-bloat and zero-libmpv packaging invariant before building the archive.
FORBIDDEN_MATCH="$(find "${DEB_ROOT}" -iregex '.*\(webkit\|webview\|deno\|yt-dlp\|libmpv\|mpv-2\|\.dll\|\.exe\).*' -print -quit)"
if [[ -n "${FORBIDDEN_MATCH}" ]]; then
  echo "Refusing to package forbidden non-native artifact in .deb tree: ${FORBIDDEN_MATCH}" >&2
  exit 1
fi
if grep -Eqi 'webkit|webview|deno|yt-dlp|libmpv' "${CONTROL_FILE}"; then
  echo "Refusing .deb control metadata containing forbidden legacy dependencies." >&2
  exit 1
fi

find "${DEB_ROOT}" -type d -exec chmod 0755 {} +
if [[ -n "${SOURCE_DATE_EPOCH:-}" ]]; then
  find "${DEB_ROOT}" -exec touch -h -d "@${SOURCE_DATE_EPOCH}" {} +
fi

STAGED_DEB="${STAGE_TEMP}/SeaowMusicNative_latest_x86_64.deb"
dpkg-deb --root-owner-group --build "${DEB_ROOT}" "${STAGED_DEB}" >/dev/null

mkdir -p "${OUT_DIR}"
rm -f \
  "${OUT_DIR}/SeaowMusicNative_latest_x86_64.deb" \
  "${OUT_DIR}/SeaowMusicNative_latest_x86_64.deb.sig" \
  "${OUT_DIR}/seaow-music-native-linux-x86_64" \
  "${OUT_DIR}/seaow-music-native-linux-x86_64.sig" \
  "${OUT_DIR}/SHA256SUMS"

install -m 0755 "${BUILT_BIN}" "${OUT_DIR}/seaow-music-native-linux-x86_64"
install -m 0644 "${STAGED_DEB}" "${OUT_DIR}/SeaowMusicNative_latest_x86_64.deb"

SUM_FILES=("SeaowMusicNative_latest_x86_64.deb" "seaow-music-native-linux-x86_64")
if [[ -n "${SEAOW_MINISIGN_KEY:-}" ]]; then
  if ! command -v minisign >/dev/null 2>&1; then
    echo "minisign CLI is required when SEAOW_MINISIGN_KEY is set." >&2
    exit 1
  fi
  for ARTIFACT in "seaow-music-native-linux-x86_64" "SeaowMusicNative_latest_x86_64.deb"; do
    SIG_PATH="${OUT_DIR}/${ARTIFACT}.sig"
    if [[ -n "${SEAOW_MINISIGN_PASSWORD:-}" ]]; then
      printf '%s\n' "${SEAOW_MINISIGN_PASSWORD}" | minisign -Sm "${OUT_DIR}/${ARTIFACT}" -s "${SEAOW_MINISIGN_KEY}" -x "${SIG_PATH}"
    else
      minisign -Sm "${OUT_DIR}/${ARTIFACT}" -s "${SEAOW_MINISIGN_KEY}" -x "${SIG_PATH}" </dev/null
    fi
    if [[ ! -s "${SIG_PATH}" ]]; then
      echo "Expected non-empty Minisign signature: ${SIG_PATH}" >&2
      exit 1
    fi
    SUM_FILES+=("${ARTIFACT}.sig")
  done
fi

(
  cd "${OUT_DIR}"
  sha256sum "${SUM_FILES[@]}" > SHA256SUMS
)

echo "==> Native Linux deliverables ready in ${OUT_DIR}:"
ls -lh "${OUT_DIR}"
