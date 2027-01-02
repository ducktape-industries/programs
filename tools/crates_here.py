"""The crates of this checkout, each by what its Cargo.toml says of it, for the checks that hold all of them to one rule.
A check that takes a folder's name for what a crate is finds nothing once the folder moves, and passes."""
import tomllib
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATES = ROOT / "crates"
VENDOR = CRATES / "vendor"


@dataclass(frozen=True)
class Crate:
    name: str
    folder: Path
    manifest: dict

    @property
    def ducktape(self):
        return self.manifest["package"].get("metadata", {}).get("ducktape", {})

    @property
    def rides(self):
        """The program in whose code it ships, where it is a screen that does."""
        return self.ducktape.get("rides")

    def links(self):
        """The folder of each crate here that it is built from, but for what only its tests take."""
        for of in (self.manifest, *self.manifest.get("target", {}).values()):
            for kind in ("dependencies", "build-dependencies"):
                for link in of.get(kind, {}).values():
                    if isinstance(link, dict) and "path" in link:
                        yield (self.folder / link["path"]).resolve()


def crates():
    """Every crate below crates/, but for the vendored ones, whose rules are of those who wrote them."""
    manifests = sorted(path for path in CRATES.rglob("Cargo.toml") if VENDOR not in path.parents)
    read = ((path.parent, tomllib.loads(path.read_text())) for path in manifests)
    return [Crate(manifest["package"]["name"], folder, manifest) for folder, manifest in read]


def crate_of(path, folders):
    """The folder among `folders` of the crate that `path` is in."""
    return next((folder for folder in path.parents if folder in folders), None)
