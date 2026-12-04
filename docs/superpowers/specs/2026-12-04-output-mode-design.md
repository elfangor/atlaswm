# Output mode selection (FUNC-01) — design

**Problem.** The DRM backend always lights a connector with its *preferred*
mode (`connector_connected`). The owner's AOC 24G2W1G4 panels advertise
1920x1080@60 as preferred, so both 144 Hz monitors ran at 60 Hz. There was no
way to choose another mode. Tracker:
`docs/reviews/2026-12-04-functional-review.md` (FUNC-01).

## Config

```kdl
outputs {
    "DP-1" x=0 y=0 mode="1920x1080@144"
}
```

- `mode="<W>x<H>@<Hz>"`, with an integer refresh compared against DRM's
  rounded `vrefresh` (a 143.98 Hz mode matches `@144`). Malformed values,
  zero dimensions or a zero refresh are config errors (keep-last-good
  applies).
- Omitted means the connector's preferred mode, which is the old behaviour.
- DRM session only. The nested winit backend ignores it.

## Selection (pure, unit-tested: `backend/drm/mode.rs`)

`select_mode(modes, want) -> Option<ModeChoice>`:
- `None` when the connector lists no modes. Bring-up then fails cleanly
  instead of indexing out of bounds.
- `want = None` gives `Default`: the first PREFERRED mode, else the first
  listed.
- `want = Some(m)` gives `Configured`: a *progressive* mode with an exact
  W/H/refresh match. A preferred match wins over others, then list order.
- No match gives `NotFound`, which carries the `Default` index. The caller
  logs a warning listing the available modes.

## When it applies (owner decision: live)

- **Bring-up:** login and replug go through `connector_connected`. If the
  driver refuses to light the configured mode (`create_surface` or
  `DrmCompositor::new` fails), it is **retried once with the preferred
  mode**. A bad `mode=` must never leave a monitor dark, because on a
  single-monitor machine that would be a lockout. `wl_output`'s "preferred"
  flag always stays the monitor's own preferred mode.
- **Config reload:** `apply_output_config` calls
  `backend::drm::apply_output_modes`. For each lit surface it re-reads the
  connector's mode list and runs `select_mode`. Only when the target differs
  from the compositor's pending mode does it call `DrmCompositor::use_mode`.
  smithay stores the mode and resizes the swapchain, and the next queued frame
  performs the modeset. On success the `wl_output` current mode is
  re-advertised. If the *size* changed, the existing geometry recompute runs
  (viewport, usable area, reference size). A refused mode logs a warning and
  keeps the current one.
- Removing `mode=` reverts live to the preferred mode, the same as at startup.
- Known limitation: a reload while atlaswm is on another VT gets
  `DeviceInactive` from smithay. It is logged and skipped, and the change
  applies at the next reload or relogin. VT return does not re-run it.
- Resolution changes go through the same geometry re-derive as a live
  `x`/`y` change, so they share BUG-29: bar exclusive zones are dropped
  until the next layer commit. Refresh-only changes, the common case, skip
  it.

## Risk and validation

A runtime modeset is new on this NVIDIA setup. Validate on a TTY with
`scripts/test-drm.sh` before relogin:
1. Start with `mode="1920x1080@144"` on DP-1 and check that `session.log`
   shows `@144`.
2. Live-edit to `@60` and back. The monitor should modeset without hanging,
   and kitty should keep rendering.
3. Set a bogus `@75` and check for the warning that lists modes and the
   preferred-mode fallback.

Out of scope:
- VRR (FUNC-11, which uses `use_vrr` on the same compositor).
- Auto-highest-refresh by default (owner chose explicit `mode=`).
- Custom modelines.
