# M3d — IPC + `atlasctl`: design

**Date:** 2026-06-12 · **Status:** approved by user (this session)

Implements core-spec §6's IPC block in full: JSON over a Unix socket,
`atlasctl action|query|subscribe`, under the architectural rule that
keybinds and IPC dispatch the same action vocabulary and every state
change emits an `Event`. Flagship consumers: the user's planned bar
(submap + Mod indicator — see the interaction-feedback roadmap item)
and noctalia later.

## 1. Crates

- **`atlas-ipc`** (new, lib): the protocol types only — `Request`,
  `Response`, `Event` with serde derives, plus the socket-path helper
  shared by both sides. No logic, no Smithay, no atlas-layout dep.
  First new workspace deps: `serde` (derive) + `serde_json`.
- **`atlasctl`** (new, bin): thin CLI over the socket. Hand-rolled arg
  parsing (no clap): `atlasctl action <string>`, `atlasctl query
  <what>`, `atlasctl subscribe`, `atlasctl default-config`. Prints raw
  JSON (one line per response/event) — bars and `jq` are the audience;
  humans get readable-enough output for free. Exit codes: 0 ok,
  1 error response, 2 usage/connection error.
- **`atlaswm`**: a new `ipc.rs` module owns the listener, clients, and
  event fan-out; `emit(Event)` calls land beside the existing trace
  call sites.

## 2. Socket lifecycle

- Path: `$XDG_RUNTIME_DIR/atlaswm/<wayland-socket-name>.sock` (e.g.
  `…/atlaswm/wayland-1.sock`) — multiple sessions coexist.
  `$XDG_RUNTIME_DIR` is already 0700; missing `XDG_RUNTIME_DIR` →
  warn once, IPC disabled, session unaffected.
- The compositor exports **`ATLASWM_SOCKET`** (full path) to spawned
  children, like it already does `WAYLAND_DISPLAY`. `atlasctl`
  resolves: `$ATLASWM_SOCKET` → else `$XDG_RUNTIME_DIR/atlaswm/` with
  exactly one `.sock` entry → else error telling the user to set
  `ATLASWM_SOCKET`.
- Created at startup, unlinked on clean shutdown AND pre-unlinked at
  bind (stale socket from a crash must not block the next session).
- calloop integration: the `UnixListener` is a `Generic` source on the
  existing event loop; each accepted client is its own source. Single
  thread, no locks.

## 3. Protocol (newline-delimited JSON)

One JSON object per line, UTF-8.

- Request: `{"action": "grow-x"}` ·
  `{"query": "windows"}` · `{"subscribe": true}`
- Response: `{"ok": <value>}` or `{"error": "<message>"}` — exactly one
  line per request, except `subscribe` (below).
- Malformed line → one `{"error": …}` line, connection stays open.
- A client may send multiple requests over one connection; `subscribe`
  converts the connection to a one-way event stream (further request
  lines from that client are ignored).

### Actions

The string goes through the SAME `parse_action` as config binds —
anything bindable is invocable (`grow-x`, `submap:resize`,
`toggle-float`, `quit`, …), then the same `handle_action`. Response
`{"ok": null}` on dispatch, `{"error": …}` for unknown strings (same
message the config parser gives). The action trace logs IPC-dispatched
actions with an `ipc` prefix instead of `key` (a `source` argument on
the logging site — same line format otherwise).

### Queries

| `query` | `ok` payload |
|---|---|
| `windows` | array of `{id, x, y, w, h, floating, fullscreen, focused, title, app_id}` (plane coordinates; hidden tabs have no rect → `null` rect fields; `title`/`app_id` from xdg toplevel state, `null` until set — added post-review on user request, 2026-06-12) |
| `focused` | window id or `null` |
| `viewport` | `{x, y, w, h}` |
| `submap` | active submap name or `null` |
| `mod` | `"alt"` or `"super"` (resolved for the running backend) |
| `version` | crate version string |
| `default-config` | the annotated DEFAULT_CONFIG string |

(`planes`/`tags` arrive with their milestones; the query enum is
non-exhaustive by design.)

### Events (v1)

On `subscribe`, the client first receives one **snapshot** event:
`{"event":"snapshot","submap":null,"mod":"alt","focused":3}` — bars
need no query-then-subscribe dance. Then, as they happen:

| event | payload |
|---|---|
| `submap` | `{"state":"enter","name":"resize"}` / `{"state":"exit"}` |
| `focus` | `{"id": 3}` / `{"id": null}` |
| `window` | `{"id":3,"change":"mapped"\|"closed"\|"float-on"\|"float-off"\|"fullscreen-on"\|"fullscreen-off"}` |
| `config` | `{"change":"reloaded"}` (also fires when a reload changes `mod`; the snapshot's `mod` field is the source of truth — re-query or reconnect) |

Not in v1 (noted for later): viewport/pan events, layout-reflow
events. (Per-window title/app-id was on this list, then added
post-review on user request, 2026-06-12 — see the `windows` query.)
Emission is explicit (`emit(Event)`) at the same call sites as the
action trace — option chosen over snapshot-diffing in sync_layout
(semantically precise; submap/mod aren't in the layout anyway).

## 4. Robustness rules

- A client can never hurt the session: per-client IO errors drop that
  client only; request floods are bounded by calloop fairness (one
  line processed per readiness wake per client).
- Writes are non-blocking with a bounded per-client outbox (256
  events); a subscriber that can't keep up is disconnected with a
  final best-effort `{"error":"lagged"}`.
- The socket failing to bind at startup is a warning, not a crash.
- `action quit` is legal (it's bindable) and performs the normal clean
  shutdown.

## 5. Testing

- `atlas-ipc`: serde round-trip tests for every Request/Response/Event
  shape (these double as the wire-format documentation).
- `atlaswm`: request-string → dispatch unit tests where the pieces are
  pure (action strings reuse the already-tested `parse_action`); the
  query serializers tested against a constructed `Layout`.
- End-to-end: nested session + `atlasctl` smoke in the acceptance
  checklist (action round-trip, query output sanity, subscribe seeing
  a submap enter/exit pair, two simultaneous subscribers, kill -9 a
  subscriber mid-stream).

## Out of scope

- `planes`/`tags` queries and events (M4+), viewport/reflow events
- Lua hooks (same Event enum feeds them later, per core spec §6)
- Bar implementation (consumer, not part of atlaswm)
- Authentication beyond the 0700 runtime dir (single-user socket)
