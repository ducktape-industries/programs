#!/usr/bin/env python3
"""Drives check-layout.py and check-publisher.py over a small workspace, with one crate at a time where it does not belong."""
import pathlib
import subprocess
import sys
import tempfile

TOOLS = pathlib.Path(__file__).resolve().parent
README = """## Crates

- `crates/app/<app>`: an application
- `crates/system/<program>`: a system program
- `crates/sdk/<crate>`: what programs are written with
- `crates/lib/<subject>/<crate>`: what several are built from, and no place of `crates/else/<crate>`
- `crates/roles/<role>`: what a role is asked
- `crates/founding`, `crates/founding/<crate>`: what founds a network
"""
LINKS_WORDS = '[dependencies]\nwords = { path = "../../lib/text/words" }\n'
RIDES = '[package.metadata.ducktape]\nships = true\nrides = "{}"\n'
CRATES = {
    "app/chat": ("chat", LINKS_WORDS),
    "app/chat/program": ("chat-program", ""),
    "app/chat/view": ("chat-view", RIDES.format("chat")),
    "app/model": ("model", LINKS_WORDS),
    "app/model/adapter/vllm": ("model-adapter-vllm", ""),
    "app/model/adapter/vllm/program": ("model-adapter-vllm-program", ""),
    "app/model/program": ("model-program", ""),
    "app/notices/view": ("notices-view", ""),
    "app/profile": ("profile", ""),
    "app/profile/contract": ("profile-contract", ""),
    "app/profile/describe": ("profile-describe", ""),
    "app/profile/program": ("profile-program", ""),
    "app/profile/trait": ("profile-trait", ""),
    "app/profile/view": ("profile-view", RIDES.format("profile")),
    "system/identity": ("identity", ""),
    "system/identity/members-view": ("members-view", RIDES.format("identity")),
    "system/identity/program": ("identity-program", ""),
    "sdk/store": ("store", ""),
    "lib/text/words": ("words", ""),
    "roles/identity": ("identity-role", ""),
    "founding": ("founding", ""),
    "founding/procedure": ("founding-procedure", ""),
}


def said(check, crates, files=(), unbuilt=()):
    """What `check` says of a workspace of `crates`, each a name and what else its Cargo.toml holds by its folder."""
    with tempfile.TemporaryDirectory() as root:
        root = pathlib.Path(root)
        built = "".join(f'[[package]]\nname = "{name}"\n' for name, _ in crates.values() if name not in unbuilt)
        written = {
            "README.md": README,
            "docs/sdk.md": "- `offered`: for whoever needs it\n",
            "Cargo.lock": built,
            **{f"tools/{tool}": (TOOLS / tool).read_text() for tool in (check, "crates_here.py")},
            **{f"crates/{at}/Cargo.toml": f'[package]\nname = "{name}"\n{more}' for at, (name, more) in crates.items()},
            **dict(files),
        }
        for path, text in written.items():
            file = root / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(text)
        ended = subprocess.run([sys.executable, root / "tools" / check], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        return ended.returncode, ended.stdout.splitlines()


def stands(what, changed=()):
    code, lines = said("check-layout.py", CRATES | dict(changed))
    assert code == 0, f"{what}: {lines}"


def is_refused(what, at, crate, why, **how):
    code, lines = said("check-layout.py", CRATES | {at: crate}, **how)
    assert code == 1 and [f"crates/{at}: {why}"] == [line for line in lines if line.startswith(f"crates/{at}: ")], f"{what}: {lines}"


stands("each crate in its place")
stands("a library of two apps, and one that any repository may take", {"lib/text/offered": ("offered", ""), "app/chat": ("chat", LINKS_WORDS + 'offered = { path = "../../lib/text/offered" }\n')})
NO_PLACE = 'README.md, "Crates", has no such place'
is_refused("a group README does not list", "halo/chat", ("chat-halo", ""), NO_PLACE)
is_refused("one that stands in a sentence of README and not at a line's head", "else/chat", ("chat-else", ""), NO_PLACE)
is_refused("a library beside the subjects", "lib/seal", ("seal", ""), NO_PLACE)
is_refused("a part of a part", "app/chat/view/line", ("line", ""), NO_PLACE)
is_refused("a part beside its app", "app/chat-tile", ("chat-tile", ""), "crates/app/chat-tile holds no `program` and no `view`: it is a part of an app, and stands in that app's folder")
is_refused("another name than its folder's", "app/chat/contract", ("chat-shapes", ""), "it is called chat-shapes, and its folder says chat-contract or contract")
is_refused("a role called otherwise", "roles/blobs", ("blobs", ""), "it is called blobs, and its folder says blobs-role")
is_refused("a screen of another program", "app/chat/people-view", ("people-view", RIDES.format("identity")), "its screen ships in identity's code (`rides`), so it stands in crates/system/identity")
TIDY_TOO = ("chat", LINKS_WORDS + 'tidy = { path = "../../lib/text/tidy" }\n')
code, lines = said("check-layout.py", CRATES | {"app/chat": TIDY_TOO, "lib/text/tidy": ("tidy", "")})
assert code == 1 and lines == ["crates/lib/text/tidy: only crates/app/chat is built from it, so it stands there"], lines
NOWHERE = "cargo builds it nowhere: no `members` of Cargo.toml matches its folder and no crate links it"
is_refused("one cargo does not know", "app/chat/tidy", ("tidy", ""), NOWHERE, unbuilt=["tidy"])
code, lines = said("check-layout.py", {at: crate for at, crate in CRATES.items() if not at.startswith("roles/")})
assert code == 1 and lines == ['crates/roles/<role>: README.md, "Crates", lists it, and no crate stands there'], lines

ADDRESS = 'const GET: &str = "https://ducktape.industries";\n'
code, lines = said("check-publisher.py", CRATES, {"crates/app/profile/src/lib.rs": ADDRESS, "crates/app/profile/README.md": ADDRESS})
assert code == 0, f"who keeps the address: {lines}"
for at in ("app/profile/view", "app/chat", "system/identity/members-view"):
    code, lines = said("check-publisher.py", CRATES, {f"crates/{at}/src/lib.rs": ADDRESS})
    assert code == 1 and lines[0].startswith(f"crates/{at}/src/lib.rs:1: "), f"another crate writes it, {at}: {lines}"
code, lines = said("check-publisher.py", CRATES | {"app/profile": ("about", "")})
assert code == 1 and lines[0].startswith("no crate is called profile: "), lines
print("check-layout-test: each crate that stands or is called wrong is refused, and only who keeps the address may write it")
