# Technical-improvement review — 2026-12-04 (master @ ad6e680)

One reviewer agent, read-only on the repo, with experiments in a scratch copy.
Scope: technical improvements (architecture, testing, tooling, diagnosability,
performance), **not** a bug hunt. Companion to
[`2026-12-04-functional-review.md`](2026-12-04-functional-review.md). IDs:
new prefix `TECH-`. The three new defects found along the way continue the
global bug sequence as **BUG-60..62** (renamed from the reviewer's NEW-01..03).

**Spot-checked by hand (2026-12-04):**
- TECH-01: `core.hooksPath` is unset and there is no `.github/`. ✅
- BUG-60: `sync_layout`'s configure loop runs over `decorate(self.active_layout())`
  only (`state.rs:2996`). The mechanism is plausible; it has not been reproduced
  live.

## Owner decisions (2026-12-04)

- **Quality gate (TECH-01): local hook only, no CI.** Enable the pre-push hook
  from the dev shell, and have it run `nix flake check`, including the shipped
  package build.
- **Pending-validation holds (TECH-14): time-box at ~2 weeks** of daily use
  with no reported regression, then write the `history.md` entry and drop the
  hold. Paths never exercised in daily use (e.g. HiDPI `scale=2`) stay held,
  explicitly. Apply this to the existing backlog.
- **Order of work:** TECH-01 first, then FUNC-01 (144 Hz mode selection).
- The reviewer's "don't do" list (end of this file) is endorsed: no inotify,
  no IPC version negotiation, no blanket strict clippy, no niri-style state
  split for now.

## Status

| ID | Title | Effort | Status |
|---|---|---|---|
| TECH-01 | `nix flake check` as the single gate, hook turned on (completes PROC-01) | S | ✅ done 2026-12-04 (`659ac77`; hook checks the exact pushed commit; 135 s cold, cache hit on re-push) |
| TECH-02 | Layout invariant checker + committed op-sequence property test | S–M | ✅ done 2026-12-04 on local master: check_invariants + 500×200 op fuzz (~1 s debug); 6 #[ignore]d repros for BUG-24/40/42×3/46; debug builds report the first violation (no panic) |
| TECH-03 | Always-on action flight recorder, build identity, per-frame tracing split | S | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) (step 2, log-level reload, todo) |
| TECH-04 | "What each output displays" as a first-class view; stop special-casing the non-active output | L (steps 1–2: S) | ◐ steps 1–2 on local master (BUG-60/62); steps 3–4 todo |
| TECH-05 | Backend-agnostic camera lifecycle, one `activate_output`, derived active plane | S–M | ☐ todo |
| TECH-06 | Headless shell test harness (issue #6) | M / L | ☐ todo |
| TECH-07 | One frame-composition pipeline for both backends (extends SMELL-G) | M–L | ☐ todo |
| TECH-08 | Keep extracting pure decisions out of the shell (`lockack`/`render_state` pattern) | M | ☐ todo |
| TECH-09 | Never mutate the process env; route child env through the spawn helper | S | ☐ todo |
| TECH-10 | IPC: diff a view model once per loop; typed `change` fields | M | ☐ todo |
| TECH-11 | One per-window state record | M | ☐ todo |
| TECH-12 | Config: declare each knob once; one bind-merge; spans in errors | S–M | ◐ pointer section consolidated (PointerOverrides); rest todo |
| TECH-13 | Verb registry: `KeyAction` ↔ verb string, round-trip test, generated list | M | ☐ todo |
| TECH-14 | Backlog/doc hygiene: one backlog, stale issues, time-box holds, architecture.md | S | ◐ policy decided (time-box), backlog pass pending |
| TECH-15 | Nix packaging simplifications | S | ☐ todo |
| TECH-16 | Defer `sync_layout` to once per loop (dirty flag), after TECH-06 | M | ☐ todo |
| TECH-17 | Shell mints `WindowId`s instead of the layout | S–M | ☐ todo |
| TECH-18 | Reuse decoration buffers instead of per-sync `SolidColorBuffer`s | S | ☐ todo |
| TECH-19 | Small cleanups | S | ☐ todo |
| TECH-20 | 2026-12-05 code-quality pass (fresh-eyes agent review, see the end of this file) | S | ✅ items 1–9 done 2026-12-05 (branch `chore/review-cleanups`); item 10 + small duplicates left |
| BUG-60 | Wayland windows on the non-active monitor's plane never get their slot-size configure | — | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) |
| BUG-61 | Inactive outputs stay mapped in the `Space` at a stale pan → wrong enter/leave | — | ☐ todo (impact unmeasured) |
| BUG-62 | Non-active monitor draws floats beneath tiles | — | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) |

---

## Reviewer's report


Scope: technical improvements, not bug hunting. The known trackers (`docs/reviews/2026-07-04`,
`2026-07-15` repo and perf, `2026-07-22`, `2026-10-21`) were read first. Their IDs are cited where a
change would close a class of them. The few genuinely new defects noticed along the way are listed
in a separate "New bugs noticed" section at the end.

**Method.** I read the code (state, input, config, DRM and winit backends, render, IPC, handlers,
layout API, flake, hooks and docs). Then I ran the gate and a few low-risk experiments in a
**scratch copy** of the repo (`git archive` into the scratchpad). The repo itself was not modified.

- Gate on master: `cargo clippy --workspace --all-targets -D warnings` is clean, `cargo fmt --check`
  is clean, and `cargo test --workspace` passes **433 tests in about 1.5 s**. Of those, 204 are in
  atlas-layout, 215 in atlaswm and 14 in atlas-ipc.
- Experiment 1: removing `#![allow(irrefutable_let_patterns)]` produced **0 warnings**, so the
  allow is dead.
- Experiment 2: clippy with `unwrap_used`, `expect_used`, `indexing_slicing` and `too_many_lines`
  enabled, to measure rather than to recommend. It reported:
  - 344 `indexing_slicing` hits, 228 of them in `atlas-layout/src/layout.rs`;
  - 75 `unwrap`/`expect` hits;
  - five functions of **431 to 532 code lines**: `config::collect`, `process_input_event`,
    `drm::render_surface`, `init_winit` and `handle_action`.
- `cargo doc -p atlas-layout -p atlas-ipc` reports 5 broken intra-doc links, plus about 160
  missing-docs warnings when `-W missing_docs` is set.

**Confidence levels.** *High* means I read the code and the mechanism is unambiguous. *Medium* means
I read the code but the runtime impact is unverified, or the item is a design judgment. *Low* means
I am inferring.

---

## Executive summary

The codebase is in good day-to-day health. The gate is green and fast. The pure layout crate is
well-tested. The shell already contains a proven pattern: small, pure, heavily-tested decision
modules (`lockack`, `render_state`, `gpu_health`, `release_gate`, `rules`, `screencopy`). The
structural debt sits in three places.

1. **The shell has no explicit model of what each output shows.**
   - The active output goes through smithay's `Space`.
   - Every other output renders its plane through a second code path (`plane_decorations` and
     `output_elements_for_plane`).
   - Configures, `wl_surface.enter`/`leave`, hit-testing and z-order all follow the `Space`.
   - The two paths have already diverged:
     - issue #26 (the CSD `geometry().loc` shift);
     - BUG-27 (home plane vs displayed plane);
     - PERF-17 (frame callbacks sent to every window);
     - **three new defects found during this review** (BUG-60 to BUG-62 below): windows on a
       non-active monitor are not configured, floats draw beneath tiles there, and the `Space` keeps
       stale output rects.
   - The 2026-10-21 themes "two hit-tests" and "concepts conflated" have the same root.
2. **The bugs live where the tests aren't.**
   - Test counts: `state.rs` has 3,940 lines and 4 tests. `input.rs` has 1,789 lines and 2 tests.
     `drm/mod.rs` has 2,276 lines and 6 tests. `winit.rs`, `xdg_shell.rs`, `xwayland.rs`,
     `grabs.rs` and `session_lock.rs` have 0 tests each.
   - Almost every open BUG-2x/3x/4x item is a shell state transition.
   - `AtlasState` can **already be constructed without a backend**, so a headless harness is much
     cheaper than it looks.
   - The layout fuzz pass from 2026-07-04 was **never committed**. There is no property test or
     invariant checker in-tree, although the 2026-10-21 tracker refers to "the layout fuzz
     harness" as if one exists.
3. **Diagnosability does not match the panic policy or the GPU hunt.**
   - CONTRIBUTING's "convert-on-first-sighting" policy assumes you learn *what led to* the first
     crash. In practice:
     - the action trace is off by default, because it logs every frame;
     - `session.log` records no build identity (no git rev);
     - `query version` always returns `0.1.0`.
   - The first real crash will therefore arrive with no history.

The quality gate is still not enforced (PROC-01 is open: hooks are unset in this clone, there is no
CI and no flake `checks`). It is the cheapest protection for everything else.

### Top 5 to do first

1. **TECH-01: make `nix flake check` the gate, and turn the hook on.** Effort S. Closes PROC-01 and
   catches dev-shell vs package drift.
2. **TECH-02: add a layout invariant checker plus a committed op-sequence property test.** Effort
   S to M. Covers the class of BUG-24, 40, 42, 46, 47 and 48 (layout logic), and guards the
   "a layout panic kills the session" path.
3. **TECH-03: add an always-on action flight recorder and log build identity.** Effort S. Gives the
   panic policy and the GPU investigation evidence to work from.
4. **TECH-05: make the camera lifecycle backend-agnostic and add one `activate_output`
   transition.** Effort S to M. Closes SMELL-D and BUG-26 by construction, and enables the harness.
5. **TECH-06, phase 1: a headless shell harness.** Effort M. Brings plane, output and scratchpad
   lifecycle under test. This is issue #6.

Quick wins worth doing in the same breath:
- TECH-04 steps 1 and 2. Each is a few lines and fixes BUG-60 and BUG-62.
- TECH-11. Removes all process-env mutation, which closes the BUG-58 class.

---

## Ranked findings

### TECH-01: Make `nix flake check` the single quality gate, and actually turn it on (completes PROC-01)

- **Location:**
  - `flake.nix` (no `checks` output);
  - `.githooks/pre-push`;
  - `CONTRIBUTING.md:22-31`;
  - `git config core.hooksPath` is unset in this clone (verified 2026-12-04);
  - there is no `.github/`.
- **Problem.** PROC-01 is known. Evidence it is still open, plus new failure modes:
  - **The gate never builds what ships.**
    - The hook and CONTRIBUTING run `cargo` inside `nix develop`. The NixOS session runs the
      `buildRustPackage` output.
    - Commit `d41ac89` shows these two diverged silently: fortify hardening made smithay's gbm
      feature probes fail in *debug/dev* builds only. As a result, `test-drm.sh` binaries lacked
      `gbm_bo_create_with_modifiers2`, while the release package had it.
    - A stale `cargoLock.outputHashes` after a smithay bump (`flake.nix:33-34`) also passes every
      `cargo` gate. It only fails in `nixos-rebuild`, which is the riskiest place to find out.
  - **The toolchain floats with nixpkgs.**
    - rustc 1.99.1 today, and no `rust-version` is declared.
    - The Debian laptop uses a native toolchain (see the hook's `CARGO_TARGET_DIR` workaround).
    - So a nixpkgs bump, or the laptop, can surface new clippy lints that break `-D warnings`
      unpredictably.
  - The hook is opt-in per clone, and it is not on.
- **Proposed change (simplest that works):**
  - Add `checks.${system}` to the flake:
    - `package`: the existing `atlaswm` derivation, which already runs the tests in release mode
      (`doCheck`).
    - `clippy`: the same `buildRustPackage` with `buildPhase = "cargo clippy --workspace
      --all-targets -- -D warnings"`, `doCheck = false` and `installPhase = "touch $out"`. It
      reuses the existing `cargoLock` vendoring, so no crane is needed.
    - `fmt`: a `runCommand` running `cargo fmt --all -- --check`.
    - Optionally `doc`: `RUSTDOCFLAGS=-Dwarnings cargo doc -p atlas-layout --no-deps`.
  - Make the hook self-enabling. Add `git config core.hooksPath .githooks` to the dev shell's
    `shellHook`. It is idempotent, so every clone that enters `nix develop` gets the gate.
  - Keep the fast `cargo` gate in pre-push. Add `nix build .#atlaswm` only when `Cargo.toml`,
    `Cargo.lock` or `flake.*` changed, which is the `outputHashes` / fortify class.
  - CI (GitHub Actions running `nix flake check`) is optional for a single-developer private repo.
    Do it only if the flake checks prove too slow for the hook.
- **Effort:** S. **Impact:** high (it protects everything else). **Risk:** low.
  **Confidence:** high. **Kind:** structural (process).

### TECH-02: Add a layout invariant checker and a committed op-sequence property test

- **Location:**
  - `atlas-layout/src/layout.rs` (3,246 lines; `Layout` at `:100`);
  - `atlas-layout/tests/` (empty directory);
  - `CONTRIBUTING.md:52-76` (panic policy).
- **Problem.**
  - The panic policy says a layout panic crashes the session. Layout bugs are the largest single
    family in the trackers: BUG-24, 40, 42, 46, 47 and 48, plus 2026-10-21 theme 4.
  - Today's protection is 204 example-based tests.
  - The 2026-07-04 review ran a fuzz pass (3,000 seeds × 200 ops), but it was never committed.
    `git log -S fuzz` and a grep both come up empty.
  - The 2026-10-21 tracker's test-gap section asks for invariant fuzzing of a harness that does not
    exist.
  - `layout.rs` addresses its tree through about 228 `rows[r].columns[c].cells[i]` index
    expressions (counted with clippy `indexing_slicing`). A stale `(r, c, i)` tuple is exactly the
    kind of thing a random op sequence finds.
- **Proposed change:**
  - Add `pub fn check_invariants(&self) -> Result<(), String>` on `Layout`. It is cheap, and
    available under `cfg(any(test, debug_assertions))`. It should assert:
    - every `WindowId` appears exactly once across `rows`, `others` and `floating`;
    - `focus` is `Some` when any window exists, and it is a known window (not a hidden tab);
    - there are no empty rows, columns, cells or splits, and the active-tab index is in range;
    - weights are finite and > 0;
    - placed rects are ≥ 1 px, and split children tile their parent exactly;
    - `rect_of(x)` agrees with `placements()`;
    - **`set_focus(x)` implies `focused() == Some(x)` for every window `x`** (the BUG-24 class).
  - Add one `#[test]` that drives about 500 seeds × 200 random ops. Use the public API: insert,
    below, split, float, add_group, remove, focus_dir, move, eject, toggle_tabbed, tab_cycle,
    toggle_floating, resize, width/height ratios, group_next, detach/attach.
  - Use a 15-line xorshift RNG, so there are no new dependencies. Check invariants after every op,
    and print the seed on failure. Keep it under 1 s in debug. proptest is an option later if
    shrinking becomes worth a dev-dependency.
  - In debug builds of the shell, add `debug_assert!(layout.check_invariants().is_ok())` at the end
    of `handle_action`. Nested dev sessions then trip on corruption at the action that caused it.
  - Same idea, tiny: a test that `Config::parse` never panics on mutated `DEFAULT_CONFIG` text. A
    config panic on live reload also kills the session.
- **Effort:** S to M. **Impact:** high. **Risk:** low (tests only). **Confidence:** high.
  **Kind:** structural (testing).

### TECH-03: Diagnosability — an always-on action flight recorder, build identity, and separating per-frame tracing from the action trace

- **Location:**
  - `atlaswm/src/trace.rs` (whole file);
  - `drm/mod.rs:1276-1284` (per-frame `render {conn}` line);
  - `main.rs:102-106` (tracing init);
  - `ipc.rs:610` (`"version" => CARGO_PKG_VERSION`);
  - `flake.nix:30` (hard-coded `version = "0.1.0"`).
- **Problem.**
  - The action trace and a per-frame render trace share one on/off switch. CLAUDE.md therefore
    says to leave it off. As a result, **no action history exists when a crash or a GPU-watchdog
    exit happens in daily use**. That is precisely the moment "convert-on-first-sighting" needs it.
  - `session.log` has no build identity. The owner rebuilds NixOS often, and nothing ties a log to
    a commit. `query version` always returns `0.1.0`, so a stale running compositor and a newer
    `atlasctl` are indistinguishable.
  - `Trace::log` writes to an unbuffered `File`, which costs several `write(2)` calls per line.
- **Proposed change:**
  - **Flight recorder.** Keep the last ~256 action and decision lines in an in-memory ring,
    *always*. Actions happen at human rate, so the cost is negligible.
    - Dump the ring to stderr (`session.log`) from a `std::panic::set_hook` (chained to the default
      hook), from the GPU-watchdog exit (`drm/mod.rs:2048`), and from `shutdown()` on fatal
      dispatch errors.
    - The hook cannot borrow `AtlasState`, so the ring has to be a small global
      `Mutex<VecDeque<String>>`. That is acceptable for this purpose.
  - **Split the streams.** Move per-frame lines (`render X`, scanout changes) to
    `tracing::trace!(target: "atlaswm::render", ...)`. They become opt-in through `RUST_LOG`. The
    action file trace then becomes safe to leave on.
  - **Build identity.**
    - The flake passes `ATLASWM_GIT_REV = self.rev or self.dirtyRev or "unknown"` into the build
      env. Read it with `option_env!`.
    - At startup, log one banner line: git rev, kernel, the first line of
      `/proc/driver/nvidia/version` when present, and the config path plus parse status.
    - `query version` returns `{version, rev}`.
  - Optional step 2: a `tracing_subscriber::reload` filter, so `debug { log-level "..." }` or an
    IPC verb can raise smithay or DRM log levels **without relogin**. This matters given CLAUDE.md's
    "never blind rebuild+relogin" rule for the GPU path.
  - Use `LineWriter` for `trace.log`.
- **Effort:** S. Step 2 is S to M. **Impact:** high for this owner's workflow (GPU hunt, panic
  policy). **Risk:** low. **Confidence:** high. **Kind:** structural (observability).

### TECH-04: Make "what each output displays" a first-class derived view, and stop special-casing the non-active output

- **Location:**
  - `state.rs:2990-3298` (`sync_layout`; the configure loop at `:3031-3103` iterates the **active**
    layout only);
  - `state.rs:3131-3154` (`plane_decorations` for the other outputs);
  - `state.rs:3164-3170` (`space.map_output` only for the active output);
  - `drm/mod.rs:818-933` (every new output is mapped into the `Space` at `(0,0)`);
  - `drm/mod.rs:1335-1359` and `render.rs:400-471` (divergent render path);
  - `drm/mod.rs:1951-1961` (frame callbacks to all windows);
  - `state.rs:2463` (`x11_screen_pos`) and `state.rs:3219` (fullscreen home lookup), each with its
    own "which output shows plane P" logic.
- **Problem.**
  - "Which windows are on output X, in which z-order and at which rect" is recomputed differently
    by six consumers: configure, render (two paths), hit-test (`Space`), frame callbacks, X11
    positioning and fullscreen sizing. The `Space` mirrors only the active output's plane, yet
    retains stale rects for the other outputs.
  - Concrete divergences:
    - **Already shipped:** issue #26 (CSD `geometry().loc` shift when the active monitor flips) and
      BUG-27 (home plane vs displayed plane).
    - **Already tracked:** PERF-17 (frame callbacks to every window).
    - **New in this review** (see below): BUG-60, windows on the non-active monitor's plane never
      get slot-size configures. BUG-61, stale output rects in the `Space`, so `wl_surface.enter`
      and `leave` are wrong. BUG-62, the divergent path draws floats *beneath* tiles and ignores
      focus-raise and open animations.
  - The 2026-10-21 themes 1 (two hit-tests) and 2 (home vs displayed plane) share this root.
- **Proposed change (incremental; each step ships on its own):**
  1. *(S)* In `sync_layout`, configure every **displayed** plane's placements: the active plane,
     plus each output's `attached` plane. Use the decorated placements already computed for
     `plane_decorations`. This fixes BUG-60, and makes Wayland consistent with what
     `reconfigure_x11_positions` already does for X11.
  2. *(S)* Make the divergent render path z-order its windows the way the `Space` path does:
     front-to-back, floats above tiles, the focused window raised. Ideally share one ordering
     helper. This fixes BUG-62.
  3. *(M)* Introduce
     `struct OutputView { output: OutputId, plane: PlaneId, placed: Vec<(WindowId, Rect)>, strips,
     fullscreen: Option<WindowId> }`, rebuilt by `sync_layout` for every output. Its `placed` list
     is decorated and z-ordered back to front. It replaces `tab_strips` and `plane_decorations`.
     Migrate consumers one at a time:
     - frame callbacks go only to windows in that output's view (PERF-17);
     - `schedule_commit_render`;
     - fullscreen home;
     - `x11_screen_pos`;
     - hit-test reads the view's z-ordered list.

     For a gather or summon, the active output's view carries the scratch layout as its source,
     which addresses BUG-27.
  4. *(M to L; decide later, after TECH-06 exists)* Settle the `Space`'s role. Option (a): map
     only the active output into it, and send `output_enter`/`leave` for divergent windows
     manually from the views. Option (b): drop the `Space` for rendering and hit-testing entirely,
     as niri does. Do not start (b) until (a) proves insufficient.
- **Effort:** L overall. Steps 1 and 2 are S. **Impact:** high (closes a bug family rather than
  instances). **Risk:** medium. Render and focus paths change, so validate nested and then via
  `test-drm.sh` per CLAUDE.md. **Confidence:** medium. The mechanism is read in code; the
  user-visible impact of BUG-61 is unverified. **Kind:** structural.

### TECH-05: Make the camera (output) lifecycle backend-agnostic, with one `activate_output` transition, and derive the active plane

- **Location:**
  - Output registration is duplicated in `winit.rs:44-82` and `drm/mod.rs:818-972`
    (`connector_connected`).
  - `drm/mod.rs:2056-2120` (`teardown_camera`).
  - The active-plane transition is open-coded at:
    - `input.rs:454-480` (pointer cross);
    - `state.rs:1538-1567` (`focus_output`);
    - `state.rs:1488-1514` (`switch_plane`);
    - `drm/mod.rs:950-958` (first output);
    - `drm/mod.rs:2072-2088` (survivor).
- **Problem.**
  - Shell logic lives in the DRM module. This includes the remembered-view restore, the
    configured-plane resolution, transform-aware viewport sizing, survivor activation,
    screencopy/lock-ack draining and the reference-size resync.
  - So winit **silently ignores** `outputs { "winit" plane=N }` and the remembered views. The two
    backends' registration has already diverged.
  - The invariant `outputs[active_output].attached == active` is maintained by hand at five sites,
    each with different side effects. That is SMELL-D. The unplug path skips `dismiss_scratchpads`,
    which is BUG-26 (the third BUG-06 path).
  - `self.active` is read at 57 sites.
- **Proposed change:**
  - `AtlasState::add_camera(output, global, global_pos) -> OutputId`. This is everything after the
    `DrmCompositor` succeeds. DRM keeps the mode pick, `DrmCompositor` creation and `SurfaceData`.
    winit calls the same function.
  - `AtlasState::remove_camera(id)`: remember the view, activate the survivor, unmap,
    `remove_global`, drop `last_render_fence`, fail screencopy, drain lock-ack, sync. DRM keeps only
    `surfaces.remove(&crtc)`.
  - `AtlasState::activate_output(id)`: **the** transition. It sets the active output, resyncs the
    reference size, and if the attached plane differs it dismisses scratchpads, syncs and emits.
    All five sites call it.
  - Replace the `active: PlaneId` field with `fn active_plane(&self)`, derived from the active
    output's `attached`. Fall back to a `headless_plane` when there are no outputs. The invariant
    then cannot be broken. The 57 reads are a mechanical rename; the writes become output
    re-points.
- **Effort:** S to M. **Impact:** medium to high. It closes the SMELL-D and BUG-26 class, fixes
  winit config parity, and is the enabler for TECH-06. **Risk:** low to medium (hotplug paths;
  covered by the TECH-06 tests). **Confidence:** high. **Kind:** structural.

### TECH-06: A headless shell test harness (issue #6)

- **Location:**
  - `state.rs:579-786` (`AtlasState::new`);
  - `state.rs:788-841` (`init_wayland_listener`);
  - open GitHub issue #6 "Add compositor lifecycle and integration smoke tests".
- **Problem.** The test counts are in the executive summary. The open shell bugs (BUG-22 to 43,
  SEC-07 regressions) are state-transition bugs that no test can reach today. The key fact is that
  **`AtlasState::new` needs only `EventLoop + Display + Config`**:
  - `backend` is an `Option`;
  - `schedule_render` no-ops without a backend;
  - `sync_layout` and `handle_action` already have headless guards;
  - `window_for(id) == None` is tolerated in `sync_layout`.

  The only blockers are that `new` binds a real listening socket (calling `process::exit(1)` on
  failure) and that output creation is backend-owned (fixed by TECH-05).
- **Proposed change:**
  - **Phase 1 (M), no Wayland clients:**
    - Move `init_wayland_listener` out of `new` and into `main`.
    - Add a `#[cfg(test)] mod harness` with `fn headless(config) -> (EventLoop, AtlasState)` and
      `fn add_output(&mut state, name, w, h, scale)`. The latter uses `Output::new` +
      `create_global` + `add_camera`; no GPU is needed.
    - Windows can be layout-only: insert ids into a plane layout plus `window_plane`.
    - Target tests: plane, output and scratchpad lifecycle, meaning regressions for BUG-02, 06,
      07 and 26; the `close_active_plane` re-point; remembered-view restore on replug; and
      "every plane-transition path dismisses scratchpads".
    - With TECH-10 in place, also assert on emitted IPC event sequences.
  - **Phase 2 (L):** in-process clients over `UnixStream::pair()` + `display_handle.insert_client`
    + `wayland-client` as a dev-dependency, driving `xdg_toplevel`, `ext-session-lock` and
    layer-shell. This covers SEC-07 (double lock, foreign unlock, replacement), BUG-22/23 (focus)
    and BUG-30 (pre-map fullscreen).
    - Prior art: niri's `src/tests/` fixture (headless backend plus in-process clients). Check its
      current shape before copying.
  - Keep the harness in-crate (`#[cfg(test)]`). Do not split atlaswm into lib + bin until there is
    a reason to.
- **Effort:** M for phase 1, L for phase 2. **Impact:** high. **Risk:** low (test-only, apart from
  moving the listener call). **Confidence:** high for phase-1 feasibility (I read the constructor
  and guards); medium for phase 2. **Kind:** structural (testing).

### TECH-07: One frame-composition pipeline shared by both backends (extends SMELL-G)

- **Location:**
  - `winit.rs:32-695`: `init_winit` is a single 467-code-line function. Its redraw closure
    rebuilds the lock, fullscreen, overview, label and normal element lists (about `:160-600`).
  - `drm/mod.rs:1244-2052`: `render_surface` has 503 code lines (812 in total). It builds the same
    set again, plus present, pacing, lock-ack, screencopy, frame callbacks, animation scheduling and
    the watchdog.
- **Problem.**
  - SMELL-G is known. What is new is that the *duplication across backends* has already shipped
    divergences:
    - BUG-25 (the overview hit grid differs from the drawn grid);
    - BUG-54 (nested overview drawn over the lock);
    - issue #28 (drag-target highlight not drawn on DRM);
    - PERF-01 to 03 had to be fixed per path.
  - The mode precedence "lock > overview > fullscreen > divergent/active plane" is encoded twice,
    and is untested.
- **Proposed change:**
  - Add
    `enum FrameMode { Locked(Option<LockSurface>), Overview(OverviewPrep), Fullscreen(Window),
    Plane(&OutputView /* TECH-04 */) }`.
  - `fn frame_mode(state, OutputId) -> FrameMode` is pure-ish and unit-tested for precedence. That
    precedence test alone would have caught BUG-54.
  - `fn compose(renderer, &FrameInputs, mode) -> Vec<Element>` is shared by both backends.
  - Split `render_surface` into `compose`, then `present` (queue_frame, RenderState, lock-ack,
    screencopy), then `after_present` (frame callbacks, animation scheduling, pacing, watchdog).
  - winit keeps bind, submit and callbacks.
- **Effort:** M to L. **Impact:** high (removes duplicated logic that has diverged twice).
  **Risk:** medium (render path; nested first, then TTY). **Confidence:** medium to high.
  **Kind:** structural.

### TECH-08: Keep extracting pure decisions out of the shell (the `lockack` and `render_state` pattern)

- **Location:**
  - `input.rs:631-725` (key filter closure, about 95 lines);
  - `input.rs:1297-1332` (the locked / overview / headless allowlists in `handle_action`);
  - `input.rs:494-500` plus `touch_plane_focus` plus the overview grid hit-test, copied three
    times (SMELL-C) (the screen-to-plane transform);
  - `drm/mod.rs:935-949` (the remembered, configured or active plane choice for a new camera).
- **Problem.** These are decision functions with no smithay side effects, embedded in 400- to
  530-line functions and closures, so they are untestable. The 2026-10-21 test-gap section lists
  exactly these: the key filter, the screen-to-plane transform, the confine clamp, and scroll to
  zoom. The bugs they would cover are BUG-36, 37 and 50 (keys), BUG-23 and 39 (transforms) and the
  mode allowlists.
- **Proposed change.** Do this incrementally, each piece S:
  - `fn classify_key(ctx: KeyCtx { locked, labels, submap, overview }, cfg, session, mods, raw,
    pressed) -> KeyDecision`. smithay's `ModifiersState` is a plain struct, so it is constructible
    in tests.
  - `fn action_permitted(Mode, &KeyAction) -> bool`.
  - `Viewport::screen_to_plane(local, content_offset)` in atlas-layout, next to `plane_to_screen`,
    with a round-trip test.
  - `fn camera_plane(remembered, configured, active) -> (PlaneId, Option<Viewport>)`.

  This is the cheap complement to TECH-06: pure functions need no harness.
- **Effort:** M in total. **Impact:** medium to high. **Risk:** low. **Confidence:** high.
  **Kind:** structural.

### TECH-09: Never mutate the process environment; route child env through the one spawn helper

- **Location:**
  - three `set_var` calls: `winit.rs:129` and `drm/mod.rs:496` (`WAYLAND_DISPLAY`), and
    `ipc.rs:240` (`ATLASWM_SOCKET`);
  - `input.rs:50-56` (`command_with_display`, already the single child builder);
  - `main.rs:71-86` (`dbus-update-activation-environment`).
- **Problem.**
  - BUG-58 is known: `set_var` runs after GPU/EGL init, breaking the repo's own rule in
    `docs/architecture.md:186-200`.
  - Structurally, the rule is "a discipline, not a guarantee". Every future init reorder risks UB.
  - Edition 2024 makes `set_var` `unsafe`, so an edition bump will surface this anyway.
  - There are exactly **two** child-spawn sites in the whole crate: `command_with_display` and the
    dbus call.
- **Proposed change:**
  - Add a `ChildEnv { wayland_display, ipc_socket, x_display }` on `AtlasState`, applied in
    `command_with_display` via `Command::env`.
  - Call `dbus-update-activation-environment --systemd WAYLAND_DISPLAY=<v> XDG_CURRENT_DESKTOP=<v>
    …`. The tool accepts `VAR=VALUE` arguments.
  - Delete all three `set_var` calls. The process env becomes read-only, which closes the BUG-58
    class, and an edition-2024 migration becomes trivial if wanted later.
- **Effort:** S. **Impact:** medium. **Risk:** low. Check that nothing reads our own
  `WAYLAND_DISPLAY` after init; I found nothing. **Confidence:** high. **Kind:** structural (small).

### TECH-10: IPC — derive events by diffing a view model once per loop iteration; type the `change` fields

- **Location:**
  - about 26 imperative `ipc.emit` call sites across state, input and handlers;
  - `ipc.rs:33-45` (diff caches `last_focus` and `last_output_planes`; the pattern is already
    half-adopted);
  - `main.rs:181-194` (a per-iteration closure already exists);
  - `atlas-ipc/src/lib.rs:56-127` (`change: String` everywhere).
- **Problem.**
  - "Forgot to emit" is a recurring class: QS-06 (`OutputPlane` emitted only from
    `switch_plane`), and the 2026-10-21 list of missing events (active-output change, output
    removal, title change, window-plane move).
  - The submap-exit emission is copy-pasted (`input.rs:740,750,1524`, `state.rs:3346`) — four copies.
  - Producers write string literals like `"float-on"` and `"dismiss"`, so a typo compiles.
  - The snapshot and the events are built by separate code, so they can disagree.
- **Proposed change:**
  - Add `#[derive(PartialEq)] struct IpcView { focused, active_plane, planes, outputs, submap,
    gather, summon, overview, windows: BTreeMap<id, {plane, floating, fullscreen, tags}>, anchors,
    marks }`.
  - `fn diff(&old, &new) -> Vec<Event>` is pure and unit-tested, and preserves today's ordering
    (for example, fullscreen-off before closed).
  - Compute the view in the per-iteration closure when subscribers exist and a dirty bit is set.
    The snapshot is then `IpcView` rendered as an `Event`.
  - Keep non-state events, such as config reloaded, imperative.
  - Replace the `change: String` fields with `#[serde(rename_all = "kebab-case")]` enums. The wire
    format is identical, so the bars are unaffected.
  - Add an additive `Config { change: "error", message }` event. Today a broken config is visible
    only in `session.log`.
- **Effort:** M. **Impact:** medium (bar correctness in daily use; new events for free).
  **Risk:** low to medium. Intermediate states within one dispatch get coalesced, which is
  arguably better. **Confidence:** medium. **Kind:** structural.

### TECH-11: Consolidate per-window state into one record

- **Location:**
  - `state.rs:311-338`, `:378-388`: `windows: Vec<(WindowId, Window)>`, `windows_by_id`,
    `window_plane`, `window_tags`, `window_anims`, `window_size_anims`, `window_open_anims` and
    `prev_slot_size`. That is eight parallel maps, plus mark maps.
  - Removal at `state.rs:1867-1890`; partial cleanup at `:3036-3038` and `:3113-3116`.
  - `id_for_surface` is a linear scan (`state.rs:2869`, the SMELL-B remainder).
- **Problem.**
  - Every new per-window concern adds a map that every removal and unmap path must remember.
  - `windows_by_id` was added (PERF-04) as a parallel index "maintained at the two mutation
    sites". That is the duplicated-truth risk in miniature.
  - The surface-to-id index (SMELL-B) was presumably not added because of the same risk.
- **Proposed change:**
  - `struct Managed { window, plane, tags, anims: WindowAnims { slide, size, open }, prev_slot }`
    in one `HashMap<WindowId, Managed>`, plus a `Vec<WindowId>` for order.
  - A `by_surface` index lives inside the same type, with a single `insert` and `remove`.
  - `remove_managed_window` becomes one `remove` plus mark pruning.
- **Effort:** M (mechanical). **Impact:** medium. **Risk:** low. **Confidence:** medium to high.
  **Kind:** structural.

### TECH-12: Config — declare each knob once; one bind-merge function; spans in errors

- **Location:** `config.rs:364-434` (`Config`), `:460-638` (`ScalarOverrides` with `empty`,
  `merged_with` and `resolve`), `:790` (`collect`, 532 code lines), `:1423-1515` (`parse`).
- **Problem.**
  - Each scalar knob is written in **seven places**: the `Config` field, the `ScalarOverrides`
    field, `empty()`, `merged_with()`, the `resolve()` fallback, the `collect()` arm and
    `DEFAULT_CONFIG`.
  - The `resolve()` fallbacks duplicate the `DEFAULT_CONFIG` values (for example `unwrap_or(200)`
    alongside `repeat-delay 200`). That gives two sources of default truth, although CLAUDE.md
    names `DEFAULT_CONFIG` as the one.
  - The bind-merge loop is written three times (`parse`, `:1433-1494`).
  - Errors are bare strings with no line or column. They land only in `session.log`.
- **Proposed change:**
  - Parse `DEFAULT_CONFIG` into a complete `Config` (the base). Then apply the user KDL as an
    overlay: `fn apply_node(&mut Config, &KdlNode) -> Result<()>`.
  - Delete `ScalarOverrides` (about 180 lines). A knob is then one field, one arm and one default
    line.
  - Extract `merge_binds(&mut Vec<Bind>, pairs, pan_step)`.
  - Prefix errors with `line:col` taken from the KDL node span.
  - A tactical alternative, if the overlay feels too big: `#[derive(Default)]` on
    `ScalarOverrides` removes `empty()` in five minutes.
- **Effort:** S to M. **Impact:** medium. **Risk:** low. The drift-guard and override tests already
  pin the behaviour. **Confidence:** medium (design judgment). **Kind:** structural.

### TECH-13: A verb registry — `KeyAction` to verb string, a round-trip test and a generated verb list

- **Location:** `input.rs:104-231` (`KeyAction`, about 60 variants), `config.rs:1679-1866`
  (`parse_action`, 180 code lines), `input.rs:239` and `:1315-1329` (mode policy lists).
- **Problem.**
  - Parsing is one-way. There is no `Display` or `to_verb`, so there is no round-trip test, and
    verbs cannot be listed.
  - Verbs are documented only as scattered comments in `DEFAULT_CONFIG` and the README. **There is
    no complete verb reference anywhere**, yet the roadmap's "Keybind redesign — do the full
    redesign now the verb set is largely complete" needs exactly that inventory.
  - The overview and locked allowlists are separate hand-kept lists.
- **Proposed change (minimal):**
  - `impl Display for KeyAction` producing the canonical verb.
  - A test that every variant round-trips `parse(display(a)) == a`.
  - `query verbs` / `atlasctl verbs` for completion.
  - A generated `docs/verbs.md` under the existing drift-guard pattern.
  - A static table for policy flags only if TECH-08's `action_permitted` wants it.
- **Effort:** M. **Impact:** medium. **Risk:** low. **Confidence:** medium. **Kind:** structural.

### TECH-14: Backlog and doc hygiene — one backlog, close stale issues, time-box "pending validation", refresh architecture.md

- **Location:** GitHub issues; `docs/reviews/*`; the memory index; `docs/history.md` (newest entry
  2026-07-10); `docs/testing-checklist.md`; `docs/architecture.md`.
- **Problem:**
  - **Two backlogs.** GitHub has 17 open issues; the markdown trackers hold the real list. At
    least seven open issues **appear already fixed** in code:
    - #34: keep last-good config (`state.rs:3390-3407`);
    - #35: insert/dispatch errors handled (`state.rs:810-835`);
    - #38: `repoint_plane`, which is BUG-02;
    - #39: BUG-10, fixed 2026-07-10;
    - #23: render scheduling;
    - #36 and #37: SMELL-A, PERF-05 and PERF-07;
    - #20: override-redirect windows rendered in plane space.

    Each needs a verify-then-close. Issue #6 is TECH-06.
  - **"Pending validation" sprawl.** About 12 memory entries are "AWAITING validation", several
    from June and July. `history.md` is frozen at 2026-07-10 because entries are "held" until
    validated. Yet the policy is validation through daily use, which has been continuous since.
  - **Stale docs (beyond DOC-01):**
    - `architecture.md` predates M5 multi-output. It has no divergent-output rendering, no
      explicit sync or release gate, no lock-ack barrier, no hotplug cameras and no render
      scheduling, and it says "~130 tests" (there are 204).
    - `testing-checklist.md` was last touched 2026-06-15. It contradicts the daily-use policy,
      says "CI has no display/GPU" (there is no CI) and uses the deprecated `--update-input`,
      whereas CLAUDE.md prescribes `nix flake update atlaswm`.
    - The 2026-10-21 review cites a layout fuzz harness that is not in-tree.
  - `cargo doc` for atlas-layout has 5 broken intra-doc links: `anim.rs:11` (`[0,1]`) and
    `viewport.rs:137` (`steps[0]`, `steps[last]`).
- **Proposed change:**
  - Pick one backlog: either the trackers or GitHub, not both. Close the verified-fixed issues.
  - Adopt the rule "shipped + about 2 weeks of daily use with no regression = validated". Move
    the held entries into `history.md`, and keep any genuinely-open checks in one in-repo list.
  - Retire `testing-checklist.md` or mark it historical.
  - Refresh `architecture.md` with symbol references instead of line references (per DOC-01).
  - Escape the intra-doc brackets.
- **Effort:** S. **Impact:** medium (process clarity). **Risk:** none. **Confidence:** medium.
  Whether each issue is fixed needs a per-item check, and the validation-policy change is the
  owner's call. **Kind:** process.

### TECH-15: Nix packaging simplifications

- **Location:** `flake.nix:28-34`, `flake.nix:30`, `.gitignore`.
- **Problem and proposed change:**
  - (a) `cargoLock.outputHashes."smithay-0.7.0"` must be hand-synced with the `Cargo.toml` rev on
    every smithay bump. Use `cargoLock.allowBuiltinFetchGit = true` instead. It is fine for a
    private flake (not allowed in nixpkgs proper) and removes the manual sync point.
  - (b) `version = "0.1.0"` is hard-coded. Derive it from `self.shortRev`, which feeds TECH-03.
  - (c) `src = ./.` pulls in `website/` (21 MB, including about 9 MB of mp4/webm) and `docs/`, so
    every docs edit rebuilds and retests. Use `lib.fileset`. This was noted in the 2026-10-21
    misc list and is still open.
  - (d) `.claude/settings.local.json` exists, untracked, and is not in `.gitignore`. A `git add -A`
    would commit it. Add it.
- **Effort:** S. **Impact:** low to medium. **Risk:** low. Check that (a) evaluates under the NixOS
  system flake's pure eval. **Confidence:** medium. **Kind:** tactical.

### TECH-16: Defer `sync_layout` to once per loop iteration (dirty flag), after TECH-06 exists

- **Location:** 55 synchronous `sync_layout()` call sites (input 27, state 16, …), often nested.
  Examples:
  - `map_window` calls `sync_layout` directly;
  - `remove_managed_window` → `gather_dismiss` → sync, then sync again;
  - `close_active_plane` → `step_plane` → `switch_plane` → sync, followed by a manual
    `emit_output_plane_changes` because the re-point happened after the inner sync
    (`state.rs:1957-1960`).
  - Open issue #24: the drag motion path runs a full sync per pointer event.
- **Problem.**
  - Each sync redoes `decorate` (new buffers), configure diffs for every window, divergent
    decorations, X11 reconfigures and `schedule_render`.
  - Nesting forces after-the-fact patch-ups like the one above.
- **Proposed change:**
  - `mark_dirty()` at mutation sites, and one `sync_layout` in the existing per-iteration closure
    and before any render. This is niri's refresh-once pattern.
  - Keep an explicit `sync_now()` for the few paths that hit-test the `Space` right after mutating
    it (the issue #7 note in `map_window`).
- **Effort:** M. **Impact:** medium. **Risk:** medium, from same-dispatch ordering assumptions. Do
  it only with the harness. **Confidence:** medium to low on net value. **Kind:** structural.

### TECH-17: Let the shell mint `WindowId`s instead of the layout

- **Location:** `layout.rs:128-144` (`with_id_base`, `alloc_id`), `state.rs:43-53`
  (`ID_STRIDE_SHIFT`, `MAX_PLANES` partly as an overflow guard), `state.rs:1471`, `state.rs:2099`.
  The gather layout uses base 0, which aliases plane 0's id range; that is safe only because a
  gather never mints.
- **Problem.** Identity is minted per plane layout, so global uniqueness depends on a bit-stride
  scheme and on the convention that "this layout never mints".
- **Proposed change.** One `next_window_id: u64` on `AtlasState`. Layout insert methods take the
  id. Keep a `#[cfg(test)]` convenience wrapper so the 204 tests stay readable.
- **Effort:** S to M. **Impact:** low to medium. **Risk:** low. **Confidence:** medium.
  **Kind:** structural (small).

### TECH-18: Reuse decoration buffers instead of allocating fresh `SolidColorBuffer`s per sync or per frame

- **Location:** `state.rs:507-576` (`decorate`: 4 new buffers per window plus tab strips, for the
  active plane and every divergent plane, on every sync); `state.rs:1131-1224`
  (`active_highlight_strips` and `active_seam_strips`, called **per frame per output** at
  `drm/mod.rs:1423-1424`, even for outputs that never draw them).
- **Problem.**
  - A new buffer has a new Id, so the damage tracker re-damages every border on every sync.
  - While the resize submap is active or Mod is held, highlight and seam strips are re-damaged
    every frame, and the seam path also runs `element_under` and `seam_grab` each frame.
- **Proposed change.**
  - Keep the buffers keyed by `(WindowId, edge)` and call `SolidColorBuffer::update(size, color)`,
    which keeps the Id and only bumps on change.
  - Compute highlight and seam strips only for the active output.
  - **Measure first.** Use the damage trace or render count in `trace.log`. The cost is
    unmeasured, and borders are thin.
- **Effort:** S. **Impact:** low to medium. **Risk:** low. **Confidence:** medium.
  **Kind:** tactical.

### TECH-19: Small cleanups

- `main.rs:1`: `#![allow(irrefutable_let_patterns)]` is **dead**. Removing it yields 0 warnings
  (verified in a scratch copy).
- About 14 `seat.get_keyboard().unwrap()` / `get_pointer().unwrap()` calls
  (`input.rs:295,311,442,502,631,790,791,1108`, `state.rs:3349,3799`, `session_lock.rs:128,237`, …).
  Store the `KeyboardHandle` and `PointerHandle` on `AtlasState` at init.
- Six `#[allow(clippy::too_many_arguments)]`. `decorate` takes 9 config scalars and
  `output_elements` takes 13 arguments. Pass `&DecorationStyle`, built once per config apply, plus a
  small `ViewParams { pan, zoom, size, content_offset, scale }`.
- `drm/mod.rs:804` re-derives the connector name inline instead of calling `connector_name()`
  (`:707`).
- **Effort:** S. **Impact:** low. **Risk:** none. **Confidence:** high. **Kind:** tactical.

---

## Things I'd deliberately *not* do (over-engineering flags)

- **Don't replace the 1 Hz config mtime poll with inotify.** It costs one `stat` per second.
  inotify brings editor rename-dance edge cases for no user-visible gain.
- **Don't add IPC version negotiation.** The consumers live in-repo. Build identity (TECH-03) plus
  additive serde fields (`#[serde(default)]`) is enough.
- **Don't blanket-enable strict clippy lints.** `indexing_slicing` gives 344 hits and
  `unwrap_used`/`expect_used` give 75. Most `unwrap`s are invariant lookups such as the seat
  keyboard, and they are better fixed structurally (TECH-19, TECH-02).
- **Don't restructure into `State { backend, atlas }` (niri style) now.** The 25
  `if let Some(Backend::Drm(..))` re-borrows in `drm/mod.rs` are annoying but contained. The
  harness works with `backend: None` already. Revisit only if TECH-07 stalls on borrows.
- **Don't wrap layout calls in `catch_unwind`.** I agree with the current policy. Invest in TECH-02
  and TECH-03 instead.
- **Mild existing over-engineering.**
  - `ScalarOverrides` ceremony (TECH-12) and the id-stride scheme (TECH-17).
  - Several caches rebuilt in `sync_layout` (`output_rects_cache` with its length-mismatch
    fallback, `plane_decorations`, `tab_strips`, `prev_slot_size`). Each adds a "must be rebuilt in
    sync" invariant.
  - TECH-04's `OutputView` should *replace* several of these caches rather than add another.

---

## New bugs noticed (not in any tracker; verify before acting)

- **BUG-60. Windows on a non-active monitor's plane never receive their slot-size configure
  (medium-low severity; confidence medium to high from code; runtime unverified).**
  - Where: `sync_layout`'s configure loop iterates only `decorate(self.active_layout())`
    placements (`state.rs:2996-3103`). The non-active output renders its plane from
    `plane_decorations` (`state.rs:3131-3154`, `drm/mod.rs:1352`) at the new rects.
  - Effect: when a sibling closes on the other monitor, when a window rule maps a window onto the
    plane that monitor shows, or when `gaps` is reloaded, the Wayland windows there keep their old
    size (or the client-chosen size) inside the new slot. Borders and content stay mismatched until
    the pointer crosses to that monitor.
  - X11 windows *are* reconfigured from their home-plane placements (`reconfigure_x11_positions`,
    `state.rs:2508-2520`), so the two window kinds are inconsistent.
  - Fix: TECH-04 step 1.
- **BUG-61. Inactive outputs stay mapped in the `Space` at a stale pan (low severity today;
  confidence medium on the mechanism, low on impact).**
  - Where: every new output is `map_output(.., (0,0))` (`drm/mod.rs:902`), `sync_layout` re-maps
    only the active one (`state.rs:3164-3170`), and outputs are unmapped only at teardown.
  - Effect: `Space::refresh` sends `wl_surface.enter`/`leave` against stale rects. Active-plane
    windows "enter" a monitor they are not on. Windows actually displayed on the non-active
    monitor are unmapped, so they get `output_leave` and have entered **no** output, which means
    no scale or transform hints.
  - `unconstrain_popup` (`xdg_shell.rs:463-471`) can pick a stale output rect.
  - Harmless at equal scales. Likely visible on a mixed-scale setup (laptop plus external) as
    wrong buffer scale (unverified).
- **BUG-62. The non-active output draws floats beneath tiled windows (confidence medium to high
  from code; runtime unverified).**
  - Where: `output_elements_for_plane` (`render.rs:449-471`) emits windows in `placements()`
    order, which puts tiles first and floats last (`layout.rs:554`). Element lists are
    front-to-back (the code's own comment at `render.rs:209-211`; smithay's damage tracker
    contract).
  - Effect: on the non-active monitor, floats render *under* overlapping tiles, and the focused
    window is not raised. They pop to the front when the pointer crosses.
  - This path also ignores open animations, slide positions, and popups (documented).
  - Fix: TECH-04 step 2.

---

## TECH-20: 2026-12-05 code-quality pass

A fresh-eyes agent review, scoped to small fixes not already in any tracker.
Most of it is code written after the review base `ad6e680`. Each claim was
checked against the code before acting.

Done on branch `chore/review-cleanups` (tests added where behaviour is
involved):
1. **xdg-activation tokens pruned.** Tokens nobody redeemed piled up for the
   whole session. They are now dropped after `TOKEN_TTL` (10 min), which is far
   past the 10 s hand-off window because smithay ignores unknown tokens, so a
   pruned token can't even mark urgency. The policy is a tested pure fn.
2. **One lock/inhibitor escape filter.** The locked and shortcuts-inhibited key
   branches were identical copies. Both now call `Config::escape_bind`, with a
   test (VT switch escapes, an ordinary bind doesn't).
3. **Six doc comments back on their items.** These included `sync_layout`'s,
   which sat on `emit_output_plane_changes`. A stale "outputs is non-empty"
   invariant was dropped, and one broken rustdoc link fixed.
4. **`in_complex_view_mode()`.** One predicate replaces three copies in the
   render/animation fallbacks.
5. **`parse_key_pattern`.** The "the key must come last" error could never fire
   (the keysym lookup failed first). Now checked first, and tested.
6. **Consolidations:**
   - `plane_arg`, for three verbs whose messages had drifted; the wording is
     now pinned by a test.
   - `compile_keymap`, so `--check-config` validates the keymap binds use.
   - `displayed_view()`, replacing five glide-capture copies; `fit-toggle`
     dispatches to the ZoomFit/ZoomReset arm.
   - `tags::apply`, so window and group tagging share one tested function.

Left on purpose, worth doing only while working in the area:
- **Item 10:** per-frame overlay/banner rebuilds and the never-trimmed label
  cache. Unmeasured.
- **Small duplicates:**
  - TouchCancel vs `reset_touch_tracking`;
  - touch-overview tap vs `overview_jump`;
  - two Wayland/X11 close matches;
  - a redundant `type_complexity` allow on `tablet_move`;
  - an unused `_vp` in `sync_layout`;
  - three neighbour-plane modulo sites;
  - two 4-edge border builders;
  - about 15 `planes.iter().find(|p| p.id == X)` sites, which a
    `plane(id)`/`plane_mut(id)` helper would cover;
  - two X11 slot lookups;
  - a 4th copy of the 0.01 zoom floor at `gestures.rs:95`.
