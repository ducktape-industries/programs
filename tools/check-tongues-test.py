#!/usr/bin/env python3
"""Drives check-tongues.py over crates that say a word in one language, in both, or where no reader sees it."""
import pathlib
import subprocess
import sys
import tempfile

CHECK = pathlib.Path(__file__).with_name("check-tongues.py").resolve()
SPEAKS = "impl View for Rooms {\n    const NAME: &'static str = \"Rooms here\";\n    const SPEAKS: &'static [Tongue] = &[Tongue::Korean];\n}\n"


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
            (root / "crates" / pathlib.Path(*pathlib.Path(path).parts[:2]) / "Cargo.toml").touch()
        ended = subprocess.run([sys.executable, str(root / "tools" / CHECK.name)], stdout=subprocess.PIPE, text=True)
        return ended.returncode, ended.stdout.splitlines()


def passes(what, source, path="app/rooms-view/src/lib.rs"):
    code, said = checked({"app/rooms-view/src/lib.rs": SPEAKS, path: SPEAKS + source})
    assert code == 0, f"{what}: {said}"


def is_named(what, source, why, path="app/rooms-view/src/lib.rs"):
    files = {"app/rooms-view/src/lib.rs": SPEAKS, path: SPEAKS + source}
    line = files[path].count("\n", 0, files[path].index("HERE")) + 1 if "HERE" in source else None
    code, said = checked({name: text.replace("/*HERE*/", "") for name, text in files.items()})
    assert code == 1 and len(said) == 2, f"{what}: {said}"
    assert said[0].startswith(f"crates/{path}:{line}: {why}: "), f"{what}: {said}"


BARE = 'fn drawn() -> Div {\n    div().child(/*HERE*/"No rooms yet")\n}\n'
is_named("a sentence", BARE, "in one language")
is_named("one capitalized word", 'fn drawn() -> &str {\n    /*HERE*/"Search"\n}\n', "in one language")
is_named("a sentence that is written into", 'fn drawn() {\n    format!(/*HERE*/"{n} rooms")\n}\n', "in one language")
is_named("what a number counts", 'fn drawn() {\n    design::plural(n, /*HERE*/"room", &many)\n}\n', "in one language")
is_named("a sentence in another file", BARE, "in one language", "app/rooms-view/src/ui/list.rs")
is_named("a pair with no Korean", 'fn drawn() {\n    says!("No rooms", /*HERE*/"No rooms yet")\n}\n', "English on the Korean side")
is_named("a pair the wrong way round", 'const A: Words = Words::new(/*HERE*/"방이 없습니다", "방 없음");\n', "Korean on the English side")
is_named("a sentence after a test", '#[cfg(test)]\nmod tests {\n    const A: &str = "Any words";\n}\n' + BARE, "in one language")

passes("a pair", 'fn drawn() {\n    says!(format!("{n} rooms"), format!("방 {n}개"))\n}\n')
passes("a pair for a reader it is told of", 'fn drawn() {\n    says!(tongue; "No rooms", "방이 없습니다")\n}\n')
passes("only what it is given, joined", 'fn drawn() {\n    says!(format!("{a} and {b}"), format!("{a}, {b}"))\n}\n')
passes("a name", 'const CLAUDE: Words = Words::as_is("Claude Code");\n')
passes("ids and paths", 'const A: [&str; 3] = ["rooms-list", "icons/search.svg", "https://duck.example/a"];\n')
passes("a log and a panic", 'fn drawn() {\n    cx.log_refused("the rooms read", &refused);\n    read.expect("a room was read");\n}\n')
passes("a comment and an attribute", '/// The rooms are "Many Rooms".\n#[doc = "Many rooms"]\nstruct A;\n')
passes("a test beside it", '#[cfg(test)]\nmod tests {\n    const A: &str = "Any words";\n}\n')
passes("a test's file", BARE.replace("/*HERE*/", ""), "app/rooms-view/src/tests/list.rs")

code, said = checked({"app/forge-view/src/lib.rs": 'const A: &str = "Open changes";\n'})
assert code == 0, f"a view in English alone: {said}"
paired = 'const A: Words = Words::new("Live", "진행 중");\n'
in_english = 'impl View for Forge {}\nconst B: &str = "Open changes";\n'
code, said = checked({"app/forge-view/src/lib.rs": in_english, "app/forge-view/src/keys.rs": paired})
assert code == 0, f"a view in English alone whose shortcuts have a name in both: {said}"
code, said = checked({"sdk/newest-view/src/lib.rs": paired + 'const B: &str = "Waits for you";\n'})
assert code == 1, f"a crate that views draw with, once it pairs one: {said}"
its_test = '#[cfg(test)]\nmod tests {\n    impl View for Shown {}\n}\n'
code, said = checked({"sdk/newest-view/src/lib.rs": paired + 'const B: &str = "Waits for you";\n' + its_test})
assert code == 1, f"a crate that views draw with, where a view of its own test draws it: {said}"
print("a word in one language is named by its line, and nothing else is")
