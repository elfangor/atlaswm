# atlaswm website + user docs — design

**Date:** 2026-06-17
**Status:** drafted from a planning session with the user — **pending the user's
review of this spec** before writing the implementation plan.

## Goal

A **dedicated website** that (a) *sells* atlaswm to (dev) friends and (b) hosts the
**user documentation**. Not just docs — a showcase. The through-line that makes it
land: atlaswm is not one more opinionated tiler, it's a **toolbox** — an infinite
2D plane plus configurable primitives (planes, tags, scratchpads, groups, anchors,
zoom/overview, binds/submaps/window-rules) that you **shape into the workflow you
want, or mix several**. "Build your own workflow."

## Audience & tone

**Dev friends — enthusiast / technical.** Assumes Linux/Wayland literacy. Confident,
a little playful, shows config and internals. No hand-holding marketing-speak.

## Positioning / narrative

**Co-lead: the plane + the toolbox.** The infinite 2D plane is the novel *what*
(concrete, visual hook); the toolbox/"build your own workflow" is the *why it
matters* (it bends to you). Hero pairs them; a flagship **"Your workflow, your way"**
section right after the idea delivers the toolbox punch with real workflow recipes.

## Tech & hosting

- **Generator: [Zola](https://www.getzola.org/)** — single-binary Rust SSG; markdown
  for docs, Tera templates + Sass for the landing, builds to a static `public/`.
  Fits the project's Rust/Nix ethos, no `node_modules`. (Landing visuals — CSS/SVG
  concept animations, GIFs, recipe cards — are plain HTML/CSS/JS in templates, so
  Zola covers the showcase as well as the docs.)
  - *Alternative considered:* Astro (fancier landing interactivity, Node toolchain)
    or keep the hand-built HTML landing — Zola is the lean pick. **Confirm in review.**
- **Hosting: Docker container on the user's OVH server.** Multi-stage Dockerfile:
  stage 1 builds with `zola` → static `public/`; stage 2 `nginx:alpine` (or Caddy)
  serves it. Tiny final image. The user wires OVH (reverse proxy / TLS / domain).
- **Repo layout:** `website/` (Zola site: `config.toml`, `templates/`, `content/`,
  `sass/`, `static/`), `website/Dockerfile`, `website/nginx.conf`. User docs are
  authored as markdown under `website/content/docs/` (the source of truth; the
  existing `docs/*.md` — architecture/mental-model/config-reference — are migrated
  / linked in). NOTE: a throwaway `website/index.html` hand-mockup exists from the
  planning session — it's a visual reference only; delete or fold into the Zola
  hero template during build.

## Landing page — sections

1. **Hero** — hook ("Your desktop on an infinite 2D plane — shape it into any
   workflow") + CTAs (Get started, GitHub). *Visual:* the killer GIF — pan the
   plane → zoom to the fit-plane overview. (CSS/SVG concept animation as the
   no-JS / reduced-motion fallback.)
2. **The idea** — traditional workspaces → niri's 1D scrollable strip →
   atlaswm's 2D plane. *Visual:* concept SVG (1D-strip vs 2D-plane) + a pan GIF.
3. **Your workflow, your way (FLAGSHIP)** — the toolbox punch. 4 recipe cards,
   each: name → one-liner → the primitives/config it uses → a GIF. Closes on
   **"…or mix them. Build your own."** Featured recipes (user-picked):
   - **niri-like** — one row, pan X, scrolling columns (atlaswm *is* niri-in-2D).
   - **driftwm-like** — disconnected groups as clusters, pan/zoom/overview between.
   - **i3 / sway-like** — planes as workspaces, recursive splits + tabs, i3 binds.
   - **spatial hub-and-satellite** — anchors + planes: a hub with satellites,
     jump by anchor/mark (atlaswm-native; the wow recipe).
4. **Feature highlights** — scannable grid: 2D tiling · pan/zoom/overview ·
   planes/tags/scratchpads · animations · bars/layer-shell · gaming/X11 ·
   screen-share · live-reloaded config.
5. **Demos** — 3–5 real GIFs of impressive flows not already shown (tiling
   columns/rows/splits/tabs, gather/summon scratchpads, move+resize animations,
   a clean catppuccin desktop).
6. **Get started** — nested in 2 min + session install + a minimal config snippet.
7. **Docs entry** + **Footer** (repo, MIT, credits).

## Docs section — pages (markdown under `content/docs/`)

1. **Introduction & mental model** — plane/viewport, rows/columns/cells/tabs/
   splits/floats (from `mental-model.md`).
2. **Installation** — nested dev (`nix develop` + `cargo run`); session via the
   flake + greeter; NixOS notes (nvidia, the session wrapper).
3. **First run / basics** — spawn, focus (hjkl), move, pan, zoom.
4. **Configuration reference** — the KDL config (from `config-reference.md`,
   kept in sync with `DEFAULT_CONFIG`).
5. **Keybindings & submaps** — default binds, rebinding, submaps (resize/planes).
6. **Concepts** — planes, tags, scratchpads (gather/summon), overview, anchors,
   marks, window rules, groups.
7. **Workflows / recipes** — each featured workflow as a full copy-paste config
   recipe + its GIF + when-to-use. (The landing cards link here.) Bonus recipes
   beyond the 4 featured: dwm/awesome tags+scratchpad, overview-driven.
8. **Bars & integration** — wlr-layer-shell/waybar, the `atlas-submap` module,
   IPC / `atlasctl`.
9. **Troubleshooting / FAQ** — nvidia (EGL/dmabuf/explicit-sync, cursor theme),
   nested-under-Hyprland quirks, screen-share (xdpw), spawn latency.

## Visuals — capture plan (with the user's desktop access)

Real captures beat everything for a WM. Tooling already proven this session:
**grim** (screenshots), **wf-recorder** → **ffmpeg** (video → GIF). A capture
session records, per the shot-list:
- **Core flows:** pan X/Y · zoom ladder → fit-plane overview · multi-plane overview.
- **Per featured recipe** (1 GIF each): niri-scroll · driftwm-clusters ·
  i3-splits/tabs/workspaces · spatial hub anchors.
- **Extras:** spawn columns/rows/splits/tabs · gather/summon · move+resize
  animations · a clean static catppuccin desktop (screenshot).
Optimize GIFs (palette + fps cap) for web weight; keep an mp4/webm alongside for
quality where the section supports `<video>`. Hand-made **concept SVGs** (plane vs
strip; the hero pan) cover what a screenshot can't and serve as motion-reduced
fallbacks.

## Honest engineering note (recipes)

Each workflow recipe must be **validated as actually configurable with today's
atlaswm** (binds/submaps/window-rules/planes/tags/anchors/groups) *before* we film
it. All the primitives ship, so the recipes are config compositions — but capturing
them will reveal how close each *feels* and surface any config gaps as real
follow-ups (useful either way). Don't ship a recipe we can't actually drive.

## Phasing

- **v1:** Zola scaffold + Dockerfile/nginx; the landing (hero, idea, flagship
  workflows with placeholder GIF slots, features, get-started); core docs pages
  (intro, install, first-run, config, keybinds); the 4 recipe pages (text +
  config; GIF slots). Concept SVGs done; real GIFs slotted in after a capture
  session.
- **later:** remaining docs (concepts deep-dive, bars/integration,
  troubleshooting), bonus recipes, search, polish, OVH deploy automation.

## Non-goals (v1)

- A blog / changelog feed. - i18n. - Comments/analytics. - Auto-deploy CI (the
  user deploys the container to OVH manually first; automate later).

## Open items for the review

1. **Confirm Zola** (vs Astro / hand-built landing).
2. Domain / does the user want a specific path layout (e.g. `/` landing, `/docs`)?
3. Anything to add/cut in the section or recipe lists.
