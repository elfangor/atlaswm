# atlaswm — project context

## What this is

A Wayland compositor in Rust built around an **infinite 2D plane**: windows are
placed anywhere on an unbounded canvas, and the monitor is a viewport you pan
across it in both X and Y. Same spirit as niri's scrollable strip, but
two-dimensional. One name everywhere: project, repo, and binary are all
`atlaswm` ("atlas" informally; bare `atlas` was rejected because the MongoDB
Atlas CLI ships an `atlas` binary, which exists in nixpkgs).

Prior art in the same niche — check these before reinventing:
[driftwm](https://github.com/malbiruk/driftwm) (trackpad-first infinite canvas,
windows snap into implicit groups), [halley](https://github.com/saltnpepper97/halley)
(one infinite canvas per monitor), [vxwm](https://codeberg.org/wh1tepearl/vxwm) (X11).

## Decisions made

- **Stack:** Rust + [Smithay](https://github.com/Smithay/smithay) — pinned to an
  **upstream master commit** (`[patch.crates-io]` git rev + flake `outputHashes`),
  no fork (dropped 2026-11-30: our xwm patch is superseded upstream by PR #2271,
  our syncobj patch was a near no-op). Return to a crates.io release once one
  ships past 0.7.0.
- **License:** MIT (user wanted the most permissive option)
- **Git:** default branch is `master` (user preference — never `main`),
  remote is `github.com/elfangor/atlaswm` (public since 2026-12-05, after 0.2.1)
- **Environment:** NixOS; dev via `nix develop` (flake provides Rust toolchain
  + Smithay system deps). Commit early and often.

## Architecture & how to work

Two crates:
- **`atlas-layout`** — the pure layout core (rows → columns → cells → split/tab
  trees; groups; focus; `Viewport` pan/zoom; `anim`). **Zero Smithay deps**,
  heavily unit-tested. Treat it like a library and **TDD it** (tests live in
  `atlas-layout/src/*.rs`).
- **`atlaswm`** — the Smithay shell (backends, input, render, IPC, handlers).
- `atlasctl` / `atlas-ipc` — the JSON-over-Unix-socket control client + protocol.

Key invariants:
- **`AtlasState::sync_layout` is the single choke point.** Every action mutates
  the layout, then `sync_layout` pushes the truth into Wayland (window
  sizes/positions, focus/activation) and emits IPC events.
- **Action/Event flow:** a config verb string → `KeyAction` (the match in
  `config.rs`) → `handle_action` (`input.rs`) → an `atlas-layout` method →
  `sync_layout`. To **add a verb**: add the verb string + `KeyAction` variant
  (`config.rs`), handle it (`input.rs`), implement the layout method with tests
  (`atlas-layout`).
- **Rendering is on-demand:** `AtlasState::schedule_render` (and the
  commit-targeted `schedule_commit_render`) drives renders only when pixels
  change; DRM uses a per-crtc `RenderState`. The shared element builder is
  `output_elements`.
- **Config** is KDL at the XDG path, live-reloaded (1 Hz mtime poll, last-good
  on error). `DEFAULT_CONFIG` (`config.rs`) is the source of truth, mirrored
  verbatim into `docs/config-reference.md` with a drift-guard test.

Deeper docs: `docs/architecture.md`, `docs/mental-model.md`,
`docs/config-reference.md`, `CONTRIBUTING.md`. Per-feature design lives in
`docs/superpowers/{specs,plans}/`. **Shipped history: `docs/history.md`.**

Build/test (always via the flake):
```
nix develop -c cargo check
nix develop -c cargo test --workspace
nix develop -c cargo clippy --workspace
nix flake check   # the gate: shipped package + tests, fmt, clippy -D warnings (pre-push runs it)
```

## Environment & constraints (read before touching the GPU path)

- **GPU: NVIDIA RTX 3080 (GA102, Ampere), open kernel module, GSP enabled**,
  driver pinned via `mkDriver` in `/etc/nixos/configuration.nix` (615.78.08 as of
  2026-11-30). **That file's comments are the authoritative driver history** —
  don't duplicate versions here. Summary: the GPU hangs (Xid 62/109/31) were
  NOT the driver branch, open vs proprietary module, or GSP (all ruled out by
  controlled tests 2026-09-18); remaining suspects are platform-level (AMD
  IOMMU, PCIe ASPM, C-states). Older notes blaming 595/GSP are superseded.
- **Keyboard: azerty/fr; terminal: kitty.** Never test with bare-qwerty
  assumptions. Punctuation keysyms are NOT layout-normalized the way letters are,
  so punctuation default binds are layout-fragile.
- **Two backends:** the real login session is the **DRM backend** (greetd →
  `start-atlaswm` → `atlaswm --session`); nested dev is the **winit backend**
  under Hyprland. **Test nested first.** For any GPU/EGL/DRM change, iterate on a
  **TTY via `scripts/test-drm.sh`, one change at a time, reading
  `session.log`** — never a blind rebuild+relogin (a bad EGL change locks the
  user out; see the dmabuf-global saga in `docs/history.md`).
- **NixOS rebuild:** update atlaswm with **targeted `nix flake update atlaswm`**
  in `/etc/nixos`; a bare `nix flake update` also bumps nixpkgs → an uncached
  openblas checkPhase hang (see the `nixos-atlaswm-flake-update-gotcha` memory).
- **explicit-sync fragility:** advertising `zwp_linux_dmabuf_v1` on this driver
  requires its companion `wp_linux_drm_syncobj`; and after a peer GL client
  crashes uncleanly, new GL clients can fail to create fence contexts until a
  relogin (compositor renders fine; only new clients break).
- **Logs:**
  - Session stderr goes to `$XDG_STATE_HOME/atlaswm/session.log`. It starts
    with an `atlaswm starting rev=… nvidia=…` identity line.
  - `debug { trace #true }` writes `trace.log`. It is action-rate, safe to
    leave on.
  - Per-frame lines need `RUST_LOG=atlaswm::render=trace`.
  - The last 256 trace lines are always kept in memory and dumped to
    session.log on a panic or fatal exit (TECH-03 flight recorder).
- **Validation:** the user accepts work through **daily use, not checklists**
  (see the `validate-via-daily-use` memory). Display/feel/session behaviour is
  gated on the user's eyes; don't block progress on formal acceptance passes.

## Current state (frontier)

M1–M5 are shipped: atlaswm is the user's **daily-driver greetd session** on the
dual-monitor RTX 3080. Tiling/planes/tags/gather/summon/overview/rules,
resize, zoom, IPC + waybar integration, layer-shell, XWayland (feature-complete
0–3), secure lock + auto-lock, screen sharing (Meet confirmed), and viewport +
window-move/size **animations** all work. See `docs/history.md` for the full log.

Recently shipped (2026-06-26): **monitor hotplug** — connector add/remove handled
at runtime; pure camera model (unplug never moves the survivor's view or the
scene); stable `OutputId`; last-known view (plane + pan/zoom) restored on replug,
keyed by connector name; whole-GPU removal + empty-output guard. Also: **watchdog
VT-pause fix** — the GPU-hang watchdog no longer trips while sitting on a TTY.

Recently shipped (2026-06-23): **per-output render scheduling** (a chatty client
on one monitor no longer drives every monitor at 60 fps) and **multi-column
second-row move/eject** (`move` slides the row as a unit, `eject` pops a window
into its own row).

Open / watch:
- **Website redesign (2026-12-05):** try path, home page, four doc families,
  Compatibility page, Troubleshooting by symptom; pushed (878fc1b) and
  deployed the same day, ahead of 0.2.2 (owner's call). Open: the owner's
  checks on a few Compatibility cells, and the deferred minors in the
  `website-redesign-2026-12` memory
  (`docs/superpowers/{specs,plans}/2026-12-05-website-redesign*`).
- **0.2.0 and 0.2.1 released (2026-12-05).** User-facing changes go under
  `## [Unreleased]` in `CHANGELOG.md`; release steps are in `CONTRIBUTING.md`;
  `scripts/sync-website-changelog.sh` copies it to the website without the
  `### Security` sections (a test checks). Both tags and GitHub releases
  exist; the site was redeployed after 0.2.1. The repo went public the same
  day. History rewritten twice before that: no commit dated Mon–Fri
  09:00–19:00 Paris, and the server details scrubbed (never put them back;
  they live in the `website-deploy-private` memory). Local Zola is 0.23 (nixpkgs), and it rejects the
  templates' top-level `set`; build with the pinned 0.22.1 image (see
  `website/README.md`).
- **2026-12-05 external review** (A1–A8, outside reviewer): A1/A4 session
  scripts (now experimental), A3 refused IPC actions, A5, A6 README, A8
  BUG-51 fixed the same day (`docs/history.md`). Open: A7 (one per-output
  view for render/hit-test/callbacks, cf. #42). CI and SECURITY.md declined.
- **2026-12-05 audits** (security + code quality): SEC-09 to SEC-15 and
  BUG-63/64 are fixed on master the same day; the reports, with a status
  section, are in `docs/reviews/2026-12-05-*`. Open: SEC-17..29, PROC-02,
  QUAL-*. The owner-triaged UX batch from that day (quit cancel, on-demand
  layer focus, resize fixes) is in `docs/history.md`; the input-path parts
  (clicks, drags) could not be driven nested and ride daily use.
- **Screen-share regression fix, deployed 2026-12-05.** xdg-desktop-portal now
  requires `graphical-session.target`, so atlaswm starts and stops a shipped
  `atlaswm-session.target`. This needs the package in
  `environment.systemPackages`. After the reboot the portal started on its
  own. Still to confirm: a real share, and the stop at logout (look for
  `Stopped target atlaswm compositor session` in `journalctl --user -b -1`).
  Deploying needs a **reboot**: a relogin keeps the old build.
- **2026-12-04 improvement reviews** (owner-triaged):
  `docs/reviews/2026-12-04-{technical,functional}-review.md`. Plane mirroring
  across monitors is **intentional**. TECH-01 (the `nix flake check` gate) is
  pushed. The batch below was **TTY-validated 2026-12-04** on the go/no-go
  items (bring-up, physical keys + marks, F1 help, config-error banner, live
  144 Hz on DP-1) and pushed; the rest of `docs/testing-checklist.md` §0 rides
  the daily-use time-box:
  - FUNC-01: `mode=`, 144 Hz.
  - FUNC-11: `vrr=`.
  - FUNC-03: dialogs float.
  - FUNC-05: spatial `focus-output`, `window-to-output`.
  - BUG-60/62: the other monitor's plane.
  - FUNC-09 step 1: touchpad toggles.
  - FUNC-02 + BUG-20: config-error banner, xkb validation.
  - FUNC-33: shortcuts-inhibit.
  - TECH-03: flight recorder, build identity.
  - FUNC-12: focus-back / plane-back.
  - TECH-02: layout invariants + fuzz.
  - BUG-24/40/42: layout focus/float fixes, fuzz-guarded.
  - FUNC-04: activation hand-off + urgency.
  - **Keybind track (breaking):** physical-key binds, `noun-verb` rename
    (no aliases), prompt mark verbs, on-demand help (`help-toggle`: F1 in a
    submap, the cheatsheet at root; the owner rejected an always-on panel),
    `query binds`, recent windows, layered defaults. The owner config was
    migrated as `~/.config/atlaswm/config-next.kdl` (`test-drm.sh` uses it via
    `ATLASWM_CONFIG`); it becomes `config.kdl` on install.
  - BUG-46: configurable min size. FUNC-09: gestures. FUNC-34: tablet.
    (FUNC-06 minimap + edge hints: built, then removed by owner choice.)
- **2026-11-30 upgrade batch — merged; bring-up OK on DRM** (the 2026-12-04
  TTY runs): cargo update, nixpkgs bump, smithay → upstream master pin (fork
  dropped), SEC-07 lock fix, Discord explicit-sync release fix
  (`release_gate`), client-buffer scanout (`NodeFilter::All`). Still to run:
  `scripts/test-scanout.sh` and a native-Wayland Discord typing test; see the
  `deps-upgrade-2026-11` memory for what to watch.
- **Animations remaining:** window **close** (needs a buffer snapshot — open
  shipped 2026-06-23), and move/swap/eject **reflow** (each rides the shipped
  animation enabler).
- **Direct scanout (gaming/perf):** fullscreen composited because client buffers
  were never scan-out eligible (exporter import node `None`); `NodeFilter::All`
  merged 2026-11-30, awaiting `test-scanout.sh`. Overlay planes are allowed too —
  first knob if glitches. See the `scanout-fullscreen-composites` memory.
- **Render-scheduling idle win** is real but the idle-wakeup *drop* is still
  unmeasured end-to-end (`render-scheduling-idle-test-pending` memory).
- ~~Discord native-Wayland stability~~ **looks resolved (2026-06-23):** Discord
  ran native-Wayland (`--ozone-platform=wayland`) for 27 min, tiled + tracked,
  zero crashes — the 2026-06-14 ~10 s freeze is gone (almost certainly the
  explicit-sync acquire-fence blocker `ffa9ccd` + dmabuf-with-syncobj `a8461c5`).
  Keep an eye on it, but no longer an open investigation. The separate
  **typing-flicker** (early explicit-sync release) fix was rebuilt 2026-11-30
  (the July one never took effect) — awaiting a native-Wayland typing test.

## Roadmap (forward-looking; user-requested beyond the spec)

- **Keybind redesign** — the M2-era chords (`Mod+Ctrl+Shift+…` "force", etc.)
  are empirical placeholders, not the final UX. Do the full redesign now the
  verb set is largely complete; `mod "auto"` + submaps already exist.
- **Eye candy (remaining):** window **close** + reflow animations; urgent
  border colour. (Pan/zoom/window-move/size easing + window **open** shipped.)
- **Interaction-feedback:** the visual layer (resize-target + seam highlights)
  and the bar half (`atlasctl subscribe` + `contrib/waybar/atlas-submap`) ship;
  optional polish = a numeric size readout, a "you are gathering tag X" affordance.
- **Plane anchors → spawn-at-anchor:** anchors navigate today; spawning a window
  at an anchor (per-spawn bind and/or a window rule "app X opens at anchor Y")
  is the deferred half. Reuses the `RuleMatcher`.
- **Gaming/perf:** direct scanout (above); **tearing-control deferred** —
  smithay 0.7's `DrmCompositor` can't async-flip, so `wp_tearing_control` would
  be a cosmetic no-op; needs upstream smithay support first.
- **Per-window / per-app screen-share:** today's capture is whole-output only
  (`zwlr_screencopy`), so a screencast picker offers monitors, never individual
  windows (confirmed: Discord shares the full screen, not a selected app).
  Window-selection needs `ext-image-copy-capture-v1` (toplevel capture sources)
  + `ext-foreign-toplevel-list-v1` (so the portal can enumerate windows) + a
  portal speaking the newer protocol (xdpw 0.8.2 is wlr-screencopy/output-only).
  Side-benefit: `foreign-toplevel-list` also unlocks taskbar/window-switcher
  clients and the "fullscreen detection" the session.log warns about. Medium
  protocol addition. Workaround meanwhile: fullscreen the app + share the monitor.
- **Resize content-lag:** mouse-resized client *content* fills in only on
  release — primary suspect is kitty's `resize_debounce_time` (compositor sends
  a configure every frame). Config-throttling configures is good hygiene but
  won't fix the kitty debounce; decide after the user's `resize_debounce_time 0`
  test.

## Documentation milestone (end phase, before any public release)

A dedicated docs pass for two audiences. Standing rule: keep `README.md` /
`CLAUDE.md` / `docs/` current as we go, so the pass is consolidation, not
archaeology.
- **User docs:** getting started (flake install, nested vs DRM session), the
  mental model (plane/viewport/rows/columns/cells/tabs/splits/floats, with
  diagrams), full config reference (already generated + drift-guarded), keybind
  cheatsheet, troubleshooting/FAQ (nested quirks, NVIDIA notes).
- **Developer docs:** architecture overview (the `atlas-layout`/`atlaswm`
  boundary, `sync_layout` choke point, Action/Event flow), `cargo doc` polish
  for `atlas-layout`, a how-to-add-a-verb walkthrough, the testing strategy
  (TDD in the layout crate, daily-use acceptance for the shell), `CONTRIBUTING.md`.
