# atlaswm pointer acceleration config

Date: 2026-07-06
Status: approved (brainstormed interactively)

## Summary

Expose libinput pointer acceleration in the KDL config: **`accel-speed`** and
**`accel-profile`**, set independently for mice and touchpads via per-type
child sections of `input {}`. DRM backend only — the nested winit backend
receives pre-accelerated deltas from the host compositor, so the settings are
a documented no-op there.

Motivation: under Wayland the compositor *is* the input-configuration surface
(no `xinput`, no `xset m`). Today every pointer on the real session runs
libinput's defaults (adaptive profile, speed 0) with no way to change that.
The immediate user need is `accel-profile "flat"` for gaming.

Scope decision (user-confirmed): **speed + profile only** in v1 — no
natural-scroll, tap-to-click, scroll-factor, left-handed, etc. Those slot into
the same sections later without breaking this shape.

## Config surface

Two new child sections of `input {}`, same two keys each:

```kdl
input {
    // ... existing xkb / repeat keys ...
    mouse {
        accel-speed 0.0           // -1.0 .. 1.0 inclusive (libinput normalized)
        accel-profile "adaptive"  // "adaptive" | "flat"
    }
    touchpad {
        accel-speed 0.0
        accel-profile "adaptive"
    }
}
```

- Defaults **match libinput's own defaults** (speed 0.0, profile adaptive), so
  `DEFAULT_CONFIG` stays a truthful "every value here is the default" document
  and applying defaults unconditionally changes no behaviour.
- Validation mirrors existing keys: speed outside [-1.0, 1.0], an unknown
  profile string, or wrong arity **rejects the whole config** → live reload
  keeps last-good, startup falls back to defaults with the usual error log.
- `docs/config-reference.md` gets the block via the verbatim mirror + existing
  drift-guard test.

## Config plumbing

A small `PointerConfig { accel_speed: f64, accel_profile: AccelProfile }`
(with `enum AccelProfile { Adaptive, Flat }`) stored twice on `Config`
(`mouse`, `touchpad`), following the existing scalar → merge → finalize
pattern in `config.rs`. `atlas-layout` is untouched.

## Device classification (mouse vs touchpad)

libinput doesn't label device types. Use the tap-count heuristic (same as
sway): a pointer-capable device whose **tap finger count > 0 is a touchpad**;
otherwise it's a mouse. No udev property sniffing. Log the classification per
device at debug so misclassification is diagnosable.

## Apply path (DRM backend)

Mirror the existing `track_keyboard_device` pattern
(`atlaswm/src/backend/drm/mod.rs:943`):

- On `DeviceAdded` with `DeviceCapability::Pointer`: classify, apply the
  matching section's speed + profile via `config_accel_set_speed` /
  `config_accel_set_profile`, push onto a new
  `DrmBackend::pointers: Vec<(Device, PointerKind)>`.
- On `DeviceRemoved`: retain-out (as keyboards do).
- **Guard every call** on the device actually supporting it
  (`config_accel_is_available()`, requested profile present in
  `config_accel_profiles()`); skip with a debug log when unsupported —
  trackpoints and virtual devices legitimately refuse. Never panic.

## Live reload

`apply_config` (`atlaswm/src/state.rs:3152`) grows a step symmetrical with the
existing keyboard repeat-info re-apply: if either pointer section changed,
walk `drm.pointers` and re-apply each device's section. No-op on winit.

## Testing

- **Unit (TDD, config.rs):** defaults, per-section override, merge precedence,
  range rejection (speed 1.5 / -2), enum rejection (`accel-profile "warp"`),
  arity rejection, unknown-key rejection consistent with existing behaviour.
- **Classification:** pure function on (capability, tap finger count) —
  unit-test the function directly; hardware truth covered by the debug log.
- **Apply path:** hardware-facing → validated by daily use on the DRM session
  (per the `validate-via-daily-use` convention), after a nested sanity check
  that the winit path is a clean no-op. First real check: set
  `accel-profile "flat"` on the mouse and feel it.

## Out of scope

- Other libinput knobs (natural-scroll, tap-to-click, scroll-factor, ...).
- Per-device (by name) overrides — per-*type* only in v1.
- Any winit/nested behaviour beyond "parses fine, applies nothing".
