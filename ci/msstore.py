#!/usr/bin/env python3
"""Hands Girens for Windows to the Microsoft Store, and tells what is there.

    ci/msstore.py check
    ci/msstore.py show
    ci/msstore.py submit [--package <file.msixupload>] [--listing <folder>]
                         [--pictures <folder>] [--notes <file>] [--keep]

`check` asks the Store for the application and changes nothing: it tells
whether the key is taken and reaches the product. `show` prints the page as
the Store has it, a language at a time, in the form of `windows/store`.

`submit` makes one submission out of what it is given and hands it in for
certification:

  - the package takes the place of the ones that are there;
  - the texts of `<folder>/<language>/` (description.txt, features.txt and
    keywords.txt, a line each for the last two) take the place of those of
    that language, and a language the Store does not have yet is added;
  - the pictures, `<language>/*.png` in the folder of `--pictures` or else
    next to the texts, take the place of the screenshots of that language,
    in the order of their names. A language without pictures keeps the
    screenshots it has;
  - the notes are what is new in this version, for every language.

Anything left out stays as it is in the Store. A submission that is still
open is thrown away first, as there can be one at a time; one that was made
or touched in Partner Center has to be thrown away there. `--keep` leaves
the submission open instead of handing it in, to look at in Partner Center.

It speaks to the Store itself (the Microsoft Store submission API), since
the `msstore` command line cannot send pictures. The key is that of an
application in Microsoft Entra that Partner Center knows as a manager:

    MSSTORE_TENANT_ID, MSSTORE_CLIENT_ID, MSSTORE_CLIENT_SECRET
    MSSTORE_PRODUCT_ID   what the Store calls the application (9N13TDGXRZRX)
"""
import argparse
import base64
import json
import os
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

# Both can be pointed elsewhere, to try this against a Store that is not one.
LOGIN = os.environ.get("MSSTORE_LOGIN_URL", "https://login.microsoftonline.com")
STORE = os.environ.get("MSSTORE_API_URL", "https://manage.devcenter.microsoft.com")
RESOURCE = "https://manage.devcenter.microsoft.com"

# What the Store leaves room for.
DESCRIPTION = 10000
NOTES = 1500
FEATURES, FEATURE = 20, 200
KEYWORDS, KEYWORD = 7, 30
PICTURES = 10
# The package goes up in pieces: one request has room for less than it is.
PIECE = 4 * 1024 * 1024


class Failed(Exception):
    pass


def need(name: str) -> str:
    value = os.environ.get(name, "")
    if not value:
        raise Failed(f"{name} is not set")
    return value


def call(method: str, url: str, *, headers: dict | None = None, body: bytes | None = None, form: dict | None = None):
    """One request; what comes back, read as JSON when there is something."""
    if form is not None:
        body = urllib.parse.urlencode(form).encode()
    request = urllib.request.Request(url, data=body, method=method, headers=headers or {})
    # The Store is at times not there for a moment; what it refuses is not asked again.
    for attempt in range(4):
        try:
            with urllib.request.urlopen(request, timeout=300) as answer:
                text = answer.read().decode("utf-8")
                return json.loads(text) if text.strip() else None
        except urllib.error.HTTPError as error:
            said = error.read().decode("utf-8", "replace")
            if error.code < 500 or attempt == 3:
                # Without the query: that of an upload is what lets one write there.
                raise Failed(f"{method} {url.split('?')[0]} gave {error.code}: {said[:2000]}") from None
        except urllib.error.URLError as error:
            if attempt == 3:
                raise Failed(f"{method} {url.split('?')[0]} failed: {error.reason}") from None
        time.sleep(5 * (attempt + 1))


class Store:
    def __init__(self) -> None:
        self.product = need("MSSTORE_PRODUCT_ID")
        answer = call(
            "POST",
            f"{LOGIN}/{need('MSSTORE_TENANT_ID')}/oauth2/token",
            form={
                "grant_type": "client_credentials",
                "client_id": need("MSSTORE_CLIENT_ID"),
                "client_secret": need("MSSTORE_CLIENT_SECRET"),
                "resource": RESOURCE,
            },
        )
        self.token = answer["access_token"]

    def ask(self, method: str, path: str = "", data=None):
        headers = {"Authorization": f"Bearer {self.token}"}
        body = None
        if data is not None:
            headers["Content-Type"] = "application/json; charset=utf-8"
            body = json.dumps(data).encode("utf-8")
        elif method in ("POST", "PUT"):
            headers["Content-Length"] = "0"
        return call(method, f"{STORE}/v1.0/my/applications/{self.product}{path}", headers=headers, body=body)

    def application(self) -> dict:
        return self.ask("GET")


def lines(file: Path) -> list[str]:
    return [line.strip() for line in file.read_text(encoding="utf-8").splitlines() if line.strip()]


def shortened(text: str, room: int) -> str:
    """As many whole lines of the text as fit in the room the Store leaves."""
    kept: list[str] = []
    for line in text.strip().splitlines():
        if len("\n".join([*kept, line])) > room:
            break
        kept.append(line)
    return "\n".join(kept).strip() or text.strip()[:room]


def texts(folder: Path) -> dict:
    """What a folder of a language says, checked against what the Store takes."""
    told: dict = {}
    wrong: list[str] = []
    if (file := folder / "description.txt").exists():
        told["description"] = file.read_text(encoding="utf-8").strip()
        if len(told["description"]) > DESCRIPTION:
            wrong.append(f"{file} is longer than {DESCRIPTION} characters")
    for name, most, longest in (("features", FEATURES, FEATURE), ("keywords", KEYWORDS, KEYWORD)):
        if (file := folder / f"{name}.txt").exists():
            told[name] = lines(file)
            if len(told[name]) > most:
                wrong.append(f"{file} has more than {most} lines")
            wrong += [f"{file}: '{line}' is longer than {longest} characters" for line in told[name] if len(line) > longest]
    if wrong:
        raise Failed("\n".join(wrong))
    return told


def pictures_of(language: str, folders: list[Path]) -> list[Path]:
    """The pictures of a language, from the first folder that has any."""
    for folder in folders:
        found = sorted((folder / language).glob("*.png"))
        if found:
            if len(found) > PICTURES:
                raise Failed(f"{folder / language} has more than {PICTURES} pictures")
            return found
    return []


def upload(url: str, file: Path) -> None:
    """Puts the file where the Store reads the submission's files from."""
    join = "&" if "?" in url else "?"
    names: list[str] = []
    with file.open("rb") as source:
        while piece := source.read(PIECE):
            name = base64.b64encode(f"{len(names):08d}".encode()).decode()
            call("PUT", f"{url}{join}comp=block&blockid={urllib.parse.quote(name)}", body=piece,
                 headers={"Content-Type": "application/octet-stream"})
            names.append(name)
    listed = "".join(f"<Latest>{name}</Latest>" for name in names)
    call("PUT", f"{url}{join}comp=blocklist", headers={"Content-Type": "application/xml"},
         body=f'<?xml version="1.0" encoding="utf-8"?><BlockList>{listed}</BlockList>'.encode())


def check(store: Store) -> None:
    application = store.application()
    print(f"{application.get('primaryName')} ({application.get('id')}), package {application.get('packageIdentityName')}")
    for what, name in (("pendingApplicationSubmission", "open"), ("lastPublishedApplicationSubmission", "last published")):
        if found := application.get(what):
            status = store.ask("GET", f"/submissions/{found['id']}/status")
            print(f"  {name} submission {found['id']}: {status.get('status')}")
    print("The Store takes the key, and the key reaches the application.")


def show(store: Store) -> None:
    application = store.application()
    found = application.get("lastPublishedApplicationSubmission") or application.get("pendingApplicationSubmission")
    if not found:
        raise Failed("the Store has no submission of this application")
    submission = store.ask("GET", f"/submissions/{found['id']}")
    for language, listing in sorted(submission.get("listings", {}).items()):
        base = listing.get("baseListing", {})
        print(f"==> {language}: {base.get('title')}")
        print(f"--- description.txt\n{base.get('description') or ''}")
        print("--- features.txt\n" + "\n".join(base.get("features") or []))
        print("--- keywords.txt\n" + "\n".join(base.get("keywords") or []))
        print(f"--- what is new\n{base.get('releaseNotes') or ''}")
        for image in base.get("images") or []:
            print(f"--- {image.get('imageType')}: {image.get('fileName')}")
    print(f"==> packages: {', '.join(p.get('fileName', '') for p in submission.get('applicationPackages', []))}")
    print(f"==> comes out: {submission.get('targetPublishMode')}")


def submit(store: Store, arguments: argparse.Namespace) -> None:
    package = Path(arguments.package) if arguments.package else None
    if package and not package.is_file():
        raise Failed(f"{package} is not there")
    listing = Path(arguments.listing) if arguments.listing else None
    notes = shortened(Path(arguments.notes).read_text(encoding="utf-8"), NOTES) if arguments.notes else ""
    languages = sorted(folder.name for folder in listing.iterdir() if folder.is_dir()) if listing else []
    # Read before anything is asked of the Store, so that a text that does
    # not fit leaves no submission behind.
    told = {language: texts(listing / language) for language in languages}
    folders = [Path(folder) for folder in (arguments.pictures, arguments.listing) if folder]
    shown = {language: pictures_of(language, folders) for language in languages}

    application = store.application()
    if open_one := application.get("pendingApplicationSubmission"):
        print(f"Throwing away the open submission {open_one['id']}")
        store.ask("DELETE", f"/submissions/{open_one['id']}")
    submission = store.ask("POST", "/submissions")
    number = submission["id"]
    print(f"Submission {number}")

    files: list[tuple[str, Path]] = []
    if package:
        for there in submission.get("applicationPackages", []):
            there["fileStatus"] = "PendingDelete"
        submission.setdefault("applicationPackages", []).append({
            "fileName": package.name,
            "fileStatus": "PendingUpload",
            "minimumDirectXVersion": "None",
            "minimumSystemRam": "None",
        })
        files.append((package.name, package))
        print(f"  package {package.name}")

    listings = submission.setdefault("listings", {})
    title = next((one.get("baseListing", {}).get("title") for one in listings.values()), None)
    for language in languages:
        if language not in listings:
            listings[language] = {"baseListing": {"title": title, "images": []}, "platformOverrides": {}}
            print(f"  {language} is new to the Store")
        base = listings[language]["baseListing"]
        base.update(told[language])
        if shown[language]:
            images = base.get("images") or []
            for image in images:
                if image.get("imageType") == "Screenshot":
                    image["fileStatus"] = "PendingDelete"
            for picture in shown[language]:
                name = f"pictures/{language}/{picture.name}"
                images.append({"fileName": name, "fileStatus": "PendingUpload", "imageType": "Screenshot"})
                files.append((name, picture))
            base["images"] = images
        print(f"  {language}: {', '.join(told[language]) or 'no texts'}, {len(shown[language])} pictures")
    if notes:
        for one in listings.values():
            one["baseListing"]["releaseNotes"] = notes

    submission = store.ask("PUT", f"/submissions/{number}", submission)
    if files:
        with tempfile.TemporaryDirectory() as room:
            archive = Path(room) / "submission.zip"
            # A package is compressed already.
            with zipfile.ZipFile(archive, "w", zipfile.ZIP_STORED) as together:
                for name, file in files:
                    together.write(file, name)
            print(f"  sending {len(files)} files, {archive.stat().st_size // (1024 * 1024)} MB")
            upload(submission["fileUploadUrl"], archive)

    if arguments.keep:
        print("Left open: hand it in or throw it away in Partner Center.")
        return
    store.ask("POST", f"/submissions/{number}/commit")
    # The Store reads what was sent before it says whether it takes it.
    for _ in range(120):
        status = store.ask("GET", f"/submissions/{number}/status")
        if status.get("status") != "CommitStarted":
            break
        time.sleep(30)
    details = status.get("statusDetails") or {}
    for warning in details.get("warnings") or []:
        print(f"  warning {warning.get('code')}: {warning.get('details')}")
    for error in details.get("errors") or []:
        print(f"  error {error.get('code')}: {error.get('details')}")
    if status.get("status") in ("CommitStarted", "CommitFailed", "PreProcessingFailed"):
        raise Failed(f"the Store did not take submission {number}: {status.get('status')}")
    print(f"Handed in: {status.get('status')}. It comes out once it is certified, as the submission is set to.")


def main() -> None:
    # What the Store says is not always in what a Windows console writes.
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="Hands Girens for Windows to the Microsoft Store.")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check")
    commands.add_parser("show")
    one = commands.add_parser("submit")
    one.add_argument("--package")
    one.add_argument("--listing")
    one.add_argument("--pictures")
    one.add_argument("--notes")
    one.add_argument("--keep", action="store_true")
    arguments = parser.parse_args()
    if arguments.command == "submit" and not (arguments.package or arguments.listing or arguments.notes):
        parser.error("submit needs something to hand in")
    try:
        store = Store()
        {"check": check, "show": show}.get(arguments.command, lambda s: submit(s, arguments))(store)
    except Failed as failed:
        # A message of more lines is one notice to GitHub with %0A between them.
        said = "::error::" + str(failed).replace("\n", "%0A") if os.environ.get("GITHUB_ACTIONS") else f"error: {failed}"
        print(said, file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
