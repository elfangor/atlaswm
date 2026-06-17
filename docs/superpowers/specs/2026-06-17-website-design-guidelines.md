# atlaswm website — UX / design guidelines

**Date:** 2026-06-17 · **Status:** living draft (we iterate). Companion to
`2026-06-17-website-design.md`. Defaults below are recommendations — the
**Open taste calls** at the end are yours to confirm/adjust.

## North star

**The site should feel like atlaswm.** Same palette you daily-drive (catppuccin),
the infinite-plane motif as a recurring device, and motion that echoes the
compositor's own easing. A visitor should sense the product's character before
reading a word. Principles:

1. **Show, don't tell** — visuals (GIFs, concept SVGs) lead; prose supports.
2. **Coherent with the product** — plane motif, catppuccin, ease-out motion.
3. **Technical confidence** — clean, dense-but-breathable; **code is first-class**.
4. **Fast & light** — static, optimized assets, no heavy JS framework.
5. **Accessible** — AA contrast, `prefers-reduced-motion`, semantic HTML, keyboard.

## Color — Catppuccin (dark-first)

Use the **Mocha** flavor as the base (matches the user's setup). Semantic roles:

| Role | Mocha token | Hex |
|---|---|---|
| Page background | base | `#1e1e2e` |
| Raised surface / cards | mantle / surface0 | `#181825` / `#313244` |
| Deepest (code blocks) | crust | `#11111b` |
| Body text | text | `#cdd6f4` |
| Muted text | subtext0 / overlay0 | `#a6adc8` / `#6c7086` |
| **Primary accent** (CTAs, viewport frame, logo dot) | mauve | `#cba6f7` |
| Links / secondary | blue / sapphire | `#89b4fa` / `#74c7ec` |
| Positive / "✓" | green | `#a6e3a1` |
| Highlight | peach / yellow | `#fab387` / `#f9e2af` |
| Warning / draft | red | `#f38ba8` |

One primary accent (**mauve**) carries the brand; others are sparing. (Optional
**Latte** light theme + toggle is a later iteration, not v1.)

## Typography

Self-hosted (no CDN — perf/privacy/offline), woff2, `font-display:swap`.

- **Headings:** *Space Grotesk* — geometric, a touch techy, distinctive.
- **Body / UI:** *Inter* — clean, highly legible at small sizes.
- **Mono:** *JetBrains Mono* — code, inline labels, the `atlas·wm` logo. On-brand
  for a WM/terminal product; used deliberately, not everywhere.
- **Scale (responsive `clamp`):** h1 34–56px / h2 24–34px / h3 17px / body 16px /
  small 13–14px. Line-height 1.6 body, 1.05–1.15 headings. Tight letter-spacing on
  big headings (−0.5 to −1px).

## Layout & spacing

- Content max-width **1080px**; wide visual stages may bleed to ~1200px.
- **8px spacing scale** (8/16/24/32/48/64). Section vertical padding 64px (40 mobile).
- **Radius:** 10–16px (cards/buttons 10–14, stages 16). Borders: 1px `surface0`.
- **Elevation:** soft, large-radius shadows on the hero stage only
  (`0 30px 80px -40px #000`); cards stay flat with a 1px border.

## The plane motif (signature device)

The site's recurring visual identity, reused across sections for cohesion:

- **Subtle grid background** (the 46px line/dot grid) behind hero + concept SVGs.
- **The viewport frame** — a mauve, rounded rectangle with a small label tab — is
  *the monitor looking onto the plane*. Reuse it to frame GIFs/screenshots
  ("monitor chrome") so every visual reads as "a view onto the plane."
- **Window glyph** — rounded rect + 3-dot title bar + faux content; the unit of
  every concept diagram. Consistent stroke (1px `surface1`), catppuccin fills.

## Components

- **Nav** — sticky, blurred translucent mantle, 60px; logo left, links right, a
  GitHub CTA. Collapses to a menu on mobile.
- **Buttons** — primary (mauve bg, crust text), ghost (1px border, text). Hover:
  slight lift + brightness.
- **Feature card** — flat, 1px border, icon + title + one-line.
- **Recipe card** (flagship) — name, one-liner, a small **config snippet**, and a
  **GIF in viewport chrome**; links to the matching docs recipe.
- **Code block** — crust bg, 1px border, restrained syntax tinting (mauve
  keywords, green strings, overlay comments). Copy button.
- **Pills/badges** — status ("✓ runs nested or as a session"), tags.
- **GIF/screenshot frame** — consistent viewport-chrome wrapper; `loading="lazy"`,
  a poster image, and `<video>` (muted/loop/playsinline) preferred over GIF where
  the section allows (smaller + crisper), GIF as fallback.

## Motion

- **Subtle & purposeful.** Echo atlaswm's own curves: **ease-out-cubic**,
  ~150–300ms for hovers/reveals; the hero plane-pan loop ~16s ease-in-out.
- Scroll-reveal: gentle fade/translate, once, small distance.
- **Always** honor `prefers-reduced-motion: reduce` → freeze the pan loop, drop
  scroll animations, show static posters for media.

## Imagery / SVG conventions

- Concept SVGs share the window-glyph + grid language above; thin strokes, flat
  catppuccin fills, the mauve viewport frame for "what you see."
- Real captures: 16:9 or the monitor's ratio; framed in viewport chrome; GIFs
  palette-optimized + fps-capped (≤15) for weight, mp4/webm alongside.

## Accessibility & performance

- Contrast: verify accent-on-base for text (mauve/blue on base pass for large; use
  `text`/`subtext` for body). Don't rely on color alone (icons + labels).
- Reduced-motion fallbacks for every animation. Semantic landmarks (`nav`/`main`/
  `section`/`footer`), real headings, focus-visible styles, keyboard-navigable.
- Lazy-load below-the-fold media; inline critical CSS; self-host fonts; target a
  light Lighthouse footprint (it's static — should be trivial).

## Responsive

- Mobile-first; breakpoints ~760px (stack 2-col → 1) and ~1080px (container).
- The hero plane SVG + grids reflow; nav links collapse; type scales via `clamp`.

## Open taste calls (confirm / adjust — we'll iterate)

1. **Theme mode:** dark-only (Mocha) for v1 — OK? (Latte + toggle later.)
2. **Fonts:** Space Grotesk + Inter + JetBrains Mono — that vibe, or
   leaner (Inter + mono), more terminal-y (mono-forward headings), or a
   specific font you like?
3. **Motion level:** subtle/echo-the-WM (recommended) vs livelier/more playful
   vs minimal/mostly-static.
4. Any reference sites whose look you want to borrow from (so I can match the
   feel)?
