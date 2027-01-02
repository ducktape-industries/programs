#!/usr/bin/env python3
"""Drives check-sentences.py over crates that write a word in their code, say it by name, or where no reader sees it."""
import json
import pathlib
import subprocess
import sys
import tempfile

CHECK = pathlib.Path(__file__).with_name("check-sentences.py").resolve()
VIEW = "impl View for Rooms {\n    const NAME: &'static str = crate::sentences::rooms_here.english();\n}\n"
PACK = {"app/rooms/view/pack/en.json": "{}", "app/rooms/view/pack/ko.json": "{}"}


def checked(files):
    """What the check says of a workspace of `files`, by the path of each under `crates/`: how it ends, and its lines."""
    with tempfile.TemporaryDirectory() as root:
        root = pathlib.Path(root)
        (root / "tools").mkdir()
        for tool in (CHECK, CHECK.with_name("crates_here.py")):
            (root / "tools" / tool.name).write_text(tool.read_text())
        for path, source in files.items():
            file = root / "crates" / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(source)
            for crate in (folder.parent for folder in file.parents if folder.name in ("pack", "src")):
                group, *parts = crate.relative_to(root / "crates").parts
                name = "-".join(parts[-1:] if group in ("lib", "sdk") else [group, *parts] if group == "founding" else parts)
                draws = "[dependencies]\nview = { workspace = true }\n" if name.endswith("-view") else ""
                (crate / "Cargo.toml").write_text(f'[package]\nname = "{name}"\n{draws}')
                if group in ("app", "system") and len(parts) == 1:
                    (crate / "program").mkdir(exist_ok=True)
                    (crate / "program/Cargo.toml").write_text(f'[package]\nname = "{name}-program"\n')
        ended = subprocess.run([sys.executable, str(root / "tools" / CHECK.name)], stdout=subprocess.PIPE, text=True)
        return ended.returncode, ended.stdout.splitlines()


def passes(what, source, path="app/rooms/view/src/lib.rs"):
    code, said = checked({**PACK, "app/rooms/view/src/lib.rs": VIEW, path: VIEW + source})
    assert code == 0, f"{what}: {said}"


def is_named(what, source, path="app/rooms/view/src/lib.rs"):
    files = {**PACK, "app/rooms/view/src/lib.rs": VIEW, path: VIEW + source}
    line = files[path].count("\n", 0, files[path].index("HERE")) + 1
    code, said = checked({name: text.replace("/*HERE*/", "") for name, text in files.items()})
    assert code == 1 and len(said) == 2, f"{what}: {said}"
    assert said[0].startswith(f"crates/{path}:{line}: no sentence of the pack: "), f"{what}: {said}"


BARE = 'fn drawn() -> Div {\n    div().child(/*HERE*/"No rooms yet")\n}\n'
is_named("a sentence", BARE)
is_named("one capitalized word", 'fn drawn() -> &str {\n    /*HERE*/"Search"\n}\n')
is_named("a sentence that is written into", 'fn drawn() {\n    format!(/*HERE*/"{n} rooms")\n}\n')
is_named("what a number counts", 'fn drawn() {\n    design::plural(n, /*HERE*/"room", &many)\n}\n')
is_named("a sentence in another file", BARE, "app/rooms/view/src/ui/list.rs")
is_named("a word in another language", 'fn drawn() -> &str {\n    /*HERE*/"저장"\n}\n')
is_named("a view's name", "impl View for Halls {\n    const NAME: &'static str = /*HERE*/\"Halls\";\n}\n")
is_named("a notifier's name", "impl Notifier for Halls {\n    const NAME: &'static str = /*HERE*/\"Halls\";\n}\n")
is_named("a sentence after a test", '#[cfg(test)]\nmod tests {\n    const A: &str = "Any words";\n}\n' + BARE)

WORDED = {"a_network_may_word": {"others": "others", "rooms": "Rooms"}, "no_network_may_word": {"end": "End {what}"}}
KIT = """pub fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        _ => say!(rooms),
    }
}
"""


def holds(what, held, source):
    """`held` is each sentence, by its crate, that the check finds the one no network may word to hold."""
    path = "app/rooms/view/src/lib.rs"
    files = {**PACK, "sdk/view/pack/ko.json": "{}", "sdk/view/src/words.rs": KIT, path: VIEW + source}
    files.update({f"{crate}/pack/en.json": json.dumps(WORDED) for crate in ("app/rooms/view", "sdk/view")})
    code, said = checked(files)
    line = files[path].count("\n", 0, files[path].index("say!(end")) + 1
    named = [f"crates/{path}:{line}: no network may word end, and may word {name} of {crate}, which it holds" for crate, name in held]
    assert said[: len(said) - code] == (named or said[:1]) and code == bool(held), f"{what}: {said}"


OTHERS = [("rooms-view", "others")]
LISTED = [("view", "rooms")]
for what, held, body in (
    ("one in its values", OTHERS, "say!(end, what = say!(others))"),
    ("a let", OTHERS, "let what = match n {\n        0 => String::new(),\n        _ => say!(others),\n    };\n    say!(end, what)"),
    ("a let of more names", OTHERS, "let (of, what) = (room.of, say!(others));\n    say!(end, what)"),
    ("a let else", OTHERS, "let Some(what) = room.what.or(say!(others)) else {\n        return Words::default();\n    };\n    say!(end, what)"),
    ("a let through another", OTHERS, "let kind = say!(others);\n    let what = design::quoted(kind);\n    say!(end, what)"),
    ("a name set after its let", OTHERS, "let what;\n    what = say!(others);\n    say!(end, what)"),
    ("one by its path", OTHERS, "say!(end, what = crate::sentences::others)"),
    ("a closure", OTHERS, "let named = |n| say!(others, n);\n    say!(end, what = named(2))"),
    ("a function of another crate", LISTED, "say!(end, what = view::words::listed(&room.names))"),
    ("what the room is called", [], "say!(end, what = room.what)"),
    ("one said beside it", [], "let title = say!(others);\n    say!(end, what = room.what)"),
    ("a let else that says one as it leaves", [], "let Some(what) = room.what() else {\n        return say!(others);\n    };\n    say!(end, what)"),
):
    holds(what, held, f"fn drawn(room: &Room, n: u64) -> Words {{\n    {body}\n}}\n")
CALLED = "fn called(room: &Room) -> String {\n    room.name.clone().unwrap_or_else(|| say!(others))\n}\n"
ENDS = "fn ends(what: &str) -> Words {\n    say!(end, what)\n}\n"
holds("a function that answers", OTHERS, CALLED + "fn drawn(room: &Room) -> Words {\n    say!(end, what = called(room))\n}\n")
holds("what a caller hands it", OTHERS, ENDS + CALLED + "fn drawn(room: &Room) -> Words {\n    let called = called(room);\n    ends(&called)\n}\n")
holds("what a caller hands another", [], ENDS + CALLED + "fn drawn(room: &Room) -> Words {\n    titled(called(room));\n    ends(&room.id)\n}\n")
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
passes("a test's file", BARE.replace("/*HERE*/", ""), "app/rooms/view/src/tests/list.rs")

code, said = checked({"app/forge/view/src/lib.rs": 'impl View for Forge {}\nconst A: &str = "Open changes";\n'})
assert code == 1, f"a view with no pack: {said}"
code, said = checked({"app/forge/src/lib.rs": 'const A: &str = "Open changes";\n'})
assert code == 0, f"a crate that draws nothing: {said}"
for crate in ("lib/screens/newest-view", "system/identity/warning"):
    code, said = checked({**PACK, f"{crate}/pack/en.json": "{}", "app/rooms/view/src/lib.rs": VIEW})
    assert code == 1 and said[0] == f"crates/{crate}/pack: no ko.json", f"a language one pack leaves out: {said}"
REFUSES = 'fn refused() -> Error {\n    invalid(/*HERE*/"this room is closed")\n}\n'
passes("what a program refuses with", REFUSES, path="app/rooms/src/lib.rs")
is_named("what a founding refuses with", REFUSES, path="founding/procedure/src/lib.rs")
for recased in ("group.label().to_lowercase()", "say!(people).to_uppercase()", "row.words().0.to_lowercase()"):
    source = VIEW + f"fn id(group: Group) -> String {{\n    {recased}\n}}\n"
    code, said = checked({**PACK, "app/rooms/view/src/lib.rs": source})
    assert code == 1 and said[0].startswith("crates/app/rooms/view/src/lib.rs:5: a sentence in other letters"), f"{recased}: {said}"
passes("data in other letters", "fn starts(name: &str) -> String {\n    name.trim().to_lowercase()\n}\n")

SAID = {"no_network_may_word": {"this_language": "English", "model_language": "English"}}
VOICE = {
    "app/speech/view/pack/en.json": json.dumps(SAID),
    "app/speech/view/pack/ko.json": json.dumps({"this_language": ["English", "한국어"], "model_language": ["English", "Korean"]}),
    "app/speech/view/pack/pl.json": json.dumps({"this_language": ["English", "polski"], "model_language": ["English", "Polish"]}),
}
CALLS = "app/call/view/src/helper.rs"
TESTED = "#[cfg(test)]\nmod before {\n    enum Choice { English }\n}\n"
for named in (
    "enum Language { Auto, Korean }",
    "enum Language { Auto, English }",
    "fn speaks() -> KoreanName {}",
    'const NAME: &str = as_is!(r#"한국어"#);',
    'const NAME: &str = as_is!("한국어로");',
    'const TOLD: &str = as_is!("From now on, speak Korean.");',
    'const NAME: Words = Words::as_is("polski");',
    'fn drawn(tag: &str) -> bool { tag == "ko" }',
    'fn drawn(tag: &str) -> bool { matches!(tag, "KO" | "auto") }',
    'fn drawn(tag: &str) { match tag { "en_US" => short(), _ => long() } }',
    'const TAG: &str = "zh-Hant-TW";',
    'const TAG: &str = "id-ID";',
    'const TAG: &str = "id";',
    'const NAME: &str = as_is!("english");',
    'const NAME: &str = as_is!("영어");',
    '#[cfg(any(test, feature = "voice"))] enum Language { Korean }',
    'fn is_after_noon(typed: &str) -> bool { typed.contains(as_is!("午後")) }',
    "fn hour(typed: &str) -> Option<&str> { typed.split('시').next() }",
):
    known = {**VOICE, "lib/text/language/known.tsv": "id\t.\nko\t,\nzh\t,\n", CALLS: TESTED + named + "\n"}
    code, said = checked(known)
    assert code == 1 and len(said) == 2, f"{named}: {said}"
    assert said[0].startswith(f"crates/{CALLS}:5: a language in the code"), f"{named}: {said}"
for left, path in (
    ('/// Korean, or "ko".\nfn drawn() -> String { say!(name).english() }', CALLS),
    ('#[test]\nfn names() { assert_eq!(name("ko"), "한국어"); }', CALLS),
    ('fn drawn() -> Vec<Name> { sentences::this_language.in_each().collect() }', CALLS),
    ('const IDS: [&str; 3] = ["ko-come", "end_ms", "SHA-256"];', CALLS),
    ('const TAG: &str = "ko";', "app/call/view/src/tests/names.rs"),
    ('const ORIGINAL: &str = "en";', "sdk/view/src/sentence.rs"),
    ('const CODES: [&str; 1] = ["認証"];', "app/email/view/src/codes.rs"),
    ('const TAG: &str = "ko";', "app/call/src/tests_words.rs"),
    ('const FIELD: &str = "id";', "app/chat/src/tool_answer.rs"),
    ('const KIND: Owns = CHANNELS.owned(sentence::in_each!(crate::sentences::chat_channels));', "app/chat/src/program.rs"),
):
    code, said = checked({**VOICE, path: left + "\n"})
    assert code == 0, f"{left}: {said}"
PROGRAM_PACK = {key.replace("app/speech/view", "system/identity/warning"): value for key, value in VOICE.items()}
for named, path in (
    ('const TAG: &str = "ko";', "app/call/src/lib.rs"),
    ('const KIND: Owns = CHANNELS.owned(&[("en", "Chat channels")]);', "app/chat/src/program.rs"),
    ('fn is_korean() -> bool { true }', "app/call/src/helper.rs"),
    ('const WORD: &str = "채널";', "system/access/src/helper.rs"),
    ('enum Language { Polish }', "app/speech/src/lib.rs"),
    ('const TAG: &str = "ko";', "app/chat/src/tool_answer.rs"),
    ('const TAG: &str = "pl";', "system/identity/warning/src/lib.rs"),
):
    code, said = checked({**VOICE, **PROGRAM_PACK, path: TESTED + named + "\n"})
    assert code == 1 and said[0].startswith(f"crates/{path}:5: a language in the code"), f"{named}: {said}"
print("a word in a view or a language in a view or program is named by its line, and nothing else is")
