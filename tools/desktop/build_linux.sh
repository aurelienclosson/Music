#!/usr/bin/env bash
# ==============================================================================
# Seaow Music — Linux Multi-Distro Build & Packaging Script
# Targets:
#   - Ubuntu / Debian / Mint / Pop!_OS (.deb)
#   - Fedora / RHEL / openSUSE (.rpm)
#   - Universal Linux (.AppImage)
# Arch Linux packaging is maintained separately in apps/desktop/assets/linux/arch/.
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"
PLAYBACK_DIR="${ROOT_DIR}/apps/desktop/shell/playback"
CHANNEL=""
NO_BUMP=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --channel)
      [[ $# -ge 2 ]] || { echo "--channel requires ptb, canary or release" >&2; exit 2; }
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
CHANNEL="${CHANNEL:-ptb}"
case "${CHANNEL}" in
  ptb|canary|release) ;;
  *) echo "Invalid channel: ${CHANNEL} (expected ptb, canary or release)" >&2; exit 2 ;;
esac
# --no-bump is accepted explicitly; build_linux.sh never mutates source versions.
: "${NO_BUMP}"
OUT_DIR="${ROOT_DIR}/apps/desktop/assets/linux/out/${CHANNEL}"
INSTALL_DEPS="${INSTALL_DEPS:-0}"
if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "This build script requires Linux x86_64." >&2
  exit 1
fi

echo "==> Building Seaow Music for Linux (channel: ${CHANNEL})"

DISCORD_ENV="${HOME}/.seaow/Seaow Music/signing/discord.env"
if [[ -z "${SEAOW_DISCORD_APP_ID:-}" && -f "${DISCORD_ENV}" ]]; then
  set -a
  # shellcheck disable=SC1090
  source "${DISCORD_ENV}"
  set +a
fi

if [[ "${INSTALL_DEPS}" == "1" ]]; then
  echo "==> Installing Linux build dependencies..."
  if command -v apt-get >/dev/null 2>&1; then
    sudo apt-get update
    sudo apt-get install -y \
      libwebkit2gtk-4.1-dev \
      build-essential \
      curl \
      wget \
      file \
      unzip \
      libxdo-dev \
      libssl-dev \
      libayatana-appindicator3-dev \
      librsvg2-dev \
      libmpv-dev \
      patchelf \
      rpm
  elif command -v pacman >/dev/null 2>&1; then
    sudo pacman -S --needed --noconfirm \
      webkit2gtk-4.1 \
      base-devel \
      curl \
      wget \
      file \
      unzip \
      openssl \
      appmenu-gtk-module \
      libappindicator-gtk3 \
      librsvg \
      mpv
  elif command -v dnf >/dev/null 2>&1; then
    sudo dnf install -y \
      webkit2gtk4.1-devel \
      openssl-devel \
      curl \
      wget \
      file \
      unzip \
      libappindicator-gtk3-devel \
      librsvg2-devel \
      mpv-libs-devel \
      rpm-build
  fi
fi

# Download into a temporary directory so a failed transfer is never reused.
BUILD_TEMP="$(mktemp -d)"
trap 'rm -rf -- "${BUILD_TEMP}"' EXIT

# 1. Fetch standalone Linux x86_64 yt-dlp and deno into apps/desktop/shell/playback/
mkdir -p "${PLAYBACK_DIR}"
if [[ ! -f "${PLAYBACK_DIR}/yt-dlp" ]]; then
  echo "==> Downloading latest yt-dlp (linux_x86_64)..."
  curl -fsSL "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux" -o "${BUILD_TEMP}/yt-dlp"
  mv "${BUILD_TEMP}/yt-dlp" "${PLAYBACK_DIR}/yt-dlp"
fi

if [[ ! -f "${PLAYBACK_DIR}/deno" ]]; then
  echo "==> Downloading latest deno (linux_x86_64)..."
  curl -fsSL "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip" -o "${BUILD_TEMP}/deno.zip"
  if command -v unzip >/dev/null 2>&1; then
    unzip -q "${BUILD_TEMP}/deno.zip" -d "${BUILD_TEMP}"
  else
    python3 -m zipfile -e "${BUILD_TEMP}/deno.zip" "${BUILD_TEMP}"
  fi
  mv "${BUILD_TEMP}/deno" "${PLAYBACK_DIR}/deno"
fi
# A checkout or reused dependency can lose its executable bit even when no download is needed.
chmod 0755 "${PLAYBACK_DIR}/yt-dlp" "${PLAYBACK_DIR}/deno"

# 2. Build Frontend & Tauri Bundles (.deb, .rpm, .AppImage)
cd "${ROOT_DIR}"
pnpm --dir "${ROOT_DIR}/apps/desktop/web" install --frozen-lockfile
TAURI="${ROOT_DIR}/apps/desktop/web/node_modules/.bin/tauri"

BUNDLES="${BUNDLES:-deb,rpm,appimage}"
BINARY_NAME="seaow-music"
if [[ "${CHANNEL}" != "release" ]]; then
  BINARY_NAME="seaow-music-${CHANNEL}"
fi
# Freeze the base + Linux + channel configuration without rewriting any source config.
# Tauri uses RFC 7396: null removes inherited resource keys instead of leaving the Windows glob.
CONFIG_SNAPSHOT="$(node --input-type=module - "${ROOT_DIR}" "${CHANNEL}" <<'NODE'
import fs from 'node:fs';
import path from 'node:path';
import { randomUUID } from 'node:crypto';
const [root, channel] = process.argv.slice(2);
const isObject = (value) => value !== null && typeof value === 'object' && !Array.isArray(value);
function merge(base, patch) {
  if (!isObject(patch)) return structuredClone(patch);
  const result = isObject(base) ? structuredClone(base) : {};
  for (const [key, value] of Object.entries(patch)) {
    if (value === null) delete result[key];
    else result[key] = merge(result[key], value);
  }
  return result;
}
const read = (name) => JSON.parse(fs.readFileSync(path.join(root, 'apps', 'desktop', 'shell', name), 'utf8'));
let config = merge(read('tauri.conf.json'), read('tauri.linux.conf.json'));
if (channel !== 'release') config = merge(config, read(`tauri.${channel}.conf.json`));
const expectedResources = { 'playback/yt-dlp': 'yt-dlp', 'playback/deno': 'deno' };
const resources = config.bundle?.resources;
if (!isObject(resources) || Object.keys(resources).length !== Object.keys(expectedResources).length ||
    Object.entries(expectedResources).some(([source, destination]) => resources[source] !== destination)) {
  throw new Error('Linux resources must contain only the explicit yt-dlp and deno mappings.');
}
config.build.beforeBuildCommand = { script: 'pnpm build', cwd: path.join(root, 'apps', 'desktop', 'web') };
// Direct binary updates are signed separately; installer archives are not used.
config.bundle.createUpdaterArtifacts = false;
const directory = path.join(root, 'target', 'config');
fs.mkdirSync(directory, { recursive: true });
const snapshot = path.join(directory, `desktop-linux-${channel}-${config.version}-${randomUUID()}.json`);
fs.writeFileSync(snapshot, JSON.stringify(config, null, 2) + '\n', { encoding: 'utf8', flag: 'wx' });
process.stdout.write(snapshot);
NODE
)"
echo "Build configuration snapshot: ${CONFIG_SNAPSHOT}"
BUILD_ARGS=(build --ci --bundles "${BUNDLES}" --config "${CONFIG_SNAPSHOT}")
touch "${BUILD_TEMP}/build-start"
(cd "${ROOT_DIR}/apps/desktop/shell" && "${TAURI}" "${BUILD_ARGS[@]}")

# 3. Collect outputs into apps/desktop/assets/linux/out/
mkdir -p "${OUT_DIR}"
BUNDLE_DIR="${ROOT_DIR}/target/release/bundle"
if [[ ! -d "${BUNDLE_DIR}" ]]; then
  BUNDLE_DIR="${ROOT_DIR}/apps/desktop/shell/target/release/bundle"
fi

IFS=',' read -ra RAW_FORMAT_LIST <<< "${BUNDLES}"
for RAW_FORMAT in "${RAW_FORMAT_LIST[@]}"; do
  FORMAT="${RAW_FORMAT//[[:space:]]/}"
  [[ -n "${FORMAT}" ]] || continue
  case "${FORMAT}" in
    deb) EXTENSION="deb" ;;
    rpm) EXTENSION="rpm" ;;
    appimage) EXTENSION="AppImage" ;;
    *)
      echo "Invalid bundle format in BUNDLES: ${FORMAT} (expected deb, rpm, appimage)" >&2
      exit 2
      ;;
  esac
  mapfile -d '' PACKAGES < <(find "${BUNDLE_DIR}/${FORMAT}" -maxdepth 1 -type f -name "*.${EXTENSION}" -newer "${BUILD_TEMP}/build-start" -print0 2>/dev/null || true)
  if [[ "${#PACKAGES[@]}" != "1" ]]; then
    echo "Expected one newly built ${FORMAT} package; found ${#PACKAGES[@]}." >&2
    exit 1
  fi
  cp -f "${PACKAGES[0]}" "${OUT_DIR}/SeaowMusic_latest_x86_64.${EXTENSION}"
done

# Copy standalone binary for direct shadow updates on Linux
cp -f "$(dirname "${BUNDLE_DIR}")/${BINARY_NAME}" "${OUT_DIR}/seaow-music-linux-x86_64"
chmod 0755 "${OUT_DIR}/seaow-music-linux-x86_64"
# Never keep a signature for the previous binary when rebuilding unsigned.
rm -f "${OUT_DIR}/seaow-music-linux-x86_64.sig"
SIGNING_KEY="${TAURI_SIGNING_PRIVATE_KEY_PATH:-${HOME}/.seaow/Seaow Music/signing/seaow-music.key}"
if [[ -f "${SIGNING_KEY}" ]]; then
  MINISIGN_ENV="${HOME}/.seaow/Seaow Music/signing/minisign-desktop.env"
  if [[ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" && -f "${MINISIGN_ENV}" ]]; then
    set -a
    # shellcheck disable=SC1090
    source "${MINISIGN_ENV}"
    set +a
  fi
  if [[ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ]]; then
    echo "TAURI_SIGNING_PRIVATE_KEY_PASSWORD must be set when signing with ${SIGNING_KEY}." >&2
    exit 1
  fi
  # Reads TAURI_SIGNING_PRIVATE_KEY_PASSWORD from environment (never passed on CLI).
  env -u TAURI_SIGNING_PRIVATE_KEY "${TAURI}" signer sign -f "${SIGNING_KEY}" "${OUT_DIR}/seaow-music-linux-x86_64"
  if [[ ! -s "${OUT_DIR}/seaow-music-linux-x86_64.sig" ]]; then
    echo "Expected non-empty signature file: ${OUT_DIR}/seaow-music-linux-x86_64.sig" >&2
    exit 1
  fi
fi

echo "==> Linux packages ready in ${OUT_DIR}:"
ls -lh "${OUT_DIR}"
