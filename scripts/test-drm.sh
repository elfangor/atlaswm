#!/usr/bin/env bash
# test-drm.sh — bring atlaswm up on the real GPU (DRM backend) for testing.
#
# ⚠️  RUN THIS FROM A BARE TTY, not inside your desktop:
#        Ctrl+Alt+F3  →  log in  →  ~/src/repo/atlaswm/scripts/test-drm.sh
#     It stops the display-manager (which would kill a terminal started from
#     inside Hyprland), so it must run from a separate TTY login.
#
# What it does, in order:
#   1. refuse to run inside a graphical session (safety)
#   2. build atlaswm (abort if the build fails — don't touch the DM)
#   3. stop the display-manager so atlaswm can take DRM master
#   4. run `atlaswm --session` for a while, logging to /tmp/atlas-drm.log
#   5. on exit (timeout / Ctrl+C / crash): kill atlaswm + restart the DM
#
# Exit atlaswm early with Ctrl+C. VT switching works now (Task 7), so you
# can also Ctrl+Alt+F<n> to another TTY. The timeout stays as a backstop so
# you can never get permanently stuck (there's still no in-session quit bind
# on DRM).
#
# Usage:  test-drm.sh [SECONDS]      (default 120; e.g. `test-drm.sh 300`)

set -uo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TIMEOUT="${1:-120}"
LOG="/tmp/atlas-drm.log"
BIN="$REPO/target/debug/atlaswm"

# Redirect atlaswm's state dir (action trace + session.log) into /tmp for the
# duration of the test. Without this the trace lands in ~/.local/state/atlaswm/
# trace.log, which the relogin into your normal session TRUNCATES — so a
# hands-off test run's trace would be gone before you could read it. Keeping it
# in /tmp means `/tmp/atlas-drm-state/atlaswm/trace.log` survives the relogin.
export XDG_STATE_HOME="/tmp/atlas-drm-state"
TRACE="$XDG_STATE_HOME/atlaswm/trace.log"

# A config migrated for the build under test (e.g. after a breaking verb
# rename) can wait next to the live one as config-next.kdl: test it without
# touching config.kdl, which the installed session still reads. Only atlaswm
# reads ATLASWM_CONFIG, so kitty & co keep their own config.
NEXT_CFG="${XDG_CONFIG_HOME:-$HOME/.config}/atlaswm/config-next.kdl"
if [ -f "$NEXT_CFG" ]; then
  export ATLASWM_CONFIG="$NEXT_CFG"
  echo "▶ config: $NEXT_CFG (via ATLASWM_CONFIG)"
fi
# Under --session the compositor dup2's fd 2 onto session.log BEFORE tracing
# init and logs to stderr, so a pipe on our side captures nothing — the live
# log lives here and must be tailed/copied, not piped.
SESSION_LOG="$XDG_STATE_HOME/atlaswm/session.log"
TAIL_PID=""

# 1. Don't run inside a graphical session — stopping the DM would kill us.
if [ -n "${WAYLAND_DISPLAY:-}" ] || [ -n "${DISPLAY:-}" ]; then
  echo "✗ You're inside a graphical session (WAYLAND_DISPLAY/DISPLAY is set)."
  echo "  Switch to a bare TTY:  Ctrl+Alt+F3  → log in → run this there."
  exit 1
fi

cd "$REPO" || { echo "✗ repo not found: $REPO"; exit 1; }

# 2. Build first; a broken build must not leave you without a desktop.
echo "▶ Building (nix develop -c cargo build) …"
if ! nix develop -c cargo build; then
  echo "✗ build failed — display-manager left running."
  exit 1
fi
[ -x "$BIN" ] || { echo "✗ binary not found: $BIN"; exit 1; }

# Cache sudo credentials up front so the restart-on-exit doesn't block.
sudo -v || { echo "✗ need sudo to stop/start the display-manager."; exit 1; }

# 3. Find the active display-manager unit (greetd on this box).
DM=""
for unit in greetd display-manager gdm sddm lightdm; do
  if systemctl is-active --quiet "$unit" 2>/dev/null; then DM="$unit"; break; fi
done

# 4. Always restore the DM (and reap atlaswm) on exit, however we got here.
cleanup() {
  echo
  echo "▶ cleanup: stopping atlaswm, restoring the desktop …"
  pkill -x atlaswm 2>/dev/null
  [ -n "$TAIL_PID" ] && kill "$TAIL_PID" 2>/dev/null
  [ -n "$DM" ] && sudo systemctl start "$DM"
  cp -f "$SESSION_LOG" "$LOG" 2>/dev/null
  echo "  log saved to $LOG"
  echo "  action trace saved to $TRACE  (survives relogin)"
}
trap cleanup EXIT

# 5. Stop the DM + any stale atlaswm so the GPU is free for a fresh master.
if [ -n "$DM" ]; then
  echo "▶ Stopping $DM (back on exit) …"
  # Abort if the stop fails — launching atlaswm while the DM still owns DRM
  # master produces misleading failures. `set -uo pipefail` (no -e) would let a
  # failed stop fall through, so check it explicitly. The EXIT trap still runs
  # (it restarts the DM, harmless if it never stopped).
  if ! sudo systemctl stop "$DM"; then
    echo "✗ failed to stop $DM — not launching atlaswm (DRM master may still be held)."
    exit 1
  fi
fi
pkill -x atlaswm 2>/dev/null
sleep 1

# 6. Run it. timeout guarantees you get the desktop back even if it hangs;
#    -k 5 SIGKILLs 5s later if it ignores SIGTERM. Output → screen + log.
echo "▶ Launching atlaswm --session for ${TIMEOUT}s  (Ctrl+C to stop sooner)"
echo "  Expect: both monitors → dark slate, then a kitty terminal tiled in."
echo "  Input works: Mod+Return spawns, Mod+hjkl focus, Mod+Ctrl+hjkl pan,"
echo "  Mod+z zoom, typing goes to the focused kitty; the mouse moves a"
echo "  cursor, click-to-focus + Mod+drag move/resize work (Task 6/6b)."
echo "  VT switching works (Task 7): Ctrl+Alt+F<n> away and back resumes."
export RUST_LOG="${RUST_LOG:-atlaswm=debug,smithay=warn}"
# Mirror the live session.log to the TTY (visible before the compositor takes
# the screen and after it exits). -n 0 skips any stale previous-run content;
# -F re-opens after atlaswm rotates session.log -> session.log.old.
tail -F -n 0 "$SESSION_LOG" 2>/dev/null &
TAIL_PID=$!
nix develop -c bash -c "timeout -k 5 ${TIMEOUT}s '$BIN' --session"

# trap cleanup runs here
