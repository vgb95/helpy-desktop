#!/bin/bash
# Helpy Clean Uninstaller for macOS (removes App, SQLite DB, Local Models, Keychain & Temp Files)
set -euo pipefail

BUNDLE_ID="ai.helpy.desktop"
AUTO_YES=false
if [ "${1:-}" = "--yes" ] || [ "${1:-}" = "-y" ]; then
  AUTO_YES=true
fi

echo "============================================================"
echo "  Helpy Clean Uninstaller (Fresh-Install Reset for macOS)"
echo "============================================================"
echo "This will remove:"
echo "  - /Applications/Helpy.app & ~/Applications/Helpy.app"
echo "  - ~/Library/Application Support/$BUNDLE_ID (DB + local Whisper/GGUF models)"
echo "  - ~/Library/Caches/$BUNDLE_ID"
echo "  - ~/Library/Preferences/$BUNDLE_ID.plist"
echo "  - ~/Library/WebKit/$BUNDLE_ID"
echo "  - ~/Library/Saved Application State/$BUNDLE_ID.savedState"
echo "  - ~/Library/Logs/$BUNDLE_ID"
echo "  - macOS Keychain items for service $BUNDLE_ID"
echo "  - Temporary /tmp/helpy-* files"
echo ""

if [ "$AUTO_YES" = false ]; then
  read -r -p "Proceed with complete removal? [y/N] " REPLY
  case "$REPLY" in
    [yY]|[yY][eE][sS]) ;;
    *)
      echo "Uninstall cancelled."
      exit 0
      ;;
  esac
fi

echo "Stopping running Helpy processes..."
pkill -x "Helpy" >/dev/null 2>&1 || true
pkill -f "Application Support/$BUNDLE_ID" >/dev/null 2>&1 || true
pkill -f "Helpy.app/Contents" >/dev/null 2>&1 || true
sleep 1

TARGETS=(
  "/Applications/Helpy.app"
  "$HOME/Applications/Helpy.app"
  "$HOME/Library/Application Support/$BUNDLE_ID"
  "$HOME/Library/Caches/$BUNDLE_ID"
  "$HOME/Library/Preferences/$BUNDLE_ID.plist"
  "$HOME/Library/WebKit/$BUNDLE_ID"
  "$HOME/Library/Saved Application State/$BUNDLE_ID.savedState"
  "$HOME/Library/Logs/$BUNDLE_ID"
)

for TARGET in "${TARGETS[@]}"; do
  if [ -e "$TARGET" ] || [ -L "$TARGET" ]; then
    echo "Removing: $TARGET"
    rm -rf "$TARGET"
  fi
done

echo "Cleaning macOS Keychain entries for $BUNDLE_ID..."
KEYCHAIN_COUNT=0
while security delete-generic-password -s "$BUNDLE_ID" >/dev/null 2>&1; do
  KEYCHAIN_COUNT=$((KEYCHAIN_COUNT + 1))
done
echo "Removed $KEYCHAIN_COUNT Keychain entry/entries."

echo "Cleaning temporary files..."
rm -rf /tmp/helpy-* "${TMPDIR:-/tmp}"/helpy-* >/dev/null 2>&1 || true

echo ""
echo "Helpy has been completely uninstalled. You can now install a fresh copy from the DMG."
if [ "$AUTO_YES" = false ]; then
  read -r -p "Press Enter to close this window..." _
fi
