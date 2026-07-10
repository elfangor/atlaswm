#!/usr/bin/env bash
# atlas-restore-session — relaunch the apps from the saved session onto their
# saved planes, in order, so the tiled slots line up.
#
# Wire it up in config.kdl:
#   spawn-at-startup "sh" "/path/to/restore-session.sh"
#
# How it works: for each saved window (in order) it switches the active plane to
# that window's plane, launches the app, and WAITS for it to map before the next
# one — so each app tiles onto the right plane in the right order. This is also
# how duplicate *separate-process* windows (e.g. several terminals) land in the
# right slots.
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
# program lost — use tmux/zellij); floating/fullscreen/float-rect are not
# restored yet (plane + tiling order only); apps whose app-id != their binary
# need a mapping in cmd_for().
set -u
SESSION="${ATLAS_SESSION_FILE:-$HOME/.atlas-session.json}"
[ -f "$SESSION" ] || { echo "restore-session: no $SESSION"; exit 0; }
command -v jq       >/dev/null 2>&1 || { echo "restore-session: jq required";       exit 0; }
command -v atlasctl >/dev/null 2>&1 || { echo "restore-session: atlasctl required"; exit 0; }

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

# Let the compositor + its auto-spawned terminal settle first.
sleep 2

launched=" "   # set of single-instance app-ids already launched this run

jq -c '.[]' "$SESSION" | while read -r w; do
  app=$(printf '%s' "$w" | jq -r '.app_id // empty')
  plane=$(printf '%s' "$w" | jq -r '.plane // 0')   # query plane is 0-based
  [ -n "$app" ] || continue
  # The plane feeds $(( )) below — keep it strictly numeric even if the
  # session file was tampered with.
  case "$plane" in *[!0-9]*|"") plane=0 ;; esac

  # Single-instance app already launched? skip — its own restore opens the rest.
  if is_single_instance "$app" && [ "${launched#*" $app "}" != "$launched" ]; then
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
        continue ;;
    esac
    use_shell=0
    cmd=$app
    bin=$app
  fi
  if ! command -v "$bin" >/dev/null 2>&1; then
    echo "restore-session: no command for app-id '$app' (tried '$bin') — add it to cmd_for()"
    continue
  fi

  # Switch to the target plane (verb is 1-based; autocreates the plane), so the
  # launched app tiles there.
  atlasctl action "plane-switch:$((plane + 1))" >/dev/null 2>&1

  before=$(count_app "$app"); before=${before:-0}
  if [ "$use_shell" = 1 ]; then
    setsid sh -c "$cmd" >/dev/null 2>&1 &
  else
    setsid -- "$cmd" >/dev/null 2>&1 &
  fi
  launched="$launched$app "

  # Wait up to ~15s for a new window of this app-id to map before continuing,
  # so the per-plane order stays deterministic and we don't race the next switch.
  for _ in $(seq 1 60); do
    now=$(count_app "$app"); now=${now:-0}
    [ "$now" -gt "$before" ] && break
    sleep 0.25
  done
done

# Park the view on the first saved window's plane.
first_plane=$(jq -r '.[0].plane // 0' "$SESSION" 2>/dev/null)
case "${first_plane:-}" in *[!0-9]*|"") first_plane= ;; esac
[ -n "${first_plane:-}" ] && atlasctl action "plane-switch:$((first_plane + 1))" >/dev/null 2>&1
echo "restore-session: done"
