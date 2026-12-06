//! Tests that keep the website true to the code and the repository.

use crate::config::Config;

/// The website's config snippets, as (where, KDL text): every ```kdl block
/// of the docs pages (all languages), and every `<pre data-lang="kdl">`
/// block of the landing page (HTML-highlighted, so tags, entities and Zola
/// `{{ … }}` expressions are stripped).
fn website_config_snippets() -> Vec<(String, String)> {
    let site = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../website");
    let mut snippets = Vec::new();
    for dir in ["content", "content/docs"] {
        for entry in std::fs::read_dir(site.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "md") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for (i, block) in text.split("```kdl").skip(1).enumerate() {
                let body = block.split("```").next().unwrap();
                snippets.push((format!("{} block {}", path.display(), i + 1), body.into()));
            }
        }
    }
    let landing = site.join("templates/index.html");
    let html = std::fs::read_to_string(&landing).unwrap();
    for (i, block) in html.split(r#"<pre data-lang="kdl"><code>"#).skip(1).enumerate() {
        let mut text = String::new();
        let mut in_tag = false;
        for c in block.split("</code></pre>").next().unwrap().chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                c if !in_tag => text.push(c),
                _ => {}
            }
        }
        while let Some(start) = text.find("{{") {
            let end = text[start..].find("}}").map_or(text.len(), |e| start + e + 2);
            text.replace_range(start..end, "x");
        }
        let text = text.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">");
        snippets
            .push((format!("{} block {}", landing.display(), i + 1), text.replace("&amp;", "&")));
    }
    snippets
}

#[test]
fn website_config_snippets_parse() {
    // A verb rename once left the live site teaching dead verbs. Every
    // config example on the site must load as-is.
    let snippets = website_config_snippets();
    assert!(snippets.len() > 30, "found only {} website snippets", snippets.len());
    let failures: Vec<String> = snippets
        .iter()
        .filter_map(|(at, text)| Config::parse(text).err().map(|e| format!("{at}: {e}")))
        .collect();
    assert!(failures.is_empty(), "website config snippets fail to parse:\n{}", failures.join("\n"));
}

#[test]
fn website_changelog_mirrors_changelog_md() {
    // The site is built from website/ alone, so its Changelog pages carry a
    // copy of CHANGELOG.md: everything from the first release heading on,
    // without the Security sections, after a line holding MARKER. Edit
    // CHANGELOG.md, then run scripts/sync-website-changelog.sh.
    const MARKER: &str = "<!-- CHANGELOG.md from here on, kept identical by a test -->";
    let changelog = include_str!("../../CHANGELOG.md");
    let releases = without_security_sections(
        &changelog[changelog.find("\n## [").expect("CHANGELOG.md has a ## [ heading")..],
    );
    let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../website/content/docs");
    for page in ["changelog.md", "changelog.fr.md", "changelog.es.md"] {
        let text = std::fs::read_to_string(docs.join(page)).unwrap_or_default();
        let copy = text.split_once(MARKER).map(|(_, copy)| copy);
        assert_eq!(
            copy.map(str::trim),
            Some(releases.trim()),
            "website/content/docs/{page} must end with {MARKER:?} and then CHANGELOG.md's releases"
        );
    }
}

/// The changelog as the website shows it: every `### Security` section
/// dropped, up to the next heading. CHANGELOG.md and the release notes keep
/// them; the site doesn't advertise them (owner's choice).
/// `scripts/sync-website-changelog.sh` applies the same rule.
fn without_security_sections(text: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for line in text.lines() {
        if line == "### Security" {
            skipping = true;
            continue;
        }
        if line.starts_with("##") {
            skipping = false;
        }
        if !skipping {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[test]
fn the_site_changelog_drops_only_the_security_sections() {
    let text =
        "## [1.1.0]\n\n### Fixed\n- a\n\n### Security\n- b\n\n## [1.0.0]\n\n### Security\n- c\n";
    assert_eq!(without_security_sections(text), "## [1.1.0]\n\n### Fixed\n- a\n\n## [1.0.0]\n\n");
}

/// A file of the repository, by its path from the repository root.
fn repo_text(rel: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The newest released version in CHANGELOG.md (the first `## [x.y.z]`
/// heading that isn't `Unreleased`).
fn newest_release() -> String {
    repo_text("CHANGELOG.md")
        .lines()
        .filter_map(|l| l.strip_prefix("## ["))
        .map(|l| l.split(']').next().unwrap().to_string())
        .find(|v| v != "Unreleased")
        .expect("a released version in CHANGELOG.md")
}

/// The site's docs pages in every language, as paths from the repository
/// root, without the section indexes and the changelog (a mirror of
/// CHANGELOG.md, whose old entries may quote old versions).
fn site_docs_pages() -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../website/content/docs");
    let mut pages: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md") && !n.starts_with("_index") && !n.starts_with("changelog"))
        .map(|n| format!("website/content/docs/{n}"))
        .collect();
    pages.sort();
    pages
}

#[test]
fn the_readme_try_command_runs_the_newest_release() {
    // The README's `nix run` line is pinned to a tag; a release must move it.
    let want = format!("nix run github:elfangor/atlaswm/v{}\n", newest_release());
    assert!(repo_text("README.md").contains(&want), "README.md should say `{}`", want.trim_end());
}

#[test]
fn every_pinned_atlaswm_reference_names_the_newest_release() {
    // The site documents the release it is deployed with, so every install
    // path (nix run, the flake input, the source checkout) names that tag:
    // an untagged one would install master instead.
    let newest = newest_release();
    let tagged = format!("github:elfangor/atlaswm/v{newest}");
    let checkout = format!("git checkout v{newest}");
    let mut files = vec!["README.md".to_string(), "website/templates/index.html".to_string()];
    files.extend(site_docs_pages());
    let mut wrong = Vec::new();
    for file in &files {
        for (n, line) in repo_text(file).lines().enumerate() {
            let flake_refs = line.matches("github:elfangor/atlaswm").count();
            let checkouts = line.matches("git checkout v").count();
            if line.matches(&tagged).count() != flake_refs
                || line.matches(&checkout).count() != checkouts
            {
                wrong.push(format!("{file}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(wrong.is_empty(), "not pinned to v{newest}:\n{}", wrong.join("\n"));
    assert!(
        repo_text("website/templates/index.html").contains(&tagged),
        "the home page should show `nix run {tagged}`"
    );
}

/// Every key chord written as `Mod+…` in a text: the token from `Mod+` up to
/// the first character that can't be part of a key name.
fn mod_keys(text: &str) -> Vec<String> {
    text.match_indices("Mod+")
        .map(|(i, _)| {
            text[i..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '+')
                .collect::<String>()
        })
        .collect()
}

/// Whether `key` (as written, e.g. `Mod+z`) is bound in the default config.
fn is_default_bind(key: &str) -> bool {
    let defaults = Config::parse(crate::config::DEFAULT_CONFIG).expect("DEFAULT_CONFIG parses");
    defaults.binds.iter().any(|b| b.key == key)
}

#[test]
fn the_default_bind_check_ignores_commented_examples() {
    // DEFAULT_CONFIG also carries commented-out example binds (Mod+F4 for
    // window-tag-toggle): a page quoting one would teach a dead key.
    assert!(is_default_bind("Mod+z"));
    assert!(!is_default_bind("Mod+F4"));
}

const FIRST_RUN_PAGES: [&str; 3] = [
    "website/content/docs/first-run.md",
    "website/content/docs/first-run.fr.md",
    "website/content/docs/first-run.es.md",
];

#[test]
fn the_first_run_and_home_page_keys_are_default_binds() {
    // First run is the tutorial a new user follows on a blank config, and
    // the home page quotes its keys: each one must be a default bind.
    let mut files = FIRST_RUN_PAGES.to_vec();
    files.extend(["website/config.toml", "website/templates/index.html"]);
    let mut wrong = Vec::new();
    for file in files {
        for key in mod_keys(&repo_text(file)) {
            if !is_default_bind(&key) {
                wrong.push(format!("{file}: {key}"));
            }
        }
    }
    assert!(wrong.is_empty(), "keys that aren't default binds:\n{}", wrong.join("\n"));
    let mut taught = mod_keys(&repo_text(FIRST_RUN_PAGES[0]));
    taught.sort();
    taught.dedup();
    assert!(taught.len() >= 6, "First run teaches too few keys: {taught:?}");
}

#[test]
fn first_run_pages_say_how_to_set_the_keyboard_layout() {
    // Nested, with no config, atlaswm uses $XKB_DEFAULT_LAYOUT or US qwerty,
    // not the desktop's layout: on azerty, Mod+z would land on another key.
    let fr = repo_text(FIRST_RUN_PAGES[1]);
    assert!(fr.contains("XKB_DEFAULT_LAYOUT=fr nix run github:elfangor/atlaswm/v"));
    let es = repo_text(FIRST_RUN_PAGES[2]);
    assert!(es.contains("XKB_DEFAULT_LAYOUT=es nix run github:elfangor/atlaswm/v"));
    assert!(repo_text(FIRST_RUN_PAGES[0]).contains("XKB_DEFAULT_LAYOUT"));
}

#[test]
fn first_run_pages_pin_the_try_command_after_saying_nixos() {
    // The Nix package finds the graphics driver the NixOS way, so the page
    // says NixOS before the reader meets the command.
    let want = format!("nix run github:elfangor/atlaswm/v{}", newest_release());
    for page in FIRST_RUN_PAGES {
        let text = repo_text(page);
        assert!(text.contains(&want), "{page} should show `{want}`");
        let nixos = text.find("NixOS").unwrap_or(usize::MAX);
        assert!(nixos < text.find("nix run").unwrap(), "{page}: say NixOS before `nix run`");
    }
}

const HOME: &str = "website/templates/index.html";

/// One UI string of website/config.toml, as written there (quotes included).
fn ui_string(lang: &str, key: &str) -> String {
    let text = repo_text("website/config.toml");
    text.split(&format!("\n[languages.{lang}.translations]\n"))
        .nth(1)
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix(&format!("{key} = "))))
        .unwrap_or_else(|| panic!("{key} in {lang}"))
        .to_string()
}

/// The text of an HTML fragment: tags dropped, entities left as they are.
fn text_of(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => text.push(c),
            _ => {}
        }
    }
    text
}

#[test]
fn the_home_page_has_no_kdl() {
    // The home page shows why to try atlaswm; config comes after a first try.
    // Its only code blocks are the commands that start it.
    let html = repo_text(HOME);
    assert!(!html.contains(r#"data-lang="kdl""#), "the home page shows a KDL snippet");
    for block in html.split("<pre").skip(1) {
        let text = text_of(block.split("</pre>").next().unwrap());
        let first = text.split_whitespace().next().unwrap_or("");
        assert!(
            ["nix", "git", "cargo", "cd", "sudo"].contains(&first),
            "a home page code block that isn't a command: {text:?}"
        );
    }
    let strings = repo_text("website/config.toml");
    let home_strings = strings.lines().filter(|l| l.starts_with("home_"));
    for line in home_strings.chain(html.lines()) {
        assert!(
            !line.contains(r#"mod ""#) && !line.contains(r#"mod \""#),
            "config on the home page: {line}"
        );
    }
}

#[test]
fn main_js_plays_videos_only_when_motion_is_welcome() {
    // No video carries `autoplay` (checked below): main.js starts them, and
    // only when the visitor hasn't asked for reduced motion.
    let js = repo_text("website/static/js/main.js");
    let still = js.find("var still").expect("main.js names the reduced-motion check `still`");
    assert!(
        js[still..].split(';').next().unwrap().contains("prefers-reduced-motion: reduce"),
        "`still` is not the reduced-motion media query"
    );
    let calls: Vec<usize> = js.match_indices(".play()").map(|(i, _)| i).collect();
    assert!(!calls.is_empty(), "main.js no longer starts the videos");
    for at in calls {
        let before = &js[..at];
        let guard = [before.rfind("for ("), before.rfind("if (")]
            .into_iter()
            .flatten()
            .max()
            .expect("a .play() outside any loop or if");
        let header = &js[guard..js[guard..].find('{').map_or(at, |e| guard + e)];
        assert!(header.contains("!still"), "a .play() not guarded by `!still`: {header}");
    }
}

#[test]
fn the_home_video_has_a_poster_and_never_autoplays_by_itself() {
    // Under reduced motion (or without JavaScript) the hero shows its poster:
    // only main.js starts the video, and only when motion is welcome.
    let html = repo_text(HOME);
    for want in ["recipe-spatial.mp4", "spatial-poster.webp", "data-autoplay"] {
        assert!(html.contains(want), "the home page should have `{want}`");
    }
    for tag in html.split("<video").skip(1) {
        let attrs = tag.split('>').next().unwrap();
        assert!(
            !attrs.split_whitespace().any(|a| a == "autoplay" || a.starts_with("autoplay=")),
            "a video on the home page autoplays by itself"
        );
    }
}

/// The UI-string keys of one language in website/config.toml.
fn ui_string_keys(lang: &str) -> std::collections::BTreeSet<String> {
    let text = repo_text("website/config.toml");
    let header = format!("\n[languages.{lang}.translations]\n");
    let body = text.split(&header).nth(1).expect("translations table");
    body.lines()
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once(" = ").map(|(k, _)| k.trim().to_string()))
        .filter(|k| !k.starts_with('#') && !k.is_empty())
        .collect()
}

#[test]
fn ui_strings_match_across_languages() {
    let en = ui_string_keys("en");
    assert!(en.len() > 20, "found only {} English UI strings", en.len());
    for lang in ["fr", "es"] {
        let other = ui_string_keys(lang);
        let missing: Vec<_> = en.difference(&other).collect();
        let extra: Vec<_> = other.difference(&en).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "{lang}: missing {missing:?}, extra {extra:?}"
        );
    }
}

#[test]
fn every_ui_string_is_used() {
    // A string no template asks for is dead text that still gets translated.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../website/templates");
    let mut templates = String::new();
    let mut stack = vec![dir];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                // A key named only inside a {# … #} comment isn't used.
                let mut rest = std::fs::read_to_string(&path).unwrap();
                while let Some(start) = rest.find("{#") {
                    let end = rest[start..].find("#}").map_or(rest.len(), |e| start + e + 2);
                    rest.replace_range(start..end, "");
                }
                templates.push_str(&rest);
            }
        }
    }
    let unused: Vec<String> = ui_string_keys("en")
        .into_iter()
        .filter(|k| !k.starts_with("docs_family_"))
        .filter(|k| {
            !templates.contains(&format!("key=\"{k}\""))
                && !templates.contains(&format!("key='{k}'"))
        })
        .collect();
    assert!(unused.is_empty(), "UI strings no template uses: {unused:?}");
}

#[test]
fn page_sections_stay_visible_without_javascript() {
    // The scroll-reveal hid every `.reveal` block until main.js showed it,
    // so a visitor without JavaScript saw the hero and nothing else. Only a
    // page where main.js ran (it marks <html class="js">) may hide them.
    let css = repo_text("website/sass/_components.scss");
    assert!(
        !css.contains("\n.reveal {\n  opacity: 0;"),
        "`.reveal` is hidden even without JavaScript"
    );
    assert!(
        css.contains("\n.js .reveal {\n  opacity: 0;"),
        "the reveal rule should be scoped to `.js`"
    );
    let js = repo_text("website/static/js/main.js");
    assert!(js.contains(r#"document.documentElement.classList.add("js")"#));
}

#[test]
fn the_home_page_says_mod_z_takes_two_presses_like_first_run() {
    // First run: Mod+z twice (50 %, then the whole plane), Mod+Shift+z twice
    // to come back. A home string that names those keys in parentheses
    // says so too, and none promises that a single zoom out shows it all.
    let config = repo_text("website/config.toml");
    for (lang, twice) in [("en", "twice"), ("fr", "deux fois"), ("es", "dos veces")] {
        let header = format!("\n[languages.{lang}.translations]\n");
        let section = config.split(&header).nth(1).unwrap().split("\n[").next().unwrap();
        for line in section.lines().filter(|l| l.starts_with("home_")) {
            for keys in line.split("(Mod+").skip(1) {
                let keys = keys.split(')').next().unwrap();
                if keys.starts_with("z") || keys.starts_with("Shift+z") {
                    assert!(keys.contains(twice), "{lang}: (Mod+{keys}) should say {twice:?}");
                }
            }
            for one in ["one zoom out", "un zoom arrière"] {
                assert!(!line.contains(one), "{lang}: {line}");
            }
        }
    }
}

#[test]
fn every_video_has_native_controls_and_no_click_to_fullscreen() {
    // A video that plays by itself needs a way to pause it (WCAG 2.2.2), and
    // without JavaScript a way to play it: the browser's own controls, with
    // their fullscreen button. A click no longer goes fullscreen.
    for page in [HOME, "website/templates/shortcodes/clip.html"] {
        let html = repo_text(page);
        let tags: Vec<&str> = html.split("<video").skip(1).collect();
        assert!(!tags.is_empty(), "{page} has no <video>");
        for tag in tags {
            let attrs = tag.split('>').next().unwrap();
            assert!(
                attrs.split_whitespace().any(|a| a == "controls"),
                "a video in {page} has no controls: {attrs}"
            );
        }
    }
    let js = repo_text("website/static/js/main.js");
    assert!(!js.contains("requestFullscreen"), "main.js still sends a clicked video fullscreen");
}

#[test]
fn the_home_nested_card_says_the_first_run_builds() {
    // No binary cache: `nix run` compiles atlaswm the first time.
    for (lang, gone, want) in [
        ("en", "with nothing to install", "few minutes"),
        ("fr", "sans rien installer", "quelques minutes"),
        ("es", "sin instalar nada", "unos minutos"),
    ] {
        let line = ui_string(lang, "home_try_nested_d");
        assert!(!line.contains(gone) && line.contains(want), "{lang}: {line}");
    }
}

#[test]
fn the_home_nested_card_says_nixos_before_nix_run() {
    // `nix run` opens a window only on NixOS: the card says so, above the
    // command.
    let html = repo_text(HOME);
    let card = html.find(r#"key="home_try_nested_d""#).expect("the nested card's text");
    let command = html.find("nix</span> run").expect("the nested card's `nix run`");
    assert!(card < command, "the card's text comes after its command");
    for lang in ["en", "fr", "es"] {
        let line = ui_string(lang, "home_try_nested_d");
        assert!(line.contains("NixOS"), "{lang}: {line}");
    }
}

#[test]
fn home_card_commands_wrap_on_a_phone() {
    // At 390 px the nested card's `nix run …/v0.2.1` lost its last character
    // behind a sideways scroll nothing hinted at.
    let css = repo_text("website/sass/_landing.scss");
    let wraps = css.split("@media (max-width: 600px)").skip(1).any(|block| {
        let block = block.split("\n}\n").next().unwrap_or("");
        block.contains(".recipe pre") && block.contains("white-space: pre-wrap")
    });
    assert!(wraps, "no 600 px rule wraps .recipe pre");
}

#[test]
fn the_home_video_caption_is_its_figures_caption() {
    // Screen readers read a figure with its <figcaption>. The caption used to
    // be a <p> after the figure, and the figcaption a hidden "atlaswm" tab.
    let html = repo_text(HOME);
    let figure = html
        .split(r#"id="demo""#)
        .nth(1)
        .and_then(|f| f.split("</figure>").next())
        .expect("the home page's demo figure");
    assert!(
        figure.contains(r#"<figcaption class="hero__caption">"#),
        "the video caption is not the demo figure's figcaption"
    );
    assert!(!html.contains("viewport-frame__tab"), "the hidden tab label is back");
}

#[test]
fn the_home_features_link_reads_like_the_features_page_title() {
    for (lang, page) in [("en", "features.md"), ("fr", "features.fr.md"), ("es", "features.es.md")]
    {
        let label = ui_string(lang, "home_more_features");
        let title = front_matter(&format!("website/content/docs/{page}"), "title");
        assert_eq!(
            title,
            [label.trim_matches('"')],
            "{lang}: the home link and the page title differ"
        );
    }
}

/// A docs page's front matter value for `key` (e.g. `weight`, `family`).
fn front_matter(page: &str, key: &str) -> Vec<String> {
    let text = repo_text(page);
    let fm = text.split("+++").nth(1).unwrap_or("");
    fm.lines()
        .filter_map(|l| l.split_once(" = "))
        .filter(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim().trim_matches('"').to_string())
        .collect()
}

#[test]
fn every_docs_page_exists_in_three_languages_with_one_family() {
    // The sidebar groups pages by `family`, and the language switcher needs
    // each page in all three languages: a page missing either would vanish
    // from the sidebar or send the switcher to the home page.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../website/content/docs");
    let mut all: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md") && !n.starts_with("_index"))
        .collect();
    all.sort();
    let mut wrong = Vec::new();
    // A French or Spanish page with no English one is never listed below.
    for name in &all {
        if let Some(stem) = name.strip_suffix(".fr.md").or_else(|| name.strip_suffix(".es.md")) {
            if !dir.join(format!("{stem}.md")).exists() {
                wrong.push(format!("{name}: no English version"));
            }
        }
    }
    let pages: Vec<&String> =
        all.iter().filter(|n| !n.ends_with(".fr.md") && !n.ends_with(".es.md")).collect();
    assert!(pages.len() >= 19, "found only {} docs pages", pages.len());
    for page in pages {
        let stem = page.trim_end_matches(".md");
        let en = format!("website/content/docs/{page}");
        let family = front_matter(&en, "family");
        if family.len() != 1
            || !["start", "learn", "reference", "resolve"].contains(&family[0].as_str())
        {
            wrong.push(format!("{page}: family {family:?}"));
            continue;
        }
        // The sidebar orders a family by weight; two pages with none would
        // still compare equal below.
        let weight = front_matter(&en, "weight");
        if weight.len() != 1 || weight[0].parse::<u32>().is_err() {
            wrong.push(format!("{page}: weight {weight:?}"));
            continue;
        }
        for lang in ["fr", "es"] {
            let other = format!("website/content/docs/{stem}.{lang}.md");
            if !std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(&other).exists() {
                wrong.push(format!("{page}: no {lang} version"));
                continue;
            }
            if front_matter(&other, "family") != family
                || front_matter(&other, "weight") != front_matter(&en, "weight")
            {
                wrong.push(format!("{stem}.{lang}.md: family or weight differs from {page}"));
            }
        }
    }
    assert!(wrong.is_empty(), "docs pages:\n{}", wrong.join("\n"));
}

#[test]
fn docs_tables_scroll_inside_their_box_on_a_phone() {
    // The Compatibility matrix is wider than a 390 px screen: on a phone a
    // docs table scrolls sideways inside its own box, not the whole page.
    let css = repo_text("website/sass/_docs.scss");
    let phone = css
        .split("@media (max-width: 600px)")
        .nth(1)
        .expect("a phone-width media block in _docs.scss");
    let rule = phone.split(".docs-content table {").nth(1).expect("a table rule in it");
    let rule = rule.split('}').next().unwrap();
    assert!(rule.contains("display: block;") && rule.contains("overflow-x: auto;"), "{rule}");
}

#[test]
fn old_troubleshooting_anchors_still_exist() {
    // Troubleshooting's headings name symptoms now; every anchor other pages
    // (and bookmarks) point at keeps its old id with Zola's `{#id}`. The
    // going-back section of Installation has one fixed id the home page
    // links to.
    let pages: [(&str, &[&str]); 6] = [
        (
            "troubleshooting.md",
            &[
                "nvidia",
                "screen-sharing",
                "xwayland-app-issues",
                "cursor-looks-like-a-plain-x-arrow",
            ],
        ),
        (
            "troubleshooting.fr.md",
            &[
                "nvidia",
                "partage-d-ecran",
                "problemes-d-applications-xwayland",
                "le-curseur-ressemble-a-une-simple-fleche-x",
            ],
        ),
        (
            "troubleshooting.es.md",
            &[
                "nvidia",
                "compartir-pantalla",
                "problemas-con-apps-de-xwayland",
                "el-cursor-parece-una-simple-flecha-de-x",
            ],
        ),
        ("installation.md", &["going-back"]),
        ("installation.fr.md", &["going-back"]),
        ("installation.es.md", &["going-back"]),
    ];
    let mut missing = Vec::new();
    for (page, ids) in pages {
        let text = repo_text(&format!("website/content/docs/{page}"));
        for id in ids {
            let heading =
                text.lines().any(|l| l.starts_with("## ") && l.ends_with(&format!(" {{#{id}}}")));
            if !heading {
                missing.push(format!("{page}: ## … {{#{id}}}"));
            }
        }
    }
    assert!(missing.is_empty(), "headings without their id:\n{}", missing.join("\n"));
}

#[test]
fn the_docs_sidebar_comes_after_the_page_on_a_phone() {
    // On a narrow screen the four-family sidebar is about 1000 px tall: drawn
    // first, it buried the page (the docs index's Start path began three
    // screens down). In the single-column layout it goes after the page.
    let css = repo_text("website/sass/_docs.scss");
    let rule = css
        .split("@media (max-width: 920px) {")
        .skip(1)
        .map(|rest| rest.split("\n}\n").next().unwrap())
        .filter_map(|block| block.split(".docs-sidebar {").nth(1))
        .map(|rest| rest.split('}').next().unwrap())
        .next()
        .expect("a narrow-screen .docs-sidebar rule");
    assert!(rule.contains("order: 2;"), "{rule}");
}

/// The text of a docs page from its heading starting with `heading` up to
/// the next `## ` heading.
fn section_of(page: &str, heading: &str) -> String {
    let text = repo_text(&format!("website/content/docs/{page}"));
    let start =
        text.find(&format!("\n## {heading}")).unwrap_or_else(|| panic!("{page}: ## {heading}"));
    let rest = &text[start + 4..];
    rest[..rest.find("\n## ").unwrap_or(rest.len())].to_string()
}

#[test]
fn the_tty_test_says_it_needs_nixos_before_its_command() {
    // test-drm.sh builds with `nix develop` and runs a Nix-built atlaswm as a
    // session, which only works on NixOS: a reader elsewhere would stop their
    // login manager (and their desktop) for nothing.
    for (page, heading) in [
        ("installation.md", "Quick TTY"),
        ("installation.fr.md", "Test rapide"),
        ("installation.es.md", "Prueba rápida"),
    ] {
        let section = section_of(page, heading);
        let before = &section[..section.find("```sh\nscripts/test-drm.sh").expect("the command")];
        assert!(before.contains("NixOS"), "{page}: say NixOS before the command:\n{before}");
    }
}

#[test]
fn going_back_ends_on_a_reboot_when_nothing_responds() {
    // Ctrl+Alt+F3 is atlaswm's own bind: on a frozen screen it does nothing,
    // so the way back must not stop there.
    for (page, reboot) in [
        ("installation.md", "reboot"),
        ("installation.fr.md", "redémarrez"),
        ("installation.es.md", "reinicia"),
    ] {
        let text = repo_text(&format!("website/content/docs/{page}"));
        let start = text.find("{#going-back}").expect("the going-back heading");
        let going_back = &text[start..];
        let going_back = &going_back[..going_back.find("\n## ").unwrap_or(going_back.len())];
        assert!(going_back.contains(reboot), "{page}: {reboot:?} missing from going back");
    }
}

#[test]
fn docs_clips_never_autoplay_by_themselves() {
    // Like the home video: a docs clip has no autoplay attribute, and main.js
    // starts it (data-autoplay) only when motion isn't reduced.
    let clip = repo_text("website/templates/shortcodes/clip.html");
    let tag = clip.split("<video").nth(1).expect("a <video> in the clip shortcode");
    let attrs = tag.split('>').next().unwrap();
    let words: Vec<&str> = attrs.split_whitespace().collect();
    assert!(words.contains(&"data-autoplay"), "the clip should carry data-autoplay: {attrs}");
    assert!(
        !words.iter().any(|a| *a == "autoplay" || a.starts_with("autoplay=")),
        "the clip autoplays by itself: {attrs}"
    );
}

#[test]
fn integration_says_how_atlasctl_finds_the_socket() {
    // atlas-ipc's discover_socket: $ATLASWM_SOCKET, else the only socket in
    // $XDG_RUNTIME_DIR/atlaswm/, else this error. The page quotes it (it
    // stays in English: it is the program's output).
    for page in ["integration.md", "integration.fr.md", "integration.es.md"] {
        let text = repo_text(&format!("website/content/docs/{page}"));
        assert!(
            text.contains("`multiple atlaswm sockets in …`"),
            "{page} doesn't say what atlasctl does with two sockets"
        );
    }
    let ipc = repo_text("atlas-ipc/src/lib.rs");
    assert!(ipc.contains("\"multiple atlaswm sockets in {}; set ATLASWM_SOCKET\""));
}

#[test]
fn docs_diagrams_are_svg_not_box_drawing_text() {
    // The site's mono font is a subset without box-drawing glyphs (U+2500..
    // U+257F): the browser borrows them from another font, at another width,
    // and the diagram breaks (worst on a phone). Diagrams are SVG shortcodes.
    let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../website/content/docs");
    for entry in std::fs::read_dir(docs).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        if let Some(ch) = text.chars().find(|c| ('\u{2500}'..='\u{257F}').contains(c)) {
            panic!("{} draws with {ch:?}: use an SVG diagram", path.display());
        }
    }
    for page in ["mental-model.md", "mental-model.fr.md", "mental-model.es.md"] {
        let text = repo_text(&format!("website/content/docs/{page}"));
        assert!(text.contains("{{ plane_diagram(") && text.contains("{{ cells_diagram("), "{page}");
    }
}

#[test]
fn troubleshooting_names_the_cursor_fallback_and_its_log_line() {
    // With no cursor theme at all, atlaswm draws a square, not an arrow; the
    // page quotes the warning session.log then shows.
    let warning = "no xcursor theme found";
    assert!(
        repo_text("atlaswm/src/cursor.rs").contains(warning),
        "cursor.rs no longer logs `{warning}`"
    );
    for (page, square) in [
        ("troubleshooting.md", "white square"),
        ("troubleshooting.fr.md", "carré blanc"),
        ("troubleshooting.es.md", "cuadrado blanco"),
    ] {
        let text = repo_text(&format!("website/content/docs/{page}"));
        assert!(text.contains(square) && text.contains(warning), "{page}");
    }
}

#[test]
fn the_start_pages_go_try_then_compatibility_then_install() {
    // The docs index says "try atlaswm, see what was checked, then install
    // it": its numbered list and the sidebar (page weights) follow that order.
    let docs = "website/content/docs";
    for sfx in ["", ".fr", ".es"] {
        let weight = |stem: &str| -> i64 {
            front_matter(&format!("{docs}/{stem}{sfx}.md"), "weight")[0].parse().unwrap()
        };
        assert!(
            weight("first-run") < weight("compatibility")
                && weight("compatibility") < weight("installation"),
            "{sfx}: page weights"
        );
        let index = repo_text(&format!("{docs}/_index{sfx}.md"));
        let pos = |stem: &str| index.find(&format!("(@/docs/{stem}{sfx}.md)")).unwrap();
        assert!(
            pos("first-run") < pos("compatibility") && pos("compatibility") < pos("installation"),
            "_index{sfx}.md: list order"
        );
    }
}

#[test]
fn the_compatibility_table_is_headed_what_was_checked() {
    // One row is "no / no": the table lists what was checked, not what works.
    for (page, heading) in [
        ("compatibility.md", "## What was checked"),
        ("compatibility.fr.md", "## Ce qui a été vérifié"),
        ("compatibility.es.md", "## Lo que se comprobó"),
    ] {
        let text = repo_text(&format!("website/content/docs/{page}"));
        assert!(text.contains(&format!("\n{heading}\n")), "{page}: no `{heading}`");
    }
}

#[test]
fn installation_leaves_development_to_contributing() {
    // Installation opened on the dev shell, the test gate and "try a change
    // nested". Building from a clone to work on atlaswm is CONTRIBUTING.md's
    // job, and the nested try is First run's.
    for (page, first_run) in [
        ("installation.md", "(@/docs/first-run.md)"),
        ("installation.fr.md", "(@/docs/first-run.fr.md)"),
        ("installation.es.md", "(@/docs/first-run.es.md)"),
    ] {
        let text = repo_text(&format!("website/content/docs/{page}"));
        for dev in ["nix develop -c", "cargo test", "cargo run"] {
            assert!(!text.contains(dev), "{page} still shows `{dev}`");
        }
        assert!(
            text.contains("/blob/master/CONTRIBUTING.md"),
            "{page}: no link to CONTRIBUTING.md"
        );
        assert!(text.contains(first_run), "{page}: no link to First run for the nested try");
    }
}
