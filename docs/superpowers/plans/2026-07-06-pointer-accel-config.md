# Pointer Acceleration Config Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Expose libinput pointer acceleration (`accel-speed`, `accel-profile`) per device type via `input { mouse {} touchpad {} }` KDL sections, applied on the DRM backend at device-add and on live config reload.

**Architecture:** Config side gets a small `PointerConfig` (speed + profile) stored twice on `Config`, parsed with the existing scalar→merge→resolve pattern. The DRM backend mirrors its keyboard-tracking pattern: pointer devices are classified mouse-vs-touchpad at `DeviceAdded` (tap-count heuristic), settings applied immediately, and the device kept on a `DrmBackend::pointers` list so `apply_config` can re-apply on live reload. Winit is a no-op by construction (the apply path only exists behind `Backend::Drm`).

**Tech Stack:** Rust, Smithay 0.7 (re-exports the `input` crate 0.9 — libinput bindings), KDL config via kdl-rs. Build/test always through the flake: `nix develop -c cargo …`.

**Spec:** `docs/superpowers/specs/2026-07-06-pointer-accel-config-design.md`

---

## Reference: verified libinput API (input crate 0.9.1, via `smithay::reexports::input`)

These exact signatures exist (verified against the vendored crate source):

```rust
Device::config_accel_is_available(&self) -> bool
Device::config_accel_set_speed(&mut self, speed: f64) -> Result<(), DeviceConfigError>
Device::config_accel_set_profile(&mut self, profile: AccelProfile) -> Result<(), DeviceConfigError>
Device::config_accel_profiles(&self) -> Vec<AccelProfile>   // supported profiles
Device::config_tap_finger_count(&self) -> u32               // 0 = no tap support = not a touchpad
Device::name(&self) -> &str
// input::AccelProfile is an enum { Flat, Adaptive }
```

---

### Task 1: Config surface — types, parsing, defaults, doc mirror

**Files:**
- Modify: `atlaswm/src/config.rs` (struct at ~333, `ScalarOverrides` at ~421, parser `input` arm at ~726, `DEFAULT_CONFIG` input block at ~55, tests module at ~2000)
- Modify: `docs/config-reference.md` (the verbatim ```kdl block — drift-guarded by `config_reference_doc_matches_default_config`)

- [ ] **Step 1: Write the failing tests**

Add to the `mod tests` block in `atlaswm/src/config.rs`, near the existing input-section tests (~line 2229):

```rust
    #[test]
    fn pointer_accel_defaults() {
        let c = Config::default();
        assert_eq!(c.mouse.accel_speed, 0.0);
        assert_eq!(c.mouse.accel_profile, AccelProfile::Adaptive);
        assert_eq!(c.touchpad.accel_speed, 0.0);
        assert_eq!(c.touchpad.accel_profile, AccelProfile::Adaptive);
    }

    #[test]
    fn pointer_accel_overrides() {
        let c = Config::parse(
            r#"input {
                mouse {
                    accel-speed -0.5
                    accel-profile "flat"
                }
            }"#,
        )
        .unwrap();
        assert_eq!(c.mouse.accel_speed, -0.5);
        assert_eq!(c.mouse.accel_profile, AccelProfile::Flat);
        // The untouched section keeps its defaults.
        assert_eq!(c.touchpad.accel_speed, 0.0);
        assert_eq!(c.touchpad.accel_profile, AccelProfile::Adaptive);
    }

    #[test]
    fn pointer_accel_speed_integer_is_valid() {
        // "accel-speed 1" is the valid speed 1.0, not a type error (same
        // integer fallback as zoom-steps / step-share).
        let c = Config::parse("input { touchpad { accel-speed 1 } }").unwrap();
        assert_eq!(c.touchpad.accel_speed, 1.0);
    }

    #[test]
    fn pointer_accel_rejects_bad_values() {
        // Speed out of libinput's normalized range.
        assert!(Config::parse("input { mouse { accel-speed 1.5 } }").is_err());
        assert!(Config::parse("input { mouse { accel-speed -2 } }").is_err());
        // Unknown profile string.
        assert!(Config::parse(r#"input { mouse { accel-profile "warp" } }"#).is_err());
        // Unknown key inside a pointer section (typo safety).
        assert!(Config::parse("input { mouse { tap-to-click #true } }").is_err());
        // Arity: extra argument.
        assert!(Config::parse("input { touchpad { accel-speed 0.1 0.2 } }").is_err());
        // A pointer section takes no value on the node itself.
        assert!(Config::parse(r#"input { mouse "x" { accel-speed 0.1 } }"#).is_err());
    }
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `nix develop -c cargo test -p atlaswm pointer_accel`
Expected: compile error — `Config` has no field `mouse`, no type `AccelProfile`/`PointerConfig`. (A compile failure of the new tests counts as the red step.)

- [ ] **Step 3: Add the types and `Config` fields**

In `atlaswm/src/config.rs`, above `pub struct Config` (~line 330):

```rust
/// libinput pointer acceleration profile — config-side mirror, mapped to the
/// libinput enum at the apply site (`backend/drm`) so parsing stays
/// backend-free and unit-testable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccelProfile {
    Adaptive,
    Flat,
}

/// Pointer acceleration for one device type (`input { mouse {} touchpad {} }`).
/// Defaults match libinput's own (speed 0.0, adaptive), so applying the
/// compiled-in defaults to a device is a behavioural no-op.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerConfig {
    /// libinput normalized speed: -1.0 (slowest) ..= 1.0 (fastest), 0.0 = default.
    pub accel_speed: f64,
    pub accel_profile: AccelProfile,
}
```

Inside `pub struct Config`, directly after `pub repeat_rate: i32,` (~line 337):

```rust
    /// Pointer acceleration per device type; DRM (real session) only — nested
    /// winit input arrives pre-accelerated from the host compositor.
    pub mouse: PointerConfig,
    pub touchpad: PointerConfig,
```

- [ ] **Step 4: Extend `ScalarOverrides` (fields, `empty`, `merged_with`, `resolve`)**

Four `Option` fields keep the existing key-level merge idiom, so a user file
overriding only `mouse { accel-speed }` still inherits the default profile.

In `struct ScalarOverrides`, after `repeat_rate: Option<i32>,` (~line 429):

```rust
    mouse_accel_speed: Option<f64>,
    mouse_accel_profile: Option<AccelProfile>,
    touchpad_accel_speed: Option<f64>,
    touchpad_accel_profile: Option<AccelProfile>,
```

In `fn empty()`, after `repeat_rate: None,`:

```rust
            mouse_accel_speed: None,
            mouse_accel_profile: None,
            touchpad_accel_speed: None,
            touchpad_accel_profile: None,
```

In `fn merged_with()`, after the `repeat_rate` line:

```rust
            mouse_accel_speed: other.mouse_accel_speed.or(self.mouse_accel_speed),
            mouse_accel_profile: other.mouse_accel_profile.or(self.mouse_accel_profile),
            touchpad_accel_speed: other.touchpad_accel_speed.or(self.touchpad_accel_speed),
            touchpad_accel_profile: other
                .touchpad_accel_profile
                .or(self.touchpad_accel_profile),
```

In `fn resolve()`, after the `repeat_rate` line:

```rust
            mouse: PointerConfig {
                accel_speed: self.mouse_accel_speed.unwrap_or(0.0),
                accel_profile: self.mouse_accel_profile.unwrap_or(AccelProfile::Adaptive),
            },
            touchpad: PointerConfig {
                accel_speed: self.touchpad_accel_speed.unwrap_or(0.0),
                accel_profile: self.touchpad_accel_profile.unwrap_or(AccelProfile::Adaptive),
            },
```

- [ ] **Step 5: Add the section parser and wire it into the `input` arm**

Add near the other parse helpers (e.g. below `no_entries`, ~line 680):

```rust
/// Parse a `mouse { … }` / `touchpad { … }` pointer section inside `input`.
/// Returns the (accel-speed, accel-profile) overrides present in the block;
/// keys absent from the block stay `None` so merge keeps earlier values.
fn parse_pointer_section(
    node: &kdl::KdlNode,
    label: &str,
) -> Result<(Option<f64>, Option<AccelProfile>), String> {
    no_entries(node, label)?;
    let children = node
        .children()
        .ok_or_else(|| format!("{label}: expected a children block"))?;
    let mut speed = None;
    let mut profile = None;
    for child in children.nodes() {
        match child.name().value() {
            "accel-speed" => {
                let key = format!("{label} accel-speed");
                let val = single_arg(child, &key)?;
                let s = val
                    .as_float()
                    // Integers fall back so "accel-speed 1" is the valid
                    // speed 1.0, not a type error.
                    .or_else(|| val.as_integer().map(|i| i as f64))
                    .ok_or_else(|| format!("{key}: expected a number, got {val:?}"))?;
                if !(-1.0..=1.0).contains(&s) {
                    return Err(format!(
                        "{key}: must be between -1.0 and 1.0 inclusive, got {s}"
                    ));
                }
                speed = Some(s);
            }
            "accel-profile" => {
                let key = format!("{label} accel-profile");
                let v = single_arg(child, &key)?
                    .as_string()
                    .ok_or_else(|| format!("{key}: expected a string value"))?;
                profile = Some(match v {
                    "adaptive" => AccelProfile::Adaptive,
                    "flat" => AccelProfile::Flat,
                    other => {
                        return Err(format!(
                            "{key}: unknown value {other:?}, expected adaptive/flat"
                        ))
                    }
                });
            }
            other => return Err(format!("{label}: unknown key {other:?}")),
        }
    }
    Ok((speed, profile))
}
```

Note: if `single_arg`'s signature takes `&str`, pass `&key`. Check the existing
definition (~line 640) and match it.

In the `"input"` node's child match (after the `"repeat-rate"` arm, ~line 763),
add:

```rust
                        "mouse" => {
                            let (speed, profile) =
                                parse_pointer_section(child, "input mouse")?;
                            if let Some(s) = speed {
                                scalars.mouse_accel_speed = Some(s);
                            }
                            if let Some(p) = profile {
                                scalars.mouse_accel_profile = Some(p);
                            }
                        }
                        "touchpad" => {
                            let (speed, profile) =
                                parse_pointer_section(child, "input touchpad")?;
                            if let Some(s) = speed {
                                scalars.touchpad_accel_speed = Some(s);
                            }
                            if let Some(p) = profile {
                                scalars.touchpad_accel_profile = Some(p);
                            }
                        }
```

- [ ] **Step 6: Add the sections to `DEFAULT_CONFIG`**

In the `DEFAULT_CONFIG` string (~line 55), inside the `input { … }` block,
after the `repeat-rate 25` line:

```kdl
    // Pointer acceleration, per device type (a touchpad is a pointer device
    // that supports tap-to-click; everything else counts as a mouse).
    // accel-speed is libinput's normalized -1.0 (slowest) .. 1.0 (fastest),
    // 0.0 = default. accel-profile is "adaptive" (speed-dependent, libinput's
    // default) or "flat" (constant — no acceleration curve). Real (DRM)
    // session only: nested input arrives pre-accelerated from the host.
    mouse {
        accel-speed 0.0
        accel-profile "adaptive"
    }
    touchpad {
        accel-speed 0.0
        accel-profile "adaptive"
    }
```

- [ ] **Step 7: Mirror the same lines into `docs/config-reference.md`**

The doc embeds `DEFAULT_CONFIG` verbatim in its first ```kdl block (asserted
byte-identical by `config_reference_doc_matches_default_config`). Insert the
exact same lines at the exact same spot (after `repeat-rate 25` inside
`input { … }`).

- [ ] **Step 8: Run the config tests, including the drift guard**

Run: `nix develop -c cargo test -p atlaswm config`
Expected: PASS, including `pointer_accel_*` and
`config_reference_doc_matches_default_config`. If the drift guard fails, the
doc block and `DEFAULT_CONFIG` differ — diff them and fix the doc.

- [ ] **Step 9: Commit**

```bash
git add atlaswm/src/config.rs docs/config-reference.md
git commit -m "feat(config): input { mouse {} touchpad {} } pointer accel sections"
```

---

### Task 2: DRM apply path — classify, apply, track

**Files:**
- Modify: `atlaswm/src/backend/drm/mod.rs` (import at line 62, `DrmBackend` struct at ~110, struct init at ~397, event closure at ~376, `track_keyboard_device` at ~943)

- [ ] **Step 1: Write the failing classification test**

At the bottom of `atlaswm/src/backend/drm/mod.rs` (no tests module exists yet
in this file — add one):

```rust
#[cfg(test)]
mod tests {
    use super::{pointer_kind, PointerKind};

    #[test]
    fn tap_capable_pointers_are_touchpads() {
        assert_eq!(pointer_kind(0), PointerKind::Mouse);
        assert_eq!(pointer_kind(2), PointerKind::Touchpad);
        assert_eq!(pointer_kind(5), PointerKind::Touchpad);
    }
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `nix develop -c cargo test -p atlaswm pointer_kind`
Expected: compile error — `pointer_kind` / `PointerKind` not defined.

- [ ] **Step 3: Add `PointerKind`, `pointer_kind`, `apply_pointer_config`**

Extend the import at line 62 to pull in the libinput profile enum (renamed to
avoid clashing with `crate::config::AccelProfile`):

```rust
use smithay::reexports::input::{
    AccelProfile as LibinputAccelProfile, Device, DeviceCapability, Led, Libinput,
};
```

Add near `track_keyboard_device` (~line 940):

```rust
/// Which `input {}` pointer section applies to a device. Classified once at
/// DeviceAdded. libinput doesn't label device types; the heuristic (same as
/// sway's) is that only touchpads support tap-to-click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Mouse,
    Touchpad,
}

/// The classification rule, kept pure so it's unit-testable: a pointer
/// device with a nonzero tap finger count is a touchpad.
fn pointer_kind(tap_finger_count: u32) -> PointerKind {
    if tap_finger_count > 0 {
        PointerKind::Touchpad
    } else {
        PointerKind::Mouse
    }
}

/// Push one pointer section's accel settings onto a libinput device. Every
/// call is guarded on device support — trackpoints and virtual devices
/// legitimately refuse — so an unsupported device is skipped with a debug
/// log, never an error.
pub(crate) fn apply_pointer_config(device: &mut Device, cfg: &crate::config::PointerConfig) {
    if !device.config_accel_is_available() {
        tracing::debug!("pointer {}: accel config unsupported, skipping", device.name());
        return;
    }
    if let Err(e) = device.config_accel_set_speed(cfg.accel_speed) {
        tracing::debug!("pointer {}: accel-speed rejected: {e:?}", device.name());
    }
    let profile = match cfg.accel_profile {
        crate::config::AccelProfile::Adaptive => LibinputAccelProfile::Adaptive,
        crate::config::AccelProfile::Flat => LibinputAccelProfile::Flat,
    };
    if device.config_accel_profiles().contains(&profile) {
        if let Err(e) = device.config_accel_set_profile(profile) {
            tracing::debug!("pointer {}: accel-profile rejected: {e:?}", device.name());
        }
    } else {
        tracing::debug!(
            "pointer {}: profile {profile:?} unsupported, skipping",
            device.name()
        );
    }
}
```

- [ ] **Step 4: Run the classification test to verify it passes**

Run: `nix develop -c cargo test -p atlaswm pointer_kind`
Expected: PASS.

- [ ] **Step 5: Track pointers on the backend and apply at DeviceAdded**

Add to `pub struct DrmBackend` after the `keyboards` field (~line 131):

```rust
    /// Pointer libinput devices + their mouse/touchpad classification,
    /// tracked on DeviceAdded/Removed so a live config reload can re-apply
    /// the `input { mouse {} touchpad {} }` accel settings (a libinput
    /// context cannot enumerate its devices after the fact).
    pub pointers: Vec<(Device, PointerKind)>,
```

Add to the `DrmBackend { … }` initializer (~line 397), after
`keyboards: Vec::new(),`:

```rust
        pointers: Vec::new(),
```

Replace the whole `track_keyboard_device` function (~line 943) with (renamed —
it now tracks both device classes; a combo device with both capabilities lands
on both lists):

```rust
/// Track libinput devices on DeviceAdded/Removed. Keyboards are kept so the
/// LED state (Num/Caps/Scroll Lock) can be pushed to them via `led_update`
/// when smithay's `led_state_changed` fires — a real session owns the
/// physical keyboard, so the compositor (not the host) must drive its LEDs;
/// a newly-added keyboard immediately gets the current LED state so it
/// lights correctly on hotplug. Pointers are classified (mouse vs touchpad)
/// and kept so the `input { mouse {} touchpad {} }` accel settings apply on
/// add and re-apply on live config reload.
fn track_input_device(state: &mut AtlasState, event: &InputEvent<LibinputInputBackend>) {
    match event {
        InputEvent::DeviceAdded { device } => {
            let leds = state.seat.get_keyboard().map(|k| led_flags(k.led_state()));
            // Copy the two pointer sections out before borrowing the backend.
            let (mouse_cfg, touchpad_cfg) = (state.config.mouse, state.config.touchpad);
            let Some(crate::backend::Backend::Drm(drm)) = state.backend.as_mut() else {
                return;
            };
            if device.has_capability(DeviceCapability::Keyboard) {
                let mut device = device.clone();
                if let Some(leds) = leds {
                    device.led_update(leds);
                }
                drm.keyboards.push(device);
            }
            if device.has_capability(DeviceCapability::Pointer) {
                let mut device = device.clone();
                let kind = pointer_kind(device.config_tap_finger_count());
                tracing::debug!("pointer added: {} classified as {kind:?}", device.name());
                let cfg = match kind {
                    PointerKind::Mouse => mouse_cfg,
                    PointerKind::Touchpad => touchpad_cfg,
                };
                apply_pointer_config(&mut device, &cfg);
                drm.pointers.push((device, kind));
            }
        }
        InputEvent::DeviceRemoved { device } => {
            if let Some(crate::backend::Backend::Drm(drm)) = state.backend.as_mut() {
                drm.keyboards.retain(|d| d != device);
                drm.pointers.retain(|(d, _)| d != device);
            }
        }
        _ => {}
    }
}
```

Update the callsite in the libinput event closure (~line 377):

```rust
            track_input_device(data, &event);
```

Behaviour note (intentional): the old code matched `DeviceAdded` only when the
device had the Keyboard capability; the new code enters on every `DeviceAdded`
and branches per capability. `DeviceRemoved` handling is unchanged in effect
(retain on a list the device was never pushed to is a no-op).

- [ ] **Step 6: Build and run the crate tests**

Run: `nix develop -c cargo check && nix develop -c cargo test -p atlaswm`
Expected: clean check, all tests PASS. If `config_tap_finger_count()` type
mismatches (`u32` vs `i32`), trust the compiler and adjust `pointer_kind`'s
parameter type + tests to match — the vendored input-0.9.1 source says `u32`.

- [ ] **Step 7: Commit**

```bash
git add atlaswm/src/backend/drm/mod.rs
git commit -m "feat(drm): classify + track pointer devices, apply accel config on add"
```

---

### Task 3: Live reload — re-apply on config change

**Files:**
- Modify: `atlaswm/src/state.rs` (`apply_config` at ~3152)

- [ ] **Step 1: Add the change detection and re-apply step**

In `apply_config`, next to the existing `repeat_changed` computation (BEFORE
`self.config = new;` — `new` is moved there):

```rust
        let pointer_changed =
            new.mouse != self.config.mouse || new.touchpad != self.config.touchpad;
```

After the `if repeat_changed { … }` block (~line 3208), add (symmetrical with
the keyboard repeat re-apply; the copies avoid borrowing `self.config` across
the `self.backend.as_mut()` borrow):

```rust
        if pointer_changed {
            let (mouse_cfg, touchpad_cfg) = (self.config.mouse, self.config.touchpad);
            if let Some(crate::backend::Backend::Drm(drm)) = self.backend.as_mut() {
                for (device, kind) in drm.pointers.iter_mut() {
                    let cfg = match kind {
                        crate::backend::drm::PointerKind::Mouse => mouse_cfg,
                        crate::backend::drm::PointerKind::Touchpad => touchpad_cfg,
                    };
                    crate::backend::drm::apply_pointer_config(device, &cfg);
                }
            }
        }
```

(Winit sessions have `Backend::Winit`, so the `if let` makes this a clean
no-op nested — exactly the spec's requirement.)

- [ ] **Step 2: Build and test**

Run: `nix develop -c cargo check && nix develop -c cargo test -p atlaswm`
Expected: clean check, all tests PASS.

- [ ] **Step 3: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "feat(config): re-apply pointer accel to live devices on reload"
```

---

### Task 4: Full verification

**Files:** none (verification only)

- [ ] **Step 1: Workspace tests**

Run: `nix develop -c cargo test --workspace`
Expected: all green (392+ tests as of master b65b0e7, plus the new ones).

- [ ] **Step 2: Clippy**

Run: `nix develop -c cargo clippy --workspace`
Expected: no new warnings. Fix any introduced by this change (typical
candidates: `needless_borrow` on `&cfg`, `match` on `&PointerKind` needing
`*kind`).

- [ ] **Step 3: Nested sanity check (optional if no display available)**

Run the winit backend nested under the user's session and confirm the config
(with the new default sections) loads without error and input behaves
unchanged. If no display is available to the executing agent, skip — the
winit no-op is by construction and the parse is unit-covered.

- [ ] **Step 4: Commit any fixups**

```bash
git add -A && git commit -m "chore: clippy/test fixups for pointer accel config"
```

(Skip if nothing changed.)

---

## Validation & documentation (post-plan, user-driven)

Per the project's `validate-via-daily-use` convention: the real acceptance is
the user setting `mouse { accel-profile "flat" }` (and e.g. `accel-speed -0.5`)
on the DRM session and feeling the difference, including after a live reload.
**Do not** add the `docs/history.md` entry yet — history entries are held until
daily-use validation passes (see the memory conventions). CLAUDE.md's frontier
section likewise waits.
