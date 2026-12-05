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
nix develop -c cargo fmt --all -- --check               # rustfmt.toml is checked in
```

All three must pass. Clippy is treated as a hard gate, not advice.

**`nix flake check` is the authoritative gate.** It builds the package that
actually ships, which runs every test (release profile). It also runs the
`lint` check: rustfmt, and clippy with `-D warnings`. Building the shipped
package catches what the dev-shell commands above can't, such as a stale
smithay `outputHashes` after a bump. About 2–3 minutes cold.

The committed `.githooks/pre-push` runs `nix flake check` on the exact commit
being pushed. Entering the dev shell (`nix develop`) turns the hook on
automatically. Without the dev shell, enable it by hand once per clone:

```sh
git config core.hooksPath .githooks
```

(`git push --no-verify` bypasses it in an emergency.)

## Where to put logic, and how to test it

atlaswm splits cleanly into "pure, provable" and "needs a running compositor"
(see [docs/architecture.md](docs/architecture.md) for the full picture):

- **`atlas-layout`, `atlas-ipc`, config parsing → unit tests, TDD.** This is
  the layout math, the wire format, and the config grammar. It runs without
  Wayland, so correctness is *proven* here. Prefer pushing behavior into these
  crates and testing it directly. Write the failing test first.
- **The compositor shell → a nested smoke test, then manual acceptance.**
  [`scripts/smoke-nested.sh`](scripts/smoke-nested.sh) (run it with
  `nix develop -c scripts/smoke-nested.sh` from a graphical session) starts a
  nested atlaswm on a blank config and checks the basics end to end through
  `atlasctl`: test windows map and take focus, the camera pans away and focus
  brings it back, planes switch and come back, the overview refuses other
  actions, a window closes, the event stream reports it, and quit ends the
  session. It sends no input, so keys and clicks stay manual. Rendering, real
  Wayland clients, input feel, multi-monitor, and the DRM backend cannot be
  unit-tested. They are validated by running:
  - **nested** under another compositor (`cargo run -p atlaswm`) — the
    everyday path; test with the keyboard layout you use
    (`XKB_DEFAULT_LAYOUT=fr …` for azerty);
  - the **DRM session** at a bare TTY via [`scripts/test-drm.sh`](scripts/test-drm.sh)
    — this stops your display-manager, runs `atlaswm --session`, and restores
    it. The DRM backend needs a real GPU + seat; it can't run headless or
    nested.
  - **direct scanout**, also from a bare TTY, via
    [`scripts/test-scanout.sh`](scripts/test-scanout.sh) (45 s; pass a number
    for longer). It starts an mpv test pattern, fullscreens it through
    `atlasctl` (clients don't reliably fullscreen themselves here), then
    reports whether the primary plane scanned out, plus GPU-utilisation samples
    from `nvidia-smi`. `SCANOUT_CLIENT="<cmd>"` and
    `SCANOUT_CLIENT_APPID="<app-id>"` override the client.

A change that "passes tests" but only touches the shell still needs a manual
run. Say so honestly in the commit/PR if a manual gate is pending.

### `atlas-layout` panic policy: document-and-keep

`atlas-layout` asserts its invariants with `unwrap`/`expect`/`debug_assert!` —
these are part of its TDD discipline, flagging "the tests were supposed to
guarantee this can't happen." But the crate runs **in-process in the shell**,
so a layout panic reached via `handle_action` crashes the whole session.

We deliberately **do not** wrap the per-action layout call in
`catch_unwind`: after a panic in a `&mut self` method the layout may be left
half-mutated, and resuming from inconsistent state is worse than a clean exit.
A crash beats silent corruption.

So the policy is **document-and-keep, with convert-on-first-sighting**:

- Keep the invariant panics in the pure crate — they earn their place.
- The **first time** a layout panic is actually hit by real input in daily
  use, convert *that specific path* to a graceful `debug_assert!` +
  early-return. Treat the first real crash as the signal to harden that path —
  not as a reason to blanket-soften every invariant, and not as something to
  pre-emptively audit away.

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

- Default branch is **`master`** (never `main`). The remote is
  `github.com/elfangor/atlaswm`.
- Commit early and often; keep the tree green at every commit.
- Don't introduce silent behavior changes in "groundwork" commits without
  calling them out.

## Changelog and releases

atlaswm follows [Semantic Versioning](https://semver.org/). Until 1.0, a change
that breaks existing configs (a renamed action, a changed config node) goes in
a minor release (0.x.0); everything else goes in a patch release (0.x.y).

Every user-visible change adds a line under `## [Unreleased]` in
`CHANGELOG.md`, in the same branch as the change. Write it for users: what they
can now do, or what changed for them, with no commit hashes or review IDs.
Security fixes go under `### Security`: they appear in `CHANGELOG.md` and the
GitHub release notes, but not on the website. `docs/history.md` keeps the
detailed development log.

After editing `CHANGELOG.md`, run `scripts/sync-website-changelog.sh`: it
copies the releases into the three `website/content/docs/changelog*.md` pages,
without the Security sections. The `website_changelog_mirrors_changelog_md`
test fails until they match.

To release version X.Y.Z:

1. In `CHANGELOG.md`, rename `## [Unreleased]` to `## [X.Y.Z] - <date>`, add a
   fresh empty `## [Unreleased]` above it, and update the links at the bottom.
2. Run `scripts/sync-website-changelog.sh` to copy the new entry to the
   website pages.
3. Set `version` under `[workspace.package]` in `Cargo.toml` (the flake reads
   it from there), then run `nix develop -c cargo check` to update
   `Cargo.lock`.
4. Point every pinned `vX.Y.Z` in `README.md` and the site (the `nix run`
   lines, the NixOS flake input, the `git checkout` step) at the new tag. A
   test checks them against the newest release in `CHANGELOG.md`.
5. Commit as `release: vX.Y.Z`, tag it with `git tag -a vX.Y.Z -m "atlaswm X.Y.Z"`,
   and push the branch and the tag.
6. Create the GitHub release from the tag, with the changelog entry as notes,
   and redeploy the website (see `website/README.md`).

## Code style

- Match the surrounding code: comment density, naming, idioms. The codebase
  favors focused modules and explanatory comments on the *why*, not the *what*.
- New config knobs: route scalar nodes through `single_arg` so a stray token
  errors instead of silently dropping a setting; add a commented example to
  `DEFAULT_CONFIG`.
- New verbs: see "How to add a verb" in [docs/architecture.md](docs/architecture.md).
