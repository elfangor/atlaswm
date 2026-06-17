# atlaswm website

The marketing landing page + user documentation for
[atlaswm](https://github.com/elfangor/atlaswm), built with
[Zola](https://www.getzola.org/) (single-binary Rust static-site generator).

- **Dark-only Catppuccin Mocha** theme; the infinite-plane motif as the recurring
  visual device.
- **Self-hosted fonts** (Space Grotesk / Inter / JetBrains Mono, subset woff2).
- **i18n: English (default) / French / Spanish** — every UI string is translated;
  a language switcher sits in the nav. (FR/ES *content* bodies currently mirror
  the English copy, marked with `<!-- TODO: translate -->`; the real translations
  are a follow-up.)
- No external CDNs, no JS framework — one tiny vanilla `static/js/main.js` for the
  mobile menu and scroll-reveal, fully `prefers-reduced-motion`-safe.

## Layout

```
website/
├── config.toml            # Zola config + i18n languages + all UI translations
├── content/
│   ├── _index.{md,fr.md,es.md}        # landing page (template: index.html)
│   └── docs/
│       ├── _index.{md,fr.md,es.md}    # docs section index
│       └── mental-model.{md,fr.md,es.md}   # sample docs page
├── templates/
│   ├── base.html          # HTML shell + nav/footer includes + head
│   ├── index.html         # landing page (all sections)
│   ├── docs/section.html  # docs index layout (sidebar + content)
│   ├── docs/page.html     # docs page layout (sidebar + TOC + content)
│   ├── macros/icons.html  # inline feature icons
│   └── partials/          # nav, footer, hero SVG, compare SVG, docs sidebar
├── sass/                  # design system (compiled to public/style.css)
│   ├── style.scss         # entry (imports the partials below)
│   ├── _tokens.scss       # Mocha palette + type/spacing scales as CSS vars
│   ├── _fonts.scss        # @font-face (self-hosted woff2, font-display:swap)
│   ├── _base.scss         # reset/typography/grid-bg/skip-link
│   ├── _components.scss   # nav, buttons, cards, code, pills, viewport-frame
│   ├── _landing.scss      # hero, idea, recipes, demos, footer
│   └── _docs.scss         # docs sidebar/content/toc
├── static/
│   ├── fonts/             # 7 self-hosted woff2 files
│   ├── img/               # concept SVGs + favicon
│   └── js/main.js         # mobile menu + scroll-reveal (reduced-motion-safe)
├── Dockerfile             # multi-stage: zola build → nginx:alpine
└── nginx.conf             # static server: gzip, cache headers, clean URLs
```

## Build & preview

Zola is a single binary. On NixOS:

```sh
cd website

# One-off build → public/
nix shell nixpkgs#zola -c zola build

# Live preview with hot-reload at http://127.0.0.1:1111
nix shell nixpkgs#zola -c zola serve

# Lint internal links
nix shell nixpkgs#zola -c zola check
```

The build was validated with **zola 0.22.1**. Output:

```
public/            # English (default language) at the root
├── index.html
├── docs/...
├── fr/...         # French
├── es/...         # Spanish
├── style.css      # compiled Sass
├── fonts/  img/  js/
└── sitemap.xml  robots.txt  404.html
```

Set `base_url` in `config.toml` to the real domain before a production build
(it's currently a placeholder, `https://atlaswm.example.org`).

## Fonts

The three families are self-hosted as **subset woff2** (Latin + the accents
en/fr/es need), `font-display: swap`. They were produced on NixOS:

- **JetBrains Mono** — `nix build nixpkgs#jetbrains-mono` ships woff2 directly;
  Regular + Bold subset with `fonttools`.
- **Inter** — variable TTF from `nixpkgs#google-fonts`; instanced to 400/600/700
  with `fonttools varLib.instancer`, then subset → woff2.
- **Space Grotesk** — variable TTF from `nixpkgs#google-fonts`
  (`share/fonts/truetype/SpaceGrotesk[wght].ttf`); instanced to 500/700, subset
  → woff2.

To regenerate, see the `fonttools subset ... --flavor=woff2` recipe (needs
`python3` with `fonttools` + `brotli`).

## Docker (production)

Multi-stage: Zola builds the site, nginx:alpine serves the static `public/`.

```sh
# From the repo root:
docker build -t atlaswm-web website/
docker run --rm -p 8080:80 atlaswm-web    # → http://localhost:8080
```

The final image is just nginx + the static files (a few MB). nginx is configured
(`nginx.conf`) for gzip, long-lived cache headers on fonts/images, clean URLs,
and a custom 404.

## Deploy to OVH

The site is a container serving static files; deployment is "run the image,
front it with TLS." On the OVH server:

1. **Build & push** (or build on the server):
   ```sh
   docker build -t atlaswm-web website/
   # optionally: docker tag / docker push to your registry
   ```
2. **Run** the container, e.g. behind the existing reverse proxy:
   ```sh
   docker run -d --restart=unless-stopped --name atlaswm-web -p 127.0.0.1:8080:80 atlaswm-web
   ```
3. **Reverse proxy + TLS** — point your front (nginx / Caddy / Traefik on the
   OVH box) at `127.0.0.1:8080`, terminate TLS there (Let's Encrypt), and set the
   real domain. Then update `base_url` in `config.toml` and rebuild so absolute
   URLs (sitemap, social tags) are correct.

To redeploy after content changes: rebuild the image and restart the container.
(CI auto-deploy is a later step — manual first.)

## Phase status

**Phase 1 (this):** scaffold, design system, the full landing page (hero, idea,
flagship workflow recipes, features, demos, get-started, docs entry), the docs
section with one sample page, i18n in all three languages, Dockerfile/nginx.

**Deferred to Phase 2:** real GIF/screenshot captures (slots are placeholders),
the remaining docs pages (installation, first-run, config reference, keybindings,
concepts, full workflow recipes, bars/integration, troubleshooting), real FR/ES
content translations, search, and OVH deploy automation.
