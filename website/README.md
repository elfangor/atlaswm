# atlaswm website

The marketing landing page + user documentation for
[atlaswm](https://github.com/elfangor/atlaswm), built with
[Zola](https://www.getzola.org/) (single-binary Rust static-site generator).

- **Dark-only Catppuccin Mocha** theme; the infinite-plane motif as the recurring
  visual device.
- **Self-hosted fonts** (Space Grotesk / Inter / JetBrains Mono, subset woff2).
- **i18n: English (default) / French / Spanish** — every UI string is translated;
  a language switcher sits in the nav. Every page exists in all three languages.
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

The build was validated with **zola 0.22.1**, which the Dockerfile pins. nixpkgs
now ships zola 0.23, which rejects the templates' top-level `{% set %}`; until
the templates are updated, build and check with the pinned image instead:

```sh
docker run --rm -u "$(id -u):$(id -g)" -v "$PWD":/site -w /site \
  ghcr.io/getzola/zola:v0.22.1 check --skip-external-links
```

Output:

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

`base_url` in `config.toml` is the live domain; change it for any other deployment.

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

All three are SIL OFL 1.1. Their licence texts ship next to them as
`static/fonts/OFL-*.txt`, as the OFL requires.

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

## Deploy (live: https://atlaswm.elfangor.fr)

The live site is this Docker image on a server, behind a reverse proxy that
terminates TLS. `docker-compose.yml` runs it as the container `atlaswm-web` on
an existing external Docker network (`caddy_net`), with no published port: the
proxy reaches it as `atlaswm-web:80`. With Caddy, the route is:

```
atlaswm.elfangor.fr {
    reverse_proxy atlaswm-web:80
}
```

To update the site, copy `website/` (without `public/`) to the server and
rebuild:

```sh
rsync -az --exclude public/ website/ <server>:atlaswm-web/ && \
  ssh <server> 'cd atlaswm-web && docker compose up -d --build'
```

If you change `base_url` or add a language, rebuild, so the absolute URLs
(sitemap, social tags, language switcher) stay correct.
