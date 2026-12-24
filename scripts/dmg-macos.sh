#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$1"
DMG="$2"
TOOLS="$ROOT/dist/dmg-tools"

if [[ ! -x "$TOOLS/bin/dmgbuild" ]]; then
  python3 -m venv "$TOOLS"
  "$TOOLS/bin/pip" install --quiet --disable-pip-version-check -r "$ROOT/packaging/macos/requirements.txt"
fi
rm -f "$DMG"
"$TOOLS/bin/dmgbuild" -s "$ROOT/packaging/macos/disk.py" \
  -D app="$APP" -D here="$ROOT/packaging/macos" Orryn "$DMG" >/dev/null
echo "Built $DMG"
