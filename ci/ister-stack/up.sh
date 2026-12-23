#!/usr/bin/env bash
# Starts the Ister server of this folder and has it read its media, so that
# what the guide shows and what the page is checked with is there.
#
#   TESTDATA_DIR=<checkout of ister-app/testdata> ci/ister-stack/up.sh
#
# Needs docker (or podman) with compose, curl, jq, and ffmpeg for the media,
# which the scripts of testdata make. `docker compose down -v` in this folder
# takes it all away again.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
: "${TESTDATA_DIR:?set TESTDATA_DIR to a checkout of ister-app/testdata}"
export TESTDATA_DIR
# The image of the server, as pinned.
[ -n "${SERVER_IMAGE_TAG:-}" ] || SERVER_IMAGE_TAG=$(sed -n 's/^SERVER_IMAGE_TAG=//p' "$here/../pins.env")
export SERVER_IMAGE_TAG

compose="docker compose"
command -v docker >/dev/null || compose="podman-compose"

echo "==> Making the media in $TESTDATA_DIR"
(
  cd "$TESTDATA_DIR"
  # create_mkv.sh ends on the status of its last command, whatever that was.
  ./create_mkv.sh || true
  ./create_books.sh
  ./create_comics.sh
)

echo "==> Starting the server ($SERVER_IMAGE_TAG)"
(cd "$here" && $compose up -d)

wait_for() { # seconds, what, command…
  local limit=$1 what=$2
  shift 2
  for _ in $(seq 1 "$limit"); do
    "$@" >/dev/null 2>&1 && return 0
    sleep 1
  done
  echo "timed out waiting for $what" >&2
  (cd "$here" && $compose ps && $compose logs --tail 80 server keycloak) >&2 || true
  exit 1
}
wait_for 300 "Keycloak" curl -fsS http://localhost:8060/realms/Ister/.well-known/openid-configuration
wait_for 300 "the server" curl -fsS http://localhost:8080/.well-known/ister

token() {
  curl -fsS http://localhost:8060/realms/Ister/protocol/openid-connect/token \
    -d grant_type=password -d client_id=ister -d username=ister -d password=ister | jq -r .access_token
}
gql() { # query
  curl -fsS http://localhost:8080/graphql -H 'Content-Type: application/json' \
    -H "Authorization: Bearer $(token)" -d "$(jq -n --arg q "$1" '{query: $q}')"
}

echo "==> Reading the media"
gql 'mutation { scanLibraries }' | jq -e '.data.scanLibraries == true' >/dev/null \
  || { echo "the server did not start reading its libraries" >&2; exit 1; }

# The server reads behind the scenes; wait until every kind is there.
counted() {
  local shows movies albums books series
  shows=$(gql '{ shows(size: 1) { totalElements } }' | jq -r '.data.shows.totalElements // 0')
  movies=$(gql '{ movies(size: 1) { totalElements } }' | jq -r '.data.movies.totalElements // 0')
  albums=$(gql '{ albums(size: 1) { totalElements } }' | jq -r '.data.albums.totalElements // 0')
  books=$(gql '{ books(size: 1) { totalElements } }' | jq -r '.data.books.totalElements // 0')
  series=$(gql '{ series(size: 1) { totalElements } }' | jq -r '.data.series.totalElements // 0')
  echo "    shows=$shows movies=$movies albums=$albums books=$books comics=$series" >&2
  [ "$shows" -gt 0 ] && [ "$movies" -gt 0 ] && [ "$albums" -gt 0 ] && [ "$books" -gt 0 ] && [ "$series" -gt 0 ]
}
for _ in $(seq 1 60); do
  if counted; then
    # What it found is looked at file by file after that: covers, lengths.
    sleep "${SETTLE_SECONDS:-45}"
    echo "==> The server is ready on http://localhost:8080 (ister / ister)"
    exit 0
  fi
  sleep 5
done
echo "the server did not find all its media" >&2
(cd "$here" && $compose logs --tail 120 server) >&2 || true
exit 1
