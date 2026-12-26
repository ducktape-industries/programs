#!/usr/bin/env python3
# Every binary and example of the workspace has a name of its own. cargo writes each to the one file
# of its name in the target folder, so two of one name overwrite each other, and a build of both
# fails where one removes the file as the other is written.
import json
import subprocess
import sys

listed = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1"], check=True, capture_output=True, text=True)
named = {}
for package in json.loads(listed.stdout)["packages"]:
    for target in package["targets"]:
        for kind in {"bin", "example"}.intersection(target["kind"]):
            named.setdefault((kind, target["name"]), []).append(package["name"])

shared = [f"{kind} {name} is in {', '.join(packages)}: give each a name of its own"
          for (kind, name), packages in sorted(named.items()) if len(packages) > 1]
print("\n".join(shared) or "every binary and example has a name of its own")
sys.exit(bool(shared))
