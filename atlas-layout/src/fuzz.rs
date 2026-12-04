//! Op-sequence property test for [`Layout`] (TECH-02). Random sequences of
//! public-API calls run against two planes (so cross-plane moves are
//! covered). After every op the harness runs `check_invariants` on each
//! plane the op touched, and compares it with a shell-side model of which
//! windows live where. It also checks a few per-op postconditions, such as
//! `set_focus(x)` focusing `x`.
//!
//! The generator is a small xorshift, so there are no dependencies. Ops are
//! plain data drawn before the run, so a failure prints a shrunk op list
//! that pastes straight into [`replay`] as a regression test.

use std::collections::BTreeSet;

use crate::geometry::{Point, Rect, Size};
use crate::invariants::KnownBugs;
use crate::layout::{Dir, Layout, WindowId};
use crate::resize::{Axis, SeamGrab, MIN_FLOAT_PX};

/// xorshift64: deterministic, dependency-free, plenty for picking ops.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1) // never 0
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + self.below((hi - lo + 1) as usize) as i32
    }
    fn flip(&mut self) -> bool {
        self.next() & 1 == 1
    }
}

/// Positive ratios, as the shell's `parse_ratio` guarantees (it accepts
/// any finite ratio > 0, so tiny ones are fair game).
const RATIOS: [f32; 8] = [0.01, 0.05, 0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0, 1.0, 1.5];
/// Usable output areas (some with a bar taken off, one portrait).
const SIZES: [Size; 5] = [
    Size { w: 1280, h: 720 },
    Size { w: 1920, h: 1050 },
    Size { w: 2560, h: 1410 },
    Size { w: 3840, h: 2160 },
    Size { w: 1080, h: 1890 },
];
const DIRS: [Dir; 4] = [Dir::Left, Dir::Right, Dir::Up, Dir::Down];
/// Opening ops are skipped on a plane holding this many windows. Deep trees
/// need few windows, and small layouts keep the sweep under ~1 s in debug.
const MAX_WINDOWS: usize = 12;

/// One public-API call, or a short sequence the shell performs as one
/// action. `usize` fields pick a live window on the current plane (mod
/// count), so ops stay meaningful when a shrinker deletes earlier ones.
#[derive(Debug, Clone, Copy)]
enum Op {
    Insert,
    Below,
    Split(bool),
    /// The shell's open-as-tab placement (`state.rs` `Placement::Tab`).
    OpenAsTab,
    InsertFloat(Rect),
    AddGroup(Point),
    /// A window moved in from elsewhere (`adopt_window`, or `add_float`
    /// as summon does) with an id this layout never minted.
    Adopt {
        float: bool,
    },
    Remove(usize),
    RemoveUnknown,
    SetFocus(usize),
    FocusDir(Dir),
    FocusRowEdge(bool),
    GroupNext(bool),
    TabCycle(bool),
    Move(Dir),
    Eject(Dir),
    ToggleTabbed,
    ToggleFloating,
    Resize(Axis, bool),
    ResizeRow(bool),
    CycleWidth(bool),
    WidthRatio(f32),
    WidthRatios,
    HeightRatio(f32),
    HeightRatios,
    /// Mouse-down on a window quadrant: (left half, top half).
    SeamGrab {
        window: usize,
        at: (bool, bool),
    },
    /// Drag the held seams; may run long after the grab, like a window
    /// closing mid-drag.
    SeamDrag(i32, i32),
    FloatRect(Rect),
    RefSize(Size),
    /// Move a window to the other plane (`move_window_to_plane`, or
    /// `move_focused_to_plane` when it follows).
    ToPlane {
        window: usize,
        follow: bool,
    },
    /// `relocate_focused_group_to` the other plane.
    GroupToPlane,
    SwitchPlane,
}

impl Op {
    /// Draw an op from the slots enabled in `mask` (bit k = slot k).
    fn random(rng: &mut Rng, mask: u64) -> Op {
        let float_rect = |rng: &mut Rng| {
            let (x, y) = (rng.range(-2000, 4000), rng.range(-2000, 3000));
            Rect::new(x, y, rng.range(MIN_FLOAT_PX, 1600), rng.range(MIN_FLOAT_PX, 1200))
        };
        let slot = loop {
            let k = rng.below(56);
            if mask & (1 << k) != 0 {
                break k;
            }
        };
        // Weighted toward the ops that shape trees (split, focus, move,
        // eject, tabs): the nested-container code is where bugs live.
        match slot {
            0..=2 => Op::Insert,
            3..=5 => Op::Below,
            6..=10 => Op::Split(rng.flip()),
            11 => Op::OpenAsTab,
            12 => Op::InsertFloat(float_rect(rng)),
            13 => Op::AddGroup(Point { x: rng.range(-3, 6) * 1000, y: rng.range(-3, 6) * 1000 }),
            14 => Op::Adopt { float: rng.flip() },
            15..=20 => Op::Remove(rng.below(64)),
            21 => Op::RemoveUnknown,
            22..=23 => Op::SetFocus(rng.below(64)),
            24..=28 => Op::FocusDir(DIRS[rng.below(4)]),
            29 => Op::FocusRowEdge(rng.flip()),
            30 => Op::GroupNext(rng.flip()),
            31 => Op::TabCycle(rng.flip()),
            32..=35 => Op::Move(DIRS[rng.below(4)]),
            36..=38 => Op::Eject(DIRS[rng.below(4)]),
            39..=40 => Op::ToggleTabbed,
            41 => Op::ToggleFloating,
            42..=43 => Op::Resize(if rng.flip() { Axis::X } else { Axis::Y }, rng.flip()),
            44 => Op::ResizeRow(rng.flip()),
            45 => match rng.below(3) {
                0 => Op::CycleWidth(rng.flip()),
                1 => Op::WidthRatio(RATIOS[rng.below(RATIOS.len())]),
                _ => Op::WidthRatios,
            },
            46 => match rng.below(2) {
                0 => Op::HeightRatio(RATIOS[rng.below(RATIOS.len())]),
                _ => Op::HeightRatios,
            },
            47 => Op::SeamGrab { window: rng.below(64), at: (rng.flip(), rng.flip()) },
            48..=49 => Op::SeamDrag(rng.range(-400, 400), rng.range(-400, 400)),
            50 => Op::FloatRect(float_rect(rng)),
            51 => Op::RefSize(SIZES[rng.below(SIZES.len())]),
            52 => Op::ToPlane { window: rng.below(64), follow: rng.flip() },
            53 => Op::GroupToPlane,
            _ => Op::SwitchPlane,
        }
    }
}

/// `n` ops for `seed`. Swarm testing: each seed draws from a random half of
/// the op slots, so some seeds never remove or never open columns. That
/// reaches deep trees a uniform mix almost never builds.
fn gen_ops(seed: u64, n: usize) -> Vec<Op> {
    let mut rng = Rng::new(seed);
    let mask = rng.next() | 1; // slot 0 (Insert) always on, so windows exist
    (0..n).map(|_| Op::random(&mut rng, mask)).collect()
}

/// Which open bugs a run tolerates. The sweep tolerates all of them; each
/// bug's `#[ignore]`d regression test turns its own flag off.
#[derive(Debug, Clone, Copy)]
struct Known {
    invariants: KnownBugs,
    /// BUG-24: `set_focus` ignores a window in an inactive group.
    bug24: bool,
    /// BUG-40: a re-tiled float ignores the active group's origin.
    bug40: bool,
}

const OPEN: Known = Known { invariants: KnownBugs::OPEN, bug24: true, bug40: true };

/// The planes plus the shell's view of them.
struct World {
    planes: [Layout; 2],
    /// Which windows the shell believes live on each plane.
    live: [BTreeSet<WindowId>; 2],
    cur: usize,
    next_foreign: u64,
    grab: Option<SeamGrab>,
    known: Known,
}

/// The `k`-th live window (mod count), if any.
fn pick(set: &BTreeSet<WindowId>, k: usize) -> Option<WindowId> {
    set.iter().nth(k.checked_rem(set.len())?).copied()
}

/// Record a new window on `plane`; its id must be globally fresh.
fn born(live: &mut [BTreeSet<WindowId>; 2], plane: usize, id: WindowId) -> Result<(), String> {
    if live.iter().any(|s| s.contains(&id)) {
        return Err(format!("new window {} reuses a live id", id.raw()));
    }
    live[plane].insert(id);
    Ok(())
}

/// Whether `p` lies on a row of the active group: within the row's height,
/// between its first column's left edge and its last column's right edge.
fn on_active_row(l: &Layout, p: Point) -> bool {
    let mut y = l.active_origin.y;
    l.rows.iter().any(|row| {
        let x = l.active_origin.x + row.x_offset;
        let w: i32 = row.columns.iter().map(|col| col.width).sum();
        let hit = (y..y + row.height).contains(&p.y) && (x..x + w).contains(&p.x);
        y += row.height;
        hit
    })
}

/// Every window id a layout holds (active group, inactive groups, floats),
/// sorted.
fn all_window_ids(l: &Layout) -> Vec<WindowId> {
    let mut ids: Vec<WindowId> = std::iter::once(&l.rows)
        .chain(l.others.iter().map(|g| &g.rows))
        .flatten()
        .flat_map(|row| &row.columns)
        .flat_map(|col| &col.cells)
        .flat_map(|cell| cell.node.windows())
        .chain(l.floating.iter().map(|(id, _)| *id))
        .collect();
    ids.sort_unstable();
    ids
}

impl World {
    fn new(known: Known) -> Self {
        let size = SIZES[0];
        World {
            // disjoint id bases, as the shell gives each plane
            planes: [Layout::with_id_base(size, 0), Layout::with_id_base(size, 1 << 32)],
            live: [BTreeSet::new(), BTreeSet::new()],
            cur: 0,
            next_foreign: 1 << 40,
            grab: None,
            known,
        }
    }

    /// Apply one op and check its postconditions.
    fn apply(&mut self, op: Op) -> Result<(), String> {
        let World { planes, live, cur, next_foreign, grab, known } = self;
        let (c, o) = (*cur, 1 - *cur);
        let l = &mut planes[c];
        let before = l.focused();
        let opens = matches!(
            op,
            Op::Insert
                | Op::Below
                | Op::Split(_)
                | Op::OpenAsTab
                | Op::InsertFloat(_)
                | Op::AddGroup(_)
                | Op::Adopt { .. }
        );
        if opens && live[c].len() >= MAX_WINDOWS {
            return Ok(()); // keep checks cheap; depth needs few windows
        }
        match op {
            Op::Insert => born(live, c, l.insert_window())?,
            Op::Below => born(live, c, l.insert_window_below())?,
            Op::Split(h) => born(live, c, l.split_spawn(h))?,
            Op::OpenAsTab => {
                let was_tabbed = l.focused_is_tabbed();
                let id = l.insert_window_below();
                if !was_tabbed {
                    l.toggle_tabbed();
                }
                born(live, c, id)?;
            }
            Op::InsertFloat(rect) => born(live, c, l.insert_float(rect))?,
            Op::AddGroup(origin) => born(live, c, l.add_group(origin))?,
            Op::Adopt { float } => {
                let id = WindowId::from_raw(*next_foreign);
                *next_foreign += 1;
                if float {
                    l.add_float(id, Rect::new(100, 100, 640, 480));
                } else {
                    l.adopt_window(id);
                }
                born(live, c, id)?;
                if l.focused() != Some(id) {
                    return Err(format!("adopted window {} is not focused", id.raw()));
                }
            }
            Op::Remove(k) => {
                let Some(x) = pick(&live[c], k) else { return Ok(()) };
                // BUG-42 (b): closing the active group's last tiled window
                // promotes the next group, whose focus overwrites a float's.
                let bug42b = known.invariants.bug42
                    && before.is_some_and(|f| l.is_floating(f))
                    && l.active_group_window_ids() == [x];
                l.remove_window(x);
                live[c].remove(&x);
                if before.is_some() && before != Some(x) && l.focused() != before && !bug42b {
                    return Err(format!(
                        "removing unfocused window {} moved focus {before:?} -> {:?}",
                        x.raw(),
                        l.focused()
                    ));
                }
            }
            Op::RemoveUnknown => {
                l.remove_window(WindowId::from_raw(u64::MAX));
                if l.focused() != before {
                    return Err("removing an unknown id changed focus".into());
                }
            }
            Op::SetFocus(k) => {
                let Some(x) = pick(&live[c], k) else { return Ok(()) };
                // BUG-24: set_focus only searches the active group.
                let bug24 = known.bug24 && !l.is_floating(x) && l.find(x).is_none();
                l.set_focus(x);
                if l.focused() != Some(x) && !bug24 {
                    return Err(format!("set_focus({}) left focus at {:?}", x.raw(), l.focused()));
                }
            }
            Op::FocusDir(d) => l.focus_dir(d),
            Op::FocusRowEdge(first) if first => l.focus_row_first(),
            Op::FocusRowEdge(_) => l.focus_row_last(),
            Op::GroupNext(fwd) => l.group_next(fwd),
            Op::TabCycle(fwd) => l.tab_cycle(fwd),
            Op::Move(d) | Op::Eject(d) => {
                if matches!(op, Op::Move(_)) {
                    l.move_window_dir(d);
                } else {
                    l.eject_dir(d);
                }
                if l.focused() != before {
                    return Err(format!("{op:?} moved focus {before:?} -> {:?}", l.focused()));
                }
            }
            Op::ToggleTabbed => l.toggle_tabbed(),
            Op::ToggleFloating => {
                let was_floating = before.is_some_and(|f| l.is_floating(f));
                // A float re-tiles "at its plane position": centred on an
                // active row, it lands in that row, at or left of the centre.
                let centre = before
                    .and_then(|f| l.float_rect(f))
                    .map(|r| Point { x: r.x + r.w / 2, y: r.y + r.h / 2 });
                let aimed = centre.filter(|p| on_active_row(l, *p));
                l.toggle_floating();
                if let Some(f) = before {
                    if l.focused() != before || l.is_floating(f) == was_floating {
                        return Err(format!("toggle_floating didn't flip {} in place", f.raw()));
                    }
                }
                // BUG-40: the re-tile scan ignores `active_origin`.
                if let (Some(f), Some(p), false) = (before, aimed, known.bug40) {
                    let r = l.rect_of(f).unwrap_or(Rect::new(0, 0, 0, 0));
                    if !(r.x <= p.x && r.y <= p.y && p.y < r.bottom()) {
                        return Err(format!(
                            "float {} centred at {p:?} re-tiled at {r:?}",
                            f.raw()
                        ));
                    }
                }
            }
            Op::Resize(axis, grow) => {
                if let Some(target) = l.resize_focused(axis, grow, 50, 0.05) {
                    l.resize_target_windows(&target);
                }
            }
            Op::ResizeRow(grow) => {
                l.resize_row(grow, 50);
            }
            Op::CycleWidth(fwd) => l.cycle_column_width(fwd),
            Op::WidthRatio(r) => l.set_column_width_ratio(r),
            Op::WidthRatios => l.cycle_column_width_ratios(&RATIOS),
            Op::HeightRatio(r) => l.set_row_height_ratio(r),
            Op::HeightRatios => l.cycle_row_height_ratios(&RATIOS),
            Op::SeamGrab { window, at: (left, top) } => {
                let Some(x) = pick(&live[c], window) else { return Ok(()) };
                if let Some(r) = l.rect_of(x) {
                    let px = r.x + if left { r.w / 4 } else { r.w * 3 / 4 };
                    let py = r.y + if top { r.h / 4 } else { r.h * 3 / 4 };
                    *grab = l.seam_grab(x, Point { x: px, y: py });
                }
            }
            Op::SeamDrag(dx, dy) => {
                if let Some(g) = *grab {
                    if let Some(t) = g.x {
                        l.drag_seam(&t, dx);
                    }
                    if let Some(t) = g.y {
                        l.drag_seam(&t, dy);
                    }
                    l.seam_lines(&g);
                }
            }
            Op::FloatRect(rect) => {
                if let Some(f) = before.filter(|f| l.is_floating(*f)) {
                    l.set_float_rect(f, rect);
                }
            }
            Op::RefSize(size) => planes.iter_mut().for_each(|p| p.set_reference_size(size)),
            Op::ToPlane { window, follow } => {
                let Some(x) = pick(&live[c], window) else { return Ok(()) };
                planes[c].remove_window(x);
                planes[o].adopt_window(x);
                live[c].remove(&x);
                live[o].insert(x);
                if planes[o].focused() != Some(x) {
                    return Err(format!("window {} moved planes but isn't focused", x.raw()));
                }
                if follow {
                    *cur = o;
                }
            }
            Op::GroupToPlane => {
                let ids: BTreeSet<WindowId> = l.active_group_window_ids().into_iter().collect();
                if ids.is_empty() {
                    return Ok(());
                }
                let group = l.detach_active_group().ok_or("detach of a non-empty group failed")?;
                let moved: BTreeSet<WindowId> = group.window_ids().into_iter().collect();
                if moved != ids {
                    return Err(format!("detached {moved:?}, active group was {ids:?}"));
                }
                let origin = planes[o]
                    .content_bbox()
                    .map_or(Point { x: 0, y: 0 }, |b| Point { x: b.x + b.w, y: b.y });
                planes[o].attach_group(group, origin);
                for id in &moved {
                    live[c].remove(id);
                    live[o].insert(*id);
                }
                if !planes[o].focused().is_some_and(|f| moved.contains(&f)) {
                    return Err("an attached group didn't take focus".into());
                }
                *cur = o;
            }
            Op::SwitchPlane => *cur = o,
        }
        Ok(())
    }

    /// Plane `p`'s invariants hold, and it holds exactly the windows the
    /// shell thinks it does (none lost, none invented).
    fn check(&self, p: usize) -> Result<(), String> {
        let l = &self.planes[p];
        l.check_invariants_with(self.known.invariants).map_err(|e| format!("plane {p}: {e}"))?;
        let held = all_window_ids(l);
        if !held.iter().eq(&self.live[p]) {
            return Err(format!("plane {p} holds {held:?}, the shell expects {:?}", self.live[p]));
        }
        Ok(())
    }
}

/// Prints where a layout op panicked, since the panic itself can't say.
struct Trail<'a> {
    ops: &'a [Op],
    at: usize,
}

impl Drop for Trail<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("layout fuzz: panicked in op #{}; ops: {:?}", self.at, &self.ops[..=self.at]);
        }
    }
}

/// Run `ops` on fresh planes. On failure: (op index, what broke).
fn run_ops(ops: &[Op], known: Known) -> Result<(), (usize, String)> {
    let mut world = World::new(known);
    let mut trail = Trail { ops, at: 0 };
    for (i, op) in ops.iter().enumerate() {
        trail.at = i;
        let touched = world.cur;
        world.apply(*op).map_err(|e| (i, e))?;
        // Only cross-plane ops (and output resizes) touch the other plane.
        let both = matches!(op, Op::ToPlane { .. } | Op::GroupToPlane | Op::RefSize(_));
        let other = both.then_some(1 - touched);
        for p in std::iter::once(touched).chain(other) {
            world.check(p).map_err(|e| (i, e))?;
        }
    }
    Ok(())
}

/// Greedily drop ops while the run still fails, to a fixpoint: a short
/// repro. (It keeps any failure, not necessarily the original one.)
fn shrink(mut ops: Vec<Op>, known: Known) -> Vec<Op> {
    loop {
        let len = ops.len();
        let mut i = 0;
        while i < ops.len() {
            let mut candidate = ops.clone();
            candidate.remove(i);
            if run_ops(&candidate, known).is_err() {
                ops = candidate;
            } else {
                i += 1;
            }
        }
        if ops.len() == len {
            return ops;
        }
    }
}

/// Fuzz `seeds`, panicking with the seed, op and a shrunk repro on failure.
/// A panic inside a layout op is reported with its seed too (the op trail
/// is printed by [`Trail`]).
fn sweep(seeds: std::ops::Range<u64>, ops_per_seed: usize, known: Known) {
    for seed in seeds {
        let ops = gen_ops(seed, ops_per_seed);
        let outcome = std::panic::catch_unwind(|| {
            run_ops(&ops, known).map_err(|(i, msg)| (i, msg, shrink(ops[..=i].to_vec(), known)))
        });
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err((i, msg, repro))) => {
                panic!("seed {seed}, op #{i} {:?}: {msg}\nshrunk repro: {repro:?}", ops[i])
            }
            Err(_) => panic!("seed {seed}: a layout op panicked (message and ops above)"),
        }
    }
}

/// Replay a fixed op list (a shrunk repro), failing loudly if it breaks.
fn replay(ops: &[Op], known: Known) {
    if let Err((i, msg)) = run_ops(ops, known) {
        panic!("op #{i} {:?}: {msg}", ops[i]);
    }
}

#[test]
fn random_op_sequences_keep_layout_invariants() {
    // Rare deep paths (nested ejects) need thousands of seeds; for a deeper
    // run: ATLAS_FUZZ_SEEDS=20000 cargo test --release -p atlas-layout fuzz
    let seeds = std::env::var("ATLAS_FUZZ_SEEDS").ok().and_then(|s| s.parse().ok());
    sweep(0..seeds.unwrap_or(500), 200, OPEN);
}

/// Hand-minimised repros of the open bugs the sweep tolerates, each with
/// only its own tolerance off. They fail today. When a bug is fixed: drop
/// its `#[ignore]`, and delete its `Known`/`KnownBugs` flag so the sweep
/// guards it too. Op lists (not seeds) are used because any change to the
/// generator reshuffles every seed's sequence.
mod open_bugs {
    use super::Op::*;
    use super::*;

    const FLOAT: Rect = Rect { x: 0, y: 0, w: 300, h: 200 };
    const FAR: Point = Point { x: 5000, y: 0 };

    fn strict_42() -> Known {
        Known { invariants: KnownBugs { bug42: false, ..KnownBugs::OPEN }, ..OPEN }
    }

    #[test]
    #[ignore = "BUG-24 (open): set_focus ignores windows in inactive groups"]
    fn bug24_set_focus_into_an_inactive_group() {
        // a; a new group b makes a's group inactive; set_focus(a) is a no-op.
        replay(&[Insert, AddGroup(FAR), SetFocus(0)], Known { bug24: false, ..OPEN });
    }

    #[test]
    #[ignore = "BUG-40 (open): float re-tile ignores the active group's origin"]
    fn bug40_float_retiles_away_from_its_position() {
        // A group at (5000, 0): [a / b]; float b, then re-tile it where it
        // floats. It should land in a's column slot; it lands right of it.
        replay(
            &[AddGroup(FAR), Split(false), ToggleFloating, ToggleFloating],
            Known { bug40: false, ..OPEN },
        );
    }

    #[test]
    #[ignore = "BUG-42 (open): focus lost when the last tiled window closes"]
    fn bug42_closing_the_last_tiled_window_leaves_no_focus() {
        // [a] + float f, focus a, close a: focus is None, not f.
        replay(&[Insert, InsertFloat(FLOAT), SetFocus(0), Remove(0)], strict_42());
    }

    #[test]
    #[ignore = "BUG-42 (open): detach_active_group leaves floats unfocused"]
    fn bug42_moving_the_group_away_leaves_no_focus() {
        // Same symptom through `detach_active_group` (layout.rs sets focus
        // to None): [a] + float f, focus a, group-to-plane: plane 0 keeps f
        // with focus None.
        replay(&[Insert, InsertFloat(FLOAT), SetFocus(0), GroupToPlane], strict_42());
    }

    #[test]
    #[ignore = "BUG-42 (open): promoting a group steals focus from a float"]
    fn bug42_closing_a_groups_last_window_steals_float_focus() {
        // a; new group b; float f (focused); close b: a's group is promoted
        // and its remembered focus overwrites f.
        replay(&[Insert, AddGroup(FAR), InsertFloat(FLOAT), Remove(1)], strict_42());
    }

    #[test]
    #[ignore = "BUG-46 (open): row ratios floor at 1 px, so cells get 0 px"]
    fn bug46_eight_cells_in_a_seven_px_row() {
        // height-set:0.01 on 720 px = a 7-px row; 8 stacked cells -> 0-px cells.
        let mut ops = vec![Insert, HeightRatio(0.01)];
        ops.extend([Below; 7]);
        let known = Known { invariants: KnownBugs { bug46: false, ..KnownBugs::OPEN }, ..OPEN };
        replay(&ops, known);
    }
}
