#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$SDK/ndk/28.2.13676358}"
if ! command -v cmake >/dev/null; then
  SDK_CMAKE="$(ls -d "$SDK"/cmake/*/bin 2>/dev/null | tail -n 1 || true)"
  [[ -n "$SDK_CMAKE" ]] && export PATH="$SDK_CMAKE:$PATH"
fi

ABI="arm64-v8a"
TARGET="aarch64-linux-android"
APP="$ROOT/android/gradle/app/src/main"
OUT_JNI="$APP/jniLibs/$ABI"
FEATURES="${ORRYN_FEATURES-llm}"
export GGML_CPU_ARM_ARCH="${GGML_CPU_ARM_ARCH-armv8.2-a+dotprod+fp16}"

echo "==> building the native library ($ABI, features: ${FEATURES:-none})"
cargo ndk -t "$ABI" -P 31 build --lib --release --locked --no-default-features --features "$FEATURES"

echo "==> collecting native libraries"
rm -rf "$OUT_JNI"
mkdir -p "$OUT_JNI"
cp "${CARGO_TARGET_DIR:-$ROOT/target}/$TARGET/release/liborryn.so" "$OUT_JNI/"
CXX_SHARED="$(ls "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so | head -n 1)"
cp "$CXX_SHARED" "$OUT_JNI/"
for LIB in libsherpa-onnx-c-api.so libonnxruntime.so; do
  FOUND="$(find "${CARGO_TARGET_DIR:-$ROOT/target}/$TARGET/release" -name "$LIB" | head -n 1)"
  [[ -n "$FOUND" ]] || { echo "error: $LIB is missing from the build" >&2; exit 1; }
  cp "$FOUND" "$OUT_JNI/"
done

echo "==> copying the Rune Android host"
RUNE_MANIFEST="$(cargo metadata --format-version 1 --filter-platform "$TARGET" |
  python3 -c 'import json,sys; print(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"] == "rune"))')"
rm -rf "$APP/java/dev/rune"
mkdir -p "$APP/java/dev/rune"
cp "$(dirname "$RUNE_MANIFEST")"/android/src/main/java/dev/rune/*.kt "$APP/java/dev/rune/"

ls -lh "$OUT_JNI"
echo "Done. Now run: (cd android/gradle && ./gradlew installDebug)"
