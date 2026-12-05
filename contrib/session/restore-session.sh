#!/usr/bin/env bash
# atlas-restore-session — EXPERIMENTAL: relaunch the apps of the saved session
# on their saved planes. Placement within a plane is approximate.
#
# Wire it up in config.kdl:
#   spawn-at-startup "sh" "/path/to/restore-session.sh"
#
# How it works: it reads the file save-session.sh wrote (format version 1),
# maps each window's plane to that plane's saved position, and goes through the
# windows plane by plane in reading order (top to bottom, left to right). For
# each one it switches the active plane to that position (plane-switch:N,
# creating planes as needed), checks it got there, launches the app, and WAITS
# for its window to map before the next one. New windows open to the right of
# the focused one, so each plane comes back as ONE row in reading order: rows,
# sizes and floats are not restored.
#
# If a plane switch is refused (the session is locked, say) or lands on the
# wrong plane, it stops there. It ends with a summary: launched, no window,
# skipped, not tried.
#
# ── THE HARD LIMIT: multi-window SINGLE-INSTANCE apps ────────────────────────
# Chrome, multi-window Firefox, and Electron apps (Discord/Slack/VS Code) run
# ONE process with many windows. Launching the command a second time does NOT
# spawn a controllable second window — it just messages the already-running
# process, which opens windows wherever IT decides (and may restore its own
# session). So per-window placement is impossible by relaunch.
#   → This script launches each such app ONCE (see $ATLAS_SINGLE_INSTANCE) and
#     leaves its window count + placement to the app itself.
# This is the same reason i3's *live* restart can't be reproduced on Wayland:
# relaunching can't re-associate which window of a single process goes where.
# (Terminals and other one-process-per-window apps restore fine.)
#
# Other known limits: terminals come back as a FRESH shell (cwd / running
# program lost — use tmux/zellij); rows, sizes, floating/fullscreen and plane
# names are not restored; apps whose app-id != their binary need a mapping in
# cmd_for(). The app-id is client-chosen: by default it only runs as a plain
# executable name, never through a shell (see cmd_for).
set -u
SESSION="${ATLAS_SESSION_FILE:-$HOME/.atlas-session.json}"
[ -f "$SESSION" ] || { echo "restore-session: no $SESSION"; exit 0; }
command -v jq       >/dev/null 2>&1 || { echo "restore-session: jq required";       exit 1; }
command -v atlasctl >/dev/null 2>&1 || { echo "restore-session: atlasctl required"; exit 1; }

# Only the format save-session.sh writes now. An older file (a bare window
# list, whose plane ids can't be mapped to positions) is refused, not guessed.
version=$(jq -r 'if type == "object" then (.version // "none") else "none" end' "$SESSION" 2>/dev/null)
if [ "$version" != 1 ]; then
  echo "restore-session: $SESSION is not a session file this script can read (format '$version', expected 1); nothing restored. The next save writes the new format."
  exit 1
fi

# app-ids that are single-instance (one process, many windows): launch once and
# let the app place its own windows. Space-separated; extend for your apps.
SINGLE_INSTANCE="${ATLAS_SINGLE_INSTANCE:-firefox chromium chrome google-chrome chrome-browser discord discordcanary slack code Code obsidian spotify}"

is_single_instance() { case " $SINGLE_INSTANCE " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

# app-id -> launch command, for clients whose app-id differs from their
# binary. Commands returned HERE are user-authored, so they run with full
# shell semantics (args, quoting). No match (the default) = fail: the caller
# then uses the app-id itself as a bare executable name, WITHOUT a shell —
# app-ids are chosen by the client, and a malicious one like
# 'true ; rm -rf ~' must never reach `sh -c`.
cmd_for() {
  case "$1" in
    # org.mozilla.firefox)    echo "firefox" ;;
    # com.discordapp.Discord) echo "discord" ;;
    *) return 1 ;;
  esac
}

count_app() {
  atlasctl query windows 2>/dev/null | jq -r --arg a "$1" '[.[] | select(.app_id==$a)] | length' 2>/dev/null
}

# The position (1-based) of the active plane, as plane-switch:N counts.
active_position() {
  atlasctl query planes 2>/dev/null | jq -r 'map(.active) | index(true) | if . == null then "" else . + 1 end' 2>/dev/null
}

# Let the compositor settle first.
sleep 2

launched=" "   # set of single-instance app-ids already launched this run
n_launched=0 n_nowindow=0 n_skipped=0 n_app=0 n_left=0 stopped=""

# One JSON line per window to restore: its plane position ("pos", 1-based)
# and app-id, plane by plane in reading order. -c keeps a client-chosen
# app-id with a newline in it on one line.
entries=$(jq -c '
  (.planes | map(.id)) as $ids
  | [ .windows[]
      | { pos: ((.plane as $p | $ids | index($p)) | if . == null then null else . + 1 end),
          app: (.app_id // ""), y: (.y // 0), x: (.x // 0) } ]
  | sort_by(.pos, .y, .x) | .[]' "$SESSION" 2>/dev/null) || {
  echo "restore-session: $SESSION could not be read; nothing restored"
  exit 1
}

while read -r w <&3; do
  [ -n "$w" ] || continue
  if [ -n "$stopped" ]; then
    n_left=$((n_left + 1))
    continue
  fi
  app=$(printf '%s' "$w" | jq -r '.app')
  pos=$(printf '%s' "$w" | jq -r '.pos // empty')
  if [ -z "$app" ]; then
    echo "restore-session: skipping a window with no app-id"
    n_skipped=$((n_skipped + 1))
    continue
  fi
  # The position goes into an action string: strictly a positive number.
  case "$pos" in
    *[!0-9]*|""|0)
      echo "restore-session: skipping '$app': its plane isn't in the saved plane list"
      n_skipped=$((n_skipped + 1))
      continue ;;
  esac

  # Single-instance app already launched? skip — its own restore opens the rest.
  if is_single_instance "$app" && [ "${launched#*" $app "}" != "$launched" ]; then
    n_app=$((n_app + 1))
    continue
  fi

  if cmd=$(cmd_for "$app"); then
    # User-authored mapping: shell semantics allowed.
    use_shell=1
    bin=${cmd%% *}
  else
    # Default: the app-id IS the command. App-ids are client-controlled, so
    # accept only a plain executable name and exec it directly (no sh -c).
    case "$app" in
      *[!A-Za-z0-9._-]*)
        echo "restore-session: refusing app-id '$app' (not a plain executable name) — add it to cmd_for()"
        n_skipped=$((n_skipped + 1))
        continue ;;
    esac
    use_shell=0
    cmd=$app
    bin=$app
  fi
  if ! command -v "$bin" >/dev/null 2>&1; then
    echo "restore-session: no command for app-id '$app' (tried '$bin') — add it to cmd_for()"
    n_skipped=$((n_skipped + 1))
    continue
  fi

  # Switch to the target plane (creating planes up to it), so the launched app
  # tiles there, and check it worked before launching anything.
  if ! err=$(atlasctl action "plane-switch:$pos" 2>&1 >/dev/null); then
    echo "restore-session: plane-switch:$pos was refused (${err:-no reason}); stopping"
    stopped=1 n_left=$((n_left + 1))
    continue
  fi
  now_on=$(active_position)
  if [ "$now_on" != "$pos" ]; then
    echo "restore-session: asked for plane $pos but plane ${now_on:-?} is active; stopping"
    stopped=1 n_left=$((n_left + 1))
    continue
  fi

  before=$(count_app "$app"); before=${before:-0}
  if [ "$use_shell" = 1 ]; then
    setsid sh -c "$cmd" >/dev/null 2>&1 &
  else
    setsid -- "$cmd" >/dev/null 2>&1 &
  fi
  launched="$launched$app "
  n_launched=$((n_launched + 1))

  # Wait up to ~15s for a new window of this app-id to map before continuing,
  # so the per-plane order stays deterministic and we don't race the next switch.
  mapped=""
  for _ in $(seq 1 60); do
    now=$(count_app "$app"); now=${now:-0}
    if [ "$now" -gt "$before" ]; then mapped=1; break; fi
    sleep 0.25
  done
  if [ -z "$mapped" ]; then
    echo "restore-session: '$app' started but no window appeared within 15 s"
    n_nowindow=$((n_nowindow + 1))
  fi
done 3<<<"$entries"

# Go back to the plane that was active when the session was saved.
if [ -z "$stopped" ]; then
  back=$(jq -r '.planes | map(.active) | index(true) | if . == null then "" else . + 1 end' "$SESSION" 2>/dev/null)
  case "${back:-}" in *[!0-9]*|"") ;; *) atlasctl action "plane-switch:$back" >/dev/null 2>&1 ;; esac
fi

echo "restore-session: $n_launched launched ($n_nowindow without a window), $n_skipped skipped, $n_app left to their app (single-instance), $n_left not tried"
[ -z "$stopped" ] && [ "$n_skipped" -eq 0 ] && [ "$n_nowindow" -eq 0 ]

