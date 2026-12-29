#!/bin/bash
set -euo pipefail

stop() {
  echo "$1" >&2
  exit 1
}

install_orryn() {
  local releases="https://github.com/faizhussain7/orryn/releases"
  local place="${ORRYN_DIR:-/Applications}"
  [ "$(uname -s)" = Darwin ] || stop "This command is for Macs. Other downloads: $releases/latest"
  [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ] || stop "Orryn needs a Mac with Apple silicon."
  [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 13 ] || stop "Orryn needs macOS 13 or later."
  [ -w "$place" ] || stop "This account cannot add apps to $place. Run the command from an administrator account."
  if pgrep -f "^$place/Orryn.app/Contents/MacOS/orryn" >/dev/null; then stop "Quit Orryn first, then run this again."; fi

  WORK="$(mktemp -d)"
  trap 'hdiutil detach -quiet -force "$WORK/disk" 2>/dev/null || true; rm -rf "$WORK"' EXIT
  mkdir "$WORK/disk"

  local listed file version
  curl -fsSL --proto '=https' --retry 3 -o "$WORK/sums" "$releases/latest/download/SHA256SUMS.txt" \
    || stop "GitHub could not be reached. Try again later."
  listed="$(grep -E '^[0-9a-f]{64}  Orryn-[0-9]+\.[0-9]+\.[0-9]+-macos-arm64\.dmg$' "$WORK/sums")" \
    || stop "The Mac app of the newest version is not ready yet. Try again in an hour."
  file="${listed##* }"
  version="${file#Orryn-}"
  version="${version%-macos-arm64.dmg}"

  echo "Downloading Orryn $version"
  curl -fL --proto '=https' --retry 3 --progress-bar -o "$WORK/$file" "$releases/download/v$version/$file" \
    || stop "The download did not finish. Try again."
  (cd "$WORK" && echo "$listed" | shasum -a 256 -c - >/dev/null 2>&1) \
    || stop "The download does not match its checksum, so it was not installed."

  hdiutil attach -quiet -nobrowse -readonly -noautoopen -mountpoint "$WORK/disk" "$WORK/$file"
  codesign --verify --deep --strict "$WORK/disk/Orryn.app" || stop "The app is damaged, so it was not installed."
  rm -rf "$place/.Orryn-new.app"
  ditto "$WORK/disk/Orryn.app" "$place/.Orryn-new.app"
  rm -rf "$place/Orryn.app"
  mv "$place/.Orryn-new.app" "$place/Orryn.app"
  echo "Orryn $version is installed in $place."
}

install_orryn
