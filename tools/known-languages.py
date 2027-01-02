#!/usr/bin/env python3
"""Writes crates/lib/text/language/known.tsv, what every language does to a number, out of Unicode's CLDR.

    known-languages.py CORE NUMBERS

CORE and NUMBERS are the unpacked npm packages cldr-core and cldr-numbers-full of one version. A line is a language,
the sign between its groups of digits, its zero, the digits in the last group and in each before it, the fewest digits
that stand before the first sign, and its plural forms, each with its condition. A place's own tag is there where its
figures differ from its language's. known-samples.tsv holds the numbers CLDR gives beside each rule, for the crate's test.
"""
import json
import pathlib
import re
import sys

HOME = pathlib.Path(__file__).resolve().parent.parent / "crates/lib/text/language"
FORMS = ["zero", "one", "two", "few", "many"]


def supplemental(core, name):
    return json.loads((core / f"supplemental/{name}.json").read_text())["supplemental"]


def figures(numbers, zeros):
    system = numbers["defaultNumberingSystem"]
    pattern = numbers[f"decimalFormats-numberSystem-{system}"]["standard"].split(";")[0]
    groups = [len(group) for group in pattern.split(".")[0].split(",")]
    last, others = (groups[-1], groups[-2] if len(groups) > 2 else groups[-1]) if len(groups) > 1 else (0, 0)
    between = numbers[f"symbols-numberSystem-{system}"]["group"]
    return between, zeros[system], last, others, int(numbers["minimumGroupingDigits"])


def main(core, numbers):
    zeros = {
        name: system["_digits"][0]
        for name, system in supplemental(core, "numberingSystems")["numberingSystems"].items()
        if system["_type"] == "numeric"
    }
    said = {
        folder.name: json.loads((folder / "numbers.json").read_text())["main"][folder.name]["numbers"]
        for folder in sorted((numbers / "main").iterdir())
    }
    figured = {tag: figures(of, zeros) for tag, of in said.items() if tag != "und"}
    root = figures(said["und"], zeros) if "und" in said else (",", "0", 3, 3, 1)
    plurals, samples = {}, {}
    for tag, rules in supplemental(core, "plurals")["plurals-type-cardinal"].items():
        read = {name.rsplit("-", 1)[1]: rule.split("@integer") for name, rule in rules.items()}
        conditions = [f"{form}: {read[form][0].split('@')[0].strip()}" for form in FORMS if form in read]
        plurals[tag] = "; ".join(conditions)
        numbers_of = {form: rule[1].split("@")[0] for form, rule in read.items() if len(rule) > 1}
        samples.setdefault(plurals[tag], (tag, numbers_of))

    def parent(tag):
        while "-" in tag:
            tag = tag.rsplit("-", 1)[0]
            if tag in table:
                return tag
        return None

    table = {}
    for tag in sorted(set(plurals) | set(figured) - {"und", "root"}, key=lambda tag: (tag.count("-"), tag)):
        near = parent(tag)
        rules = plurals.get(tag, table[near][1] if near else "")
        row = (figured.get(tag, table[near][0] if near else root), rules)
        if near is None or table[near] != row:
            table[tag] = row
    lines = []
    for tag, ((between, zero, last, others, least), rules) in sorted(table.items()):
        lines.append("\t".join([tag, between, zero, str(last), str(others), str(least), rules]))
    (HOME / "known.tsv").write_text("\n".join(lines) + "\n")
    lines = []
    for tag, numbers_of in samples.values():
        for form, numbers in numbers_of.items():
            each = [n for n in re.split(r",\s*", numbers.strip()) if n and "c" not in n and "e" not in n and n != "…"]
            if each:
                lines.append("\t".join([tag, form, " ".join(each)]))
    (HOME / "known-samples.tsv").write_text("\n".join(lines) + "\n")
    (HOME / "UNICODE-LICENSE").write_text((core / "LICENSE").read_text())


main(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]))
