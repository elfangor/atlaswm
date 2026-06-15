# Submap UX: one-shot + toggle-exit — design

**Status:** approved (brainstorm 2026-06-15), pending spec review.

**Context:** Two general improvements to submaps (the modal keysym→action tables
entered with `submap:<name>`, Escape always exits). Requested while designing
the disconnected-groups feature so a future "groups" submap feels right, but
they're **independent of the layout refactor** — pure input/config layer, and
they benefit every submap (resize, planes, …). Built as its own small cycle
before the big groups work.

## Goal

1. **One-shot submaps** — an opt-in per-submap flag so the submap exits after its
   first bound action (e.g. a groups submap where each key is a discrete jump),
   while sticky stays the default (resize wants repeated `h`/`j`/`k`/`l`).
2. **Toggle-exit** — the same shortcut that entered a submap also exits it, on
   top of Escape.

## One-shot submaps

**Config.** A submap node gains an optional `oneshot=#true` property:

```kdl
submaps {
    groups oneshot=#true {
        "n" "group-next"
        "p" "group-prev"
    }
    resize { "h" "shrink-x"  … }   // no flag → sticky, as today
}
```

Default `#false` (sticky). Storage changes from `Vec<(String, Vec<Bind>)>` to a
small struct:

```rust
pub struct Submap { pub binds: Vec<Bind>, pub oneshot: bool }
// Config.submaps: Vec<(String, Submap)>
```

`Config::submap(name) -> Option<&Submap>` (call sites read `.binds` for lookup,
`.oneshot` for the exit decision). The `oneshot` flag rides each submap through
merge/resolve like the binds.

**Behavior.** In a submap with `oneshot`, once a *bound action* runs, the submap
exits — the same teardown as Escape (clear `active_submap`, emit the `submap`
`exit` IPC event, trace). Escape still exits. An *unbound* key still swallows and
keeps the submap active (modal; you're never trapped — Escape or a valid key
proceeds). If the bound action itself changes the submap (e.g. `submap:<other>`
or `submap-exit`), that wins — the one-shot exit only fires when the same submap
is still active after the action ran.

## Toggle-exit

While submap `name` is active and a press does **not** match the submap's own
binds, the input layer checks the **root** binds: if the press maps to
`submap:<name>` (the very shortcut that entered this submap), it **exits**
instead of being swallowed — so e.g. `Mod+r` enters the resize submap and
`Mod+r` again leaves it. Escape continues to exit unconditionally.

Only the **active** submap's own enter-bind toggles. A press mapping to a
*different* submap's enter-bind stays swallowed (modal) for now; direct
submap→submap switching is a possible later add.

## Implementation surface

- `config.rs`: parse `oneshot` on submap nodes (a property; allowed alongside the
  existing children); the `Submap` struct + threading through
  `ScalarOverrides`/merge/resolve and `submap()`; update the (few) `submap()`
  call sites + tests.
- `input.rs`: in the submap branch of the key filter — after the submap's own
  bind lookup misses, resolve the press against the root binds and exit if it is
  `Submap(active_name)` (toggle-exit). In the action-dispatch path, exit after a
  bound action when the still-active submap is `oneshot`.
- DEFAULT_CONFIG / config-reference: a commented `oneshot` example + a note that
  a submap's enter-bind toggles it (drift-guarded).

## Testing

- **config (unit):** `oneshot=#true` parses to `Submap.oneshot == true`; absent →
  `false`; a submap's binds still parse alongside the flag.
- **input behavior** (one-shot exit after an action; toggle-exit on the enter
  bind) is key-filter logic — partly display-gated, but the toggle resolution is
  a config lookup the plan can exercise where feasible; otherwise it's in the
  manual feel-test.
- Gate: build + clippy + workspace tests; no `cargo fmt`.

## Out of scope

- Per-*action* one-shot (the flag is per-submap).
- Submap→submap switching via enter-binds (only the active one's toggles).
- Auto-exiting a one-shot submap on an *unbound* key (it swallows; Escape exits).
