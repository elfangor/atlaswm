# Website and docs redesign — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make atlaswm.elfangor.fr understandable in 20 s and tryable nested in 5 min: one try path (First run), a home page built around "zoom out, see your real windows, go back", docs grouped into four families without URL changes, an honest Compatibility page, a README that points to the site.

**Architecture:** Content and template changes in `website/` (Zola, EN/FR/ES), guarded by Rust docs tests in `atlaswm/src/docs_tests.rs`, which read the site and README sources and compare them with `DEFAULT_CONFIG` and `CHANGELOG.md`. Three branches, each merged `--no-ff` into master: try path → home page → navigation and compatibility.

**Tech Stack:** Zola 0.22.1 (Docker image `ghcr.io/getzola/zola:v0.22.1`), Tera templates, Sass, plain JS, Rust tests, ffmpeg (poster frame), Firefox headless (phone screenshots).

**Spec:** `docs/superpowers/specs/2026-12-05-website-redesign-design.md` (approved 2026-12-05). Read it before any task: it fixes the page order, the French texts, the families, the draft Compatibility matrix and the owner's answers. This plan doesn't repeat them.

## Global Constraints

- No URL changes, in any language. Linked anchors keep resolving (Zola `{#id}`).
- Every content change is made in EN, FR and ES. Verbs, config keys and commands stay untranslated. Stable terms on rewritten pages: plane / view / screen (EN), plan / vue / écran (FR), plano / vista / pantalla (ES).
- Pinned version until release 0.2.2: `v0.2.1`. Pin forms: `nix run github:elfangor/atlaswm/v0.2.1`, `inputs.atlaswm.url = "github:elfangor/atlaswm/v0.2.1";`, `git checkout v0.2.1`. Never write the untagged `github:elfangor/atlaswm` (the "follow master" hint reads "remove `/v0.2.1` to follow master").
- The Nix route is NixOS-only; say so before the first `nix run` on every page that shows it, and point everyone else to the Installation page's Debian (source) section.
- First run keyboard: FR page `XKB_DEFAULT_LAYOUT=fr nix run …`, ES page `XKB_DEFAULT_LAYOUT=es nix run …`; every language has a "Not a US keyboard?" line.
- No KDL on the home page; no `mod "super"` on First run, the home page or the recipes (the Configuration page keeps its example). Never suggest Super nested.
- Every key written on First run and the home page is a `DEFAULT_CONFIG` bind. First run names no mouse action as `Mod+…`.
- No visual redesign: existing classes and Sass, small additions only.
- Site check, from `website/`: `docker run --rm -u "$(id -u):$(id -g)" -v "$PWD":/site -w /site ghcr.io/getzola/zola:v0.22.1 check --skip-external-links` passes.
- Tests: `nix develop -c cargo test -q --workspace` passes. Run `scripts/sync-website-changelog.sh` after any CHANGELOG edit.
- Git: one branch per step, merged `--no-ff` as "Merge <branch>: <summary>". No commit dated Mon–Fri 09:00–19:00 Europe/Paris, and never fake dates. Nothing is pushed or deployed without the owner's go-ahead. Commit messages end with the session's Co-Authored-By and Claude-Session lines.
- Nested runs never touch the owner's session: use the smoke-test pattern (`ATLASWM_SOCKET` pinned to the nested socket, stop only the started PID).

## Review Focus

1. **A reader with an azerty or qwertz keyboard follows First run** and expects `Mod+z` to zoom. Pinned by `first_run_pages_say_how_to_set_the_keyboard_layout` (Task 2).
2. **A reader on Ubuntu or Arch with Nix installed runs `nix run`** and expects a window. Pinned by `first_run_pages_pin_the_try_command_after_saying_nixos` (Task 2).
3. **A visitor with reduced motion, or without JavaScript, opens the home page** and expects a still image, no autoplay. Pinned by `the_home_video_has_a_poster_and_never_autoplays_by_itself` (Task 5) and checked by screenshot (Task 6).
4. **A bookmark or another page points to an old Troubleshooting anchor** (EN/FR/ES) and expects to land on the section. Pinned by `old_troubleshooting_anchors_still_exist` (Task 9).
5. **A reader switches language on a docs page** and expects the same page. Pinned by `every_docs_page_exists_in_three_languages_with_one_family` (Task 7); checked by hand in Task 10.

---

## Step 1 — branch `docs/site-try-path`

First commit on the branch: this plan.

### Task 1: Pin every install path

**Files:**
- Modify: `atlaswm/src/docs_tests.rs` (helpers; the existing README tag test uses `newest_release()`)
- Modify: `website/content/docs/installation{,.fr,.es}.md` (the `nix run` line, the flake input plus the "remove `/v0.2.1` to follow master" line, `git checkout v0.2.1` after the Debian clone)
- Modify: `website/templates/index.html:198` (the pinned command)
- Modify: `README.md:520` (the flake input; Task 3 trims the section later)

**Interfaces:**
- Produces:
  - `fn repo_text(rel: &str) -> String`: reads a file relative to the repo root (`concat!(env!("CARGO_MANIFEST_DIR"), "/..")`).
  - `fn newest_release() -> String`: the first `## [x.y.z]` heading of `CHANGELOG.md` other than `Unreleased`, moved out of `the_readme_try_command_runs_the_newest_release` (which keeps its assertion).
  - `fn site_docs_pages() -> Vec<PathBuf>`: every `website/content/docs/*.md` except `_index*` and `changelog*` (all languages).

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn every_pinned_atlaswm_reference_names_the_newest_release() {
    // Scan README.md, website/templates/index.html and site_docs_pages().
    // Each occurrence of "github:elfangor/atlaswm" is immediately followed
    // by format!("/v{}", newest_release()); each "git checkout v" is
    // followed by newest_release(). Failure message: file and line.
    // index.html contains format!("github:elfangor/atlaswm/v{}", newest_release()).
}
```

- [ ] **Step 2: Run it and watch it fail**

Run: `nix develop -c cargo test -q -p atlaswm --bins pinned`
Expected: FAIL naming `README.md` line 520 or `installation.md`.

- [ ] **Step 3: Pin** the lines listed under Files, in all three languages.
- [ ] **Step 4: Run the tests and the site check**: both PASS.
- [ ] **Step 5: Commit** `docs(site): pin every install path to the release`.

### Task 2: First run, the home page's try block, the recipes

**Files:**
- Modify: `website/content/docs/first-run{,.fr,.es}.md` (rewrite)
- Modify: `website/content/docs/keybindings{,.fr,.es}.md` (only the keys from First run's old reference block that are missing there)
- Modify: `website/templates/index.html` (delete the `start_config_label` block and its KDL; the hero's primary button links to First run)
- Modify: `website/config.toml` (delete `start_config_label` in en/fr/es)
- Modify: `website/content/docs/recipe-*.md`, 12 files (delete the `mod "super"` line and any comment that only explains it)
- Modify: `atlaswm/src/docs_tests.rs` (`website_config_snippets_parse`: delete the `landing == 1` assertion, keep the count and the parse check)

**Interfaces:**
- Consumes: `repo_text`, `newest_release` (Task 1).
- Produces: `fn mod_keys(text: &str) -> Vec<String>`: every token that starts with `Mod+` and continues over `[A-Za-z0-9+]`. Task 5 relies on it scanning `website/config.toml` and `website/templates/index.html`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn the_first_run_and_home_page_keys_are_default_binds() {
    // mod_keys() over first-run{,.fr,.es}.md, website/config.toml and
    // website/templates/index.html: every key k satisfies
    // DEFAULT_CONFIG.contains(&format!("\"{k}\" ")).
    // first-run.md yields at least 6 distinct keys.
}

#[test]
fn first_run_pages_say_how_to_set_the_keyboard_layout() {
    // first-run.fr.md contains "XKB_DEFAULT_LAYOUT=fr nix run github:elfangor/atlaswm/v";
    // first-run.es.md contains "XKB_DEFAULT_LAYOUT=es nix run github:elfangor/atlaswm/v";
    // first-run.md contains "XKB_DEFAULT_LAYOUT".
}

#[test]
fn first_run_pages_pin_the_try_command_after_saying_nixos() {
    // Each first-run{,.fr,.es}.md contains
    // format!("nix run github:elfangor/atlaswm/v{}", newest_release()),
    // and "NixOS" occurs before the first "nix run".
}
```

- [ ] **Step 2: Run them and watch them fail**

Run: `nix develop -c cargo test -q -p atlaswm --bins first_run`
Expected: FAIL. The key test names `Mod+scroll`; the other two find no `nix run`.

- [ ] **Step 3: Rewrite First run** (EN first, then FR and ES) from the spec's "First run" section, with every step on the template *starting point → key or command → what you should see → if it doesn't happen*. Settled values:
  - Keys: `Mod+Return`; then `Mod+Shift+Return` (stacks below); then `Mod+Shift+j` from the lower window (new row below). `Mod+z` twice reaches the whole plane (`zoom-steps 1.0 0.5`: 100 % → 50 % → whole plane), and `Mod+Shift+z` twice comes back. Then `Mod+F1`, then `Mod+Shift+e`.
  - The two definitions a first run needs, plane and view, appear in one line each where they first matter.
  - The "Mod is Alt nested, Super in a session (default `mod "auto"`)" line goes at the first key.
  - The empty screen before the first window is normal: say so.
  - The secondary routes "Already cloned?" (`nix develop -c cargo run -p atlaswm`) and "Without Nix?" (the Installation page's Debian section) are visibly secondary.
  - Two exits: the spatial hub recipe, and Installation.
  - The old reference block (tabs, float, fullscreen, widths, mouse drags) moves to Keybindings wherever a key is missing there.
- [ ] **Step 4: The home try block and the recipes**, as listed under Files.
- [ ] **Step 5: Check the sequence nested.** No key injection: drive the verbs behind the keys. Write an `ATLASWM_TERM` wrapper in the scratchpad that runs `exec python3 <repo>/scripts/smoke/window.py term`. Start `target/release/atlaswm` nested on a blank config, as `scripts/smoke-nested.sh` does. Then, over IPC:
  - `terminal-spawn`, then `terminal-spawn:below`: two windows, same `x`, different `y`.
  - `window-move:down` on the lower one: `query windows` shows them in two rows.
  - `view-zoom:out` twice: `query viewport` gives `zoom` < 1, and both window rects fall inside `x, y, w/zoom, h/zoom`.
  - `view-zoom:in` twice: `zoom` is 1.

  If a result differs from what the page says, fix the page.
- [ ] **Step 6: Run the tests and the site check**: both PASS. `grep -rn 'mod "super"' website/content/docs/recipe-* website/templates/index.html` prints nothing.
- [ ] **Step 7: Commit** `docs(site): one try path — First run rewritten, keys and layout tested`.

### Task 3: README points to the site

**Files:**
- Modify: `README.md`
- Modify: `website/content/docs/{keybindings,concepts,configuration,integration,installation}{,.fr,.es}.md` (only facts missing there)
- Modify: `atlaswm/src/docs_tests.rs` (delete `readme_quick_start_binds` and `the_readme_quick_start_teaches_the_default_binds`)
- Modify: `CONTRIBUTING.md` (release step 4: "point every pinned `vX.Y.Z` in `README.md` and the site at the new tag; a test checks them")

- [ ] **Step 1: Check coverage.** For each README section, list its facts and the site page that already states each one. The sections and their target pages:
  - Configuration notes → `configuration`
  - Submaps, Resizing → `keybindings`
  - Zoom, Planes, Planes over IPC, Overview, Tags, Tags over IPC, Gather, Summon → `concepts`
  - IPC (`atlasctl`) → `integration`
  - Run as a session → `installation`
- [ ] **Step 2: Move the missing facts** to those pages: EN first, then FR and ES. In the commit body, list each one as "moved: …".
- [ ] **Step 3: Trim the README** to these parts:
  - the intro;
  - "Try it in a window first": the NixOS-only note, the pinned `nix run` line, one sentence, and a link to `https://atlaswm.elfangor.fr/docs/first-run/`;
  - a short status paragraph;
  - "Use it as your session": two lines and a link to the Installation page;
  - the Documentation list, Stack, Development and License.

  Then fix links to removed anchors: `grep -rn 'README.md#' docs CONTRIBUTING.md website contrib`, plus the in-README anchors.
- [ ] **Step 4: Delete the quick-start tests** and update CONTRIBUTING step 4.
- [ ] **Step 5: Run the tests and the site check**: both PASS. `the_readme_try_command_runs_the_newest_release` still passes.
- [ ] **Step 6: Commit** `docs(readme): point to First run; the manual lives on the site`.

### Task 4: Close step 1

- [ ] **Step 1:** Add the `docs/history.md` entry (one paragraph). No CHANGELOG entry: docs only.
- [ ] **Step 2:** Run the workspace tests, clippy (`nix develop -c cargo clippy -q --workspace --all-targets -- -D warnings`) and the site check: all PASS.
- [ ] **Step 3:** Merge with `--no-ff`, "Merge docs/site-try-path: one try path through First run", and delete the branch. Report to the owner, push only on their go-ahead, and ask them to run First run once by hand, nested, with the `fr` prefix.

## Step 2 — branch `docs/site-home`

### Task 5: The new home page and main navigation

**Files:**
- Modify: `website/templates/index.html` (the spec's sections 1–5; delete the idea, workflows, features, demos, get-started and docs-entry sections)
- Modify: `website/templates/partials/nav.html` (Try → First run, Docs, GitHub as a plain link, in that order; the language switcher unchanged, after them)
- Modify: `website/config.toml` (new keys, deleted keys, en/fr/es)
- Modify: `website/static/js/main.js`
- Modify: `website/sass/_landing.scss` (only what the new blocks need)
- Create: `website/static/img/spatial-poster.webp`
- Delete if no template uses it any more: `website/templates/partials/compare_svg.html`

**Interfaces:**
- Consumes: `repo_text`, and the key test from Task 2 (it already scans `config.toml` and `index.html`).
- Produces: home strings named `home_*`, the nav key `nav_try`. Task 8 adds `nav_compat`; Task 9 adds the session card's going-back link.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn the_home_page_has_no_kdl() {
    // index.html contains no `data-lang="kdl"`.
}

#[test]
fn the_home_video_has_a_poster_and_never_autoplays_by_itself() {
    // index.html contains "recipe-spatial.mp4", "spatial-poster.webp" and
    // "data-autoplay", and no " autoplay" attribute.
}

#[test]
fn ui_strings_match_across_languages() {
    // The key sets of [languages.en.translations], [languages.fr.translations]
    // and [languages.es.translations] in website/config.toml are equal.
}

#[test]
fn every_ui_string_is_used() {
    // Every en key appears as key="K" or key='K' in a file under
    // website/templates/, except keys starting with "docs_family_"
    // (the sidebar builds them as "docs_family_" ~ family, Task 7).
}
```

- [ ] **Step 2: Run them and watch them fail**

Run: `nix develop -c cargo test -q -p atlaswm --bins home_ ui_strings`
Expected: the video test FAILS (no poster); `every_ui_string_is_used` FAILS on keys the current page doesn't use, if any. Otherwise it fails at Step 3, once sections go and their keys remain.

- [ ] **Step 3: Build the five sections** with the existing classes (`hero`, `hero__cta`, `section`, `section__sub`, `wrap`, `viewport-frame`, `btn`, `btn--ghost`, `recipes`/`recipe` for the two cards, `reveal`).
  - Texts: FR as given in the spec; EN and ES written to match it.
  - Video: `video/recipe-spatial.mp4` with `poster` from `img/spatial-poster.webp`, and the attributes `muted loop playsinline preload="metadata" data-autoplay`, without `autoplay`.
  - Caption: it names the spatial hub recipe and only `Mod+z` / `Mod+Shift+z`.
  - "Watch the demo" links to the video's id, and is hidden from 900 px up.
  - Cards:
    - "Try it nested (recommended)": the NixOS-only note, the pinned command, and a link to First run.
    - "Use it as your session (DRM/KMS)": what it needs, and a link to Installation.
  - Section 5: three recipe links (niri, i3/sway, driftwm), then Feature overview and Changelog.
- [ ] **Step 4: Make the poster.** Pick a frame that shows the whole plane: `nix shell nixpkgs#ffmpeg -c ffmpeg -ss <t> -i website/static/video/recipe-spatial.mp4 -frames:v 1 -c:v libwebp -quality 80 website/static/img/spatial-poster.webp`. Look at it before keeping it.
- [ ] **Step 5: `main.js`.** For every `video[data-autoplay]`: when `matchMedia("(prefers-reduced-motion: reduce)")` matches, set `controls = true` and leave the video paused; otherwise `play()`.
- [ ] **Step 6: Strings and nav.** Delete every key no template uses any more, in all three languages. Add the new keys in all three.
- [ ] **Step 7: Run the tests and the site check**: both PASS.
- [ ] **Step 8: Commit** `docs(site): a home page that shows the zoom, then the try path`.

### Task 6: Close step 2

- [ ] **Step 1: Take screenshots.** Serve the site from `website/`: `docker run --rm --network host -u "$(id -u):$(id -g)" -v "$PWD":/site -w /site ghcr.io/getzola/zola:v0.22.1 serve -i 127.0.0.1 -p 1111 -u http://127.0.0.1:1111`, in the background, and stop it by PID afterwards.
  - Capture `firefox --headless --window-size=390,2400 --screenshot <scratchpad>/home-en-phone.png http://127.0.0.1:1111/`, then the same for `/fr/`, and both again at 1280 px wide.
  - Capture again with a profile set to `user_pref("ui.prefersReducedMotion", 1);`, and with one where `javascript.enabled` is false.
  - Look at every PNG. At 390 px, the title, the button and the three-line model are readable. Under reduced motion and without JavaScript, the poster shows.
- [ ] **Step 2:** Add the history entry; run the tests, clippy and the site check: all PASS.
- [ ] **Step 3:** Merge with `--no-ff`, "Merge docs/site-home: a home page that shows the zoom". Report, and push only on the owner's go-ahead.

## Step 3 — branch `docs/site-navigation`

### Task 7: Families, sidebar, docs index

**Files:**
- Modify: every `website/content/docs/*.md` except `_index*` (front matter: `weight`, plus `family` in an `[extra]` table placed last)
- Modify: `website/templates/partials/docs_sidebar.html` (four groups)
- Modify: `website/templates/docs/section.html` (drop the flat "In this section" list, and its string if nothing else uses it)
- Modify: `website/content/docs/_index{,.fr,.es}.md` (rewrite)
- Modify: `website/config.toml` (`docs_family_start`, `docs_family_learn`, `docs_family_reference`, `docs_family_resolve`, in en/fr/es)

**Interfaces:**
- Consumes: `repo_text`.
- Produces: front matter `[extra] family = "start" | "learn" | "reference" | "resolve"`. Task 8's new page uses `family = "start"` and `weight = 30`.

Weights, the same in every language:

| Family | Page | Weight |
|---|---|---|
| Start | first-run | 10 |
| Start | installation | 20 |
| Start | compatibility (new in Task 8) | 30 |
| Learn | mental-model | 40 |
| Learn | recipe-spatial-hub | 50 |
| Learn | recipe-niri-like | 60 |
| Learn | recipe-i3-sway-like | 70 |
| Learn | recipe-driftwm-like | 80 |
| Reference | keybindings | 100 |
| Reference | configuration | 110 |
| Reference | multi-monitor | 120 |
| Reference | input | 130 |
| Reference | appearance | 140 |
| Reference | apps-and-games | 150 |
| Reference | session | 160 |
| Reference | integration | 170 |
| Reference | concepts | 180 |
| Reference | features | 190 |
| Resolve | troubleshooting | 200 |
| Resolve | changelog | 210 |

- [ ] **Step 1: Record the URLs before the change.** Build with the pinned image (`build -o <dir>`), then write the list of every `index.html` path, relative and sorted, to `<scratchpad>/urls-before.txt`.
- [ ] **Step 2: Write the failing test**

```rust
#[test]
fn every_docs_page_exists_in_three_languages_with_one_family() {
    // For every website/content/docs/*.md that isn't _index* and has no
    // .fr/.es suffix: foo.fr.md and foo.es.md exist; each of the three has
    // exactly one `family = "<f>"` with f in {start, learn, reference,
    // resolve}; family and weight are equal across the three.
}
```

- [ ] **Step 3: Run it and watch it fail** (no page has a family yet).
- [ ] **Step 4: Front matter, sidebar, index.**
  - Front matter on every page, with the weights above.
  - Sidebar: loop over `["start", "learn", "reference", "resolve"]`. Under each heading `trans(key="docs_family_" ~ f, lang=lang)`, list the `docs_section.pages` where `p.extra.family == f`. Zola already sorts them by weight.
  - Remove the flat list from the section page.
  - Rewrite the three `_index` pages per the spec: the Start path first, then one line per family, and no "read the mental model first".
- [ ] **Step 5: Run the tests and the site check**: both PASS.
- [ ] **Step 6: Compare the URLs.** Make the same build and write `urls-after.txt`. `comm -23 urls-before.txt urls-after.txt` prints nothing.
- [ ] **Step 7: Commit** `docs(site): docs grouped into Start, Learn, Reference and Resolve`.

### Task 8: Compatibility page and its nav link

**Files:**
- Create: `website/content/docs/compatibility{,.fr,.es}.md` (`weight = 30`, `[extra] family = "start"`)
- Modify: `website/templates/partials/nav.html` (Compatibility between Docs and GitHub; key `nav_compat`)
- Modify: `website/templates/index.html` (the session card links to Compatibility)
- Modify: `website/content/docs/features{,.fr,.es}.md` (an opening line that links to Compatibility)
- Modify: `website/config.toml` (`nav_compat`, in en/fr/es)

- [ ] **Step 1: Ask the owner**, showing the spec's draft matrix, for every cell marked "to confirm" or "not verified" and the version run on each machine. Use their answers as given. Anything left unanswered stays "not verified".
- [ ] **Step 2: Write the page** (EN, then FR and ES):
  - The matrix, with the columns Feature | Nested | DRM/KMS | Needs / limits, and capture split into three rows.
  - The "Tested on" rows.
  - The "Known limits" list, which links to Apps and games and to Troubleshooting.
  - The nested Nix route is NixOS only.
- [ ] **Step 3: The nav link, the home card and the Features line.**
- [ ] **Step 4: Run the tests and the site check**: both PASS. The UI-string tests cover `nav_compat`, and the family test covers the new page.
- [ ] **Step 5: Commit** `docs(site): a Compatibility page that says what was verified`.

### Task 9: Installation going back, Troubleshooting by symptom

**Files:**
- Modify: `website/content/docs/installation{,.fr,.es}.md`
- Modify: `website/content/docs/troubleshooting{,.fr,.es}.md`
- Modify: `website/templates/index.html`, `website/config.toml` (the session card links to the going-back section)

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn old_troubleshooting_anchors_still_exist() {
    // Each page contains "{#id}" for each of its ids:
    // troubleshooting.md: nvidia, screen-sharing, xwayland-app-issues,
    //   cursor-looks-like-a-plain-x-arrow
    // troubleshooting.fr.md: nvidia, partage-d-ecran,
    //   problemes-d-applications-xwayland, le-curseur-ressemble-a-une-simple-fleche-x
    // troubleshooting.es.md: nvidia, compartir-pantalla,
    //   problemas-con-apps-de-xwayland, el-cursor-parece-una-simple-flecha-de-x
}
```

- [ ] **Step 2: Run it and watch it fail** (no explicit ids yet).
- [ ] **Step 3: Rewrite Troubleshooting by symptom.**
  - Headings name symptoms. Each section gives a short diagnosis, what you should see once it's fixed, then the logs (`$XDG_STATE_HOME/atlaswm/session.log`, `debug { trace #true }`) and how to report.
  - Put an explicit `{#id}` on each heading listed in the test.
  - Add "Alt does nothing in the nested window": click inside it first; the host may own the shortcut (KDE's Alt+F1, for example); see Keybindings. No Super.
- [ ] **Step 4: Installation.**
  - Open with "keep your current session available".
  - Before the `scripts/test-drm.sh` command, say what it does to the login manager.
  - Add "Going back to your previous session" with an explicit id in each language: pick it at the login screen; from a TTY if the session doesn't start; on NixOS, remove the package from `sessionPackages`.
  - Link the home page's session card to that id.
- [ ] **Step 5: Run the tests and the site check**: both PASS. Zola reports a broken internal anchor as an error.
- [ ] **Step 6: Commit** `docs(site): Troubleshooting by symptom; a way back from the session`.

### Task 10: Close step 3

- [ ] **Step 1: Two clicks from the docs index.** On the served site (the Task 6 command), in EN and FR, check that Keybindings, Multiple monitors, the screen-sharing section and "Going back to your previous session" are each two clicks away.
- [ ] **Step 2: The language switcher.** On First run, Compatibility and a Troubleshooting anchor, switch EN → FR → ES: each switch lands on the same page.
- [ ] **Step 3:** Add the history entry; run the tests, clippy and the site check: all PASS.
- [ ] **Step 4:** Merge with `--no-ff`, "Merge docs/site-navigation: four doc families and a Compatibility page". Update the `website-redesign-2026-12` memory and CLAUDE.md's frontier line. Report, and push only on the owner's go-ahead. The site deploy waits for release 0.2.2 (spec).
