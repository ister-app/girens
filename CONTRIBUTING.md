# Contributing to Girens

## Commit messages

The subject of a commit follows [Conventional Commits](https://www.conventionalcommits.org):

    <type>[(scope)][!]: <description>

The weekly release reads them: they decide the next version and are the
release notes, so write the description for someone who uses Girens.

| Type | For | Version |
| --- | --- | --- |
| `feat` | something Girens could not do before | 3.1.0 → 3.2.0 |
| `fix` | something that was wrong | 3.1.0 → 3.1.1 |
| `perf` | the same, faster or lighter | 3.1.0 → 3.1.1 |
| `docs`, `test`, `ci`, `build`, `chore`, `refactor`, `style` | what a user does not notice | none |

A `!` after the type (`feat!: …`) or a `BREAKING CHANGE:` footer is for a
change someone has to act on, and makes the first number go up.

The scope is optional and names the part: `android`, `ios`, `macos`,
`windows`, `web`, `linux`, `core`, `plex`, `ister`, `jellyfin`.

    feat(android): keep the music played last for offline use
    fix(plex): show the episodes of a season in order

A pull request whose commits do not follow this fails its first check.

## The pipeline

`.github/workflows/ci.yml` runs the tests and builds every application on
each push and pull request; the builds are artifacts of the run.

`.github/workflows/server-e2e.yml` runs the tests of
`crates/girens-ister/tests/live.rs` against a real Ister server, whenever
something changes that talks to one. Started by hand it takes the image of
the server to try.
