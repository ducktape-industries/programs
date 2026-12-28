#!/usr/bin/env python3
# Every string of words a view draws is a sentence of its crate's `pack/`, which code says by its name, and each pack
# holds every language that any of them does; no type can ask it, since what takes words takes a bare string too
# (crates/sdk/view/README.md, "The language a view speaks", says what this reads and passes over).
import re
import sys
from pathlib import Path

TOKEN = re.compile(
    r"""(?P<skip>\s+|//[^\n]*|/\*.*?\*/)
      |(?P<string>b?c?r(?P<hashes>\#*)".*?"(?P=hashes)|b?c?"(?:\\.|[^"\\])*")
      |(?P<letter>b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[^}]*\}|.)|[^\\'])')
      |(?P<name>'?[A-Za-z_]\w*)
      |(?P<mark>.)""",
    re.S | re.X,
)
SAYS = re.compile(r"^(?!\s*//).*(\bsay!\(|\bsentences::[a-z])", re.M)
HOLDS_MORE = ("design", "view")
ALL_SHOWN = ("design", "view", "founding-procedure")
DRAWS = re.compile(r"^view\s*[=.]", re.M)
A_VIEW = re.compile(r"^impl\s+(\w+::)*View\s+for\b", re.M)
HANGUL = re.compile("[가-힣]")
RECASED = re.compile(
    r"(?:\bsay!\([^()]*\)|\.(?:said|label|words)\(\)(?:\.\d)?)\s*\.to_(?:ascii_)?(?:lower|upper)case\("
)
UNREAD = {
    "Words::as_is", "as_is!", "expect", "expect_err", "panic!", "unreachable!", "todo!", "assert!", "assert_eq!",
    "assert_ne!", "debug_assert!", "debug_assert_eq!", "include_str!", "include_bytes!", "concat!", "custom", "log",
    "debug_struct", "debug_tuple",
}
COUNTED = "plural"


def tokens(source):
    line = 1
    for token in TOKEN.finditer(source):
        if token.lastgroup != "skip" and token["skip"] is None:
            kind = "string" if token["string"] else token.lastgroup
            yield kind, token[0], line
        line += token[0].count("\n")


def text(literal):
    held = literal[literal.index('"') + 1 : literal.rindex('"')]
    return re.sub(r"\\\n\s*", "", held)


def is_words(literal):
    is_a_path_drawn = re.match(r"[Mm]-?\d", text(literal))
    if literal.startswith("b") or is_a_path_drawn:
        return False
    said = re.sub(r"\\u\{[^}]*\}|\\.", " ", re.sub(r"\{\{|\}\}", " ", text(literal)))
    drawn = re.sub(r"\{[^{}]*\}", "0", said)
    if HANGUL.search(drawn):
        return True
    if drawn.lstrip().startswith(("<", "{", "[")):
        return False
    beside_a_space = re.search(r"[A-Za-z][’'\w]*[.,:;!?…”)]*\s+\S|\S\s+[(“]?[A-Za-z]", drawn)
    return bool(beside_a_space or re.fullmatch(r"\s*[A-Z][a-z]+[.!?…:]?\s*", drawn))


def closes(held, at):
    depth = 0
    while True:
        mark = held[at][1] if held[at][0] == "mark" else ""
        depth += (mark in ("(", "[", "{")) - (mark in (")", "]", "}"))
        at += 1
        if depth == 0:
            return at


def item_ends(held, at):
    while True:
        kind, mark, _ = held[at]
        if kind == "mark" and mark in "([{":
            at = closes(held, at)
            if mark == "{":
                return at
        elif kind == "mark" and mark == ";":
            return at + 1
        else:
            at += 1


def called(held, at):
    """What the bracket at `at` belongs to: `says!`, `Words::new`, `expect`."""
    at -= 1
    bang = "!" if at >= 0 and held[at][1] == "!" else ""
    at -= len(bang)
    if at < 0 or held[at][0] != "name":
        return ""
    of_a_type = at >= 3 and held[at - 1][1] == held[at - 2][1] == ":" and held[at - 3][0] == "name"
    return (f"{held[at - 3][1]}::" if of_a_type else "") + held[at][1] + bang


def is_unread(name):
    last = name.rpartition("::")[2]
    return name in UNREAD or last in UNREAD or last.startswith("log_") or last.endswith("_logged")


def is_matched_on(held, at):
    """Whether the string at `at` is what a value is compared with or matched on: an id, which nobody reads."""
    (kind, before, _), (_, mark, _) = held[at - 2 : at] if at > 1 else [("", "", 0)] * 2
    if before + mark in ("==", "!=") or (kind, mark) == ("string", "|"):
        return True
    while held[at + 1][1] == ")":
        at += 1
    after = "".join(token for _, token, _ in held[at + 1 : at + 3])
    return after in ("=>", "==", "!=") or (after[:1] == "|" and after != "||")


def bare(source):
    """Each string of words in `source`, by its line."""
    held = list(tokens(source))
    at, found, counted_to = 0, [], 0
    while at < len(held):
        kind, token, line = held[at]
        after = held[at + 1][1] if at + 1 < len(held) else ""
        if token == "#" and after in ("[", "!"):
            opens = at + 1 + (after == "!")
            ends = closes(held, opens)
            attribute = "".join(mark for _, mark, _ in held[opens:ends])
            is_a_test = re.match(r"\[(cfg\((all|any)?\(?test|test\])", attribute)
            at = ends
            if is_a_test:
                while held[at][1] == "#":
                    at = closes(held, at + 1)
                at = item_ends(held, at)
        elif kind == "mark" and token in "([{" and is_unread(called(held, at)):
            at = closes(held, at)
        else:
            if token == "(" and called(held, at).rpartition("::")[2] == COUNTED:
                counted_to = closes(held, at)
            if kind == "string" and (is_words(token) or at < counted_to) and not is_matched_on(held, at):
                found.append((line, text(token)))
            at += 1
    return found


def is_a_test(within):
    return bool(re.search(r"(^|[/_])(tests?|testing)([/.]|$)", within))


def written_in(crate):
    """What `crate` is written in, by path. Those that views are made of hold themes and what whoever writes a view is
    told beside what a reader is, so of those only the files that say a sentence."""
    source = crate / "src"
    written = {path: path.read_text() for path in sorted(source.rglob("*.rs"))}
    written = {path: text for path, text in written.items() if not is_a_test(str(path.relative_to(source)))}
    if crate.name in HOLDS_MORE:
        return {path: text for path, text in written.items() if SAYS.search(text)}
    return written


def is_shown(crate):
    """Whether whoever reads the screen reads each word the crate says. A program refuses in English, and an agent is
    told in it, so one that draws nothing is held to its pack's languages alone."""
    return crate.name in ALL_SHOWN or bool(DRAWS.search((crate / "Cargo.toml").read_text()))


def languages(crate):
    return {path.stem for path in (crate / "pack").glob("*.json")}


def main():
    root = Path(__file__).resolve().parent.parent
    packs = {path.parent.parent for path in root.glob("crates/**/pack/en.json")}
    crates = sorted(packs.union(path.parent for path in root.glob("crates/*/*/Cargo.toml")))
    every = set().union(*map(languages, crates))
    found, speaking = [], 0
    for crate in crates:
        written, here = written_in(crate), languages(crate)
        if not here and not any(A_VIEW.search(text) for text in written.values()):
            continue
        speaking += 1
        if here:
            found += [f"{crate.relative_to(root)}/pack: no {tag}.json" for tag in sorted(every - here)]
        found += [
            f"{path.relative_to(root)}:{line}: no sentence of the pack: {said!r}"
            for path, source in written.items()
            for line, said in (bare(source) if is_shown(crate) else ())
        ]
        found += [
            f"{path.relative_to(root)}:{source.count(chr(10), 0, recased.start()) + 1}: a sentence in other letters: "
            "an id is a word of its own beside its label, and a sentence in small letters one of the pack's own"
            for path, source in written.items()
            for recased in RECASED.finditer(source)
        ]
    print("\n".join(found) or f"{speaking} crates say every word by its name")
    if found:
        print(f"{len(found)} to put right: a sentence in pack/ said by its name, or as_is!(..) for what is no language's")
    return bool(found)


if __name__ == "__main__":
    sys.exit(main())
