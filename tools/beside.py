#!/usr/bin/env python3
"""Runs each test program of a workspace as soon as it is built, several at once and beside the build. cargo builds them
all first and then runs them one after another, so a red among the first crates built is known only once all are.

beside.py AT_ONCE cargo test OPTIONS [-- ARGS]

cargo is asked for the build and then for the documentation tests. It says each program it built, which runs in its
crate's folder with ARGS, CARGO_MANIFEST_DIR and the toolchain's libraries; what else cargo would set, a test reads with
env!. One this call compiled goes before one that stood built. Once one fails cargo is stopped, and what is built by then
still runs, so the reds that come together are named together. What a program says is printed whole, once cargo is over,
so no two are read as one; what libtest says of a test still running is printed as it comes, so a test that never ends is
named while the others go on. Under target-used cargo's messages go on to it."""
import concurrent.futures
import itertools
import json
import os
import queue
import select
import signal
import subprocess
import sys
import threading

MESSAGES = "--message-format=json-render-diagnostics"
STILL_RUNNING = b"has been running for over"
COMPILED, STOOD_BUILT, OVER = range(3)

printing = threading.Lock()


def say(said):
    with printing:
        sys.stdout.buffer.write(said)
        sys.stdout.flush()


def lines_of(program):
    """Each line the program says until it ends, whoever it started that still holds its output."""
    os.set_blocking(program.stdout.fileno(), False)
    ends = os.pidfd_open(program.pid)
    begun, is_over = b"", False
    while not is_over:
        is_over = ends in select.select([program.stdout, ends], [], [])[0]
        while said := program.stdout.read(1 << 16):
            *whole, begun = (begun + said).split(b"\n")
            yield from (line + b"\n" for line in whole)
        is_over = is_over or said == b""
    os.close(ends)
    yield begun


def run(built, args, libraries):
    program, folder = built["executable"], os.path.dirname(built["manifest_path"])
    env = os.environ | {"CARGO_MANIFEST_DIR": folder, "LD_LIBRARY_PATH": f"{os.path.dirname(program)}:{libraries}"}
    going = subprocess.Popen(
        [program, *args], cwd=folder, env=env, bufsize=0, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
    )
    lines = []
    for line in lines_of(going):
        lines.append(line)
        if STILL_RUNNING in line:
            say(f"{program}: ".encode() + line)
    return program, going.wait(), b"".join(lines)


def is_test_program(message):
    return message.get("reason") == "compiler-artifact" and message["profile"]["test"] and message["executable"]


def message_of(line):
    try:
        message = json.loads(line)
    except ValueError:
        return {}
    return message if isinstance(message, dict) else {}


class Beside:
    def __init__(self, at_once, command):
        end = command.index("--") if "--" in command else len(command)
        self.options, self.args = command[:end], command[end + 1 :]
        self.passes_messages = MESSAGES in self.options
        self.programs, self.count = queue.PriorityQueue(), itertools.count()
        self.ended, self.fell, self.cargo = [], threading.Event(), None
        libraries = [os.environ.get("RUSTC", "rustc"), "--print", "target-libdir"]
        self.libraries = subprocess.run(libraries, check=True, capture_output=True, text=True).stdout.strip()
        self.at_once = at_once

    def put(self, rank, built=None):
        self.programs.put((rank, next(self.count), built))

    def works(self):
        while built := self.programs.get()[2]:
            program, code, said = run(built, self.args, self.libraries)
            self.ended.append((program, code, said))
            if code and not self.fell.is_set():
                say(f"{program} failed: cargo is stopped, and what is built still runs\n".encode())
                self.fell.set()
                self.cargo.terminate()

    def asks(self, *step):
        """What cargo ends with. One that starts as a program falls is stopped here, one that goes on by the program."""
        asked = self.options if self.passes_messages else [*self.options, MESSAGES]
        with subprocess.Popen([*asked, *step], stdout=subprocess.PIPE) as self.cargo:
            if self.fell.is_set():
                self.cargo.terminate()
            for line in self.cargo.stdout:
                message = message_of(line)
                if is_test_program(message):
                    self.put(STOOD_BUILT if message["fresh"] else COMPILED, message)
                if self.passes_messages or not message:
                    say(line)
        return self.cargo.returncode

    def goes(self):
        with concurrent.futures.ThreadPoolExecutor(self.at_once) as places:
            going = [places.submit(self.works) for _ in range(self.at_once)]
            try:
                code = self.asks("--no-run") or self.asks("--doc", "--", *self.args)
            finally:
                for _ in going:
                    self.put(OVER)
            is_stopped = self.fell.is_set() and code == -signal.SIGTERM
            for place in going:
                place.result()
        failed = [f"{program}: exit {code}" for program, code, _ in self.ended if code]
        if code and not is_stopped:
            failed.append(f"{' '.join(self.options)}: exit {code}")
        for program, _, said in self.ended:
            say(f"     Running {program}\n".encode() + said)
        print(f"{len(self.ended)} test programs, {self.at_once} at once")
        if is_stopped:
            print("cargo was stopped as a program failed, so what it had not come to is not among these")
        for line in failed:
            print(f"error: {line}")
        return 1 if failed else 0


sys.exit(Beside(int(sys.argv[1]), sys.argv[2:]).goes())
