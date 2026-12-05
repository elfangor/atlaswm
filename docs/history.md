# atlaswm — shipped history

Condensed changelog. Full detail for each item lives in its dated spec/plan
under `docs/superpowers/{specs,plans}/` (same `YYYY-MM-DD-<slug>` name) and in
git; hard-won runtime findings live in the Claude memory files. Newest first.

Status note: items are recorded here once shipped. atlaswm is **validated
through daily use**, not per-item checklists — so "shipped" here does not imply
a formal acceptance pass.

## 2026-12-05
- **0.1.0 and the public release** — versioning starts: `CHANGELOG.md` (Keep a
  Changelog, semver), a website Changelog page kept identical by a test,
  `atlaswm --version`, the flake reading the version from `Cargo.toml`, and
  the release steps in `CONTRIBUTING.md`. A pre-publication audit found no
  secrets in the history; the server details left the website README, and
  the web fonts got their OFL texts. Website: a feature overview and five
  feature pages (multi-monitor, input, appearance, apps and games, session)
  in en/fr/es; French and Spanish links stay in their language; stale pages
  and the landing snippets fixed, and `website_config_snippets_parse` keeps
  every config example on the site loadable. Branch `chore/public-release`.
- **Code-quality pass (TECH-20)** — unused xdg-activation tokens are pruned;
  one tested lock/inhibitor escape filter; doc comments back on their items;
  five small consolidations (plane args, keymap compile, view glide capture,
  tagging, view-mode predicate). Branch `chore/review-cleanups`.
- **Screen-sharing regression fix** — since the 2026-11-30 nixpkgs bump,
  xdg-desktop-portal requires an active `graphical-session.target`, which
  atlaswm never activated. As a result the portal failed to start in every
  session. atlaswm now starts a shipped `atlaswm-session.target`
  (`BindsTo=graphical-session.target`) at login and stops it at exit. The unit
  installs to `share/systemd/user`; NixOS picks it up from
  `environment.systemPackages`.

## 2026-12-04 — held items promoted by the daily-use time-box
Shipped June–July and held as "pending validation". They were promoted under the
time-box rule (about 2 weeks of daily use with no regression reported). Ship dates
are in brackets.
- **XWayland input positioning** [06-24] — X11 windows are configured at their
  output-local position, not their unbounded plane position, so the fixed
  1920×1080 X screen can reach them. Includes the fullscreen screen-space
  hit-test. `52b9a77..262a79c`, `5e65447`. `…/2026-06-24-xwayland-input-positioning*`
- **XWayland globally-active keyboard focus** [07-01] — keyboard focus is now a
  `KeyboardFocusTarget` enum, so X11 windows are focused as an `X11Surface` and
  get `WM_TAKE_FOCUS`. Before this, PoE2 got the mouse but no keyboard. `d6621a0`
- **Output logical position** [07-01] — each output advertises its `global_pos`
  as its xdg-output logical position, which fixes `grim -g "$(slurp)"` across
  two monitors. `Space` mapping is untouched. `f3c41f6`
- **Tiled states honor slot size** [07-01] — tiled toplevels get
  `Tiled{Left,Right,Top,Bottom}`, so self-sizing clients such as Firefox
  restoring a session fill their slot. `eeeb7a0`
- **Review fixes 07-02** — client connect/dispatch failures no longer panic;
  the last good config is kept on any read error; zombies are reaped; `DISPLAY`
  is passed via `Command::env`; IPC logs why it drops a client; docs for the
  trust model and the panic policy; `none` unbind verb. `3e946e2..a3f334b`
- **Critical review fixes 07-04** — BUG-01..08 from
  `docs/reviews/2026-07-04-repo-review.md`:
  - lock focus escape;
  - stale-`PlaneId` crash;
  - hotplug global leak and atomic bring-up;
  - scratchpads dismissed on output cross (design choice: dismiss on cross,
    not home-plane tracking);
  - lock surface sized logically.

  `99a6ddc`, `14c0794`, `96c7b16`
- **Review + perf batch 07-15** — SMELL-A refactor, PERF-01/02/03/05/06/14,
  BUG-09/11..19. See `docs/reviews/2026-07-15-*`. `df0b7ed..0b672b3`
- **Pointer acceleration config** [07-06] — `input { mouse {} touchpad {} }`
  `accel-speed`/`accel-profile`, applied at device add and on live reload.
  `1f4c183..c4c4a8e`. `…/2026-07-06-pointer-accel-config*`

Still held: HiDPI output scale (never exercised), the Quickshell bar (not in
use), and the 2026-11-30 upgrade batch (less than 2 weeks old).

## 2026-07-10
- **Lock × popup-grab fix** — popup grabs introduced a lock regression:
  smithay's `PopupKeyboardGrab` ignores `set_focus` while active, so locking
  with a context menu open left keyboard input flowing to the pre-lock popup
  client (the lock handler's focus clearing was silently swallowed). `lock()`
  now FIRST dismisses the retained popup chain (`state.active_popup_grab`,
  `ungrab(All)` — same popup_done path as click-outside) and forcibly unsets
  the seat keyboard/pointer/touch grabs (also cancelling a mid-drag
  move/resize) before any focus change. VT-switch recovery and the deferred
  ack barrier are unchanged. Not unit-testable (needs a real seat) — live
  test: open a GTK/Firefox menu, lock with it open, confirm the menu dismisses
  and typing reaches only the locker.
- **Popup grabs** (`3196a18`) — the M2-era TODO closed: xdg popup grabs now go
  through smithay's PopupKeyboardGrab/PopupPointerGrab, so context menus
  dismiss on an outside click and keyboard input routes into menus (nested
  menus re-grab; foreign grabs dismiss the chain). Never granted while the
  session is locked. Needs nested + daily-use validation.
- **Tooling decisions** (user-picked): rustfmt adopted with
  `use_small_heuristics = "Max"` + one-time reformat (`b67faa2`); committed
  `.githooks/pre-push` runs test/clippy/fmt via the flake (`d855f2b` —
  `git config core.hooksPath .githooks` once per clone); memmap2 bumped +
  cargo-audit in the dev shell with the two build-time-only quick-xml
  advisories as justified ignores in `.cargo/audit.toml` (`6ccc504`).
  Idle-inhibit visibility deliberately left as-is (user decision).
- **External-review hardening pass** — six fixes from a verified third-party
  review (analysis in session; each with a TDD'd pure core where one exists):
  - **ext-session-lock ack barrier** — `locked` is now sent only after a frame
    rendered while locked has been *presented* on every output (`lockack`
    module; DRM tags the queued frame and confirms on its vblank, winit on
    submit, teardown drains). Previously it was acked instantly with no render
    scheduled, so a stalled locker could leave the desktop visible while
    "locked". `7f900ee`
  - **VT-switch works while locked** — `KeyAction::allowed_while_locked`
    (VtSwitch only) carved through both locked guards; the promised stuck-locker
    recovery now actually exists. `c5caef4`
  - **Hotplug connectivity ≠ crtc assignability** — `hotplug_rescan` no longer
    treats "got no crtc assignment" as "unplugged" (it tore down live monitors
    when connected ≥ free crtcs, and could flake bringing up an extra monitor);
    pure `hotplug_diff` by connector name, vanished torn down before newcomers
    are assigned, survivors never re-assigned. `bf6af2b`
  - **restore-session.sh injection** — client-controlled app-ids no longer
    reach `sh -c`; default path demands a plain executable name and execs
    directly (verified with a crafted malicious session file). `2b167dd`
  - **Screencopy: unplug fails parked captures** (`ee3660d`) and **checked
    region arithmetic** (adversarial i32 coords panicked debug builds; a
    wrapped sum could *pass* release bounds) (`5e59af3`).
  - Deliberately deferred: idle-inhibit visibility semantics (design question —
    what does "visible" mean on an infinite canvas?), winit render unwraps
    (dev-only fail-fast), CI + rustfmt decision, lockfile refresh.
- **Re-review round (same day)** — the reviewer verified the six fixes complete
  and found four follow-ups on the new code, all confirmed and fixed:
  - **Client cursor over the lock screen** — `lock()` now resets
    `cursor_status` to the trusted named cursor (a pre-lock client cursor
    surface composited over the lock frame and was acked as secure). `ba792e6`
  - **Locker death pre-ack soft-brick** — smithay fires no handler for a
    pre-locked destroy/disconnect; the ack paths refuse dead lockers and a
    1 Hz `maybe_cancel_dead_lock` cancels + restores. Post-ack death still
    keeps the session locked (protocol requirement). `ba792e6`
  - **Lock barrier × hotplug** — `LockAck::output_added` registers incoming
    connectors before teardown so a monitor swap can't complete the ack early;
    failed bring-ups are drained. `0da0e0b`
  - **DRM read errors ≠ disconnection** — `connected_connectors` returns
    `Result`; an incomplete enumeration aborts the rescan instead of blanking
    live monitors. `0da0e0b`

## 2026-06-26
- **Monitor hotplug** — connector add/remove now handled at runtime. The model
  is: planes are the persistent scene; outputs are cameras. Unplugging a monitor
  tears down its camera and never touches the scene — a surviving output's view
  never moves, windows never move. Outputs carry a stable `OutputId` (replaces
  Vec-index identity), so each connector's last-known view (attached plane +
  pan/zoom) is remembered and restored automatically on replug, keyed by
  connector name. Whole-GPU removal (`UdevEvent::Removed`) tears every camera
  cleanly; an empty-output guard makes the last-monitor teardown a safe headless
  no-op rather than a panic.
- **Watchdog VT-pause fix** — the GPU-hang watchdog no longer counts render
  failures while the DRM session is paused (VT switched away), so sitting on a
  TTY no longer accumulates failures and trips the "GPU unrecoverable" exit to
  greetd. `d9ff707`

## 2026-06-24
- **Fullscreen pointer hit-test fix** — a fullscreen window is rendered
  screen-space at the output origin (over the bar), but `surface_under` routed
  it through the plane transform `(local - content_offset)/zoom`, so clicks /
  text selection landed ~a waybar-height too high. Now hit-tested in
  output-local `screen` coords like a layer surface (also fixes the zoomed
  case). `5e65447`
- **`focus-output:N` verb** — keyboard "select screen N" (1-based): sets the
  active output so focus/spawn/pan/zoom act on it, mirroring a pointer-cross
  (active plane follows) without warping the cursor. `021b455`
- **Keyboard LEDs (Num/Caps/Scroll Lock)** — the DRM session now drives the
  physical keyboard LEDs: `SeatHandler::led_state_changed` (was a no-op) →
  libinput `led_update` on keyboards tracked via DeviceAdded/Removed. winit
  no-ops (host owns LEDs). `41bfa4f`

## 2026-06-23
- **Per-output render scheduling** — a client committing on one monitor no
  longer forces every monitor into a 60 fps empty-frame loop. Per-output
  `committed_since_render` + `schedule_commit_render` (resolves a surface to its
  window's plane, arms only the outputs showing it). `fa8ba69`
- **Multi-column second-row move/eject** — `move` (Mod+Shift+h/l) slides a
  two-window second row as a unit under the top columns; `eject`/force pops a
  window out into its own row. Generalised `snap_row_offset`. `92611e8`
- **Overview wallpaper backdrop** — the global overview now renders the
  Background layer (swaybg) full-size behind the plane mini-canvases, so empty
  planes / gaps / behind-windows show the wallpaper instead of black
  (`render::overview_backdrop`). `57a6db1`
- **`fit-toggle` verb** — one key flips standard ↔ per-plane fit-plane (fit if
  not fit, else reset to 100%). Documented in DEFAULT_CONFIG; pairs with
  `overview-toggle` for a clean two-key overview UX.
- **Window open animation ("pop in")** — a newly-mapped app window fades +
  scales in (0.9→1.0, alpha 0→1); reuses `animations{}`; `OpenAnim`
  (atlas-layout) + `window_open_anims` + the 3b per-window render path. Open
  only — close stays out of scope (needs a buffer snapshot). Spec/plan:
  `…/2026-06-23-window-open-animation*`.

## 2026-06-17
- **#8 dmabuf global re-shipped + TTY-validated** — DRM now advertises
  `zwp_linux_dmabuf_v1` **with** its required companion `wp_linux_drm_syncobj`
  (explicit sync); without the latter, advertising dmabuf broke nvidia EGL
  (kitty wouldn't spawn — see `955a19a` revert). `e02e68f`. Meet screen-share
  confirmed working in-session. (`handlers/syncobj.rs`, `create_drm_syncobj_global`.)
- **explicit-sync acquire-fence blocker (Phase 2)** — per-surface pre-commit
  hook defers a commit until its acquire fence signals; fixes intermittent
  tearing/blinking. `93b3f01`
- **Window size scale (3b)** — a tiled window whose slot size changes scales its
  content old→new, composing with 3a's slide. `…/2026-06-17-window-size-scale-3b-design.md`
- **tearing-control** — investigated and **deferred**: smithay 0.7's
  `DrmCompositor` can't async-flip, so `wp_tearing_control` would be a cosmetic
  no-op. Don't advertise until atlaswm can actually tear.

## 2026-06-16
- **Render scheduling (#22+#23)** — render only when pixels change; replaced the
  ~60 Hz DRM idle poll + winit per-frame redraw with `schedule_render` +
  per-crtc `RenderState`. `…/2026-06-16-render-scheduling*`
- **Animation enabler + viewport pan easing** — pure `atlas-layout::anim`
  (`Easing`, `AnimClock`); scroll-to-focus pan glide. `…/2026-06-16-animation-enabler*`
- **Zoom easing** — zoom ladder/fit/reset glide; pan+zoom unified under one
  `ViewAnim`/`AnimClock`. `…/2026-06-16-zoom-easing*`
- **Window position slide (3a)** — tiled windows slide to new positions on
  move/swap/eject/reflow (`PointAnim`). `…/2026-06-16-window-move-slide*`
- **GPU-hang resilience** — sustained render failure (>5 s, GPU-wide) exits
  cleanly to greetd instead of an opaque freeze. `…/2026-06-16-gpu-hang-resilience*`
- **Built-in auto-lock** — `idle { timeout command }` spawns a locker on idle
  (idle-inhibit holds it off). `…/2026-06-16-auto-lock*`
- **Screen sharing (wlr-screencopy)** — #1 shm output capture, #2 dmabuf
  zero-copy, #3 cursor-exclusion (`overlay_cursor`), #4 portal activation-env
  fix (`934c14d`). `…/2026-06-16-screencast-*`
- **Screencopy version-gating + region capture** — grim (v1) + wf-recorder
  confirmed in-session. `…/2026-06-16-screencast-region-and-version-gate*`

## 2026-06-15
- **Window marks** (vim-style, local/global scope) `…/2026-06-15-window-marks*`;
  **text rendering + jump-to-window label overlay** (fontdue) `…/2026-06-15-jump-to-window*`.
- **Resize ratios + cycles** (`width-set`/`height-set`/`*-cycle`) `…/2026-06-15-resize-ratios*`.
- **Disconnected groups / free placement** `…/2026-06-15-disconnected-groups*`;
  **group bulk-move + group tag** `…/2026-06-15-group-move-tag*`.
- **Interaction-feedback visuals** — resize-target highlight
  `…/2026-06-15-resize-target-highlight*`; seam/quadrant highlight
  `…/2026-06-15-seam-highlight*`.
- **Submap UX** — one-shot + toggle-exit `…/2026-06-15-submap-ux*`.
- **Pointer constraints** (lock/confine, mouse-look) `…/2026-06-15-pointer-constraints*`;
  **idle-notify + idle-inhibit** + the `CalloopData→AtlasState` loop refactor
  `…/2026-06-15-idle-notify-inhibit*`.
- **XWayland Phase 2** (fullscreen/move/resize requests, live titles) and
  **Phase 3** (clipboard + primary selection bridged both ways). XWayland is
  feature-complete (Phases 0–3).
- **Close-edge empty-space fix** — `Viewport::settle_to_content`.

## 2026-06-14
- **🎉 Greeter session live (M5 end goal)** — atlaswm runs as the real
  greetd-selected Wayland session on the RTX 3080; full dual-monitor daily-drive
  confirmed (waybar, cursor, dunst, swaybg, per-monitor plane indicators).
- **M5 multi-output (Phase 3)** — combined screen space + roaming pointer (3a,
  `239bf1c`), config output positions (3c, `d4ec2cb`), per-output plane
  attachment (3d, `2a9c58f`+`52400b6`), per-output plane over IPC (3d-3,
  `e99d850`+`90ea1dd`). `…/2026-06-14-m5-phase3-*`
- **M5 Phase 4** greeter session packaging (flake `packages.default`,
  `wayland-sessions/atlaswm.desktop`, `start-atlaswm`). `7e10ff5`
- **XWayland Phase 0+1** — server + `X11Wm`, X11 windows tile; nested-confirmed
  (`2ad481b`+`2cd1e31`+`14e4839`). `…/2026-06-14-xwayland-design.md`, `…/2026-06-14-xwayland.md`
- **wlr-layer-shell** (bars/panels/launchers anchor; exclusive zones) `…/2026-06-14-layer-shell-design.md`.
- **spawn-at-startup** + **`spawn:<cmd>` bind** (`bdf3978`); **backend-aware
  `mod "auto"`** (`62f949f`).
- **Protocols** — primary-selection (`6d71dc0`), wlr-data-control (`9043596`),
  wp_viewporter (`2385094`), relative-pointer (`7cfaa47`), xdg-system-bell,
  secure lock screen / ext-session-lock (`6a29bad`).
- **Appearance** — focus/unfocused borders + gaps (`f1b0a51`+`4a5a8ad`);
  border/gaps consistency on divergent outputs (`b515017`).
- **Fullscreen fix** (`d0f392d`); **frame callbacks to layer surfaces**
  (`4ae546e`); fullscreen over IPC.

## 2026-06-13
- **M5 Phase 0** viewport extraction (`Viewport` off per-plane `Layout` onto
  one output-owned value) `…/2026-06-13-m5-phase0-viewport-extraction.md`;
  **Phase 1+2 Part A** backend abstraction (`Backend` enum, `Vec<OutputState>`);
  **Part B** DRM bring-up (libseat/udev/GBM/EGL/GLES, modeset, libinput, cursor,
  VT switch) — hardware-confirmed on the RTX 3080. `…/2026-06-13-m5-phase12-drm-bringup.md`
- **M4** — multiple planes (4a, `…-m4a-planes*`), tags (4b), gather (4c),
  summon (4c-2), global overview + drag (4d-1/4d-2), window rules + auto-tagging
  (4-rules, map-on-commit refactor). `…/2026-06-13-m4*`
- **plane-anchors** (named viewport positions) `…/2026-06-13-plane-anchors*`.

## 2026-06-12
- **M3** — resize (3c, `…-m3c-resize*`), IPC + `atlasctl` (3d, `…-m3d-ipc*`),
  zoom ladder + fit-plane overview (3e, `…-m3e-zoom*`), action trace
  (`…-action-trace*`).

## 2026-06-11
- **M1** nested winit compositor — `atlas-layout` pure core + `atlaswm` shell
  (Smithay 0.7, ported from smallvil). `…/2026-06-11-m1-nested-compositor*`;
  core model spec `…/2026-06-11-core-model-design.md`.
- **M2** — client polish/SSD/dmabuf (2a), 2D sheet + keyboard move (2b), WM tabs
  (2c), recursive split/tab trees (2d), floating + fullscreen + pointer grabs
  (2e).
- **M3a** KDL config + live reload (`…-m3a-config*`); **M3b** submaps
  (`…-m3b-submaps*`).

## Notable reverts / lessons
- `365aa9a` dmabuf global **reverted** (`955a19a`) — broke nvidia EGL without
  explicit sync; re-shipped correctly as `e02e68f`. glvnd nvidia-pin (`d518538`)
  reverted (`cd4b3f1`), stays reverted. **Lesson:** never ship a blind GPU/EGL
  change testable only via full rebuild+relogin — iterate on a TTY via
  `scripts/test-drm.sh`, one change at a time, reading `session.log`.
