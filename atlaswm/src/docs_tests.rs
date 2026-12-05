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

/// The README's quick-start table: (key, verb) per row, from the rows
/// after the marker comment.
fn readme_quick_start_binds() -> Vec<(String, String)> {
    let readme = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../README.md");
    let text = std::fs::read_to_string(readme).unwrap();
    let marker = "<!-- quick-start binds: each row is checked against DEFAULT_CONFIG by a test -->";
    let Some(after) = text.split(marker).nth(1) else {
        return Vec::new();
    };
    let backticked = |cell: &str| cell.split('`').nth(1).unwrap_or("").to_string();
    after
        .lines()
        .skip_while(|l| l.trim().is_empty())
        .take_while(|l| l.starts_with('|'))
        .skip(2) // header + separator
        .map(|row| {
            let cells: Vec<&str> =
                row.split('|').map(str::trim).filter(|c| !c.is_empty()).collect();
            (backticked(cells[0]), backticked(cells[cells.len() - 1]))
        })
        .collect()
}

#[test]
fn the_readme_quick_start_teaches_the_default_binds() {
    // The README once taught an old Alt table that no longer matched the
    // defaults. Every row of its quick-start table must be a default bind.
    let rows = readme_quick_start_binds();
    assert!(rows.len() >= 5, "README quick-start table not found (or too short): {rows:?}");
    let wrong: Vec<String> = rows
        .iter()
        .filter(|(key, verb)| {
            !crate::config::DEFAULT_CONFIG.contains(&format!("\"{key}\" \"{verb}\""))
        })
        .map(|(key, verb)| format!("{key} -> {verb}"))
        .collect();
    assert!(
        wrong.is_empty(),
        "README quick-start rows that aren't default binds:\n{}",
        wrong.join("\n")
    );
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
