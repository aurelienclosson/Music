#!/bin/sh
# ==============================================================================
# Seaow Music — Universal Linux Installer (V1 1.0.0)
# Usage: curl -fsSL https://cdn.seaow.com/install.sh | sh
# (Legacy alias: https://music.seaow.com/install.sh)
# Supports: Ubuntu, Debian, Linux Mint, Pop!_OS, Arch Linux, Manjaro,
#           EndeavourOS, CachyOS, Fedora, Nobara, RHEL, openSUSE, and generic x86_64
# ==============================================================================
set -eu

BASE_URL="https://cdn.seaow.com/updates/release"
DEB_URL="${BASE_URL}/SeaowMusic_latest_x86_64.deb"
RPM_URL="${BASE_URL}/SeaowMusic_latest_x86_64.rpm"
CHECKSUMS_URL="${BASE_URL}/SHA256SUMS.txt"

printf "\033[1;35m==> Seaow Music Installer for Linux\033[0m\n"

OS="$(uname -s)"
ARCH="$(uname -m)"

if [ "$OS" != "Linux" ]; then
  printf "\033[1;31mError:\033[0m This installer is for Linux only (detected: %s).\n" "$OS" >&2
  exit 1
fi

if [ "$ARCH" != "x86_64" ] && [ "$ARCH" != "amd64" ]; then
  printf "\033[1;31mError:\033[0m Seaow Music for Linux currently requires x86_64 / amd64 (detected: %s).\n" "$ARCH" >&2
  exit 1
fi

run_priv() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  elif command -v sudo >/dev/null 2>&1; then
    sudo "$@"
  elif command -v doas >/dev/null 2>&1; then
    doas "$@"
  else
    printf "\033[1;31mError:\033[0m Root privileges (sudo or doas) are required to install system packages.\n" >&2
    exit 1
  fi
}

fetch() {
  url="$1"
  dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --proto '=https' --tlsv1.2 --retry 2 --connect-timeout 15 --max-time 300 "$url" -o "$dest"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$dest" --https-only --secure-protocol=TLSv1_2 --timeout=30 "$url"
  else
    printf "\033[1;31mError:\033[0m Neither curl nor wget was found.\n" >&2
    exit 1
  fi
}

verify_sha256_if_available() {
  artifact="$1"
  artifact_name="$2"
  sums_file="${TMP_DIR}/SHA256SUMS.txt"
  if ! command -v sha256sum >/dev/null 2>&1; then
    return 0
  fi
  if fetch "$CHECKSUMS_URL" "$sums_file" 2>/dev/null; then
    expected="$(awk -v name="$artifact_name" '$2 == name { print tolower($1); exit }' "$sums_file")"
    if [ -n "$expected" ]; then
      actual="$(sha256sum "$artifact" | awk '{ print tolower($1) }')"
      if [ "$actual" != "$expected" ]; then
        printf "\033[1;31mError:\033[0m SHA-256 verification failed for %s.\n" "$artifact_name" >&2
        exit 1
      fi
      printf "==> Verified SHA-256 checksum for %s\n" "$artifact_name"
    fi
  fi
}

TMP_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

if command -v apt-get >/dev/null 2>&1 && command -v dpkg >/dev/null 2>&1; then
  printf "==> Detected Debian/Ubuntu-based distribution (apt)\n"
  printf "==> Downloading Seaow Music package (.deb)...\n"
  fetch "$DEB_URL" "${TMP_DIR}/seaow-music.deb"
  verify_sha256_if_available "${TMP_DIR}/seaow-music.deb" "SeaowMusic_latest_x86_64.deb"
  printf "==> Installing Seaow Music and system dependencies...\n"
  run_priv apt-get update -qq || true
  run_priv env DEBIAN_FRONTEND=noninteractive apt-get install -y "${TMP_DIR}/seaow-music.deb"

elif command -v pacman >/dev/null 2>&1; then
  printf "==> Detected Arch Linux-based distribution (pacman)\n"
  printf "==> Installing runtime dependencies via pacman...\n"
  run_priv pacman -S --needed --noconfirm \
    webkit2gtk-4.1 \
    gtk3 \
    mpv \
    yt-dlp \
    deno \
    libayatana-appindicator \
    hicolor-icon-theme
  printf "==> Downloading Seaow Music package...\n"
  fetch "$DEB_URL" "${TMP_DIR}/seaow-music.deb"
  verify_sha256_if_available "${TMP_DIR}/seaow-music.deb" "SeaowMusic_latest_x86_64.deb"
  cd "$TMP_DIR"
  if command -v bsdtar >/dev/null 2>&1; then
    bsdtar -xf "${TMP_DIR}/seaow-music.deb"
    run_priv bsdtar -xf "${TMP_DIR}"/data.tar.* -C /
  else
    ar x "${TMP_DIR}/seaow-music.deb"
    run_priv tar -xf "${TMP_DIR}"/data.tar.* -C /
  fi
  run_priv gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor 2>/dev/null || true
  run_priv update-desktop-database -q /usr/share/applications 2>/dev/null || true

elif command -v dnf >/dev/null 2>&1; then
  printf "==> Detected Fedora/RHEL-based distribution (dnf)\n"
  printf "==> Downloading Seaow Music package (.rpm)...\n"
  fetch "$RPM_URL" "${TMP_DIR}/seaow-music.rpm"
  verify_sha256_if_available "${TMP_DIR}/seaow-music.rpm" "SeaowMusic_latest_x86_64.rpm"
  printf "==> Installing Seaow Music and system dependencies...\n"
  run_priv dnf install -y "${TMP_DIR}/seaow-music.rpm"

elif command -v zypper >/dev/null 2>&1; then
  printf "==> Detected openSUSE distribution (zypper)\n"
  printf "==> Downloading Seaow Music package (.rpm)...\n"
  fetch "$RPM_URL" "${TMP_DIR}/seaow-music.rpm"
  verify_sha256_if_available "${TMP_DIR}/seaow-music.rpm" "SeaowMusic_latest_x86_64.rpm"
  printf "==> Installing Seaow Music and system dependencies...\n"
  run_priv zypper --non-interactive install "${TMP_DIR}/seaow-music.rpm"

else
  printf "==> Installing Seaow Music into ~/.local (generic Linux layout)...\n"
  fetch "$DEB_URL" "${TMP_DIR}/seaow-music.deb"
  verify_sha256_if_available "${TMP_DIR}/seaow-music.deb" "SeaowMusic_latest_x86_64.deb"
  mkdir -p "${TMP_DIR}/extract"
  cd "${TMP_DIR}/extract"
  ar x "${TMP_DIR}/seaow-music.deb"
  tar -xf "${TMP_DIR}/extract"/data.tar.*
  mkdir -p "${HOME}/.local/bin" "${HOME}/.local/lib" "${HOME}/.local/share/applications" "${HOME}/.local/share/icons/hicolor"
  cp -f usr/bin/seaow-music "${HOME}/.local/bin/seaow-music"
  chmod 0755 "${HOME}/.local/bin/seaow-music"
  if [ -d "usr/lib/Seaow Music" ]; then
    rm -rf "${HOME}/.local/lib/Seaow Music"
    cp -rf "usr/lib/Seaow Music" "${HOME}/.local/lib/Seaow Music"
  fi
  if [ -d usr/share/icons/hicolor ]; then
    cp -rf usr/share/icons/hicolor/* "${HOME}/.local/share/icons/hicolor/"
  fi
  if [ -d usr/share/applications ]; then
    for f in usr/share/applications/*.desktop; do
      [ -f "$f" ] || continue
      sed "s|Exec=seaow-music|Exec=${HOME}/.local/bin/seaow-music|g" "$f" > "${HOME}/.local/share/applications/$(basename "$f")"
    done
  fi
fi

printf "\n\033[1;32m✓ Seaow Music has been installed successfully!\033[0m\n"
printf "  Launch it from your application menu or by running: \033[1mseaow-music\033[0m\n"
