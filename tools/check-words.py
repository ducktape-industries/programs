#!/usr/bin/env python3
# What a program tells an agent has to do on a network that holds none of this repository's files: its `about`, its ops'
# and queries' descriptions, and its guide down to `# Inside <program>`, which is for whoever changes its code
# (AGENTS.md, "What a program tells an agent"). So none of these points into the repository, names a network of ours or
# one of its tasks, a program with a screen lists the links that open it, and every `## heading` named anywhere stands
# in a guide. forge's programs may name `src/…`, a README or an AGENTS.md: there they are any repository's. A path
# under a folder the guide had its reader make (`programs/…`, `mine/…`) is on the reader's own disk, and the SDK's own
# address is read by anyone from its public copy (programs, "Get the source"), so both may stand.
import re
import sys
from pathlib import Path
from urllib.parse import quote, unquote

ROOT = Path(__file__).resolve().parent.parent
SAID = re.compile(r'(?:\btool_about\(\s*|\bdescription\s*=\s*|\bDESCRIPTION: &\'static str\s*=\s*)"((?:\\.|[^"\\])*)"', re.S)
LISTED = re.compile(r'"[A-Z]\w*",\s*"((?:\\.|[^"\\])*)"', re.S)
INSIDE = re.compile(r"^# Inside\b", re.M)
FENCED = re.compile(r"^```.*?^```$", re.M | re.S)
OURS = (
    (re.compile(r"(?<!/)\b(?:crates|docs|tools)/[\w.-]+"), "points into this repository"),
    (re.compile(r"duckpond(?!-725bcad1/forge/)|/prompts/network|/shared/(?:jobs|manual|agents/tech)\b"), "names a network of ours"),
    (re.compile(r"\b(?:task|change|run|QA|eng|engineering) #?\d{3,}\b|\((?:orthory|eddy|chief|tech)\b"), "names our own work"),
)
ANY_REPOSITORY = re.compile(r"(?<!/)\bsrc/[\w.-]+|(?<!/)\bREADME\b|\bAGENTS\.md\b"), "points into this repository"
LINK = re.compile(r"duck://[^\s`\"'()|,;]+")
NAMED = re.compile(r"(?<![#\n])(?<!^)#{2,3} (?=[A-Z0-9])")
SDK = "duck://duckpond-725bcad1/forge/"
HEADING = re.compile(r"^#{2,3} (.+?)\s*$", re.M)
SCREENS = {"blobs": "storage", "halo": "node", "identity": "members", "valset": "network", "updates": "software"}


def main():
    guides = {folder: folder / "README.md" for folder in sorted(where.parent for where in ROOT.glob("crates/**/describe") if (where / "Cargo.toml").is_file()) if "sdk" not in folder.parts}
    wrong, headings = [], set()
    for folder, guide in guides.items():
        if not guide.is_file():
            wrong.append(f"{folder.relative_to(ROOT)}: no README.md, so the program has no guide")
            continue
        headings.update(HEADING.findall(FENCED.sub("", guide.read_text())))
    for folder, guide in guides.items():
        marks = OURS if folder.name.startswith("forge") else (*OURS, ANY_REPOSITORY)
        for path, line, text in told(folder, guide):
            for mark, why in marks:
                for found in mark.finditer(text):
                    wrong.append(f"{path.relative_to(ROOT)}:{line + text.count(chr(10), 0, found.start())}: {found[0]!r} {why}")
            for link in LINK.finditer(text):
                if link[0] != SDK and not re.search(r"[<…{*]|\.\.\.", link[0]) and not opens(link[0].rstrip(".:*")):
                    wrong.append(f"{path.relative_to(ROOT)}:{line + text.count(chr(10), 0, link.start())}: {link[0]} opens nothing: only letters, digits and - . _ ~ stand plain in a part, and the @ before the link's own program; all else is %XX, and a / parts it")
            for named in NAMED.finditer(text):
                rest = " ".join(text[named.end() : named.end() + 200].split())
                if not any(rest.startswith(heading) for heading in headings):
                    wrong.append(f"{path.relative_to(ROOT)}:{line + text.count(chr(10), 0, named.start())}: no guide has the heading {rest[:60]!r}")
        if guide.is_file() and has_a_screen(folder) and "\n## Links\n" not in guide.read_text():
            wrong.append(f"{guide.relative_to(ROOT)}: no `## Links`, though a view shows this program")
    print("\n".join(wrong) or f"check-words: what {len(guides)} programs tell an agent holds on any network")
    return bool(wrong)


# As ducklink reads a link (core): each part spelled the one way it writes it, and none holding a slash.
def opens(link):
    _, _, path = link.removeprefix("duck://").partition("/")
    return not path or all(part and "/" not in unquote(part) and quote(unquote(part), safe="") == part for part in path.removeprefix("@").split("/"))


# The guide down to what is for its code's own readers, then each description its crates declare.
def told(folder, guide):
    if guide.is_file():
        text = guide.read_text()
        inside = INSIDE.search(text)
        yield guide, 1, text[: inside.start()] if inside else text
    chain = folder.name == "chain"
    for source in sorted({*folder.rglob("*.rs"), *((folder.parent / "contract").rglob("*.rs") if chain else ())}):
        if "tests" in source.parts or source.name.startswith("tests"):
            continue
        text = source.read_text()
        # a tools.rs lists them as calls: op("Open", "Start a link ...", ...)
        for said in (*SAID.finditer(text), *(LISTED.finditer(text) if source.name == "tools.rs" else ())):
            yield source, text.count("\n", 0, said.start(1)) + 1, said[1].replace("\\n", " ").replace('\\"', '"')


def has_a_screen(folder):
    name = folder.parent.name.removeprefix("halo-extension-") if folder.name == "chain" else folder.name
    return (ROOT / f"crates/app/{SCREENS.get(name, name)}-view").is_dir()


if __name__ == "__main__":
    sys.exit(main())
