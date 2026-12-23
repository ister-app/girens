#!/usr/bin/env bash
# Makes the guide of a release: the texts of doc/ with pictures of Girens
# taken now, as `girens-docs-<version>.zip`. The site with the documentation
# (github.com/ister-app/documentation) takes that file from the release.
#
#   ci/build-docs.sh [<version>]
#
# The pictures are taken by a walk through the page for a browser
# (web/tests/tour.spec.ts). For that, two things have to be there already:
#
#   - an Ister server with media on localhost:8080 (ci/ister-stack/up.sh);
#   - the page of Girens on localhost, at $GIRENS_TEST_PAGE (default
#     http://localhost:5183/, where `npm run dev` in web/ puts it).
set -euo pipefail

cd "$(dirname "$0")/.."

version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)}"
zip_name="girens-docs-${version}.zip"
images="doc/user/images"
languages="en nl"

# The site reads the lines at the top of a page as YAML, in which a colon
# followed by a space inside a value needs quotes around the value.
if grep -RnE '^description: [^"'"'"'].*: ' doc --include='*.md'; then
  echo "::error::put quotes around these descriptions: they have a colon in them" >&2
  exit 1
fi

echo "=== taking the pictures"
for language in $languages; do
  rm -rf "${images:?}/$language"
done
(cd web && GIRENS_TOUR=1 GIRENS_TOUR_DIR="$PWD/../$images" npx playwright test tests/tour.spec.ts)

echo "=== checking that every picture the texts name is there"
missing=0
while IFS= read -r found; do
  file="${found%%:*}"
  picture="${found#*:}"
  path="$(realpath -m "$(dirname "$file")/$picture")"
  if [ ! -s "$path" ]; then
    echo "::error::$file shows $picture, which is not there"
    missing=1
  fi
done < <(grep -RoP '!\[[^]]*\]\(\K[^)]+(?=\))' doc --include='*.md' | grep -vE ':https?://')
[ "$missing" -eq 0 ] || { echo "the guide is not made: pictures are missing" >&2; exit 1; }
for language in $languages; do
  count=$(find "$images/$language" -name '*.png' -size +0c 2>/dev/null | wc -l)
  [ "$count" -gt 0 ] || { echo "no pictures were taken in $language" >&2; exit 1; }
  echo "$language: $count pictures"
done

# When a page was last changed and by whom, for the site to show; taken from
# the history, so only with a full checkout.
stamp() { # the copy, the file in the repository
  local file="$1" source="$2" last date author
  last="$(git log -1 --format='%aI%x09%an' -- "$source")"
  [ -n "$last" ] || return 0
  date="${last%%$'\t'*}"
  author="${last#*$'\t'}"
  if [ "$(head -n 1 "$file")" = "---" ]; then
    sed -i "1a last_update:\n  date: $date\n  author: \"$author\"" "$file"
  else
    printf -- '---\nlast_update:\n  date: %s\n  author: "%s"\n---\n\n%s\n' "$date" "$author" "$(cat "$file")" > "$file"
  fi
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp -r doc "$work/doc"
if [ "$(git rev-parse --is-shallow-repository)" = "true" ]; then
  echo "a shallow checkout: the pages are not dated"
else
  while IFS= read -r file; do
    stamp "$file" "${file#"$work/"}"
  done < <(find "$work/doc" -name '*.md')
fi

echo "=== packing $zip_name"
rm -f "$zip_name"
(cd "$work" && zip -qr "$OLDPWD/$zip_name" doc -x '*/.gitkeep')
echo "made $zip_name ($(du -h "$zip_name" | cut -f1))"
