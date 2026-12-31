#!/usr/bin/env bash
# ==============================================================================
# Seaow Music — Pure-Rust Single-Process Native Linux Packaging Script (`mizu`)
#
# Owns Linux x86_64 compilation and packaging for `SeaowDesktop` (`SeaowMusic`).
# Enforces:
#   - Immutable tracked source files (`Cargo.toml` versions are never mutated)
#   - Canonical binary name `/usr/bin/SeaowMusic`, icon `SeaowMusic`, and
#     `.deb` deliverable `SeaowMusic_<version>_x86_64.deb`
#   - Deterministic root-owned `.deb` assembly (`dpkg-deb --root-owner-group`)
#     depending strictly on native GTK3 + Cairo + Pango + FontConfig + ALSA
#   - Zero iced, zero wgpu, zero libmpv, zero WebKit2GTK, zero Deno, zero yt-dlp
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

# Debian package name must be lowercase per Policy 5.6.1; installed binary & artifacts are canonical `SeaowMusic`.
PKG_NAME="seaowmusic"
BINARY_NAME="SeaowMusic"
DESKTOP_ID="com.seaow.music"
DISPLAY_NAME="Seaow Music"
DEB_FILENAME="SeaowMusic_${VERSION}_x86_64.deb"
RUN_FILENAME="SeaowMusic_${VERSION}_x86_64.run"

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
  SEAOW_CHANNEL="${CHANNEL}" cargo build --release -p SeaowDesktop --bin SeaowMusic
)

MANIFEST_SHA_AFTER="$(sha256sum "${NATIVE_MANIFEST}" | awk '{ print $1 }')"
if [[ "${MANIFEST_SHA_BEFORE}" != "${MANIFEST_SHA_AFTER}" ]]; then
  echo "Source manifest ${NATIVE_MANIFEST} was unexpectedly modified during build." >&2
  exit 1
fi

TARGET_ROOT="${CARGO_TARGET_DIR:-${ROOT_DIR}/target}"
BUILT_BIN="${TARGET_ROOT}/release/SeaowMusic"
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
StartupWMClass=${DESKTOP_ID}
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
Replaces: seaow-music
Conflicts: seaow-music
Installed-Size: ${INSTALLED_SIZE}
Depends: libgtk-3-0t64 | libgtk-3-0, libcairo2, libpango-1.0-0, libpangocairo-1.0-0, libfontconfig1, libasound2t64 | libasound2, libc6
Maintainer: Seaow <support@seaow.com>
Homepage: https://music.seaow.com
Description: ${DISPLAY_NAME} pure-Rust single-process desktop music player
 Ultra-low-memory native desktop music player powered by mizu (GTK3, Cairo,
 Pango), engine, Symphonia, symphonia-opus, and CPAL ALSA output.
EOF
chmod 0644 "${CONTROL_FILE}"

# Enforce strict zero-bloat packaging invariant before building the archive.
FORBIDDEN_MATCH="$(find "${DEB_ROOT}" -iregex '.*\(webkit\|webview\|deno\|yt-dlp\|libmpv\|mpv-2\|\.dll\|\.exe\).*' -print -quit)"
if [[ -n "${FORBIDDEN_MATCH}" ]]; then
  echo "Refusing to package forbidden non-native artifact in .deb tree: ${FORBIDDEN_MATCH}" >&2
  exit 1
fi
if grep -Eqi 'webkit|webview|deno|yt-dlp|libmpv|\biced\b|\bwgpu\b' "${CONTROL_FILE}"; then
  echo "Refusing .deb control metadata containing forbidden legacy dependencies." >&2
  exit 1
fi

find "${DEB_ROOT}" -type d -exec chmod 0755 {} +
if [[ -n "${SOURCE_DATE_EPOCH:-}" ]]; then
  find "${DEB_ROOT}" -exec touch -h -d "@${SOURCE_DATE_EPOCH}" {} +
fi

STAGED_DEB="${STAGE_TEMP}/${DEB_FILENAME}"
dpkg-deb --root-owner-group --build "${DEB_ROOT}" "${STAGED_DEB}" >/dev/null

# Build universal zero-root self-extracting Linux installer (.run) for Bazzite, SteamOS, Fedora,
# Arch, NixOS, openSUSE, Debian, Ubuntu, Mint, and Pop!_OS (zero sudo, zero FUSE required).
RUN_PAYLOAD_ROOT="${STAGE_TEMP}/run_payload"
install -d -m 0755 "${RUN_PAYLOAD_ROOT}/icons"
install -m 0755 "${BUILT_BIN}" "${RUN_PAYLOAD_ROOT}/${BINARY_NAME}"
for ICON_FILE in "32x32.png" "64x64.png" "128x128.png" "128x128@2x.png" "icon.png"; do
  SIZE_DIR="${ICON_SIZES[${ICON_FILE}]}"
  install -d -m 0755 "${RUN_PAYLOAD_ROOT}/icons/${SIZE_DIR}"
  install -m 0644 "${ICONS_DIR}/${ICON_FILE}" "${RUN_PAYLOAD_ROOT}/icons/${SIZE_DIR}/${BINARY_NAME}.png"
done

RUN_ARCHIVE="${STAGE_TEMP}/payload.tar.gz"
tar -C "${RUN_PAYLOAD_ROOT}" -czf "${RUN_ARCHIVE}" "${BINARY_NAME}" icons

STAGED_RUN="${STAGE_TEMP}/${RUN_FILENAME}"
cat > "${STAGED_RUN}" <<'RUN_HEADER'
#!/bin/sh
# Seaow Music — Universal Zero-Root Linux Installer (Bazzite / SteamOS / Fedora / Arch / Debian / Ubuntu)
set -eu

NO_LAUNCH=0
UNINSTALL=0
for arg in "$@"; do
  case "$arg" in
    --no-launch) NO_LAUNCH=1 ;;
    --uninstall) UNINSTALL=1 ;;
    -h|--help)
      echo "Usage: $0 [--no-launch] [--uninstall]"
      exit 0
      ;;
  esac
done

BIN_DIR="${XDG_BIN_HOME:-${HOME}/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"
BIN_PATH="${BIN_DIR}/SeaowMusic"
DESKTOP_PATH="${DATA_DIR}/applications/com.seaow.music.desktop"

if [ "${UNINSTALL}" = "1" ]; then
  if command -v pkill >/dev/null 2>&1; then
    pkill -x SeaowMusic >/dev/null 2>&1 || true
    pkill -x seaow-music >/dev/null 2>&1 || true
  fi
  rm -f "${BIN_PATH}" "${BIN_DIR}/seaow-music" "${DESKTOP_PATH}"
  for sz in 32x32 64x64 128x128 256x256 512x512; do
    rm -f "${DATA_DIR}/icons/hicolor/${sz}/apps/SeaowMusic.png"
  done
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${DATA_DIR}/applications" >/dev/null 2>&1 || true
  fi
  echo "Seaow Music removed from ${BIN_DIR}."
  exit 0
fi

if command -v pkill >/dev/null 2>&1; then
  pkill -x SeaowMusic >/dev/null 2>&1 || true
  pkill -x seaow-music >/dev/null 2>&1 || true
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf -- "${TMP_DIR}"' EXIT

PAYLOAD_LINE="$(awk '/^__SEAOW_PAYLOAD_BELOW__$/ { print NR + 1; exit 0 }' "$0")"
tail -n +"${PAYLOAD_LINE}" "$0" | tar -xz -C "${TMP_DIR}"

mkdir -p "${BIN_DIR}" "${DATA_DIR}/applications"
cp "${TMP_DIR}/SeaowMusic" "${BIN_PATH}.tmp"
chmod 0755 "${BIN_PATH}.tmp"
mv -f "${BIN_PATH}.tmp" "${BIN_PATH}"
rm -f "${BIN_DIR}/seaow-music"

for sz in 32x32 64x64 128x128 256x256 512x512; do
  if [ -f "${TMP_DIR}/icons/${sz}/SeaowMusic.png" ]; then
    mkdir -p "${DATA_DIR}/icons/hicolor/${sz}/apps"
    cp "${TMP_DIR}/icons/${sz}/SeaowMusic.png" "${DATA_DIR}/icons/hicolor/${sz}/apps/SeaowMusic.png"
    chmod 0644 "${DATA_DIR}/icons/hicolor/${sz}/apps/SeaowMusic.png"
  fi
done

cat > "${DESKTOP_PATH}" <<EOF
[Desktop Entry]
Type=Application
Name=Seaow Music
GenericName=Music Player
Comment=Single-process pure-Rust desktop music player for YouTube Music
Exec="${BIN_PATH}" %U
Icon=SeaowMusic
Terminal=false
Categories=AudioVideo;Audio;Music;Player;
Keywords=music;youtube;player;audio;
StartupWMClass=com.seaow.music
StartupNotify=true
EOF
chmod 0644 "${DESKTOP_PATH}"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${DATA_DIR}/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "${DATA_DIR}/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Seaow Music installed to ${BIN_PATH}."
if [ "${NO_LAUNCH}" = "0" ] && { [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; }; then
  nohup "${BIN_PATH}" >/dev/null 2>&1 </dev/null &
fi
exit 0
__SEAOW_PAYLOAD_BELOW__
RUN_HEADER
cat "${RUN_ARCHIVE}" >> "${STAGED_RUN}"
chmod 0755 "${STAGED_RUN}"

mkdir -p "${OUT_DIR}"
rm -f \
  "${OUT_DIR}/SeaowMusic" \
  "${OUT_DIR}/SeaowMusic.sig" \
  "${OUT_DIR}"/SeaowMusic_*_x86_64.deb \
  "${OUT_DIR}"/SeaowMusic_*_x86_64.deb.sig \
  "${OUT_DIR}"/SeaowMusic_*_x86_64.run \
  "${OUT_DIR}"/SeaowMusic_*_x86_64.run.sig \
  "${OUT_DIR}/SeaowMusicNative_latest_x86_64.deb" \
  "${OUT_DIR}/SeaowMusicNative_latest_x86_64.deb.sig" \
  "${OUT_DIR}/seaow-music-native-linux-x86_64" \
  "${OUT_DIR}/seaow-music-native-linux-x86_64.sig" \
  "${OUT_DIR}/SHA256SUMS"

install -m 0755 "${BUILT_BIN}" "${OUT_DIR}/${BINARY_NAME}"
install -m 0644 "${STAGED_DEB}" "${OUT_DIR}/${DEB_FILENAME}"
install -m 0755 "${STAGED_RUN}" "${OUT_DIR}/${RUN_FILENAME}"

SUM_FILES=("${DEB_FILENAME}" "${RUN_FILENAME}" "${BINARY_NAME}")
if [[ -n "${SEAOW_MINISIGN_KEY:-}" ]]; then
  if ! command -v minisign >/dev/null 2>&1; then
    echo "minisign CLI is required when SEAOW_MINISIGN_KEY is set." >&2
    exit 1
  fi
  for ARTIFACT in "${BINARY_NAME}" "${DEB_FILENAME}" "${RUN_FILENAME}"; do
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
