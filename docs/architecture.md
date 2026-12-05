# atlaswm architecture

Developer-facing overview: how the pieces fit, where the choke points are,
and how to add a feature without fighting the codebase. For the user-facing
mental model (planes, viewports, cells) see [`mental-model.md`](mental-model.md).

## The workspace

Four crates, smallest dependency surface first:

| Crate | Role | Wayland deps? |
|---|---|---|
| `atlas-layout` | Pure geometry engine: rows/columns/cells, the container tree (splits/tabs), focus, resize, the viewport (pan/zoom). | **No** — plain Rust, heavily unit-tested. |
| `atlas-ipc` | The IPC wire types (newline-delimited JSON). The single definition of the protocol; round-trip tests double as the format spec. | No (serde only). |
| `atlasctl` | Thin CLI that speaks `atlas-ipc` over the Unix socket (`action` / `query` / `subscribe`). | No. |
| `atlaswm` | The compositor shell: Smithay glue, input, config, rendering, backends, and everything stateful. | Yes (Smithay). |

The hard rule: **`atlas-layout` never learns about Wayland.** It deals in
`WindowId`s and `Rect`s. The shell maps those ids to real Smithay `Window`s.
This is why the layout logic is testable without a compositor — and why most
"layout polish" work is a pure TDD loop in that crate.

## The layout core (`atlas-layout`)

A `Layout` is one plane's content:

- **Rows → Columns → Cells.** A plane is a vertical stack of rows; each row
  is a horizontal strip of columns; each column is a vertical stack of cells.
- **Cells hold a `Node` tree** (`node.rs`): a `Window`, a `Tabs` group, or a
  weighted `Split` (horizontal/vertical) of child nodes. Splits nest
  arbitrarily.
- **Focus** is a single `WindowId`. `focus_dir(dir)` walks the tree first
  (`tree_neighbor`, within a cell) then crosses cell/row boundaries
  geometrically (`entry_leaf_for`).
- **Geometry** is computed on demand: `placements() -> Vec<(WindowId, Rect)>`,
  `rect_of(id)`, `content_bbox()`. Nothing caches pixel positions.
- **The `Viewport`** (`viewport.rs`) is *separate* from `Layout`: it owns
  pan/zoom/fit and the scroll math. A plane has no viewport — the **output**
  does (see below). `Layout` keeps only a `reference_size` (the default
  column-width / row-height reference).

Everything here is `#[cfg(test)]`-friendly: build a `Layout`, call methods,
assert on `placements()`/`focused()`. ~130 tests live in-crate.

## The shell (`atlaswm`)

### State

`AtlasState` (`state.rs`) is the one big struct. The pieces that matter for
orientation:

- `planes: Vec<Plane>` + routing — the pool of planes. Each `Plane` owns a
  `Layout`, a name, and anchors. Window ids are globally unique via disjoint
  per-plane id-bases.
- `outputs: Vec<OutputState>` + `active_output: usize` — one `OutputState`
  per monitor, each holding a Smithay `Output` **and its own `Viewport`**
  (the output owns pan/zoom, not the plane). winit = exactly one output.
- `space: Space<Window>` — Smithay's mapping of the *currently shown* windows
  to screen positions. This is a derived view, rebuilt by `sync_layout`.
- `backend: Option<Backend>` — the `Backend` enum (`backend/mod.rs`),
  `Winit(..)` or `Drm(..)`. Render and input are written against this.
- View overlays: `gather`, `summon`, `overview`, `fullscreen` — transient
  modes that change what `active_layout()` returns.
- Plumbing: `config`, `ipc`, `trace`, `seat`, `cursor_status` + `cursor`.

### `sync_layout` is the single choke point

`AtlasState::sync_layout()` (`state.rs:1043`) is the **only** place that
pushes layout geometry into Smithay's `Space`. It takes the active layout's
`placements()`, maps/unmaps/positions each `Window` in the `Space`, and
remaps the output at the viewport pan. Anything that changes content or
geometry calls `sync_layout` afterwards. If a window is in the wrong place,
the bug is upstream of `sync_layout` (the layout) or in `sync_layout` itself —
not scattered across the codebase.

`active_layout()` / `active_layout_mut()` return the layout that input and
render should act on — the gather/summon borrow when one is active, otherwise
the active plane. `active_plane_layout()` always returns the real plane (so
*spawns* land on the plane even while gathered).

### The Action flow (a keypress to a pixel)

```
libinput / winit event
  └─ AtlasState::process_input_event<I: InputBackend>   (input.rs)
       ├─ keyboard: xkb → config lookup (bind or active submap)
       │     → KeyAction  → handle_action(action, ActionSource::Key)
       └─ pointer/button: grabs, click-to-focus, overview hit-test

handle_action(KeyAction, source)   (input.rs:595)
  ├─ mutate the active layout / viewport / plane pool
  ├─ trace.log(...)            (the action trace, if debug.trace)
  ├─ ipc.emit(Event::...)      (so subscribers/bars stay live)
  ├─ scroll_to_focus()         (explicit, after focus/geometry changes)
  └─ sync_layout()             (push to the Space)

render (winit Redraw / DRM vblank)
  └─ output_elements(renderer, space, …, pan, zoom, size)   (winit.rs)
        → Vec<ZoomedElement>  → backend presents
```

`process_input_event` is generic over `InputBackend`, so the *same* code
serves winit (nested) and libinput (DRM). `KeyAction` is the verb set;
`parse_action` (`config.rs`) is the string→`KeyAction` parser shared by key
binds and `atlasctl action`.

### Backends

The `Backend` enum lets winit and DRM coexist. The renderer (`GlesRenderer`)
and render-element types are **identical** between them, so `output_elements`
is shared verbatim:

- **winit** (`winit.rs`) — nested under a host compositor; the dev path. One
  output, host draws the cursor.
- **DRM/udev** (`backend/drm/mod.rs`) — standalone session on the GPU:
  LibSeatSession + udev + libinput + GBM/EGL/`GlesRenderer` + a per-crtc
  `DrmCompositor`, vblank-driven. Single-GPU (no `GpuManager`). Draws its own
  cursor (`cursor.rs`) and handles VT switch (session pause/resume). Launched
  with `--session`.

`main.rs` picks the backend: `--session` (or no host Wayland display) → DRM,
else winit.

## How to add a verb (worked example)

Say you want a `recenter` action. The path touches four files, in order:

1. **`atlas-layout`** — if it needs new geometry, add a pure method on
   `Layout`/`Viewport` and TDD it in-crate. (Skip if it only reuses existing
   ops.)
2. **`input.rs`** — add a `KeyAction::Recenter` variant.
3. **`config.rs`** — handle `"recenter"` in `parse_action` (use `verb_arg`
   if it takes an argument like `window-tag-add:work`). Add it to the commented
   `DEFAULT_CONFIG` example if it deserves a default bind.
4. **`input.rs` `handle_action`** — add the arm: mutate state, then the
   standard tail — `trace.log`, `ipc.emit` if it changes observable state,
   `scroll_to_focus()` if focus/geometry moved, `sync_layout()`.

If it should be queryable/streamable, add the field/event to `atlas-ipc` and
emit it. No new IPC is needed when an existing `query`/event already surfaces
the changed state.

## Testing strategy

- **Layout/IPC/config logic → unit tests**, TDD, in the owning crate. This is
  where correctness is *proven*; aim to land behavior here.
- **The shell → manual acceptance.** Rendering, real clients, input feel, and
  the DRM backend can't be unit-tested; they're validated by running (nested
  under another compositor, or `--session` at a TTY). See
  [`../CONTRIBUTING.md`](../CONTRIBUTING.md) for the gate and workflow.

The gate before any commit:

```sh
nix develop -c cargo test --workspace
nix develop -c cargo clippy --workspace --all-targets   # warning-clean
```

## Security model

### The IPC socket is a full-trust control surface

The `atlasctl` Unix socket (`atlas-ipc`) can drive **every** action verb and
query — spawn, close, quit, lock, tag, move, etc. There is no per-client
capability scoping: a connection that can talk to the socket can do anything a
keybind can.

The trust boundary is therefore **"same user," enforced two ways**:

- The socket lives in the per-user `XDG_RUNTIME_DIR` (mode `0700`, owned by the
  user), so other users can't reach it.
- The accept path additionally checks the peer's uid (`peer_uid_ok` in
  `ipc.rs`, defence in depth) and **fails closed** on any mismatch.

**Consequence / caveat:** any process running as the same uid can drive the
compositor, *including a sandboxed app* (flatpak/snap) that can reach the
runtime dir. Flatpak doesn't expose `$XDG_RUNTIME_DIR/atlaswm` to apps unless
one is given `--filesystem=xdg-run/atlaswm`. The IPC socket has no notion of a
security context.

**Sandboxed Wayland clients.** atlaswm offers `wp_security_context_v1`
(`handlers/security_context.rs`). Flatpak uses it to give each app its own
listening socket, and atlaswm tags every client that connects there (SEC-11).
Tagged clients don't see screencopy, wlr-data-control, layer-shell,
ext-session-lock or the security-context manager, and their keyboard-shortcut
inhibitors are refused. They still see ext-idle-notify: smithay's global takes
no filter.

### Environment exports to children

Children (terminals → scripts → `atlasctl`) find the session through inherited
env, set two different ways depending on *when* the value is known:

- `ATLASWM_SOCKET` and `WAYLAND_DISPLAY` are exported **once at startup, before
  any backend/EGL thread exists** (`ipc.rs` / backend init), so a plain
  `std::env::set_var` is sound there — the process is still single-threaded.
- `DISPLAY` becomes known only when XWayland reports `Ready`, **mid-session**,
  when driver threads are already running. `set_var` would be UB then, so it is
  recorded on `AtlasState.xdisplay` and handed to each child via
  `Command::env` instead (see `handlers/xwayland.rs`, `input.rs`).

The startup `set_var`s rely on the main-init ordering staying single-threaded;
that's a discipline to preserve, not a guarantee the type system enforces.
