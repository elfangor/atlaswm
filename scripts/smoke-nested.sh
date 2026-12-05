#!/usr/bin/env bash
# smoke-nested.sh — an end-to-end check of a nested atlaswm, through atlasctl.
#
#   nix develop -c scripts/smoke-nested.sh [ATLASWM_BINARY]
#
# Run it from a graphical session (it opens a nested atlaswm window there).
# Without an argument it builds and uses target/release/atlaswm. It starts
# atlaswm with a blank config (the defaults), opens small test windows
# (scripts/smoke/window.py), and checks what a first session does: windows
# map and take focus, the camera pans away and focus brings it back, planes
# switch and come back, the overview refuses a non-navigation action, a
# window closes, the event stream reports it all, and quit ends the session.
#
# It needs no input injection: everything goes through IPC, so clicks and
# keys are not covered. Every atlasctl call is pinned to the nested socket,
# and only the atlaswm it started is stopped: your own session is never
# touched. Exit status: 0 when every check passes.
set -u
cd "$(git rev-parse --show-toplevel)"

[ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] || { echo "smoke: run me from a graphical session"; exit 2; }
for tool in jq python3; do
  command -v "$tool" >/dev/null || { echo "smoke: $tool missing (run inside nix develop)"; exit 2; }
done

if [ $# -ge 1 ]; then
  BIN=$1
else
  cargo build -q --release -p atlaswm -p atlasctl || exit 2
  BIN=target/release/atlaswm
fi
CTL=target/release/atlasctl
[ -x "$CTL" ] || cargo build -q --release -p atlasctl || exit 2

TMP=$(mktemp -d)
PID=""
cleanup() {
  [ -n "$PID" ] && kill "$PID" 2>/dev/null
  [ -n "${SUB:-}" ] && kill "$SUB" 2>/dev/null
  rm -rf "$TMP"
}
trap cleanup EXIT
: > "$TMP/config.kdl"

pass=0 fail=0
check() { # check NAME COMMAND...
  if "${@:2}"; then echo "PASS $1"; pass=$((pass + 1)); else echo "FAIL $1"; fail=$((fail + 1)); fi
}
wait_for() { # wait_for SECONDS COMMAND...: poll until it succeeds
  local tries=$(($1 * 5))
  for _ in $(seq 1 "$tries"); do "${@:2}" && return 0; sleep 0.2; done
  return 1
}

# The compositor is a client of YOUR display; ATLASWM_SOCKET is cleared so
# nothing inherited points at another session.
env -u ATLASWM_SOCKET ATLASWM_CONFIG="$TMP/config.kdl" "$BIN" >"$TMP/atlaswm.log" 2>&1 &
PID=$!
nested_socket() { sed 's/\x1b\[[0-9;]*m//g' "$TMP/atlaswm.log" | sed -n 's/.*IPC listening on \([^ ]*\.sock\).*/\1/p' | head -1; }
socket_known() { [ -n "$(nested_socket)" ]; }
if ! wait_for 30 socket_known; then
  echo "smoke: atlaswm did not start; its log:"; tail -20 "$TMP/atlaswm.log"; exit 1
fi
# Never empty from here on: an unset ATLASWM_SOCKET would let atlasctl pick
# another session's socket.
export ATLASWM_SOCKET; ATLASWM_SOCKET=$(nested_socket)
[ -S "$ATLASWM_SOCKET" ] || { echo "smoke: no socket at '$ATLASWM_SOCKET'"; exit 1; }
NESTED_WAYLAND=$(basename "$ATLASWM_SOCKET" .sock)
ctl() { "$CTL" "$@"; }
wait_for 10 ctl query version >/dev/null || { echo "smoke: no IPC answer"; exit 1; }

ctl subscribe >"$TMP/events" 2>&1 &
SUB=$!

open_window() { # open_window APP_ID: start a test client, wait for its window
  (WAYLAND_DISPLAY=$NESTED_WAYLAND setsid python3 scripts/smoke/window.py "$1" >/dev/null 2>&1 &)
  wait_for 10 sh -c "'$CTL' query windows | jq -e --arg a '$1' 'any(.[]; .app_id == \$a)' >/dev/null"
}
id_of() { ctl query windows | jq -r --arg a "$1" '.[] | select(.app_id == $a) | .id'; }
focused_is() { [ "$(ctl query focused)" = "$(id_of "$1")" ]; }
active_position() { ctl query planes | jq 'map(.active) | index(true) + 1'; }
view_x() { ctl query viewport | jq '.x'; }
refused() { ! ctl action "$1" >/dev/null 2>&1; }
count() { ctl query windows | jq length; }

check "a first window maps" open_window smoke-a
check "  it has the focus" wait_for 5 focused_is smoke-a
check "a second window maps" open_window smoke-b
check "  it has the focus" wait_for 5 focused_is smoke-b
check "  the two sit side by side" test "$(ctl query windows | jq '[.[].x] | unique | length')" = 2

x0=$(view_x)
for _ in $(seq 1 15); do ctl action view-pan:right >/dev/null; done
check "panning moves the camera away" wait_for 5 sh -c "[ \"\$('$CTL' query viewport | jq .x)\" != '$x0' ]"
ctl action window-focus:left >/dev/null
check "focus moves left" wait_for 5 focused_is smoke-a
check "  and the camera brings the window back" wait_for 5 sh -c "[ \"\$('$CTL' query viewport | jq .x)\" = '$x0' ]"

ctl action plane-switch:2 >/dev/null
check "plane-switch:2 makes plane 2 active" wait_for 5 sh -c "[ \"\$('$CTL' query planes | jq 'map(.active) | index(true) + 1')\" = 2 ]"
check "a window opened there" open_window smoke-c
plane2=$(ctl query planes | jq '.[1].id')
check "  lands on plane 2" test "$(ctl query windows | jq --arg a smoke-c '.[] | select(.app_id == $a) | .plane')" = "$plane2"
ctl action plane-back >/dev/null
check "plane-back returns to plane 1" wait_for 5 sh -c "[ \"\$('$CTL' query planes | jq 'map(.active) | index(true) + 1')\" = 1 ]"

ctl action overview-toggle >/dev/null
check "the overview refuses window-close" refused window-close
check "  and still has every window" test "$(count)" = 3
check "  and closes again" sh -c "'$CTL' action overview-toggle >/dev/null"

ctl action window-focus:right >/dev/null; wait_for 5 focused_is smoke-b
ctl action window-close >/dev/null
check "window-close closes the focused window" wait_for 5 sh -c "[ \"\$('$CTL' query windows | jq length)\" = 2 ]"
check "  the other one stays" test -n "$(id_of smoke-a)"

check "the event stream reported the windows" wait_for 5 sh -c "grep -a -q '\"event\":\"window\"' '$TMP/events'"
check "  and the plane switches" grep -a -q '"change":"switch"' "$TMP/events"

ctl action session-quit >/dev/null 2>&1
check "quit ends the session" wait_for 15 sh -c "! kill -0 $PID 2>/dev/null"
PID=""

echo "== $pass passed, $fail failed"
[ "$fail" = 0 ]
