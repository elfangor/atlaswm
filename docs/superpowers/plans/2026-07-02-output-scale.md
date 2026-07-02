# Output Scale (HiDPI) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Support HiDPI monitors via explicit per-output **integer** scale — advertise `wl_output.scale=n`, render clients at physical resolution, and scale compositor-drawn elements + cursor by n.

**Architecture:** Logical-canonical core. Logical is the source of truth (layout, viewport, input — unchanged); physical is derived as `logical × scale` at the render/backend boundary only. `atlas-layout` does not change. Follows the pattern the output-**rotation** feature already established (`output_size()` derives the logical size; `apply_output_config` re-advertises via `change_current_state`).

**Tech Stack:** Rust, Smithay 0.7 (`smithay::output::{Output, Scale}`, `change_current_state`, `Scale::Integer`, `current_scale().integer_scale()`), KDL config. Build/test via `nix develop -c cargo …`.

**Testing note (read first):** Per `CONTRIBUTING.md`, only `atlas-layout` / `atlas-ipc` / config parsing get unit tests (TDD). The shell (render, backend, cursor) is validated by **running** — here, nested (winit) with a **forced** `scale=2` (Task 7). Every shell task in between keeps `scale=1` a **byte-identical no-op**, so its verification is "full suite still green + clippy clean" (no regression), and the feature is *turned on and observed* only in Task 7. This is intentional: partially-wired scale states are visibly broken, so we land the plumbing dark and flip it on once.

**Helper-introduction rule:** each helper (`output_scale`, `logical_to_physical`) is added in the same task that first *uses* it, so no commit carries a `dead_code` warning that would fail the clippy gate.

## File map

| File | Responsibility | Tasks |
|------|----------------|-------|
| `atlaswm/src/config.rs` | `OutputCfg.scale`, parse `scale=`, `configured_output_scale`, DEFAULT_CONFIG doc | 1 |
| `docs/config-reference.md` | mirror the DEFAULT_CONFIG `outputs` comment (drift guard) | 1 |
| `atlaswm/src/state.rs` | `output_scale(idx)`; `output_size()` ÷ scale; `apply_output_config` re-advertises scale | 2, 3 |
| `atlaswm/src/backend/drm/mod.rs` | physical = logical × scale; advertise at creation; render-scale + cursor | 2, 3, 4, 5 |
| `atlaswm/src/winit.rs` | advertise at creation + resize; render-scale arg | 3, 4 |
| `atlaswm/src/render.rs` | `logical_to_physical` helper; `output_elements(..)` gains `scale`; coord + scale threading | 4 |
| `atlaswm/src/cursor.rs` | load sprite at `size × scale`; scaled hotspot | 5 |
| `atlaswm/src/overview.rs`, `atlaswm/src/screencopy.rs` | consistency at scale ≠ 1 | 6 |

**Input is unchanged** (`input.rs`, `state.rs:surface_under`) — it stays logical; that's the whole point of the logical-canonical core. Task 7 validates that clicks still land.

---

### Task 1: Config — per-output `scale` field, parse, validate

**Files:**
- Modify: `atlaswm/src/config.rs` — `OutputCfg` struct (`:393-406`), `outputs` parser loop (`:1153-1219`), add `configured_output_scale`, DEFAULT_CONFIG `outputs` doc.
- Modify: `docs/config-reference.md` — mirror the DEFAULT_CONFIG comment (drift guard `config_reference_doc_matches_default_config`).
- Test: `atlaswm/src/config.rs` `mod tests`.

- [ ] **Step 1: Write the failing tests**

Add to `config.rs` `mod tests`:

```rust
#[test]
fn output_scale_parses_and_defaults_to_one() {
    let c = Config::parse(r##"outputs { "DP-1" x=0 y=0 scale=2 }"##).unwrap();
    let o = c.outputs.iter().find(|o| o.name == "DP-1").unwrap();
    assert_eq!(o.scale, 2);
    let c2 = Config::parse(r##"outputs { "DP-1" x=0 y=0 }"##).unwrap();
    assert_eq!(c2.outputs[0].scale, 1); // default
}

#[test]
fn output_scale_rejects_below_one() {
    assert!(Config::parse(r##"outputs { "DP-1" x=0 y=0 scale=0 }"##).is_err());
    assert!(Config::parse(r##"outputs { "DP-1" x=0 y=0 scale=-1 }"##).is_err());
}
```

- [ ] **Step 2: Run to verify they fail**

Run: `nix develop -c cargo test -p atlaswm output_scale`
Expected: FAIL — `OutputCfg` has no field `scale` (compile error).

- [ ] **Step 3: Add the `scale` field**

In `OutputCfg` (`config.rs:394-405`), after `transform`:

```rust
    /// Integer output scale (HiDPI). 1 = native (default). n means the mode is
    /// n× the logical size; `wl_output.scale = n` is advertised so clients draw
    /// n× buffers. Fractional is out of scope (v1).
    pub scale: i32,
```

- [ ] **Step 4: Parse `scale=` and validate**

Add `let mut scale: i32 = 1;` beside `let mut transform = …;` (`config.rs:1171`). Add a match arm after the `"transform"` arm (`config.rs:1206`):

```rust
                            "scale" => {
                                let v = parse_i32_entry(&format!("output {name} scale"), entry.value())?;
                                if v < 1 {
                                    return Err(format!("output {name:?}: scale must be >= 1, got {v}"));
                                }
                                scale = v;
                            }
```

Update the "expected x=/y=/plane=/transform=" error message (`config.rs:1175`) to include `scale=`, and add `scale` to the `OutputCfg { … }` construction (`config.rs:1212-1217`).

- [ ] **Step 5: Add the accessor**

Next to `configured_output_transform` (search `pub fn configured_output_transform`):

```rust
    /// The configured integer scale for an output by name (1 if unset/unlisted).
    pub fn configured_output_scale(&self, name: &str) -> i32 {
        self.outputs.iter().find(|o| o.name == name).map(|o| o.scale).unwrap_or(1)
    }
```

- [ ] **Step 6: Document `scale=` in DEFAULT_CONFIG + reference**

Locate the `outputs` documentation inside the `DEFAULT_CONFIG` const (it's a commented block; if there is no `outputs` example, add a short commented one). Add a `scale=N` note, e.g.:
`//     output "DP-1" scale=2 x=0 y=0   // HiDPI: mode is 2× the logical size`
Apply the **byte-identical** line(s) to `docs/config-reference.md`'s ```kdl block — the drift-guard test requires the two blocks to match exactly.

- [ ] **Step 7: Run tests**

Run: `nix develop -c cargo test -p atlaswm output_scale && nix develop -c cargo test -p atlaswm config_reference`
Expected: PASS (incl. the drift guard).

- [ ] **Step 8: Commit**

```bash
git add atlaswm/src/config.rs docs/config-reference.md
git commit -m "feat(config): per-output integer scale field (parse + validate)"
```

---

### Task 2: `output_size` returns logical (÷ scale); backend derives physical (× scale)

Introduces `output_scale(idx)` (first used here by the backend). **No-op at scale 1** (÷1, ×1).

**Files:**
- Modify: `atlaswm/src/state.rs:829-844` `output_size`; add `output_scale` after it.
- Modify: `atlaswm/src/backend/drm/mod.rs:1104-1113` (physical size + CAUTION comment).

- [ ] **Step 1: `output_size` divides by scale**

Replace the tail of `output_size` (`state.rs:842-843`):

```rust
        let s = atlas_layout::rotated_output_size(m.size.w, m.size.h, quarter);
        let scale = o.output.current_scale().integer_scale();
        (s.w / scale, s.h / scale).into()
```

Update its doc comment (`state.rs:825-828`) to say "…rotated by the transform **and divided by the output scale**".

- [ ] **Step 2: Add `output_scale` accessor**

Immediately after `output_size` (`state.rs:844`):

```rust
    /// An output's integer scale (1 if none set). Physical size = logical × this.
    pub fn output_scale(&self, idx: usize) -> i32 {
        self.outputs
            .get(idx)
            .map(|o| o.output.current_scale().integer_scale())
            .unwrap_or(1)
    }
```

- [ ] **Step 3: DRM backend multiplies back to physical**

At `drm/mod.rs:1109-1113`:

```rust
    let logical_size = state.output_size(output_idx);
    let scale = state.output_scale(output_idx);
    let size = smithay::utils::Size::<i32, smithay::utils::Physical>::from((
        logical_size.w * scale,
        logical_size.h * scale,
    ));
```

Extend the CAUTION comment (`drm/mod.rs:1104-1108`) to note `physical = logical × scale` alongside the rotation note.

Note: **winit needs no change here** — its render size is the host `window_size()` (already physical); winit's only scale touch is the `output_elements` scale arg in Task 4.

- [ ] **Step 4: Verify no regression (scale 1 = identity)**

Run: `nix develop -c cargo test --workspace && nix develop -c cargo clippy --workspace --all-targets`
Expected: all green, warning-clean (`output_scale` is used by the backend line, so no dead-code warning; every configured scale is still 1, so behaviour is byte-identical).

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/backend/drm/mod.rs
git commit -m "feat(output): output_size returns logical, backend derives physical (no-op at scale 1)"
```

---

### Task 3: Advertise `wl_output.scale` (creation + live reload)

**No-op at scale 1.** smithay derives the reduced xdg-output logical size from the advertised scale automatically.

**Files:**
- Modify: `atlaswm/src/winit.rs:57` (creation) + resize handler `:131-139`.
- Modify: `atlaswm/src/backend/drm/mod.rs:774` (creation; reads `configured_output_scale` like transform at `:766-772`).
- Modify: `atlaswm/src/state.rs:2197-2220` `apply_output_config`.

- [ ] **Step 1: Advertise at creation (both backends)**

Where each backend calls `change_current_state(Some(mode), <transform>, None /*scale*/, <pos>)`, replace the 3rd arg with the configured scale (compute after the Output's `name` is known):

```rust
    let scale = state.config.configured_output_scale(&name);
    output.change_current_state(Some(mode), <existing transform arg>, Some(smithay::output::Scale::Integer(scale)), <existing pos arg>);
```

DRM already reads `configured_output_transform`/`_pos` at creation (`drm/mod.rs:766-772`) — read `configured_output_scale` the same way.

- [ ] **Step 2: Preserve scale on winit resize**

In the winit resize handler (`winit.rs:131-139`), the `change_current_state(Some(Mode{size,..}), None, None, None)` resets scale to `None`. Pass the current scale instead so a host resize doesn't drop it:

```rust
    let scale = data.output_scale(0); // winit has a single output
    output.change_current_state(Some(mode), None, Some(smithay::output::Scale::Integer(scale)), None);
```

(Use the actual output handle/index in scope; winit is single-output.)

- [ ] **Step 3: Re-advertise scale on live config reload**

In `apply_output_config` (`state.rs:2197`), add a block mirroring the transform block (`:2198-2209`), before the `if geometry_changed` recompute:

```rust
            let want_scale = self.configured_output_scale(&name);
            let cur_scale = self.outputs[idx].output.current_scale().integer_scale();
            if want_scale != cur_scale {
                let mode = self.outputs[idx].output.current_mode();
                self.outputs[idx].output.change_current_state(
                    mode,
                    None,
                    Some(smithay::output::Scale::Integer(want_scale)),
                    None,
                );
                geometry_changed = true;
            }
```

The existing `if geometry_changed` loop (`:2221-2230`) re-derives `output_size`/usable/viewport, now picking up the new scale.

- [ ] **Step 4: Verify no regression**

Run: `nix develop -c cargo test --workspace && nix develop -c cargo clippy --workspace --all-targets`
Expected: green (all scales still 1).

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/winit.rs atlaswm/src/backend/drm/mod.rs atlaswm/src/state.rs
git commit -m "feat(output): advertise wl_output.scale at creation and on live reload"
```

---

### Task 4: Thread scale through the render path

Introduces `logical_to_physical` (first used here, with a unit test). **No-op at scale 1** (`× 1`; `Scale::from(1.0)`). Largest task, but a **uniform mechanical** change.

**Files:**
- Modify: `atlaswm/src/render.rs` — add helper + test; signatures; all coord/scale sites.
- Modify: `atlaswm/src/backend/drm/mod.rs:1425,1441` and `atlaswm/src/winit.rs:251` — pass `state.output_scale(idx)`.

- [ ] **Step 1: Write the failing helper test (TDD)**

In `render.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logical_to_physical_multiplies_by_scale() {
        assert_eq!(logical_to_physical((10, 20), 2), (20, 40).into());
        assert_eq!(logical_to_physical((5, 7), 1), (5, 7).into());
    }
}
```

- [ ] **Step 2: Run to verify it fails**

Run: `nix develop -c cargo test -p atlaswm logical_to_physical`
Expected: FAIL — `logical_to_physical` not defined.

- [ ] **Step 3: Implement the helper**

Near the top of `render.rs`:

```rust
/// The single logical→physical conversion for output-scale. Physical = logical
/// × scale (integer). Every render coordinate that used to be built as
/// `Point::<Physical>::from((logical…))` routes through here so no site is
/// missed when scale ≠ 1. At scale 1 this is the identity.
pub(crate) fn logical_to_physical(p: (i32, i32), scale: i32) -> smithay::utils::Point<i32, smithay::utils::Physical> {
    smithay::utils::Point::from((p.0 * scale, p.1 * scale))
}
```

Run `nix develop -c cargo test -p atlaswm logical_to_physical` → PASS.

- [ ] **Step 4: Add `scale` param to the element builders**

Add `scale: i32` to the signatures of `output_elements` (`:177`), `output_elements_for_plane` (`:396`), `fullscreen_elements` (`:573`), `override_redirect_elements` (`:538`), `overview_backdrop` (`:623`), `lock_elements` (`:645`). Callers pass `state.output_scale(output_idx)`: `drm/mod.rs:1425,1441`; `winit.rs:251` (winit single output → `output_scale(0)`).

- [ ] **Step 5: Route coordinates through the helper**

Replace each `Point::<i32, Physical>::from((<logical x>, <logical y>))` and `…to_physical_precise_round(1.0)` with `logical_to_physical((<x>, <y>), scale)`. Example — the per-window path (`render.rs:279-282`):

```rust
    // before:
    let loc = Point::<i32, Physical>::from((loc_logical.x - geo_loc.x - pan.x, loc_logical.y - geo_loc.y - pan.y));
    // after:
    let loc = logical_to_physical((loc_logical.x - geo_loc.x - pan.x, loc_logical.y - geo_loc.y - pan.y), scale);
```

Apply the identical transformation at every coordinate site: `render.rs:191, 196-207, 279-282, 336, 447, 459, 488, 597`. Leave the zoom-expanded extent (`render.rs:243-250`) as-is — it already uses the physical `size` (now logical × scale from the caller); the `/zoom` is correct.

- [ ] **Step 6: Pass the render scale to every render call**

Replace `Scale::from(1.0)` / the literal `1.0` render-scale arg with `Scale::from(scale as f64)` (region/surface-tree calls take a bare `f64` — pass `scale as f64`) at: `render.rs:252, 291, 357, 455, 505, 558, 605, 609, 632, 654`; `winit.rs:484`; `drm/mod.rs:1389, 1508-1514`. (The `to_physical_precise_round` sites were handled as coordinates in Step 5.)

- [ ] **Step 7: Verify no regression**

Run: `nix develop -c cargo test --workspace && nix develop -c cargo clippy --workspace --all-targets`
Expected: green (scale 1 ⇒ ×1 and `Scale::from(1.0)` — byte-identical).

- [ ] **Step 8: Commit**

```bash
git add atlaswm/src/render.rs atlaswm/src/backend/drm/mod.rs atlaswm/src/winit.rs
git commit -m "feat(render): thread output scale through element builders (no-op at scale 1)"
```

---

### Task 5: Scale the DRM cursor

**No-op at scale 1.** winit draws no cursor (host does), so this is DRM-only. Scope v1 to the **active output's** scale; multi-output mixed-scale cursor reload is deferred with DRM hardware validation.

**Files:**
- Modify: `atlaswm/src/cursor.rs` — `load_cursor`/`load_themed`/`fallback` take `scale`.
- Modify: `atlaswm/src/backend/drm/mod.rs` — load/select cursor for the current output's scale; position with buffer-scale (`:1503-1542`).

- [ ] **Step 1: Load the sprite at `size × scale`**

`load_cursor()` → `load_cursor(scale: i32)`; `let size = base_size * scale.max(1) as u32;` (base from `XCURSOR_SIZE`, default 24). `load_themed` already picks the theme frame closest to `size` (`cursor.rs:41-43`) — a 2× request selects a crisp larger frame. Set the `MemoryRenderBuffer` buffer-scale arg (`cursor.rs:48` and `:79`) from `1` to `scale`; scale the fallback square dimensions (`cursor.rs:61`). Hotspot stays in the buffer's native px (buffer-scale maps it to logical).

- [ ] **Step 2: Wire the scale in the DRM cursor path**

At the cursor load site, load for `state.output_scale(active_idx)`; reload when the cursor's output scale differs from the loaded one (track the loaded scale). Position the cursor element (`drm/mod.rs:1503-1542`) using the buffer-scale so the hotspot lands correctly.

- [ ] **Step 3: Verify no regression**

Run: `nix develop -c cargo test --workspace && nix develop -c cargo clippy --workspace --all-targets`
Expected: green.

- [ ] **Step 4: Commit**

```bash
git add atlaswm/src/cursor.rs atlaswm/src/backend/drm/mod.rs
git commit -m "feat(cursor): scale the DRM cursor sprite by output scale (no-op at scale 1)"
```

---

### Task 6: Overview + screencopy consistency at scale ≠ 1

**No-op at scale 1.**

**Files:**
- Verify/comment: `atlaswm/src/overview.rs:49-76`.
- Verify/comment: `atlaswm/src/screencopy.rs:93-98, 186-198`.

- [ ] **Step 1: Overview**

`overview_grid` (`overview.rs:49`) is fed the output size; now that `output_size()` returns logical, it computes the preview grid in logical px and the render path (Task 4) applies the output scale — cells land at the right physical size. Confirm the size passed in is `output_size()` (logical), not a raw mode. No math change expected; add a comment: grid is logical, output scale applied at render.

- [ ] **Step 2: Screencopy**

`capture_size` (`screencopy.rs:93-98`) uses the transformed **mode** size — keep it physical (full-res capture is the wlr-screencopy convention). Verify the region rect translation (`screencopy.rs:186-198`) maps logical/buffer coords to the physical capture buffer consistently. Add a comment: capture is physical (full resolution).

- [ ] **Step 3: Verify no regression**

Run: `nix develop -c cargo test --workspace && nix develop -c cargo clippy --workspace --all-targets`
Expected: green.

- [ ] **Step 4: Commit**

```bash
git add atlaswm/src/overview.rs atlaswm/src/screencopy.rs
git commit -m "feat(output): overview + screencopy consistency at scale != 1 (no-op at scale 1)"
```

---

### Task 7: Turn it on — validate nested at scale 2

The acceptance gate. No source change beyond a test config; **manual validation** per `CONTRIBUTING.md`.

- [ ] **Step 1: Find the winit output name**

Run: `nix develop -c cargo run -p atlaswm`, note the output name in `session.log`/stderr (the `Output::new` name in `winit.rs:47-55`). Close it.

- [ ] **Step 2: Configure a forced scale=2 for the winit output**

In the XDG config (using the real name from Step 1; x/y still required):

```kdl
outputs {
    output "<winit-name>" x=0 y=0 scale=2
}
```

- [ ] **Step 3: Run nested and validate the acceptance checklist**

Run: `nix develop -c cargo run -p atlaswm` (prefix `XKB_DEFAULT_LAYOUT=fr` to match the azerty keyboard). Confirm:
- Scale-aware clients (a terminal, Firefox) render **crisp** at 2× (not blurry, not tiny).
- Window borders, tab strips, jump-to-window labels (`Mod+slash`), and the overview (`Mod+o`) are all sized for 2×.
- Pointer clicks land on the correct target (focus, resize seams, overview cells) — input still logical.
- The logical space halved: a client / `atlasctl` reports the reduced logical size; `width-set:2/3` etc. still tile correctly.
- Cursor is NOT exercised nested (host draws it) — note it's a DRM-hardware item (Task 5).
- Live reload: change `scale=2`↔`scale=1` while running; the output re-advertises without a restart (Task 3).

- [ ] **Step 4: Record status**

On pass: ships as **nested-validated, DRM code-complete, hardware-validation-deferred** (spec §6, `validate-via-daily-use`). Add a one-line `docs/history.md` entry + CLAUDE.md frontier note **only after** the user confirms via daily use (mirror the existing "pending validation" memory pattern — do not claim DRM-validated). No code commit in this task.

---

## Notes for the executor

- **Order matters.** Tasks 1→6 must each leave the tree green with scale=1 a no-op; do not reorder so advertisement (3) or render threading (4) lands without the other — a scale≠1 output between them renders misaligned. Nothing is *configured* at scale≠1 until Task 7.
- **smithay API check.** Confirm `smithay::output::Scale::Integer` and `current_scale().integer_scale()` against the pinned smithay 0.7 before Task 2 (inventory cites `output.rs:323,381`). Adjust the `use` if the path differs.
- **Centralize the multiply.** All render coordinate conversions go through `logical_to_physical` (Task 4). If you find a `Point::<Physical>::from((logical…))` not in the Task 4 list, route it through the helper too and note it.
- **`atlas-layout` must remain untouched.** If a task tempts you to edit it, the boundary is wrong — stop and re-check.
```
