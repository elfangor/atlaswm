# atlaswm website — multi-stage build.
#   stage 1: build the static site with Zola → /site/public
#   stage 2: serve it with nginx:alpine (tiny final image)
#
# Build:  docker build -t atlaswm-web website/
# Run:    docker run --rm -p 8080:80 atlaswm-web   # → http://localhost:8080

# ---------------------------------------------------------------------------
# Stage 1 — build with Zola.
# ---------------------------------------------------------------------------
# Pin a Zola version for reproducible builds. The ghcr image ships the zola
# binary; we copy the site in and run `zola build`.
# Pinned to the version the site was validated with (zola 0.22.1).
FROM ghcr.io/getzola/zola:v0.22.1 AS build

WORKDIR /site
COPY . /site

# Build into ./public. --drafts is intentionally omitted (no drafts in v1).
RUN ["zola", "build"]

# ---------------------------------------------------------------------------
# Stage 2 — serve with nginx.
# ---------------------------------------------------------------------------
FROM nginx:alpine

# Our static-site server config (gzip, cache headers, SPA-free clean URLs).
COPY nginx.conf /etc/nginx/conf.d/default.conf

# The built site.
COPY --from=build /site/public /usr/share/nginx/html

EXPOSE 80

# nginx:alpine's default CMD already runs nginx in the foreground.
HEALTHCHECK --interval=30s --timeout=3s \
  CMD wget -q -O /dev/null http://localhost/ || exit 1
