# atlaswm

A Wayland compositor built around an **infinite 2D plane**.

Windows are not confined to a screen-sized workspace: they live anywhere on an
unbounded canvas, and your monitor is a viewport you **pan** across it — in both
X and Y. In the same spirit as [niri](https://github.com/niri-wm/niri)'s
scrollable strip, but in two dimensions.

Website and documentation: **[atlaswm.elfangor.fr](https://atlaswm.elfangor.fr)**.
What changed in each release: [CHANGELOG.md](CHANGELOG.md).

## Try it in a window first

atlaswm runs **nested**: in a window on your current desktop, so you can try it
without leaving your session or touching your login screen. On NixOS, with
flakes enabled:

```sh
nix run github:elfangor/atlaswm/v0.2.2
```

Then follow **[First run](https://atlaswm.elfangor.fr/docs/first-run/)**: five
minutes on a blank config, from two terminals to the whole plane and back. It
also covers keyboards other than US qwerty, and other distributions (the Nix
package finds the graphics driver the NixOS way; elsewhere, build from source
as the [installation page](https://atlaswm.elfangor.fr/docs/installation/)
explains).

## Status

atlaswm runs nested, and as a standalone DRM/KMS session straight on the GPU.
Either way: tiling on a pool of infinite planes (columns, rows, tabs,
recursive splits), floating, fullscreen, panning in X and Y, resizing by
keyboard and mouse, and a zoom ladder ending in an overview, all configurable.
Bars, panels and launchers (waybar, eww, fuzzel…) work through wlr-layer-shell;
[`contrib/waybar/`](contrib/waybar/) has modules for the submap and the plane.
The [feature overview](https://atlaswm.elfangor.fr/docs/features/) lists the
rest.

## Use it as your session

atlaswm can drive the GPU directly, launched from a TTY or picked at your login
screen. It is the author's daily session on an NVIDIA RTX 3080 (NixOS, two
monitors) and has run on an Intel laptop (Debian). Other hardware is untested:
keep your current session at the login screen as a fallback. The
[installation page](https://atlaswm.elfangor.fr/docs/installation/) covers the
TTY test, the NixOS flake and the build on Debian and other distributions.

## Documentation

- **[atlaswm.elfangor.fr](https://atlaswm.elfangor.fr)** — the website: First
  run, installation, keybindings, configuration, workflow recipes and
  troubleshooting, in English, French and Spanish.
- [Changelog](CHANGELOG.md) — what changed in each release.
- [The mental model](docs/mental-model.md) — plane, viewport, rows/columns/
  cells, splits/tabs, floats, planes, tags/gather/summon/overview, anchors.
- [Architecture](docs/architecture.md) — the crate boundary, `sync_layout` as
  the single choke point, the Action/Event flow, the backends, and how to add
  a verb (for contributors).
- [Configuration reference](docs/config-reference.md) — every key with its
  default, reproduced from `DEFAULT_CONFIG` (a test keeps it from drifting).
- [Contributing](CONTRIBUTING.md) — dev environment, the test gate, and the
  testing strategy (TDD in the pure crates, manual acceptance for the shell).
- [Development history](docs/history.md) — the detailed log of milestones and
  features, each pointing at its design spec/plan.
- Design specs and implementation plans: [`docs/superpowers/`](docs/superpowers/).

## Stack

- Rust, built on [Smithay](https://github.com/Smithay/smithay)
- Workspace: `atlas-layout` (pure layout engine, no Wayland deps) +
  `atlaswm` (the compositor)

## Development

With Nix (flakes):

```sh
nix develop -c cargo run -p atlaswm   # opens the nested compositor window
nix develop -c cargo test --workspace
```

The keyboard layout comes from `xkb-layout` in the config (see
[Configuration](https://atlaswm.elfangor.fr/docs/configuration/)), else the
`XKB_DEFAULT_*` environment variables.

The terminal spawned by `Mod+Return` is `$ATLASWM_TERM`, falling back to
foot/alacritty/kitty/weston-terminal.

The dev shell provides the Rust toolchain and the system libraries Smithay
needs (libinput, libxkbcommon, udev, EGL/GBM, …).

## License

MIT: see [LICENSE](LICENSE).
