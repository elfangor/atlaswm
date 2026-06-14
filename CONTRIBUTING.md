# Contributing to atlaswm

## Development environment

NixOS / Nix with flakes. The dev shell provides the Rust toolchain and the
system libraries Smithay needs (libinput, libxkbcommon, udev, EGL/GBM, …):

```sh
nix develop                     # enter the shell, or prefix commands:
nix develop -c cargo build
nix develop -c cargo run -p atlaswm    # nested compositor window
```

## The gate (run before every commit)

```sh
nix develop -c cargo test --workspace
nix develop -c cargo clippy --workspace --all-targets   # must be warning-clean
```

Both must pass. Clippy is treated as a hard gate, not advice.

## Where to put logic, and how to test it

atlaswm splits cleanly into "pure, provable" and "needs a running compositor"
(see [docs/architecture.md](docs/architecture.md) for the full picture):

- **`atlas-layout`, `atlas-ipc`, config parsing → unit tests, TDD.** This is
  the layout math, the wire format, and the config grammar. It runs without
  Wayland, so correctness is *proven* here. Prefer pushing behavior into these
  crates and testing it directly. Write the failing test first.
- **The compositor shell → manual acceptance.** Rendering, real Wayland
  clients, input feel, multi-monitor, and the DRM backend cannot be
  unit-tested. They are validated by running:
  - **nested** under another compositor (`cargo run -p atlaswm`) — the
    everyday path; test with the keyboard layout you use
    (`XKB_DEFAULT_LAYOUT=fr …` for azerty);
  - the **DRM session** at a bare TTY via [`scripts/test-drm.sh`](scripts/test-drm.sh)
    — this stops your display-manager, runs `atlaswm --session`, and restores
    it. The DRM backend needs a real GPU + seat; it can't run headless or
    nested.

A change that "passes tests" but only touches the shell still needs a manual
run. Say so honestly in the commit/PR if a manual gate is pending.

## Feature workflow

Non-trivial features go spec → plan → implement:

- **Specs** live in `docs/superpowers/specs/` (the design + decisions).
- **Plans** live in `docs/superpowers/plans/` (task-by-task implementation).
- `docs/superpowers/specs/2026-06-11-core-model-design.md` is the authority on
  the overall model.

`CLAUDE.md` is the living project log — current state, decisions, and the
acceptance/decision queue. Keep it current as part of the change (the docs
pass is meant to be consolidation, not archaeology).

## Commit conventions

- Default branch is **`master`** (never `main`). The remote is a private repo.
- Commit early and often; keep the tree green at every commit.
- Don't introduce silent behavior changes in "groundwork" commits without
  calling them out.

## Code style

- Match the surrounding code: comment density, naming, idioms. The codebase
  favors focused modules and explanatory comments on the *why*, not the *what*.
- New config knobs: route scalar nodes through `single_arg` so a stray token
  errors instead of silently dropping a setting; add a commented example to
  `DEFAULT_CONFIG`.
- New verbs: see "How to add a verb" in [docs/architecture.md](docs/architecture.md).
