#!/usr/bin/env python3
"""Writes the version of Girens everywhere it is kept.

    ci/set-version.py <version> [<build>] [--code <number>]

The version (`3.2.0`) goes into the workspace, the Meson project, the page
for a browser, the application for an LG television, the Windows app and
the apps for Apple's systems. The build number, when given, is what tells
two builds of one version apart for a store: `CFBundleVersion` on Apple's
systems.

`--code` is the same for Android, its version code: a release writes it
down, as the number of commits up to it, so that F-Droid can read it. A
build in between gets its own from `GIRENS_VERSION_CODE`.

The release notes and the entry in the metainfo are another script's:
`ci/release-notes.sh`.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def change(path: str, pattern: str, replacement: str, count: int = 1) -> None:
    """Replaces what `pattern` finds in the file, and fails when it is not there."""
    file = ROOT / path
    text = file.read_text(encoding="utf-8")
    new, found = re.subn(pattern, replacement, text, count=count, flags=re.MULTILINE)
    if found < count:
        sys.exit(f"{path}: found no place for the version ({pattern})")
    # Byte for byte but for the version: Windows would turn the line ends.
    file.write_bytes(new.encode("utf-8"))


def plist(path: str, key: str, value: str, add_after: str | None = None) -> None:
    """Sets a string in a property list, adding it after another key when asked."""
    file = ROOT / path
    text = file.read_text(encoding="utf-8")
    pattern = rf"(<key>{key}</key>\s*<string>)[^<]*(</string>)"
    if re.search(pattern, text):
        text = re.sub(pattern, rf"\g<1>{value}\g<2>", text, count=1)
    elif add_after:
        after = rf"(\t<key>{add_after}</key>\s*<string>[^<]*</string>\n)"
        if not re.search(after, text):
            sys.exit(f"{path}: found no {add_after} to put {key} after")
        text = re.sub(after, rf"\g<1>\t<key>{key}</key>\n\t<string>{value}</string>\n", text, count=1)
    else:
        sys.exit(f"{path}: found no {key}")
    file.write_bytes(text.encode("utf-8"))


def main() -> None:
    arguments = sys.argv[1:]
    code = None
    if "--code" in arguments:
        at = arguments.index("--code")
        if at + 1 >= len(arguments) or not re.fullmatch(r"[1-9]\d*", arguments[at + 1]):
            sys.exit("--code takes a whole number")
        code = arguments[at + 1]
        del arguments[at : at + 2]
    if len(arguments) not in (1, 2) or not re.fullmatch(r"\d+\.\d+\.\d+", arguments[0]):
        sys.exit("usage: ci/set-version.py <major.minor.patch> [<build>] [--code <number>]")
    version = arguments[0]
    build = arguments[1] if len(arguments) == 2 else None
    # Apple takes up to three whole numbers with dots between them.
    if build is not None and not re.fullmatch(r"\d+(\.\d+){0,2}", build):
        sys.exit("the build number is one to three whole numbers with dots between them")

    old = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.MULTILINE).group(1)

    change("Cargo.toml", r'^version = "[^"]+"', f'version = "{version}"')
    # The crates of the workspace, which are the ones without a source.
    members = [
        re.search(r'^name = "([^"]+)"', (ROOT / manifest).read_text(), re.MULTILINE).group(1)
        for manifest in ["Cargo.toml", "search-provider/Cargo.toml"]
        + [str(p.relative_to(ROOT)) for p in sorted((ROOT / "crates").glob("*/Cargo.toml"))]
    ]
    for name in members:
        change(
            "Cargo.lock",
            rf'(^name = "{re.escape(name)}"\nversion = "){re.escape(old)}("\n(?!source))',
            rf"\g<1>{version}\g<2>",
        )
    change("meson.build", r"^(  version: ')[^']+(',)", rf"\g<1>{version}\g<2>")
    change("web/package.json", r'^(  "version": ")[^"]+(",)', rf"\g<1>{version}\g<2>")
    # The package itself, twice: at the top and as the root of the tree.
    change("web/package-lock.json", r'^(  "version": ")[^"]+(",)', rf"\g<1>{version}\g<2>")
    change("web/package-lock.json", r'^(      "version": ")[^"]+(",)', rf"\g<1>{version}\g<2>")
    change("webos/appinfo.json", r'^(    "version": ")[^"]+(",)', rf"\g<1>{version}\g<2>")
    change("windows/Girens/Girens.csproj", r"(<Version>)[^<]+(</Version>)", rf"\g<1>{version}\g<2>")
    # The Store wants four numbers, the last of which it keeps for itself.
    change(
        "windows/Girens/Package.appxmanifest",
        r'^(    Version=")[^"]+(" />)',
        rf"\g<1>{version}.0\g<2>",
    )
    gradle = "android/app/build.gradle.kts"
    change(gradle, r'^(        versionName = ")[^"]+(")', rf"\g<1>{version}\g<2>")
    if code is not None:
        change(gradle, r"^(        versionCode = )\d+$", rf"\g<1>{code}")
    for file in ("ios/Info.plist", "ios/Info-macos.plist"):
        plist(file, "CFBundleShortVersionString", version)
        if build is not None:
            plist(file, "CFBundleVersion", build, add_after="CFBundleShortVersionString")
    print(f"Girens is now {version}" + (f" (build {build})" if build else ""))


if __name__ == "__main__":
    main()
