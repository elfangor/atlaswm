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
    let landing = snippets.iter().filter(|(at, _)| at.ends_with(".html block 1")).count();
    assert_eq!(landing, 1, "landing page has no <pre data-lang=\"kdl\"> blocks");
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
