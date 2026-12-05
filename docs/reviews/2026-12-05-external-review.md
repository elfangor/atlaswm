# External technical review — 2026-12-05 (`master` @ 4f5d730)

An outside reviewer read the public repository at 4f5d730 (compared with the
v0.2.1 tag, 66318e8) and sent a report in French, in two editions the same
evening: a first one, then a longer "critical edition" with the same eight
findings plus advice on how the project is presented. This page records it in
English: a summary in our words, not a translation, with what we did about
each point. The reviewer's IDs (A1–A8) are kept.

What the reviewer ran, on Debian with Rust 1.100.1: the workspace tests (578
passed, without the XWayland reservation test, which fails with EPERM in their
environment), fmt, clippy, and 20,000 extra seeds of the layout fuzzer (all
passed). They did not run `nix flake check`, a nested session, or the DRM
session. Where they write "read the code", nothing was reproduced under
Wayland.

**Verdict, in short.** Keep the repository public. Recommend atlaswm nested to
people who want to judge the 2D canvas, but not yet as someone's only session.
What is missing is not another feature but a believable path from "I try it"
to "I trust it with my session". Keep the `atlas-layout` / Smithay boundary:
it is the project's best decision. Don't split `state.rs` to lower a line
count; add a scenario that pins what is rendered, what takes input and what
is reported to agree, then extract what that scenario shows is duplicated.

## Status (2026-12-05, same day)

| ID | Finding | Priority | Status |
|---|---|---|---|
| A1 | Session restore took a plane id for a position (`plane-switch:id+1`), went in opening order, ignored a refused switch, and always printed "done" | P1 | Fixed, 42ae58f: positions saved with the planes, reading order, each switch checked, a summary at the end. Scripts labelled experimental. Reproduced nested before, checked after |
| A2 | Release quality is checked only by the local pre-push hook; no CI result is visible per commit or tag; no `SECURITY.md` (PROC-02) | P1 | Declined by the owner: no CI (decided earlier the same day, confirmed after this review), no `SECURITY.md` for now. PROC-02 stays open |
| A3 | An IPC action blocked by the session state (locked, no output, overview) still answered `{"ok":null}` | P2 | Fixed, 2ff6e2a: the guards moved into `input::action_blocked`; such an action answers an error and `atlasctl` exits 1 |
| A4 | `save-session.sh` could replace the last good snapshot with any non-empty answer (`true` did it); the temp path was shared | P2 | Fixed, 42ae58f: a jq check into a private `mktemp` file, renamed only if valid. Stub suite 15/15 (old script 2/15) |
| A5 | `query windows` rebuilt a plane's placements for every window: quadratic (the reviewer measured 12.1 ms at 512 windows, 36 µs with a map) | P2 | Fixed, d836cc9: one `placement_map` per plane per query |
| A6 | The README taught two incompatible shortcut sets (an old Alt table and the current layered one) | P2 | Fixed, 8380b07: "Try it in a window first" with a pinned `nix run`, five steps and a table tested against `DEFAULT_CONFIG`; the old table is gone |
| A7 | Rendering, focus and IPC each hold their own view of an output; DRM frame callbacks aren't filtered by what the output shows (#42) | P2 | Open. The reviewer's order: first a scenario with two outputs on different planes, a hidden window and a client waiting for callbacks (also mirroring and lock), then one derived per-output view used by render and hit-test, then by callbacks |
| A8 | An event subscriber that fell behind got its tail only on the next event (BUG-51) | P3 | Fixed, d836cc9: a write watch while a backlog waits, removed once drained. Nested: 401/401 lines after resuming (was 278/401) |

Found while checking A1 nested: `atlasctl` waited forever for a reply, so a
frozen compositor hung every script and bar calling it. Fixed, fcf4811:
one-shot requests give up after 5 s (exit 2); `subscribe` is unchanged.

## Advice beyond the findings

The second edition adds advice. Where it stands:

| Advice | Decision |
|---|---|
| Lead the README with a pinned nested demo, then the greeter install | Done (A6) |
| Call the restore what it is, or take it out of the public path | Done: "experimental", in the scripts and `contrib/session/README.md` |
| Present the DRM session as something to test on your own hardware | Done: a line under "Run as a session" says where it has run and to keep the current session as a fallback |
| Move the manual (planes, tags, gather, summon…) out of the README | Accepted; planned together with the website redesign |
| A nested smoke test of the shell (focus, planes, view, end to end) | Accepted |
| Publish a DRM test matrix with each release | Not taken up: the owner validates through daily use, not checklists |
| Pause new ideas for a cycle (Carry, semantic zoom, viewport-pinned windows, a virtual presentation output) | Not decided |
| Before the next tag: test #43 with a real X11 client; measure #44 and #24 before changing anything; treat #9 and #45 as two paths | Not decided; matches the plans already on those issues |

The reviewer's section 3 (attention points before the next tag) reached us cut
off after #46.
