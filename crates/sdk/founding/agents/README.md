# Default agents

The pack's founding procedure creates chief, tech and reviewer when harness runs on a new network. Its build reads `../onboarding.toml` and embeds the prompts and workspace tool templates in the procedure. The procedure writes each prompt with the selected model to `/shared/agents/<name>/agent.md`.

Chief keeps one conversation. tech listens in #founders and #qa from its first turn on, since harness seeds an agent's `listen` rooms when it plans a turn, so a person's top-level message there reaches tech, who answers it and builds what is asked; chief listens nowhere and hears only what tags it or answers in a thread of its own (`crates/app/harness/src/turn.rs`). A notice passes the turn only to the agent its text tags; its concerns only say whom it concerns (`crates/app/harness/README.md`). So the founded notice tags chief, and that tag gives its conversation the first turn. Chief's first message introduces the team and tells the founder when to ask each member for help. Founding watches harness writes, asks harness what can wake the conversation again, reads its turn and errors, and checks that chief posted at the top level of #founders before reporting success. Neither sending the notice nor starting a tool is a greeting.

A person hears about their request where they asked it. tech opens each task itself with a link to that message, and task covers every place an open task links (`crates/app/task/README.md`), so tech's conversation bound to the task hears that thread and posts there (`crates/app/harness/README.md`, `Covers`). task tells a person of no post in a task's conversation. Where that place takes no post from tech (a direct room is members-only, and only its owner or a seated member posts, `crates/app/chat`), chief posts tech's line there. So both prompts put answers, blockers with the gap's kind (a program, a permission or a machine) and the person's next step, and results in that thread, and keep only what agents say to each other in the task's conversation.

The procedure also writes `../tools/*.toml` to `/shared/agents/workspace-tools/` and the founder's node to `/shared/network/where.md`. Nothing runs the agents' workspace yet: chief asks the founder in #founders, asks the founder to run the placement and the allow as approvals requests, and then writes each member's `/home/<name>/tools/` from those templates, each step naming that node (`workspace`). On resume a file that already holds the desired bytes is left as it is.

`setup.py` is the installer for a network founded without the app: it creates chief on chain and leaves tech and reviewer as configurations until chief needs them. No skills, external services or additional programs are installed.

Before `ducktape init`, explicitly choose `agent-ready.toml` instead of ordinary `founding.toml` if this network will use harness agents in private chat. Its only configuration difference names the already-installed `harness` as chat's trusted reader proxy, using `default-agents/chat.params`. Other callers still read only their own direct rooms, and nested `As` remains refused. Ordinary founding does not grant this proxy trust. Neither manifest creates agents: the agent-ready runtime can have zero initial agent profiles. The post-founding installer never changes chat permissions.

**Before selecting:** chief will manage itself. Only a validator vote can suspend, resume, revoke, add a signing key to or change the manager of a self-managed account. The installer adds no chief signing key and hands the configuration folder to chief under an immutable owner-only policy. The setup account does not retain management or file-write authority.

Use the active wallet of an account on your newly running network. Add a ready account of your provider to that network's model pool first. Put your own harness TOML settings in `model.toml`: provider, model and max_tokens are required. Other harness front-matter settings may be included, except `single_conversation`, which setup writes per agent and refuses in this file. Never put gateway credentials in this file: agent configurations are readable on chain.

Select the defaults after founding, from the extracted `founding/` directory:

```sh
python3 default-agents/setup.py --workspace YOUR_WORKSPACE --node YOUR_NODE --config model.toml
```

Python 3.11+ and the ducktape CLI are required. Omit this command to install no default agents. The three Markdown bodies supply behavior; your TOML supplies model settings. Each bundled role body begins with the Claude Agent SDK identity line. Nothing assumes Duckpond's services or skills.

The installer uploads all configuration chunks together, waits for landed operations, refuses existing file paths and never retries a failed mutation. After guarding the files, it confirms them against the original snapshot before creating chief; a concurrent change stops setup before account creation. Chief's returned account number is printed immediately. If interrupted, inspect that account and the landed operations before recovering; do not blindly rerun account creation. A completed setup can be inspected with identity Get, harness Card and ownership Record. Setup does not change the live network's programs or chat permissions; agent-ready runtime trust is a founding choice.

Talk to chief in chat. Its configuration is `/shared/agents/default/chief.md`, your settings plus `single_conversation = true`, so chief keeps one conversation; worker configurations, which keep one conversation per task, are `/shared/agents/default/templates/tech.md` and `reviewer.md`. Chief creates workers with identity CreateAgent and assigns their configuration with SetScript (calls harness). It becomes their manager. Workers need no signing keys to run through harness.
