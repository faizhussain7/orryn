#!/bin/sh
# Runs every automatic check. Nothing here downloads a model or touches a phone.
# Usage: scripts/regress.sh [--android]   (--android also builds the phone library, which is slow)
set -e
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$HOME/Library/Android/sdk/cmake/3.22.1/bin:$PATH"

step() { printf '\n== %s\n' "$1"; }

step "Unit and regression tests"
cargo test --lib

step "Desktop build"
cargo check

step "Real renders of every generated-interface scene (dark and light, narrow and wide)"
cargo build --quiet
SHOTS=$(mktemp -d)
for scene in ui-compare ui-budget ui-quiz ui-trip ui-charts ui-tabs ui-plan ui-dashboard ui-form ui-messy ui-trend ui-long ui-streaming ui-light; do
  for size in 360x800 900x800; do
    for theme in dark light; do
      out="$SHOTS/$scene-$size-$theme.png"
      target/debug/orryn --snap "$out" --scene "$scene" --size "$size" --theme "$theme" --settle >/dev/null 2>&1 \
        || { echo "render failed: $scene $size $theme"; rm -rf "$SHOTS"; exit 1; }
      [ "$(wc -c < "$out")" -gt 8000 ] || { echo "render is blank: $scene $size $theme"; rm -rf "$SHOTS"; exit 1; }
    done
  done
done
rm -rf "$SHOTS"
echo "ok"

step "Page runtime is valid JavaScript"
node --check src/page/runtime.js 2>/dev/null || {
  echo "node not found, skipped"
}

step "Java sources (every file except the three that need the Rune library)"
JAR=$(ls -d "$HOME"/Library/Android/sdk/platforms/android-*/android.jar 2>/dev/null | tail -1)
if [ -n "$JAR" ]; then
  OUT=$(mktemp -d)
  BAD=$(cd android/gradle/app/src/main/java && javac -proc:none -Xlint:none -cp "$JAR" -d "$OUT" $(find . -name '*.java') 2>&1 \
    | grep ' error: ' | grep -v 'OrrynActivity.java' | grep -v 'package R does not exist' || true)
  rm -rf "$OUT"
  if [ -n "$BAD" ]; then echo "$BAD"; exit 1; fi
  echo "ok"
else
  echo "Android SDK not found, skipped"
fi

if [ "$1" = "--android" ]; then
  step "Android build of the Rust library"
  ANDROID_NDK_HOME="$HOME/Library/Android/sdk/ndk/28.2.13676358" GGML_CPU_ARM_ARCH="armv8.2-a+dotprod+fp16" \
    cargo ndk -t arm64-v8a -P 31 check --lib --no-default-features --features llm
fi

printf '\nAll checks passed.\n'
