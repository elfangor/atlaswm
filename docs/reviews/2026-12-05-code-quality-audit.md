# Code-quality audit — 2026-12-05 (`next` @ ddbe828)

Written for one reader: a seasoned Rust developer opening the code base for
the first time. Two read-only reviewers read it that way, one on the library
crates (`atlas-layout`, `atlas-ipc`, `atlasctl`, workspace setup), one on the
`atlaswm` shell. Inputs: a clippy run with `pedantic`, `nursery`,
`unwrap_used`, `expect_used`, `indexing_slicing`, `panic`,
`undocumented_unsafe_blocks` and `missing_docs` on production code (counts
below). The behaviour bugs and the soundness item were re-checked by hand;
BUG-63 was reproduced nested, then fixed the same day (62f79f4); BUG-64's
focus half was fixed too (7941e6a). Items already tracked (TECH-01..20, SMELL-*)
are referenced, not repeated. New prefix: `QUAL-`.

**Verdict.** The design is sound and an expert will see it: a dependency-free
layout core behind a Cargo boundary, a fuzzer with a shrinker and an
invariant checker, pure tested decision modules in the shell, explicit sync
done properly, little `unsafe`, clippy clean under `-D warnings`. What they
will criticise first is scale and polish in the shell: a 103-field
`AtlasState`, functions of 500–900 lines that keep growing, comments that
describe the code as it was during bring-up, `Result<_, String>` errors, and
bool-typed APIs. Most of the visible polish items are small (effort S).

## First hour: what an expert will notice first

1. **`AtlasState` is a god object** — 103 fields (102 `pub`) at
   `state.rs:202-546`, 157 inherent methods across six files; other modules
   reach into `state.outputs` 98×, `state.planes` 58×, `state.config` 82×.
   (QUAL-01; TECH-11, SMELL-F.)
2. **Very long functions, still growing** — `process_input_event` 905 lines
   (`input.rs:765`), `render_surface` 822 (`backend/drm/mod.rs:1447`),
   `init_winit` 669 with the frame composition in a closure (`winit.rs:32`),
   `config::collect` 618, `dispatch_action` 481, `sync_layout` 334. `input.rs`
   grew from 1,789 to 2,226 lines since the 12-04 review. (QUAL-02.)
3. **A `&mut [u8]` over client shared memory** (`screencopy.rs:511`), which
   smithay's own docs call undefined behaviour. (QUAL-03.)
4. **Comments that contradict the code** — the DRM module doc says "NO input
   yet", "no VT switching", "has NOT been exercised against real hardware"
   (`backend/drm/mod.rs:5-23`); 13 plan-era "Task N" and 33 "Phase N"
   comments; misplaced doc comments. (QUAL-04.)
5. **`Result<T, String>`** in ~25 signatures, `Box<dyn Error>` from `main`,
   `process::exit(1)` inside a constructor. (QUAL-05.)
6. **23 `seat.get_keyboard()/get_pointer().unwrap()`** and panicking
   `Backend::winit()` accessors. (QUAL-06; TECH-19.)
7. **Bools where enums belong** — `ZoomLadder(true)` means *out*,
   `split_spawn(true)`, `force_join(r, c, i, tc, ti, as_first)`,
   `resize_focused(axis, grow: bool, …)`; mutually exclusive modes stored as
   independent `Option`s and flags. (QUAL-08, QUAL-22.)
8. **`atlasctl` hand-builds JSON** and never uses the `atlas_ipc::Request`
   type it depends on; past the envelope the protocol is
   `String`/`serde_json::Value`. (QUAL-19, QUAL-20.)
9. **libc FFI with safe equivalents in the tree** — 4 of the 7 `unsafe`
   blocks are `dup2`, `clock_gettime`, `getsockopt`, `geteuid`, all in
   `rustix` (already a dependency through smithay); 3 lack a `SAFETY`
   comment, one cites the wrong precondition. (QUAL-07.)
10. **Workspace hygiene** — edition 2021, no `rust-version`, no
    `[workspace.lints]`, no `#![forbid(unsafe_code)]` on the three crates that
    have none, `Layout` without `Debug`/`Clone`, no `#[must_use]`.
    (QUAL-21, QUAL-24, QUAL-34.)

## Index

| ID | Sev. | Crate | Finding | Effort |
|---|---|---|---|---|
| BUG-63 | 🟠 medium | atlaswm | X11 tiled windows end every sync at the **un-gapped** slot (reproduced) | S |
| BUG-64 | 🟢 low | atlaswm | Clicking empty canvas bypasses `sync_layout`: focus cleared behind the layout's back | S |
| QUAL-01 | high | atlaswm | `AtlasState` god object; `pub` everywhere in a binary crate | L |
| QUAL-02 | high | atlaswm | 500–900-line functions, growing | M |
| QUAL-03 | high | atlaswm | Unsound `&mut [u8]` over client shm in screencopy | S |
| QUAL-04 | medium | both | Stale, misleading and misplaced comments/docs | S |
| QUAL-05 | medium | atlaswm | Error handling: `Result<_, String>`, `exit(1)` in a constructor | M |
| QUAL-06 | medium | atlaswm | Seat-handle unwraps; backend abstraction leaks and panics | S–M |
| QUAL-07 | medium | atlaswm | `unsafe` hygiene: rustix instead of libc, SAFETY comments | S |
| QUAL-08 | medium | atlaswm | Illegal states representable: mode flags, bool actions | M |
| QUAL-09 | low-med | atlaswm | Float→int truncation of plane coordinates; `label_size` type | S |
| QUAL-10 | medium | atlaswm | Plane-pool invariants live in `expect`s and convention | M |
| QUAL-11 | low | atlaswm | `XwmHandlerImpl` mirror trait + macro | S |
| QUAL-12 | low | atlaswm | A second logging system next to `tracing`; XWayland output discarded | S–M |
| QUAL-13 | low-med | atlaswm | Screencopy re-creates its damage tracker and texture per capture | M |
| QUAL-14 | low | both | Per-frame allocations, O(n) lookups per commit | S |
| QUAL-15 | low | both | Naming inconsistencies | S |
| QUAL-16 | low-med | atlaswm | Config: hand-typed labels, separate startup and reload paths | M |
| QUAL-17 | low | atlaswm | Panicking `From` impl | S |
| QUAL-18 | nit | atlaswm | `#[allow]` audit | S |
| QUAL-19 | medium | atlasctl | Bypasses `atlas_ipc::Request` | S |
| QUAL-20 | medium | atlas-ipc | Untyped queries and responses; `String` errors | M |
| QUAL-21 | medium | atlas-layout | Missing std traits (`Layout` has no `Debug`/`Clone`); thin geometry types | S |
| QUAL-22 | medium | atlas-layout | Bool parameters; three spellings of "orientation" | M |
| QUAL-23 | medium | atlas-layout | Index-tuple addressing; `unreachable!` after `mem::replace` | M |
| QUAL-24 | medium | atlas-layout | No `#[must_use]`; single-window move isn't transactional | S |
| QUAL-25 | low-med | both | The shell composes layout ops; the fuzzer tests a copy | S |
| QUAL-26 | low | atlas-layout | Two import paths per item; profile-dependent public API | S |
| QUAL-27 | low-med | atlas-layout | Numeric domain not enforced in the library (BUG-56) | S |
| QUAL-28 | low | atlas-ipc | Not set up for protocol evolution | S |
| QUAL-29 | low | atlas-layout | `ResizeTarget` is a raw index handle (wrong highlight) | S–M |
| QUAL-30 | nit | atlas-layout | Dead `KnownBugs` scaffolding; tests named after failures | S |
| QUAL-31 | low | atlasctl | EPIPE panic, help on stderr, one exit code for everything | S |
| QUAL-32 | low | atlas-layout | `layout.rs` is 3,366 lines | M |
| QUAL-33 | low | libs | One-line crate docs, no doctests, ~160 undocumented pub items | S–M |
| QUAL-34 | low | workspace | rust-version, edition, lints, workspace deps, metadata | S |

**Suggested order before sharing the code:** the S items that are most
visible: QUAL-03, -04, -06, -07, -19, -21, -31, -34, -17, -18, then BUG-63
and BUG-64. For the L/M structural items (QUAL-01, -02, -08, -10, -20, -22,
-23), a short "known design debt" section in `docs/architecture.md` pointing
at their trackers tells an expert that you know.

---

## Behaviour bugs found on the way

### BUG-63 — X11 tiled windows end every sync at the un-gapped slot

`decorate` insets tiled placements by the gap (`state.rs:612-624`), and
`sync_layout` configures X11 windows with that rect. Then
`reconfigure_x11_positions()` runs at the end of `sync_layout`
(`state.rs:3634`, and after view glides at `:1608`) and re-configures every
X11 window from the raw `placements()` (`state.rs:2805-2838`). For X11 the
last configure wins. Added by 830204c (2026-06-24).

**Reproduced** (nested): config `gaps 8`, one tiled `xterm` spawned over IPC
(`atlasctl action spawn:xterm`), then `xwininfo -root -tree` run inside the
nested session. The xterm sits in a 476×1044 slot at x 476. With `gaps 8`, from startup or by live
reload, and after a focus change, `xwininfo` in the nested XWayland reports
`476x1044+476+0`, the raw slot; the gapped rect is 468×1036 at +480+4. So with
gaps on, every X11 window is `gap` px larger than its slot, drawn over the
gap and its border, and its idea of its own position is `gap/2` off from
where it is drawn (menus and popups shift). `gaps 0` is unaffected. The
"Steam clamps; mismatch is PERMANENT" comment (`state.rs:351-358`) may be
this bug.

**Fix:** one `slot_rect(id)` helper returning the decorated rect, used by
`sync_layout`, `reconfigure_x11_positions` and the `configure_request` reply
(`xwayland.rs:283-310`). Effort S.

### BUG-64 — Clicking empty canvas bypasses `sync_layout`

`input.rs:1236-1251` deactivates every window and sets keyboard focus to
`None` directly. The layout's focus is untouched: the border still marks the
old window, keys go nowhere, IPC still reports the old focus, and the next
`sync_layout` silently re-focuses it. Mod+right-click in a gap between tiles
lands here too, so it clears focus instead of starting a resize (mouse-resize
review finding 3). The unmanaged-element branch above it (`:1224-1235`) may
be dead since issue #20. Fix: change focus in the layout, then
`sync_layout`; route a gap press to the nearest seam. Effort S.

**Status:** the owner chose to keep the focused window: a press on empty
canvas no longer touches focus (7941e6a). A Mod+right-click in a gap still
starts no resize.

## Shell crate (`atlaswm`)

**QUAL-01 — God object.** 103 fields (102 `pub`), 157 methods; of 406
items in the crate 356 are `pub` and 50 `pub(crate)`, which mean the same in
a binary crate. A `pub use crate::tags::TagVerb` sits inside `state.rs:4335`.
Fix: private sub-structs that own their invariants (`PlanePool`, `Outputs`,
`LockState`, `InputState`, `Protocols`), not just a file split; start with
the plane pool (QUAL-10). One visibility convention. Tracked as TECH-11 /
SMELL-F; this is the first thing an outsider sees.

**QUAL-02 — Long functions.** See first-hour 2. FUNC-09 gestures and FUNC-34
tablet landed inline in `process_input_event`. Fix: one `on_keyboard`,
`on_pointer_button`, … method per `InputEvent` arm (the keyboard arm is ~190
lines, `PointerButton` ~270), as anvil and niri do; `too_many_lines` as a
ratchet on the six worst. TECH-07 covers the two render functions.

**QUAL-03 — Unsound slice over client shm.** `screencopy.rs:507-521` builds
`std::slice::from_raw_parts_mut(ptr, len)` inside
`with_buffer_contents_mut`. smithay (`wayland/shm/mod.rs:276-279`): "Creating
a reference or slice into this memory is undefined behavior if it is mutated
by the client while the reference exists." The client controls that. Bounds
are checked, so writes stay inside the buffer; this is a soundness defect,
not an overflow. The SAFETY comment doesn't address it. Fix: keep the bounds
check and write each row with `ptr::copy_nonoverlapping(src, ptr.add(d), n)`.
S.

**QUAL-04 — Stale comments (both crates).**
- shell: `backend/drm/mod.rs:5-23` (module doc), `:108-110` ("dmabuf/lease/
  syncobj deferred"), `:619-624` ("stub … that is Task 5"), `:228-229` ("for
  now we only log" above a full VT handler); `main.rs:39-44`
  (`redirect_session_log`'s doc glued onto `GIT_REV`); `screencopy.rs:477`
  ("with YInvert") vs `:526` ("No YInvert"); `state.rs:120-122, 146-150`
  (phase narration); pre-rename verb names in docs (`state.rs:400, 427, 1235,
  1251, 4351`, `system_bell.rs:9`, `activation.rs:11`); 178 tracker-ID
  references an outsider can't resolve; no module docs on `state.rs`,
  `input.rs`, `main.rs`, `winit.rs`, `handlers/{mod,compositor,dmabuf,xdg_shell}.rs`.
- libraries: `insert_window`'s doc sits on `add_group` (`layout.rs:266-272`);
  `layout.rs:1016` ("floored at 1px", now `min_px`), `:117-118` ("never below
  1", the floor is 20), milestone narration (`:55, 461, 811`);
  `node.rs:296-298` promises a return value that isn't returned;
  `invariants.rs:45-46`; `fuzz.rs:548-553` mentions `#[ignore]`d tests that
  no longer exist.
Fix: one sweep that states the contract, not the history. S.

**QUAL-05 — Error handling.** ~25 `Result<T, String>` signatures in
`config.rs` and `backend/drm/mod.rs`; `main` returns `Box<dyn Error>` fed by
`.map_err(|e| format!(..))?`; `std::process::exit(1)` in the constructor path
(`state.rs:937-946`); the one typed error, `DeviceAddError`, has no
`source()` (`backend/drm/mod.rs:215`). 35 `let _ =` sites, mostly justified.
Fix: `anyhow` with `.context()` at init; a typed config error carrying a
span (overlaps TECH-12). M.

**QUAL-06 — Seat handles and the backend seam.** 23 of the 69
`unwrap`/`expect` sites are `seat.get_keyboard()/get_pointer()` (18 in
`input.rs`), while `state.rs:1406` already uses `let … else`. Store the
`KeyboardHandle`/`PointerHandle` at init (TECH-19, 15 minutes). Backend:
panicking `Backend::winit()/winit_mut()` (`backend/mod.rs:26-40`),
`matches!(…Winit)` then `.unwrap().winit_mut()` (`state.rs:3202-3203`), four
`state.backend.as_mut().unwrap().winit_mut()` (`winit.rs:162, 261, 475,
588`), generic code calling `crate::backend::drm::*` (`state.rs:2674, 3205,
3218, 3720-3723`; `handlers/mod.rs:78`), DRM-only `gpu_health` on the shared
state (`state.rs:545`). Fix: a handful of methods on `Backend`
(`schedule_render`, `apply_output_modes`, `set_leds`,
`apply_pointer_config`). S–M.

**QUAL-07 — `unsafe` hygiene.** Replace `main.rs:84` `dup2` →
`rustix::stdio::dup2_stderr`, `screencopy.rs:374` `clock_gettime` →
`rustix::time::clock_gettime`, `ipc.rs:317` `getsockopt` →
`rustix::net::sockopt::socket_peercred`, `ipc.rs:330` `geteuid` →
`rustix::process::geteuid`; drop the `libc` dependency. The two remaining
blocks are required by smithay (`state.rs:969` `dispatch_clients`,
`backend/drm/mod.rs:652` `GlesRenderer::new`); fix the SAFETY comment at
`backend/drm/mod.rs:646`, which cites native-display lifetime while smithay's
contract for `EGLDisplay::new` is about foreign
`eglGetPlatformDisplay`/`eglTerminate`. Then
`clippy::undocumented_unsafe_blocks = "deny"`. S.

**QUAL-08 — Illegal states.** `gather` and `summon` are "mutually exclusive"
but two `Option`s (`state.rs:362-368`); the mode flags `overview`, `labels`,
`key_prompt`, `help`, `locked`, `active_submap` have a precedence re-derived
in the key filter and twice in the renderers; actions `ZoomLadder(bool)`
(`config.rs:2227`), `ResizeX(bool)`, `CycleWidth(bool)`, `TabCycle(bool)`;
`KeyAction::Pan` bakes the config's `pan_step` in at parse time
(`config.rs:2218-2223`), so an action isn't a pure verb (blocks TECH-13's
round-trip). Fix: a `Mode` enum with one precedence function; small enums
for directions. M.

**QUAL-09 — Casts.** ~20 `as i32` truncate toward zero on a plane where
negative coordinates are normal (`input.rs:1153, 1193`; `state.rs:1410`;
`overview.rs:106-107, 141-142`; `grabs.rs:137-146`), while `input.rs:701`
already uses `to_i32_round()`: use `to_i32_floor()`/`to_i32_round()`
consistently. `label_size` is parsed as `i32` then cast `as u32` in five
places (`backend/drm/mod.rs:1573`, `winit.rs:204, 449`, `state.rs:3808,
3879`): parse it as `u32`. Client `u32`↔`i32` conversions are safe in
practice (X11 sizes are `u16`; screencopy validates first). S.

**QUAL-10 — Plane pool.** "The active plane exists" is `expect`ed at
`state.rs:1452, 1462, 1694, 2055` (BUG-02 broke it once); `active` is written
from three files (SMELL-D); 19 linear `planes.iter().find(..)` lookups;
`ensure_plane` indexes `planes[n - 1]` with no lower bound
(`state.rs:1841-1849`), safe only because the parsers reject 0. Fix: a
`PlanePool` with private fields and `plane(id)`/`plane_mut(id)`, and a
`PlaneOrdinal(NonZeroUsize)` produced by the parser. M.

**QUAL-11 — `XwmHandlerImpl`.** ~150 lines (`xwayland.rs:519-660`): a trait
re-declaring smithay's `XwmHandler` minus `XwmId`, plus a macro taking a
getter, invoked once with an identity macro. Implement `XwmHandler`
directly; two of the six `too_many_arguments` allows go with it. S.

**QUAL-12 — Logging.** `Trace` beside `tracing`; `Trace::is_enabled()` always
returns `true` (documented, but 51 guards are dead weight); the
`XDG_STATE_HOME` resolution is duplicated (`main.rs:70-76`, `trace.rs:102-108`);
format strings and structured fields are mixed; XWayland's stdout and stderr
go to `Stdio::null` (`xwayland.rs:106-107`), so its crashes never reach
`session.log`. Fix: the flight recorder as a `tracing_subscriber::Layer`
ring buffer, action lines as `tracing` events with target
`atlaswm::action`; XWayland output to the session log. S–M.

**QUAL-13 — Screencopy cost.** A fresh `OutputDamageTracker` and a full
re-render per capture (`screencopy.rs:464, 496`), a new offscreen texture per
shm capture (`:492`). Fix: a tracker and texture per capture session. Also
check `renderer.wait(&sync)` at `:470`: the comment says "make sure the GPU
is done", but the GLES renderer may satisfy it with a GPU-side wait, in which
case `ready` can reach the client before the frame is complete. M.

**QUAL-14 — Allocation and lookups.** Per output per frame: a `HashMap` and
three `Vec`s (`render.rs:320-323`) and the strip grouping (`render.rs:184-187`);
the DRM overview re-runs `placements()` for every plane every frame
(`backend/drm/mod.rs:1588-1591`); `label.to_string()` per badge per frame
(`render.rs:93`); a linear window scan on every surface commit
(`xdg_shell.rs:281-311`, `state.rs:3185-3191`; SMELL-B). In the library:
`placements()` discards the strips it computed (`layout.rs:611`), `decorate`
walks twice and calls `is_floating` per placement (`state.rs:615-631`),
`Node::windows()` allocates at every level (`node.rs:90-98`). Fix: store the
`WindowId` in `Window::user_data()` (O(1) both ways, and the
`mutable_key_type` allow goes); one `geometry()` call returning placements
and strips. Unmeasured: measure first.

**QUAL-15 — Naming.** `state.active` (a `PlaneId`) next to `active_output`;
the seat is named `"winit"` in DRM sessions too (`state.rs:758`, visible to
clients as `wl_seat.name`); `tab_strips` also holds borders
(`state.rs:472-475`); "camera" and "output" for one thing; `handle_action`
vs `dispatch_action`; `KeyAction` doubles as the IPC action type. Library:
`add_group` mints an id while `add_float` adopts one; `Viewport::pan()`
mutates while `pan_point()` reads; `(f, x, y)` vs `Point` arguments.

**QUAL-16 — Config parsing.** 141 string match arms and 42
`single_arg(node, "label")` calls with hand-typed labels that can drift from
the node name; startup and reload apply the config through different paths
(`state.rs:689-931` vs `:3644-3732`). A derive-based KDL decoder is the
textbook answer, but the common ones target KDL v1 while the config uses v2
`#true` (unverified). Extends TECH-12. M.

**QUAL-17 — Panicking `From`.** `From<KeyboardFocusTarget> for WlSurface`
panics on an X11 surface without a `wl_surface` (`focus.rs:86-94`);
protocol-invariant today, but `From` must not fail: make it `TryFrom` or a
method returning `Option`. `for_window` returns an `Option` that is always
`Some` (`focus.rs:58`). S.

**QUAL-18 — `#[allow]`s.** `#![allow(irrefutable_let_patterns)]`
(`main.rs:1`) is dead (TECH-19); `type_complexity` at `input.rs:450` is
already covered by the `SurfaceFocus` alias; six `too_many_arguments` (three
go with QUAL-11, two with a `ViewParams` struct). `mutable_key_type`,
`large_enum_variant` ×2 and `unnecessary_unwrap` are justified and commented.

## Library crates

**QUAL-19 — `atlasctl` bypasses its protocol crate.** `atlasctl/src/main.rs:22-29`
builds requests with `serde_json::json!`; `default-config` is sent as a
query; subscribe and default-config handling re-derive the command by
string-comparing `args[0]`. Fix: parse argv into an enum, map it to
`atlas_ipc::Request`, serialize that. S.

**QUAL-20 — Stringly protocol.** `Query { query: String }` and
`Ok { ok: serde_json::Value }` (`atlas-ipc/src/lib.rs:15, 25`) put
`serde_json` in the public API; the viewport, version, binds and scanout
responses are ad-hoc `json!` in the shell (`ipc.rs:529-640`), against the
crate's own "single definition of the wire format"; `discover_socket*`
returns `Result<PathBuf, String>` (`:222-243`). Fix: a kebab-case
`enum Query` with the usage text generated from it, one struct per response,
an `enum DiscoverError`. The `change: String` half is TECH-10. M.

**QUAL-21 — Traits and geometry.** `Layout` and `DetachedGroup` derive
nothing (`layout.rs:84, 103`), so the shell's `Plane`/`Gather` can't derive
`Debug` either; geometry types lack `Default`/`Hash` and helpers (the rect
union fold is written twice, `layout.rs:617-627, 645-654`; 32 hand-rolled
centre computations); `SizeAnim` uses `(i32, i32)` instead of `Size`
(`anim.rs:121-124`); `WindowId` has no `Display`. Fix: derives,
`Rect::{center, union, contains_point}`, `Point` add/sub,
`#![warn(missing_debug_implementations)]`. S.

**QUAL-22 — Bool parameters.** `Node::Split { horizontal: bool }`
(`node.rs:76`) and `Axis` (`resize.rs:9`) are two spellings, plus nine
`matches!(dir, Left | Right)`; `forward`/`grow`/`first` bools at
`layout.rs:486, 765, 903, 957, 1486, 1697`, `resize.rs:228, 289, 476`,
`viewport.rs:139`, `tree_neighbor(root, path, bool, bool)` (`node.rs:298`).
Fix: one `Axis`, `Dir::axis()`, `Dir::is_forward()`, `enum Step { Next, Prev }`,
a signed step or `Grow/Shrink` for resizes. M, mechanical.

**QUAL-23 — Index tuples.** `self.rows[r].columns[c].cells[i]` 34 times;
`force_join` takes five `usize`s (`layout.rs:1486`); `let … else {
unreachable!() }` right after `mem::replace` (`layout.rs:500-523, 1092, 1118,
1161`); `Node::at`/`at_mut` silently return `self` on a non-split
(`node.rs:126-140`). The indices are sound (each comes from `find()` in the
same method; TECH-02's checker and fuzz back them); the cost is
reviewability. Fix: `struct CellAddr { r, c, i }` with `cell()`/`cell_mut()`;
build the node, then replace; a `debug_assert!` in `at`. This also answers
the 318 `indexing_slicing` hits structurally. M.

**QUAL-24 — `#[must_use]` and transactional moves.** Dropping
`detach_active_group()`'s `Option<DetachedGroup>` (`layout.rs:296`) silently
loses a group; `insert_window`/`add_group` return the only handle to the new
window. A single window moves by `remove_window(id)` (returns `()`) then
`adopt_window(id)`, which doesn't check the id is absent
(`layout.rs:392, 419-441`; shell `state.rs:1925-1928`): if the target plane
lookup fails in between, the window has left the layout. Fix:
`#[must_use]`, `take_window -> Option<TakenWindow>` mirroring the group
API, a `debug_assert!` in `adopt_window`. S.

**QUAL-25 — Composition in the shell.** `Placement::Tab` is three layout
calls in the shell (`state.rs:2062-2078`), and the fuzzer copies that
sequence (`fuzz.rs:279-286`) instead of testing the shell's.
`focused_is_tabbed` (`layout.rs:1676`) exists only for it. Fix:
`Layout::insert(Placement) -> WindowId`, which also removes
`split_spawn(bool)`. S.

**QUAL-26 — Public surface.** `pub mod` plus root `pub use`
(`atlas-layout/src/lib.rs:3-20`) gives every item two paths and makes
`anim::lerp_point`/`lerp_f32` public by accident; `check_invariants` exists
only under `cfg(any(test, debug_assertions))` (`invariants.rs:73`), so the
API changes with the profile. Fix: private modules re-exported from the
root; compile the checker always, or behind a feature. S.

**QUAL-27 — Numeric domain.** The library trusts the shell's ratio parsing:
`ratio: f32` used as-is (`layout.rs:984-1050`), unchecked `x += col.width`
(`layout.rs:579-602`); the fuzzer's `RATIOS` stop at 1.5 (`fuzz.rs:45`), so
it can never find BUG-56 (`column-width-set:1e7` → `i32::MAX`). Fix: clamp
in `Layout` (or a `Ratio` newtype); add extreme values to the fuzzer. S.

**QUAL-28 — Protocol evolution.** No `#[non_exhaustive]`/`#[serde(other)]`
on `Event` (`atlas-ipc/src/lib.rs:32`), so Rust clients break on a new
event; keep `Request` exhaustive (the server wants the match). The untagged
`Request` parses `{"action":…,"query":…}` as `Action`
(`deny_unknown_fields`). `r#mod` → `modifier` with `#[serde(rename = "mod")]`.
S.

**QUAL-29 — `ResizeTarget` as a raw index.** `ResizeTarget::{ColumnWidth{r,c},
CellShare{r,c,i}, RowHeight{r}}` (`resize.rs:100-111`) is kept for the whole
resize submap and resolved every frame (`state.rs:1364`); a window opening
or closing meanwhile highlights whatever now sits at `(r, c)` (resolution
uses `.get()`, so no panic). `SeamTarget` already defends with anchors.
Both expose fields the shell never reads. Fix: opaque structs holding anchor
`WindowId`s. S–M.

**QUAL-30 — Dead scaffolding.** `KnownBugs` (`invariants.rs:61-66`) is a unit
struct threaded as `_known` through ~6 signatures; `Known` in
`fuzz.rs:183-189`; the `open_bugs` tests are named after the failure
(`bug42_..._leaves_no_focus`). Delete; rename the module `regressions` with
names stating the property.

**QUAL-31 — `atlasctl` ergonomics.** `atlasctl subscribe | head -1` panics
on EPIPE (`println!`) with exit 101; `-h`/`--help` print usage to stderr
with exit 2; no `--version`; exit 2 for usage, connection and server errors
alike; `default-config` prints nothing when the reply isn't a string
(`main.rs:16-17, 45, 53-57`). Fix: `fn main() -> ExitCode`, `writeln!` with
`BrokenPipe` as success, help to stdout with 0, distinct exit codes. S.

**QUAL-32 — `layout.rs` size.** 3,366 lines (~1,700 production). Split
`impl Layout` by concern (groups, focus, moves/eject, tabs, floats) as
`resize.rs` already is, tests in `layout/tests.rs`. M.

**QUAL-33 — Library docs.** One-line crate doc, zero doctests, ~160 pub items
undocumented, no module doc on `geometry.rs`; the atlas-ipc round-trip tests
are "the format docs" but never reach rustdoc. Fix: a crate doc on the model
(rows → columns → cells → nodes) with one runnable example; the wire
examples as doc examples on each type. S–M.

**QUAL-34 — Workspace setup.** Edition 2021 (move the three small crates to
2024 with `cargo fix --edition` first; the shell separately, since if-let
temporary scoping changes drop timing, and after TECH-09); no `rust-version`
although the Debian docs tell users to switch to rustup when `rustc` is too
old (Cargo would say exactly that); `serde_json` declared three times; no
`description` on atlas-ipc/atlasctl, no `repository`/`readme`/`keywords`, no
`publish = false`. Proposed:

```toml
[workspace.package]
rust-version = "1.NN"   # the floor smithay master + the nixpkgs toolchain need

[workspace.dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[workspace.lints.rust]
rust_2018_idioms = { level = "warn", priority = -1 }
missing_debug_implementations = "warn"

[workspace.lints.clippy]
dbg_macro = "warn"
todo = "warn"
undocumented_unsafe_blocks = "deny"
derive_partial_eq_without_eq = "warn"

[workspace.lints.rustdoc]
broken_intra_doc_links = "deny"
```

plus `#![forbid(unsafe_code)]` in `atlas-layout`, `atlas-ipc` and
`atlasctl`, and `#![warn(missing_docs)]` in `atlas-ipc` (its field docs are
the protocol spec).

## Lint triage

Counts (production code, `-W pedantic -W nursery` and the restriction lints
named above):

| Lint | atlas-layout | atlaswm | other |
|---|---|---|---|
| `indexing_slicing` | 318 | 73 | |
| `missing_docs` | 90 | 45 | atlas-ipc 71 |
| `cast_possible_truncation` / `cast_sign_loss` / `cast_possible_wrap` | 23 / – / – | 89 / 40 / 28 | |
| `unwrap_used` / `expect_used` | 7 / 9 | 46 / 23 | |
| `must_use_candidate` | 56 | | |
| `too_many_lines` | | 14 | |
| `undocumented_unsafe_blocks` | | 3 | |

**Act on:** `undocumented_unsafe_blocks` (deny); `unwrap_used` structurally
(seat handles, `Backend` methods, plane pool), not with a blanket deny;
`too_many_lines` as a ratchet; the ~20 float→int coordinate casts;
`needless_pass_by_ref_mut` (`run_query(&mut AtlasState)` at `ipc.rs:527`
should take `&`); `unnecessary_wraps` (`focus.rs:58`); `option_option`
(`ipc.rs:39`, `grabs.rs:82`); `missing_docs` on atlas-ipc;
`derive_partial_eq_without_eq`; rustc's `missing_debug_implementations`.
Design signals, not lints to satisfy: `struct_excessive_bools` (the mode
flags; `KeyPattern`'s five bools), `indexing_slicing` (24 shell sites are
`outputs[index_of_output(id)]`, which wants `output_mut(id)`; the layout
sites want `CellAddr`).

**Noise here:** `doc_markdown`, `use_self`, `cast_lossless`,
`cast_precision_loss`, `map_unwrap_or`, `missing_const_for_fn`,
`missing_docs`/`missing_panics_doc` in the binary crate,
`redundant_pub_crate`, `expect_used` (an `expect` message is how the panic
policy documents an invariant), `must_use_candidate` (hand-apply to ~6
items), `float_cmp` (the exact compare at `state.rs:1504` is intended),
`significant_drop_tightening` (short `with_states` closures), the
style-only pedantic lints.

## Tracked items that look more urgent from outside

- **TECH-19** (todo): seat-handle unwraps and the dead `#![allow]` are the
  first grep hits.
- **TECH-09 / BUG-58:** `set_var` at `backend/drm/mod.rs:502` and
  `winit.rs:129` runs after EGL init, while comments at `input.rs:66`,
  `state.rs:281` and `xwayland.rs:137` say mid-session `set_var` is UB. Code
  contradicting its own comments is what an expert remembers; it also blocks
  edition 2024.
- **TECH-07:** the frame composition inside `init_winit`'s closure.
- **TECH-11 / SMELL-F:** QUAL-01.
- **TECH-13:** the verb-name drift in doc comments (QUAL-04) is evidence for
  the registry.

## Questions for the owner

- `main.rs:263` spawns a terminal on every start, not configurable
  (`backend/drm/mod.rs:498-501` calls it a bring-up proof). Still wanted?
  **No: removed (6718c91).**
- `shutdown()` asks every window to close and kills spawned processes in the
  same tick (`state.rs:4218-4231`): an editor launched with `spawn:` loses
  unsaved work on quit. Intentional? **No: `session-quit` now waits up to 5 s
  for the windows, and children get SIGTERM and 1 s before SIGKILL
  (f05258b). If windows are still open after the 5 s, the quit is cancelled
  and a banner names them; quitting again forces it (9e87092).**

## Strengths an expert will credit

- `atlas-layout` has zero dependencies: the no-Wayland boundary is enforced
  by Cargo. Tree types are `pub(crate)`, `Layout`'s fields private,
  `WindowId` a newtype.
- The fuzz harness: xorshift, swarm testing, a greedy shrinker, op lists
  that paste into `replay`, a Drop trail printing the ops on panic, and a
  shell-side "no window lost" model. The invariant checker documents why
  each clause is or isn't checked; 235 layout tests with behaviour names.
- Pure tested decision modules in the shell: `lockack` (16 tests),
  `render_state` (13), `gpu_health` (11), screencopy validation (16), `rules`
  (17), `overlay` (11), `output_target`; `release_gate` generic over a
  `Reached` trait so it can be tested.
- Adversarial boundaries: screencopy `checked_add`/`checked_mul` and
  re-validation; IPC bounded outbox, 64 KiB line cap, `SO_PEERCRED`, EMFILE
  backoff.
- Explicit sync done properly (acquire blocker + release gate).
- Config: strict unknown-key rejection, last-good on error, `--check-config`,
  a drift-guard test against the docs, 110 tests.
- Time-based animations from an absolute `now`; `Viewport` is `Copy`; one
  documented rounding rule. Wire format pinned by exact-string round-trip
  tests.
- Default clippy clean under `-D warnings` inside `nix flake check`; a
  flight recorder with a panic hook and a build-identity line; 7 `unsafe`
  blocks and 12 `#[allow]`s, mostly commented; no TODO/FIXME/HACK; comments
  explain *why*.
