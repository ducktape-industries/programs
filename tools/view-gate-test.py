#!/usr/bin/env python3
"""The fast view gate removes compiler names and nothing else from an ordinary view."""
import subprocess
import sys
import tempfile
from pathlib import Path

GATE = Path(__file__).resolve().with_name("view-gate.sh")


def view(symbol):
    wat = f"""(module
        (import "ducktape_view" "panicked" (func (param i32 i32)))
        (memory 1)
        (data (i32.const 0) "contents")
        (func (export "alloc") (param i32) (result i32) i32.const 0)
        (func {symbol} (export "init"))
        (func (export "tick") (param i32 i32) (result i64) i64.const 0)
        (func (export "snapshot") (result i64) i64.const 0)
        (func (export "restore") (param i32 i32) (result i64) i64.const 0)
        (@custom "view.names" "kept"))"""
    return subprocess.check_output(["wasm-tools", "parse"], input=wat.encode())


nameless = view("")
first = view("$promoted.llvm.123")
second = view("$promoted.llvm.456")
if first == second or b"view.names" not in nameless:
    sys.exit("view-gate-test: expected different compiler names and a view's own custom section")

with tempfile.TemporaryDirectory() as folder:
    artifact = Path(folder) / "sample.wasm"
    for original in (first, second, nameless):
        artifact.write_bytes(original)
        subprocess.run([GATE, "--fast", "sample", artifact], check=True)
        if artifact.read_bytes() != nameless:
            sys.exit("view-gate-test: the fast gate must drop exactly the name section")
