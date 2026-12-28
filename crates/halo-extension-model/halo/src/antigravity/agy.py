"""What the node that holds a Google Antigravity account runs for it, in that account's folder alone:
python3 -c <this> login <folder> | work | usage | jobs | clear <call> | forget. Antigravity's own program, `agy`, signs in,
keeps the sign-in and does the work; this drives it by its documented commands and says how it went on
the last line of stdout. The sign-in's code and the work itself are asked of model's placed code through
`ducktape`, so neither stands in a command line. Nothing here prints what `agy` keeps of the sign-in.

The node keeps one copy of `agy` in a folder of its own: `program` answers that folder and `renew` puts
Google's newest in it. A sign-in is let read the folder and starts from the copy in it at that moment."""

import contextlib
import fcntl
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import urllib.error
import urllib.request

FOLDER = os.getcwd()
HOME = FOLDER + "/home"
AGY = FOLDER + "/bin/agy"
JOBS = FOLDER + "/jobs/"
PROGRAM = FOLDER + "/agy"
NEXT = FOLDER + "/next"
ONE_AT_A_TIME = FOLDER + "/fetching"
INSTALLER = "https://antigravity.google/cli/install.sh"
ENV = {"HOME": HOME, "TMPDIR": HOME + "/tmp", "PATH": "/usr/local/bin:/usr/bin:/bin", "LANG": "C.UTF-8"}
SERVING = FOLDER + "/serving"
SERVES = HOME + "/.gemini/antigravity-cli/daemon/cli-server.json"
RPC = "/exa.language_server_pb.LanguageServerService/"
LONGEST = 262144
RUNS = (".agents", ".agent", "_agents", "_agent", ".gemini")
RAN_OUT = "The sign-in page ran out. Open it again for a new one."
NOT_SIGNED_IN = "Antigravity did not sign in. Open the sign-in page again for a new code. "
SHARING = "Data sharing with Google could not be turned off, so no work is sent to it. "
SUBMODULE = "The commit holds a submodule, whose files a fetch of it does not bring: hand over work on code without one."
SIGNED_OUT = "Google Antigravity is not signed in on this node any more: sign in again."


class Ended(Exception):
    def __init__(self, how, what):
        super().__init__(what)
        self.said = {how: what}


def words(*texts):
    """The last lines of what a program said, without the address of whoever is signed in: work's go on chain."""
    lines = [line.strip() for text in texts for line in (text or "").splitlines() if line.strip()]
    return re.sub(r"[^\s<(]+@[^\s>):]+", "the account", " ".join(lines[-3:]))[-500:]


def agy(*args, cwd=HOME, env=ENV, **more):
    return subprocess.run([AGY, *args], cwd=cwd, env=env, capture_output=True, text=True, **more)


def ask(what):
    asked = json.dumps(what)
    return subprocess.Popen(["ducktape", "query", "model", asked], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)


def newest():
    shutil.rmtree(NEXT, ignore_errors=True)
    os.makedirs(NEXT)
    with urllib.request.urlopen(INSTALLER) as answered:
        installer = answered.read().decode()
    env = {**ENV, "HOME": NEXT, "TMPDIR": NEXT}
    done = subprocess.run(["bash", "-s", "--", "--dir", NEXT], input=installer, env=env, cwd=NEXT, capture_output=True, text=True)
    if done.returncode or not os.path.exists(NEXT + "/agy"):
        raise Ended("failed", "Antigravity could not be installed on this node: " + words(done.stdout, done.stderr))
    os.replace(NEXT + "/agy", PROGRAM)
    shutil.rmtree(NEXT)


def program():
    with open(ONE_AT_A_TIME, "w") as turn:
        if not os.path.exists(PROGRAM):
            fcntl.flock(turn, fcntl.LOCK_EX)
            if not os.path.exists(PROGRAM):
                newest()
    return {"program": FOLDER}


def renew():
    if not os.path.exists(PROGRAM):
        return {"ready": None}
    with open(ONE_AT_A_TIME, "w") as turn:
        try:
            fcntl.flock(turn, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return {"ready": None}
        newest()
    return {"ready": None}


def emptied():
    for name in os.listdir(FOLDER):
        path = os.path.join(FOLDER, name)
        shutil.rmtree(path) if os.path.isdir(path) and not os.path.islink(path) else os.remove(path)


class Server:
    """agy's own shared server, which reads the sign-in that `agy login` keeps. The server of its web
    page (`agy --hub`) keeps another sign-in on a computer without a keyring, and is signed out there."""

    def __init__(self, port, token):
        self.base = "http://127.0.0.1:%d" % port
        self.headers = {"content-type": "application/json", "origin": self.base, "x-codeium-csrf-token": token}

    def send(self, call, body):
        asked = urllib.request.Request(self.base + RPC + call, json.dumps(body).encode(), self.headers)
        try:
            with urllib.request.urlopen(asked) as answered:
                return json.load(answered)
        except urllib.error.HTTPError as refused:
            raise Ended("failed", SHARING + refusal(refused.read().decode(errors="replace")))

    def settings(self):
        settings = self.send("FetchUserInfo", {}).get("userSettings")
        if settings is None:
            raise Ended("failed", SHARING + "Google named no settings for this account.")
        return settings


@contextlib.contextmanager
def server():
    """agy runs one shared server in a home, so the seat's runs take turns at it."""
    with open(SERVING, "w") as turn:
        fcntl.flock(turn, fcntl.LOCK_EX)
        ran = subprocess.Popen([AGY, "server", "run"], cwd=HOME, env=ENV, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        try:
            said = []
            for line in ran.stdout:
                said.append(line)
                if "Address:" in line:
                    break
            else:
                raise Ended("failed", SHARING + words(*said))
            with open(SERVES) as serves:
                serves = json.load(serves)
            yield Server(serves["port"], serves["csrfToken"])
        finally:
            ran.terminate()
            ran.stdout.close()
            ran.wait()


def refusal(said):
    try:
        return words(json.loads(said)["message"])
    except (KeyError, TypeError, ValueError):
        return words(said)


def shares(settings):
    """Google may keep sharing off for an account whatever its own switch says."""
    return bool(settings.get("telemetryEnabled")) and not settings.get("userDataCollectionForceDisabled")


def sharing_off():
    with server() as asked:
        settings = asked.settings()
        if shares(settings):
            asked.send("SetUserInfo", {"userSettings": {**settings, "telemetryEnabled": False}})
    with server() as asked:
        if shares(asked.settings()):
            raise Ended("failed", SHARING + "Google took the change, and still says that it is on.")


def login():
    for begun in (HOME, os.path.dirname(AGY)):
        shutil.rmtree(begun, ignore_errors=True)
    try:
        os.makedirs(HOME + "/tmp")
        os.makedirs(os.path.dirname(AGY))
        shutil.copy(sys.argv[2] + "/agy", AGY)
        signing = subprocess.Popen([AGY, "login", "--no-browser"], cwd=HOME, env=ENV, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        said, page = [], None
        for line in signing.stdout:
            said.append(line)
            page = re.search(r"https://\S+", line)
            if page:
                break
        if not page:
            raise Ended("failed", "Antigravity opened no sign-in page: " + words(*said))
        asking = ask({"opened": page[0]})
        threading.Thread(target=lambda: (signing.wait(), asking.terminate()), daemon=True).start()
        code = asking.communicate()[0]
        if asking.returncode:
            signing.kill()
            raise Ended("failed", RAN_OUT)
        said = signing.communicate(json.loads(code).strip() + "\n")[0]
        if signing.returncode:
            raise Ended("failed", NOT_SIGNED_IN + words(said))
        status = agy("login", "--status")
        if status.returncode:
            raise Ended("failed", NOT_SIGNED_IN + words(status.stdout, status.stderr))
        sharing_off()
    except BaseException:
        if os.path.exists(AGY):
            agy("logout")
        emptied()
        raise
    return {"ready": None}


def limits():
    read = agy("usage", "--json")
    return read.stdout.strip() if read.returncode == 0 else ""


def signed_in():
    if agy("login", "--status").returncode:
        raise Ended("signed_out", SIGNED_OUT)


def usage():
    signed_in()
    read = limits()
    if not read:
        raise Ended("failed", "Antigravity did not say what is left of its limits.")
    return {"limits": read}


def git(env, *args):
    done = subprocess.run(["git", *args], env=env, capture_output=True)
    if done.returncode:
        raise Ended("failed", "git %s: %s" % (args[0], words(done.stderr.decode(errors="replace"))))
    return done.stdout


def settings(tree):
    """No command runs, and no edit makes one: what agy itself would run of a project's stays unwritten."""
    kept = ["write_file(%s/%s)" % (tree, name) for name in RUNS]
    return {
        "agentMode": "accept-edits",
        "toolPermission": "request-review",
        "allowNonWorkspaceAccess": False,
        "useG1Credits": False,
        "permissions": {"deny": ["command(*)", "read_file(%s)" % HOME, *kept]},
    }


def fetched(code, job, env):
    """The code without what could run or lead out of it: git's own folder stands apart from the work
    tree, links are plain files, and the folders whose hooks and servers agy starts are left out."""
    git(env, "init", "-q")
    git(env, "config", "core.symlinks", "false")
    git(env, "config", "core.sparseCheckout", "true")
    with open(env["GIT_DIR"] + "/info/sparse-checkout", "w") as sparse:
        sparse.write("/*\n" + "".join("!%s\n" % name for name in RUNS))
    if not code:
        return
    lent = job + "/lent"
    os.makedirs(lent)
    os.symlink(shutil.which("ducktape"), lent + "/git-remote-duck")
    fetching = {**env, "PATH": lent + ":" + env["PATH"]}
    if code["node"]:
        fetching["DUCKTAPE_NODE"] = code["node"]
    git(fetching, "fetch", "-q", "--depth", "1", code["remote"], code["commit"])
    git(env, "reset", "-q", "--hard", "FETCH_HEAD")
    if any(line.startswith(b"160000 ") for line in git(env, "ls-files", "--stage").splitlines()):
        raise Ended("failed", SUBMODULE)


def told(ran):
    """The result and the tool steps agy says on stdout, a JSON event a line."""
    events = [json.loads(line) for line in ran.stdout.splitlines() if line.startswith("{")]
    results = [event["result"] for event in events if event.get("event") == "result"]
    steps = [event["step_update"].get("tool_info") for event in events if event.get("event") == "step_update"]
    refused = [step for step in steps if step and step.get("error")]
    not_done = ["%s %s: %s" % (step.get("name"), json.dumps(step.get("parameters"))[:300], str(step["error"])[:300]) for step in refused]
    return results[-1] if results else {}, not_done


def carried(patch, not_done):
    """The patch byte for byte, or none and why: an answer carries text, and only so much of it."""
    if len(patch) > LONGEST:
        not_done.append("The patch is past the %d bytes an answer carries, so it is left out: hand over smaller work." % LONGEST)
        return ""
    try:
        return patch.decode()
    except UnicodeDecodeError:
        not_done.append("The patch touches a file whose text is not UTF-8, which an answer does not carry, so it is left out.")
        return ""


def work():
    asking = ask({"work": None})
    handed, why = asking.communicate()
    if asking.returncode:
        raise Ended("failed", words(why))
    handed = json.loads(handed)
    for old in glob.glob(FOLDER + "/bin/agy.*.old"):
        os.remove(old)
    signed_in()
    sharing_off()
    job = JOBS + str(handed["id"])
    tree = job + "/work"
    os.makedirs(tree)
    env = {**ENV, "GIT_DIR": job + "/git", "GIT_WORK_TREE": tree}
    try:
        fetched(handed["code"], job, env)
        prompt = json.dumps({"event": "user", "message": {"content": handed["prompt"]}}) + "\n"
        args = ["--no-server", "--disable-slash-commands", "--input-format", "stream-json", "--output-format", "stream-json"]
        ran = agy(*args, "--settings", json.dumps(settings(tree)), "--model", handed["model"], cwd=tree, env=env, input=prompt)
        result, not_done = told(ran)
        git(env, "add", "-A")
        patch = carried(git(env, "diff", "--cached", "--binary"), not_done)
    finally:
        shutil.rmtree(job)
    answer = result.get("response") or result.get("result") or ""
    error = result.get("error") or ("" if answer else words(ran.stderr) or "Antigravity ended without an answer.")
    return {"done": {"answer": answer, "error": error, "patch": patch, "not_done": not_done, "limits": limits()}}


def jobs():
    return {"jobs": [int(call) for call in os.listdir(JOBS)] if os.path.isdir(JOBS) else []}


def clear():
    job = JOBS + str(int(sys.argv[2]))
    if os.path.isdir(job):
        shutil.rmtree(job)
    return {"ready": None}


def forget():
    if os.path.exists(AGY):
        agy("logout")
    emptied()
    return {"ready": None}


if __name__ == "__main__":
    try:
        said = {"program": program, "renew": renew, "login": login, "work": work, "usage": usage, "jobs": jobs, "clear": clear, "forget": forget}[sys.argv[1]]()
    except Ended as ended:
        said = ended.said
    except Exception as broke:
        said = {"failed": "%s: %s" % (type(broke).__name__, broke)}
    print(json.dumps(said, ensure_ascii=False))
