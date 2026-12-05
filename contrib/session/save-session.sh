#!/usr/bin/env bash
# atlas-save-session — snapshot the open windows (app-id, plane, geometry,
# flags) and the planes, so restore-session.sh can relaunch the apps next login.
#
# Wire it up one of:
#   - a keybind in config.kdl:
#       "Mod+Ctrl+Shift+s" "spawn:/path/to/save-session.sh"
#   - periodically, via auto-save-session.sh (recommended; survives crashes).
#
# Writes ~/.atlas-session.json (override with $ATLAS_SESSION_FILE):
#   {"version": 1, "planes": <query planes>, "windows": <query windows>}
# `planes` is in position order (plane-switch:N picks the N-th), which is how
# restore maps a window's plane id to a position. Nothing is written unless the
# snapshot checks out, so a bad answer never replaces the last good file.
set -u
set -o pipefail
OUT="${ATLAS_SESSION_FILE:-$HOME/.atlas-session.json}"

command -v atlasctl >/dev/null 2>&1 || { echo "save-session: atlasctl not found"; exit 1; }
command -v jq >/dev/null 2>&1 || { echo "save-session: jq not found"; exit 1; }

# A private temp file next to the target (mktemp makes it 0600 with a unique
# name, so a manual save and the auto-saver never share one), renamed into
# place only once it is valid.
tmp=$(mktemp "$OUT.XXXXXX") || { echo "save-session: cannot create a temp file next to $OUT"; exit 1; }
trap 'rm -f "$tmp"' EXIT

# Both answers, checked: a list of planes (never empty), a list of windows
# (empty is a real empty session), each window with a numeric id and a plane
# from that list. Anything else (an error, a scalar, a window on a plane closed
# between the two queries) fails the save; the auto-saver tries again later.
check='
  def ok:
    length == 2
    and (.[0] | type) == "array" and (.[1] | type) == "array"
    and (.[1] | length) > 0
    and all(.[1][]; (.id | type) == "number")
    and ((.[1] | map(.id)) as $ids
         | all(.[0][]; (.id | type) == "number"
                       and ((.app_id | type) == "string" or .app_id == null)
                       and ((.plane as $p | $ids | index($p)) != null)));
  if ok then {version: 1, planes: .[1], windows: .[0]}
  else error("not a window and plane list") end'

if { atlasctl query windows && atlasctl query planes; } 2>/dev/null | jq -s -e "$check" >"$tmp" 2>/dev/null; then
  mv "$tmp" "$OUT"
  n=$(jq '.windows | length' "$OUT")
  echo "save-session: saved $n windows to $OUT"
  command -v notify-send >/dev/null 2>&1 && notify-send "atlas-session" "saved $n windows" 2>/dev/null
  exit 0
fi
echo "save-session: the query failed or its answer wasn't a window list; $OUT is unchanged"
exit 1
