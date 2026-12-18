# compute

compute runs confined builds and tests on the computers their owners offer. A run is a command
with its inputs. compute hands it at once to the node whose compute slot's terms take its want,
whose offer holds the toolchain it names and which holds fewer runs than its slot runs at once (8
unless the node's owner says otherwise with `at_once`), the one holding fewest; a run handed so
books no `unclaimed` expiry, which only a run left waiting needs. With no such node
the run waits in one queue, indexed by its kind (account, labels, toolchain), until a place frees:
when a node's run ends, its node gives it back or the node's offer, limit or terms move (`fill`),
compute hands that node the oldest queued runs it takes. The node starts every run it is handed at
once, the machine's OS shares its cores among them, and the run's log and out are kept in files
under the folder it names. A stopped node holds at most its slot's runs and is handed nothing
more; `lost` hands its runs again once it holds compute's placement no more. A network starts with no node running compute: a computer is
attached when someone asks for it, as below.

## Attach a computer

Attaching takes a computer that confines runs, a halo on it, an account for the halo's key,
compute placed on it and its owner's offer, in that order, then one run to try it. An agent does them with
the node's owner. What only the owner or the validators' vote may send, the agent asks as an
approvals request (`ducktape-industries/approvals` `ask`, a role's op as `target: {vote: {role,
op}}`), one at a time, and goes on once its frame applied. Below, `<compute>` is this program's
id as the programs roster names it, the one this guide was read under.

1. **A computer that confines runs.** Linux, where the halo runs as a systemd service (its cgroup
   v2 delegated to it) with `bwrap` (bubblewrap) and `git` on its `PATH`; or macOS with `git`,
   where Seatbelt confines each run. Use a halo that runs all admitted jobs under the operating
   system account the operator chose for it. Do not give it administrative privileges or install
   a helper to switch accounts. If a build requires either, do not offer it for compute. On macOS
   tools must use the run's writable folders, not the host account's shared temporary files or
   caches. Other systems run no compute. `git-remote-duck` needs no install: the halo puts its
   own on each run's `PATH`.
2. **A halo on it.** A founded node runs a halo of its own already, keyed by
   `halo/identity.key` in the node's workspace. On another computer, install the release's
   `halo` and run `halo --workspace <folder> --join <a member node's http address> --owner
   <the owner's account> service install`, which writes the service (on Linux with the
   delegation step 1 names). The halo lists itself and asks the owner to claim it; the owner
   sends halo `claim {node}`. halo `nodes_of {owner}` lists the owner's nodes with their keys.
3. **Check that it confines runs.** The halo reads this once as it starts. halo `hosting {key}`
   answers what the node takes: `process` among `takes` means it runs confined work. Without
   it, the halo's log names each thing missing (the table below); fix it, start the halo again
   and read `hosting` again. `chain_places` false means the owner has not let the chain place
   there yet: the owner sends halo `attach {node, attached: true}`.
4. **An account for the halo's key.** A run's log and out reach files as blobs the halo signs
   with its own key, and files takes them only from a key that acts as an account. identity
   `of_key {key}` answering a number means it is done. Otherwise the owner sends identity
   `create_agent {name: "machine-<the node's name>"}`, which answers the account's number N and
   makes the owner its manager; on the halo's computer the owner runs `ducktape --node-keys
   <the folder holding the halo's identity.key> --node <a member node's http address> wallet
   consent --node-key --account <N>` (that folder is `<workspace>/halo` for a founded node's
   halo, the `--workspace` folder for one step 2 installed), which prints the consent; then
   the owner sends identity `add_key {scheme: "ed25519", label: "node", consent: <that
   consent>}`. `of_key` answers N from then on.
5. **Place compute.** The validators' vote places it, so that the slot takes every account's
   runs: `{vote: {role: "halo", op: place_on {node, program: <compute>, folder: null, listen:
   []}}}`. A slot the owner places takes only the owner's runs.
6. **Offer it.** The owner sends `<compute>` `offer {node, offer: {read, toolchains, connect}}`:
   `read` the host folders a run may read beyond its own folders (on Linux the system's
   `/usr`, `/bin`, `/sbin`, `/lib` and `/etc`, where a run's commands and libraries are), `toolchains` each a name and a folder the host holds, `connect` the TCP ports
   a run may reach (`null` any, `[]` none). `offer {node, offer: null}` withdraws it.
7. **Try it.** Send `<compute>` `run` with a body of `{"command": ["uname", "-a"]}` and `keep`
   a folder of files the sender may write. The call answers when the run ends; it passed when
   its end says so and files holds `<keep>/log`.

| The halo's log or a run's end says | Fix |
|---|---|
| `bwrap is not on this computer's PATH` | install bubblewrap |
| `bwrap gives a run no /proc of its own: …` | let the sandbox mount `/proc`: in a container, unmask `/proc` |
| `git is not on this computer's PATH` | install git |
| `its service needs Delegate=yes and DelegateSubgroup=halo` | run the halo as the service step 2 installs |
| `confined runs need Linux or macOS, …` | use a Linux computer or a Mac |
| `the chunks were refused: … this frame holds none` | step 4 |

## Who may call each op

- `run`: any account, as itself; a program that has an account of its own, as that account.
- `offer`: the node's owner.
- `cancel`: the account the run is for, or the program it was asked through.
- `events`, `end`, `kept_files`, `requeue`: the node the run is handed to, by its own
  key.
- `at_once`: the node's owner.
- `fill`: anyone; compute's placed code sends it whenever it reads its slot's terms.
- `expire`: compute's own scheduled run for that run.
- `lost`, `migrate`: anyone. `lost` acts only on a node that holds compute's
  placement no more.
- `kept`: retired, refused for everyone.
