# Security audit — 2026-12-05 (`next` @ ddbe828)

A deep security pass before the repository goes public. Two read-only
reviewers covered one boundary each: what an untrusted **Wayland client**
can do to the compositor and to other clients, and the **local process
boundary** (IPC, spawning, files, logs, session scripts, XWayland). Tooling
covered the supply chain and the repository. Every high and medium finding
below was re-checked against the code (and smithay's, pinned at `840be4e`)
before it went in; three were reproduced in a nested session. IDs continue
the global sequence (last were SEC-08, PROC-01).

**Threat model.** Any Wayland client is untrusted, including a Flatpak app
that only has `--socket=wayland` and an X11 app through XWayland: it must not
crash or freeze the compositor, read other clients' content or input, inject
input, steal focus to spoof a prompt, or get past the lock. Other local users
(another uid) must get nothing. Same-uid unsandboxed processes are trusted.

**Verdict.** The lock holds: SEC-01/06/07 fixes are intact, nothing renders
over the lock surface, every input path and IPC action is gated while locked,
and a dead or slow locker leaves the session locked. Memory safety at the
client boundary holds (screencopy bounds, shm validation, explicit-sync fds).
The dependency tree has no known vulnerability and the history no secret.
**But two high findings let any client take the keyboard or freeze the
session, and a third is architectural:** with no `wp_security_context_v1`, a
Flatpak app gets every privileged protocol. Fix the highs before the repo
goes public.

> **Disclosure note.** This file was kept on an unpushed branch until
> SEC-09/10/11 were fixed, then committed as the record (as was done for
> SEC-07).

## Status (2026-12-05, same day)

Fixed on master. Each was reproduced nested before the fix and checked after
it, with an fd flood or a small pywayland client playing the attacker, except
SEC-14: the nested session refuses screen capture, so its fix rests on unit
tests:

| ID | Fix | Commit |
|---|---|---|
| SEC-09 | A popup grab is granted only to the client with keyboard focus, the client whose surface the held button pressed, or a Top/Overlay layer surface's popup (`popup_grab_allowed`) | 879d802 |
| SEC-10 | The soft fd limit is raised to the hard one; the Wayland listener logs accept errors and retries after 1 s instead of ending the loop | 0ae685d |
| SEC-11 | `wp_security_context_v1`: screencopy, data-control, layer-shell, session-lock and the manager are hidden from sandboxed clients; their shortcut inhibitors are refused; a failing sandbox listener is closed, not fatal | a6ed543 |
| SEC-12 | Exclusive keyboard only for a mapped surface on Top or Overlay (`takes_exclusive_focus`) | 879d802 |
| SEC-13 | Every child goes through `child::command`: own session, stdin `/dev/null`, stdout to the session log, the original fd limit | 0ae685d |
| SEC-14 | A client has at most one capture waiting per output (a second one fails); each frame serves at most 4 captures, in arrival order, and schedules another frame if more wait (`has_parked_copy`, `take_batch`) | d2306ce |
| SEC-15 | atlaswm binds the abstract name `@/tmp/.X11-unix/XN` itself and holds it all session, and starts XWayland without abstract sockets. After an XWayland crash the name can't be taken (`EADDRINUSE`), and new X clients fail at once instead of reaching an impostor | f14c511 |

Partly addressed: **SEC-02** and **SEC-16** for sandboxed clients only (SEC-11);
unsandboxed clients keep both. ext-idle-notify is still visible to sandboxed
clients (smithay's global takes no filter). Not tested with a real Flatpak.

Open: SEC-17 to SEC-29, PROC-02.

## Index

| ID | Sev. | Area | Finding | Checked |
|---|---|---|---|---|
| SEC-09 | 🔴 high | xdg-shell | Any client can take the keyboard with an `xdg_popup` grab and a made-up serial | read (atlaswm + smithay) |
| SEC-10 | 🔴 high | wayland socket | ~1,000 client connections exhaust fds; the event loop dies and the session **freezes** | **reproduced** nested |
| SEC-11 | 🔴 high | protocols | No `wp_security_context_v1`: sandboxed clients get screencopy, clipboard, session-lock, layer-shell | read |
| SEC-12 | 🟠 medium | layer-shell | An Exclusive layer surface takes keyboard focus unmapped, on any layer, on every commit | read |
| SEC-13 | 🟠 medium | spawn | Children share the compositor's session and VT (stdin is the tty): a child can re-enable the VT keyboard and read keystrokes | live `/proc` (exploit not run) |
| SEC-14 | 🟠 medium | screencopy | No cap on parked captures: one client can stall the event loop for seconds | read (not measured) |
| SEC-15 | 🟡 medium* | xwayland | After XWayland dies, another local user can take `:N` while new children still get `DISPLAY=:N` | read + socket ownership |
| SEC-16 | 🟢 low | input | Shortcuts-inhibit + pointer lock trap all input; only VT switch escapes | read |
| SEC-17 | 🟢 low | xdg-shell | move/resize/drag requests don't check the grab belongs to the requester; no locked guard on xdg move/resize | read |
| SEC-18 | 🟢 low | activation | Tokens stay usable for 10 s after their client lost focus | read |
| SEC-19 | 🟢 low | logs | Client-triggered log lines (system bell, lock spam) have no rate limit; trace.log has no cap | read |
| SEC-20 | 🟢 low | activation | Token flood: no count cap, kept 10 min even after the client disconnects | read |
| SEC-21 | 🟢 low | float | A self-resizing float's size is adopted unclamped (extends SEC-05 to Wayland) | read |
| SEC-22 | 🟢 low | logs | State dir 0755, logs 0644, created without `O_NOFOLLOW`; `test-drm.sh` uses a fixed `/tmp` path | read + modes |
| SEC-23 | 🟢 low | logs | `RUST_LOG=trace` makes smithay log every keysym, lock password included | read |
| SEC-24 | 🟢 low | contrib | `restore-session.sh` runs client-chosen app-ids as programs | read |
| SEC-25 | 🟢 low | ipc | Line framing is quadratic per read burst | read |
| SEC-26 | ℹ️ info | screencopy | Region not re-validated when a parked capture is serviced (BUG-19 residual) | read |
| SEC-27 | ℹ️ info | lock | Tablet tool focus not cleared at lock | suspected |
| SEC-28 | ℹ️ info | spawn | Some driver fence fds are inheritable | live `/proc` |
| SEC-29 | ℹ️ info | contrib | Quickshell would put a Wi-Fi password on `nmcli`'s argv (latent, QS-10) | read |
| PROC-02 | — | repo | Release hygiene: `SECURITY.md`, GitHub security features, CI, site headers, two dependency warnings | tooling |

\* medium on a multi-user machine, none on a single-user one.

Corrections to tracked items: **SEC-02** is understated (any client can read
the clipboard at any time, not only while locked: see SEC-11). **SEC-03**'s
suggested fix would be harmful (see SEC-15). **SEC-04** is part of SEC-10.
**SEC-05**: X11 configure sizes are `u16` on the wire, so the X11 half can't
wrap; SEC-21 is the Wayland half.

---

## SEC-09 — Any client can take the keyboard with an `xdg_popup` grab

**Where:** `atlaswm/src/handlers/xdg_shell.rs:187-266`; smithay
`desktop/wayland/popup/grab.rs:132-153`, `manager.rs:58-100`.

**What.** `grab()` refuses only while locked. Neither atlaswm nor smithay
checks that `serial` comes from a real input event delivered to that client,
or that the client has keyboard focus: smithay just records it
(`Ok(guard.serial.replace(serial))`). The only serial check in atlaswm runs
when the keyboard is *already* grabbed. In the normal state:

```rust
keyboard.set_focus(self, grab.current_grab(), serial);
keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
```

**Scenario.** A background client with a toplevel on another plane creates an
`xdg_popup`, calls `grab(seat, 0)` and commits. Keyboard focus and a
`PopupKeyboardGrab` go to it; whatever the user types next (a sudo password)
reaches the attacker. `PopupKeyboardGrab` ignores refocus while active, the
pointer is grabbed so a click doesn't refocus (`input.rs:1112`), and when the
grab ends focus returns to the popup's root, the attacker's toplevel. anvil
has the same hole; wlroots historically validated grab serials loosely too.

**Fix.** Grant the grab only if the popup's client owns the current keyboard
focus, or the pointer has a grab with that serial whose `grab_start_data()`
focus belongs to the same client; otherwise `send_popup_done()`. Put the
decision in a pure tested predicate. **Effort S.** Reproduce first with a
small client (popup + `grab(seat, 0)` from an unfocused toplevel, watch for
`wl_keyboard.enter`).

## SEC-10 — fd exhaustion freezes the session

**Where:** `atlaswm/src/state.rs:950-962`, `main.rs:274-292`; smithay
`wayland/socket.rs:115` (`while let Some(client) = socket.accept()? {`);
calloop 0.14.5 `loop_logic.rs:526` (`disp.process_events(...)?`).

**What.** An `accept()` error other than WouldBlock propagates out of
smithay's listening-socket source, out of calloop's `dispatch`, and ends
`event_loop.run`. The comment at `state.rs:952` says EMFILE "must not take the
whole session down", but it guards `insert_client`, which is never reached:
`accept` fails first. atlaswm never raises `RLIMIT_NOFILE`, so a session runs
with the default soft limit of 1024 (a desktop uses ~130).

**Reproduced** (nested): start a nested atlaswm, lower its limit with
`prlimit --pid <pid> --nofile=1024:524288`, then open 1,100 connections to
its `wayland-N` socket (a Python loop of `socket.connect`). strace shows
`accept4(...) = -1 EMFILE`, after which the loop never polls again. The
process does **not** exit: it stays alive at 1,023 fds after the client is
gone, answers no IPC and gives new Wayland clients nothing. The main thread
loops in `ppoll`/`sendmsg`/`futex` on one fd, apparently in teardown. On a
real session that is a frozen screen with every app stuck.

**Scenario.** Any client, a Flatpak with only the Wayland socket included,
opens ~900 connections. A same-uid process can do the same through ~900 idle
IPC connections (SEC-04), after which the next app launch triggers it.

**Fix.** (1) Raise the soft nofile limit to the hard limit at startup and
restore the original in children (`pre_exec`). (2) Drive `ListeningSocket`
from our own `Generic` source and treat accept errors like BUG-17 did for IPC
(log, disable, re-enable after 1 s). (3) Find why teardown hangs instead of
exiting: an exit would at least hand the seat back. (4) Optionally cap
connections per client and IPC connections (SEC-04). **Effort S** for 1–2.

## SEC-11 — No security-context: sandboxed clients see every privileged global

**Where:** `state.rs:709-711, 736, 739, 745-748`; `screencopy.rs:48-50, 124-135`;
`docs/architecture.md:173-184`.

**What.** smithay ships `security_context`; atlaswm doesn't wire it, and
`ClientState` has no context. Flatpak creates a security context when the
compositor offers one and otherwise passes the raw socket, so an app with only
`--socket=wayland` can bind:
- **screencopy** — capture every monitor silently (`begin_screencopy` checks
  only "session and not locked");
- **wlr-data-control** — read every clipboard change at any time (password
  manager copies) and replace it (`DataControlState::new(.., |_| true)`);
- **session-lock** — lock first and draw a lookalike locker: the real locker
  arriving later is rejected (`lockack.rs:76-81`), auto-lock stops because
  `locked` is set, and the fake one unlocks after taking the password. Also a
  black lock that never releases;
- **layer-shell** — phishing UI above everything (and SEC-12);
- **keyboard-shortcuts-inhibit** (SEC-16), **idle-notify** (presence) and
  **idle-inhibit** (SEC-08).

`docs/architecture.md` says this posture "matches wlroots' current
behaviour"; sway has filtered privileged globals for security-context clients
since 1.9 (not re-checked against its source in this pass).

**Fix.** Add `SecurityContextState`, tag `ClientState` with the context, and
filter screencopy (`can_view`), data-control, session-lock, layer-shell
(`new_with_filter`), idle-notify and shortcuts-inhibit for sandboxed clients.
Correct the architecture doc. **Effort M.**

## SEC-12 — Exclusive layer surfaces take focus while unmapped, on any layer

**Where:** `handlers/layer_shell.rs:147-166`.

**What.** Every commit re-runs "if the surface asks for Exclusive keyboard
interactivity and we're not locked, focus it". There is no check that the
surface has a buffer (smithay's `layer_for_surface` doesn't look) or that it
is on the Top/Overlay layer.

**Scenario.** A client creates a Background or Overlay layer surface with
Exclusive interactivity and never attaches a buffer. Its first commit takes
keyboard focus while nothing is visible and the border still marks the
user's window as focused; it re-commits on every `wl_keyboard.leave`.
Locked sessions are safe (BUG-01 fix). Related to BUG-22, but distinct.

**Fix.** Grant Exclusive only to mapped Top/Overlay surfaces, and only when
the surface maps or its interactivity changes. Filter layer-shell (SEC-11).
**Effort S.**

## SEC-13 — Children share the compositor's session and controlling VT

**Where:** `input.rs:68-75` (`command_with_display`), used by the terminal,
`spawn:`, `spawn-at-startup` and the idle command.

**What.** Children are not put in a new session and inherit stdin/stdout. On a
real session every child is in the compositor's session, in the VT's
foreground process group, with the VT (`/dev/ttyN`, read-write) on fd 0.
The kernel lets a process whose controlling terminal is the VT call
`KDSKBMODE`; the compositor's `K_OFF` keyboard mode is the only thing keeping
keys off the tty.

**Scenario.** An app launched from a bind or launcher switches the VT back
to a translated keyboard mode and reads fd 0: it gets every keystroke typed
into any client and into the locker. This matters for sandboxed apps (an
unsandboxed same-uid process has easier routes); Flatpak's seccomp filter
blocks `TIOCSTI` and `TIOCLINUX`, not `KDSKBMODE` (from memory, not
re-checked).

**Fix.** In a `pre_exec` hook: `setsid()`, stdin from `/dev/null`, stdout to
the session log; the same hook can `close_range(3, ~0, CLOSE_RANGE_CLOEXEC)`
(SEC-28) and restore the nofile limit (SEC-10). Verify on a `test-drm.sh` TTY:
`spawn:kbd_mode -u -C /dev/tty` succeeds today and must fail after. **Effort S.**

## SEC-14 — Screencopy frame flood stalls the event loop

**Where:** `screencopy.rs:345-360, 385-417, 491-503`.

**What.** No cap on parked captures; the only duplicate check is per frame
object, so one `wl_buffer` can back thousands of frames. Each one serviced
does a full-size offscreen render plus a blocking readback (shm) or a full
render into the dmabuf, all in one pass.

**Scenario.** `capture_output` + `copy` on 1,000 frames sharing a buffer:
seconds per batch on a 1440p output, during which input and every client
freeze; repeatable. Screencopy is unfiltered (SEC-11).

**Fix.** One outstanding copy per client per output (fail extras), a cap per
render, and one offscreen render per output frame with regions read from it.
**Effort S.**

## SEC-15 — Stale `DISPLAY` after XWayland dies

**Where:** `handlers/xwayland.rs:98-139`; smithay `xwayland/xserver.rs:217-296`.

**What.** smithay keeps neither X listening socket after spawning XWayland
(only XWayland holds them), and `xdisplay` is never cleared; per BUG-31 the
session survives an XWayland death without respawn.

**Scenario.** XWayland crashes; another local user binds the abstract
`@/tmp/.X11-unix/X0` (or TCP 6000), which clients try first. The next X11 app
started from a bind or an old terminal connects to that user's server, which
can then type into it (an xterm gives command execution).

**Correction to SEC-03:** while XWayland runs, access is gated by
`SI:localuser:<uid>`, so SEC-03 is right to be info. Its suggested fix
(don't bind the abstract socket) would make things worse: clients try the
abstract name first, so any user could bind it at any time.

**Fix.** Keep both listen sockets for the session (upstream: store them in
smithay's instance), or detect the exit, clear `xdisplay` and respawn on the
same sockets (BUG-31). **Effort M.**

## SEC-16 to SEC-29 (low and info)

- **SEC-16 — Shortcuts-inhibit + pointer lock trap input.**
  `handlers/shortcuts_inhibit.rs:21-24` grants every inhibitor; while
  inhibited only VT switch passes (`config.rs:1842`), and under a pointer lock
  the documented escape ("click another window") hits the frozen location. A
  hostile fullscreen app can draw a fake lock screen the user can't leave
  without a TTY. Fix: let a fixed escape chord through (`unlock-pointer`, the
  lock bind), and/or allowlist inhibitors. S.
- **SEC-17 — Grab theft by serial.** `xdg_shell.rs:78-112, 130-185` and
  `handlers/mod.rs:139-171` check only `pointer.has_grab(serial)`, not that
  `grab_start_data().focus` belongs to the requester (anvil checks); no
  `locked` guard on the xdg move/resize path (BUG-21 covers X11 only). Serials
  are a global counter, so a client can guess one and take over another app's
  drag or the lock surface's press. Fix: same-client check + `!locked` in
  move, resize and `dnd_requested`. S.
- **SEC-18 — Activation tokens outlive focus.** `activation.rs:59-72,
  99-104`: the "focused input" flag is fixed at mint time; the client can
  `activate` up to 10 s later, after the user switched to another app,
  stealing focus mid-typing. Fix: require that focus hasn't moved to another
  client since minting. S.
- **SEC-19 — Unbounded client-driven logging.** `system_bell.rs:57` logs every
  ring to trace.log (flushed per line, no cap); lock spam logs per request.
  A ring loop fills the disk. Fix: rate-limit client-driven lines, cap or
  rotate trace.log. S.
- **SEC-20 — Activation token flood.** `activation.rs:35-39, 53-55, 80-86`:
  every token is kept until `TOKEN_TTL` (10 min), even after its client
  disconnects, each with a client-chosen app-id. Fix: global and per-client
  caps, drop a disconnected client's tokens. S.
- **SEC-21 — Unclamped adopted float size.** `xdg_shell.rs:373-395`: the
  self-resize adoption takes `window.geometry()` (bounded only by the client's
  bbox, which subsurfaces or a viewporter destination can push towards
  `i32::MAX`); `set_float_rect` doesn't clamp and release builds have no
  overflow checks. Fix: clamp (e.g. 16384) and use saturating rect math. S.
- **SEC-22 — Log file modes and symlinks.** `main.rs:77-82`, `trace.rs:110`:
  the state dir is created 0755 and logs 0644 with `File::create` (follows
  symlinks). Safe only because the home is 0700. `scripts/test-drm.sh` sets
  `XDG_STATE_HOME=/tmp/atlas-drm-state`: on a multi-user box another user can
  pre-create it with symlinked log names and have the test run truncate the
  victim's files. Logs hold spawned command lines, rule-matched titles and
  app-ids. Fix: dir 0700, files 0600 with `O_NOFOLLOW`, `mktemp -d` in
  `test-drm.sh` (as `test-scanout.sh` does). S.
- **SEC-23 — smithay trace logs keysyms.** smithay
  `input/keyboard/mod.rs:1218` traces every keysym ("Calling input filter"),
  locked or not. `RUST_LOG=trace` (or `smithay=trace`) writes typed passwords
  into session.log. Defaults are safe (INFO; `test-drm.sh` sets
  `smithay=warn`); atlaswm's own trace and flight recorder only record bound
  chords as verb names. Fix: force `smithay::input::keyboard=info` unless
  explicitly overridden, and document it. S.
- **SEC-24 — restore-session runs app-ids.** `contrib/session/restore-session.sh:84-107`
  allowlists characters, so no shell injection, but runs any no-argument
  program on `PATH`: a client whose app-id is `poweroff` gets run at the next
  login. Fix: launch through desktop entries (`gtk-launch`) or an allowlist. S.
- **SEC-25 — Quadratic IPC framing.** `ipc.rs:397-401` drains the buffer per
  line; ~60 KiB of newlines (under the cap, no reply, client never dropped)
  costs on the order of 10⁹ bytes of memmove. Fix: scan with a cursor, drain
  once. S (related: BUG-52).
- **SEC-26 — Parked capture region.** `screencopy.rs:484-501`: a mode,
  transform or scale change between `copy` and service leaves the region
  outside the new framebuffer; `ReadPixels` returns undefined pixels to the
  client. Owner-triggered, milliseconds wide. Fix: re-run `region_in_output`
  at service time, or fail parked captures on output change. S.
- **SEC-27 — Tablet focus at lock (suspected).** `session_lock.rs:111-172`
  resets pointer, keyboard and touch focus and the cursor, not the tablet
  tool's; a pen hovering an app at lock time may let it set a cursor surface
  drawn over the lock screen until the next pen event. Fix: proximity-out the
  tool in `lock()`; draw only lock-client cursors while locked. S.
- **SEC-28 — Inheritable fence fds.** 1–2 `sync_file` fds (NVIDIA EGL native
  fence export) were seen without `O_CLOEXEC`; a child spawned at that moment
  inherits one. Negligible, but driver fds bypass std's CLOEXEC default. Fix:
  `close_range` in the SEC-13 hook.
- **SEC-29 — Latent argv secret.** `contrib/quickshell/services/Net.qml:62-64`
  builds `nmcli … password <psk>` (readable in `/proc/*/cmdline`); nothing
  passes a password yet (QS-10 deferred). When it lands, use `--ask` or a
  passwd-file.

## PROC-02 — Release hygiene (repository and supply chain)

Tooling run: `cargo audit` (RustSec DB of 2026-12-05, 246 crates),
`gitleaks` over the whole history, licences from `cargo metadata`, the live
site's headers.
- **Dependencies:** no vulnerability. Two warnings: `ttf-parser` 0.25.1 is
  unmaintained (RUSTSEC-2026-0192, via `fontdue`; text rendering of trusted
  strings only), and the locked `pin-project-lite` 0.2.18 was yanked (via
  `tracing`; `cargo update -p pin-project-lite`).
- **Secrets:** none. The two `gitleaks` hits are keybind text in `CLAUDE.md`
  and an old plan (false positives, same as the pre-publication audit).
- **Licences:** every dependency is permissive (MIT, Apache-2.0, Zlib, ISC,
  BSD-3-Clause, Unicode-3.0, Unlicense; one LGPL alternative in a
  multi-licence crate), compatible with MIT.
- **Missing for a public repo:**
  - a `SECURITY.md` saying how to report privately;
  - GitHub private vulnerability reporting, Dependabot alerts and secret
    scanning (free once public; not available while private);
  - CI: the gate is the local pre-push hook only; contributors' PRs need a
    GitHub Actions run of `nix flake check` (or at least `cargo test` +
    clippy);
  - a scheduled `cargo audit`;
  - website: no HSTS, CSP, `X-Content-Type-Options` or `Referrer-Policy`
    headers (static site, no third-party loads, so low risk; add HSTS at
    least).

## Checked and sound

- **Lock rendering (DRM):** only lock surfaces, the config banner and the
  cursor; no windows, layer surfaces, override-redirect windows, overview,
  labels or panels. The client cursor is reset at lock.
- **Input while locked:** keyboard (only VT switch binds run; focus pinned;
  layer-exclusive and popup grabs refused; `lock()` ends popup, keyboard,
  pointer and touch grabs), pointer, touch, gestures, tablet motion and IPC
  actions (all rejected except VT switch).
- **SEC-07 fix holds:** only the lock owner unlocks; one locker at a time;
  a locker dying before or after the ack leaves the session locked; a locker
  that never presents gets black frames; a hotplugged monitor joins the ack
  set and stays black.
- **Screencopy:** refused while locked; shm buffers validated by smithay
  (offset, stride, size within the pool) and re-checked against the region;
  every row bounds-checked; region math with `checked_add`/`checked_mul`; the
  dmabuf path checks fourcc, exact size and full-output. (The `&mut [u8]`
  over client shm is formally unsound but writes stay in bounds: QUAL-03.)
- **Explicit sync:** acquire fences are never waited on synchronously; a
  fence that never signals stalls only its own client.
- **Client-reachable panics:** every `unwrap`/`expect`/index on client data
  in the handlers was traced and is guarded by a protocol or local invariant;
  dmabuf imports are validated by a real renderer import.
- **X11:** no `xwayland-keyboard-grab`, so X11 grabs stay inside XWayland;
  override-redirect windows never get compositor keyboard focus. Isolation
  between X11 clients is inherently absent.
- **IPC:** socket only under `$XDG_RUNTIME_DIR` (0700), no fallback; peer uid
  checked on every connection, fail-closed; read buffer capped (64 KiB),
  nonblocking IO, subscriber queue capped (256 lines, then dropped), SIGPIPE
  ignored, malformed JSON answered with an error; no window titles in events.
- **Spawning:** the terminal and `spawn-at-startup` exec an argv directly;
  `sh -c` only runs config/IPC strings, never client data; XWayland's
  environment is cleared; spawning is refused while locked.
- **fd inheritance:** DRM, render node, NVIDIA devices, input devices, the
  Wayland and IPC listeners, client sockets, memfds, dmabufs, syncobjs,
  eventfd, timerfd, epoll and pidfd are all CLOEXEC (except SEC-28).
- **Signals:** no thread blocks signals; children start with a clean mask
  and default SIGPIPE; children are reaped, no zombies.
- **Env mutation (TECH-09):** `set_var("ATLASWM_SOCKET")` runs before any
  smithay thread starts; the later `set_var` sites remain BUG-58/TECH-09.
- **Config:** defensive parsing (single values, plane ≤ 256, scale ≥ 1);
  the title regex engine is linear time. Residual: the 1 Hz reload is a
  blocking read, so a FIFO at the config path would stall the loop.
- **XWayland display choice:** exclusive lock files, stale-PID reclaim, both
  sockets bound.
- **Session wiring:** no empty `LD_LIBRARY_PATH`/`XCURSOR_PATH` entries; four
  variables go to the activation environment; the Debian launcher appends the
  Nix profile; the waybar scripts interpolate only compositor/config data.
