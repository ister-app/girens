#!/usr/bin/env bash
# Works out the version of the next release from the commits since the last.
#
#   ci/next-version.sh [auto|patch|minor|major]
#
# Prints the version, or nothing when there is nothing to release: no commit
# since the last release, or (with `auto`) none that someone who uses Girens
# would notice. What it decided, and why, goes to stderr.
#
# The commits say how far the version goes up (see CONTRIBUTING.md): a `!`
# or `BREAKING CHANGE` the first number, `feat` the second, `fix` and `perf`
# the third. A version in Cargo.toml that has no tag yet was written by
# hand, with its notes in the metainfo, and is released as it is.
set -euo pipefail

cd "$(dirname "$0")/.."
bump="${1:-auto}"

prev=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)
current=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

# What is new, without the commits a release leaves behind.
log=$(git log --no-merges --pretty='%s%n%b' ${prev:+"${prev}..HEAD"} | grep -vP '^chore\(release\)' || true)
if [ -z "$log" ]; then
  echo "nothing new since ${prev:-the start}" >&2
  exit 0
fi

if ! git rev-parse -q --verify "refs/tags/v${current}" >/dev/null; then
  echo "v${current} is written in the tree and was never released" >&2
  echo "$current"
  exit 0
fi

if [ "$bump" = auto ]; then
  if grep -qP '^[a-z]+(\(.+\))?!:|^BREAKING[ -]CHANGE' <<<"$log"; then
    bump=major
  elif grep -qP '^feat(\(.+\))?:' <<<"$log"; then
    bump=minor
  elif grep -qP '^(fix|perf)(\(.+\))?:' <<<"$log"; then
    bump=patch
  else
    echo "nothing since ${prev} that someone who uses Girens would notice" >&2
    exit 0
  fi
fi
next=$(awk -F. -v b="$bump" '{
  if (b == "major")      printf "%d.0.0\n", $1 + 1
  else if (b == "minor") printf "%d.%d.0\n", $1, $2 + 1
  else                   printf "%d.%d.%d\n", $1, $2, $3 + 1
}' <<<"$current")
echo "v${next} (${bump}, since ${prev})" >&2
echo "$next"
