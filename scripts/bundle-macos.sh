#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
APP="$ROOT/dist/Orryn.app"

TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-13.0}"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/build"
export CXXFLAGS="${CXXFLAGS:-} -ffile-prefix-map=$HOME=/build"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build -C link-arg=$(xcrun clang --print-file-name=libclang_rt.osx.a)"
cargo build --release --locked
if [[ -z "${ORRYN_SKIP_BROWSER:-}" ]]; then
  cargo build --release --locked --manifest-path browser/Cargo.toml --target-dir "$TARGET"
fi
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET/release/orryn" "$APP/Contents/MacOS/orryn"
if [[ -z "${ORRYN_SKIP_BROWSER:-}" ]]; then
  cp "$TARGET/release/orryn-browser" "$APP/Contents/MacOS/orryn-browser"
fi
cp packaging/macos/Orryn.icns LICENSE NOTICE THIRD_PARTY_NOTICES.md "$APP/Contents/Resources/"

cat >"$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Orryn</string>
  <key>CFBundleDisplayName</key><string>Orryn</string>
  <key>CFBundleIdentifier</key><string>com.mfhapps.orryn</string>
  <key>CFBundleExecutable</key><string>orryn</string>
  <key>CFBundleIconFile</key><string>Orryn</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsInWebContent</key><true/></dict>
  <key>NSDesktopFolderUsageDescription</key><string>Orryn opens files on your Desktop that you attach, add as a model or ask about.</string>
  <key>NSDocumentsFolderUsageDescription</key><string>Orryn opens files in Documents that you attach, add as a model or ask about.</string>
  <key>NSDownloadsFolderUsageDescription</key><string>Orryn opens files in Downloads that you attach, add as a model or ask about.</string>
  <key>NSRemovableVolumesUsageDescription</key><string>Orryn opens files on external drives that you attach, add as a model or ask about.</string>
  <key>NSContactsUsageDescription</key><string>Orryn looks up people when you ask. They stay on this Mac unless you let a cloud model see them.</string>
  <key>NSCalendarsUsageDescription</key><string>Orryn reads your schedule and adds events when you ask. It stays on this Mac unless you let a cloud model see it.</string>
  <key>NSCalendarsFullAccessUsageDescription</key><string>Orryn reads your schedule and adds events when you ask. It stays on this Mac unless you let a cloud model see it.</string>
  <key>NSLocationUsageDescription</key><string>Orryn reads where you are when you ask.</string>
  <key>NSLocationWhenInUseUsageDescription</key><string>Orryn reads where you are when you ask.</string>
  <key>NSPhotoLibraryUsageDescription</key><string>Orryn lists your recent photos when you ask. They stay on this Mac unless you let a cloud model see them.</string>
  <key>NSMicrophoneUsageDescription</key><string>Orryn listens when you talk to it. Your voice stays on this Mac.</string>
  <key>NSLocalNetworkUsageDescription</key><string>Orryn finds your other computers on your own network when you connect them, and talks to them.</string>
  <key>NSBluetoothAlwaysUsageDescription</key><string>Orryn turns Bluetooth on or off when you ask it to.</string>
  <key>NSAppleEventsUsageDescription</key><string>Commands you approve in Orryn can control other apps.</string>
  <key>UTImportedTypeDeclarations</key>
  <array><dict>
    <key>UTTypeIdentifier</key><string>org.ggml.gguf</string>
    <key>UTTypeDescription</key><string>GGUF model</string>
    <key>UTTypeConformsTo</key><array><string>public.data</string></array>
    <key>UTTypeTagSpecification</key><dict><key>public.filename-extension</key><array><string>gguf</string></array></dict>
  </dict></array>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>GGUF model</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>org.ggml.gguf</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key><string>Text file</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>public.plain-text</string><string>public.source-code</string></array>
    </dict>
  </array>
  <key>NSHumanReadableCopyright</key><string>Copyright 2026 Mohammed Faiz Hussain (MFH Apps)</string>
</dict>
</plist>
PLIST

codesign --force --deep --timestamp=none --sign "${ORRYN_SIGN_IDENTITY:--}" "$APP"
codesign --verify --deep --strict "$APP"
if [[ -n "${ORRYN_SIGN_IDENTITY:-}" ]]; then
  codesign -d -r- "$APP" 2>/dev/null | grep certificate >/dev/null
fi

echo "Built $APP"

TOOLS="$ROOT/dist/dmg-tools"
DMG="$ROOT/dist/Orryn-$VERSION-macos-$(uname -m).dmg"
rm -rf "$DMG"
python3 -m venv "$TOOLS"
"$TOOLS/bin/pip" install --quiet --disable-pip-version-check dmgbuild==2.0.0 ds_store==1.3.4 mac_alias==2.2.4
"$TOOLS/bin/dmgbuild" -s packaging/macos/disk.py -D app="$APP" -D here="$ROOT/packaging/macos" Orryn "$DMG" >/dev/null
MOUNT="$ROOT/dist/dmg-check"
mkdir -p "$MOUNT"
hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$MOUNT" "$DMG" >/dev/null
CHECKED=0
codesign --verify --deep --strict "$MOUNT/Orryn.app" || CHECKED=1
hdiutil detach -force "$MOUNT" >/dev/null
if [[ "$CHECKED" != 0 ]]; then
  echo "Installed copies of Orryn could not update from this disk image" >&2
  exit 1
fi
echo "Built $DMG"
