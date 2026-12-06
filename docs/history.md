# atlaswm — shipped history

Condensed changelog. Full detail for each item lives in its dated spec/plan
under `docs/superpowers/{specs,plans}/` (same `YYYY-MM-DD-<slug>` name) and in
git; hard-won runtime findings live in the Claude memory files. Newest first.

Status note: items are recorded here once shipped. atlaswm is **validated
through daily use**, not per-item checklists — so "shipped" here does not imply
a formal acceptance pass.

## 2026-12-06
- **Four small follow-ups to the redesign** (owner-decided): docs clips respect
  reduced motion like the home video (`e2c8ceb`); Integration says how
  `atlasctl` finds the socket (`11d5c98`); the `DEFAULT_CONFIG` comment
  (`912cee9`); zooming in at 100 % stops instead of wrapping to fit
  (`306b16d`, checked nested over IPC).
- **Zoom ladder skips steps past the fit** (`f91fa6e`, owner's choice): with a
  few windows the plane fits closer than 50 %, so `Mod+z` goes 100 % → fit;
  the ladder now moves by value (a pinched 60 % steps out to 50 %).
- **SIGTERM/SIGINT/SIGHUP end atlaswm cleanly** (`b86b31a`): a handler writes
  to a pipe the loop watches, which runs `shutdown()` (children stopped, IPC
  socket removed, session target stopped); not signalfd, whose blocked mask
  children would inherit. Checked nested; DRM logout/reboot rides daily use.
  The Wayland socket file stays after any exit, quit included (pre-existing,
  harmless).
- **The redesign's deferred minors, one by one with the owner.** Videos get
  native controls, the click-to-fullscreen is gone; the try card says the first
  run builds; phone commands wrap (`e2ff222`). A reader found the Mental model
  box-drawing diagrams misaligned (the mono font subset has no box glyphs):
  both are inline SVG now, with two monitors on one plane, and a test bans box
  drawing in the docs (`8e2098a`). The hero caption is its figure's
  figcaption; the French features link matches the page title (`1e5a56c`).
  Troubleshooting: the driver version is NVIDIA-only, the trace dump happens on
  an internal error, the cursor can be a white square (`c448634`).
  Compatibility comes before Installation; "What was checked" (`ae193cf`).
  Unused styles removed, eight pages pixel-identical (`8205310`). Five docs
  tests strengthened, each shown to catch a deliberate break (`12f08fc`).
- **0.2.2 released**: touchscreen like the touchpad, refused IPC actions and
  the atlasctl timeout, the session scripts, the launcher focus, zoom ends and
  clean exit on signals (see CHANGELOG.md).

## 2026-12-05
- **Website redesign, step 3: four doc families and a Compatibility page.**
  Every docs page has `[extra] family` (Start, Learn, Reference, Resolve) and
  a new weight; the sidebar groups them under translated headings, and the
  docs index opens on the Start path. New Compatibility page (owner's answers:
  no "not verified" cells; unused input rows left off; both machines on
  v0.2.1), linked from the nav, the home card, the index and Features.
  Troubleshooting by symptom, with linked anchors kept (test) and a shared
  logs-and-reporting section; Installation's "Going back to your previous
  session" (`#going-back`). Same URLs plus the three Compatibility pages.
  Docs tables scroll inside their box on phones.
- **Website redesign, step 2: the home page.** "Your desktop, without
  edges": the spatial recipe's clip with a poster (started by `main.js` only
  without reduced motion), the model in three lines, a spatial use case, two
  cards (try nested, recommended; use as a session), links to the other
  recipes. Old sections and their strings removed in all three languages; nav
  is Try · Docs · GitHub. Screenshots (phone, desktop, FR, reduced motion, no
  JavaScript) found two fixes: `.reveal` sections were invisible without
  JavaScript (site-wide), and the cards overflowed a 390 px screen.
- **Website redesign, step 1: the try path** (spec
  `docs/superpowers/specs/2026-12-05-website-redesign-design.md`, plan
  `docs/superpowers/plans/2026-12-05-website-redesign.md`). First run
  rewritten as a five-step tutorial on a blank config (two terminals, a new
  row, zoom to the whole plane and back, bind list, quit), checked nested over
  IPC; NixOS-only note and a keyboard-layout prefix (`XKB_DEFAULT_LAYOUT=fr`
  on the French page). Every install path pinned to the release (nix run,
  flake input, `git checkout`), with a test. Recipes lose `mod "super"`. The
  README drops its manual (583 → 96 lines) after 44 README-only facts moved
  to the site; Concepts' "each plane keeps its own pan and zoom" corrected.
- **Nested smoke test** — `scripts/smoke-nested.sh` (+ `scripts/smoke/window.py`,
  pywayland and jq in the dev shell): 20 IPC-driven checks on a blank config
  (map/focus, pan + focus brings the camera back, planes, overview refusal,
  close, event stream, quit). Passes 20/20; the pre-A3 build fails the
  overview check. No input injection, so keys/clicks stay manual.
- **atlasctl reply timeout** — one-shot requests (`reply_line`) wait at most
  5 s, then exit 2; `subscribe` is unchanged. Nested: a SIGSTOPped compositor
  gives exit 2 at 5 s while a running `subscribe` keeps waiting; after
  SIGCONT everything answers.
- **External review (A6): README first session** — the stale Alt table is
  gone; "Try it in a window first" leads (`nix run` pinned to the newest tag,
  five steps, a 7-row table). Two docs tests: each table row is a
  `DEFAULT_CONFIG` bind, and the `nix run` tag matches the newest CHANGELOG
  release (release step added to CONTRIBUTING). Also: honest hardware line
  under "Run as a session", `default-config` needs a running session, the
  M3-era XKB paragraph replaced.
- **External review (A1, A4): contrib session scripts** — labelled
  experimental. Save writes a versioned envelope (`{version:1, planes,
  windows}` from `query planes` + `query windows`), validated with jq into a
  private `mktemp` file before the rename, so a bad answer never replaces the
  last good snapshot. Restore maps plane ids to saved positions (no id+1),
  goes plane by plane in reading order (y, x), checks each `plane-switch` (exit
  code + active position) and stops on a refusal, and prints a summary. No
  protocol change. Stub suite 15/15 (old scripts 2/15); nested round trip with
  an id gap and a reordered pair restores correctly (old: wrong plane, pair
  swapped, "done").
- **External review (A3)** — an IPC action the session refuses (locked, no
  output, not navigation in the overview) answers an error instead of
  `{"ok":null}`. The guards moved from `dispatch_action` into the pure
  `input::action_blocked`, used by both; nested, `window-close` in the
  overview now exits 1 ("not available in the overview").
- **External review (A5, A8)** — `query windows` builds each plane's
  `placement_map` once instead of a `rect_of` walk per window (quadratic;
  the review measured 12 ms at 512 windows). BUG-51: a subscriber left with a
  backlog gets a level-triggered WRITE watch (`watch_backlogs`) that flushes
  and removes itself once drained; nested, a stalled subscriber now gets
  401/401 lines after resuming without a new event (was 278/401).
- **Touchscreen gestures like the touchpad** (owner decision) — one or two
  fingers now go to the app (multi-touch forwarded per slot; before, a second
  finger was always atlaswm's pan/pinch). atlaswm's touch gestures start at a
  count the `gestures { }` block claims: `gestures::classify_touch` (3 pan +
  zoom, 4 switch swipe decided on lift via `switch_outcome`); a landing
  finger re-picks, a lift never does. Unit-tested; the input path rides the
  owner's laptop (no touch injection nested). Spec:
  `docs/superpowers/specs/2026-12-05-touchscreen-gestures-design.md`.
- **Exclusive layer focus survives `sync_layout`** — `update_focus` gave the
  keyboard to the layout's window on every sync, so a launcher (an exclusive
  Top/Overlay layer surface) lost it until its next commit, which may never
  come without keys. `update_focus` now keeps it on an exclusive surface that
  is up (`exclusive_surfaces`, `exclusive_holder`: the one holding it, else
  Overlay before Top). Nested: the launcher keeps the keyboard through a resize
  and a new window, and the window gets it back when the launcher closes.
- **SEC-14, SEC-15; reports published** — screencopy work is bounded (one
  waiting capture per client and output, at most 4 per frame; unit tests only,
  nested refuses capture), and atlaswm holds XWayland's abstract socket name
  all session, so a crashed XWayland's display can't be taken over (nested: the
  old build let another bind it; now `EADDRINUSE`). Both audit reports, with a
  status section, are merged in `docs/reviews/`.
- **Owner-triaged UX batch** — a quit with windows still open after 5 s is
  cancelled and a banner names them (the config-error banner became a generic
  `Banner`); the website changelog drops `### Security`
  (`scripts/sync-website-changelog.sh`); `submap-exit` also cancels jump
  letters and prompts; CSD resizes get the drag highlight and animation pause
  (`PlaneDragGrab::start`); mouse resizes send xdg `Resizing`
  (`resizing_now`, `end_resizing`); an empty-canvas click keeps focus (BUG-64);
  a click gives an on-demand layer surface the keyboard (`layer_focus`, honoured
  by `update_focus`); the first column's left / first row's top edge follows
  the drag (`start_offset`); a plane drag keeps its starting output
  (`motion_output`). Floats still use their fixed 50 px minimum, not
  `min-size` (as documented; owner to decide).
- **Audit fixes before going public** (`docs/reviews/2026-12-05-security-audit.md`):
  SEC-10 (fd limit raised to the hard limit; the Wayland listener backs off on
  accept errors instead of ending the loop), SEC-13 (children via
  `child::command`: own session, stdin `/dev/null`, original fd limit), SEC-09
  (popup grabs only for the keyboard-focused client, the pressed surface's
  client, or a Top/Overlay layer), SEC-12 (Exclusive layer focus only when
  mapped on Top/Overlay), SEC-11 (`wp_security_context_v1`; privileged
  globals hidden from sandboxed clients). Each reproduced nested before and
  checked after (fd flood, pywayland attack client).
- **X11 windows respect the gaps (BUG-63)** — `reconfigure_x11_positions` and
  the configure-request reply used the raw slot; all three sites now use
  `drawn_slot` (`gap_inset`). xterm with gaps 8: 468x1036+4+4, was 476x1044.
- **No terminal at startup; quit with a grace period** — the bring-up-era
  startup terminal is gone (`spawn-at-startup` brings it back);
  `session-quit` closes every window and waits up to 5 s, children get
  SIGTERM and 1 s before SIGKILL.
- **Float resizes no longer fight the client** — a float's commit is adopted
  into the layout only when its size differs from the configure the client
  acked (`grabs::client_chose_size`), so a bottom-right drag or fast keyboard
  resizes no longer snap back; a left/top drag's anchor stays until the client
  acked the last configure (`keep_anchor`). Nested: 30 rapid grows ended 900 px
  short before, exact after (`fix/float-resize-commits`).
- **Debian install without Nix** — from the laptop's report: Debian's own
  `rustc` and eleven `-dev` packages build current master; installation and
  troubleshooting pages (en/fr/es) rewritten, `start-atlaswm-debian` appends
  the Nix profile to `PATH` instead of prepending it (`docs/debian-install`).
- **0.2.0 and the public release** — versioning starts: `CHANGELOG.md` (Keep a
  Changelog, semver), a website Changelog page kept identical by a test,
  `atlaswm --version`, the flake reading the version from `Cargo.toml`, and
  the release steps in `CONTRIBUTING.md`. A pre-publication audit found no
  secrets in the history; the server details left the website README, and
  the web fonts got their OFL texts. Website: a feature overview and five
  feature pages (multi-monitor, input, appearance, apps and games, session)
  in en/fr/es; French and Spanish links stay in their language; stale pages
  and the landing snippets fixed, and `website_config_snippets_parse` keeps
  every config example on the site loadable. Branch `chore/public-release`.
- **Website revision** — clips re-recorded in a nested atlaswm driven over
  IPC, six docs screenshots (`shot`/`clip` shortcodes), neutral copy on the
  landing page and in the docs (en/fr/es), facts that had drifted from the
  code corrected (mark defaults, examples overriding default binds, the IPC
  event table, the GPU-freeze note), and a Debian install section (cargo
  build + `start-atlaswm-debian`). Deployed the same day.
- **Decorations stack with their window** — borders and tab strips were one
  batch above every window, so a float showed the tile borders under it.
  `render::stack_strips` now puts a float's strips right in front of it and
  gives a run of tiles one shared layer (`fix/decoration-stacking`).
- **Nested reload no longer flips the output** — `apply_output_config` reset
  the winit `Flipped180` to the config default (`fix/nested-reload-flip`).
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
  hit-test. `6d85640..ec46dd7`, `9f64b61`. `…/2026-06-24-xwayland-input-positioning*`
- **XWayland globally-active keyboard focus** [07-01] — keyboard focus is now a
  `KeyboardFocusTarget` enum, so X11 windows are focused as an `X11Surface` and
  get `WM_TAKE_FOCUS`. Before this, PoE2 got the mouse but no keyboard. `92e0cfc`
- **Output logical position** [07-01] — each output advertises its `global_pos`
  as its xdg-output logical position, which fixes `grim -g "$(slurp)"` across
  two monitors. `Space` mapping is untouched. `8afdc45`
- **Tiled states honor slot size** [07-01] — tiled toplevels get
  `Tiled{Left,Right,Top,Bottom}`, so self-sizing clients such as Firefox
  restoring a session fill their slot. `329d738`
- **Review fixes 07-02** — client connect/dispatch failures no longer panic;
  the last good config is kept on any read error; zombies are reaped; `DISPLAY`
  is passed via `Command::env`; IPC logs why it drops a client; docs for the
  trust model and the panic policy; `none` unbind verb. `5ee8ee9..fd85c75`
- **Critical review fixes 07-04** — BUG-01..08 from
  `docs/reviews/2026-07-04-repo-review.md`:
  - lock focus escape;
  - stale-`PlaneId` crash;
  - hotplug global leak and atomic bring-up;
  - scratchpads dismissed on output cross (design choice: dismiss on cross,
    not home-plane tracking);
  - lock surface sized logically.

  `60ca2b1`, `b6ff254`, `cd407df`
- **Review + perf batch 07-15** — SMELL-A refactor, PERF-01/02/03/05/06/14,
  BUG-09/11..19. See `docs/reviews/2026-07-15-*`. `3344e3c..aa853c5`
- **Pointer acceleration config** [07-06] — `input { mouse {} touchpad {} }`
  `accel-speed`/`accel-profile`, applied at device add and on live reload.
  `4732ee3..19722fc`. `…/2026-07-06-pointer-accel-config*`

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
- **Popup grabs** (`b96fc59`) — the M2-era TODO closed: xdg popup grabs now go
  through smithay's PopupKeyboardGrab/PopupPointerGrab, so context menus
  dismiss on an outside click and keyboard input routes into menus (nested
  menus re-grab; foreign grabs dismiss the chain). Never granted while the
  session is locked. Needs nested + daily-use validation.
- **Tooling decisions** (user-picked): rustfmt adopted with
  `use_small_heuristics = "Max"` + one-time reformat (`308f295`); committed
  `.githooks/pre-push` runs test/clippy/fmt via the flake (`952a5d8` —
  `git config core.hooksPath .githooks` once per clone); memmap2 bumped +
  cargo-audit in the dev shell with the two build-time-only quick-xml
  advisories as justified ignores in `.cargo/audit.toml` (`e907cc3`).
  Idle-inhibit visibility deliberately left as-is (user decision).
- **External-review hardening pass** — six fixes from a verified third-party
  review (analysis in session; each with a TDD'd pure core where one exists):
  - **ext-session-lock ack barrier** — `locked` is now sent only after a frame
    rendered while locked has been *presented* on every output (`lockack`
    module; DRM tags the queued frame and confirms on its vblank, winit on
    submit, teardown drains). Previously it was acked instantly with no render
    scheduled, so a stalled locker could leave the desktop visible while
    "locked". `713a9b8`
  - **VT-switch works while locked** — `KeyAction::allowed_while_locked`
    (VtSwitch only) carved through both locked guards; the promised stuck-locker
    recovery now actually exists. `22546b0`
  - **Hotplug connectivity ≠ crtc assignability** — `hotplug_rescan` no longer
    treats "got no crtc assignment" as "unplugged" (it tore down live monitors
    when connected ≥ free crtcs, and could flake bringing up an extra monitor);
    pure `hotplug_diff` by connector name, vanished torn down before newcomers
    are assigned, survivors never re-assigned. `895b872`
  - **restore-session.sh injection** — client-controlled app-ids no longer
    reach `sh -c`; default path demands a plain executable name and execs
    directly (verified with a crafted malicious session file). `806f2a5`
  - **Screencopy: unplug fails parked captures** (`ef843eb`) and **checked
    region arithmetic** (adversarial i32 coords panicked debug builds; a
    wrapped sum could *pass* release bounds) (`cbb010c`).
  - Deliberately deferred: idle-inhibit visibility semantics (design question —
    what does "visible" mean on an infinite canvas?), winit render unwraps
    (dev-only fail-fast), CI + rustfmt decision, lockfile refresh.
- **Re-review round (same day)** — the reviewer verified the six fixes complete
  and found four follow-ups on the new code, all confirmed and fixed:
  - **Client cursor over the lock screen** — `lock()` now resets
    `cursor_status` to the trusted named cursor (a pre-lock client cursor
    surface composited over the lock frame and was acked as secure). `aec194b`
  - **Locker death pre-ack soft-brick** — smithay fires no handler for a
    pre-locked destroy/disconnect; the ack paths refuse dead lockers and a
    1 Hz `maybe_cancel_dead_lock` cancels + restores. Post-ack death still
    keeps the session locked (protocol requirement). `aec194b`
  - **Lock barrier × hotplug** — `LockAck::output_added` registers incoming
    connectors before teardown so a monitor swap can't complete the ack early;
    failed bring-ups are drained. `d4ecdb2`
  - **DRM read errors ≠ disconnection** — `connected_connectors` returns
    `Result`; an incomplete enumeration aborts the rescan instead of blanking
    live monitors. `d4ecdb2`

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
  greetd. `a4d1ae9`

## 2026-06-24
- **Fullscreen pointer hit-test fix** — a fullscreen window is rendered
  screen-space at the output origin (over the bar), but `surface_under` routed
  it through the plane transform `(local - content_offset)/zoom`, so clicks /
  text selection landed ~a waybar-height too high. Now hit-tested in
  output-local `screen` coords like a layer surface (also fixes the zoomed
  case). `9f64b61`
- **`focus-output:N` verb** — keyboard "select screen N" (1-based): sets the
  active output so focus/spawn/pan/zoom act on it, mirroring a pointer-cross
  (active plane follows) without warping the cursor. `65b6b9f`
- **Keyboard LEDs (Num/Caps/Scroll Lock)** — the DRM session now drives the
  physical keyboard LEDs: `SeatHandler::led_state_changed` (was a no-op) →
  libinput `led_update` on keyboards tracked via DeviceAdded/Removed. winit
  no-ops (host owns LEDs). `4b1feb0`

## 2026-06-23
- **Per-output render scheduling** — a client committing on one monitor no
  longer forces every monitor into a 60 fps empty-frame loop. Per-output
  `committed_since_render` + `schedule_commit_render` (resolves a surface to its
  window's plane, arms only the outputs showing it). `05a6da4`
- **Multi-column second-row move/eject** — `move` (Mod+Shift+h/l) slides a
  two-window second row as a unit under the top columns; `eject`/force pops a
  window out into its own row. Generalised `snap_row_offset`. `b14903f`
- **Overview wallpaper backdrop** — the global overview now renders the
  Background layer (swaybg) full-size behind the plane mini-canvases, so empty
  planes / gaps / behind-windows show the wallpaper instead of black
  (`render::overview_backdrop`). `983f3ae`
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
  (kitty wouldn't spawn — see `b523316` revert). `a8461c5`. Meet screen-share
  confirmed working in-session. (`handlers/syncobj.rs`, `create_drm_syncobj_global`.)
- **explicit-sync acquire-fence blocker (Phase 2)** — per-surface pre-commit
  hook defers a commit until its acquire fence signals; fixes intermittent
  tearing/blinking. `ffa9ccd`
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
  fix (`f6ca6d3`). `…/2026-06-16-screencast-*`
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
  `0c28d20`), config output positions (3c, `bad468e`), per-output plane
  attachment (3d, `16b107f`+`de11103`), per-output plane over IPC (3d-3,
  `d0519b2`+`6543463`). `…/2026-06-14-m5-phase3-*`
- **M5 Phase 4** greeter session packaging (flake `packages.default`,
  `wayland-sessions/atlaswm.desktop`, `start-atlaswm`). `5d01982`
- **XWayland Phase 0+1** — server + `X11Wm`, X11 windows tile; nested-confirmed
  (`c6e19f4`+`e862711`+`0dea832`). `…/2026-06-14-xwayland-design.md`, `…/2026-06-14-xwayland.md`
- **wlr-layer-shell** (bars/panels/launchers anchor; exclusive zones) `…/2026-06-14-layer-shell-design.md`.
- **spawn-at-startup** + **`spawn:<cmd>` bind** (`07d7571`); **backend-aware
  `mod "auto"`** (`a8e871c`).
- **Protocols** — primary-selection (`e25d347`), wlr-data-control (`d5b119b`),
  wp_viewporter (`fabf7f4`), relative-pointer (`4e1f2d8`), xdg-system-bell,
  secure lock screen / ext-session-lock (`1edef43`).
- **Appearance** — focus/unfocused borders + gaps (`dc73826`+`a68cf19`);
  border/gaps consistency on divergent outputs (`7aed701`).
- **Fullscreen fix** (`796f485`); **frame callbacks to layer surfaces**
  (`138fbb1`); fullscreen over IPC.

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
- `bf97771` dmabuf global **reverted** (`b523316`) — broke nvidia EGL without
  explicit sync; re-shipped correctly as `a8461c5`. glvnd nvidia-pin (`8e85fed`)
  reverted (`99de7bf`), stays reverted. **Lesson:** never ship a blind GPU/EGL
  change testable only via full rebuild+relogin — iterate on a TTY via
  `scripts/test-drm.sh`, one change at a time, reading `session.log`.
