# Direct-Scanout Observability + TTY Measurement Script — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make direct scanout visible — a `debug { trace }`-gated, render-neutral per-CRTC log of whether the frame's primary plane scanned out a client element vs composited — plus a `scripts/test-scanout.sh` the user runs on a TTY to measure it with a fullscreen client.

**Architecture:** A tiny pure `ScanoutState` (derived from smithay's `RenderFrameResult.primary_element`/`overlay_elements`/`cursor_element`) is computed in the DRM `render_surface` after `render_frame` and logged **on change** (per CRTC, stored on `SurfaceData`). No render decision depends on it — the disabled path is inert. A measurement script mirrors `test-drm.sh`'s DM-stop/restore harness and drives a fullscreen `mpv` to exercise the path.

**Tech Stack:** Rust, Smithay 0.7 DRM backend (`smithay::backend::drm::compositor`), bash. Build/test via `nix develop -c cargo …`.

**Spec:** `docs/superpowers/specs/2026-06-22-scanout-observability-design.md`

---

## File Structure

| File | Responsibility / change |
| --- | --- |
| `atlaswm/src/backend/drm/scanout.rs` | NEW — the pure `ScanoutState` value type + `Display` + unit tests. |
| `atlaswm/src/backend/drm/mod.rs` | `mod scanout;`; import `PrimaryPlaneElement`; `SurfaceData.last_scanout` field (+ its initializer); compute `ScanoutState` from `render_result` in `render_surface` and log on change. |
| `scripts/test-scanout.sh` | NEW — TTY measurement harness (stop DM → run atlaswm w/ trace → fullscreen mpv → verdict → restore DM). |
| `README.md` | A short "Measuring direct scanout" note pointing at the script. |

**Test commands:** `nix develop -c cargo test -p atlaswm scanout` · gate: `nix develop -c cargo clippy --workspace --all-targets` + `nix develop -c cargo test --workspace`.

---

## Task 1: `ScanoutState` pure type + Display (UNIT-TESTABLE)

**Files:**
- Create: `atlaswm/src/backend/drm/scanout.rs`
- Modify: `atlaswm/src/backend/drm/mod.rs` (add `mod scanout;`)

- [ ] **Step 1: Create the type + tests**

Create `atlaswm/src/backend/drm/scanout.rs`:
```rust
//! Per-CRTC direct-scanout state, derived from smithay's `RenderFrameResult`,
//! for the `debug { trace }` observability: does a fullscreen window reach a
//! KMS plane (direct scan-out) or get GPU-composited? Pure — no DRM types.

/// Which planes the last frame used. `primary_scanout` true = a client element
/// was assigned to the primary plane (direct scan-out) instead of being
/// composited via the swapchain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScanoutState {
    pub primary_scanout: bool,
    pub overlays: usize,
    pub cursor_plane: bool,
}

impl std::fmt::Display for ScanoutState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "primary={} overlays={} cursor={}",
            if self.primary_scanout { "SCANOUT" } else { "composite" },
            self.overlays,
            if self.cursor_plane { "plane" } else { "composite" },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_reports_scanout_vs_composite() {
        let s = ScanoutState { primary_scanout: true, overlays: 2, cursor_plane: true };
        assert_eq!(s.to_string(), "primary=SCANOUT overlays=2 cursor=plane");
        let c = ScanoutState { primary_scanout: false, overlays: 0, cursor_plane: false };
        assert_eq!(c.to_string(), "primary=composite overlays=0 cursor=composite");
    }

    #[test]
    fn change_detection_is_inequality() {
        let a = ScanoutState { primary_scanout: false, overlays: 0, cursor_plane: false };
        let b = ScanoutState { primary_scanout: true, overlays: 0, cursor_plane: false };
        // a transition logs; steady state is silent; the first frame (None) logs.
        assert!(Some(a) != Some(b));
        assert!(Some(a) == Some(a));
        assert_ne!(None, Some(a));
    }
}
```

- [ ] **Step 2: Declare the module**

In `atlaswm/src/backend/drm/mod.rs`, near the other `mod` declarations (search for `mod render_state;` / `mod gpu_health;`), add:
```rust
mod scanout;
```

- [ ] **Step 3: Run the tests**

Run: `nix develop -c cargo test -p atlaswm scanout`
Expected: 2 tests pass (`display_reports_scanout_vs_composite`, `change_detection_is_inequality`).

- [ ] **Step 4: Confirm clippy clean**

Run: `nix develop -c cargo clippy --workspace --all-targets`
Expected: no warnings. (If a `dead_code` warning fires on `ScanoutState` because nothing outside the tests uses it yet, add `#[allow(dead_code)]` above the struct with a `// removed in Task 2 when wired` comment — Task 2 deletes it.)

- [ ] **Step 5: Commit**
```bash
git add atlaswm/src/backend/drm/scanout.rs atlaswm/src/backend/drm/mod.rs
git commit -m "feat(drm): ScanoutState — pure per-crtc scanout summary"
```

---

## Task 2: Wire scanout observability into `render_surface`

Compute `ScanoutState` from the `RenderFrameResult` and log it on a per-CRTC transition, behind `debug { trace }`. No render behaviour changes.

**Files:**
- Modify: `atlaswm/src/backend/drm/mod.rs` (`use`, `SurfaceData` field + initializer, `render_surface` body ~896–1404)

- [ ] **Step 1: Import `PrimaryPlaneElement` + the type**

In `atlaswm/src/backend/drm/mod.rs`, extend the existing compositor import (currently `compositor::{DrmCompositor, FrameFlags}` at line ~35):
```rust
        compositor::{DrmCompositor, FrameFlags, PrimaryPlaneElement},
```
And add, near the top with the other `use`s (or reference it as `scanout::ScanoutState`):
```rust
use scanout::ScanoutState;
```

- [ ] **Step 2: Add the `SurfaceData.last_scanout` field**

In the `SurfaceData` struct (`mod.rs` ~140), add a field:
```rust
    /// Last frame's scanout summary, for transition-only trace logging (so a
    /// steady-state 60 Hz stream stays quiet). `None` until the first frame.
    pub last_scanout: Option<ScanoutState>,
```
Then find where `SurfaceData { … }` is constructed (in `connector_connected`; search `SurfaceData {`) and add the initializer:
```rust
        last_scanout: None,
```
(Remove the `#[allow(dead_code)]` from Task 1 if you added it — the field now uses `ScanoutState`.)

- [ ] **Step 3: Capture `trace_on` + connector name up front**

In `render_surface` (`mod.rs:896`), `output` is cloned at ~line 914 (`let output = out_state.output.clone();`). Just after it, add:
```rust
    let conn_name = output.name();
    let trace_on = state.trace.is_enabled();
```

- [ ] **Step 4: Compute the scanout summary in the `render_frame` Ok arm**

Before the `let (presented, render_ok) = match surface.compositor.render_frame(…)` block (~line 1369), declare a side-channel local:
```rust
    let mut scanout_this_frame: Option<ScanoutState> = None;
```
Then inside the `Ok(render_result) => {` arm, as its FIRST statement (before the existing `if !render_result.is_empty`), add:
```rust
            scanout_this_frame = Some(ScanoutState {
                primary_scanout: matches!(
                    render_result.primary_element,
                    PrimaryPlaneElement::Element(_)
                ),
                overlays: render_result.overlay_elements.len(),
                cursor_plane: render_result.cursor_element.is_some(),
            });
```
(These are `matches!`/`.len()`/`.is_some()` → `Copy` values, so the `render_result` borrow ends before the existing `queue_frame` re-borrows `surface.compositor`. Do NOT keep any `&` into `render_result`.)

- [ ] **Step 5: Log on change, right after `on_present`**

The match is immediately followed (~line 1403) by:
```rust
    let post_present = surface
        .render_state
        .on_present(presented, client_committed || animating);
```
Immediately AFTER that statement, add:
```rust
    // Scanout observability: log a per-crtc transition only (quiet at steady
    // state). `state.trace` is field-disjoint from `state.backend` (which roots
    // `surface`), the same disjoint-borrow pattern the screencopy call below
    // uses with `state.screencopy_pending`. No render decision reads this.
    if let Some(new) = scanout_this_frame {
        if trace_on && surface.last_scanout != Some(new) {
            let prev = surface
                .last_scanout
                .map_or_else(|| "none".to_string(), |s| s.to_string());
            state.trace.log(&format!("scanout {conn_name}: {new}   (was {prev})"));
        }
        surface.last_scanout = Some(new);
    }
```
If the borrow checker rejects `state.trace.log` here (it should not — see the precedent comment), the fallback is to capture the `format!` string into a `let pending = …;` local in this block, update `surface.last_scanout`, and call `state.trace.log(&pending)` after the `service_screencopy(…)` call (~line 1411), where the disjoint-field pattern is already proven.

- [ ] **Step 6: Build, gate, confirm behaviour-neutral**

Run: `nix develop -c cargo clippy --workspace --all-targets` then `nix develop -c cargo test --workspace`
Expected: builds, clippy clean, all tests pass (atlaswm count unchanged from Task 1; this task adds no tests — it's render-path wiring whose effect is display-gated). Confirm the disabled path is inert: with `trace_on == false` the block only builds a `Copy` struct, compares, and updates `last_scanout` — no `format!`, no I/O.

- [ ] **Step 7: Commit**
```bash
git add atlaswm/src/backend/drm/mod.rs
git commit -m "feat(drm): log per-crtc scanout state on change (debug trace)"
```

---

## Task 3: `scripts/test-scanout.sh` — the TTY measurement harness

**Files:**
- Create: `scripts/test-scanout.sh`

- [ ] **Step 1: Write the script**

Create `scripts/test-scanout.sh` with EXACTLY this content:
```bash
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
# Usage:  test-scanout.sh [SECONDS]            (default 30)
#         SCANOUT_CLIENT="<cmd>" test-scanout.sh   (override the exercise client)

set -uo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TIMEOUT="${1:-30}"
BIN="$REPO/target/debug/atlaswm"
TMP="$(mktemp -d /tmp/atlas-scanout.XXXXXX)"
CFG="$TMP/config"           # -> XDG_CONFIG_HOME
STATE="$TMP/state"          # -> XDG_STATE_HOME (clean trace.log)
SESSION_LOG="$TMP/session.log"
GPU_LOG="$TMP/gpu.log"
TRACE="$STATE/atlaswm/trace.log"

# Default exercise client: a fullscreen, looping generated test pattern. mpv
# plays an ffmpeg lavfi source with no file needed; it requests xdg-fullscreen
# (-> atlaswm's fullscreen render path -> primary-plane scanout candidate).
CLIENT="${SCANOUT_CLIENT:-mpv --really-quiet --fullscreen --loop=inf av://lavfi:testsrc=size=1920x1080:rate=60}"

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

# 3. Temp XDG env: config with trace on + spawn the fullscreen client at startup.
mkdir -p "$CFG/atlaswm" "$STATE/atlaswm"
cat > "$CFG/atlaswm/config.kdl" <<EOF
debug { trace #true }
spawn-at-startup "sh" "-c" "$CLIENT"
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
  echo "==================== SCANOUT MEASUREMENT ===================="
  if [ -f "$TRACE" ] && grep -q '^scanout ' "$TRACE"; then
    echo "Scanout transitions (from trace.log):"
    grep '^scanout ' "$TRACE" | sed 's/^/    /'
    echo
    if grep -q 'primary=SCANOUT' "$TRACE"; then
      echo "✅ DIRECT SCANOUT was reached (a client element hit the primary plane)."
    else
      echo "❌ No direct scanout — the fullscreen window stayed COMPOSITED."
      echo "   Next: phase-3 fix (e.g. mark the fullscreen element opaque, or"
      echo "   investigate format/modifier). One TTY-gated change at a time."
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
}
trap cleanup EXIT INT TERM

# 6. Stop the DM and run atlaswm in the temp env for the timeout.
[ -n "$DM" ] && { echo "▶ stopping $DM …"; sudo systemctl stop "$DM"; sleep 1; }
echo "▶ running atlaswm --session for ${TIMEOUT}s (fullscreen client: $CLIENT) …"
XDG_CONFIG_HOME="$CFG" XDG_STATE_HOME="$STATE" RUST_BACKTRACE=1 \
  "$BIN" --session >"$SESSION_LOG" 2>&1 &
ATLAS_PID=$!

# 7. Sample GPU utilization a few times while it runs (best-effort).
( for _ in $(seq 1 $(( TIMEOUT / 3 ))); do
    nvidia-smi --query-gpu=utilization.gpu,utilization.memory \
      --format=csv,noheader 2>/dev/null >>"$GPU_LOG"
    sleep 3
  done ) &

sleep "$TIMEOUT"
kill "$ATLAS_PID" 2>/dev/null
wait "$ATLAS_PID" 2>/dev/null
# cleanup() runs via the EXIT trap.
```

- [ ] **Step 2: Make it executable + syntax-check**

Run:
```bash
chmod +x scripts/test-scanout.sh
bash -n scripts/test-scanout.sh && echo "syntax OK"
```
Expected: `syntax OK` (no parse errors). If `shellcheck` is available (`nix run nixpkgs#shellcheck -- scripts/test-scanout.sh`), address any error-level findings (warnings about `$CLIENT` word-splitting are intentional — it's a command line).

- [ ] **Step 3: Commit**
```bash
git add scripts/test-scanout.sh
git commit -m "feat(scripts): test-scanout.sh — measure direct scanout on a TTY"
```

---

## Task 4: README note + final gate

**Files:**
- Modify: `README.md` (near the `## Run as a session` / `test-drm.sh` section)

- [ ] **Step 1: Add the README note**

In `README.md`, just after the `scripts/test-drm.sh` description block (search for `test-drm.sh` in the "Run as a session" section), add:
```markdown

**Measure direct scanout.** To check whether a fullscreen window is handed
straight to a KMS plane (direct scan-out) instead of being GPU-composited, run
from a bare TTY:

```sh
scripts/test-scanout.sh        # 30s; runs atlaswm + a fullscreen mpv test pattern
```

It enables the scanout trace, drives a fullscreen client, and prints whether the
primary plane scanned out — plus GPU-utilisation samples. Override the exercise
client with `SCANOUT_CLIENT="<cmd>" scripts/test-scanout.sh`.
```

- [ ] **Step 2: Final gate**

Run: `nix develop -c cargo clippy --workspace --all-targets` then `nix develop -c cargo test --workspace`
Expected: clippy clean; all tests green (atlas-layout unchanged, atlaswm +2 scanout tests, atlas_ipc unchanged).

- [ ] **Step 3: Commit**
```bash
git add README.md
git commit -m "docs: README note for test-scanout.sh"
```

---

## Self-review notes (for the implementer)

- **The measurement is the user's job.** Land the code green; the user runs `scripts/test-scanout.sh` on their RTX 3080 and reads the verdict. Do NOT attempt to run the DRM session yourself (no GPU/TTY in this environment).
- **Behaviour-neutral by construction:** the only render-path change reads extra `RenderFrameResult` fields and (when `trace` is on) writes a log line. With `trace #false` (the default) it builds a `Copy` struct, compares, and stores it — zero I/O, no render decision touched. Confirm the existing `presented`/`is_empty`/`queue_frame`/frame-callback logic is byte-unchanged.
- **No fix here.** If the user's run shows `composite`, that opens the phase-3 fix (its own spec/plan) — do not speculatively change the fullscreen render path in this plan.
