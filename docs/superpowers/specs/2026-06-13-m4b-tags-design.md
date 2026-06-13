# M4b — Tags: design

**Date:** 2026-06-13 · **Status:** proposed (user delegated implementation
while testing; decisions are my best-judgment defaults, OPEN items flagged
for confirmation).

## Scope refinement of the M4 decomposition

The M4a spec listed M4b as "tags + window-rule auto-tagging". **Refining:**
M4b is **manual tags only** (the data model, tagging verbs, query/IPC).
**Auto-tagging moves to a dedicated window-rules milestone** alongside the
rest of core-spec §4's rules (per-app target plane / floating / size /
open-as-tab) — building a partial rules engine just for tags now would be
thrown away when the full engine lands. Updated decomposition:

- M4a — multiple planes ✅
- **M4b — tags (manual): labels on windows, query/IPC (this doc).**
- M4c — gather / summon (scratchpad verbs over a tag).
- M4d — global overview.
- M4-rules — window rules (auto-tag + plane/float/size/tab targeting),
  shares the matcher with the plane-anchors work.

## 1. Model

Tags are **labels**, orthogonal to planes and to layout geometry — a
window's tags never affect where it sits. So tags live **shell-side**,
not in the pure `atlas-layout` crate (which stays purely geometric):

- `AtlasState.window_tags: HashMap<WindowId, BTreeSet<String>>` — each
  window's tag set. `BTreeSet` gives sorted, deduped, deterministic
  output (stable IPC/trace). A window absent from the map (or with an
  empty set) is untagged.
- A tag has no independent existence — it's just a string some windows
  carry. `query tags` is a **live aggregation** over `window_tags`; when
  the last window with a tag loses it (untagged or closed), the tag
  simply stops appearing. No tag registry, no cleanup bookkeeping beyond
  dropping a window's entry on close.
- Tag names: any non-empty string. Trimmed of surrounding whitespace;
  empty/whitespace-only is rejected by the verbs. (No reserved
  characters — the verb arg is everything after the first `:`.)

## 2. Verbs

Bindable + IPC-invocable (one-Action-enum rule), parsed like
`plane-switch:<n>` (everything after the first `:` is the argument):

- `tag-toggle:<name>` — toggle `<name>` on the focused window.
- `tag-add:<name>` / `tag-remove:<name>` — explicit set/unset.
- `tag-clear` — remove ALL tags from the focused window (no arg).

All no-op (cleanly) when nothing is focused. Operate on the **globally
focused** window = the active plane's focused window. (Tagging a window
on a non-active plane is not reachable by keybind in M4b — you'd switch
to it first; IPC could target by id later, out of scope now.)

## 3. Default binds (**OPEN** — deferred, like the plane quick-binds)

Tags are user-specific strings, so the default config can't know tag
names. M4b ships **no active default tag binds** — the mechanism is
complete via `atlasctl` and user config. DEFAULT_CONFIG gets a
**commented example** only:

```kdl
// Tags are free-form labels. Bind whatever you use, e.g.:
//   "Mod+F1" "tag-toggle:work"
// or a submap of them. (atlasctl action tag-toggle:work works too.)
```

Rationale: avoids guessing tag names and re-hitting the azerty
punctuation/digit trap; the tag-bind UX belongs to the keybind-redesign
pass. (If the user wants a working demo submap, that's a one-line add on
confirmation.)

## 4. IPC

- `query tags` → `[{name, windows}]` — every tag currently in use and how
  many windows carry it, sorted by name (new `TagInfo` type in
  `atlas-ipc`). Empty list when nothing is tagged.
- `query windows` → each `WindowInfo` gains `tags: Vec<String>` (sorted;
  empty for untagged). Added after `plane`.
- New event `{"event":"tag","id":N,"tag":"work","change":"added"|"removed"}`
  on every tag mutation (one event per tag changed; `tag-clear` emits one
  `removed` per tag it dropped).
- The verbs are IPC-invocable for free (through `parse_action`).
- Trace logs tag verbs with the outcome (`tag toggle work on 3 -> added`).

## 5. Lifecycle

- **Window close**: drop its `window_tags` entry (in `toplevel_destroyed`,
  beside the `window_plane` cleanup). Emit no per-tag `removed` events on
  close (the `window closed` event already tells consumers the window and
  its tags are gone — a bar re-derives `query tags` from remaining
  windows).
- **Plane move / float toggle / fullscreen**: tags are independent of all
  of these — no interaction, tags ride with the window by id.

## 6. Testing

- `atlas-ipc`: round-trip tests for `TagInfo`, the `tags` field on
  `WindowInfo`, the `tag` event.
- `atlaswm`: pure helpers tested where possible — a `toggle_tag` /
  `tags_json` / `tags_query` builder over a `HashMap`/window list
  (mutation logic and the aggregation are pure on their inputs); verb
  parsing (`tag-toggle:work`, `tag-clear`, rejection of empty name).
- Acceptance: tag a window via `atlasctl action tag-toggle:work`;
  `query windows | jq '.[].tags'` shows it; `query tags` aggregates;
  `tag-clear` empties it; `subscribe` streams `tag` added/removed;
  closing a tagged window drops it from `query tags`; a tag carried
  across a plane move (M4a) stays on the window.

## Out of scope (later milestones)

- **Auto-tagging window rules** (app-id/title → tags) — the window-rules
  milestone.
- **Gather / summon** over a tag (M4c) — this milestone only stores and
  reports tags; the scratchpad verbs that act on them are M4c.
- Tagging a non-focused / by-id window over IPC.
- Tag-scoped focus/navigation, tag colors, per-tag config sugar
  (`scratchpad = true`) — M4c / appearance work.
