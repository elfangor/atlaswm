//! Touchpad gestures (FUNC-09): which multi-finger swipes and pinches the
//! compositor keeps, and what they do. Pure; the input path feeds libinput
//! gesture events through it and applies the result to the viewport.
//!
//! Defaults (owner decision 2026-12-04): 3-finger swipe pans the canvas 1:1,
//! 4-finger swipe left/right switches plane and up/down toggles the
//! overview, 3-finger pinch zooms around the pointer. Two fingers always
//! belong to the client (scroll, pinch-zoom in Firefox, …), as does any
//! gesture the config doesn't claim.

/// Finger counts per gesture (`gestures { … }`); 0 disables that gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GestureConfig {
    pub pan_fingers: u32,
    pub switch_fingers: u32,
    pub zoom_fingers: u32,
}

impl Default for GestureConfig {
    fn default() -> Self {
        GestureConfig { pan_fingers: 3, switch_fingers: 4, zoom_fingers: 3 }
    }
}

/// What an in-progress gesture is doing, decided when it begins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GestureMode {
    /// Pan the viewport by each update's delta (content follows fingers).
    Pan,
    /// Accumulate the swipe; decide plane/overview on release.
    Switch { dx: f64, dy: f64 },
    /// Zoom: `start` is the zoom when the pinch began (updates carry a
    /// cumulative scale).
    Zoom { start: f32 },
    /// Not ours: forward to the client under the pointer.
    Forward,
}

/// Classify a swipe by its finger count.
pub fn classify_swipe(fingers: u32, cfg: GestureConfig) -> GestureMode {
    if fingers < 3 {
        GestureMode::Forward
    } else if fingers == cfg.pan_fingers {
        GestureMode::Pan
    } else if fingers == cfg.switch_fingers {
        GestureMode::Switch { dx: 0.0, dy: 0.0 }
    } else {
        GestureMode::Forward
    }
}

/// Classify a pinch by its finger count. `zoom` is the current zoom.
pub fn classify_pinch(fingers: u32, cfg: GestureConfig, zoom: f32) -> GestureMode {
    if fingers >= 3 && fingers == cfg.zoom_fingers {
        GestureMode::Zoom { start: zoom }
    } else {
        GestureMode::Forward
    }
}

/// A touchscreen gesture atlaswm keeps, picked by how many fingers are down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TouchKind {
    /// Direct manipulation: the canvas follows the fingers (`pan`) and/or
    /// zooms with their spread (`zoom`).
    Manipulate { pan: bool, zoom: bool },
    /// Accumulate the swipe; decide plane/overview when the fingers lift.
    Switch { dx: f64, dy: f64 },
}

/// Which touchscreen gesture `fingers` down make, with the touchpad's
/// counts. None: the touch stays with the app (one or two fingers always,
/// and any count the config doesn't claim). A touchscreen can't tell a
/// swipe from a pan, so a count shared by both pans, as on the touchpad.
pub fn classify_touch(fingers: usize, cfg: GestureConfig) -> Option<TouchKind> {
    if fingers < 3 {
        return None;
    }
    let claims = |count: u32| count != 0 && count as usize == fingers;
    let (pan, zoom) = (claims(cfg.pan_fingers), claims(cfg.zoom_fingers));
    if pan || zoom {
        Some(TouchKind::Manipulate { pan, zoom })
    } else if claims(cfg.switch_fingers) {
        Some(TouchKind::Switch { dx: 0.0, dy: 0.0 })
    } else {
        None
    }
}

/// What a finished switch swipe does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchOutcome {
    PlaneNext,
    PlanePrev,
    OverviewOn,
    OverviewOff,
    /// Too short, or cancelled: nothing.
    Nothing,
}

/// The swipe must travel this far (touchpad units ≈ px) to count.
pub const SWITCH_THRESHOLD: f64 = 100.0;

/// Decide a switch swipe from its accumulated delta. Swiping left brings the
/// next plane in from the right (like scrolling content); up opens the
/// overview, down closes it.
pub fn switch_outcome(dx: f64, dy: f64, cancelled: bool) -> SwitchOutcome {
    if cancelled || dx.abs().max(dy.abs()) < SWITCH_THRESHOLD {
        return SwitchOutcome::Nothing;
    }
    match (dx.abs() >= dy.abs(), dx < 0.0, dy < 0.0) {
        (true, true, _) => SwitchOutcome::PlaneNext,
        (true, false, _) => SwitchOutcome::PlanePrev,
        (false, _, true) => SwitchOutcome::OverviewOn,
        (false, _, false) => SwitchOutcome::OverviewOff,
    }
}

/// Continuous zoom for Mod + touchpad scroll (BUG-33: each scroll event used
/// to step the whole zoom ladder). Scrolling down (positive) zooms out.
pub fn smooth_zoom(current: f32, scroll: f64) -> f32 {
    /// Zoom change per scroll unit (exponential, so in and out are symmetric).
    const RATE: f64 = 0.004;
    ((current as f64) * (-scroll * RATE).exp()).clamp(0.01, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipes_are_claimed_by_finger_count() {
        let cfg = GestureConfig::default();
        assert_eq!(classify_swipe(3, cfg), GestureMode::Pan);
        assert_eq!(classify_swipe(4, cfg), GestureMode::Switch { dx: 0.0, dy: 0.0 });
        assert_eq!(classify_swipe(2, cfg), GestureMode::Forward); // two fingers: the client's
        assert_eq!(classify_swipe(5, cfg), GestureMode::Forward);
    }

    #[test]
    fn pinches_zoom_only_with_the_zoom_finger_count() {
        let cfg = GestureConfig::default();
        assert_eq!(classify_pinch(3, cfg, 0.5), GestureMode::Zoom { start: 0.5 });
        assert_eq!(classify_pinch(2, cfg, 0.5), GestureMode::Forward); // Firefox pinch
        assert_eq!(classify_pinch(4, cfg, 0.5), GestureMode::Forward);
    }

    #[test]
    fn on_a_touchscreen_one_or_two_fingers_belong_to_the_app() {
        let cfg = GestureConfig::default();
        assert_eq!(classify_touch(1, cfg), None);
        assert_eq!(classify_touch(2, cfg), None); // pinch-zoom in Firefox
    }

    #[test]
    fn touchscreen_gestures_use_the_touchpad_finger_counts() {
        let cfg = GestureConfig::default();
        assert_eq!(classify_touch(3, cfg), Some(TouchKind::Manipulate { pan: true, zoom: true }));
        assert_eq!(classify_touch(4, cfg), Some(TouchKind::Switch { dx: 0.0, dy: 0.0 }));
        assert_eq!(classify_touch(5, cfg), None, "a count nobody claims");
    }

    #[test]
    fn a_touch_count_shared_by_pan_and_switch_pans() {
        // A touchscreen can't tell a swipe from a pan: the touchpad's order
        // (pan before switch) decides.
        let cfg = GestureConfig { pan_fingers: 3, switch_fingers: 3, zoom_fingers: 0 };
        assert_eq!(classify_touch(3, cfg), Some(TouchKind::Manipulate { pan: true, zoom: false }));
    }

    #[test]
    fn zero_disables_a_touch_gesture_and_two_is_never_taken() {
        let cfg = GestureConfig { pan_fingers: 0, switch_fingers: 4, zoom_fingers: 3 };
        assert_eq!(classify_touch(3, cfg), Some(TouchKind::Manipulate { pan: false, zoom: true }));
        let off = GestureConfig { pan_fingers: 0, switch_fingers: 0, zoom_fingers: 0 };
        assert_eq!(classify_touch(3, off), None);
        assert_eq!(classify_touch(4, off), None);
        let two = GestureConfig { pan_fingers: 2, switch_fingers: 2, zoom_fingers: 2 };
        assert_eq!(classify_touch(2, two), None);
    }

    #[test]
    fn zero_disables_a_gesture_and_two_fingers_stay_with_the_client() {
        let cfg = GestureConfig { pan_fingers: 0, switch_fingers: 4, zoom_fingers: 0 };
        assert_eq!(classify_swipe(3, cfg), GestureMode::Forward);
        assert_eq!(classify_pinch(3, cfg, 1.0), GestureMode::Forward);
        // even if configured to 2, two-finger gestures are never taken
        let cfg = GestureConfig { pan_fingers: 2, switch_fingers: 2, zoom_fingers: 2 };
        assert_eq!(classify_swipe(2, cfg), GestureMode::Forward);
        assert_eq!(classify_pinch(2, cfg, 1.0), GestureMode::Forward);
    }

    #[test]
    fn switch_swipes_decide_on_release() {
        assert_eq!(switch_outcome(-150.0, 10.0, false), SwitchOutcome::PlaneNext);
        assert_eq!(switch_outcome(150.0, -10.0, false), SwitchOutcome::PlanePrev);
        assert_eq!(switch_outcome(5.0, -150.0, false), SwitchOutcome::OverviewOn);
        assert_eq!(switch_outcome(5.0, 150.0, false), SwitchOutcome::OverviewOff);
        assert_eq!(switch_outcome(-50.0, 20.0, false), SwitchOutcome::Nothing); // too short
        assert_eq!(switch_outcome(-150.0, 0.0, true), SwitchOutcome::Nothing); // cancelled
    }

    #[test]
    fn smooth_zoom_is_continuous_and_clamped() {
        let out = smooth_zoom(1.0, 10.0);
        assert!(out < 1.0 && out > 0.9, "a little scroll zooms out a little: {out}");
        let back = smooth_zoom(out, -10.0);
        assert!((back - 1.0).abs() < 1e-4, "symmetric: {back}");
        assert_eq!(smooth_zoom(1.0, -500.0), 1.0); // never past 100%
        assert!(smooth_zoom(0.02, 5000.0) >= 0.01);
    }
}
