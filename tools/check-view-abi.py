#!/usr/bin/env python3
"""Check a built view against `crates/sdk/view-abi`: its import and function
exports, signatures included, the wasm features it uses and the shapes the app
refuses; that it doesn't hold the list of all a view can ask, which a deploy would
take for asking it all; and, for a module carrying the manifest of its notifier or
of the part that answers other programs, that part's two exports
(`crates/sdk/view-wire/src/notifier.rs`).
   check-view-abi.py <artifact>..."""
import pathlib
import re
import subprocess
import sys

# export name -> (params, results), as `wasm-tools print` spells a func type
VIEW_EXPORTS = {
    "alloc": ("i32", "i32"),
    "init": ("", ""),
    "tick": ("i32 i32", "i64"),
    "snapshot": ("", "i64"),
    "restore": ("i32 i32", "i64"),
}
PARTS = {
    "notifier": (b"ducktape.notify.manifest", {
        "notify_init": ("", ""),
        "notify_tick": ("i32 i32", "i64"),
    }),
    "answers": (b"ducktape.answers.manifest", {
        "answers_init": ("", ""),
        "answers_tick": ("i32 i32", "i64"),
    }),
}
SDK = pathlib.Path(__file__).resolve().parent.parent / "crates/sdk"
VIEW_ABI = SDK / "view-abi/src/lib.rs"
WIRE_GOLDEN = SDK / "view-wire/tests/golden/schema.txt"
FORMER_METHODS = SDK / "view-wire/src/methods/former.rs"
REFUSED_SHAPES = {
    "a start function": r"^\s*\(start ",
    "an imported memory or table": r"^\s*\(import .*\((memory|table) ",
    "a table or a global of externref": r"^\s*\((table|global) .*externref",
    "an export named gas_left": r'\(export "gas_left"',
}


def accepted_features():
    """The features `view-abi` names, as `wasm-tools validate` takes them."""
    listed = re.search(r"WASM_FEATURES: \[&str; \d+\] = \[(.*?)\];", VIEW_ABI.read_text(), re.S)
    return ",".join(["wasm1", *re.findall(r'"([^"]+)"', listed.group(1))])


def wire_kinds():
    """What `methods::ALL` lists: the golden's first section without the former names."""
    former = re.findall(r'^\s*\w+, "([^"]+)", \d+,', FORMER_METHODS.read_text(), re.M)
    methods = WIRE_GOLDEN.read_text().split("\n#", 1)[0].splitlines()[1:]
    kinds = [line.split(" ", 1)[0] for line in methods if line]
    return [kind.encode() for kind in kinds if kind not in former]


def leb(data, at):
    value, shift = 0, 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return value, at


def custom_sections(data):
    """The names of a core module's custom sections."""
    names, at = [], 8
    while at < len(data):
        size, body = leb(data, at + 1)
        if data[at] == 0:
            length, name = leb(data, body)
            names.append(data[name:name + length])
        at = body + size
    return names


def signatures(text):
    """Each function export's (params, results), by its type index."""
    types = {}
    for index, body in re.findall(r"^\s*\(type \(;(\d+);\) \(func(.*)\)\)$", text, re.M):
        params = " ".join(re.findall(r"\(param ([^)]*)\)", body))
        results = " ".join(re.findall(r"\(result ([^)]*)\)", body))
        types[index] = (params, results)
    # a function is named in a debug build and only numbered in a stripped one
    by_name, by_index = {}, {}
    for name, index, kind in re.findall(r"^\s*\(func (?:\$(\S+) )?\(;(\d+);\) \(type (\d+)\)", text, re.M):
        by_index[index] = types.get(kind)
        if name:
            by_name[name] = types.get(kind)
    found = {}
    for export, name, index in re.findall(r'\(export "([^"]+)" \(func (?:\$(\S+)|(\d+))\)\)', text):
        found[export] = by_name.get(name) if name else by_index.get(index)
    return found


failed = False
for argument in sys.argv[1:]:
    if argument.startswith("-"):
        sys.exit(f"check-view-abi.py takes artifacts, not {argument}")
    path = pathlib.Path(argument)
    result = subprocess.run(["wasm-tools", "print", "--skeleton", str(path)], capture_output=True, text=True)
    if result.returncode:
        print(f"{path.name}: wasm-tools exit={result.returncode}: {result.stderr[:200]}")
        failed = True
        continue
    expected_exports = dict(VIEW_EXPORTS)
    code = path.read_bytes()
    sections = custom_sections(code)
    parts = [part for part, (section, _) in PARTS.items() if section in sections]
    names_every_kind = all(kind in code for kind in wire_kinds())
    for part in parts:
        expected_exports.update(PARTS[part][1])
    valid = subprocess.run(
        ["wasm-tools", "validate", f"--features={accepted_features()}", str(path)],
        capture_output=True, text=True,
    )
    refused = [shape for shape, found in REFUSED_SHAPES.items() if re.search(found, result.stdout, re.M)]
    if valid.returncode:
        refused.append(valid.stderr.strip()[:300])
    imports = re.findall(r'\(import "([^"]+)" "([^"]+)"', result.stdout)
    exports = signatures(result.stdout)
    keeps_the_abi = imports == [("ducktape_view", "panicked")] and exports == expected_exports and not refused
    good = keeps_the_abi and not names_every_kind
    carried = "".join(f", {part}" for part in parts)
    print(f"{path.name}: {'PASS' if good else 'FAIL'}; imports={len(imports)}, function_exports={len(exports)}{carried}")
    if not good:
        for why in refused:
            print(f"  no app runs it: {why}")
        if names_every_kind:
            print("  it names every kind of the wire, so a deploy takes it to ask them all")
        print(f"  imports: {imports}")
        for name in sorted(set(exports) | set(expected_exports)):
            if exports.get(name) != expected_exports.get(name):
                print(f"  {name}: found {exports.get(name)}, expected {expected_exports.get(name)}")
        failed = True
sys.exit(1 if failed else 0)
