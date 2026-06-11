# atlaswm — project context

## What this is

A Wayland compositor in Rust built around an **infinite 2D plane**: windows are
placed anywhere on an unbounded canvas, and the monitor is a viewport you pan
across it in both X and Y. Same spirit as niri's scrollable strip, but
two-dimensional. One name everywhere: project, repo, and binary are all
`atlaswm` ("atlas" informally; bare `atlas` was rejected because the MongoDB
Atlas CLI ships an `atlas` binary, which exists in nixpkgs).

Prior art in the same niche — check these before reinventing:
[driftwm](https://github.com/malbiruk/driftwm) (trackpad-first infinite canvas,
windows snap into implicit groups), [halley](https://github.com/saltnpepper97/halley)
(one infinite canvas per monitor), [vxwm](https://codeberg.org/wh1tepearl/vxwm) (X11).

## Decisions made

- **Stack:** Rust + [Smithay](https://github.com/Smithay/smithay)
- **License:** MIT (user wanted the most permissive option)
- **Git:** default branch is `master` (user preference — never `main`),
  remote is private repo `github.com/elfangor/atlaswm`
- **Environment:** NixOS; dev via `nix develop` (flake provides Rust toolchain
  + Smithay system deps). Build/check with `nix develop -c cargo check`.
- Commit early and often.

## Current state (2026-06-11)

Scaffold only: hello-world `src/main.rs`, no Smithay code yet, no dependencies
in Cargo.toml. The flake devshell is verified working (`cargo check` passes).

## Next step — design before code

The compositor design has NOT been discussed yet. Before writing real code,
brainstorm and settle at least:

1. **Window model:** free-floating windows on the plane (driftwm-style) vs.
   tiled/column structure generalized to 2D (niri-style)
2. **Navigation:** keyboard panning, trackpad gestures, zoom-out overview?
3. **Monitors:** one shared plane with multiple viewports, or one plane per
   output (halley does the latter)?
4. Focus model, window placement of new windows, config format

User context: runs NixOS + Hyprland + NVIDIA RTX 3080, so test nested
(winit backend) first; NVIDIA quirks matter for the DRM backend later.
