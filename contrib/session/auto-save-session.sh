#!/usr/bin/env bash
# atlas-auto-save-session — periodically refresh the session snapshot so a
# reboot / crash / hard poweroff always has a recent state to restore from.
#
# This is deliberately NOT a save-on-shutdown hook: atlaswm has no shutdown
# event, an ungraceful kill (reboot/logout) wouldn't run one, and saving on an
# interval also survives crashes. Run it at startup; it loops until the session
# ends (atlaswm reaps it).
#
# Wire it up in config.kdl:
#   spawn-at-startup "sh" "/path/to/auto-save-session.sh"
#
# Tune with $ATLAS_SAVE_INTERVAL (seconds, default 30).
set -u

# Find save-session.sh next to this script, wherever it's installed.
HERE="$(cd "$(dirname "$0")" && pwd)"
SAVE="$HERE/save-session.sh"
INTERVAL="${ATLAS_SAVE_INTERVAL:-30}"

[ -x "$SAVE" ] || { echo "auto-save: $SAVE not executable"; exit 1; }

# Sleep-first so we don't snapshot the half-built startup layout (before
# restore-session / your apps have settled).
while sleep "$INTERVAL"; do
  "$SAVE" >/dev/null 2>&1
done
