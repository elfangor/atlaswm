# atlaswm — manual testing checklist

Things that are **shipped + gated green** (build/clippy/tests) but need a real
session to confirm, because CI has no display/GPU. Work through these after a
rebuild.

**To pick up everything below:**

```sh
sudo nixos-rebuild switch --flake /etc/nixos --update-input atlaswm
```

then log out and back into the atlaswm session.

---

## A. Session basics

- [ ] **Super is the mod key.** `Super+Return` opens a terminal, `Super+h/j/k/l`
      moves focus, `Super+Shift+e` quits. (Backend-aware default now picks Super
      on a real session; your explicit `mod "super"` also works.)
- [ ] **App launcher.** `Super+R` opens wofi (`--show drun`); pick an app and it
      launches. (This is the new `spawn:<command>` bind action.)
- [ ] **`spawn:` generally.** Add e.g. `"Super+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"`
      to `~/.config/atlaswm/config.kdl` and confirm a screenshot tool fires.

## B. Clipboard & selection

- [ ] **Middle-click paste.** Select text with the mouse in one window, then
      middle-click in another (e.g. a terminal) → it pastes. (primary-selection)
- [ ] **Regular clipboard still works.** `Ctrl+C` / `Ctrl+V` across apps.
- [ ] **Clipboard survives app close** *(if you install `wl-clip-persist` and run
      it)*: copy in an app, close the app, paste elsewhere → still there.
      (wlr-data-control) Clipboard managers (`cliphist`/`clipman`) also work now.

## C. Rendering & clients

- [ ] **Fullscreen video covers the whole screen.** Press `F` on a YouTube video
      in Firefox → it covers the waybar **and** reaches the bottom edge (no
      truncation), bar hidden underneath.
- [ ] **Fullscreen stays put across monitors.** With a fullscreen video on one
      monitor, move the mouse to the other monitor → the video **stays
      fullscreen on its own monitor** (it used to snap back to its tiled spot).
- [ ] **Exit fullscreen.** Press `F` again → the window returns to its tiled
      slot, normal layout intact.
- [ ] **Viewporter clients.** Play a video in **mpv** (and/or a fullscreen game
      or scaled GTK app) → renders at the right size, no garbage/black bars from
      a wrong viewport. (wp_viewporter)

## D. Per-monitor plane indicator — ✅ already confirmed working

(Listed for completeness; you confirmed this one already.)

## E. Infrastructure (hard to verify directly — note for later)

- [ ] **relative-pointer** (`zwp_relative_pointer_v1`) — raw mouse deltas for
      mouse-look. There's nothing to *see* on its own; it pays off once a native
      Wayland game / 3D app uses it (and once pointer-constraints lands for the
      full pointer-lock). Just note if any game's camera control starts working.

---

_Add new items below as features land._
