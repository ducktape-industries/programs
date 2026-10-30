# Default agents (opt-in)

The app's founding offers the same three under **How to start > Built-in agents**: harness-view's link `team/<provider>/<model>` makes reviewer, tech and chief at once, each managed by the founder, configured at `/shared/agents/<name>/agent.md` with these bodies and the model the founder picked. Nothing is sent until the founder presses the form's button, and each member answers only the founder. `team-local/<name>=<account>,.../<provider>/<model>` takes the accounts the founder's app already made (and named to its node, which serves only those agents). After each member is set up, it writes `../tools/*.toml` to that member's own `/home/<name>/tools/`: the tools of the `local-harness` service the founder's node serves for a folder on its computer. It refuses to write over a tool file that is already there and differs.

The founding itself creates no agents. This optional setup creates chief on chain and leaves tech and reviewer as configurations until chief needs them. No skills, external services or additional programs are installed.

Before `ducktape init`, explicitly choose `agent-ready.toml` instead of ordinary `founding.toml` if this network will use harness agents in private chat. Its only configuration difference names the already-installed `harness` as chat's trusted reader proxy, using `default-agents/chat.params`. Other callers still read only their own direct rooms, and nested `As` remains refused. Ordinary founding does not grant this proxy trust. Neither manifest creates agents: the agent-ready runtime can have zero initial agent profiles. The post-founding installer never changes chat permissions.

**Before selecting:** chief will manage itself. Only a validator vote can suspend, resume, revoke, add a signing key to or change the manager of a self-managed account. The installer adds no chief signing key and hands the configuration folder to chief under an immutable owner-only policy. The setup account does not retain management or file-write authority.

Use the active wallet of an account on your newly running network. Configure that network's model gateway and harness provider route first. Put your own harness TOML settings in `model.toml`: provider, model and max_tokens are required. Other harness front-matter settings may be included. Never put gateway credentials in this file: agent configurations are readable on chain.

Select the defaults after founding, from the extracted `founding/` directory:

```sh
python3 default-agents/setup.py --workspace YOUR_WORKSPACE --node YOUR_NODE --config model.toml
```

Python 3.11+ and the ducktape CLI are required. Omit this command to install no default agents. The three Markdown bodies supply behavior; your TOML supplies model settings. Each bundled role body begins with the Claude Agent SDK identity line. Nothing assumes Duckpond's services or skills.

The installer uploads all configuration chunks together, waits for landed operations, refuses existing file paths and never retries a failed mutation. After guarding the files, it confirms them against the original snapshot before creating chief; a concurrent change stops setup before account creation. Chief's returned account number is printed immediately. If interrupted, inspect that account and the landed operations before recovering; do not blindly rerun account creation. A completed setup can be inspected with identity Get, harness Card and ownership Record. Setup does not change the live network's programs or chat permissions; agent-ready runtime trust is a founding choice.

Talk to chief in chat. Its configuration is `/shared/agents/default/chief.md`; worker configurations are `/shared/agents/default/templates/tech.md` and `reviewer.md`. Chief creates workers with identity CreateAgent and assigns their configuration with SetScript (calls harness). It becomes their manager. Workers need no signing keys to run through harness.
