#!/usr/bin/env bash
set -euo pipefail

DISTRIBUTION="${SEAOW_ANDROID_DISTRIBUTION:-direct}"
case "${DISTRIBUTION}" in
  store|direct) ;;
  *) echo "Invalid SEAOW_ANDROID_DISTRIBUTION: ${DISTRIBUTION} (expected store or direct)" >&2; exit 2 ;;
esac

KEYSTORE_PATH="${SEAOW_ANDROID_KEYSTORE_PATH:-${HOME}/.seaow/Seaow Music/signing/seaow-music-android.jks}"
KEY_ALIAS="${SEAOW_ANDROID_KEY_ALIAS:-seaow-music}"
: "${SEAOW_ANDROID_KEYSTORE_PASS:?SEAOW_ANDROID_KEYSTORE_PASS must be set in environment (no hardcoded keystore secrets)}"
: "${SEAOW_ANDROID_KEY_PASS:?SEAOW_ANDROID_KEY_PASS must be set in environment (no hardcoded key secrets)}"

if [[ ! -f "${KEYSTORE_PATH}" ]]; then
  echo "ERROR: Android release keystore not found at ${KEYSTORE_PATH}" >&2
  exit 1
fi

SRC_TARBALL="${SEAOW_ANDROID_SRC_TARBALL:?SEAOW_ANDROID_SRC_TARBALL must point to the source archive}"
OUT_DIR="${SEAOW_ANDROID_OUT_DIR:-$(pwd)/out/${DISTRIBUTION}}"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf -- "${WORK_DIR}"' EXIT

mkdir -p "${OUT_DIR}"
tar -xzf "${SRC_TARBALL}" -C "${WORK_DIR}"

sed -i 's/pnpm --dir ..\/web build/true/g' "${WORK_DIR}/apps/desktop/shell/tauri.conf.json"
sed -i 's/"createUpdaterArtifacts": true/"createUpdaterArtifacts": false/g' "${WORK_DIR}/apps/desktop/shell/tauri.conf.json"
sed -i 's/"resources": { "playback\/\*": ".\/" }/"resources": []/g' "${WORK_DIR}/apps/desktop/shell/tauri.conf.json"

docker run --rm \
  -v "${WORK_DIR}:/work" \
  -v "${OUT_DIR}:/out" \
  -v "$(dirname "${KEYSTORE_PATH}"):/keystore:ro" \
  -v seaow_linux_cargo_registry:/root/.cargo/registry \
  -v seaow_linux_cargo_git:/root/.cargo/git \
  -v seaow_android_target_cache:/work/target \
  -v seaow_android_gradle_cache:/root/.gradle \
  -e "SEAOW_ANDROID_DISTRIBUTION=${DISTRIBUTION}" \
  -e "SEAOW_ANDROID_KEYSTORE_FILE=/keystore/$(basename "${KEYSTORE_PATH}")" \
  -e "SEAOW_ANDROID_KEY_ALIAS=${KEY_ALIAS}" \
  -e "SEAOW_ANDROID_KEYSTORE_PASS=${SEAOW_ANDROID_KEYSTORE_PASS}" \
  -e "SEAOW_ANDROID_KEY_PASS=${SEAOW_ANDROID_KEY_PASS}" \
  -w /work/apps/desktop/shell \
  seaow-android-builder:latest bash -c '
    set -euo pipefail
    rustup target add aarch64-linux-android x86_64-linux-android
    export RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
    export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"

    if [[ ! -d /work/apps/desktop/shell/gen/android ]]; then
      cargo tauri android init --ci
    fi

    # Install base manifest + distribution flavor overlay (store omits sideload permissions; direct enables them).
    cp -f /work/apps/android/app/src/main/AndroidManifest.xml /work/apps/desktop/shell/gen/android/app/src/main/AndroidManifest.xml
    mkdir -p /work/apps/desktop/shell/gen/android/app/src/release
    cp -f "/work/apps/android/app/src/${SEAOW_ANDROID_DISTRIBUTION}/AndroidManifest.xml" /work/apps/desktop/shell/gen/android/app/src/release/AndroidManifest.xml

    mkdir -p /work/apps/desktop/shell/gen/android/app/src/main/java/com/seaow/music
    cp -f /work/apps/android/app/src/main/kotlin/com/seaow/music/*.kt /work/apps/desktop/shell/gen/android/app/src/main/java/com/seaow/music/
    if [[ -d /work/apps/android/app/src/main/res && -d /work/apps/desktop/shell/gen/android/app/src/main/res ]]; then
      cp -rf /work/apps/android/app/src/main/res/* /work/apps/desktop/shell/gen/android/app/src/main/res/
    fi

    # Replace default purple status bar in generated Android themes.xml with Seaow Nocturne (#07070B)
    find /work/apps/desktop/shell/gen/android/app/src/main/res -name "themes.xml" -o -name "colors.xml" | while read -r f; do
      sed -i "s/#3700B3/#07070B/gi; s/#6200EE/#07070B/gi; s/#BB86FC/#07070B/gi" "$f" || true
    done

    # Force relink of seaow-music crate with 16 KB max-page-size
    cargo clean -p seaow-music --target aarch64-linux-android || true
    cargo clean -p seaow-music --target x86_64-linux-android || true

    BUILD_FLAG="--apk"
    if [[ "${SEAOW_ANDROID_DISTRIBUTION}" == "store" ]]; then
      BUILD_FLAG="--aab"
    fi
    cargo tauri android build ${BUILD_FLAG} --apk --target aarch64 --target x86_64 --config /work/apps/desktop/shell/tauri.android.conf.json

    RAW_APK="$(find /work/apps/desktop/shell/gen/android/app/build/outputs/apk -name "*.apk" | head -n 1)"
    if [[ -z "${RAW_APK}" ]]; then
      echo "ERROR: No APK found after build!" >&2
      exit 1
    fi

    ZIPALIGNED="$(mktemp /tmp/seaow-music-aligned-XXXXXX.apk)"
    trap "rm -f -- \"${ZIPALIGNED}\"" EXIT
    rm -f /out/SeaowMusic_latest_arm64.apk /out/seaow-music-android-arm64.apk
    zipalign -p -f 4 "${RAW_APK}" "${ZIPALIGNED}"
    apksigner sign \
      --ks "${SEAOW_ANDROID_KEYSTORE_FILE}" \
      --ks-key-alias "${SEAOW_ANDROID_KEY_ALIAS}" \
      --ks-pass env:SEAOW_ANDROID_KEYSTORE_PASS \
      --key-pass env:SEAOW_ANDROID_KEY_PASS \
      --out /out/SeaowMusic_latest_arm64.apk \
      "${ZIPALIGNED}"
    cp -f /out/SeaowMusic_latest_arm64.apk /out/seaow-music-android-arm64.apk
    apksigner verify -v /out/SeaowMusic_latest_arm64.apk

    if [[ "${SEAOW_ANDROID_DISTRIBUTION}" == "store" ]]; then
      RAW_AAB="$(find /work/apps/desktop/shell/gen/android/app/build/outputs/bundle -name "*.aab" | head -n 1 || true)"
      if [[ -n "${RAW_AAB}" ]]; then
        cp -f "${RAW_AAB}" /out/SeaowMusic_store_release.aab
      fi
    fi
    ls -lh /out/
  '
