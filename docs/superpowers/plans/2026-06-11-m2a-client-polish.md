# M2a — Client Polish Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Three field-tested quality items from M1: server-side decorations (no more kitty title bars), dmabuf support (hardware-accelerated clients — kitty/Firefox stop software-rendering), and clean shutdown (no orphaned clients spamming broken-pipe errors).

**Architecture:** All compositor-side (`atlaswm` crate); `atlas-layout` is untouched. Decoration and dmabuf are Smithay protocol globals + handler impls, following the patterns in smithay 0.7.0's module docs and the anvil example. The winit graphics backend moves from the event-closure into `AtlasState` so the dmabuf import handler can reach the renderer (anvil does the same). Shutdown tracks spawned terminal `Child` handles and reaps them on quit.

**Tech Stack:** Rust 2021, Smithay 0.7.0 (existing features suffice: `backend_winit` brings EGL, `wayland_frontend` brings the dmabuf/decoration protocols).

---

## Context for the engineer

- **Every cargo command goes through nix:** `nix develop -c cargo <…>`.
- **Reference:** dmabuf pattern from anvil v0.7.0 `winit.rs` (https://github.com/Smithay/smithay/blob/v0.7.0/anvil/src/winit.rs lines ~147-185); decoration pattern from smithay's `src/wayland/shell/xdg/decoration.rs` module docs. All needed code is inlined below.
- **Testing reality:** these are protocol-glue tasks; there is no compositor input/protocol test harness. Each task is verified by `cargo check --workspace` + `cargo clippy --workspace` (both must stay at zero warnings) and a scripted smoke run; the user does final visual acceptance. `atlas-layout`'s 21 unit tests must keep passing (run them each task — they prove no accidental coupling).
- **Smoke run command** (a graphical session is available; the window appears briefly and dies at the timeout):
  `timeout 8 env RUST_LOG=warn nix develop -c cargo run -p atlaswm 2>&1 | grep -iE "panic|MESA-LOADER" ; echo done`
- **Existing conventions:** configures must go through `AtlasState::configure_if_mapped` (never bare `send_pending_configure()` — it must not fire before a surface's first commit). Commit messages: imperative subject + `Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>` trailer. No `#[allow]` attributes.

## File structure

```
atlaswm/src/state.rs              + xdg_decoration_state, backend, dmabuf_state,
                                    children fields; adopt_child + shutdown methods
atlaswm/src/handlers/xdg_shell.rs + XdgDecorationHandler impl + delegate
atlaswm/src/handlers/dmabuf.rs    NEW: DmabufHandler impl + delegate
atlaswm/src/handlers/mod.rs       + mod dmabuf;
atlaswm/src/winit.rs              backend moves into state; dmabuf global setup
atlaswm/src/input.rs              spawn_terminal returns Child; Quit → shutdown()
atlaswm/src/main.rs               adopt the startup terminal's Child
```

---

### Task 1: Server-side decorations (xdg-decoration)

Clients like kitty draw their own title bar unless told the compositor decorates. We always answer `ServerSide` — tiled windows are bare rectangles (actual border drawing is a later milestone; "server side" with no decoration drawn is exactly what tiling WMs do).

**Files:**
- Modify: `atlaswm/src/state.rs`
- Modify: `atlaswm/src/handlers/xdg_shell.rs`

- [ ] **Step 1: Add the decoration state** — in `state.rs`, extend the xdg import:

```rust
        shell::xdg::{decoration::XdgDecorationState, ToplevelSurface, XdgShellState},
```

Add to the `AtlasState` struct, right after `pub xdg_shell_state: XdgShellState,`:

```rust
    pub xdg_decoration_state: XdgDecorationState,
```

In `AtlasState::new`, right after `let xdg_shell_state = XdgShellState::new::<Self>(&dh);`:

```rust
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&dh);
```

and add `xdg_decoration_state,` to the struct literal right after `xdg_shell_state,`.

- [ ] **Step 2: Implement the handler** — append to `atlaswm/src/handlers/xdg_shell.rs`:

```rust
//
// Xdg Decoration
//

use smithay::delegate_xdg_decoration;
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode;
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;

/// Tiled windows are bare rectangles: the compositor owns decoration
/// (border styling comes with M2 appearance work). We never grant
/// client-side decorations.
impl XdgDecorationHandler for AtlasState {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        AtlasState::configure_if_mapped(&toplevel);
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, _mode: DecorationMode) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        AtlasState::configure_if_mapped(&toplevel);
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        AtlasState::configure_if_mapped(&toplevel);
    }
}

delegate_xdg_decoration!(AtlasState);
```

Note: `configure_if_mapped` is `pub(crate)` on `AtlasState` in state.rs and intentionally replaces the `toplevel.send_configure()` from smithay's doc example — for brand-new toplevels the mode rides along on the initial configure that `handle_commit` sends.

- [ ] **Step 3: Verify**

Run: `nix develop -c cargo check --workspace && nix develop -c cargo clippy --workspace 2>&1 | tail -3 && nix develop -c cargo test -p atlas-layout 2>&1 | grep "test result" | head -1`
Expected: clean check, zero clippy warnings, `21 passed`.

- [ ] **Step 4: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: server-side decorations via xdg-decoration

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 2: Move the winit backend into AtlasState

Pure refactor enabling Task 3: `DmabufHandler::dmabuf_imported(&mut AtlasState, …)` must reach the renderer, so the backend can't stay captured in the winit event closure. Anvil keeps it in state for the same reason. Behavior must be identical after this task.

**Files:**
- Modify: `atlaswm/src/state.rs`
- Modify: `atlaswm/src/winit.rs`

- [ ] **Step 1: Add the field** — in `state.rs`, add imports:

```rust
use smithay::backend::{renderer::gles::GlesRenderer, winit::WinitGraphicsBackend};
```

Add to `AtlasState` (in the `// Layout` block, after `pub output: Option<Output>,`):

```rust
    pub backend: Option<WinitGraphicsBackend<GlesRenderer>>,
```

Initialize with `backend: None,` in the struct literal (after `output: None,`).

- [ ] **Step 2: Rewrite `winit.rs` to store and use the state-owned backend.** After the existing line `state.layout.set_viewport_size(...)` block in `init_winit` (i.e., once `mode`, `output`, and the initial viewport size are set up — all of which read `backend.window_size()` BEFORE the move), add:

```rust
    state.backend = Some(backend);
```

and delete `mut` from the original `let (mut backend, winit) = winit::init()?;` ONLY if the compiler asks (it will still be moved, not borrowed). Then replace the entire `WinitEvent::Redraw` arm of the event closure with:

```rust
            WinitEvent::Redraw => {
                let backend = state.backend.as_mut().unwrap();
                let size = backend.window_size();
                let damage = Rectangle::from_size(size);

                {
                    let (renderer, mut framebuffer) = backend.bind().unwrap();
                    smithay::desktop::space::render_output::<
                        _,
                        WaylandSurfaceRenderElement<GlesRenderer>,
                        _,
                        _,
                    >(
                        &output,
                        renderer,
                        &mut framebuffer,
                        1.0,
                        0,
                        [&state.space],
                        &[],
                        &mut damage_tracker,
                        [0.1, 0.1, 0.1, 1.0],
                    )
                    .unwrap();
                }
                backend.submit(Some(&[damage])).unwrap();

                state.space.elements().for_each(|window| {
                    window.send_frame(
                        &output,
                        state.start_time.elapsed(),
                        Some(Duration::ZERO),
                        |_, _| Some(output.clone()),
                    )
                });

                state.space.refresh();
                state.popups.cleanup();
                let _ = display.flush_clients();

                // Ask for redraw to schedule new frame.
                state
                    .backend
                    .as_mut()
                    .unwrap()
                    .window()
                    .request_redraw();
            }
```

Borrow notes (why this compiles): `state.backend.as_mut()` borrows only the `backend` field, so the simultaneous `&state.space` in `render_output` is a disjoint field borrow — allowed. The first `backend` borrow ends after `submit`, so the later `state.space` method calls and the final re-borrow for `request_redraw` are sequential.

- [ ] **Step 3: Verify identical behavior**

Run: `nix develop -c cargo check --workspace && nix develop -c cargo clippy --workspace 2>&1 | tail -3`
Expected: clean, zero warnings.
Run the smoke test: `timeout 8 env RUST_LOG=warn ATLASWM_TERM=true nix develop -c cargo run -p atlaswm 2>&1 | grep -ci panic ; echo done`
Expected: `0`.

- [ ] **Step 4: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: move winit backend into AtlasState

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 3: dmabuf support

GL clients currently fall back to CPU rendering (MESA-LOADER warning bursts) because we offer no GPU buffer path. Create the `linux-dmabuf` global — v4 with default feedback built from the renderer's DRM render node (anvil pattern), falling back to v3 if the node can't be queried (note from anvil: Mesa needs v4-with-feedback or wl_drm; if v3 turns out to be the path taken on the user's NVIDIA box and clients still software-render, that's expected and gets revisited — report it, don't improvise).

**Files:**
- Create: `atlaswm/src/handlers/dmabuf.rs`
- Modify: `atlaswm/src/handlers/mod.rs`
- Modify: `atlaswm/src/state.rs`
- Modify: `atlaswm/src/winit.rs`

- [ ] **Step 1: State field** — in `state.rs` add the import:

```rust
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufState};
```

Add to `AtlasState` (after the `pub backend: …` field from Task 2):

```rust
    pub dmabuf_state: Option<(DmabufState, DmabufGlobal)>,
```

Initialize with `dmabuf_state: None,` in the struct literal.

- [ ] **Step 2: Create `atlaswm/src/handlers/dmabuf.rs`:**

```rust
use smithay::{
    backend::{allocator::dmabuf::Dmabuf, renderer::ImportDma},
    delegate_dmabuf,
    wayland::dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
};

use crate::AtlasState;

impl DmabufHandler for AtlasState {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self
            .dmabuf_state
            .as_mut()
            .expect("dmabuf global exists before any client binds it")
            .0
    }

    fn dmabuf_imported(&mut self, _global: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        let Some(backend) = self.backend.as_mut() else {
            notifier.failed();
            return;
        };
        if backend.renderer().import_dmabuf(&dmabuf, None).is_ok() {
            let _ = notifier.successful::<AtlasState>();
        } else {
            notifier.failed();
        }
    }
}

delegate_dmabuf!(AtlasState);
```

And in `atlaswm/src/handlers/mod.rs`, after `mod compositor;`:

```rust
mod dmabuf;
```

- [ ] **Step 3: Create the global** — in `winit.rs`, add imports:

```rust
use smithay::backend::egl::EGLDevice;
use smithay::backend::renderer::ImportDma;
use smithay::wayland::dmabuf::{DmabufFeedbackBuilder, DmabufState};
```

In `init_winit`, immediately BEFORE the `state.backend = Some(backend);` line from Task 2, insert:

```rust
    // dmabuf global: v4 with default feedback when we can identify the
    // render node (required for Mesa clients to go hardware-accelerated),
    // v3 otherwise.
    let render_node = EGLDevice::device_for_display(backend.renderer().egl_context().display())
        .and_then(|device| device.try_get_render_node());
    let mut dmabuf_state = DmabufState::new();
    let dmabuf_global = match render_node {
        Ok(Some(node)) => {
            let formats = backend.renderer().dmabuf_formats();
            let feedback = DmabufFeedbackBuilder::new(node.dev_id(), formats)
                .build()
                .unwrap();
            dmabuf_state.create_global_with_default_feedback::<AtlasState>(display_handle, &feedback)
        }
        other => {
            tracing::warn!(?other, "no render node; creating dmabuf v3 global without feedback");
            dmabuf_state.create_global::<AtlasState>(display_handle, backend.renderer().dmabuf_formats())
        }
    };
    state.dmabuf_state = Some((dmabuf_state, dmabuf_global));
```

Note: `display_handle` is the `&mut data.display_handle` binding already in scope at the top of `init_winit`; `create_global*` takes `&DisplayHandle`, so passing the `&mut` reborrows fine. If the compiler complains about the `other` match arm type, write the two failure arms (`Ok(None)` and `Err(_)`) explicitly with the same body.

- [ ] **Step 4: Verify**

Run: `nix develop -c cargo check --workspace && nix develop -c cargo clippy --workspace 2>&1 | tail -3`
Expected: clean, zero warnings.
Smoke + the actual point of this task — MESA warnings must be GONE with a real GL client:
Run: `timeout 10 env RUST_LOG=warn nix develop -c cargo run -p atlaswm 2>&1 | grep -ciE "MESA-LOADER|failed to get driver name" ; echo done`
Expected: `0` (it was ~12 per client before). Also grep for `panic` → 0.

- [ ] **Step 5: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: linux-dmabuf global with render-node feedback

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 4: Clean shutdown

Quitting currently orphans spawned terminals (GLFW broken-pipe spam). Track our spawned children, and on quit: politely `send_close` every toplevel, flush, kill+reap our children, stop the loop. Also reap already-exited children opportunistically on each spawn so they don't sit as zombies.

**Files:**
- Modify: `atlaswm/src/input.rs`
- Modify: `atlaswm/src/state.rs`
- Modify: `atlaswm/src/main.rs`
- Modify: `atlaswm/src/winit.rs`

- [ ] **Step 1: `spawn_terminal` returns the child** — replace the function in `input.rs`:

```rust
/// Spawn the user's terminal: $ATLASWM_TERM if set, else the first of a
/// fallback list found on PATH. Children inherit WAYLAND_DISPLAY (set to
/// our socket in winit.rs) and so connect to atlaswm. Returns the child
/// process handle so the compositor can reap it on shutdown.
pub fn spawn_terminal() -> Option<std::process::Child> {
    if let Ok(term) = std::env::var("ATLASWM_TERM") {
        match std::process::Command::new(&term).spawn() {
            Ok(child) => return Some(child),
            Err(_) => tracing::warn!(term, "ATLASWM_TERM failed to spawn, trying fallbacks"),
        }
    }
    for term in ["foot", "alacritty", "kitty", "weston-terminal"] {
        if let Ok(child) = std::process::Command::new(term).spawn() {
            return Some(child);
        }
    }
    tracing::warn!("no terminal emulator found (set $ATLASWM_TERM)");
    None
}
```

- [ ] **Step 2: Track and reap in state** — in `state.rs`, add to `AtlasState` (after `pub next_insert: InsertMode,`):

```rust
    pub children: Vec<std::process::Child>,
```

Initialize with `children: Vec::new(),`. Then append two methods to `impl AtlasState`:

```rust
    /// Remember a spawned child and reap any that already exited
    /// (non-blocking), so closed terminals don't linger as zombies.
    pub fn adopt_child(&mut self, child: Option<std::process::Child>) {
        self.children
            .retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        self.children.extend(child);
    }

    /// Politely ask every client to close, then kill and reap the
    /// processes we spawned, and stop the event loop. Without this,
    /// spawned terminals outlive the compositor and spam connection
    /// errors against the dead socket.
    pub fn shutdown(&mut self) {
        for (_, window) in &self.windows {
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_close();
            }
        }
        let _ = self.display_handle.flush_clients();
        for mut child in self.children.drain(..) {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.loop_signal.stop();
    }
```

- [ ] **Step 3: Route the three call sites:**

In `input.rs` `handle_action`, the Spawn arm becomes:

```rust
            KeyAction::Spawn { below } => {
                self.next_insert = if below {
                    crate::state::InsertMode::Below
                } else {
                    crate::state::InsertMode::Column
                };
                let child = spawn_terminal();
                self.adopt_child(child);
            }
```

and the Quit arm becomes:

```rust
            KeyAction::Quit => {
                self.shutdown();
            }
```

In `main.rs`, replace `input::spawn_terminal();` with:

```rust
    let child = input::spawn_terminal();
    data.state.adopt_child(child);
```

In `winit.rs`, the `WinitEvent::CloseRequested` arm becomes:

```rust
            WinitEvent::CloseRequested => {
                state.shutdown();
            }
```

- [ ] **Step 4: Verify**

Run: `nix develop -c cargo check --workspace && nix develop -c cargo clippy --workspace 2>&1 | tail -3 && nix develop -c cargo test -p atlas-layout 2>&1 | grep "test result" | head -1`
Expected: clean, zero warnings, 21 passed.
Smoke: `timeout 8 env RUST_LOG=warn nix develop -c cargo run -p atlaswm 2>&1 | grep -ci panic ; echo done` → `0`. (Timeout kills the compositor before a polite shutdown — the orphan-fix is verified manually in Task 5 by quitting with Alt+Shift+e.)

- [ ] **Step 5: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: clean shutdown - close clients, reap spawned children

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 5: End-to-end verification

**Files:**
- Modify: `CLAUDE.md` (current-state section)

- [ ] **Step 1: Full suite + lint**

Run: `nix develop -c cargo test --workspace 2>&1 | grep "test result" | head -1 && nix develop -c cargo clippy --workspace 2>&1 | tail -1`
Expected: 21 passed; clippy `Finished` with zero warnings.

- [ ] **Step 2: Scripted smoke with a real GL client**

Run: `timeout 10 env RUST_LOG=warn nix develop -c cargo run -p atlaswm 2>&1 | grep -icE "MESA-LOADER|failed to get driver|panic" ; echo done`
Expected: `0`.

- [ ] **Step 3: USER acceptance checklist** (controller hands this to the user; do not attempt it as an agent):

1. `nix develop -c cargo run -p atlaswm` — kitty opens **without its title bar** (server-side decoration accepted)
2. No MESA-LOADER warning bursts in the log as terminals/Firefox open
3. Firefox (`mkdir -p /tmp/atlas-ff; firefox --no-remote --profile /tmp/atlas-ff`) scrolls noticeably smoother (GPU-rendered)
4. `Alt+Shift+e` — compositor exits AND the spawned kitty windows close with it; no GLFW broken-pipe spam in the terminal you launched from
5. Regression sweep: spawn/focus/stack/pan/close/click-focus all behave as in M1

- [ ] **Step 4: Update CLAUDE.md** — in the "Items queued for M2 from M1 field testing" list, delete the three bullets for dmabuf, xdg-decoration, and clean shutdown (now shipped) and add to the current-state paragraph:

```markdown
M2a (client polish) shipped: server-side decorations, linux-dmabuf v4 with
render-node feedback (hardware-accelerated clients), clean shutdown that
reaps spawned terminals.
```

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "Complete M2a: decorations, dmabuf, clean shutdown

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

## Out of scope (do not implement, even if tempting)

- Drawing actual borders/decorations (M2 appearance work)
- wl_drm / `bind_wl_display` legacy EGL path (only if v4 feedback proves insufficient on NVIDIA — report first)
- Per-surface dmabuf feedback / scanout tranches (DRM backend, M5)
- Rows, containers, tabs, floating, fullscreen (M2b/M2c plans)
