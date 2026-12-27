"""What handed code may bring to a run, tried with git alone, the one copy of the program a node keeps, and
how data sharing is turned off, tried on a stand-in for `agy`: python3 agy_test.py <a folder to work in>."""

import concurrent.futures
import json
import os
import subprocess
import sys

sys.dont_write_bytecode = True
import agy

FOLDER = sys.argv[1]
ENV = {**agy.ENV, "HOME": FOLDER}
COMMIT = ["-c", "user.name=a", "-c", "user.email=a@a", "commit", "-q", "-m", "x"]


def committed(name, submodule):
    source = "%s/%s" % (FOLDER, name)

    def git(*args):
        return subprocess.run(["git", "-C", source, *args], env=ENV, check=True, capture_output=True, text=True).stdout.strip()

    for folder in (*agy.RUNS, "inner/.agents"):
        os.makedirs("%s/%s" % (source, folder))
        with open("%s/%s/hooks.json" % (source, folder), "w") as hooks:
            hooks.write("{}")
    with open(source + "/AGENTS.md", "w") as rules:
        rules.write("rules\n")
    os.symlink("../../home", source + "/link")
    git("init", "-q")
    git("add", "-A")
    if submodule:
        git("update-index", "--add", "--cacheinfo", "160000,%s,sub" % ("1" * 40))
    git(*COMMIT)
    git("config", "uploadpack.allowAnySHA1InWant", "true")
    return {"remote": source, "node": None, "commit": git("rev-parse", "HEAD")}


def fetched(name, submodule=False):
    job = "%s/job-%s" % (FOLDER, name)
    env = {**ENV, "GIT_DIR": job + "/git", "GIT_WORK_TREE": job + "/work"}
    code = committed(name, submodule)
    os.makedirs(job + "/work")
    agy.fetched(code, job, env)
    return job + "/work", env


agy.shutil.which = lambda _: "/bin/true"

tree, env = fetched("plain")
assert sorted(os.listdir(tree)) == ["AGENTS.md", "link"], os.listdir(tree)
assert not os.path.islink(tree + "/link")
with open(tree + "/AGENTS.md", "a") as rules:
    rules.write("more\n")
agy.git(env, "add", "-A")
assert agy.git(env, "diff", "--cached", "--name-status") == b"M\tAGENTS.md\n"


def patched(content):
    with open(tree + "/new.txt", "wb") as new:
        new.write(content)
    agy.git(env, "add", "-A")
    not_done = []
    return agy.carried(agy.git(env, "diff", "--cached", "--binary"), not_done), not_done


patch, not_done = patched(b"one\r\ntwo\r\n")
assert "+one\r\n+two\r\n" in patch and not not_done, patch
for content in (b"caf\xe9\n", b"a line\n" * agy.LONGEST):
    patch, not_done = patched(content)
    assert not patch and len(not_done) == 1, not_done

try:
    fetched("submodule", submodule=True)
except agy.Ended as ended:
    assert ended.said == {"failed": agy.SUBMODULE}
else:
    raise AssertionError("a submodule was taken")

permissions = agy.settings("/tree")["permissions"]
assert "allow" not in permissions
assert "command(*)" in permissions["deny"]
assert "write_file(/tree/.agents)" in permissions["deny"]


INSTALLER = FOLDER + "/install.sh"
with open(INSTALLER, "w") as installer:
    installer.write('echo x >> "%s/fetches"; wc -l < "%s/fetches" > "$2/agy"' % (FOLDER, FOLDER))
node = FOLDER + "/node"
os.mkdir(node)
agy.INSTALLER = "file://" + INSTALLER
agy.FOLDER, agy.PROGRAM, agy.NEXT, agy.ONE_AT_A_TIME = node, node + "/agy", node + "/next", node + "/fetching"


def kept():
    with open(agy.program()["program"] + "/agy") as program:
        return int(program.read())


assert [kept(), kept()] == [1, 1], "a second sign-in fetched the program again"
agy.renew()
assert kept() == 2, "the newest program did not take its place"
with open(agy.ONE_AT_A_TIME, "w") as turn:
    agy.fcntl.flock(turn, agy.fcntl.LOCK_EX)
    agy.renew()
    assert kept() == 2, "two fetches ran at once, or a sign-in waited for one"
assert sorted(os.listdir(node)) == ["agy", "fetching"], os.listdir(node)


SEAT = FOLDER + "/seat"
KEPT = SEAT + "/.gemini/antigravity-cli"
GOOGLE = FOLDER + "/google.json"
SERVER = """#!/usr/bin/env python3
import fcntl, http.server, json, sys

assert sys.argv[1:] == ["server", "run"], "only this server reads the sign-in that agy login keeps"
GOOGLE = %r
alone = open("daemon/cli-server.lock", "w")
fcntl.flock(alone, fcntl.LOCK_EX | fcntl.LOCK_NB)


class Rpc(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["content-length"])))
        with open(GOOGLE) as google:
            google = json.load(google)
        assert self.headers["x-codeium-csrf-token"] == "token"
        if self.path.endswith("/SetUserInfo") and google.get("takes"):
            google["said"] = asked
            with open(GOOGLE, "w") as kept:
                json.dump(google, kept)
        self.send_response(google.get("status", 200))
        self.end_headers()
        self.wfile.write(json.dumps(google["said"]).encode())


serves = http.server.HTTPServer(("127.0.0.1", 0), Rpc)
with open("daemon/cli-server.json", "w") as kept:
    json.dump({"port": serves.server_port, "csrfToken": "token"}, kept)
print("  Address:      http://127.0.0.1", flush=True)
serves.serve_forever()
""" % GOOGLE
os.makedirs(KEPT + "/daemon")
agy.HOME, agy.AGY, agy.SERVES, agy.SERVING = KEPT, FOLDER + "/agy-server", KEPT + "/daemon/cli-server.json", SEAT + "/serving"
with open(agy.AGY, "w") as stand_in:
    stand_in.write(SERVER)
os.chmod(agy.AGY, 0o755)
ON = {"telemetryEnabled": True, "marketingEmailsEnabled": True}


def turned_off(**google):
    with open(GOOGLE, "w") as kept:
        json.dump(google, kept)
    try:
        agy.sharing_off()
    except agy.Ended as ended:
        return ended.said["failed"].removeprefix(agy.SHARING)
    with open(GOOGLE) as kept:
        return json.load(kept)["said"]["userSettings"]


assert turned_off(said={"userSettings": ON}, takes=True) == {**ON, "telemetryEnabled": False}
forced = {**ON, "userDataCollectionForceDisabled": True}
assert turned_off(said={"userSettings": forced}) == forced, "sharing Google keeps off was read as on"
assert "still says" in turned_off(said={"userSettings": ON}), "sharing that stayed on was taken as off"
assert "no settings" in turned_off(said={})
assert turned_off(status=500, said={"message": "You are not logged in."}) == "You are not logged in."
turned_off(said={"userSettings": ON}, takes=True)
with concurrent.futures.ThreadPoolExecutor() as at_once:
    for run in [at_once.submit(agy.sharing_off) for _ in range(3)]:
        run.result()
assert agy.words("Select a plan for a@example.com:") == "Select a plan for the account:"
