#!/usr/bin/env python3
"""Drives check-sentences.py over crates that write a word in their code, say it by name, or where no reader sees it."""
import pathlib
import subprocess
import sys
import tempfile

CHECK = pathlib.Path(__file__).with_name("check-sentences.py").resolve()
VIEW = "impl View for Rooms {\n    const NAME: &'static str = crate::sentences::rooms_here.english();\n}\n"
PACK = {"app/rooms-view/pack/en.json": "{}", "app/rooms-view/pack/ko.json": "{}"}


def checked(files):
    """What the check says of a workspace of `files`, by the path of each under `crates/`: how it ends, and its lines."""
    with tempfile.TemporaryDirectory() as root:
        root = pathlib.Path(root)
        (root / "tools").mkdir()
        (root / "tools" / CHECK.name).write_text(CHECK.read_text())
        for path, source in files.items():
            file = root / "crates" / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(source)
            crate = next(folder.parent for folder in file.parents if folder.name in ("pack", "src"))
            draws = "[dependencies]\nview = { workspace = true }\n" if crate.name.endswith("-view") else ""
            (crate / "Cargo.toml").write_text(draws)
        ended = subprocess.run([sys.executable, str(root / "tools" / CHECK.name)], stdout=subprocess.PIPE, text=True)
        return ended.returncode, ended.stdout.splitlines()


def passes(what, source, path="app/rooms-view/src/lib.rs"):
    code, said = checked({**PACK, "app/rooms-view/src/lib.rs": VIEW, path: VIEW + source})
    assert code == 0, f"{what}: {said}"


def is_named(what, source, path="app/rooms-view/src/lib.rs"):
    files = {**PACK, "app/rooms-view/src/lib.rs": VIEW, path: VIEW + source}
    line = files[path].count("\n", 0, files[path].index("HERE")) + 1
    code, said = checked({name: text.replace("/*HERE*/", "") for name, text in files.items()})
    assert code == 1 and len(said) == 2, f"{what}: {said}"
    assert said[0].startswith(f"crates/{path}:{line}: no sentence of the pack: "), f"{what}: {said}"


BARE = 'fn drawn() -> Div {\n    div().child(/*HERE*/"No rooms yet")\n}\n'
is_named("a sentence", BARE)
is_named("one capitalized word", 'fn drawn() -> &str {\n    /*HERE*/"Search"\n}\n')
is_named("a sentence that is written into", 'fn drawn() {\n    format!(/*HERE*/"{n} rooms")\n}\n')
is_named("what a number counts", 'fn drawn() {\n    design::plural(n, /*HERE*/"room", &many)\n}\n')
is_named("a sentence in another file", BARE, "app/rooms-view/src/ui/list.rs")
is_named("a word in another language", 'fn drawn() -> &str {\n    /*HERE*/"저장"\n}\n')
is_named("a view's name", "impl View for Halls {\n    const NAME: &'static str = /*HERE*/\"Halls\";\n}\n")
is_named("a notifier's name", "impl Notifier for Halls {\n    const NAME: &'static str = /*HERE*/\"Halls\";\n}\n")
is_named("a sentence after a test", '#[cfg(test)]\nmod tests {\n    const A: &str = "Any words";\n}\n' + BARE)

passes("a sentence by its name", 'fn drawn() {\n    say!(rooms, n)\n}\n')
passes("a name", 'const CLAUDE: Words = Words::as_is("Claude Code");\n')
passes("what a view takes and opens", "impl View for Halls {\n    const ICON: &'static str = \"icons/house.svg\";\n    const TAKES: &'static [&'static str] = &[\"rooms/room\"];\n}\n")
passes("ids and paths", 'const A: [&str; 3] = ["rooms-list", "icons/search.svg", "https://duck.example/a"];\n')
passes("a line drawn", 'const A: &str = "M0 58C10 48 24 44 40 38";\n')
passes("bytes", 'const A: &[u8] = b"rooms sealed 1";\n')
passes("what is matched on", 'fn kind(name: &str) -> bool {\n    match name {\n        "Card" | "Stack" => true,\n        _ => name == "Grid",\n    }\n}\n')
passes("a log and a panic", 'fn drawn() {\n    cx.log_refused("the rooms read", &refused);\n    read.expect("a room was read");\n}\n')
passes("a comment and an attribute", '/// The rooms are "Many Rooms".\n#[doc = "Many rooms"]\nstruct A;\n')
passes("a test beside it", '#[cfg(test)]\nmod tests {\n    const A: &str = "Any words";\n}\n')
passes("a test's file", BARE.replace("/*HERE*/", ""), "app/rooms-view/src/tests/list.rs")

code, said = checked({"app/forge-view/src/lib.rs": 'impl View for Forge {}\nconst A: &str = "Open changes";\n'})
assert code == 1, f"a view with no pack: {said}"
code, said = checked({"app/forge/src/lib.rs": 'const A: &str = "Open changes";\n'})
assert code == 0, f"a crate that draws nothing: {said}"
for crate in ("sdk/newest-view", "system/identity/warning"):
    code, said = checked({**PACK, f"{crate}/pack/en.json": "{}", "app/rooms-view/src/lib.rs": VIEW})
    assert code == 1 and said[0] == f"crates/{crate}/pack: no ko.json", f"a language one pack leaves out: {said}"
REFUSES = 'fn refused() -> Error {\n    invalid(/*HERE*/"this room is closed")\n}\n'
passes("what a program refuses with", REFUSES, path="app/rooms/src/lib.rs")
is_named("what a founding refuses with", REFUSES, path="sdk/founding-procedure/src/lib.rs")
for recased in ("group.label().to_lowercase()", "say!(people).to_uppercase()", "row.words().0.to_lowercase()"):
    source = VIEW + f"fn id(group: Group) -> String {{\n    {recased}\n}}\n"
    code, said = checked({**PACK, "app/rooms-view/src/lib.rs": source})
    assert code == 1 and said[0].startswith("crates/app/rooms-view/src/lib.rs:5: a sentence in other letters"), f"{recased}: {said}"
passes("data in other letters", "fn starts(name: &str) -> String {\n    name.trim().to_lowercase()\n}\n")
print("a word in a view's code is named by its line, and nothing else is")
