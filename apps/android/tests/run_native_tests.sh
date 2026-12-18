#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ANDROID_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
SOURCE_ROOT="$ANDROID_ROOT/app/src/main/kotlin/com/seaow/music"
OUT_DIR="${SEAOW_KOTLIN_TEST_OUT:-$HOME/.cache/seaow-kotlin-tests}"
mkdir -p "$OUT_DIR/classes"

JUNIT_JAR="$OUT_DIR/junit-4.13.2.jar"
HAMCREST_JAR="$OUT_DIR/hamcrest-core-1.3.jar"

if [[ ! -f "$JUNIT_JAR" ]]; then
  curl -fsSL --proto '=https' --tlsv1.2 \
    -o "$JUNIT_JAR" \
    "https://repo.maven.apache.org/maven2/junit/junit/4.13.2/junit-4.13.2.jar"
fi

if [[ ! -f "$HAMCREST_JAR" ]]; then
  curl -fsSL --proto '=https' --tlsv1.2 \
    -o "$HAMCREST_JAR" \
    "https://repo.maven.apache.org/maven2/org/hamcrest/hamcrest-core/1.3/hamcrest-core-1.3.jar"
fi

kotlinc -classpath "$JUNIT_JAR" -d "$OUT_DIR/classes" \
  "$SOURCE_ROOT/AndroidUpdatePolicy.kt" \
  "$SOURCE_ROOT/AndroidSecurityPolicy.kt" \
  "$SOURCE_ROOT/AndroidAuthPolicy.kt" \
  "$SOURCE_ROOT/AndroidArtworkPolicy.kt" \
  "$SOURCE_ROOT/AndroidStoragePaths.kt" \
  "$SOURCE_ROOT/AndroidDistributionPolicy.kt" \
  "$SOURCE_ROOT/AndroidMediaPolicy.kt" \
  "$SCRIPT_DIR/AndroidUpdatePolicyTest.kt" \
  "$SCRIPT_DIR/AndroidSecurityPolicyTest.kt" \
  "$SCRIPT_DIR/AndroidAuthPolicyTest.kt" \
  "$SCRIPT_DIR/AndroidArtworkPolicyTest.kt" \
  "$SCRIPT_DIR/AndroidStoragePathsTest.kt" \
  "$SCRIPT_DIR/AndroidDistributionPolicyTest.kt" \
  "$SCRIPT_DIR/AndroidMediaPolicyTest.kt"

KOTLIN_STDLIB="$(dirname "$(readlink -f "$(command -v kotlinc)")")/../lib/kotlin-stdlib.jar"
java -cp "$OUT_DIR/classes:$KOTLIN_STDLIB:$JUNIT_JAR:$HAMCREST_JAR" \
  org.junit.runner.JUnitCore \
  com.seaow.music.AndroidUpdatePolicyTest \
  com.seaow.music.AndroidSecurityPolicyTest \
  com.seaow.music.AndroidAuthPolicyTest \
  com.seaow.music.AndroidArtworkPolicyTest \
  com.seaow.music.AndroidStoragePathsTest \
  com.seaow.music.AndroidDistributionPolicyTest \
  com.seaow.music.AndroidMediaPolicyTest
