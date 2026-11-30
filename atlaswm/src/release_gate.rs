//! Explicit-sync release gating: the pure "hold this until those GPU fences are
//! reached" queue.
//!
//! smithay signals a buffer's `linux-drm-syncobj` release point (and sends
//! `wl_buffer.release`) when the LAST clone of its renderer `Buffer` is dropped.
//! By default that is the commit that replaces the buffer — before our GPU
//! render that sampled it has finished, so the client reuses the buffer mid-read
//! (Discord native-Wayland flicker). `handlers::syncobj` therefore parks a clone
//! of each replaced explicit-sync `Buffer` here, gated on the render fences that
//! may still be sampling it; dropping it is what releases it. The surrounding
//! Smithay glue lives in `handlers::syncobj`; this is the testable gate.

/// A GPU fence that can be polled for completion.
pub trait Reached {
    fn is_reached(&self) -> bool;
}

impl Reached for smithay::backend::renderer::sync::SyncPoint {
    fn is_reached(&self) -> bool {
        smithay::backend::renderer::sync::SyncPoint::is_reached(self)
    }
}

/// Items held until all of their fences are reached; an item is released by
/// being DROPPED.
pub struct ReleaseGate<T, F> {
    held: Vec<(T, Vec<F>)>,
}

impl<T, F: Reached> ReleaseGate<T, F> {
    pub fn new() -> Self {
        Self { held: Vec::new() }
    }

    /// Release `item` once every fence in `fences` is reached — immediately if
    /// they all already are (or there are none).
    pub fn hold_until(&mut self, item: T, mut fences: Vec<F>) {
        fences.retain(|f| !f.is_reached());
        if !fences.is_empty() {
            self.held.push((item, fences));
        } // else: `item` drops here → released now
    }

    /// Release every held item whose fences have all been reached. Called on
    /// every vblank and before every render, so each item is eventually
    /// released once the GPU completes (no per-fence event source needed).
    pub fn drain(&mut self) {
        self.held.retain(|(_, fences)| !fences.iter().all(Reached::is_reached));
    }

    /// Number of items still held.
    pub fn len(&self) -> usize {
        self.held.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// Fake fence: reached when its shared flag is set.
    #[derive(Clone)]
    struct Fence(Rc<Cell<bool>>);
    impl Fence {
        fn new(reached: bool) -> Self {
            Fence(Rc::new(Cell::new(reached)))
        }
        fn reach(&self) {
            self.0.set(true);
        }
    }
    impl Reached for Fence {
        fn is_reached(&self) -> bool {
            self.0.get()
        }
    }

    /// Stand-in for smithay's `Buffer`: counts its drops (= releases).
    struct Item(Rc<Cell<u32>>);
    impl Drop for Item {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    fn item() -> (Item, Rc<Cell<u32>>) {
        let released = Rc::new(Cell::new(0));
        (Item(released.clone()), released)
    }

    #[test]
    fn released_at_once_when_no_render_is_pending() {
        let mut gate = ReleaseGate::<Item, Fence>::new();
        let (it, released) = item();
        gate.hold_until(it, vec![]);
        assert_eq!(released.get(), 1);
        assert_eq!(gate.len(), 0);
    }

    #[test]
    fn released_at_once_when_every_fence_already_reached() {
        let mut gate = ReleaseGate::new();
        let (it, released) = item();
        gate.hold_until(it, vec![Fence::new(true), Fence::new(true)]);
        assert_eq!(released.get(), 1);
    }

    #[test]
    fn held_until_the_sampling_render_finishes() {
        // The Discord bug: the buffer must NOT be released while the render
        // that samples it is still running on the GPU.
        let mut gate = ReleaseGate::new();
        let render = Fence::new(false);
        let (it, released) = item();
        gate.hold_until(it, vec![render.clone()]);
        assert_eq!(released.get(), 0, "released before the render finished");
        gate.drain();
        assert_eq!(released.get(), 0, "drain released an unfinished read");
        render.reach();
        gate.drain();
        assert_eq!(released.get(), 1);
        assert_eq!(gate.len(), 0);
    }

    #[test]
    fn waits_for_every_output_render() {
        let mut gate = ReleaseGate::new();
        let (dp1, dp3) = (Fence::new(false), Fence::new(false));
        let (it, released) = item();
        gate.hold_until(it, vec![dp1.clone(), dp3.clone()]);
        dp1.reach();
        gate.drain();
        assert_eq!(released.get(), 0, "one output's render still sampling");
        dp3.reach();
        gate.drain();
        assert_eq!(released.get(), 1);
    }

    #[test]
    fn drain_releases_only_the_ready_items() {
        let mut gate = ReleaseGate::new();
        let (old, new) = (Fence::new(false), Fence::new(false));
        let (a, a_rel) = item();
        let (b, b_rel) = item();
        gate.hold_until(a, vec![old.clone()]);
        gate.hold_until(b, vec![new.clone()]);
        old.reach();
        gate.drain();
        assert_eq!((a_rel.get(), b_rel.get()), (1, 0));
        assert_eq!(gate.len(), 1);
        new.reach();
        gate.drain();
        assert_eq!(b_rel.get(), 1);
        assert_eq!(gate.len(), 0);
    }
}
