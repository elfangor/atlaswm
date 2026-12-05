+++
title = "First run"
description = "Five minutes in a window under your current desktop: two terminals, a new row, zoom out to the whole plane and back, then quit. No config to write."
weight = 10

[extra]
family = "start"
+++

This page runs atlaswm in a window under your current desktop, so nothing
replaces your session. Each step says where you start, what to press, what you
should see, and what to do if it doesn't happen.

`Mod` is **Alt** nested and **Super** in a session (with the default
`mod "auto"`). This page writes `Mod`: here, nested, press **Alt**.

## 1. Before you start

You need a graphical session and one of these terminals: foot, alacritty,
kitty or weston-terminal (or set `$ATLASWM_TERM` to the one you use).

On NixOS, with flakes enabled, start atlaswm with:

```sh
nix run github:elfangor/atlaswm/v0.2.1
```

The first run builds it from source, which takes a while. Then a window opens
with nothing in it. That empty screen is normal: it is the **plane**, where
windows live, and the window shows one part of it, the **view**.

**Not a US keyboard?** Nested, atlaswm doesn't follow your desktop's layout: it
uses the one named by `XKB_DEFAULT_LAYOUT`, or US qwerty. Put yours in front of
the command, for example `XKB_DEFAULT_LAYOUT=de nix run …` (or `fr`, `es`…).
Without it, `Mod+z` may land on another key.

Other ways in:

- **Already cloned, on NixOS?** Run `nix develop -c cargo run -p atlaswm` in
  the repository.
- **Not on NixOS?** The Nix package finds the graphics driver the way NixOS
  installs it, so build from source instead
  ([Debian and other distributions](@/docs/installation.md#debian-and-other-distributions)),
  up to the `cargo build` line: a nested run needs nothing more. Then run
  `target/release/atlaswm` from your desktop, with the layout prefix if you
  need one (`XKB_DEFAULT_LAYOUT=de target/release/atlaswm`).

If no window opens, the terminal you started it from says why; see
[Troubleshooting](@/docs/troubleshooting.md).

## 2. Two terminals

- **Start:** the empty plane. Click inside the atlaswm window so it gets your
  keyboard.
- **Press `Mod+Return`:** a terminal opens in a column, half as wide as the
  window.
- **Press `Mod+Shift+Return`:** a second terminal opens **below** the first, in
  the same column, and has the focus (the bright border).
- **If nothing opens:** atlaswm didn't find a terminal (it logs
  `no terminal emulator found`); install one of the four above or set
  `$ATLASWM_TERM`. If the key does nothing at all, see step 4.

## 3. A new row, then the whole plane

- **Start:** the two terminals, the lower one focused.
- **Press `Mod+Shift+j`:** the lower terminal leaves the column and starts a
  **new row** below. The view follows it, so the first terminal is now above,
  out of sight. Columns run across a row, and rows stack down the plane: that is
  the second dimension. (`Mod+Shift+k` moves it back up, into the first row as
  a column of its own.)
- **Press `Mod+z` twice:** the view zooms out to 50 %, then to the whole plane,
  with both terminals in sight. They stay live: click one to focus it.
- **Press `Mod+Shift+z` twice:** back to 100 %, where you were.
- **If `Mod+z` does something else, or nothing:** your keyboard layout isn't
  the one atlaswm uses (see "Not a US keyboard?" in step 1). On azerty, for
  example, it opens the `pan` submap, which takes your keys until you press
  `Escape`. A third `Mod+z` opens the overview of every plane; `Mod+Shift+z`
  closes it.

## 4. Your bearings

- **Press `Mod+F1`:** a list of every bind. `Escape` closes it.
- **Press `Mod+Shift+e`:** atlaswm asks each window to close, then quits. If an
  app keeps its window open (to ask about saving, for example), a banner names
  it; press `Mod+Shift+e` again to quit anyway.
- **If `Mod` does nothing:** click inside the atlaswm window first. If one key
  still does nothing, your desktop may keep that shortcut for itself (KDE opens
  its launcher on Alt+F1, for example); [Keybindings](@/docs/keybindings.md)
  lists every key and its action.

## 5. What next?

- **Rebuild the spatial desktop:** the
  [spatial hub recipe](@/docs/recipe-spatial-hub.md) gives each area of your
  work a place on the plane and a key to jump there.
- **Try it as your session:** [Installation](@/docs/installation.md) explains
  how to keep your current session available while you test atlaswm on your
  hardware.
