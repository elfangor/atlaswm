# Quickshell-bar branch review — 2026-07-22 (feat/quickshell-bar @ cacaae7, merged to master)

Post-merge review of the `feat/quickshell-bar` branch (the laptop Quickshell
bar + the three compositor/tooling fixes that rode along). Run as 6 finders
(5 correctness angles + 1 cleanup) with an independent adversarial verifier
per finding: 44 candidates, 40 verified, 4 refuted, collapsing to 24 distinct
defects; the 15 most severe are tracked here.

**Scope note.** The bar is deployed on the **Debian laptop only** (per the
design spec, the desktop keeps waybar until promotion). Items marked
*desktop-promotion blocker* are harmless today but must be fixed before the
bar runs on the RTX 3080 desktop. The compositor-side items (QS-05, QS-06)
affect the desktop workflow **now**.

**Method note.** Static analysis; QML has no unit-test harness (per the spec,
validation is `qs -p` smoke checks + daily use on the laptop). Fixes below are
code-verified but await laptop validation.

## Status board

| ID | Sev | Area | Item | Status |
|----|-----|------|------|--------|
| QS-01 | 🔴 security | PowerMenu | Lock/suspend run as *attached* qs child processes — a qs crash/restart kills swaylock and `maybe_cancel_dead_lock` silently **unlocks the session** | ✅ fixed 2026-07-22 (execDetached; pending laptop check) |
| QS-02 | 🔴 promo-blocker | AtlasIpc | `atlasctl` resolved only at literal `~/.local/bin/atlasctl`, PATH never consulted — bar's atlaswm integration dead on the NixOS desktop, 2 s respawn loop | ✅ fixed 2026-07-22 (PATH lookup, ~/.local/bin prepended) |
| QS-03 | 🔴 promo-blocker | shell.qml | Tray hardcoded `visible: name === "eDP-1"` — no tray on any machine without a laptop panel | ✅ fixed 2026-07-22 (first screen) |
| QS-04 | 🟠 promo-blocker | BrightnessControl | No availability guard (cf. BatteryControl's `visible: present`) — bogus "0%" widget + a failing `brightnessctl` respawned every 5 s on the desktop | ✅ fixed 2026-07-22 (`Brightness.present` gates widget + poll) |
| QS-05 | 🟠 high | scripts | tracing→stderr means `--session` logs land in `session.log` *before* the scripts' captures — `test-drm.sh` / `test-scanout.sh` record empty logs; a healthy TTY run reads as a hang | ✅ fixed 2026-07-22 (scripts tail/copy session.log) |
| QS-06 | 🟠 high | compositor IPC | `OutputPlane` emitted only from `switch_plane` — plane close / monitor replug leaves a bar's per-output plane indicator stale (highlights nothing, or the wrong output's plane). Fix belongs compositor-side: emit on close/hotplug re-point too | ✅ fixed 2026-07-22 (diff-based emit in sync_layout, keyed by `OutputId`; extra call after close_active_plane's re-point) |
| QS-07 | 🟠 high | Brightness | `setProc.running = true` is a no-op while running → slider drags collapse to their first sample; wheel steps compound from the stale value | ✅ fixed 2026-07-22 (queue latest + `target`; pending laptop check) |
| QS-08 | 🟠 high | Net | Same `running = true` drop in `connectTo()` — a second connect click while nmcli runs is silently discarded | ✅ fixed 2026-07-22 (queue latest; pending laptop check) |
| QS-09 | 🟡 med | Net | nmcli terse `\:` escaping never unescaped — SSIDs containing `:` display wrong and can never be connected to | ✅ fixed 2026-07-22 (`splitTerse` unescapes `\:`/`\\`) |
| QS-10 | 🟡 med | Net | `connectTo()` has no password path and surfaces no errors — every new secured network fails silently (popup just closes) | ◐ partial 2026-07-22: errors surfaced in the popup, in-flight indicator, `connectTo(ssid, password)` API. Inline password *entry* deferred — popup keyboard input needs compositor popup-grab support (issue #40); until then the error says "connect once via nmcli/nmtui" |
| QS-11 | 🟡 med | Popup | Right-edge clamp calls `mapToItem()` inside a binding QML doesn't track — popups reopen at stale positions after the bar row reflows | ✅ fixed 2026-07-22 (imperative reposition() at open) |
| QS-12 | 🟡 med | Popup | No dismissal path: no click-outside / Escape / grab; multiple popups can sit open at once | ◐ partial 2026-07-22: single-open via `Popups` coordinator (opening one closes the other). Click-outside/Escape deferred — needs compositor popup-grab support (issue #40) |
| QS-13 | 🟡 med | MediaPlayer | `player` binding prefers whichever isPlaying → pausing re-binds the widget to another MPRIS player mid-interaction | ✅ fixed 2026-07-22 (sticky pick() on list/playback signals) |
| QS-14 | 🟡 low | Brightness | Minimum clamps to 0% — a scroll/drag can switch the backlight fully off (black screen, recover blind) | ✅ fixed 2026-07-22 (1% floor) |
| QS-15 | 🟢 cleanup | Net | 10 s status poll chains into `nmcli … wifi list`, which can trigger hardware scans (latency spikes + battery) — use `--rescan no` for the background refresh | ✅ fixed 2026-07-22 (`--rescan no` background, `auto` on popup open) |

## Refuted by the verify pass (no action)

- `xdg_shell.rs` unconstrain-layer-popup "gives up before layer map" — the
  window doesn't exist (layers map synchronously at surface creation).
- `xdg_shell.rs` "overwrites client-positioned popup geometry" — smithay's
  `get_unconstrained_geometry` respects the client positioner when it fits.
- PowerMenu shared-runner drop — power actions are terminal (lock is the only
  long-lived child and pre-dates any second action mattering).
- nmcli locale-dependent parsing — `-t` terse values are not localized.

## Omitted beyond the 15-cap (known, low)

Cosmetic clock lag (10 s timer / minute display), battery-percent rounding,
stale gather/summon badges on IPC disconnect, the plausible-but-unverified
`$XDG_SESSION_ID` logout gap, duplicated tracing chain in `main.rs`,
layer-lookup reimplementation in `xdg_shell.rs`, stale Popup comment, demo-bar
duplication, unrelated cargo-fmt churn in `resize.rs`/`drm/mod.rs`.
