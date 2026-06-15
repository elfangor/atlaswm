# Resize ratios & cycles — design

**Status:** approved (brainstorm 2026-06-15), pending spec review.

## Goal

Bind keys that snap the focused window's size to a fraction of the screen —
directly (`set to 1/3`) and by cycling a sequence (`1/3 → 2/3 → full`) — on
both axes, with the axes on separate binds. Replaces the single hardcoded
width-preset cycle (`[1/3, 1/2, 2/3]`) with user-configurable ratios, adds a
`full` (100%) rung, and adds the height axis.

## Model recap (why these semantics)

atlaswm's sheet is a packed grid from `(0,0)`:

- A **column** has a `width` (plane px); a window's horizontal size is its
  column's width. Other columns slide over — the plane absorbs growth.
- A **row** has a `height`; every column in the row shares it. Rows below slide
  down — the plane absorbs growth.
- Vertical space *inside* a column (stacked cells) is governed by **weights**
  (M3c), a separate relative mechanism — explicitly OUT of scope here.

So a ratio maps cleanly to **column width** (fraction of screen width) and
**row height** (fraction of screen height), symmetric, both absorbed by the
plane. Width acts on the focused window's column; height acts on its whole row
(decided 2026-06-15: H1, the simple symmetric option — "set height to 1/2"
shrinks the whole row, not just one stacked window).

## Verbs

Four bind verbs, ratios given inline in the bind (no global preset config):

| Verb | Effect |
|---|---|
| `width-set:<r>` | focused window's **column** width ← `r` × reference width |
| `height-set:<r>` | focused window's **row** height ← `r` × reference height |
| `width-cycle:<r1>,<r2>,…` | step column width to the next ratio (nearest-to-current → next, wraps) |
| `height-cycle:<r1>,<r2>,…` | step row height to the next ratio (nearest-to-current → next, wraps) |

`reference width/height` is the active layout's `reference_size` (the output
size — the same reference the existing width presets use).

### `full` and the fullscreen overlay are different

`r = 1` is **tiled** 100%: the column (or row) fills the viewport while staying
tiled; neighbours slide off and the plane absorbs them — exactly like `2/3`
today but at full. This is NOT `Mod+f` (the `ext`/xdg fullscreen *overlay*),
which stays an independent feature. Ratios `> 1` are allowed (wider/taller than
the screen); the only floor is the existing `MIN_COLUMN_PX` (width) / a 1px
floor (height) on the resulting pixel size.

### Cycle semantics (stateless, nearest-based)

`width-cycle`/`height-cycle` reuse the existing `cycle_column_width` logic: from
the list, find the rung nearest the current width/height, then move to the next
(forward, wrapping). No stored cursor — re-derived each press, so manual resizes
in between are handled gracefully. Forward only (press again to advance); a
back-cycle is a trivial future add if wanted. The legacy `cycle-width` /
`cycle-width-back` binds keep working unchanged (hardcoded `[1/3,1/2,2/3]`) for
back-compat.

`width-set:<r>` is an unconditional set (≠ a 1-element cycle in intent, though
they coincide numerically) — kept as a distinct verb for clarity in binds and
the trace.

## Ratio syntax

A ratio is one of:

- a fraction `a/b` (e.g. `1/3`, `2/3`, `3/3`) — `a`, `b` positive integers,
- a decimal `0.5`,
- an integer `1` (= full), `2`, …

Parsed by a `parse_ratio(&str) -> Result<f32, String>` helper. Rejected at
config-parse time (→ last-good config kept + logged, like every other config
error): `b == 0`, value `<= 0`, non-numeric. `width-cycle`/`height-cycle` split
the arg on `,`, parse each, and reject an empty list.

## atlas-layout API (pure, unit-tested)

New methods on `Layout`, mirroring `cycle_column_width`:

```rust
/// Set the focused window's column width to `ratio` × reference width
/// (floored at MIN_COLUMN_PX). No-op when nothing tiled is focused
/// (floats/empty are ignored, like cycle_column_width).
pub fn set_column_width_ratio(&mut self, ratio: f32);

/// Set the focused window's row height to `ratio` × reference height
/// (floored at 1px). No-op when nothing tiled is focused.
pub fn set_row_height_ratio(&mut self, ratio: f32);

/// Cycle the focused window's column width through `ratios` (nearest current
/// → next, wrapping forward). Empty list / no focus → no-op.
pub fn cycle_column_width_ratios(&mut self, ratios: &[f32]);

/// Cycle the focused window's row height through `ratios` (nearest → next).
pub fn cycle_row_height_ratios(&mut self, ratios: &[f32]);
```

`set_column_width_ratio` is the body of the existing `cycle_column_width`
factored to set an explicit px; `cycle_column_width_ratios` is the
nearest→next loop generalised over a `&[f32]` (converted to px via
`reference_size.w`). The hardcoded `WIDTH_PRESETS` + `cycle_column_width` stay
(the legacy bind uses them); the new methods are additive. Height versions are
the row-height analogues (operate on `rows[r].height`).

Floats: ignored (these act on the tiled tree only), consistent with
`cycle_column_width`. Fullscreen: no special-casing — the verb sets the
underlying column/row size, which takes visible effect when the overlay clears.

## Shell wiring

- `KeyAction`: add `WidthSet(f32)`, `HeightSet(f32)`, `WidthCycle(Vec<f32>)`,
  `HeightCycle(Vec<f32>)` (input.rs).
- Dispatch (input.rs): call the matching `Layout` method on
  `active_layout_mut()`, then `scroll_to_focus()` + the usual `sync_layout()`
  — exactly the `CycleWidth` path. (No `settle` — this isn't a close; ratios
  grow/shift content, and `scroll_to_focus` keeps the focused window visible.)
- Trace: `width-set <r>`, `height-set <r>`, `width-cycle <r>` (the chosen rung),
  `height-cycle <r>` when `debug.trace` is on.
- Config (config.rs `verb_arg` area): parse arms for the four `verb:arg`
  prefixes, building the `KeyAction`. A bad ratio / empty cycle list is a hard
  config error (last-good kept).

## Config surface

- `DEFAULT_CONFIG`: commented examples (kept in sync with
  `docs/config-reference.md` — the `config_reference_doc_matches_default_config`
  drift test must stay green):
  ```kdl
  // Snap the focused window to a fraction of the screen:
  // "Mod+u" "width-set:1/3"
  // "Mod+i" "width-set:1/2"
  // "Mod+o" "width-set:2/3"
  // "Mod+p" "width-set:1"               // full width (still tiled)
  // "Mod+s" "width-cycle:1/3,2/3,1"     // thirds → full
  // "Mod+Shift+s" "width-cycle:1/4,2/4,3/4,1"
  // "Mod+t" "height-cycle:1/2,1"
  ```
- The existing `"Mod+s" "cycle-width"` / `"Mod+Shift+s" "cycle-width-back"`
  defaults and the `widths`/resize submap entries stay (back-compat).

## No IPC changes

Window geometry (`x/y/w/h`) already rides `query windows`; a bar reads the
result of a ratio op for free. No new query/event.

## Testing

- atlas-layout (TDD): `set_column_width_ratio` (sets px, min floor, no-op no
  focus), `set_row_height_ratio`, `cycle_column_width_ratios` (nearest→next,
  wrap, single-element == set, empty no-op), `cycle_row_height_ratios`.
- config: `parse_ratio` accepts `1/3` / `0.5` / `1`; rejects `1/0` / `0` /
  `-1` / `abc`; `width-cycle:` rejects an empty list; round-trip a `width-set:`
  bind to the right `KeyAction`.
- Gate: build + clippy + workspace tests; no `cargo fmt`.

## Out of scope

- Per-window (weight-based) height ratios (H2) — separate future idea.
- Back-cycle variants of the inline cycles — trivial follow-up if wanted.
- Persisting a chosen ratio across sessions, or per-app default ratios (window
  rules already cover initial float size).
