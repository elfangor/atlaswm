#!/usr/bin/env bash
# Copy CHANGELOG.md's releases (from the first "## [" heading on) into the
# three website changelog pages, after their marker line, without the
# "### Security" sections: the site doesn't list them, CHANGELOG.md and the
# GitHub release notes do. The `website_changelog_mirrors_changelog_md` test
# checks the result. Run from anywhere in the repository.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

marker='<!-- CHANGELOG.md from here on, kept identical by a test -->'
releases=$(awk '
  !started && /^## \[/ { started = 1 }
  !started { next }
  $0 == "### Security" { skipping = 1; next }
  /^##/ { skipping = 0 }
  !skipping
' CHANGELOG.md)

for page in website/content/docs/changelog.md website/content/docs/changelog.fr.md \
            website/content/docs/changelog.es.md; do
  if ! grep -qF -- "$marker" "$page"; then
    echo "$page: marker line missing" >&2
    exit 1
  fi
  head=$(awk -v m="$marker" '$0 == m { exit } { print }' "$page")
  printf '%s\n\n%s\n\n%s\n' "$head" "$marker" "$releases" > "$page"
done
echo "synced the website changelog pages"
