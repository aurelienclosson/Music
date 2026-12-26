#!/usr/bin/env bash
# ==============================================================================
# Seaow Music — Unified Flutter Material Design 3 Linux Packaging Script
#
# Packages the Flutter Linux x86_64 release bundle (`seaow-music`,
# `lib/libflutter_linux_gtk.so`, `lib/libapp.so`, `lib/libseaowcore.so`,
# `data/`) into:
#   1. Deterministic root-owned Debian package `SeaowMusic_latest_x86_64.deb`
#      installing into `/usr/lib/<pkg>/` with symlink `/usr/bin/<bin>`,
#      `Depends: libmpv2 | libmpv1, libgtk-3-0, libc6`, desktop entry & icons.
#   2. Self-extracting POSIX updater/launcher `seaow-music-linux-x86_64`
#      extracting atomically into `${XDG_DATA_HOME:-$HOME/.local/share}/Seaow/<channel>/bundle/<ver>/`
#      with `0700` directory permissions and supporting `SEAOW_UPDATE_RESTART`.
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"
PUBSPEC_PATH="${ROOT_DIR}/apps/flutter/pubspec.yaml"
ICONS_DIR="${ROOT_DIR}/apps/desktop/shell/icons"

CHANNEL="release"
VERSION=""
BUNDLE_DIR=""
LIBSEAOWCORE_PATH=""
OUT_DIR=""

usage() {
  cat >&2 <<'EOF'
Usage: build_flutter_linux.sh \
  --bundle <flutter_linux_release_bundle_dir> \
  --out <dir> \
  [--channel release|beta|nightly|ptb|canary] \
  [--version <semver>] \
  [--libseaowcore <path/to/libseaowcore.so>]
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --channel)
      [[ $# -ge 2 ]] || { echo "--channel requires release, beta, nightly, ptb or canary" >&2; exit 2; }
      CHANNEL="$2"
      shift 2
      ;;
    --channel=*)
      CHANNEL="${1#*=}"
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
    --bundle)
      [[ $# -ge 2 ]] || { echo "--bundle requires a directory path" >&2; exit 2; }
      BUNDLE_DIR="$2"
      shift 2
      ;;
    --bundle=*)
      BUNDLE_DIR="${1#*=}"
      shift
      ;;
    --libseaowcore)
      [[ $# -ge 2 ]] || { echo "--libseaowcore requires a file path" >&2; exit 2; }
      LIBSEAOWCORE_PATH="$2"
      shift 2
      ;;
    --libseaowcore=*)
      LIBSEAOWCORE_PATH="${1#*=}"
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
  release)
    PKG_NAME="seaow-music"
    BINARY_NAME="seaow-music"
    DESKTOP_ID="com.seaow.music"
    DISPLAY_NAME="Seaow Music"
    BANNER_SUBDIR="Music"
    ;;
  beta)
    PKG_NAME="seaow-music-beta"
    BINARY_NAME="seaow-music-beta"
    DESKTOP_ID="com.seaow.music.beta"
    DISPLAY_NAME="Seaow Music Beta"
    BANNER_SUBDIR="Music Beta"
    ;;
  nightly)
    PKG_NAME="seaow-music-nightly"
    BINARY_NAME="seaow-music-nightly"
    DESKTOP_ID="com.seaow.music.nightly"
    DISPLAY_NAME="Seaow Music Nightly"
    BANNER_SUBDIR="Music Nightly"
    ;;
  ptb)
    PKG_NAME="seaow-music-ptb"
    BINARY_NAME="seaow-music-ptb"
    DESKTOP_ID="com.seaow.music.ptb"
    DISPLAY_NAME="Seaow Music PTB"
    BANNER_SUBDIR="Music PTB"
    ;;
  canary)
    PKG_NAME="seaow-music-canary"
    BINARY_NAME="seaow-music-canary"
    DESKTOP_ID="com.seaow.music.canary"
    DISPLAY_NAME="Seaow Music Canary"
    BANNER_SUBDIR="Music Canary"
    ;;
  *)
    echo "Invalid channel: ${CHANNEL} (expected release, beta, nightly, ptb or canary)" >&2
    exit 2
    ;;
esac

CHANNEL_ICONS_DIR="${ROOT_DIR}/apps/flutter/assets/icons/channels/${CHANNEL}"
if [[ -d "${CHANNEL_ICONS_DIR}" ]]; then
  ICONS_DIR="${CHANNEL_ICONS_DIR}"
fi

if [[ -z "${VERSION}" && -f "${PUBSPEC_PATH}" ]]; then
  VERSION="$(awk '/^version:[[:space:]]*/ { sub(/^version:[[:space:]]*/, ""); sub(/\+.*$/, ""); print; exit }' "${PUBSPEC_PATH}")"
fi
if [[ -z "${BUNDLE_DIR}" || -z "${OUT_DIR}" || -z "${VERSION}" ]]; then
  echo "Missing required arguments (--bundle, --out, and --version or pubspec.yaml)." >&2
  usage
  exit 2
fi
if [[ ! "${VERSION}" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "Invalid semantic version: ${VERSION}" >&2
  exit 2
fi
if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "This Flutter Linux packaging script requires Linux x86_64." >&2
  exit 1
fi
if [[ ! -d "${BUNDLE_DIR}" ]]; then
  echo "Flutter Linux bundle directory not found: ${BUNDLE_DIR}" >&2
  exit 1
fi
if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "dpkg-deb CLI is required on PATH." >&2
  exit 1
fi

RESOLVED_CORE="${LIBSEAOWCORE_PATH:-${BUNDLE_DIR}/lib/libseaowcore.so}"
for required in \
  "${BUNDLE_DIR}/seaow-music" \
  "${BUNDLE_DIR}/lib/libflutter_linux_gtk.so" \
  "${RESOLVED_CORE}" \
  "${BUNDLE_DIR}/data/icudtl.dat"; do
  if [[ ! -s "${required}" ]]; then
    echo "Required Flutter Linux bundle file missing or empty: ${required}" >&2
    exit 1
  fi
done
if [[ ! -d "${BUNDLE_DIR}/data/flutter_assets" ]] || [[ -z "$(find "${BUNDLE_DIR}/data/flutter_assets" -type f -print -quit)" ]]; then
  echo "Required Flutter assets directory missing or empty: ${BUNDLE_DIR}/data/flutter_assets" >&2
  exit 1
fi

STAGE_TEMP="$(mktemp -d)"
trap 'rm -rf -- "${STAGE_TEMP}"' EXIT

BUNDLE_STAGE="${STAGE_TEMP}/bundle"
mkdir -p "${BUNDLE_STAGE}"
cp -a "${BUNDLE_DIR}/." "${BUNDLE_STAGE}/"
mkdir -p "${BUNDLE_STAGE}/lib"
install -m 0755 "${RESOLVED_CORE}" "${BUNDLE_STAGE}/lib/libseaowcore.so"
chmod 0755 "${BUNDLE_STAGE}/seaow-music"

FORBIDDEN_MATCH="$(find "${BUNDLE_STAGE}" -iregex '.*\(webkit\|webview\|deno\|yt-dlp\|\.dll\|\.exe\).*' -print -quit)"
if [[ -n "${FORBIDDEN_MATCH}" ]]; then
  echo "Refusing forbidden non-native artifact in Flutter Linux bundle: ${FORBIDDEN_MATCH}" >&2
  exit 1
fi

DEB_ROOT="${STAGE_TEMP}/deb_root"
install -d -m 0755 \
  "${DEB_ROOT}/DEBIAN" \
  "${DEB_ROOT}/usr/bin" \
  "${DEB_ROOT}/usr/lib/${PKG_NAME}" \
  "${DEB_ROOT}/usr/share/applications"

cp -a "${BUNDLE_STAGE}/." "${DEB_ROOT}/usr/lib/${PKG_NAME}/"
ln -s "/usr/lib/${PKG_NAME}/seaow-music" "${DEB_ROOT}/usr/bin/${BINARY_NAME}"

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
Comment=Unified native desktop music player for YouTube Music
Exec=${BINARY_NAME} %U
Icon=${BINARY_NAME}
Terminal=false
Categories=AudioVideo;Audio;Music;Player;
Keywords=music;youtube;player;audio;mpv;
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
Depends: libmpv2 | libmpv1, libgtk-3-0, libc6
Maintainer: Seaow <support@seaow.com>
Homepage: https://music.seaow.com
Description: ${DISPLAY_NAME} unified desktop music player
 Material Design 3 desktop music player powered by Flutter, seaowcore,
 and dynamic in-process libmpv.
EOF
chmod 0644 "${CONTROL_FILE}"

if grep -Eqi 'webkit|webview|deno|yt-dlp' "${CONTROL_FILE}"; then
  echo "Refusing .deb control metadata containing forbidden legacy dependencies." >&2
  exit 1
fi

find "${DEB_ROOT}" -type d -exec chmod 0755 {} +
if [[ -n "${SOURCE_DATE_EPOCH:-}" ]]; then
  find "${DEB_ROOT}" -exec touch -h -d "@${SOURCE_DATE_EPOCH}" {} +
fi

STAGED_DEB="${STAGE_TEMP}/SeaowMusic_latest_x86_64.deb"
dpkg-deb --root-owner-group --build "${DEB_ROOT}" "${STAGED_DEB}" >/dev/null

# Build deterministic .tar.gz payload for the self-extracting POSIX updater/launcher.
TAR_PATH="${STAGE_TEMP}/bundle.tar.gz"
(
  cd "${BUNDLE_STAGE}"
  tar --sort=name --owner=0 --group=0 --numeric-owner -czf "${TAR_PATH}" .
)
PAYLOAD_SHA="$(sha256sum "${TAR_PATH}" | awk '{ print $1 }')"

LAUNCHER_PATH="${STAGE_TEMP}/seaow-music-linux-x86_64"
cat > "${LAUNCHER_PATH}" <<EOF
#!/bin/sh
# Seaow Music (${VERSION}) self-extracting Flutter Linux launcher & OTA updater.
set -eu

SEAOW_VER='${VERSION}'
SEAOW_BANNER='${BANNER_SUBDIR}'
SEAOW_PAYLOAD_SHA='${PAYLOAD_SHA}'

DATA_ROOT="\${XDG_DATA_HOME:-\$HOME/.local/share}"
BUNDLE_BASE="\${DATA_ROOT}/Seaow/\${SEAOW_BANNER}/bundle"
TARGET_DIR="\${BUNDLE_BASE}/\${SEAOW_VER}"
SENTINEL="\${TARGET_DIR}/.seaow_bundle_sha256"

if [ ! -x "\${TARGET_DIR}/seaow-music" ] || [ ! -f "\${SENTINEL}" ] || [ "\$(cat "\${SENTINEL}" 2>/dev/null || true)" != "\${SEAOW_PAYLOAD_SHA}" ]; then
  umask 077
  mkdir -p "\${BUNDLE_BASE}"
  chmod 0700 "\${BUNDLE_BASE}"
  TMP_DIR="\${BUNDLE_BASE}/.\${SEAOW_VER}.tmp.\$\$"
  rm -rf "\${TMP_DIR}"
  mkdir -p "\${TMP_DIR}"
  chmod 0700 "\${TMP_DIR}"
  ARCHIVE_LINE=\$(awk '/^__SEAOW_FLUTTER_BUNDLE_TAR_GZ__$/ { print NR + 1; exit 0 }' "\$0")
  if [ -z "\${ARCHIVE_LINE}" ]; then
    echo "Corrupted Seaow Music Linux bundle archive." >&2
    rm -rf "\${TMP_DIR}"
    exit 1
  fi
  tail -n "+\${ARCHIVE_LINE}" "\$0" | tar -xzf - -C "\${TMP_DIR}"
  chmod 0755 "\${TMP_DIR}/seaow-music"
  printf '%s\n' "\${SEAOW_PAYLOAD_SHA}" > "\${TMP_DIR}/.seaow_bundle_sha256"
  if [ -d "\${TARGET_DIR}" ]; then
    OLD_DIR="\${BUNDLE_BASE}/.\${SEAOW_VER}.old.\$\$"
    mv "\${TARGET_DIR}" "\${OLD_DIR}"
    mv "\${TMP_DIR}" "\${TARGET_DIR}"
    rm -rf "\${OLD_DIR}"
  else
    mv "\${TMP_DIR}" "\${TARGET_DIR}"
  fi
  chmod 0700 "\${TARGET_DIR}"
fi

if [ -n "\${SEAOW_UPDATE_RESTART:-}" ]; then
  for entry in "\${BUNDLE_BASE}"/*; do
    [ -d "\${entry}" ] || continue
    if [ "\${entry}" != "\${TARGET_DIR}" ]; then
      rm -rf "\${entry}" 2>/dev/null || true
    fi
  done
fi

exec "\${TARGET_DIR}/seaow-music" "\$@"
exit 1
__SEAOW_FLUTTER_BUNDLE_TAR_GZ__
EOF
cat "${TAR_PATH}" >> "${LAUNCHER_PATH}"
chmod 0755 "${LAUNCHER_PATH}"

mkdir -p "${OUT_DIR}"
OUT_DIR_ABS="$(cd "${OUT_DIR}" && pwd)"
rm -f \
  "${OUT_DIR_ABS}/SeaowMusic_latest_x86_64.deb" \
  "${OUT_DIR_ABS}/seaow-music-linux-x86_64" \
  "${OUT_DIR_ABS}/SHA256SUMS"

install -m 0644 "${STAGED_DEB}" "${OUT_DIR_ABS}/SeaowMusic_latest_x86_64.deb"
install -m 0755 "${LAUNCHER_PATH}" "${OUT_DIR_ABS}/seaow-music-linux-x86_64"

(
  cd "${OUT_DIR_ABS}"
  sha256sum "SeaowMusic_latest_x86_64.deb" "seaow-music-linux-x86_64" > SHA256SUMS
)

echo "==> Flutter Linux deliverables ready in ${OUT_DIR_ABS}:"
ls -lh "${OUT_DIR_ABS}"
