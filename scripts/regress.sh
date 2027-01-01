#!/bin/sh
set -e
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$HOME/Library/Android/sdk/cmake/3.22.1/bin:$PATH"

step() { printf '\n== %s\n' "$1"; }

step "Unit and regression tests"
cargo test --lib

step "Desktop build"
cargo check

step "Real renders of the main screens and every generated-interface scene (dark and light, narrow and wide)"
cargo build --quiet
SHOTS=$(mktemp -d)
export SHOTS
for scene in home input-more input-light input-slash input-files shares share-fill input-set home-setup home-first home-again home-again-light home-largest chats chat-options project project-empty project-new project-home chat-edit chat-versions chat-branch chat-largest compare compare-answers compare-pick photo-ready photo-file photo-blind photo-chat photo-model set-personalize set-personalize-light set-personalize-none set-person photo-open home-me chat-my-photo set-paper-new set-paper-reading paper-open nudge nudge-light nudge-cloud set-alerts set-updates set-backup set-backup-file palette-meaning palette-offer translate notes-start notes notes-strip set-routines set-routine-new set-routine-change set-cloud set-cloud-key set-cloud-door set-cloud-sign-in set-cloud-open set-cloud-think set-cloud-plan set-devices set-devices-none set-devices-phone set-devices-new set-devices-code set-devices-find set-devices-lost devices-pick cloud-pick cloud-ask chat-choices chat-plan-first chat-changed chat-trial bench bench-empty notebook set-rules set-mcp set-mcp-open set-mcp-sign-in set-mcp-client set-mcp-program set-mcp-found set-skills set-skill-limits set-skill-write set-skill-add set-bundle set-bundle-make set-helpers chat-helper chat-page chat-page-open chat-page-yours chat-page-done chat-app chat-found chat-lesson chat-steer chat-steered chat-trouble set-activity set-voice voice voice-pair models models-new models-saved models-nothing palette-find panel panel-idle panel-watch panel-ask panel-type panel-pair panel-fills ui-compare ui-budget ui-quiz ui-quiz-done ui-timer ui-trip ui-charts ui-tabs ui-plan ui-dashboard ui-form ui-messy ui-trend ui-long ui-files ui-streaming ui-light work work-ask work-note work-yours work-lost work-done work-undo work-small; do
  for size in 360x800 900x800; do
    echo "$scene $size"
  done
done | xargs -P 4 -L 1 sh -c '
  for theme in dark light; do
    out="$SHOTS/$0-$1-$theme.png"
    target/debug/orryn --snap "$out" --scene "$0" --size "$1" --theme "$theme" --settle >/dev/null 2>&1 \
      || { echo "render failed: $0 $1 $theme"; exit 1; }
    [ "$(wc -c < "$out")" -gt 8000 ] || { echo "render is blank: $0 $1 $theme"; exit 1; }
  done
  case "$0" in
    *-light) ;;
    *) ! cmp -s "$SHOTS/$0-$1-dark.png" "$SHOTS/$0-$1-light.png" || { echo "both themes look the same: $0 $1"; exit 1; } ;;
  esac
' || { rm -rf "$SHOTS"; exit 1; }
rm -rf "$SHOTS"
echo "ok"

step "Page scripts are valid JavaScript"
if command -v node >/dev/null; then
  node --check src/page/runtime.js
  SCRIPTS=$(mktemp -d)
  (
    cd src/browse/page
    { echo '(request => {'; cat watch.js; echo 'const kept = window.__orryn;'; cat read.js sections.js reach.js jobs.js acts.js; echo '})'; } > "$SCRIPTS/page.js"
  )
  node --check "$SCRIPTS/page.js" && node --check src/browse/page/guard.js && node --check src/browse/page/part.js
  rm -rf "$SCRIPTS"
  echo "ok"
else
  echo "node not found, skipped"
fi

step "Java sources (every file except those that need the Rune library, the scan reader or AndroidX)"
JAR=$(ls -d "$HOME"/Library/Android/sdk/platforms/android-*/android.jar 2>/dev/null | tail -1)
if [ -n "$JAR" ]; then
  OUT=$(mktemp -d)
  BAD=$(cd android/gradle/app/src/main/java && javac -proc:none -Xlint:none -cp "$JAR" -d "$OUT" $(find . -name '*.java') 2>&1 \
    | grep ' error: ' | grep -v -e 'OrrynActivity.java' -e 'OrrynScans.java' -e 'OrrynWebParts.java' | grep -v 'package R does not exist' || true)
  rm -rf "$OUT"
  if [ -n "$BAD" ]; then echo "$BAD"; exit 1; fi
  echo "ok"
else
  echo "Android SDK not found, skipped"
fi

for part in "$@"; do
  case "$part" in
    --android)
      step "Android build of the Rust library"
      ANDROID_NDK_HOME="$HOME/Library/Android/sdk/ndk/28.2.13676358" GGML_CPU_ARM_ARCH="armv8.2-a+dotprod+fp16" \
        cargo ndk -t arm64-v8a -P 31 check --lib --no-default-features --features llm

      step "The shrunk Android app keeps what it needs to read scans"
      (cd android/gradle && ANDROID_HOME="$HOME/Library/Android/sdk" ./gradlew --no-daemon -q :app:minifyReleaseWithR8)
      echo "ok"
      ;;
    --talk)
      step "Whole spoken talks with the real ears and voice (needs the voice files)"
      cargo test --lib -- --ignored --test-threads 1 a_talk_goes_on the_name_is_heard what_is_said_right_after
      ;;
    --model=*)
      step "A real model picks tools, answers and draws cards (needs an installed model file)"
      ORRYN_MODEL="${part#--model=}" cargo test --lib -- --ignored --nocapture a_real_model
      ;;
  esac
done

printf '\nAll checks passed.\n'
