# Website and docs redesign — design

Owner brief, 2026-12-05 (pasted in French, after the external review). This
document turns it into something a builder can plan from. It reorganises the
content and the navigation of `website/` (Zola, EN/FR/ES). It is not a visual
redesign and adds no compositor feature.

## Intent

Someone landing on atlaswm.elfangor.fr should understand atlaswm in about 20
seconds and, once the build is done, feel the difference within five minutes
of trying it nested, without reading the manual first. What a real login
session needs is documented separately, and the site promises no more than
what was verified.

The moment to sell is not "it also scrolls vertically". It is: **I zoom out, I
see my real windows, I find the one I wanted.** The zoom already plays the
role of a map; no minimap or new feature is needed to tell that story.

The editorial rule: the home page shows *why* to try atlaswm; the docs explain
*how* to use it.

## Goals

- A visitor can go from the home page to a running nested session, open
  windows, zoom out and back, and quit, with no help. Target: five minutes
  after the build.
- Every "Try" link (home page, navigation, README) leads to the same path: the
  First run page.
- From the docs index, two clicks reach the keybindings, multi-monitor setup,
  screen sharing, and how to go back to the previous session.
- A Compatibility page answers "does this work for me?" with what was really
  verified, nested and on DRM, and on which hardware.
- The README stops being a third manual: it introduces, pins the try command,
  and points to the site.

## Non-goals

- No visual redesign: same theme (dark Catppuccin Mocha), same Sass, same
  components.
- No search, minimap, or other new feature. Search is added later only if
  people testing the reorganised docs still can't find things.
- No new video recording (owner decision: reuse the spatial clip).

## Anti-goals (failures even if it "works")

- A broken or changed URL, in any language. Every existing page keeps its
  address; every anchor that is linked to keeps working.
- A Compatibility cell that says "yes" because a protocol exists rather than
  because someone checked it.
- A tutorial key that is not a default bind of the release the page documents.
- A home page that asks for config (KDL) before the visitor has tried
  anything, or shows `mod "super"` in a first-try example.
- Docs that teach Super as the nested default to work around a host that
  steals Alt.

## Constraints

- Zola 0.22.1 (the pinned Docker image; local Zola 0.23 rejects the
  templates). `zola check --skip-external-links` must pass.
- EN, FR and ES change together in any step that touches the main navigation
  or the home page. Verbs, config keys and commands stay as they are in every
  language; translations explain what they do. Stable terms: plane / view /
  screen (EN), plan / vue / écran (FR), plano / vista / pantalla (ES).
- Existing docs tests keep passing (`website_config_snippets_parse`, the
  changelog mirror, the README tag test).
- The pinned command is `nix run github:elfangor/atlaswm/v0.2.1` until release
  0.2.2, which ships this redesign (see the owner answers below). The default binds are identical between v0.2.1 and master (checked
  2026-12-05), so the pinned build matches the pages. The site is redeployed
  at each release (CONTRIBUTING step 6), so it documents the tag.
- Nothing is pushed or deployed without the owner's go-ahead.

## Approaches considered (navigation without changing URLs)

1. **A family tag in each page's front matter** (chosen by the owner):
   `[extra] family = "start" | "learn" | "reference" | "resolve"`. The sidebar
   template groups pages under four headings, ordered by the existing `weight`
   inside each group. URLs, translations and links are untouched; a new page
   needs one line.
2. Zola subsections per family (`/docs/start/first-run/`): native grouping,
   but every URL changes, so ~20 pages × 3 languages of aliases and every
   internal link rewritten. Ruled out by the brief.
3. A hand-written sidebar list in the template: quick, but titles duplicated
   per language and every new page means a template edit.

## Decisions

### The families

| Family | Pages, in order | Rule |
|---|---|---|
| Start | First run → Installation → Compatibility (new) | One recommended action at a time. Nested first; installing as a session only if the reader wants it. |
| Learn | Mental model → Recipe: spatial hub → niri-like → i3/sway-like → driftwm-like | Explain with a visible result. The spatial recipe first; familiar recipes second. |
| Reference | Keybindings → Configuration → Multiple monitors → Input devices → Look and animations → Apps and games → Locking and the session → Integration → Concepts → Feature overview | One fact, one canonical place; other pages link to it. |
| Resolve | Troubleshooting → Changelog | Symptom as the heading, short diagnosis, expected result, then where the logs are and how to report. |

The docs index (`_index.*.md`) is rewritten to match: it no longer asks to
read the mental model first; it shows the Start path as the first thing, then
one line per family. The sidebar shows the four family headings (translated
UI strings).

Concepts stays a reference page. The two definitions a first run needs (plane,
view) move into First run itself.

### Main navigation (every page)

`Try` · `Docs` · `Compatibility` · `GitHub`, then the language switcher, kept
visually secondary. `Try` goes to First run in the current language. GitHub
stays reachable but is no longer the second most prominent button on the
first screen. The current anchors (The idea, Workflows, Features, Demos) go.
The switcher already keeps the matching page (it resolves the page's
translations); this is to be checked after the change, not rebuilt.

### First run (the try path)

Rewritten on one template, used for every step:
**starting point → key or command → what you should see → if it doesn't
happen.** Name the mode and the layout whenever they change the result. The
first place where it matters says: "`Mod` is Alt nested and Super in a
session (with the default `mod "auto"`)".

1. **Before you start.** A graphical session; a supported terminal ($ATLASWM_TERM,
   else foot, alacritty, kitty or weston-terminal); the pinned
   `nix run github:elfangor/atlaswm/v0.2.1`, with a note that the first build
   takes a while. Secondary choices, visibly secondary: "Already cloned?"
   (`nix develop -c cargo run -p atlaswm`) and "Without Nix?" (a link to the
   installation page's Debian section). No system install commands on the main
   path. The empty screen before the first window is normal: say so.
2. **Two terminals.** `Mod+Return` opens one; `Mod+Shift+Return` stacks the
   next below the active window.
3. **The click.** From those two windows, move the active one to another row
   with the move key (`Mod+Shift+j` from the lower cell starts a new row
   below; the builder confirms the exact key and result nested, see
   Verification). Then zoom out to the whole plane (`Mod+z` until the plane
   fits) and back (`Mod+Shift+z`). The reverse key is always written next to
   the forward one.
4. **Your bearings.** `Mod+F1` shows every bind; `Mod+Shift+e` quits (the
   windows are asked to close first; a second press quits at once). If Alt
   does nothing: click inside the nested window first, and check that the host
   compositor isn't taking the shortcut. Do not suggest switching to Super.
5. **What next?** Two ways out: "Rebuild the spatial desktop" (the spatial hub
   recipe) or "Try it as your session" (Installation). No config writing is
   asked before this point.

The current sections on tabs, floating, fullscreen, widths and mouse drags
move to the Keybindings page if they aren't already there, so nothing is lost.

### Home page

Sections, in order (all text through translated UI strings, three languages):

1. **Message and demo.** Title, lede and line below (EN wording is the
   builder's translation of the brief's French; FR uses the brief's text
   as is):
   - FR: « Votre bureau, sans bords. » / « Placez vos fenêtres côte à côte ou
     au-dessus les unes des autres. Dézoomez d'un geste pour voir tout le
     plan, puis revenez là où vous voulez travailler. » / « AtlasWM est un
     compositeur Wayland. Essayez-le dans une fenêtre, sans remplacer votre
     session actuelle. »
   - Primary button "Try it in a window" → First run. Secondary "Watch the
     demo" only if the video isn't visible on the first screen (on phones).
   - The video is `static/video/recipe-spatial.mp4` (owner decision: reuse).
     It gets a poster image (a frame where the whole plane is visible, taken
     from the clip), a one-line caption naming what happens and its keys, and
     no autoplay under `prefers-reduced-motion: reduce` (the poster shows
     instead). The caption describes the action without needing the video.
   - The four "pills" (session, stack, NVIDIA/Intel, license) go: inventory
     belongs to Features and Compatibility.
2. **The model in three lines.** Plane: where the windows live. View: what
   the screen shows. Zoom: how you find your windows again. Link to the
   mental model for the rest.
3. **A spatial use case.** Code in the middle, the docs below it, the chat to
   its right: why keeping fixed places is useful. No KDL. Link to the spatial
   hub recipe. Illustration: an existing asset (builder's choice among
   `static/img/` and the shots), or none.
4. **Try, then maybe install.** Two cards. "Try it nested (recommended)": the
   pinned command and a link to First run. "Use it as your session (DRM/KMS)":
   what it needs, a link to Compatibility, and how to go back to your previous
   session.
5. **The rest.** Three plain links to the niri-like, i3/sway-like and
   driftwm-like recipes, then the feature overview and the changelog.

Removed from the home page: the idea section (strip-vs-plane SVG), the
workflows grid with its four clips, the features grid, the demos section, and
the "Get started" block with its `mod "super"` KDL snippet. Their now-unused
translation keys are deleted from `config.toml` in all three languages. The
clips and images stay in `static/` (the recipes use them).

Phones: the title, the button and the three-line model must read on a narrow
screen without the video. The page stays useful with the video off.

### Compatibility (new page, Start family)

`content/docs/compatibility{,.fr,.es}.md`. Feature overview links to it from
its top. Two parts:

**Matrix** — Feature | Nested | DRM/KMS | Needs / limits. "Not verified" is a
valid answer and is used whenever nobody checked. Capture is split into three
rows: capturing a monitor, sharing through the portal, sharing one window.
The page links to Apps and games (the one-window limit) and to Troubleshooting
(portal setup) rather than repeating them. Draft from the project records,
**to be confirmed by the owner before publication**:

| Feature | Nested | DRM/KMS | Source |
|---|---|---|---|
| Tiling, pan, zoom, planes, overview | yes | yes | daily use |
| Several monitors, modes (144 Hz), rotation | one window = one output | yes: two monitors, 144 Hz on DP-1 | TTY check 2026-12-04 |
| Monitor hotplug | — | shipped 2026-06-26; hardware check to confirm | history |
| Variable refresh rate | — | not verified | — |
| Suspend and resume | — | not verified | — |
| XWayland apps and games | yes | yes | X11 game focus validated 2026-12-04 |
| Capture a monitor (grim, wf-recorder) | no (refused nested) | yes | confirmed 2026-06 |
| Share a screen through the portal (browser, Meet) | no | worked 2026-06; to re-confirm after the 2026-12-05 portal fix | history, memory |
| Share one window | no | no (needs ext-image-copy-capture) | roadmap |
| Lock screen, auto-lock | to confirm | yes | daily use |
| Touchpad gestures | no (DRM only) | to confirm | FUNC-09 |
| Touchscreen | no | not verified (built 2026-12-05) | — |
| Drawing tablet | to confirm | to confirm | FUNC-34 |
| Direct scan-out (fullscreen performance) | — | not verified (`test-scanout.sh` pending) | — |

**Tested on** — one row per machine: version (tag or commit), distribution,
GPU and driver, mode, and the scenarios actually checked. "It starts" is not
"VRR, hotplug and resume validated". Draft: the author's desktop (NVIDIA RTX
3080, open module 615.78.08, NixOS, two monitors, DRM daily session); the
author's laptop (Intel, Debian forky/sid, DRM through GDM; last run was a July
build, a reinstall from master is pending). The version per machine comes from
the owner.

**Known limits** — a short list here (one-window sharing, no tearing control,
nested has one output), each linking to the page with details.

### Installation

Starts with "keep your current session available" and explains what the TTY
test does to the login manager *before* giving its command. Gains a short
"Going back to your previous session" section. Its `nix run` line is pinned
like the others.

### Troubleshooting by symptom

Headings become symptoms ("The cursor is a plain X arrow", "Screen sharing
shows nothing", "Alt does nothing in the nested window"…), each with a short
diagnosis, what you should see once fixed, and where the logs are
(`$XDG_STATE_HOME/atlaswm/session.log`, `debug { trace #true }`) and how to
report. Every heading that is linked to today keeps its old id with Zola's
`{#old-id}` syntax: `#nvidia`, `#screen-sharing`, `#xwayland-app-issues`,
`#cursor-looks-like-a-plain-x-arrow` (and their FR/ES equivalents if linked).

### README

The README stops teaching keys. It keeps: the intro, a short "Try it in a
window first" with the pinned `nix run` line (its tag test stays) and a link
to First run, a short status, the pointer to the session install, the docs
list, development and license. The quick-start table and its test
(`the_readme_quick_start_teaches_the_default_binds`) are removed: First run
owns the tutorial and gets its own test. The long sections (configuration
notes, submaps, resizing, zoom, planes, overview, tags, gather, summon, IPC)
are removed after a coverage check: any fact found only in the README moves to
the matching site page first (EN, then FR and ES).

### Tests (next to the existing docs tests)

- Every `Mod+…` key written on the First run pages (three languages) and the
  home page is bound in `DEFAULT_CONFIG`.
- Every pinned `github:elfangor/atlaswm/vX.Y.Z` (the `nix run` lines in the
  README, home page, First run and Installation, the NixOS flake input) and
  every `git checkout vX.Y.Z`, in all languages, names the newest release in
  `CHANGELOG.md`. Release step 4 in CONTRIBUTING is updated to say "README and
  site".

## Delivery

Three branches, merged in order, each pushed only on the owner's go-ahead.
The owner's main ask, if only one ships: step 1.

1. **Try path.** First run rewritten; pinned command everywhere (home page
   "Get started" block, Installation, README); the `mod "super"` home snippet
   removed; every Try link → First run; README trimmed; the two tests. Done
   when a new user can go from the home page through a nested session (blank
   config) to windows, zoom out and back, and quit, with no help.
2. **Home page.** The five sections above, the video with poster, caption and
   reduced-motion handling, removed sections and their strings. Done when the
   page reads on a phone, works without the video, and respects reduced
   motion.
3. **Navigation and compatibility.** Families in front matter, grouped
   sidebar, new docs index, the Compatibility page, Installation's going-back
   section, Troubleshooting by symptom with old anchors kept. Done when the
   two-click targets are reachable from the index, every old URL and linked
   anchor still resolves, and the switcher keeps the page.

## Verification

- `zola check --skip-external-links` (pinned image) and the workspace tests,
  for each step.
- The First run sequence is checked nested on a blank config, through
  `atlasctl` where keys can't be injected (pointing `$ATLASWM_TERM` at the
  smoke client is one way), and the keys are checked by the test above. The
  owner then runs it once by hand on FR/azerty, nested, before publication.
- An EN read on a phone-sized viewport (Firefox headless screenshots, which
  worked for the docs shots).
- Old URLs: a list of every page URL in the three languages before step 3,
  checked after it.

## Settled after the builder check (Claude's calls, for the owner to check)

- **The Nix command is NixOS-only.** The package finds EGL through
  `/run/opengl-driver`, which only NixOS has; the Installation page already
  says the Nix route is tested on NixOS. First run's "Before you start" says
  so: on NixOS, `nix run`; elsewhere, build from source (the Installation
  page's Debian section). The home page's Try card and the Compatibility page
  say the same. Fixing the packaging for Nix on other distributions (nixGL) is
  a separate idea, not part of this work.
- **The recipes lose their `mod "super"` line** (four recipes × three
  languages). The default `mod "auto"` already gives Super in a session, and
  the line breaks every bind when a nested reader pastes the recipe, which
  First run's "What next?" invites. The Configuration page keeps its
  `mod "super"` example: it documents the option.
- **When the host takes a key** (KDE uses Alt+F1, for example), First run's
  "if it doesn't happen" line says the desktop may own that shortcut and
  points to the Keybindings page. No Super, no KDL. The nested backend doesn't
  ask the host to release shortcuts; that is a possible later improvement.
  Verification nests under the owner's own hosts only.
- **The hero caption** names the spatial hub recipe ("the spatial hub recipe:
  jump between areas, zoom out to see them all, come back") and only default
  keys (`Mod+z` / `Mod+Shift+z`), so the home-page key test applies without
  exemptions and the caption doesn't promise that a blank config looks like
  the clip.
- **Terms:** the pages this work rewrites use plane / view / screen. A pass
  over "viewport", "canvas" and "sheet" in the reference pages is a later,
  separate change.
- **The install paths are pinned too:** the NixOS flake input becomes
  `github:elfangor/atlaswm/vX.Y.Z` with a one-line "drop the tag to follow
  master", and the Debian build gains a `git checkout vX.Y.Z` step. The pin
  test covers these lines as well.

## Left to the builder

- The EN and ES wording of the hero (FR is given), the three-line model, the
  use case, the card texts, and the family headings.
- The poster frame and the illustration for the use case, among existing
  assets.
- The exact symptom headings in Troubleshooting.
- Where each removed README fact lands on the site, within the families above.

## Owner answers after the builder check (2026-12-05)

- **Keyboard layout: say it in the docs.** A nested atlaswm with no config
  uses `$XKB_DEFAULT_LAYOUT`, else US qwerty; it doesn't follow the desktop's
  layout. First run's command carries a layout prefix where the page's
  language implies one (FR page: `XKB_DEFAULT_LAYOUT=fr nix run …`; ES page:
  `XKB_DEFAULT_LAYOUT=es nix run …`), and every language gets a "Not a US
  keyboard?" line explaining the prefix (`de`, `fr`, `es`…). No code change.
  The owner's own check runs with the `fr` prefix.
- **The redesign goes live with release 0.2.2.** None of the unreleased
  changes breaks a config, so it is a patch release. While the three steps
  are built, the pins say v0.2.1 (the tests compare them with the newest
  release in `CHANGELOG.md`); the release commit moves every pin to v0.2.2,
  and the site is deployed at release, documenting exactly the pinned build.
  Pushing the steps to master is fine: it doesn't deploy the site.
- **Commits:** none dated Monday to Friday, 09:00–19:00 Paris. Weekends are
  free.

## Open, for the owner

- Confirm or correct every Compatibility cell marked "to confirm" or "not
  verified", and give the version tested on each machine (asked when step 3 is
  built, with the draft table; the "Tested on" rows name v0.2.2).
