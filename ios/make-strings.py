#!/usr/bin/env python3
"""Writes the texts of the iOS app from those of the Android app.

    ios/make-strings.py

The Android app holds the texts and their translations
(`android/app/src/main/res/values*/strings.xml`); this turns each into a
`Localizable.strings` the iOS app reads by the same names. The few texts
only the iOS app has are in `ios/texts`, in the same form. A text that
depends on a number becomes one per form: `name.one`, `name.other`.

The app on an Apple Watch (`ios/Watch`) gets the few texts it shows, which
`ios/Watch/texts` names, in a file of its own.
"""
import pathlib
import re
import xml.etree.ElementTree as ET

root = pathlib.Path(__file__).resolve().parent.parent
res = root / "android/app/src/main/res"
out = root / "ios/Sources/Girens/Resources"
watch = root / "ios/Watch/Resources"
on_watch = (root / "ios/Watch/texts").read_text(encoding="utf-8").split()


def unescaped(text):
    """The text as Android shows it."""
    text = (text or "").strip()
    if len(text) >= 2 and text[0] == '"' and text[-1] == '"':
        text = text[1:-1]
    text = re.sub(r"\\u([0-9a-fA-F]{4})", lambda found: chr(int(found.group(1), 16)), text)
    text = text.replace("\\n", "\n").replace("\\'", "'").replace('\\"', '"').replace("\\@", "@")
    return text.replace("\\\\", "\\")


def for_ios(text):
    """With what stands for a value as iOS writes it: `%1$s` is `%1$@`, and
    a number is an `Int` of Swift (`%1$ld`)."""
    text = re.sub(r"%(\d+\$)?s", lambda found: "%" + (found.group(1) or "") + "@", text)
    return re.sub(r"%(\d+\$)?d", lambda found: "%" + (found.group(1) or "") + "ld", text)


def quoted(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def whole(element):
    """The text of an element with that of what is inside it (`<b>`)."""
    return "".join(element.itertext())


# What a language has no text for (a name, like that of the app) is read as
# English has it: iOS would show the name of the text instead.
english = {}
for values in sorted(res.glob("values*")):
    strings = values / "strings.xml"
    if not strings.exists():
        continue
    language = values.name.partition("-")[2] or "en"
    # By name: a text both apps have is written once, as `ios/texts` has it.
    texts = {}
    elements = list(ET.parse(strings).getroot())
    own = root / "ios/texts" / values.name / "strings.xml"
    if own.exists():
        elements += list(ET.parse(own).getroot())
    for element in elements:
        name = element.get("name")
        if element.tag == "string":
            texts[name] = for_ios(unescaped(whole(element)))
        elif element.tag == "plurals":
            for item in element:
                texts[f"{name}.{item.get('quantity')}"] = for_ios(unescaped(whole(item)))
    if language == "en":
        english = dict(texts)
    else:
        texts = {**{name: text for name, text in english.items() if name not in texts}, **texts}
    lines = [f"{quoted(name)} = {quoted(text)};" for name, text in texts.items()]
    folder = out / f"{language}.lproj"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "Localizable.strings").write_text("\n".join(lines) + "\n", encoding="utf-8")
    missing = [name for name in on_watch if name not in texts]
    if missing:
        raise SystemExit(f"{language}: the watch shows texts there are none of: {' '.join(missing)}")
    folder = watch / f"{language}.lproj"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "Localizable.strings").write_text(
        "\n".join(f"{quoted(name)} = {quoted(texts[name])};" for name in on_watch) + "\n", encoding="utf-8"
    )
    print(f"{language}: {len(lines)} texts, {len(on_watch)} on the watch")
