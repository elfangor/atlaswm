# M4-rules — Window rules + auto-tagging: design

**Date:** 2026-06-13 · **Status:** proposed (user-approved architecture +
defaults). Implements core-spec §4 window rules: "Window rules (app-id/title)
can override target plane, tags, floating, size, open-as-tab." Folds in the
auto-tagging that was originally bundled into M4b and deferred to a dedicated
rules milestone.

The matcher built here (`RuleMatcher`) is the shared piece the later
**plane-anchors** work reuses (spawn-at-anchor by app-id/title); this
milestone builds it once, generically.

## 0. Decisions (locked with the user, 2026-06-13)

- **v1 action set:** the full §4 list — `plane`, `tag`, `float`, `size`,
  `open-as-tab`.
- **Matching:** **regex** on `app-id` and `title` (niri/Hyprland-style); adds
  the `regex` crate to the `atlaswm` shell (`atlas-layout` stays pure).
- **Multi-match:** **cascade** — every matching rule applies in document
  order; scalar actions are last-wins, `tag`s union.
- **Architecture: A (map-on-commit / deferred placement).** `new_toplevel`
  stops placing the window; placement moves to the first commit, where
  `app_id`/`title` exist. **This is the high-risk piece** — it reworks the
  initial-configure timing (historically finicky here: the tab-hidden
  first-commit case) — and the plan isolates + tests it first.

## 1. The map-on-commit refactor (architecture A — the foundation)

Today (`handlers/xdg_shell.rs`): `new_toplevel` allocates an id via
`active_plane_layout_mut().insert_window()`, pushes to `self.windows`, sets
`window_plane`, and `sync_layout()`s — all **before** the client has sent
`set_app_id`/`set_title`. The first real configure goes out on the first
commit. So rules (which need app-id/title) cannot run at `new_toplevel`.

**New flow** (keeps the current two-commit configure rhythm — lowest
deviation from the proven path):

- **`new_toplevel`:** create the `Window`, **snapshot the spawn `InsertMode`**
  (`std::mem::take(&mut self.next_insert)`), and park both in a holding pen
  `AtlasState.unmapped: Vec<(Window, InsertMode)>`. Do **not** allocate an id,
  touch any layout, set `window_plane`, send a configure, or `sync_layout`.
  (Snapshotting the mode at creation keeps a per-spawn chord bound to *its*
  window even if a second spawn races in before this one maps.)
- **`handle_commit` — new parked block, runs first.** Find the parked entry
  whose toplevel surface == the committing surface:
  - **`!initial_configure_sent`** (the client's initial no-buffer commit):
    `toplevel.send_configure()` — the bare initial configure, exactly as the
    existing block does today for mapped windows. Stay parked.
  - **else** (the first post-configure commit — the client is attaching its
    buffer, so `app_id`/`title` are set): **map it**:
    1. Read `(title, app_id)` via the existing `toplevel_meta` helper in
       `ipc.rs` (promote it to `pub(crate)` and reuse).
    2. `let resolved = rules::evaluate(&self.config.rules, app_id, title)`
       (§3, pure).
    3. **Enact** `resolved` + the snapshot mode (§4): allocate the id on the
       target plane's layout, place as column / tab / float, set float size,
       set `window_plane[id] = target_plane`, apply tags.
    4. Move the `Window` into `self.windows`, emit `window mapped`, trace,
       `sync_layout()` (the real size goes out as the follow-up configure
       since the initial one is already sent — a normal double-configure).
    5. Drop the entry from `unmapped`.

- **Why no configure at `new_toplevel`:** the bare initial configure still
  comes from `handle_commit` on the client's first (no-buffer) commit, exactly
  as today; only the *placement* moves later. This preserves the rhythm the
  current code relies on and means mapping triggers on the **second** commit
  (the first with `initial_configure_sent == true`), which by protocol is the
  buffer commit — no buffer-presence probe needed.

- **The tab-hidden first-commit case** (the historical bug the current
  comment guards): a window whose buffer commit arrives while it would be
  hidden behind a tab still maps correctly because the parked block keys off
  `self.unmapped` membership, not Space visibility — same robustness the
  current code has, preserved.

- **Destroy before map:** if a parked window's toplevel is destroyed before
  its first commit, drop it from `self.unmapped` (no id was ever allocated,
  no layout/`window_plane`/tags to clean). `toplevel_destroyed` checks
  `unmapped` first, then the mapped path.

## 2. Config — the `rules` section

```kdl
rules {
    rule {
        match app-id="^(firefox|chromium)$"
        plane 2
        tag "web"
    }
    rule {
        match title=".*Picture-in-Picture.*"
        float #true
        size 480 270
    }
    rule {
        match app-id="Slack"
        open-as-tab #true
        tag "comms"
    }
}
```

**Parsing (`config.rs`):**

- `Config.rules: Vec<Rule>` (new field; empty by default — `DEFAULT_CONFIG`
  carries a fully-commented example block, no active rules).
- Each `rule { … }` node:
  - exactly one `match` child node with attributes `app-id` and/or `title`,
    each a regex **string**; **at least one** required (a `rule` with no
    `match`, or a `match` with neither attribute, is a config error). Both
    present ⇒ the window must match **both** (AND).
  - action child nodes: `plane <N>` (i32 ≥ 1), `tag "<name>"` (repeatable;
    parsed/trimmed like `tag-add:` — non-empty), `float #true|#false`,
    `size <W> <H>` (two i32 > 0), `open-as-tab #true|#false`.
  - Unknown action nodes → config error (named, so a typo is caught, not
    silently dropped — consistent with the strictness elsewhere).
- **Regex compile at parse time:** a bad pattern makes the whole config parse
  fail → `load_from` keeps last-good and reports (the established
  config-error path; live reload never takes the session down).
- Same-line extra-token caveat noted in the roadmap (`step-px 80 step-share`)
  applies to `plane`/`size` too; the crate-wide single-arg guard is still a
  later polish pass, out of scope here.

## 3. Matcher + evaluation — `atlaswm/src/rules.rs` (pure, unit-tested)

A new focused module, shell-side (regex on app-id/title is shell concern;
`atlas-layout` stays geometric — same boundary tags live on).

```rust
pub struct RuleMatcher {        // reused later by plane-anchors
    pub app_id: Option<Regex>,
    pub title: Option<Regex>,
}
impl RuleMatcher {
    // None field = wildcard; Some = must match (is_match). A missing
    // window app_id/title (Option<String> == None) only matches a None
    // (wildcard) field — a regex field requires the string to be present.
    pub fn matches(&self, app_id: Option<&str>, title: Option<&str>) -> bool;
}

pub struct Rule { pub matcher: RuleMatcher, pub actions: RuleActions }

pub struct RuleActions {        // each action optional
    pub plane: Option<i32>,
    pub tags: Vec<String>,
    pub float: Option<bool>,
    pub size: Option<(i32, i32)>,
    pub open_as_tab: Option<bool>,
}

#[derive(Default)]
pub struct ResolvedRule {       // the cascade result
    pub plane: Option<i32>,
    pub tags: Vec<String>,      // union, de-duplicated, insertion order
    pub float: Option<bool>,
    pub size: Option<(i32, i32)>,
    pub open_as_tab: Option<bool>,
}

// Fold every matching rule in document order. Scalars: last writer wins
// (a later rule's Some overrides an earlier Some; None never clears).
// tags: union. Pure — no Smithay, no state.
pub fn evaluate(rules: &[Rule], app_id: Option<&str>, title: Option<&str>)
    -> ResolvedRule;
```

`evaluate` lives here and is the **only** rules logic that needs unit tests
(cascade order, union, AND-match, wildcard, regex hit/miss, no-match ⇒
`ResolvedRule::default()`). Compiling `Config.rules` into `Vec<Rule>` happens
in `config.rs`; the `RuleMatcher`/`Rule`/`ResolvedRule` types live in
`rules.rs` so config and the apply-site share them.

**`PartialEq` note:** `Config` derives `PartialEq` (and `Vec<Rule>` becomes a
field). `regex::Regex` is `Clone`/`Debug` but **not** `PartialEq`, so
`RuleMatcher` (and thus `Rule`) gets a **hand-written `PartialEq`** comparing
the regex **source strings** (`Option::map(Regex::as_str)`) rather than the
compiled automata. This keeps `Config`'s derives intact (live reload is
mtime-based, but the derive is still relied on elsewhere) and makes rule
equality intuitive (same pattern text ⇒ equal).

## 4. Enacting a `ResolvedRule` at map-time (`state.rs`)

`AtlasState::map_window(window, app_id, title)` — called from the first-commit
map step. Resolves, then:

1. **Target plane** = `resolved.plane` (1-based → `PlaneId`, **autocreate the
   gap** exactly like `switch_plane_n`) if set, else `self.active`. **Absolute
   and non-following** — the window opens there in the background; `self.active`
   is unchanged (mirrors `move_window_to_plane`). The id is allocated on the
   target plane's layout.
2. **Placement** into that plane's layout. All three mint the id on the
   target plane's id-base and place **relative to that plane's own focus**
   (its current focused column/container — not the active plane's), so the
   window appears next to whatever is focused *there*; global focus is
   unchanged when the target isn't the active plane.
   - `float #true` (or a client-requested float) → insert as a **float** via
     a new thin layout method `insert_float(rect) -> WindowId` (the
     new-window analog of `add_float`: mints the next id and places it as a
     focused float at `rect`). `rect` is `resolved.size` centered in the
     plane's visible region, or a default centered float rect if `size` is
     unset. `float #true` **overrides `open-as-tab`**.
   - else `open-as-tab #true` → `insert_window_below()` to stack into the
     focused column, then ensure the column is presented as tabs
     (`toggle_tabbed()` if it isn't already). If the target plane is empty
     (no focused window to stack under), fall back to `insert_window()` (a
     new column).
   - else → **new column** (today's default `insert_window()`).
   - An **explicit per-spawn insert chord** (`next_insert` ≠ `Column`, from
     Alt+Ctrl+Return/+Shift) **overrides** the rule's column/tab choice
     (immediate user intent > static rule); the rule's plane/tags/float/size
     still apply. `next_insert` is consumed at map-time now (not at
     `new_toplevel`).
3. `window_plane[id] = target_plane`.
4. **Tags:** `self.window_tags[id]` = `resolved.tags` (union already
   de-duplicated). Emits the same `tag added` IPC events as manual tagging,
   one per tag.
5. **Size for tiled** windows: deferred — `size` only affects floats in v1
   (tiled width/height-via-rule is out of scope, noted §6).
6. Push into `self.windows`, emit `window mapped`, `sync_layout()`.
7. **Trace:** `rule matched <id> app-id=<app_id|-> title=<title|-> ->
   plane=<n> tags=[a,b] float=<bool> tab=<bool>` (one line; only when any
   rule matched, else a plain `window <id> mapped` as today).

## 5. IPC

**None new.** The resolved `plane`, `tags`, and `floating` already surface on
`query windows`; a bar re-derives everything from there. No `query rules`
(rules are static config; dumping config is a separate future `atlasctl`
nicety). The existing `window mapped` and per-tag `tag added` events fire from
the map step, so a subscriber sees the window appear already-tagged on its
target plane.

## 6. Edge cases

- **No rule matches:** `ResolvedRule::default()` → today's behavior exactly
  (new column on the active plane, no tags, tiled). Zero behavior change for
  users with no `rules` block.
- **Window with no app_id and no title** (both `None`): matches only
  wildcard-field rules; a rule with any regex field misses it. Maps as a
  plain column (default).
- **`plane N` to a not-yet-existing plane:** autocreated (like
  `plane-switch:N`), window lands there, you stay put.
- **Rule sends a window to the active plane** (`plane` == current): identical
  to no plane rule — just a column/tab/float on the current plane.
- **`float #true` + `size`:** float at that size, centered. **`size` without
  `float`** on a window the client tiles: ignored in v1 (float-only size).
- **`open-as-tab` + `plane N`:** tabs into the **target plane's** focused
  container; empty target plane → new column there.
- **Live reload:** rules apply only to windows mapped **after** the reload;
  already-mapped windows are untouched (no dynamic re-eval — out of scope).
- **Title changes after map** (clients update titles): the window was already
  placed; no re-evaluation (out of scope).
- **Bad regex in a reloaded config:** parse fails → last-good config stays →
  rules unchanged; the error is reported, session survives.
- **Scratchpad/overview interaction:** mapping always targets a **real
  plane**; a spawn while gathered/summoned already lands on the real plane
  (existing behavior) — rules choose *which* real plane, same as today's
  active-plane default. Entering overview/gather/summon is unaffected.

## 7. Testing

- **`atlas-layout`:** one new geometric method `insert_float(rect) ->
  WindowId` (no rules awareness — the boundary holds). Unit-test it: it mints
  a fresh id, the window is floating with the given rect (`float_rect(id) ==
  rect`), and it becomes the focused window — mirroring the existing
  `add_float` test.
- **`atlaswm/src/rules.rs` (pure, the real coverage):**
  - `RuleMatcher::matches`: app-id only / title only / both (AND) / wildcard
    (None field) / regex hit + miss / `None` window field vs a regex field
    (miss) vs a wildcard field (hit).
  - `evaluate`: no rules ⇒ default; single match maps actions through;
    cascade last-wins on a scalar; tag union + de-dup across two matching
    rules; a non-matching rule contributes nothing; document order respected.
- **`config.rs`:** a `rules` block parses into the expected `Vec<Rule>`
  (one with both match fields, one with each action); a `rule` with no
  `match` is an error; a bad regex is an error; an unknown action node is an
  error; the default config's commented example does not create active rules.
- **Manual (acceptance — the map-on-commit refactor + enact are shell-side):**
  1. With no `rules` block: spawn windows — unchanged (column on active
     plane). *(Regression gate for the refactor.)*
  2. `rule { match app-id="kitty" tag "term" }` → spawn kitty →
     `query windows | jq '.[].tags'` shows `term`, and a `subscribe` shows
     `tag added`.
  3. `plane 3` rule → the window opens on plane 3 (you stay on the active
     plane; `query windows` shows its `plane` = 3); `Mod`-switch to 3 to see
     it.
  4. `float #true` + `size 480 270` rule → the window opens floating at
     480×270, centered; `query windows` shows `floating: true`.
  5. `open-as-tab #true` rule with a focused container present → the window
     joins as a tab; with an empty plane → a new column (fallback).
  6. Two rules matching one window (e.g. app-id rule + title rule) → cascade:
     both planes/tags merge per last-wins + union; trace shows
     `rule matched …`.
  7. A bad regex in the config → session survives on last-good, error
     reported; fix it, live-reload, new spawns obey the rule.
  8. Spawn with an explicit insert chord (Alt+Ctrl+Return) on a window that
     also has an `open-as-tab` rule → the chord wins (column/split), the
     rule's tags/plane still apply.

## Out of scope (later / other milestones)

- **Spawn-at-anchor** rules (`open at anchor "mail"`) — the **plane-anchors**
  milestone; reuses `RuleMatcher` from here.
- **Catch-all / `exclude` matches**, and **multiple `match` nodes** (OR) per
  rule.
- **Dynamic re-evaluation** on app-id/title change, and reload re-applying to
  existing windows.
- **Tiled width/height** rules (`width`/`height` for non-floats).
- **XWayland** window-class/instance matching (the XWayland milestone).
- A `query rules` / `atlasctl dump-config` IPC surface.
- The crate-wide single-argument KDL guard (separate config-hardening pass).
