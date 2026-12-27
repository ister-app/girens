#!/usr/bin/env python3
"""Writes the notes of a release from the commits since the one before.

    ci/release-notes.py <version> [<previous tag>]
    ci/release-notes.py --told <version>
    ci/release-notes.py --store <version>

It writes `RELEASE_NOTES.md` (what the release on GitHub says), puts the
same at the top of `CHANGELOG.md`, and gives the version its entry in the
metainfo, which is what GNOME Software and Flathub show. An entry that is
already there, written by hand, is kept and only gets today's date.

The commits are grouped by the type of their subject (see CONTRIBUTING.md).
One that does not follow the convention is listed all the same: a commit
that silently goes missing is worse than a section that looks odd.

With `--told` it only prints what the metainfo tells of a version, as plain
text: what a store shows as "what is new". `--store` prints the same in the
500 characters F-Droid and Google Play leave for it: whole lines, as many
as fit.
"""
import datetime
import html
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
METAINFO = ROOT / "data/nl.g4d.Girens.metainfo.xml.in"
SUBJECT = re.compile(r"^(?P<type>[a-z]+)(\((?P<scope>[^)]+)\))?(?P<breaking>!)?: (?P<text>.+)$")
# What someone who uses Girens notices, and so what the metainfo tells.
NOTICED = ("feat", "fix", "perf")


def git(*arguments: str) -> str:
    return subprocess.run(
        ["git", *arguments], cwd=ROOT, check=True, capture_output=True, text=True
    ).stdout.strip()


def commits(previous: str) -> list[tuple[str, str]]:
    """The commits since the previous release: (short hash, subject), newest first."""
    span = f"{previous}..HEAD" if previous else "HEAD"
    lines = git("log", "--no-merges", "--pretty=%h %s", span).splitlines()
    pairs = [tuple(line.split(" ", 1)) for line in lines if " " in line]
    return [(sha, subject) for sha, subject in pairs if not subject.startswith("chore(release)")]


def sentence(text: str) -> str:
    return text[:1].upper() + text[1:]


def written_entry(version: str) -> str | None:
    """The entry of this version in the metainfo, when someone wrote one."""
    found = re.search(
        rf'    <release date="[^"]*" version="{re.escape(version)}">.*?</release>\n',
        METAINFO.read_text(encoding="utf-8"),
        re.DOTALL,
    )
    return found.group(0) if found else None


def entry_as_markdown(entry: str) -> str:
    lines = []
    for kind, text in re.findall(r"<(p|li)>(.*?)</\1>", entry, re.DOTALL):
        text = html.unescape(re.sub(r"\s+", " ", text).strip())
        lines.append(f"- {text}" if kind == "li" else f"{text}\n")
    return "\n".join(lines)


def shortened(text: str, room: int = 500) -> str:
    """As many whole lines of the text as fit in the room a store leaves."""
    kept: list[str] = []
    for line in text.splitlines():
        if len("\n".join([*kept, line])) > room:
            break
        kept.append(line)
    # A first line that is too long by itself is cut, rather than left out.
    return "\n".join(kept).rstrip() or text[: room - 1].rstrip() + "…"


def main() -> None:
    if len(sys.argv) == 3 and sys.argv[1] == "--told":
        # What the metainfo tells of a version, as plain text: for a store.
        entry = written_entry(sys.argv[2].removeprefix("v"))
        print(entry_as_markdown(entry) if entry else "Small improvements.")
        return
    if len(sys.argv) == 3 and sys.argv[1] == "--store":
        entry = written_entry(sys.argv[2].removeprefix("v"))
        print(shortened(entry_as_markdown(entry)) if entry else "Small improvements.")
        return
    if len(sys.argv) not in (2, 3):
        sys.exit("usage: ci/release-notes.py <version> [<previous tag>]")
    version = sys.argv[1].removeprefix("v")
    previous = sys.argv[2] if len(sys.argv) == 3 else ""
    if not previous:
        try:
            previous = git("describe", "--tags", "--abbrev=0")
        except subprocess.CalledProcessError:
            previous = ""
    repo = os.environ.get("GITHUB_REPOSITORY", "ister-app/girens")
    log = commits(previous)

    groups: dict[str, list[str]] = {}
    told: list[str] = []
    for sha, subject in log:
        link = f"([`{sha}`](https://github.com/{repo}/commit/{sha}))"
        found = SUBJECT.match(subject)
        if not found:
            title = "Other changes"
        elif found["breaking"]:
            title = "Changes to act on"
        elif found["type"] == "feat":
            title = "New"
        elif found["type"] in ("fix", "perf") and found["scope"] != "deps":
            title = "Fixed"
        elif found["scope"] == "deps":
            title = "Dependencies"
        else:
            title = "Behind the scenes"
        groups.setdefault(title, []).append(f"- {subject} {link}")
        if found and (found["type"] in NOTICED or found["breaking"]) and found["scope"] != "deps":
            told.append(sentence(found["text"]))

    written = written_entry(version)
    notes = [f"## Girens {version}", ""]
    if written:
        notes += [entry_as_markdown(written), ""]
    notes += [
        "| For | Where |",
        "|---|---|",
        "| Linux | [Flathub](https://flathub.org/apps/nl.g4d.Girens), or `nl.g4d.Girens.flatpak` below |",
        f"| Android | `Girens-{version}-android.apk` below |",
        f"| Windows | the Microsoft Store, or `Girens-{version}-windows-x64.zip` below |",
        f"| Mac | the App Store, or `Girens-{version}-macos.dmg` below |",
        "| iPhone and iPad | the App Store |",
        f"| A browser | <https://girens.ister.app>, `ghcr.io/ister-app/girens:{version}`, "
        f"or `girens-web-{version}.tar.gz` below |",
        "",
    ]
    for title in ("Changes to act on", "New", "Fixed", "Dependencies", "Behind the scenes", "Other changes"):
        if title in groups:
            notes += [f"### {title}", "", *groups[title], ""]
    if previous:
        notes.append(f"**All changes**: https://github.com/{repo}/compare/{previous}...v{version}")
    text = "\n".join(notes).rstrip() + "\n"
    (ROOT / "RELEASE_NOTES.md").write_text(text, encoding="utf-8")

    changelog = ROOT / "CHANGELOG.md"
    older = ""
    if changelog.exists():
        older = changelog.read_text(encoding="utf-8").split("\n", 1)[-1].lstrip("\n")
    changelog.write_text("# Changelog\n\n" + text + ("\n" + older if older else ""), encoding="utf-8")

    today = datetime.date.today().isoformat()
    metainfo = METAINFO.read_text(encoding="utf-8")
    if written:
        dated = re.sub(r'date="[^"]*"', f'date="{today}"', written, count=1)
        metainfo = metainfo.replace(written, dated)
    else:
        if told:
            items = "".join(f"          <li>{html.escape(line, quote=False)}</li>\n" for line in told)
            body = f"        <ul>\n{items}        </ul>\n"
        else:
            body = "        <p>Small improvements.</p>\n"
        entry = (
            f'    <release date="{today}" version="{version}">\n'
            '      <description translate="no">\n'
            f"{body}"
            "      </description>\n"
            "    </release>\n"
        )
        if "  <releases>\n" not in metainfo:
            sys.exit("the metainfo has no <releases> to add to")
        metainfo = metainfo.replace("  <releases>\n", "  <releases>\n" + entry, 1)
    METAINFO.write_text(metainfo, encoding="utf-8")
    print(f"wrote the notes of {version} ({len(log)} commits since {previous or 'the start'})", file=sys.stderr)


if __name__ == "__main__":
    main()
