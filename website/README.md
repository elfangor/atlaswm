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

## Deploy to OVH (live: https://atlaswm.elfangor.fr)

Deployed as an isolated nginx container on the server's existing **`caddy_net`**
network; the shared **Caddy** reverse proxy routes the domain to it (automatic
Let's Encrypt TLS). No host ports, so it can't collide with the other services.

**Prerequisite — DNS:** `atlaswm.elfangor.fr` resolves to the server
(`<server-ip>`) via a CNAME → `elfangor.fr`.

**First deploy (what was done):**
1. Sync the site to the server: `rsync -az --exclude public/ website/ ovh:atlaswm-web/`
2. Build + run on `caddy_net`: `ssh ovh 'cd atlaswm-web && docker compose up -d --build'`
   (`docker-compose.yml` joins the external `caddy_net`, container name `atlaswm-web`).
3. Add the Caddy route — append to `<caddy-dir>/Caddyfile`:
   ```
   atlaswm.elfangor.fr {
       reverse_proxy atlaswm-web:80
   }
   ```
   then validate + reload (atomic; a bad config keeps the old one running):
   ```sh
   docker exec <caddy-container> caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
   docker exec <caddy-container> caddy reload   --config /etc/caddy/Caddyfile --adapter caddyfile
   ```

**Update after content/site changes** (one command, route + cert persist):
```sh
rsync -az --exclude public/ website/ ovh:atlaswm-web/ && \
  ssh ovh 'cd atlaswm-web && docker compose up -d --build'
```
(`ovh` = the SSH alias for `<user>@<server>`.) If you change `base_url` or
add languages, rebuild so absolute URLs (sitemap, social tags, the lang switcher)
stay correct. CI auto-deploy is a later step.

## Phase status

**Phase 1 (this):** scaffold, design system, the full landing page (hero, idea,
flagship workflow recipes, features, demos, get-started, docs entry), the docs
section with one sample page, i18n in all three languages, Dockerfile/nginx.

**Deferred to Phase 2:** real GIF/screenshot captures (slots are placeholders),
the remaining docs pages (installation, first-run, config reference, keybindings,
concepts, full workflow recipes, bars/integration, troubleshooting), real FR/ES
content translations, search, and OVH deploy automation.
