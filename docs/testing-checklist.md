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

## 0. 2026-12-04 batch (local master, not pushed): test on a TTY first

Everything risky is **opt-in by config line**. If something misbehaves,
remove that one line rather than rebuilding. Trackers:
`docs/reviews/2026-12-04-{technical,functional}-review.md`.

**Run it:**
1. Press `Ctrl+Alt+F3`, log in, then run:
   ```sh
   cd ~/src/repo/atlaswm && git switch master && scripts/test-drm.sh 600
   ```
2. Open a terminal inside the session with `Mod+Return`. The log is in
   `/tmp/atlas-drm-state/atlaswm/session.log`.

⚠️ **Config files.** The verb rename is a clean break, so the build under test
and your installed build need different config files:
- `~/.config/atlaswm/config-next.kdl` is your config, already migrated by
  Claude. `test-drm.sh` uses it automatically (`ATLASWM_CONFIG`).
- `config.kdl` stays as-is for your installed session.

Make the test edits below in **`config-next.kdl`**. After the push and
rebuild, `mv config-next.kdl config.kdl`.

- [ ] **Baseline, config untouched.** Both monitors light (`@60` in the log),
      kitty renders, and there are no EGL errors. This also covers the
      unvalidated 2026-11-30 upgrade batch.
- [ ] **Config errors (FUNC-02).** Add a typo bind such as
      `"Mod+x" "frobnicate"`. A red banner should appear at the top of every
      screen for 10 s, and your previous config should keep working. Fix the
      typo and the banner clears. `target/debug/atlaswm --check-config`
      prints `ok` or the error.
- [ ] **144 Hz (FUNC-01).** On `"DP-1"`, add `mode="1920x1080@144"`. The
      monitor should switch live (`DRM: switching mode … @144` in the log;
      the monitor's own menu shows 144 Hz). Then do the same on `"HDMI-A-1"`.
      Next, go back to `@60` and then to `@144` again. Then try a bogus
      `@75`: the log should warn and list the available modes, and the
      monitor stays on its preferred mode. Finally, restart `test-drm.sh` with
      `@144` already in the config to test the bring-up path.
- [ ] **VRR (FUNC-11).** On `"DP-1"`, add `vrr="on-demand"`. Fullscreen a
      game, or `mpv --fs` a video. Expect `DRM: VRR vrr=true` in the log, and
      the monitor's menu should show adaptive sync or a varying refresh rate.
      Leaving fullscreen should log `vrr=false`. If the log says "doesn't
      support it", the driver doesn't expose `VRR_ENABLED`; note that.
      `vrr="always"` is the blunt test.
- [ ] **Dialogs float (FUNC-03).** Try Firefox `Ctrl+O` and Save As, and a
      Steam dialog (X11). Each should float, centred at its own size, rather
      than tiling as a new column.
- [ ] **Other monitor (BUG-60/62).** On the plane shown by the monitor
      without the pointer:
      - close a tiled window; its siblings should resize without you moving
        the pointer there;
      - a float on that plane should be drawn above the tiles.
- [ ] **Output addressing (FUNC-05).** Numbers now count from the left:
      `output-focus:1` is DP-1. `config-next.kdl` already has your
      `Mod+Shift+1` / `Mod+Shift+2`. Also try `output-focus:right`,
      `window-to-output:right` and `window-to-plane:3`.
- [ ] **VM / remote desktop (FUNC-33).** Focus virt-viewer, virt-manager or
      Remmina. Mod+keys should reach the guest. Click another window to get
      your binds back. `Ctrl+Alt+F3` must still work.
- [ ] **Groups and floats (BUG-24/40/42, fuzz-guarded).** With two groups
      on a plane (`terminal-spawn:group`):
      - clicking a window in the other group, or using `focus-window` or a
        mark, now **focuses** it;
      - `Mod+space` on a float in a non-origin group re-tiles it where it
        floats;
      - closing the last tiled window while a float is open leaves the
        **float focused**.
- [ ] **Keys (FUNC-07/08).**
      - `Mod+1`…`Mod+0` switch planes on azerty, unshifted.
      - `Mod+b` then a letter sets a mark; `Mod+Shift+b` then the letter
        jumps (your 44 submap lines are gone).
      - Entering a submap (`Mod+r`, `Mod+g`, `Mod+e`) lists its keys at the
        bottom of the screen.
      - `atlasctl query binds` prints the table.
      - Defaults your config overrides: `Mod+Tab` (recent windows),
        `Mod+F1` (cheatsheet), `Mod+m` (mark), `Mod+p` (planes submap),
        `Mod+Shift+1/2` (window-to-plane). To try one, comment out your line.
- [ ] **Orientation (FUNC-06).**
      - Pan, zoom or switch plane: a small corner minimap (windows plus a
        white view outline) shows for about a second.
      - `"Mod+F2" "minimap-toggle"` pins it.
      - With windows off-screen, edge badges like `< 2` or `3 >` appear.
      - Neither shows over a fullscreen game.
      - To turn either off: `orientation { minimap "off"; edge-hints #false }`.
- [ ] **Minimum size (BUG-46).** `row-height-set:0.01` now stops at 100 px;
      `layout { min-size 60 }` changes that.
- [ ] **Laptop: gestures (FUNC-09, BUG-33).**
      - 3-finger swipe pans the canvas.
      - 4-finger left/right switches plane; up/down opens/closes the overview.
      - 3-finger pinch zooms around the pointer.
      - 2-finger pinch zooms inside Firefox.
      - `Mod` + two-finger scroll zooms smoothly instead of racing to the
        overview.
- [ ] **Drawing tablet (FUNC-34), if you have one.** Pressure works in
      Krita/Xournal, the pen follows the active monitor, and a tap focuses
      the window.
- [ ] **Go back (FUNC-12).** Bind `"Mod+BackSpace" "window-focus-back"` and
      `"Mod+Shift+BackSpace" "plane-back"`. Switching planes and pressing
      either one returns you; pressing it again toggles.
- [ ] **Diagnostics (TECH-03).** session.log starts with
      `atlaswm starting … rev=…`. The `test-drm.sh` debug build says
      `rev=dev`; the Nix package has the commit. `atlasctl query version`
      returns `{version, rev}`. If anything crashes during this test,
      session.log ends with a `flight recorder` block holding the last 256
      actions. Paste it to Claude.
- [ ] **comms (config only, already live).** Open Discord, Telegram or kChat;
      `Mod+F3` summons it.
- [ ] **Laptop: touchpad (FUNC-09).** Add
      `input { touchpad { tap #true; natural-scroll #true } }`. Tap-to-click
      and reversed scrolling should both work.

- [ ] **Activation + urgency (FUNC-04; branch `feat/activation-urgency`, merged
      after the items above pass).** Put Firefox on plane 2 and Discord on
      plane 1.
      - Click a link in Discord: you land on Firefox, on its plane or on the
        monitor showing it.
      - `printf '\a'` in an unfocused kitty, or a message arriving in a
        background app: that window gets the **red `border-urgent`**.
      - `"Mod+u" "window-focus-urgent"` jumps to it, and the red clears on focus.
      - `atlasctl subscribe` shows `urgent-on` / `urgent-off`.

All good? Tell Claude, and it will push master. Then, in `/etc/nixos`, run
`nix flake update atlaswm`, rebuild, and keep the config lines.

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

## F. Appearance: focus border + gaps

- [ ] **Focus border.** With defaults (`border-width 2`), the focused window
      has a bright `border-focus` border that **follows focus** as you move with
      `Super+h/j/k/l`. Every other window now has a border too: unfocused tiled
      → `border-unfocused` (dim), unfocused float → `border-float`.
- [ ] **No shift across monitors.** With two monitors on different planes,
      move the mouse between them — a monitor's windows must **not** jump/resize
      or lose their border when it becomes the inactive one (this was the bug;
      both monitors now decorate identically).
- [ ] **Tune it.** In `appearance { … }`: `border-width 0` turns borders off;
      `border-focus` / `border-unfocused` / `border-float` change colours. Live
      reload picks it up.
- [ ] **Gaps.** Set `gaps 8` (top level) → tiled windows get 8 px of space
      between them, and the focus border sits in the gap. `gaps 0` = gapless
      (default). Floats and fullscreen ignore gaps.

## G. Secure lock screen (ext-session-lock)

> Test with a session-lock locker (e.g. `swaylock` built with session-lock,
> `hyprlock`, or `gtklock`). **Recovery if anything sticks: switch VT**
> (Ctrl+Alt+F-key) and kill/restart — VT switch always works.

- [ ] **Lock.** Run the locker (e.g. bind `"Super+Escape" "spawn:hyprlock"` or
      run it from a terminal) → the screen blanks then shows the locker; your
      windows are hidden.
- [ ] **Type to unlock.** Keyboard goes to the locker; entering your password
      unlocks and your windows/layout come back exactly as before.
- [ ] **Shortcuts are dead while locked.** `Super+…` binds do nothing until you
      unlock (keys go to the locker). Mod+scroll doesn't zoom.
- [ ] **Both monitors lock** (the locker covers each output).
- [ ] **Crash safety** (optional): `kill -9` the locker while locked → the
      screen stays black/locked (no windows leak); recover via VT switch. This
      is the correct secure behaviour.

## H. XWayland (Phase 1 — X11 apps)

> **You can test this NESTED** (run atlaswm in a window under Hyprland) — no
> full session needed. It also runs in the real session. May sidestep the
> Discord native-Wayland freeze (X11 is a different render path).

- [ ] **X server is up.** In an atlaswm terminal, `echo $DISPLAY` prints `:N`
      (e.g. `:0`/`:1`). If empty, XWayland didn't start — check `session.log`.
- [ ] **Basic X app tiles + takes input.** `xterm` or `xeyes` (or
      `DISPLAY=:N xterm`) opens, **tiles** like a normal window, takes keyboard
      + mouse, and closes cleanly with `Super+q`.
- [ ] **Discord.** Launch it → it should display + tile + take input (Phase 1).
      Note whether the freeze is gone vs the native-Wayland path. Menus
      (right-click) are best-effort in Phase 1 — they may be mispositioned when
      the plane is panned/zoomed (known compromise, fixed in a later phase).
- [ ] **Steam / a game.** Launches, displays, takes input.
- [ ] **(Phase 2) Fullscreen an X11 app / game.** A Steam game (or Discord
      video) going fullscreen covers its whole monitor (and a Wayland bar);
      exiting fullscreen returns it to its tiled slot.
- [ ] **(Phase 2) X11 titles in IPC.** `atlasctl query windows | jq '.[]|{app_id,title}'`
      shows real values for an X11 app (e.g. Discord), not null.
- [ ] **(Phase 2) Float move/resize.** Float an X11 window (a `float #true`
      rule, or toggle-float), then drag its titlebar / resize edge → it moves /
      resizes. Tiled X11 windows still **ignore** client move/resize (same as
      Wayland — the layout owns tiled geometry); maximize/minimize buttons are
      no-ops (tiling).
- [ ] **Window rules on X11.** A `rules { rule { match app-id="..." } }` using
      the X11 WM_CLASS matches (app-id/title come from the X11 class/title).
- [ ] **(Phase 3) Clipboard X11 → Wayland.** Copy text in an X11 app (e.g.
      `xterm`: select + middle-paste, or Discord: Ctrl+C) → paste (Ctrl+V) in a
      Wayland app (kitty, Firefox-Wayland). It pastes.
- [ ] **(Phase 3) Clipboard Wayland → X11.** Copy in a Wayland app → paste in
      an X11 app. It pastes.
- [ ] **(Phase 3) Primary selection across the boundary.** Select text in one
      (no Ctrl+C), middle-click-paste in the other — both directions.
- [ ] **(Phase 3) Clipboard manager sees X copies** *(if you run cliphist/
      clipman)*: copying in an X11 app shows up in the manager's history.
- [ ] **No Wayland regression.** Native Wayland apps (kitty, waybar, wofi,
      Firefox-Wayland) behave exactly as before — including Wayland↔Wayland
      clipboard.

> XWayland is feature-complete (Phases 0–3): map / tile / input / close / focus /
> fullscreen / float move+resize / X11 titles / rules / clipboard+primary both
> ways. Override-redirect (menus/tooltips) is still best-effort under pan/zoom.

---

_Add new items below as features land._
