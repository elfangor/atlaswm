#!/usr/bin/env bash
# test-scanout.sh — measure DIRECT SCANOUT on the real GPU (DRM backend).
#
# ⚠️  RUN FROM A BARE TTY (Ctrl+Alt+F3 → log in), not inside your desktop:
#     it stops the display-manager to take DRM master.
#
# It runs atlaswm with `debug { trace #true }` in a TEMP XDG env (your real
# config/state are untouched), auto-launches a FULLSCREEN mpv test pattern to
# exercise the fullscreen scanout path, then prints whether the fullscreen
# window reached the primary plane (SCANOUT) or composited. Restores your DM on
# exit no matter what.
#
# Usage:  test-scanout.sh [SECONDS]            (default 45)
#         SCANOUT_CLIENT="<cmd>" test-scanout.sh   (override the exercise client)

set -uo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TIMEOUT="${1:-45}"
BIN="$REPO/target/debug/atlaswm"
TMP="$(mktemp -d /tmp/atlas-scanout.XXXXXX)"
CFG="$TMP/config"           # -> XDG_CONFIG_HOME
STATE="$TMP/state"          # -> XDG_STATE_HOME (clean trace.log)
# --session dup2's fd 2 here before tracing init — this is where the
# compositor's tracing actually lands, not on the launch redirect below.
SESSION_LOG="$STATE/atlaswm/session.log"
LAUNCH_LOG="$TMP/launch.log"
GPU_LOG="$TMP/gpu.log"
TRACE="$STATE/atlaswm/trace.log"
# Fixed (non-temp) path so you can `cat` the verdict after your desktop is back.
RESULT="/tmp/atlas-scanout-result.log"

# Default exercise client: a looping generated test pattern (mpv plays an ffmpeg
# lavfi source, no file needed). atlaswm is then asked to FULLSCREEN it via
# atlasctl — mpv's own --fullscreen request doesn't take effect here, and forcing
# it is what actually hits the fullscreen render path -> primary-plane scanout.
CLIENT="${SCANOUT_CLIENT:-mpv --really-quiet --loop=inf av://lavfi:testsrc=size=1920x1080:rate=60}"
# The window app-id used to focus + fullscreen the client via atlasctl.
APPID="${SCANOUT_CLIENT_APPID:-mpv}"

# Pre-flight: the default client needs mpv. Warn but don't abort (a custom
# SCANOUT_CLIENT may not be mpv). If the client never launches, the run reads as
# "composited" — a false negative — so surface that up front.
if [ -z "${SCANOUT_CLIENT:-}" ] && ! command -v mpv >/dev/null 2>&1; then
  echo "⚠ mpv not found on PATH — the default fullscreen client won't launch,"
  echo "  which would read as 'composited' (a FALSE negative). Install mpv or"
  echo "  pass SCANOUT_CLIENT=\"<your fullscreen client>\"."
fi

# 1. Refuse to run inside a graphical session.
if [ -n "${WAYLAND_DISPLAY:-}" ] || [ -n "${DISPLAY:-}" ]; then
  echo "✗ You're inside a graphical session. Switch to a bare TTY (Ctrl+Alt+F3)."
  exit 1
fi
cd "$REPO" || { echo "✗ repo not found: $REPO"; exit 1; }

# 2. Build first; a broken build must not cost you your desktop.
echo "▶ Building (nix develop -c cargo build) …"
nix develop -c cargo build || { echo "✗ build failed — DM left running."; exit 1; }
[ -x "$BIN" ] || { echo "✗ binary not found: $BIN"; exit 1; }

sudo -v || { echo "✗ need sudo to stop/start the display-manager."; exit 1; }

# 3. Temp XDG env: trace on + spawn an "exercise" script at startup that launches
#    the client, WAITS for its window to map (it can take ~10s+, after the
#    auto-terminal), then FORCES fullscreen via atlasctl (clients don't reliably
#    self-fullscreen here). Polling beats a fixed sleep given the slow map.
mkdir -p "$CFG/atlaswm" "$STATE/atlaswm"
EXERCISE="$TMP/exercise.sh"
cat > "$EXERCISE" <<EOF
#!/usr/bin/env bash
set -u
sh -c "$CLIENT" &
# Wait up to ~20s for the client window (app-id "$APPID"), then focus it. Falls
# through to fullscreening whatever is focused if the lookup fails (jq missing /
# different app-id).
id=""
for _ in \$(seq 1 40); do
  id=\$(atlasctl query windows 2>/dev/null | jq -r --arg a "$APPID" '.[] | select(.app_id==\$a) | .id' 2>/dev/null | head -1)
  [ -n "\${id:-}" ] && [ "\$id" != "null" ] && break
  sleep 0.5
done
[ -n "\${id:-}" ] && [ "\$id" != "null" ] && atlasctl action focus-window:"\$id"
atlasctl action fullscreen
EOF
chmod +x "$EXERCISE"
cat > "$CFG/atlaswm/config.kdl" <<EOF
debug { trace #true }
spawn-at-startup "sh" "$EXERCISE"
EOF

# 4. Find the active display-manager unit.
DM=""
for unit in greetd display-manager gdm sddm lightdm; do
  if systemctl is-active --quiet "$unit" 2>/dev/null; then DM="$unit"; break; fi
done

# 5. Always restore the DM + reap atlaswm + print the verdict on exit.
cleanup() {
  echo
  echo "▶ cleanup: stopping atlaswm, restoring the desktop …"
  pkill -x atlaswm 2>/dev/null
  pkill -x mpv 2>/dev/null
  sleep 1
  [ -n "$DM" ] && sudo systemctl start "$DM" 2>/dev/null

  echo
  # Tee the verdict to a FIXED file so you can read/paste it after relogin.
  {
  echo "==================== SCANOUT MEASUREMENT ===================="
  # Trace lines are prefixed with a `[+   t.ttt] ` timestamp by trace.rs, so the
  # match is UNANCHORED ('scanout ', not '^scanout ').
  if [ -f "$TRACE" ] && grep -q 'scanout ' "$TRACE"; then
    echo "Scanout transitions (from trace.log):"
    grep 'scanout ' "$TRACE" | sed 's/^/    /'
    echo
    if grep -q 'primary=SCANOUT' "$TRACE"; then
      echo "✅ DIRECT SCANOUT was reached (a client element hit the primary plane)."
    else
      echo "❌ No direct scanout — the fullscreen window stayed COMPOSITED."
      echo "   First confirm the fullscreen client actually appeared — if mpv was"
      echo "   missing this is a false negative (see $SESSION_LOG). If it did show:"
      echo "   phase-3 fix (e.g. mark the fullscreen element opaque, or investigate"
      echo "   format/modifier). One TTY-gated change at a time."
    fi
  else
    echo "⚠ No 'scanout' lines in $TRACE — did the trace config load and a frame render?"
    echo "  Session log: $SESSION_LOG"
  fi
  if [ -s "$GPU_LOG" ]; then
    echo
    echo "GPU utilization samples (direct scanout ⇒ compositor does ~no work):"
    sed 's/^/    /' "$GPU_LOG"
  fi
  echo "Temp dir (trace/session/gpu logs) kept for inspection: $TMP"
  echo "============================================================"
  } | tee "$RESULT"
  echo "▶ Saved to $RESULT — cat it once your desktop is back, then paste it here."
}
trap cleanup EXIT INT TERM

# 6. Stop the DM and run atlaswm in the temp env for the timeout. Run INSIDE
#    `nix develop` so the EGL/GBM/libinput/xkbcommon libs Smithay dlopens are on
#    LD_LIBRARY_PATH (a bare target/debug/atlaswm fails its runtime dlopens on
#    NixOS — same invocation as test-drm.sh). `timeout -k 5` is the hard-kill
#    backstop so the desktop comes back even if atlaswm wedges.
[ -n "$DM" ] && { echo "▶ stopping $DM …"; sudo systemctl stop "$DM"; sleep 1; }
echo "▶ running atlaswm --session for ${TIMEOUT}s (fullscreen client: $CLIENT) …"
# Launch output (pre-dup2 stderr + stray client stdout) goes to LAUNCH_LOG;
# the compositor's own tracing lands in SESSION_LOG via the --session dup2.
nix develop -c bash -c \
  "XDG_CONFIG_HOME='$CFG' XDG_STATE_HOME='$STATE' RUST_BACKTRACE=1 timeout -k 5 ${TIMEOUT}s '$BIN' --session" \
  >"$LAUNCH_LOG" 2>&1 &
ATLAS_PID=$!

# 7. Sample GPU utilization a few times while it runs (best-effort).
( for _ in $(seq 1 $(( TIMEOUT / 3 ))); do
    nvidia-smi --query-gpu=utilization.gpu,utilization.memory \
      --format=csv,noheader 2>/dev/null >>"$GPU_LOG"
    sleep 3
  done ) &
GPU_PID=$!

# atlaswm is bounded by its own `timeout`; wait for it, then stop the sampler.
wait "$ATLAS_PID" 2>/dev/null
kill "$GPU_PID" 2>/dev/null
# cleanup() runs via the EXIT trap.
