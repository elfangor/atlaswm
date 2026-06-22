# Output Rotation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let a per-output `transform="90"/"180"/"270"` (config, DRM backend) display a physically-rotated/portrait monitor correctly — rendering AND mouse input — so a dual-monitor mixed-orientation setup works.

**Architecture:** Use Smithay's native `Output` transform (`smithay::utils::Transform`). `DrmCompositor` (built with `&output`) already rotates the composited image at scan-out, so the bulk of the work is threading the *transformed logical size* (`Output::current_transform().transform_size(mode)`) through atlaswm's per-output geometry (`output_size` → combined-screen layout, usable area, viewport/reference size) and through the few hand-rolled DRM paths that read the raw mode (the cursor hit-test, the screencopy offscreen buffer). The compiled-in safety property: a `Normal`/absent transform is byte-identical to today.

**Tech Stack:** Rust, Smithay 0.7 (DRM backend), KDL config

---

## File Structure

| File | Responsibility / change |
| --- | --- |
| `atlaswm/src/config.rs` | Add `OutputCfg.transform: smithay::utils::Transform`; parse `transform="90"` in the `outputs{}` block (restructure the per-entry loop to match the key before parsing, since `transform` is a STRING not an i32); `transform_from_str` helper; thread the field unchanged through `ScalarOverrides` merge/resolve (it lives inside `OutputCfg`, so no new `ScalarOverrides` field). Update `DEFAULT_CONFIG` comment + the drift-guarded doc. New + extended unit tests. |
| `atlaswm/src/state.rs` | New `configured_output_transform(name) -> Transform` accessor; make `output_size(idx)` return the *transformed* logical size (`current_transform().transform_size(mode)`) — the single chokepoint for `output_global_rect`/`global_bounds`/`output_at_global`/`next_global_x`; size the per-output `viewport` + `reference_size` from the transformed size at output creation. New `apply_output_config()` re-applies pos/transform on live-reload, called from `apply_config`. |
| `atlaswm/src/backend/drm/mod.rs` | Pass `Some(transform)` to `change_current_state` at connector bring-up (line 700); read the config transform; use the transformed logical size for the cursor on-output hit-test (`mode_size` at lines 908-915 / 1105-1108). |
| `atlaswm/src/screencopy.rs` | Advertise + allocate + validate the capture buffer at the *transformed* logical size (`begin_screencopy` line 158; `copy_one_shm` `full_size` line 406), so a rotated-monitor screen-share is the right dimensions. |
| `docs/config-reference.md` | The `outputs{}` example comment, kept byte-identical to `DEFAULT_CONFIG` (drift test). |
| `docs/superpowers/specs/2026-06-17-output-rotation-design.md` | (source spec — read-only) |

**Unit-testable tasks:** 1 (config parse), 3 (rotated logical geometry, the extracted pure helper + accessor behaviour).
**Build/clippy-gated (behaviour additive, Normal = byte-identical):** 2 (apply at setup + reload), 4 (render-path threading), 5 (pointer — mostly verification).
**Hardware-gated (TTY, human runs `scripts/test-drm.sh`):** 6 (the final acceptance gate). Tasks 2/4/5 also have a hardware aspect that only the Task 6 gate confirms; they are committed on green build/clippy/test and the rotated *display* is asserted only in Task 6.

---

## Task 1 — Config: `OutputCfg.transform` (UNIT-TESTABLE)

Add a `transform` field to `OutputCfg`, parse `transform="90"` in the `outputs{}` block, and document it. The current parse loop (`config.rs:1128-1152`) calls `parse_i32_entry` for *every* entry; `transform` is a string, so the loop must match the key first and dispatch i32 vs string parsing.

**Files:**
- Modify `atlaswm/src/config.rs`
  - `OutputCfg` struct (lines 372-380)
  - new `transform_from_str` helper (add near `parse_i32_entry`, ~line 557)
  - `outputs` parse block (lines 1110-1162)
  - `DEFAULT_CONFIG` outputs comment (lines 282-291)
  - tests: `outputs_section_parses_positions` (line 1977) extend + a new `outputs_transform_*` test
- Modify `docs/config-reference.md` (lines 263-265, drift mirror of `DEFAULT_CONFIG`)

### Steps

- [ ] **Write a failing parse test.** In `atlaswm/src/config.rs`, add after `outputs_section_parses_positions` (after line 2006):

```rust
    #[test]
    fn outputs_transform_parses() {
        use smithay::utils::Transform;
        let c = Config::parse(
            "outputs {\n  \"DP-1\" x=0 y=0\n  \"DP-2\" x=1920 y=0 transform=\"90\"\n}",
        )
        .unwrap();
        assert_eq!(c.outputs[0].transform, Transform::Normal);
        assert_eq!(c.outputs[1].transform, Transform::_90);
        // all four accepted spellings
        for (s, want) in [
            ("normal", Transform::Normal),
            ("90", Transform::_90),
            ("180", Transform::_180),
            ("270", Transform::_270),
        ] {
            let cfg =
                Config::parse(&format!("outputs {{ \"X\" x=0 y=0 transform=\"{s}\" }}")).unwrap();
            assert_eq!(cfg.outputs[0].transform, want, "spelling {s:?}");
        }
        // absent → Normal
        let d = Config::parse("outputs { \"X\" x=0 y=0 }").unwrap();
        assert_eq!(d.outputs[0].transform, Transform::Normal);
        // invalid value is a config error (last-good kept upstream)
        assert!(Config::parse("outputs { \"X\" x=0 y=0 transform=\"45\" }").is_err());
        assert!(Config::parse("outputs { \"X\" x=0 y=0 transform=\"flipped\" }").is_err());
        // a non-string transform value is an error (transform=90 bare integer)
        assert!(Config::parse("outputs { \"X\" x=0 y=0 transform=90 }").is_err());
    }
```

- [ ] **Run it — expect a compile error** (field `transform` doesn't exist yet):

```
nix develop -c cargo test --workspace outputs_transform_parses 2>&1 | tail -20
```
Expected: `error[E0560]: struct ... has no field named transform` (or `no field transform on type OutputCfg`).

- [ ] **Add the field.** In `OutputCfg` (lines 372-380), after `plane`:

```rust
/// Per-output configuration (`outputs { "<name>" x=.. y=.. plane=N transform="90" }`).
#[derive(Debug, Clone, PartialEq)]
pub struct OutputCfg {
    pub name: String,
    pub pos: atlas_layout::Point,
    /// Startup plane for this output, 1-based like `plane-switch:N` (Phase
    /// 3d). `None` = the default (plane 1 / the active plane).
    pub plane: Option<usize>,
    /// Display rotation for this output (DRM backend). `Normal` (default) /
    /// `_90` / `_180` / `_270`, from `transform="90"` etc. Flipped variants
    /// are out of scope (v1). A 90/270 transform makes the output's *logical*
    /// size H×W.
    pub transform: smithay::utils::Transform,
}
```

- [ ] **Add the string→Transform helper.** After `parse_i32_entry` (after line 557):

```rust
/// Parse an `outputs { … transform="90" }` value into a Smithay `Transform`.
/// Accepts `normal`/`90`/`180`/`270` (Flipped variants are out of scope v1).
fn transform_from_str(name: &str, s: &str) -> Result<smithay::utils::Transform, String> {
    use smithay::utils::Transform;
    match s {
        "normal" => Ok(Transform::Normal),
        "90" => Ok(Transform::_90),
        "180" => Ok(Transform::_180),
        "270" => Ok(Transform::_270),
        other => Err(format!(
            "output {name:?}: unknown transform {other:?} (expected normal/90/180/270)"
        )),
    }
}
```

- [ ] **Restructure the entry loop to match key first.** Replace the body of the `for entry in out_node.entries()` loop (lines 1128-1152) — currently every entry is run through `parse_i32_entry` — with key-first dispatch:

```rust
                    let mut x: Option<i32> = None;
                    let mut y: Option<i32> = None;
                    let mut plane: Option<usize> = None;
                    let mut transform = smithay::utils::Transform::Normal;
                    for entry in out_node.entries() {
                        let Some(key) = entry.name() else {
                            return Err(format!(
                                "output {name:?}: expected x=/y=/plane=/transform= properties, not a bare argument"
                            ));
                        };
                        match key.value() {
                            "x" => {
                                x = Some(parse_i32_entry(&format!("output {name} x"), entry.value())?)
                            }
                            "y" => {
                                y = Some(parse_i32_entry(&format!("output {name} y"), entry.value())?)
                            }
                            "plane" => {
                                let v = parse_i32_entry(
                                    &format!("output {name} plane"),
                                    entry.value(),
                                )?;
                                if v < 1 || v as usize > crate::state::MAX_PLANES {
                                    return Err(format!(
                                        "output {name:?}: plane must be 1..={}, got {v}",
                                        crate::state::MAX_PLANES
                                    ));
                                }
                                plane = Some(v as usize);
                            }
                            "transform" => {
                                let s = entry.value().as_string().ok_or_else(|| {
                                    format!(
                                        "output {name:?}: transform must be a quoted string \
                                         (normal/90/180/270)"
                                    )
                                })?;
                                transform = transform_from_str(&name, s)?;
                            }
                            other => return Err(format!("output {name:?}: unknown key {other:?}")),
                        }
                    }
                    let x = x.ok_or_else(|| format!("output {name:?}: missing x"))?;
                    let y = y.ok_or_else(|| format!("output {name:?}: missing y"))?;
                    out.push(OutputCfg {
                        name,
                        pos: atlas_layout::Point { x, y },
                        plane,
                        transform,
                    });
```

- [ ] **Fix the existing `outputs_section_parses_positions` test** (lines 1986-1995) — its two `OutputCfg` literals now need the new field:

```rust
                OutputCfg {
                    name: "DP-1".to_string(),
                    pos: atlas_layout::Point { x: 0, y: 0 },
                    plane: None,
                    transform: smithay::utils::Transform::Normal,
                },
                OutputCfg {
                    name: "HDMI-A-1".to_string(),
                    pos: atlas_layout::Point { x: 1920, y: 0 },
                    plane: Some(2),
                    transform: smithay::utils::Transform::Normal,
                },
```

- [ ] **Update `DEFAULT_CONFIG` comment** (lines 282-291) so the example mentions transform. Replace those lines with:

```rust
// Multi-output layout: place monitors in the combined screen space by name
// (x grows right). An unlisted output is appended left-to-right. Use this to
// set which monitor is left/right. Names match your connectors (DP-1, …).
// Optional plane=N (1-based) sets the plane that monitor starts on (Phase
// 3d: each monitor can show its own plane; omit = the shared active plane).
// Optional transform="90"/"180"/"270" rotates that monitor (portrait); a
// 90/270 monitor's logical size becomes H×W. (DRM session only.)
//
// outputs {
//     "DP-1"     x=0    y=0    plane=1
//     "HDMI-A-1" x=1080 y=0    plane=2  transform="90"
// }
```

- [ ] **Mirror it in `docs/config-reference.md`** (lines 260-265) so the drift test passes — make the doc's block byte-identical to the new comment (same six `//` lines + the `outputs {` example with `transform="90"`).

- [ ] **Run the parse test + the drift test — expect green:**

```
nix develop -c cargo test --workspace outputs_transform_parses outputs_section_parses_positions config_reference_doc_matches_default_config 2>&1 | tail -20
```
Expected: `test result: ok. 3 passed`.

- [ ] **Full gate:**

```
nix develop -c cargo build 2>&1 | tail -5
nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5
nix develop -c cargo test --workspace 2>&1 | tail -5
```
Expected: build OK, clippy `0 warnings`, all tests pass.

- [ ] **Commit:**

```
git add -A && git commit -m "$(cat <<'EOF'
feat(config): add per-output transform="90"/"180"/"270"

OutputCfg gains a `transform: Transform` field, parsed from the outputs{}
block. The entry loop is restructured to match keys before parsing so a
string `transform=` sits alongside i32 x/y/plane. Absent = Normal; an
unknown value is a config error (last-good kept). Doc + DEFAULT_CONFIG
mirror updated (drift test green).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Task 2 — Apply the transform at output setup + on live-reload (BUILD/CLIPPY-GATED; rotated display confirmed in Task 6)

Pass the resolved per-output transform to `change_current_state` at connector bring-up, and re-apply it when the `outputs` config changes on live-reload.

**Files:**
- Modify `atlaswm/src/state.rs`
  - new `configured_output_transform` accessor (near `configured_output_plane`, line 757)
  - new `apply_output_config` method (near `recompute_usable_area_for`, ~line 1916)
  - call it from `apply_config` (line 2446, before/with `sync_layout`)
- Modify `atlaswm/src/backend/drm/mod.rs`
  - `connector_connected` (line 700) — pass the transform

### Steps

- [ ] **Add the `configured_output_transform` accessor.** In `state.rs` after `configured_output_plane` (after line 763):

```rust
    /// An output's explicitly-configured display transform (`outputs {
    /// "<name>" transform="90" }`), `Normal` if the config doesn't name it.
    pub fn configured_output_transform(&self, name: &str) -> smithay::utils::Transform {
        self.config
            .outputs
            .iter()
            .find(|o| o.name == name)
            .map(|o| o.transform)
            .unwrap_or(smithay::utils::Transform::Normal)
    }
```

- [ ] **Apply it at connector bring-up.** In `drm/mod.rs` `connector_connected`, just before line 700, resolve the transform; then pass it as the 2nd arg of `change_current_state`:

Replace lines 696-700:
```rust
    // Stack every output at (0,0) for now; multi-output positioning is
    // Phase 3. (1,0,scale,transform) reset to identity/native.
    let position = (0, 0);
    output.set_preferred(wl_mode);
    output.change_current_state(Some(wl_mode), None, None, Some(position.into()));
```
with:
```rust
    // Stack every output at (0,0) for now; multi-output positioning is
    // Phase 3. The transform comes from the per-output config
    // (`outputs { "<name>" transform="90" }`); Normal is the native pass-
    // through. DrmCompositor (built with &output below) rotates scan-out for
    // a 90/180/270 panel.
    let position = (0, 0);
    let transform = state.configured_output_transform(&name);
    output.set_preferred(wl_mode);
    output.change_current_state(Some(wl_mode), Some(transform), None, Some(position.into()));
```

> NOTE: `DrmCompositor::new` reads `output.current_transform()`, so the transform must be set on the `Output` (this line) BEFORE `DrmCompositor::new` runs (lines 724-734). It is — `change_current_state` is on line 700, `DrmCompositor::new` on 724. Keep that ordering.

- [ ] **Add `apply_output_config` for live-reload.** In `state.rs`, after `recompute_usable_area_for` (after line 1916), add a method that, for each known output, re-applies the configured position + transform if either changed, then recomputes the dependent geometry. (Position re-apply is a bonus consistency fix; transform is the point.)

```rust
    /// Re-apply per-output config (position + transform) after a live config
    /// reload. For each known output whose configured transform differs from
    /// its current one, call `change_current_state` (DrmCompositor reads the
    /// output transform per frame, so the next render rotates) and re-derive
    /// the dependent geometry (global_pos / viewport size / reference_size).
    /// No-op when nothing changed — the common reload path is untouched.
    pub fn apply_output_config(&mut self) {
        // Collect (idx, name) first so the &self.config borrow in the accessors
        // doesn't fight the &mut self.outputs writes below.
        let names: Vec<(usize, String)> = self
            .outputs
            .iter()
            .enumerate()
            .map(|(i, o)| (i, o.output.name()))
            .collect();
        let mut geometry_changed = false;
        for (idx, name) in names {
            let want_transform = self.configured_output_transform(&name);
            let cur_transform = self.outputs[idx].output.current_transform();
            if want_transform != cur_transform {
                let mode = self.outputs[idx].output.current_mode();
                self.outputs[idx].output.change_current_state(
                    mode,
                    Some(want_transform),
                    None,
                    None,
                );
                geometry_changed = true;
            }
            // Position: an explicit config x/y wins; recompute global_pos.
            if let Some(pos) = self.configured_output_pos(&name) {
                if self.outputs[idx].global_pos != pos {
                    self.outputs[idx].global_pos = pos;
                    geometry_changed = true;
                }
            }
        }
        if geometry_changed {
            // The transformed logical size feeds the viewport/reference size.
            // Recompute for every output the same way creation does.
            for idx in 0..self.outputs.len() {
                let sz = self.output_size(idx);
                let size = atlas_layout::Size { w: sz.w, h: sz.h };
                self.outputs[idx].usable =
                    smithay::utils::Rectangle::from_size((sz.w, sz.h).into());
                self.outputs[idx].viewport.set_size(size);
            }
            let active_sz = self.output_size(self.active_output);
            self.set_reference_size_all(atlas_layout::Size {
                w: active_sz.w,
                h: active_sz.h,
            });
        }
    }
```

> This depends on Task 3's transform-aware `output_size`. Because Task 2 lands first, at this point `output_size` still returns the raw mode — that is fine: `apply_output_config` calls `change_current_state` correctly now, and after Task 3 the `output_size`-derived recompute becomes transform-correct automatically. The transform-vs-current comparison + `change_current_state` is the load-bearing part of this task.

- [ ] **Call it from `apply_config`.** In `state.rs` `apply_config`, immediately before `self.sync_layout();` at line 2446, add:

```rust
        self.apply_output_config();
        self.sync_layout();
```
(replace the lone `self.sync_layout();` line).

- [ ] **Gate:**

```
nix develop -c cargo build 2>&1 | tail -5
nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5
nix develop -c cargo test --workspace 2>&1 | tail -5
```
Expected: build OK, clippy `0 warnings`, all tests pass. (No new unit test — this is DRM-output plumbing exercised in Task 6; `apply_config` already has no unit harness because it needs a live `Seat`/`Output`.)

- [ ] **Commit:**

```
git add -A && git commit -m "$(cat <<'EOF'
feat(drm): apply per-output transform at setup + live-reload

connector_connected passes Some(transform) (resolved from the outputs{}
config) to change_current_state before DrmCompositor::new, so a configured
90/180/270 panel rotates at scan-out. apply_output_config re-applies the
transform (and position) on live config reload, re-deriving the dependent
per-output geometry only when something changed (common path untouched).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Task 3 — Rotated logical geometry: `output_size` returns the transformed size (UNIT-TESTABLE)

A 90°/270° output's *logical* size is H×W. `output_size(idx)` (state.rs:695) currently returns the raw mode size; it is the single chokepoint feeding `output_global_rect` → `global_bounds` / `output_at_global` / `next_global_x` (combined-screen layout + pointer clamp). Make it transform-aware so a portrait monitor occupies its rotated footprint and the pointer roams the rotated logical space. Also use the transformed size when sizing the viewport/reference at output creation.

**Files:**
- Modify `atlaswm/src/state.rs`
  - `output_size` (lines 695-701)
- Modify `atlaswm/src/backend/drm/mod.rs`
  - output-creation viewport/usable/reference sizes (lines 754-778) — derive from the transformed size
- Test: a pure helper extracted into `atlas-layout` OR a state-level test. Because `output_size` needs a live `Output`, extract the rotation math into a tiny pure function in `atlas-layout` and unit-test THAT; `output_size` calls it. (Pure-crate test is the project pattern.)

### Steps

- [ ] **Add a pure helper + failing test in `atlas-layout`.** The project's `Size { w, h }` lives in `atlas-layout/src/geometry.rs` (`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`) and is re-exported as `atlas_layout::Size` via `pub use geometry::{Point, Rect, Size};` in `lib.rs:11`. Add the helper in `geometry.rs` next to `Size`:

```rust
/// The logical footprint of an output of raw mode size `(mode_w, mode_h)`
/// under a rotation: 90°/270° swap width and height (a portrait monitor),
/// 0°/180° keep them. `rotated_quarter` = true for a quarter-turn (90/270).
/// Pure so it can be unit-tested away from a live Smithay `Output`.
pub fn rotated_output_size(mode_w: i32, mode_h: i32, rotated_quarter: bool) -> Size {
    if rotated_quarter {
        Size { w: mode_h, h: mode_w }
    } else {
        Size { w: mode_w, h: mode_h }
    }
}
```

Then re-export it so `atlas_layout::rotated_output_size` resolves (matching the `output_size` call site and the tests below). In `atlas-layout/src/lib.rs:11`, extend the geometry re-export:

```rust
pub use geometry::{rotated_output_size, Point, Rect, Size};
```

And a test in `geometry.rs`'s `#[cfg(test)] mod tests` (find it with `grep -n "mod tests" atlas-layout/src/geometry.rs`; if geometry has no test module, add the two tests at the end of the file inside a new `#[cfg(test)] mod tests { use super::*; ... }` — and in that case the helper is in scope as `rotated_output_size`, not `crate::rotated_output_size`):
The `geometry.rs` test module (line 44, `mod tests { use super::*; ... }`) imports `super::*`, so reference the helper and `Size` by bare name:

```rust
    #[test]
    fn rotated_output_size_swaps_on_quarter_turn() {
        assert_eq!(rotated_output_size(1920, 1080, false), Size { w: 1920, h: 1080 });
        assert_eq!(rotated_output_size(1920, 1080, true), Size { w: 1080, h: 1920 });
    }
```

- [ ] **Run it — expect green** (this is a leaf helper; it should pass once added). If `Size` isn't `PartialEq`, derive it (it already is — used in many tests):

```
nix develop -c cargo test -p atlas-layout rotated_output_size 2>&1 | tail -10
```
Expected: `test result: ok. 1 passed`.

- [ ] **Make `output_size` transform-aware.** In `state.rs`, replace lines 695-701:

```rust
    pub fn output_size(&self, idx: usize) -> smithay::utils::Size<i32, Logical> {
        self.outputs
            .get(idx)
            .and_then(|o| o.output.current_mode())
            .map(|m| (m.size.w, m.size.h).into())
            .unwrap_or_else(|| (0, 0).into())
    }
```
with:
```rust
    /// An output's LOGICAL size: the raw mode rotated by the output transform
    /// (a 90/270 transform makes it H×W — a portrait monitor). This is what
    /// the combined-screen layout, the pointer clamp, and the viewport all use
    /// — never the raw mode. Normal/180 = the raw mode (byte-identical).
    pub fn output_size(&self, idx: usize) -> smithay::utils::Size<i32, Logical> {
        let Some(o) = self.outputs.get(idx) else {
            return (0, 0).into();
        };
        let Some(m) = o.output.current_mode() else {
            return (0, 0).into();
        };
        let t = o.output.current_transform();
        use smithay::utils::Transform;
        let quarter = matches!(
            t,
            Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
        );
        let s = atlas_layout::rotated_output_size(m.size.w, m.size.h, quarter);
        (s.w, s.h).into()
    }
```

> Equivalent to `t.transform_size((m.size.w, m.size.h).into())` but routed through the unit-tested pure helper so the swap rule is covered without a live `Output`. (Either is correct; the pure helper keeps the test footprint in `atlas-layout`.)

- [ ] **Size the per-output viewport/usable/reference from the transformed size at creation.** In `drm/mod.rs` `connector_connected`, the output is created and `change_current_state` (with the transform, Task 2) runs at line 700 before the `OutputState` push at 754. So `state.output_size(...)` after the push reflects the transform. Restructure lines 754-778: push first with placeholder mode-size, then immediately re-derive from the transformed size. Replace lines 754-778:

```rust
    state.outputs.push(crate::state::OutputState {
        output: output.clone(),
        viewport: atlas_layout::Viewport::new(atlas_layout::Size {
            w: drm_mode.size().0 as i32,
            h: drm_mode.size().1 as i32,
        }),
        // Full output rect until a layer surface reserves an exclusive zone.
        usable: smithay::utils::Rectangle::from_size(
            (drm_mode.size().0 as i32, drm_mode.size().1 as i32).into(),
        ),
        global_pos,
        attached,
    });
    // The first output is the active one; its size is the layout reference.
    if output_idx == 0 {
        state.active_output = 0;
        // Phase 3d: the active plane is the active output's attached plane, so
        // its configured startup plane (if any) is what shows. Keeps the
        // invariant `outputs[active_output].attached == active`.
        state.active = attached;
        state.set_reference_size_all(atlas_layout::Size {
            w: drm_mode.size().0 as i32,
            h: drm_mode.size().1 as i32,
        });
    }
```
with:
```rust
    state.outputs.push(crate::state::OutputState {
        output: output.clone(),
        // Placeholder size; re-derived from the TRANSFORMED logical size below
        // (a 90/270 panel is H×W) via output_size, which reads the transform
        // already set on `output` at change_current_state.
        viewport: atlas_layout::Viewport::new(atlas_layout::Size { w: 0, h: 0 }),
        usable: smithay::utils::Rectangle::from_size((0, 0).into()),
        global_pos,
        attached,
    });
    // Re-derive the viewport/usable extent from the LOGICAL (transform-aware)
    // size, so a portrait monitor sizes its view to H×W.
    let logical = state.output_size(output_idx);
    let log_size = atlas_layout::Size { w: logical.w, h: logical.h };
    state.outputs[output_idx].viewport.set_size(log_size);
    state.outputs[output_idx].usable =
        smithay::utils::Rectangle::from_size((logical.w, logical.h).into());
    // The first output is the active one; its size is the layout reference.
    if output_idx == 0 {
        state.active_output = 0;
        // Phase 3d: the active plane is the active output's attached plane, so
        // its configured startup plane (if any) is what shows. Keeps the
        // invariant `outputs[active_output].attached == active`.
        state.active = attached;
        state.set_reference_size_all(log_size);
    }
```

> `recompute_usable_area_for` (state.rs:1902) reads `layer_map_for_output(output).non_exclusive_zone()`, which is already in the output's *logical* space (Smithay computes the layer map against the output's transformed size), so it needs NO change — it inherits the rotation for free. Same for `next_global_x`/`global_bounds`/`output_at_global`: all route through the now-transform-aware `output_size`.

- [ ] **Gate:**

```
nix develop -c cargo build 2>&1 | tail -5
nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5
nix develop -c cargo test --workspace 2>&1 | tail -5
```
Expected: build OK, clippy `0 warnings`, all tests pass (incl. the new `rotated_output_size` test). Normal/180 outputs are byte-identical (the helper returns the raw size unchanged).

- [ ] **Commit:**

```
git add -A && git commit -m "$(cat <<'EOF'
feat(drm): rotated logical geometry — output_size returns transformed size

A 90/270 output's logical size is H×W. output_size (the single chokepoint
for output_global_rect / global_bounds / output_at_global / next_global_x)
now applies the output transform via the unit-tested atlas-layout
rotated_output_size helper, so a portrait monitor packs at its rotated
footprint in combined screen space and the pointer roams the rotated
logical area. The per-output viewport/usable/reference are sized from the
transformed size at creation. Normal/180 = byte-identical.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Task 4 — Render-path threading: cursor hit-test + screencopy buffer size (BUILD/CLIPPY-GATED; correctness confirmed in Task 6)

The `DrmCompositor` (built with `&output`) rotates the logical-space element lists (`output_elements`, `output_elements_for_plane`, `fullscreen_elements`, `lock_elements`) at scan-out for free — they build logical-space elements and need no per-builder rotation. Two DRM paths still read the **raw mode** and must use the **transformed logical** size: (a) the cursor on-output hit-test in `render_surface`, (b) the screencopy capture-buffer dimensions.

### 4a — cursor on-output hit-test uses logical size

In `render_surface` the cursor is positioned in *output-local logical* coords (`cur = global - global_pos`) and `DrmCompositor` rotates it to the panel for free. But the "is the pointer over THIS output?" test (lines 1105-1108) compares against `mode_size.w/.h` (raw). For a 90/270 output that rect is wrong (W↔H swapped) → the cursor would vanish/clip near the rotated edges. Use the logical size.

**Files:** Modify `atlaswm/src/backend/drm/mod.rs` (`render_surface`, lines 908-915 + 1105-1108).

- [ ] **Compute the logical size once, near the existing `mode_size`** (after line 915, while `out_state`/`output_idx` are still in scope — `out_state` is borrowed only through line 916). Insert after line 915:

```rust
    // Logical (transform-aware) size of this output: H×W for a 90/270 panel.
    // The raw `mode_size` above is the physical mode; the cursor hit-test and
    // any logical-extent math use this instead.
    let logical_size = state.output_size(output_idx);
```

> Borrow note: `out_state` (an `&self.outputs[...]` borrow) is created at line 895 and last used at line 916 (`out_state.attached`). `state.output_size(idx)` is an `&self` method. To avoid overlapping `&self.outputs[idx]` with the `&self` call, move this line to AFTER line 919 (`state.apply_window_anims(now);` — which already takes `&mut state`, so `out_state` is dropped by then). Place the `let logical_size = state.output_size(output_idx);` line immediately after line 919. Re-confirm with a build.

- [ ] **Use it in the on-output test.** Replace lines 1105-1108:

```rust
    let on_this_output = global.x >= global_pos.x as f64
        && global.y >= global_pos.y as f64
        && global.x < (global_pos.x + mode_size.w) as f64
        && global.y < (global_pos.y + mode_size.h) as f64;
```
with:
```rust
    let on_this_output = global.x >= global_pos.x as f64
        && global.y >= global_pos.y as f64
        && global.x < (global_pos.x + logical_size.w) as f64
        && global.y < (global_pos.y + logical_size.h) as f64;
```

> The `size` (Physical) passed to `output_elements` at line 912-915 (used only to compute the zoom-expanded `region` extent) stays the raw mode size: `render_frame` composites the LOGICAL element list and the `DrmCompositor` rotates the whole composited surface to the physical mode. The `region` width/height feeds the un-rotated logical sheet, so it must match the *logical* extent the content is laid in. Since at Normal logical == physical, and the content is laid in the output's logical space (sized by Task 3's `viewport`/`usable` to the transformed size), use `logical_size` for the region too, to be exact on a rotated output. Update lines 912-915:

```rust
    let size = smithay::utils::Size::<i32, smithay::utils::Physical>::from((
        logical_size.w,
        logical_size.h,
    ));
```
(replacing `mode_size.w, mode_size.h`). Keep `mode_size` defined (it's still read for the `current_mode` fallback / clarity), or inline-remove it if `mode_size` becomes unused — check with clippy and delete the now-dead `mode_size` binding (lines 908-911) if clippy flags it `unused`.

> CAUTION (TTY-confirm in Task 6): whether the region extent should be logical or physical on a rotated output is the one render subtlety that only the hardware gate proves. If a rotated output shows content clipped to a landscape sub-rect, the region should instead stay raw-mode; if it shows correctly filling the portrait area, logical is right. Land logical (matches the content's logical layout), flag for Task 6.

### 4b — screencopy capture buffer uses the logical size

`begin_screencopy` advertises and `copy_one_shm` allocates the offscreen at the raw `mode.size`. `OutputDamageTracker::from_output(output)` (screencopy.rs:385, 419) renders at the output's *transformed* buffer size, so for a 90/270 output the offscreen/advertised dims (raw W×H) mismatch the rendered framebuffer (H×W). Use the transformed size.

**Files:** Modify `atlaswm/src/screencopy.rs` (`begin_screencopy` line 155-159; `copy_one_shm` line 405-406; the region validation at 175-179, 230).

- [ ] **Add a helper for the logical capture size.** Near the top of `screencopy.rs` (after the existing `region_in_output`/`is_full_output` helpers, around line 87), add:

```rust
/// The output's capture buffer size: the raw mode rotated by the output
/// transform (a 90/270 panel captures H×W). `OutputDamageTracker::from_output`
/// renders at exactly this size, so the advertised + allocated buffers must
/// match it. Normal/180 = the raw mode.
fn capture_size(output: &Output) -> Option<Size<i32, BufferCoord>> {
    let mode = output.current_mode()?;
    let t = output.current_transform();
    let s = t.transform_size(Size::<i32, Logical>::from((mode.size.w, mode.size.h)));
    Some(Size::from((s.w, s.h)))
}
```

> The current import (screencopy.rs:21) is `use smithay::utils::{Buffer as BufferCoord, Point, Rectangle, Size};` — it has `Size`/`BufferCoord` but NOT `Logical` or `Transform`. Extend it to:
> ```rust
> use smithay::utils::{Buffer as BufferCoord, Logical, Point, Rectangle, Size, Transform};
> ```

- [ ] **Use it for the full-output region in `begin_screencopy`.** Replace lines 155-159:

```rust
        let full = resolved
            .as_ref()
            .and_then(|o| o.current_mode())
            .map(|m| Rectangle::new(Point::from((0, 0)), Size::from((m.size.w, m.size.h))))
            .unwrap_or_else(|| Rectangle::new(Point::from((0, 0)), Size::from((0, 0))));
```
with:
```rust
        let full = resolved
            .as_ref()
            .and_then(capture_size)
            .map(|s| Rectangle::new(Point::from((0, 0)), s))
            .unwrap_or_else(|| Rectangle::new(Point::from((0, 0)), Size::from((0, 0))));
```

- [ ] **Validate against the logical size.** The validation at line 175-179 uses `mode.size.w/.h` as the output bounds. Replace lines 175-182:

```rust
        let Some(mode) = out.current_mode() else {
            frame.failed();
            return;
        };
        if !region_in_output(region, mode.size.w, mode.size.h) {
            frame.failed();
            return;
        }
```
with:
```rust
        let Some(cap) = capture_size(&out) else {
            frame.failed();
            return;
        };
        if !region_in_output(region, cap.w, cap.h) {
            frame.failed();
            return;
        }
```

- [ ] **Same in the `Copy` request validation** (line 216-230). Replace the `let Some(mode) = out.current_mode()` / `is_full_output(region, mode.size.w, mode.size.h)` block (lines 216-230) to use `capture_size`:

First read that exact block to match it precisely:
```
sed -n '214,266p' atlaswm/src/screencopy.rs
```
Then replace the `out.current_mode()` lookup + `is_full_output(region, mode.size.w, mode.size.h)` call there with the `capture_size(&out)` equivalent (mirror the edit above: bind `cap`, call `is_full_output(region, cap.w, cap.h)`). Keep every other line in that block unchanged.

- [ ] **Allocate the offscreen at the logical size in `copy_one_shm`.** Replace lines 405-406:

```rust
    let mode = output.current_mode().ok_or("output has no mode")?;
    let full_size: Size<i32, BufferCoord> = Size::from((mode.size.w, mode.size.h));
```
with:
```rust
    let full_size: Size<i32, BufferCoord> =
        capture_size(output).ok_or("output has no mode")?;
```

> `copy_one_dmabuf` (line 370-395) binds the CLIENT's dmabuf directly and renders into it via `OutputDamageTracker::from_output` — the client allocated that buffer from the size atlaswm advertised in `begin_screencopy` (now the logical size), so it already matches. No size literal there to change; the only correctness point is that the advertised size is logical, which the `begin_screencopy` edit handles.

- [ ] **Gate:**

```
nix develop -c cargo build 2>&1 | tail -5
nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5
nix develop -c cargo test --workspace 2>&1 | tail -5
```
Expected: build OK, clippy `0 warnings`, all tests pass. The existing `shm_dims_ok`/`region_in_output` unit tests still pass (they operate on plain ints, unaffected). Normal/180 outputs are byte-identical (`capture_size` returns the raw mode).

- [ ] **Commit:**

```
git add -A && git commit -m "$(cat <<'EOF'
feat(drm): thread output transform through cursor hit-test + screencopy

The hand-rolled DRM render builders produce logical-space elements that
DrmCompositor rotates at scan-out, so they need no per-builder change. The
two paths that read the raw mode are fixed: the cursor "on this output"
hit-test and the region extent in render_surface now use the transformed
logical size; screencopy advertises/allocates/validates the capture buffer
at the logical size (matching what OutputDamageTracker::from_output renders)
so a rotated-monitor screen-share is the right dimensions. Normal/180 =
byte-identical.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Task 5 — Pointer verification (BUILD/CLIPPY-GATED; behaviour confirmed in Task 6)

Input is already handled in *logical* coords: the DRM accumulator clamps to `global_bounds()` (now transform-aware via Task 3), and `pointer_moved` maps `screen → output-local (global - global_pos) → plane ((local - content_offset)/zoom + pan)` — all logical. With the rotated logical geometry from Task 3, the pointer should follow with no explicit transform inverse. This task confirms that no code path still uses a raw mode size for input and adds a guard test for the clamp.

**Files:**
- Read/verify `atlaswm/src/input.rs` (`pointer_moved` 268-345, `PointerMotion` clamp 587-598).
- No expected code change beyond verification; if a raw-mode read is found in the input path, fix it to use `output_size`/`output_global_rect`.

### Steps

- [ ] **Audit the input path for any raw-mode read.** Run:

```
grep -n "current_mode\|mode_size\|\.size\b" atlaswm/src/input.rs
```
Confirm the pointer path uses `global_bounds()` (line 592) and `output_at_global`/`global_pos`/`viewport` only — all transform-aware after Task 3. The winit `PointerMotionAbsolute` arm (599-609) uses `space.output_geometry(output).size`; winit is single-output and dev-only and uses `Transform::Flipped180` already — out of scope (per spec). Document the finding inline in the commit.

- [ ] **Add a guard unit test for the rotated clamp footprint** (the pure helper from Task 3 underpins the clamp via `global_bounds → output_size`). This is already covered by `rotated_output_size_swaps_on_quarter_turn`; add an assertion that the combined width of a landscape + a portrait output is `1920 + 1080` (a regression guard documenting the layout expectation). In `atlas-layout` tests:

```rust
    #[test]
    fn rotated_output_combined_width() {
        // A 1920x1080 landscape next to a 1920x1080 portrait (rotated 90):
        // combined logical width = 1920 + 1080, height = max(1080, 1920).
        let a = rotated_output_size(1920, 1080, false);
        let b = rotated_output_size(1920, 1080, true);
        assert_eq!(a.w + b.w, 1920 + 1080);
        assert_eq!(a.h.max(b.h), 1920);
    }
```

- [ ] **Run it — expect green:**

```
nix develop -c cargo test -p atlas-layout rotated_output_combined_width 2>&1 | tail -10
```
Expected: `test result: ok. 1 passed`.

- [ ] **Gate:**

```
nix develop -c cargo build 2>&1 | tail -5
nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5
nix develop -c cargo test --workspace 2>&1 | tail -5
```
Expected: all green.

- [ ] **Commit:**

```
git add -A && git commit -m "$(cat <<'EOF'
test(layout): guard the rotated-output combined-width footprint

Pointer input is already logical-coords end-to-end (DRM clamp →
global_bounds → output_size, now transform-aware; pointer_moved is
screen→output-local→plane), so a rotated output's mouse path follows
Task 3 with no explicit inverse. Audited input.rs for raw-mode reads
(none in the DRM path). Added a regression guard documenting the
landscape+portrait combined footprint. The cursor/click landing on a
rotated panel is asserted on hardware (Task 6).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Task 6 — TTY hardware gate (HUMAN-GATED — NOT code)

DRM-render changes are TTY-gated on real hardware. The human runs `scripts/test-drm.sh`, one config at a time, reading `session.log`. **Never assert rotation works from a build.** This task is the acceptance checklist; an agent does NOT mark it complete — the human does, after running it.

### Setup
Add to `~/.config/atlaswm/config.kdl` (adjust connector names to the user's `DP-1`/`HDMI-A-1`):

```kdl
outputs {
    "DP-1"     x=0    y=0
    "HDMI-A-1" x=1920 y=0  transform="90"
}
```

Then run the TTY bring-up:
```
scripts/test-drm.sh
```
(stops the display manager, runs atlaswm on the GPU, restores on exit. Read `$XDG_STATE_HOME/atlaswm/session.log` if anything fails.)

### Acceptance checklist (human verifies each)
- [ ] **Single portrait monitor displays upright.** With only one monitor configured `transform="90"`, the desktop/wallpaper/windows fill the portrait area, not clipped to a landscape sub-rect, not off-screen. Text is readable upright.
- [ ] **Cursor + clicks land on the rotated monitor.** Move the mouse over the portrait monitor — the cursor appears where expected (no vanishing near edges), and clicking a window in the portrait monitor focuses/hits it correctly.
- [ ] **Dual mixed-orientation layout has no overlap/gap.** Landscape `DP-1` at x=0 (1920 wide) + portrait `HDMI-A-1` at x=1920 (1080 wide after rotation): the two desktops sit edge to edge. The pointer crosses from the landscape's right edge into the portrait's left edge at x=1920 with no dead zone or jump.
- [ ] **Pan/zoom/focus follow the mouse's monitor.** Pan (`Mod+Ctrl+hjkl`) and focus moves act on whichever monitor the pointer is over; switching monitors switches the active output/plane.
- [ ] **A bar anchors to the rotated edges.** waybar (or any layer-shell bar) configured for the portrait output anchors to its (rotated) top/bottom edge and reserves the correct exclusive zone (windows don't slide under it).
- [ ] **Screen-share of the rotated monitor is correct.** With xdpw + a share client (OBS PipeWire / Meet), sharing the portrait monitor produces a portrait-dimensioned capture, correctly oriented (not a landscape buffer with clipping). Confirm `grim -o HDMI-A-1` also produces an upright portrait PNG.
- [ ] **`transform` absent / `normal` is unchanged.** Remove the `transform=` line, relog: behaviour is exactly as before this feature (the safety property). Both monitors landscape, no regression in cursor/layout/share.

> If the rotated content is clipped to a landscape sub-rect (not filling the portrait area), the likely fix is the Task 4a `region` extent: revert it from `logical_size` back to the raw `mode_size` (the content region stays physical-mode while only the logical *layout* size rotated). Iterate on the TTY, one change, read `session.log`.

> If a dmabuf screen-share capture is vertically flipped on the rotated output, the fix is a one-line `Flags::YInvert` on the dmabuf path (`copy_one_dmabuf`), as noted in the screencast memory — but confirm orientation visually first.

---

## Out of scope (do NOT implement)
- Flipped transforms (`flipped`, `flipped-90`, …) — `transform_from_str` rejects them; trivial later extension.
- Per-output (fractional) scaling.
- Nested-winit rotation (winit is single-output, dev-only, already `Flipped180`).
- Absolute-coordinate input devices (touch/tablet) on a rotated output — they carry device coords needing an explicit inverse; deferred.
