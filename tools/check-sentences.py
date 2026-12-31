#!/usr/bin/env python3
# Every string of words a view draws is a sentence of its crate's `pack/`, which code says by its name, and each pack
# holds every language that any of them does; no type can ask it, since what takes words takes a bare string too. No code
# names a language, by its tag or by what it is called, so that adding one is adding its files. Nor does a sentence no
# network may word hold one a network may, which would put the network's words in it
# (crates/sdk/view/README.md, "The language a view speaks", says what this reads and passes over).
import json
import re
import sys
from collections import namedtuple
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
DRAWS = re.compile(r"^view\s*(=\s*\{|\.)", re.M)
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
IS_TEXT = {"String", "str", "Words", "SharedString", "Sentence", "Cow", "Display", "Shown", "AsRef"}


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


def outside_tests(source):
    """The tokens of `source` that ship: a test can stand anywhere in it."""
    held = list(tokens(source))
    at = 0
    while at < len(held):
        if held[at][1] == "#" and says_at(held, at, "#", "["):
            ends = closes(held, at + 1)
            attribute = "".join(mark for _, mark, _ in held[at + 1:ends])
            if re.match(r"\[(cfg\((all\()?test\b|test\])", attribute):
                at = ends
                while says_at(held, at, "#", "["):
                    at = closes(held, at + 1)
                at = item_ends(held, at)
                continue
        yield held[at]
        at += 1


def bare(held):
    """Each string of words in `held`, by its line."""
    at, found, counted_to = 0, [], 0
    while at < len(held):
        kind, token, line = held[at]
        after = held[at + 1][1] if at + 1 < len(held) else ""
        if token == "#" and after in ("[", "!"):
            at = closes(held, at + 1 + (after == "!"))
        elif kind == "mark" and token in "([{" and is_unread(called(held, at)):
            at = closes(held, at)
        else:
            if token == "(" and called(held, at).rpartition("::")[2] == COUNTED:
                counted_to = closes(held, at)
            if kind == "string" and (is_words(token) or at < counted_to) and not is_matched_on(held, at):
                found.append((line, text(token)))
            at += 1
    return found


def says_at(held, at, *marks):
    return [mark for _, mark, _ in held[max(at, 0) : at + len(marks)]] == list(marks)


def parts(held, is_types=False):
    """What stands between the commas of `held`; one of types may stand between `<` and `>`."""
    at, deep, found = 0, 0, [[]]
    while at < len(held):
        kind, mark, _ = held[at]
        ends = closes(held, at) if kind == "mark" and mark in "([{" else at + 1
        if is_types and kind == "mark":
            deep += (mark == "<") - (mark == ">" and held[at - 1][1] != "-")
        if mark == "," and not deep:
            found.append([])
        else:
            found[-1] += held[at:ends]
        at = ends
    return [part for part in found if part]


def before_its_type(part):
    at = 0
    while at < len(part):
        if part[at][1] == ":" and not says_at(part, at, ":", ":") and not says_at(part, at - 1, ":", ":"):
            return part[:at]
        at = closes(part, at)
    return part


def names(pattern):
    return [mark for kind, mark, _ in pattern if kind == "name" and mark[0].islower() and mark not in ("mut", "ref")]


def is_text(typed):
    return not IS_TEXT.isdisjoint(mark for _, mark, _ in typed)


def bound_in(body):
    """What each name of `body` is bound to, by its `let`s and where it is set after them."""
    bound = {}
    for at, (_, mark, _) in enumerate(body):
        is_let = mark == "let"
        is_set = mark in bound and says_at(body, at + 1, "=") and not says_at(body, at + 1, "=", "=")
        if not is_let and not (is_set and body[at - 1][1] in (";", "{", "}")):
            continue
        is_asked = is_let and body[at - 1][1] in ("if", "while", "&")
        to = at + 1
        while body[to][1] not in ("=", ";"):
            to = closes(body, to)
        ends = to
        while body[ends][1] not in (";", "}") and not (is_asked and body[ends][1] == "{"):
            if body[ends][1] == "else" and body[ends - 1][1] != "}":
                break
            ends = closes(body, ends)
        for name in names(before_its_type(body[at + 1 : to])) if is_let else [mark]:
            bound.setdefault(name, []).extend(body[to:ends])
    return bound


Function = namedtuple("Function", "crate path places of name takes is_method answers_text body bound near")


def implemented_for(held):
    """The type an `impl` is of, from what stands between it and its `{`, where a single letter is any type."""
    named = [mark for _, mark, _ in held if mark in ("for", "where") or mark[0].isupper() and len(mark) > 1]
    named = named[: named.index("where")] if "where" in named else named
    return next(iter(named[named.index("for") + 1 :] if "for" in named else named), "")


def functions(crate, path, source):
    held = list(tokens(source))
    near = {mark.replace("_", "-") for kind, mark, _ in held if kind == "name"} | {crate}
    places = {"", "self", "super", "crate", path.stem, path.parent.name, crate.replace("-", "_")}
    of, of_until = "", 0
    for at, (kind, mark, _) in enumerate(held):
        if mark == "impl" and (at == 0 or held[at - 1][1] in ("}", ";", "]", "{")):
            begins = next(to for to in range(at, len(held)) if held[to][1] == "{")
            of, of_until = implemented_for(held[at:begins]), closes(held, begins)
        if mark != "fn" or held[at + 1][0] != "name":
            continue
        opens = at + 2
        while held[opens][1] != "(" or held[opens - 1][1] in ("Fn", "FnMut", "FnOnce"):
            opens += 1
        begins = closes(held, opens)
        taken = parts(held[opens + 1 : begins - 1], is_types=True)
        while held[begins][1] not in ("{", ";"):
            begins = closes(held, begins)
        takes = ["".join(names(before_its_type(part))[:1]) if is_text(part) else "" for part in taken]
        is_method = bool(taken) and "self" in names(taken[0])[:1]
        answers_text = is_text(held[closes(held, opens) : begins])
        body = held[begins : closes(held, begins)] if held[begins][1] == "{" else []
        of = of if at < of_until else ""
        yield Function(crate, path, places, of, held[at + 1][1], takes, is_method, answers_text, body, bound_in(body), near)


class Texts:
    """What a text may hold: the sentences said where it is written, in what a name it gives is bound to, in the
    functions that answer with it, and where whoever calls a function hands it over."""

    def __init__(self, written):
        self.functions = [each for source in written for each in functions(*source)]
        self.named, self.calls, self.known = {}, {}, {}
        for at, function in enumerate(self.functions):
            self.named.setdefault(function.name, []).append(at)
        for caller in range(len(self.functions)):
            body = self.functions[caller].body
            for at, (kind, mark, _) in enumerate(body):
                if kind == "name" and mark in self.named and says_at(body, at + 1, "("):
                    for called in self.called(body, at, self.functions[caller]):
                        self.calls.setdefault(called, []).append((caller, at))

    def called(self, held, at, caller):
        """The functions the name at `at` may call: by what stands before it and how much it is handed, in the caller's
        own crate, else in one its file names."""
        is_method = says_at(held, at - 1, ".")
        if not is_method and held[at][1] in caller.takes:
            return []
        before = held[at - 3][1] if at > 2 and says_at(held, at - 2, ":", ":") else ""
        handed = len(parts(held[at + 2 : closes(held, at + 1) - 1])) + is_method

        def fits(function):
            if len(function.takes) != handed or is_method and not function.is_method:
                return False
            by_its_type = function.of == before or before == "Self" and function.path == caller.path
            return by_its_type if before[:1].isupper() else before in function.places

        like = [each for each in self.named.get(held[at][1], []) if fits(self.functions[each])]
        in_its_file = [each for each in like if self.functions[each].path == caller.path and not before and not is_method]
        in_its_crate = [each for each in like if self.functions[each].crate == caller.crate]
        in_one_it_names = [each for each in like if self.functions[each].crate in caller.near and not is_method]
        return in_its_file or in_its_crate or in_one_it_names

    def read(self, held, within):
        """The sentences said in `held`, which stands in the function `within`, and the texts it is made of."""
        function = self.functions[within]
        said, made_of = set(), set()
        for at, (kind, mark, _) in enumerate(held):
            is_a_field = says_at(held, at - 1, ".")
            is_named = says_at(held, at + 1, ":") or says_at(held, at + 1, "=") and not says_at(held, at + 1, "=", "=")
            if says_at(held, at, "say", "!", "(") or says_at(held, at, "sentences", ":", ":"):
                said.add((function.crate, held[at + 3][1]))
            elif kind != "name" or is_named:
                continue
            if not is_a_field and mark in function.bound:
                made_of.add((within, mark))
            elif not is_a_field and mark in function.takes:
                made_of.add((within, function.takes.index(mark)))
            if says_at(held, at + 1, "("):
                called = self.called(held, at, function)
                made_of.update((each, "answers") for each in called if self.functions[each].answers_text)
        return said, made_of

    def of(self, text):
        within, what = text
        function = self.functions[within]
        if text not in self.known and what == "answers":
            self.known[text] = self.read(function.body, within)
        elif text not in self.known and isinstance(what, str):
            self.known[text] = self.read(function.bound[what], within)
        elif text not in self.known:
            said, made_of = set(), set()
            for caller, at in self.calls.get(within, ()):
                body = self.functions[caller].body
                handed = parts(body[at + 2 : closes(body, at + 1) - 1])
                at_all = what - says_at(body, at - 1, ".")
                also_said, also_made_of = self.read(handed[at_all], caller)
                said, made_of = said | also_said, made_of | also_made_of
            self.known[text] = said, made_of
        return self.known[text]

    def held(self, values, within):
        """Every sentence `values` may hold. What a function that answers is handed stands where it is called, which is
        read already, so only the function `values` stands in is followed to whoever calls it, and they to their own."""
        said, made_of = self.read(values, within)
        waiting = {(text, True) for text in made_of}
        read = set()
        while waiting:
            text, is_handed_on = waiting.pop()
            read.add((text, is_handed_on))
            also_said, made_of = self.of(text)
            said |= also_said
            is_handed_on = is_handed_on and text[1] != "answers"
            also = {(more, is_handed_on) for more in made_of if is_handed_on or not isinstance(more[1], int)}
            waiting |= also - read
        return said


def held_open(written, packs):
    """Each sentence a network may word that one it may not may hold: `written` is each file, by its crate and path."""
    texts, found = Texts(written), set()
    for within, function in enumerate(texts.functions):
        for at in range(len(function.body)):
            closed = says_at(function.body, at, "say", "!", "(") and function.body[at + 3][1]
            if closed in packs[function.crate].get("no_network_may_word", {}):
                values = function.body[at + 4 : closes(function.body, at + 2) - 1]
                held = texts.held(values, within)
                opened = [(crate, name) for crate, name in held if name in packs[crate].get("a_network_may_word", {})]
                found.update((function.path, function.body[at][2], closed, crate, name) for crate, name in opened)
    return sorted(found)


def before_its_tests(source):
    return source.partition("#[cfg(test)]\nmod tests {")[0]


def is_a_test(within):
    return bool(re.search(r"(^|[/_])(tests?|testing)([/._]|$)", within))


def written_in(crate):
    """What `crate` is written in, by path, without its tests."""
    source = crate / "src"
    return {
        path: path.read_text() for path in sorted(source.rglob("*.rs"))
        if not is_a_test(str(path.relative_to(source)))
    }


def is_shown(crate):
    """Whether whoever reads the screen reads each word the crate says. A program refuses in English, and an agent is
    told in it, so a bare string in one that draws nothing need not be a sentence."""
    return crate.name in ALL_SHOWN or bool(DRAWS.search((crate / "Cargo.toml").read_text()))


def is_program(crate):
    group = crate.parent.name
    return group in ("app", "system") or (group.startswith("halo-extension-") and crate.name == "chain")


def languages(crate):
    return {path.stem for path in (crate / "pack").glob("*.json")}


OTHER_MEANINGS = {
    "app/acp-adapter-aside/src/command.rs": {"id": "a JSON-RPC field"},
    "app/acp-adapter-cursor/src/adapter.rs": {"id": "a sign-in method"},
    "app/approvals/src/lib.rs": {"to": "who is asked"},
    "app/calendar-view/src/words.rs": dict.fromkeys(("MO", "TH", "FR", "SA", "SU"), "a weekday in iCalendar"),
    "app/calendar/src/queries.rs": {"No": "an answer to an invitation"},
    "app/calendar/src/telling.rs": {"No": "an answer to an invitation"},
    "app/canvas-view/src/document.rs": {"id": "a field of the document"},
    "app/canvas-view/src/drawing/write.rs": {"id": "a field of the document", "ta": "a segment's first tangent"},
    "app/canvas-view/src/editor/changes.rs": {"id": "a field of the document"},
    "app/chat/src/tool_answer.rs": {"id": "a room's id"},
    "app/conversations/src/description.rs": {"id": "a field"},
    "app/email-view/src/codes.rs": dict.fromkeys(
        ("인증", "코드", "コード", "認証", "验证码", "驗證碼"), "what a mail from outside calls the code in it, whoever reads it"
    ),
    "app/email/src/description.rs": {"to": "the recipient"},
    "app/feeds/src/reading.rs": {"id": "a field of an entry"},
    "app/feeds/src/reading/list.rs": {"id": "a field of an entry"},
    "app/feeds/src/text.rs": dict.fromkeys(("br", "hr", "kbd", "th", "tr", "tt"), "an HTML tag"),
    "app/files-view/src/lists.rs": {"lt": "an HTML entity"},
    "app/files/src/commit.rs": {"it": "a pronoun in a refusal"},
    "app/files/src/title.rs": {"lt": "an HTML entity"},
    "app/files/src/tool_answer/diff.rs": {"to": "the later file"},
    "app/forge-ci/src/jobs.rs": {"sh": "the shell"},
    "app/forge-view/src/resolve.rs": {"as": "a word of Rust"},
    "app/forge/src/tool/mod.rs": {"id": "an object's id"},
    "app/harness/src/conversations.rs": {"to": "the receiving conversation", "id": "a place's id"},
    "app/harness/src/gists.rs": {"id": "a field on the wire"},
    "app/harness/src/lib.rs": {"to": "a field"},
    "app/harness/src/private_work.rs": {"is": "a word in a wake-up"},
    "app/harness/src/stream_ends.rs": {"id": "a field on the wire"},
    "app/harness/src/tools/blob.rs": {"id": "a blob's id"},
    "app/harness/src/tools/file.rs": {"as": "a tool field", "to": "a tool field"},
    "app/harness/src/tools/file/flow.rs": {"as": "a tool field"},
    "app/harness/src/tools/post.rs": {"id": "a place's id"},
    "app/harness/src/tools/search.rs": {
        r"""Give several short texts, one or two words each, since a text is found only where all its words stand: what the thing would be called, in the person's language and in English, and another word for the same thing, such as [\"사물함\", \"locker\", \"storage box\"]. """: "what to search for in the network's own words",
    },
    "app/harness/src/tools/thread.rs": {"id": "a place's id"},
    "app/model-adapter-hosted/src/services.rs": {"id": "a field on the wire"},
    "app/model-adapter-vllm/src/server.rs": {"id": "a field on the wire"},
    "app/profile/src/lib.rs": {
        "{english} → {line}": "the original field beside the new line",
        "{english}, as the screen itself says it": "the original field",
    },
    "app/profile/src/words.rs": {
        "a line names its crate, its sentence and the English it is put for": "a required field of a wording",
    },
    "app/promises/src/telling.rs": dict.fromkeys(("nd", "st", "th"), "an ordinal suffix"),
    "app/tables-view/src/at.rs": {"no": "not yes"},
    "app/tables-view/src/file.rs": {"no": "not yes"},
    "app/tables-view/src/form.rs": {"no": "not yes"},
    "app/triggers/src/saying.rs": {"ms": "milliseconds"},
    "halo-extension-connect/halo/src/mcp.rs": {"id": "a JSON-RPC field"},
    "halo-extension-speech/chain/src/lib.rs": {"id": "a session id", "to": "a field"},
    "sdk/founding-procedure/src/procedure/first_day/pages.rs": {"id": "a field"},
    "sdk/founding-procedure/src/procedure/first_day/screen.rs": {"lg": "large"},
    "sdk/founding-procedure/src/procedure/first_day/tutorials.rs": {"id": "a field"},
    "sdk/hurdle-view/src/shapes.rs": {"cy": "the centre of an SVG circle"},
    "sdk/json-render/src/draw.rs": {"lg": "large"},
    "sdk/json-render/src/expr.rs": {"lt": "less than"},
    "sdk/json-render/src/url.rs": {"lt": "an HTML entity"},
    "sdk/view-wire/src/manifest.rs": {"en": "the original by which a name is found"},
    "sdk/view/src/picture.rs": {"pt": "a point, the unit"},
    "sdk/view/src/primitives/img.rs": {"ff": "a farbfeld picture"},
    "sdk/view/src/sentence.rs": {"en": "what a name of no pack is written in"},
    "sdk/view/src/shortcuts.rs": {"id": "a field"},
    "sdk/view/src/speech.rs": {"en": "what every pack is written in first", "ENGLISH": "the same, by its name"},
    "system/access/src/lib.rs": {"to": "a field"},
    "system/blobs/src/lib.rs": {"to": "a field"},
    "system/halo/src/lib.rs": {"no": "not yes", "to": "a field"},
    "system/halo/src/older.rs": {"mo": "a table key"},
    "system/identity/src/described.rs": {"as": "who acts"},
    "system/identity/src/lib.rs": {"as": "who acts", "id": "a field"},
    "system/ownership/src/lib.rs": {"to": "a field"},
    "system/valset/src/notices.rs": {"is": "a verb"},
    "traits/confirming/src/lib.rs": {"en": "the original where no translation was sent"},
}
TAG = re.compile(r"([A-Za-z]{2,3})([-_][A-Z][a-z]{3})?([-_]([A-Za-z]{2}|\d{3}))?")
PACK_API = {
    "english": "the original of a sentence or a manifest name",
    "in_english": "say a sentence as written for everyone",
    "name_in_english": "the manifest name as written",
}
LATIN_ENDS = "\u036f"


def language_words(crates, every):
    """The tags we know, and what the languages we bring are called by themselves and in English."""
    known = crates / "lib/language/known.tsv"
    rows = known.read_text().splitlines() if known.exists() else []
    tags = {tag.split("-")[0] for tag in every.union(row.split("\t")[0] for row in rows)}
    called = set()
    for path in (crates / "app/speech-view/pack").glob("*.json"):
        said = json.loads(path.read_text())
        for name in ("this_language", "model_language"):
            called.add(said["no_network_may_word"][name] if path.stem == "en" else said[name][1])
    if not called:
        return tags, None
    ends = {name: "(?-i:(?![a-z]))" if name.isascii() else "" for name in called}
    return tags, re.compile("|".join(f"{re.escape(name)}{end}" for name, end in sorted(ends.items())), re.I)


def languages_named(held, others, tags, called):
    """Each language that code names, by its line: by its tag alone in a string, by what it is called in a string or a
    name, or by a word in letters of its own. Whatever the string is for, since a prompt and a pattern close a screen to
    the next language as a label does."""
    for kind, token, line in held:
        if kind not in ("string", "name", "letter") or (kind == "name" and token in PACK_API):
            continue
        said = text(token) if kind == "string" else token
        if said in others:
            continue
        tag = TAG.fullmatch(said) if kind == "string" else None
        is_called = called and called.search(said.replace(".english()", ""))
        other_letters = not said.isascii() and any(letter.isalpha() and letter > LATIN_ENDS for letter in said)
        if is_called or other_letters or (tag and tag[1].lower() in tags):
            yield line, said


def main():
    root = Path(__file__).resolve().parent.parent
    with_a_pack = {path.parent.parent for path in root.glob("crates/**/pack/en.json")}
    crates = sorted(with_a_pack.union(path.parent for path in root.glob("crates/*/*/Cargo.toml")))
    every = set().union(*map(languages, crates))
    tags, called = language_words(root / "crates", every)
    found, speaking, packs, every_source = [], 0, {}, []
    for crate in crates:
        sources, here = written_in(crate), languages(crate)
        written = sources
        if crate.name in HOLDS_MORE:
            written = {path: source for path, source in sources.items() if SAYS.search(source)}
        speaks = here or any(A_VIEW.search(source) for source in written.values())
        shown = is_shown(crate)
        if shown or here or is_program(crate):
            for path, source in sources.items():
                held = list(outside_tests(source))
                words = bare(held) if shown and speaks and path in written else []
                others = OTHER_MEANINGS.get(str(path.relative_to(root / "crates")), {})
                found += [f"{path.relative_to(root)}:{line}: no sentence of the pack: {said!r}" for line, said in words]
                found += [
                    f"{path.relative_to(root)}:{line}: a language in the code, where packs alone name one (in_each), or a "
                    f"word that OTHER_MEANINGS has to explain: {said!r}"
                    for line, said in languages_named(held, others, tags, called)
                    if (line, said) not in words
                ]
        if not speaks:
            continue
        speaking += 1
        if here:
            found += [f"{crate.relative_to(root)}/pack: no {tag}.json" for tag in sorted(every - here)]
        packs[crate.name] = json.loads((crate / "pack/en.json").read_text()) if "en" in here else {}
        every_source += [(crate.name, path, before_its_tests(source)) for path, source in written.items()]
        found += [
            f"{path.relative_to(root)}:{source.count(chr(10), 0, recased.start()) + 1}: a sentence in other letters: "
            "an id is a word of its own beside its label, and a sentence in small letters one of the pack's own"
            for path, source in written.items()
            for recased in RECASED.finditer(source)
        ]
    found += [
        f"{path.relative_to(root)}:{line}: no network may word {closed}, and may word {name} of {crate}, which it holds"
        for path, line, closed, crate, name in held_open(every_source, packs)
    ]
    print("\n".join(found) or f"{speaking} crates say every word by its name")
    if found:
        print(f"{len(found)} to put right: a sentence in pack/ said by its name, or as_is!(..) for what is no language's")
    return bool(found)


if __name__ == "__main__":
    sys.exit(main())
