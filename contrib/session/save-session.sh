#!/usr/bin/env bash
# atlas-save-session — snapshot the open windows (app-id + plane + flags + order)
# so restore-session.sh can relaunch + replace them next login.
#
# Wire it up one of:
#   - a keybind in config.kdl:
#       "Mod+Shift+s" "spawn:/path/to/save-session.sh"
#   - periodically, via auto-save-session.sh (recommended; survives crashes).
#
# Writes ~/.atlas-session.json (override with $ATLAS_SESSION_FILE).
set -u
OUT="${ATLAS_SESSION_FILE:-$HOME/.atlas-session.json}"

command -v atlasctl >/dev/null 2>&1 || { echo "save-session: atlasctl not found"; exit 1; }

# `query windows` already carries everything needed: app_id, plane, x/y/w/h,
# floating, fullscreen, tags — in stable (spatial) order, which is what lets the
# restore put duplicates back in the same per-plane order.
if atlasctl query windows >"$OUT.tmp" 2>/dev/null && [ -s "$OUT.tmp" ]; then
  mv "$OUT.tmp" "$OUT"
  n=$(jq 'length' "$OUT" 2>/dev/null || echo '?')
  echo "save-session: saved $n windows to $OUT"
  command -v notify-send >/dev/null 2>&1 && notify-send "atlas-session" "saved $n windows" 2>/dev/null
else
  rm -f "$OUT.tmp"
  echo "save-session: query failed (is atlaswm running / ATLASWM_SOCKET set?)"
  exit 1
fi
