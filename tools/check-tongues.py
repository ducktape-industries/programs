#!/usr/bin/env python3
# Every string of words in a crate that speaks two languages stands in both, `says!(english, korean)` or
# `Words::new(english, korean)`, or in `Words::as_is(..)`; no type can ask it, since what takes words takes a bare
# string too (crates/sdk/view/README.md, "The language a view speaks", says what this reads and passes over).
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
A_VIEW = re.compile(r"^impl\s+(\w+::)*View\s+for\b", re.M)
SPEAKS = re.compile(r"\bSPEAKS\b[^;]*Tongue::Korean")
PAIRS = re.compile(r"\bsays!|\bWords::new\b")
HANGUL = re.compile("[가-힣]")
PAIRED = {"says!", "Words::new"}
UNREAD = {
    "Words::as_is", "expect", "expect_err", "panic!", "unreachable!", "todo!", "assert!", "assert_eq!",
    "assert_ne!", "debug_assert!", "debug_assert_eq!", "include_str!", "include_bytes!", "concat!", "custom", "log",
    "debug_struct", "debug_tuple",
}
COUNTED = "plural"
MANIFEST = {"NAME", "DESCRIPTION", "GROUP", "CREATES", "TAKES", "OPENS", "PLACES", "ICON"}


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


def pair(held, at, ends):
    """The words of the pair whose bracket opens at `at`, those of each language."""
    halves, depth = [[]], 0
    for kind, token, line in held[at + 1 : ends - 1]:
        if kind == "mark":
            depth += (token in "([{") - (token in ")]}")
            if token == "," and depth == 0:
                halves.append([])
        if kind == "string" and is_words(token):
            halves[-1].append((line, text(token)))
    return (halves + [[], []])[:2]


def bare(source):
    """Each string of words that is not in every language, by its line, and why."""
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
        elif token == "const" and after in MANIFEST:
            at = item_ends(held, at)
        elif kind == "mark" and token in "([{" and is_unread(called(held, at)):
            at = closes(held, at)
        elif kind == "mark" and token in "([{" and called(held, at) in PAIRED:
            ends = closes(held, at)
            english, korean = pair(held, at, ends)
            found += [(line, said, "Korean on the English side") for line, said in english if HANGUL.search(said)]
            found += [(line, said, "English on the Korean side") for line, said in korean if not HANGUL.search(said)]
            at = ends
        else:
            if token == "(" and called(held, at).rpartition("::")[2] == COUNTED:
                counted_to = closes(held, at)
            if kind == "string" and (is_words(token) or at < counted_to):
                found.append((line, text(token), "in one language"))
            at += 1
    return found


def is_a_test(within):
    return bool(re.search(r"(^|[/_])(tests?|testing)([/.]|$)", within))


def spoken_in(crate):
    """What `crate` is written in where it speaks both languages, by path: none where it speaks one. A view says so
    in its `SPEAKS`, and may pair a word before it does: the app reads what its shortcuts are called in every language."""
    source = crate / "src"
    written = {path: path.read_text() for path in sorted(source.rglob("*.rs"))}
    written = {path: text for path, text in written.items() if not is_a_test(str(path.relative_to(source)))}
    is_a_view = any(A_VIEW.search(text) for text in written.values())
    how = SPEAKS if is_a_view and crate.name not in ("design", "view") else PAIRS
    speaks = [path for path, text in written.items() if how.search(text)]
    if crate.name in ("design", "view"):
        drawn = [path for path in written if str(path.relative_to(source)).startswith("design")]
        speaks = {*speaks, *drawn} - {source / "tongue.rs"}
        return {path: written[path] for path in sorted(speaks)}
    return written if speaks else {}


def main():
    root = Path(__file__).resolve().parent.parent
    crates = sorted(path.parent for path in root.glob("crates/*/*/Cargo.toml"))
    spoken = [read for read in map(spoken_in, crates) if read]
    found = [
        f"{path.relative_to(root)}:{line}: {why}: {said!r}"
        for read in spoken
        for path, source in read.items()
        for line, said, why in bare(source)
    ]
    print("\n".join(found) or f"{len(spoken)} crates say every word in both languages")
    if found:
        print(f"{len(found)} to put right: says!(english, korean), Words::new(english, korean), or Words::as_is(..) for a name")
    return bool(found)


if __name__ == "__main__":
    sys.exit(main())
