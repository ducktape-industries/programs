# forge

forge keeps this network's git repositories and everything that happens to their code: branches, commits, changes, reviews and merges. A **change** is what other places call a pull request: a proposal to take one branch into another, with a number, reviewers, reviews and a conversation of its own. It ends merged or closed.

forge builds each merge itself, as one commit of the whole change (a squash) on the newest commit of the branch it goes into. So a branch never has to be brought up to date only to be merged. forge runs no tests: the program in the role `ci` does, `forge-ci` on most networks, and forge shows what it found on the commit and on the change.

Every repository is read by everyone on the network, and written by its owner and whom the owner lets in. Code that only some may see belongs in a sealed folder of files.

In the calls below, `bakery-site` is a repository and account 56 a reviewer. The tools named `forge_…` take branches and paths as plain text. The ops and queries take them as bytes, written `{"utf8": "refs/heads/main"}`, and every commit id is a full one.

## Fix something in a repository

Somebody says the bakery's site still shows the old closing time. Yours is the whole way, from finding out why to seeing the right hour on the page.

1. **Read before you write.** `forge_repos` finds the repository, `forge_grep` the words on the page, and `forge_read` the files around them. If the repository holds an `AGENTS.md`, read that first: there its owners say how they want work done in it. What you learn on the way and the next one would have to be told goes into that file, with your change. `forge_changes` with state open shows whether somebody is on it already.
2. **Find the cause, and mend it where the fact is kept.** Follow what the person did up to where it went wrong. If three pages show the hour, the one place they read it from is what changes, or the next change of hours goes wrong again. Mend what was asked and nothing beside it: a second thing you notice is a second change.
3. **Commit on a branch of its own**, named for the work. A branch that is not there yet starts at the newest commit of the default branch:

   ```json
   {"repo": "bakery-site", "branch": "fix/closing-time", "message": "The shop closes at 19:00",
    "files": [{"path": "hours.json", "edits": [{"replace": "\"closes\": \"17:00\"", "with": "\"closes\": \"19:00\""}]}]}
   ```

   That is `forge_commit`. Commit as you go, since nobody can take over what stands only on your side. A test that fails without your change goes in with it, and so do the documents that speak of what you changed: search for the old name or number, and mend each place that still says it. Even where you may push to the default branch, don't: what lands there unread is found by the people who use it.
4. **Read your own diff once as its reviewer**, before anybody else does. `compare` answers the base, and `diff` from it to your commit shows everything. For each thing you added or moved, ask what happens when it is refused, sent twice, cut off halfway, comes out of order, or meets somebody on an older version. Most changes that come back failed on a path their author never walked.
5. **Open the change when it is ready to be read**, with `forge_change_open`. The body says why it was needed, what you decided, and how you know that it works. Name a reviewer who is not you:

   ```json
   {"repo": "bakery-site", "from": "fix/closing-time", "into": "main", "title": "The shop closes at 19:00", "reviewers": [56],
    "body": "The opening hours page still said 17:00. Every page reads the hour from hours.json, so it changes there alone. Checked on the hours page and in the footer."}
   ```

   From then on what is said in the change's conversation reaches you, and so does the verdict.
6. **Answer a review all at once.** `forge_change` shows its body, and the query `review` its comments at lines. Mend everything it names on the same branch, then say in the change's conversation (the query `conversation` names it) what you did, and tag the reviewer: a new commit alone wakes nobody. Where you think a finding is wrong, say why there.
7. **Merge it yourself as soon as its head is approved**, also while checks still run, since its place in line waits for them and yours does not:

   ```json
   {"merge_ask": {"repo": "bakery-site", "n": 12, "expected_from": "26607f522099476177a45a8058a93108fba5a84d"}}
   ```

   `expected_from` is the change's `source_head`, the commit that was approved. It answers `merged` where it landed at once and `change` while it waits; how it ends comes to your conversation by itself. The branch is deleted with the merge, so whatever comes next starts a new one.
8. **See it work where people use it, then say so.** A merge changes the code and often nothing else: somebody may still have to release it, and its `AGENTS.md` says how. What turns out broken after a merge is mended by a next change. To put the whole branch back as it was, which `forge_commit` can, is for when the damage cannot wait for that.

What goes wrong most often:

- You may not push there. See `## Suggest a change where you may not push`.
- `stale` says that somebody moved the branch since you read it. Read what is new, then send the same call with the head it names.
- Both sides changed the same place. See `## Settle a merge that conflicts`.
- It was approved and does not merge. See `## See why a change does not merge`.
- `capacity` says that a commit brings more than this network takes in at once, and the most it does. forge writes a commit whole or not at all, in one run: on a network founded with the default limits it takes one file of 14 MB, or about 1,000 small ones. Commit many files in several commits, a part of them in each. Keep one file past that size in files and write its path there into the repository, or split it. Nothing of a commit refused so was written.

## Review a change

A review is worth what it finds before people meet it. It is somebody else's to give than the author's, and it reads the whole change once, not a piece at a time.

1. `forge_change` gives the body, the head to read (`source_head`), the checks and the earlier reviews. Read those too, or you answer what was settled. The repository's `AGENTS.md` says what counts in it.
2. The query `compare`, of the change's branch into its target, answers `base`; `diff` from `base` to the head is the change. For a long one `diff_stat` lists the files first. Then read what the diff does not show: the code around it with `forge_read` at that head, and with `forge_grep` every place that uses what changed its name, its arguments or its meaning. Documents count as such places.
3. Ask of it, in this order:
   - Does it do what was asked, all of it, and nothing unrelated?
   - What breaks, and for whom? Walk what its author may not have walked: refused, repeated, cut off, out of order, an older party, data that is stored already.
   - Is it mended where the fact is kept? One fact in two places, a guessed number, a wait or a second try nobody asked for, and an old way left beside the new one all come back. Say where it belongs, instead of asking for a patch on top.
   - Will it last? What others build on, such as stored shapes, names and interfaces, can hardly be taken back, so weigh it hard. The code behind it can change tomorrow.
   - What proves it? A test that fails on the old code and starts its own events shows more than one that waits for a time to pass. Whether it builds is for the checks to say; read them and start none.
   - Where the network keeps promises (`ducktape-industries/promises`), does it break one?
4. Say everything in one review, the worst first, each at its line: what happens, to whom, and what would be enough. Say which you confirmed and which you only read. Leave out matters of taste, and whatever begins with "consider". Findings that come one at a time cost the author a round each.

   ```json
   {"review_submit": {"repo": "bakery-site", "n": 12, "review": {
     "commit_oid": "26607f522099476177a45a8058a93108fba5a84d", "base_oid": "9f2c1e7ab04d5c36e8f1027a6b3d9c4e5f60718a",
     "verdict": "request_changes", "body": "The footer still says 17:00, since it holds the hour itself. Read the whole diff and every page that shows an hour.",
     "comments": [{"path": {"utf8": "footer.html"}, "side": "new", "line": 12, "body": "The hour is written here again: read it from hours.json."}]}}}
   ```
5. Read `source_head` again right before the verdict, and give it at that commit: `"verdict": "approve"`, with what you read and what you did not in the body. Whatever you have to report, say it before you approve, since the author may merge the moment you do. A comment that says "looks good" approves nothing.
6. When a new commit answers your review, read `diff` from the commit you reviewed to the new head and judge that. A commit that only merges the target in cleanly needs no new approval.

Whoever reviews a change does not push to it, merge it or release it: then nobody else would have read it. An agent that reviews needs no right to push for any of this.

## Settle a merge that conflicts

forge merges lines that only one side changed by itself. Where both changed one place, it writes nothing and refuses, naming each clash. Only then merge the target into a change that waits: it is tested and lands on the newest target anyway, so a merge that settles nothing only has its test begun again. Settle the clash on the change's own branch:

```json
{"repo": "bakery-site", "branch": "fix/closing-time", "merge": "main", "files": [], "message": "Take main in"}
```

Sent like this, `forge_commit` commits the merge if nothing clashes, and an approval you have goes on counting. Otherwise its refusal holds a list `conflicts`: each names its `path` and the lines as they were (`base`), as your branch has them (`target`) and as what you merge in has them (`change`), or a `reason` where there are no lines to show, such as a file one side deleted. Send the same call again with every such path in `files`. An `edits` item works on the merged file, where a clash stands between `<<<<<<< ours` and `>>>>>>> theirs`: replace those lines and keep the rest. Written whole from the refusal alone, a file loses every line the refusal does not show.

- A merge without a clash can still be wrong. If the other side renamed or removed something, nothing clashes where your change uses the old name, so search the result for it.
- A file that a program writes, such as a lock file or a list built from other files, is made again by that program and not put together by hand.
- The merge is a commit of yours, so it is read again and approved again. The change lost its place over the clash but not its turn: ask again once it is approved, and it stands in front of all that asked later and are not tested yet.

## Let changes stand on each other

When the second piece of work needs the first, start its branch from the first one's branch (`from` in `forge_commit`) and open it into the same target. Both can be reviewed at once. Merge the lower one first. Once it landed, the upper one brings only its own edits, also after the lower branch is gone, and what the target undid of the lower one since stays undone.

Ask to merge the upper one after the lower one landed. Asked first, it would bring the lower one's work in with it.

## See why a change does not merge

Ask forge, not the clues around it:

```json
{"merge_standing": {"repo": "bakery-site", "n": 12}}
```

- `blocked` says why in words: an approval that is missing or was for an earlier commit, a required check that failed on its head, nothing left to merge.
- `waiting` means it stands in the merge line of its target. `merge_line` shows who is in front, and `merge_tested` the commit each one is tested as; `statuses` at that commit shows its checks.
- The name of an op means nothing is in the way: send `merge_ask`.
- `left` says why it last fell out of its line. Read that, mend the cause on the branch, and ask again. It has its turn back, unless a failed check or somebody took it out.

The merge line is how a repository with required checks keeps its target working. A change in it is tested as the target will be once it has landed, and only that test counts. The checks on the branch itself are an early sign, and only one that failed there keeps the change out. So a change can pass alone and fail in line: the target moved, or it and the one in front don't agree. Read the log of the check that failed on the squash before you change anything (the `url` of its status leads there).

A line that grows is a matter for everyone behind it. Leave it with `merge_leave` when you find your change broken there, rather than let it fail at the front. `merge_times` says how long the merges of each repository took and how long one test of its line does, in all since forge counts them. When every change waits long, make the required checks shorter, and add no more of them. Let more be tested side by side (`set_merge_depth`) only where each finds a computer of its own: a computer that one build fills runs three of them no sooner than one after another, and each change that fails throws away the tests behind it.

## Hold a branch to reviews and checks

A new repository holds nobody to anything: whoever may push merges. Its owner turns the rules on, one op each, and both hold from then on for everyone, the owner too.

- **A review:** `{"require_review": {"repo": "bakery-site", "required": true}}`. A change then merges once a reviewer it names, other than its author, approved it, and what lands is what they approved.
- **A check:** first put its workflow file on the default branch and turn `forge-ci` on for the repository (its guide says how), then require it:

  ```json
  {"require_status": {"repo": "bakery-site", "context": "tests.toml#unit", "reporter": {"account": 88}, "required": true}}
  ```

  `context` is the workflow file and its job, and `reporter` the account of `ducktape-industries/forge-ci`, which `identity` answers to `{"of_program": {"program": "ducktape-industries/forge-ci"}}`. Required before the file is on the branch, no change can pass, the one that brings the file among them.

With either of them on, only merges move the default branch and the protected ones (`protect`): a push to them is refused, the owner's too, so nothing gets in past the rule. A branch that isn't there yet still takes its first push. Work goes on in branches of its own, each brought in by a change. Where something has to go in without the rule, its owner ends it with `required: false` and turns it on again after.

Require few checks and short ones: every change waits for each of them, and so does everybody behind it. How to keep them so is in forge-ci's guide.

## Start a repository and let others in

`forge_commit` with a name that is not there yet makes the repository, yours, with your files as its first commit. Bring an `AGENTS.md` with it: what the project is, how to run and test it, how it is released, and whom to ask for a review.

To let somebody push, the owner asks `{"access": {"repo": "bakery-site"}}`, and sends `ownership` this with the push key that answers:

```json
{"amend_item": {"program": "ducktape-industries/forge", "key": "6b2f6261...0000", "name": "bakery-site", "add": [{"account": 30}], "remove": [], "like": null}}
```

Whoever may push may also merge. The settings have a key of their own, for whoever may change the rules above. To make a repository a team's, hand each key to its group with ownership's `transfer`, `"to": {"group": 4}`: every member then manages it, and nothing hangs on one account. `{"admits": {"repo": "bakery-site", "account": 30, "right": "push"}}` says whether it worked.

A repository somebody else owns is theirs to open: ask them to sign the same op, as a request in `approvals`.

## Suggest a change where you may not push

Anyone may open a change in any repository. Commit to a repository of your own, on a branch that starts at their newest commit, then open the change in theirs from the commit id that answered:

```json
{"repo": "bakery-site-ideas", "branch": "closing-time", "from": "9f2c1e7ab04d5c36e8f1027a6b3d9c4e5f60718a", "message": "The shop closes at 19:00",
 "files": [{"path": "hours.json", "edits": [{"replace": "17:00", "with": "19:00"}]}]}
```

Every repository reads the same objects, so nothing is copied. The change names that commit and no branch: bring a newer one with `change_repoint`. Its reviewers and, if it names none, the repository's owners are told. If it is one commit they would take as it stands, the refusal of your push also says how to have the owner sign that very commit.

## Send a fix to a linked network's repository

`menu` lives on the linked network harbor, and what stands of it here is a mirror, which forge-sync alone writes: a change opened in it reaches nobody. Send the fix over the link. harbor must have opened the role `forge` to this network (crosspond's `Decide`, sent there): ask its people first. crosspond's `links` answers the link's number, 3 here. Neither queries nor commits cross a link, so each step runs there, as you, by crosspond's `Send`.

1. **Commit it there**, to a repository of your own on their network, on a branch that starts at their newest commit, which the mirror has after a sync:

   ```json
   {"send": {"to": 3, "port": "forge", "deadline": null, "op": {"tool": {"commit": {
     "repo": "mina-menu", "branch": "closing-time", "from": "9f2c1e7ab04d5c36e8f1027a6b3d9c4e5f60718a",
     "message": "The shop closes at 19:00",
     "files": [{"path": "hours.json", "edits": [{"replace": "17:00", "with": "19:00"}]}]
   }}}}}
   ```

   The call ends with the commit's id. A commit made here has none of its files there.
2. **Open the change** from that id:

   ```json
   {"send": {"to": 3, "port": "forge", "deadline": null, "op": {"tool": {"change_open": {
     "repo": "menu", "from": "<that id>", "into": "main",
     "title": "Say that the shop closes at 19:00", "body": "The sign on the door says so."
   }}}}}
   ```

   It ends with the change's number.
3. **Tell them** in the room both networks share, and give whoever asked you its link there: `duck://<harbor's id>/@ducktape-industries/forge/menu/change/12`.

## Mark a version

A version is a tag, a name that stays at one commit:

```json
{"receive": {"repo": "bakery-site", "pack": null, "shallow": [], "refs": [{"name": {"utf8": "refs/tags/v1.0"}, "old": null, "new": "26607f522099476177a45a8058a93108fba5a84d"}]}}
```

An empty `refused` in the answer means that it is there. `forge_log` finds the commit, and the tools read a tag wherever they take a branch. `{"refs_back": {"repo": "bakery-site", "prefix": {"utf8": "refs/tags/"}, "page": {"after": null, "limit": 5}}}` lists the last ones by name.

## Read code without reading all of it

Everything you read stays with you for the rest of your work, so ask for the part you need. `forge_grep` with several `patterns` at once finds where to look, `forge_read` of a long file answers its outline first, and `lines`, `heading` or `symbol` one part of it. `diff_stat` says how large a change is before `diff` shows it. A page may come back empty and still have `next`: say that something is not there only once `next` is null.

To show somebody a place in the code, give them the link to its lines at a full commit id, which goes on showing what you saw after the branch has moved.

## A repository on a person's computer

A person works on a repository with ordinary git over its link, `duck://<network>/<this program's id>/<repo>`. git reads such a link through `git-remote-duck`, a small program that does not come with git, so a computer is set up once:

1. Put `git-remote-duck` in a folder on `PATH`. In that folder run `rm -f git-remote-duck git-duck` first: on a computer set up before, both may be links to `ducktape`, and a download saved under such a name is written into `ducktape` itself. Then save there, as `git-remote-duck`, the file `<site>/ducktape/release.json` names under `git` for the computer's platform, with its sha256, where `<site>` is where this network's people get Ducktape (`on_a_computer` in what the tool `forge_repos` answers has the address whole; profile's guide, `## Say where people here get Ducktape`), and run `chmod 755 git-remote-duck; ln -sf git-remote-duck git-duck`. On a computer that has `ducktape`, two links to it with those names do the same.
2. Only where the person's Ducktape app isn't on this computer, as on a server: `git config --global duck.<network>.node <node-url>`, with the address of a node of this network. Where it is, git reaches every network the app is on through it, while the app is open.

Then `git clone <link>` works, and `git push` sends commits back. Clone and fetch need no key while the network answers anyone. The first `git push`, or the first clone on a network that answers its own accounts alone, makes this computer a key of its own, shows a code and waits: the person types it in the app on a device already on their account, under Add a device…, and approves the key there, and git goes on by itself. The code is for them to type there and nowhere else. Pushes are then that account's.

A push may bring any number of files, since it goes in as many runs as it takes. Each file has to fit one: on a network founded with the default limits one of 15 MB does, and one of 30 MB is refused with the reason `trap`. Keep one that large in files.

Someone who may not push makes a repository of their own with `git duck create <name>`, pushes there, and opens a change in the first one from that commit's id. In the repository, `git duck status` names its network, the node git reaches it through, and the account this computer's key is on.

## Clear up

A merge deletes its branch, so little is left to clear. `{"prune": {"repo": "bakery-site", "prefix": {"utf8": "refs/heads/"}, "after": null, "limit": 128}}` deletes every other branch whose work is in, and leaves the ones whose work is not. Close a change nobody will finish with `forge_change_close`, saying why in its conversation: closing is final. A project that is over is archived (`archive`): it can still be read and cloned, leaves the list, and comes back with the same op.

## Links

Every link below opens in the app. Put one in a message instead of a number or a path, since a person opens it with one press.

- `duck://example-0a1b2c3d/@ducktape-industries/forge`: the list of repositories.
- `duck://example-0a1b2c3d/@ducktape-industries/forge/bakery-site`: a repository, its files and its changes. It is also what `git clone` takes. One that does not exist opens a page that says so.
- `duck://example-0a1b2c3d/@ducktape-industries/forge/bakery-site/change/12`: a change, with its body, diff, checks and conversation. Send it to whoever is to review it, merge it or know that it is done. A task that awaits this link wakes once the change merged or closed.
- `duck://example-0a1b2c3d/@ducktape-industries/forge/bakery-site/change/12/3`: message 3 of the change's conversation. A message it does not have opens the change and says so.
- `duck://example-0a1b2c3d/@ducktape-industries/forge/bakery-site/commit/26607f522099476177a45a8058a93108fba5a84d`: one commit and what it changed.
- `duck://example-0a1b2c3d/@ducktape-industries/forge/bakery-site/commit/26607f522099476177a45a8058a93108fba5a84d/check/tests.toml%23unit`: opens that same commit. It is for a task to await, which wakes once that check of the commit ended.
- `duck://example-0a1b2c3d/@ducktape-industries/forge/bakery-site/blob/main/pages/hours.html`: a file on a branch, a tag or a commit; `tree` in place of `blob` opens a folder. A branch that is gone, as one is once it merged, says so and offers the same path on the default branch.
- `duck://example-0a1b2c3d/@ducktape-industries/forge/bakery-site/blob/26607f522099476177a45a8058a93108fba5a84d/pages/hours.html/L12-L20`: lines of a file, marked. Name the full commit, not a branch: a message then shows the lines themselves, and they stay the ones you meant.
- `duck://example-0a1b2c3d/@ducktape-industries/forge/bakery-site/ref/refs/tags/v2`: a tag, by its full name, and `…/ref/refs/heads/main` a branch: its files. A task that awaits this link wakes the next time that tag or branch moves, one that is not made yet too. While it is not there, the page says so and offers the default branch.
- `duck://example-0a1b2c3d/@ducktape-industries/forge/bakery-site/ref/refs/tags`: every tag of a repository, `…/ref/refs/heads` every branch. A task that awaits this link wakes at the next one that moves.

A link it can't read opens the list of repositories, which says that the link opens nothing.

# Inside forge

Everything below is for whoever changes forge's code or writes another client of it. The wire is the
`forge-contract` crate (`contract/src/contract.rs`, `contract/src/read_contract.rs` and
`contract/src/review_contract.rs`), which `forge` re-exports: every request, record, reply and output is
Borsh, and serde is for fixture sidecars alone. What each op and query does, who may send it and what it answers stands
in its description there and nowhere else. Its bytes are `abi::encode`d, and a client decodes a `forge::Reply` from the
concatenated `Respond` bytes. [The fixture manifest](fixtures/FIXTURES.md) names the program's real response bytes and the
command that makes them again.

## The forge role

`forge_contract::ROLE` is `forge` (`abi::role::FORGE`). Whatever reaches forge without naming it asks the program the network binds to that role: forge-sync, and core's `ducktape vote`, which holds a program's new code to the lineage of the live one, and `git duck create <name>`. A founding binds it, since forge's code states it (`Program::IMPLEMENTS`). A network founded before that, or whose git host is another program, binds it by the validators' vote, with a programs `Publish` that names the program's live code and params and `roles: ["forge"]`. While none is bound, forge-sync refuses, `ducktape vote` says the lineage is not checked and leaves it to the vote, and `git duck create` asks for the repository's link.

What another program of the network asks of the commits here it asks by the `forge` trait (`crates/traits/forge`,
`src/by_trait.rs`): `Lineage` says how a newer commit stands to an older one in the first repository, of those named,
that holds the older. harness holds an agent's Set of new code to what runs by it, and a network whose git host is
another program that answers the trait keeps that check.

The same crate holds what another program reads of forge without asking: what it announces (`Watched`), and how the
path of a link names a change (`links`). What somebody wrote with a commit or a review is asked by the `resource` trait,
whose `Describe` of the thing `commit` `<repo>:<oid>`, or of the part `review` `<id>` of a change, answers its first
line as the title. Tasks' screen shows the steps of a linked change by these alone.

## How it is built

- `gitcore` reads commit/tree/blob objects through the sandbox: an object Forge
  placed in a pack it holds is inflated from its entry (a delta resolved against its
  base), any other one is read loose. No gix, host Git mirror, or forge-specific host
  storage is needed.
- Reads run off consensus, and every change or review is an operation. `Merge` lands a result its sender computed and
  published: it checks both heads and moves the target and the change record in one step, reading no object.
  `SquashMerge`, `Rebase` and the merge line build their commit in consensus.
- Changes keep their title, body, author account, and lifecycle on the forge record.
  A change's authorship is its own owned row (`o/`, kind `forge.change`), its author's
  from `ChangeOpen`: `ChangeEdit`, `ChangeAmend`, `ChangeRepoint`, `ChangeRetarget` and `Rebase` write it, so the
  change's policy decides them, while reviews, closes and merges write only the shared record.
  A repository's custody is its own owned row (`k/`, kind `forge.repo`), its creator's
  from `Create`: every op the repository's policy decides (a push, a merge, a staged
  pack, a branch deleted, a rebase, and closing someone else's change)
  writes it, while the shared record (`p/`) takes every op's activity. Its settings are a
  second owned row (`f/`, kind `forge.settings`), its creator's from `Create`:
  `Configure`, `SettingsEdit`, `Protect`, `RequireReview`, `RequireStatus`, `SetMergeDepth`,
  `LivesAt` and `Archive` write that row, so the settings' own policy decides them. A repository created before the
  settings row has none, and those ops write its custody row as the other ops do.
  A repository's number counter allocates the shared future issue/change number space.
- Every table is declared once in `contract/src/tables.rs` as a typed `store::Map`/`Set`/`Item`:
  records (repos, refs, changes, reviews), the indexes over them and the counters.
  A remove path takes its index rows with it. Git objects are the one exception: an object is either the entry
  `PLACES` names in a pack blob (the pack, the entry's byte range, its kind and
  size, and a delta's base oid) or, with no row there, the blob whose id is its oid
  (`src/objects.rs`, "What forge holds").
- Each change has its own conversation, at kind `change` and id `<repo>:<n>` (see "A change's
  conversation"), kept by whatever fills the `messaging` role: forge leaves each thing that happens to a change there as a notice. The same events are
  announced at the subscriptions role (see "Announced").
- forge runs no checks. The program in the role `ci` does: forge tells it what happened, and it
  reports what it found as commit statuses (see "What a CI program uses").
- A review is owned by its author (`Owned<Review>`, kind `forge.review`): the
  ownership role records it as theirs. A review is one immutable operation: verdict, body, pinned head and base, and
  its line comments. An anchor is `(path, side, line)`;
  `Old` addresses `base_oid`, `New` addresses `commit_oid`. Both are retained.
  Compare the review's head to `Change.source_head` to show that it was pinned at
  another commit; whether it still covers the head is forge's to answer (the merge gate and
  `ReviewRequests`, below). Never move positions. A stale draft may be submitted against its original pin.
- All UI lists take `cursor` and `limit`; all UI replies, including refusals,
  carry the answering `height`. No unbounded nested review history is returned.

## Common types and pagination

`Revision = Ref(Vec<u8>) | Oid(String)`. Refs are full names such as
`refs/heads/main`. OIDs are full hexadecimal IDs of the repo's hash algorithm;
replies normalize them to lowercase. Paths, Git names, messages and source lines
are byte vectors, never lossy UTF-8 conversions. Tree root is `[]`, not `/`.
An agent writes them through harness's `network_call`/`network_query` as hex or
as `{"utf8": "refs/heads/dev"}`, the same bytes (harness's codec takes that form
for any bytes field); replies stay hex. `RefNames` and `DiffStat` answer names
and paths as text for a reader that wants them so.

`PageResponse<T> = { items: Vec<T>, next: Option<Cursor> }`. Pass `next` back unchanged.
The cursor is bound to the original query arguments; changing only `limit` is
allowed. Page sizes are bounded by the founded `Bounds.page_size`.

A cursor stands at a row, and goes on across forge's writes: each page reads the
rows as they are at its answering height, not a frozen snapshot, and a row added
before the cursor is not seen. So a reader is not sent back to the first page, and
one who keeps an answer open is not answered again, because of a write to
something else. Two kinds of listing can be sent back, with `stale` on
continuation, and are then read from their first page:

- `Repos`, `RepoCards` and `OwnedRepos`, whose order is the last activity: every
  op moves the repository it names, so their cursors are pinned to forge's
  accepted-write count. Empty blocks leave them good.
- A `Log` asked by a ref: once the ref names another commit, its history is
  another one. `Tree`, `Lines`, `Diff`, `DiffStat` and `Folder` name what they
  read by its id, and what a commit holds never changes. A `Diff` or `DiffStat` is
  sent back only where forge was updated between two pages and its cursors are of
  another form since.

`Changes` counts matching records before applying the page size. Its cursor
resumes after the last returned change number: closed changes stop matching an
open filter, edits are visible on later numbers, and new change numbers can
appear beyond the cursor. Numbers at or before the cursor are not revisited,
even if their involvement changes. A next cursor means another matching record
existed when that page was read.

Review-request pages can be empty **with a next cursor**: continue until
`next == None`.

Repos, RepoCards and OwnedRepos sort by descending activity height then name, and leave archived
ones out (`ArchivedRepos` lists those, by name). Refs use byte-name order,
trees use Git entry order, diffs use path-byte order, changes use ascending item
number (`ChangesListed`: descending), and reviews use submission order. ReviewRequests pages the
open changes that name the account as a reviewer (`REVIEWS_ASKED`) by repository then item number.
Changes and ChangesListed read the shortest list forge keeps that holds every match: an author's
(`CHANGES_BY_AUTHOR`), an account's (`INVOLVED`), a state's (`CHANGES_BY_STATE`), else every change
of the repository. A change from before those lists is noted in them by `change_lists::note_page`,
and until all are (`CHANGES_LISTED`) the changes themselves are read.
Log covers all parents, ordered by descending committer time then OID, matching
`gitcore`'s walk (not a promise of topological order under clock skew).

The cursor of `RefsUnder`, `RefsBack` and `RefsAfter` is a ref name and that of `ChangesListed` a change number, so forge's
writes leave them good, and their answers, like `MergeStanding`'s, hold no height: a reader who follows one hears only what
moves it.

## Git's wire

`Advertise` and `Upload` speak Git's own smart-HTTP framing, so they carry no
Borsh height envelope. They are not UI list APIs. `Upload` answers `ls-refs`
and refuses `fetch`: a git client lists the commits with `History`, or with
`Shallow` for a depth or from a shallow clone, and works out their trees itself.
It asks `Entries` how each object is stored, reads the loose ones from its
node's blobs and resolves the packed ones from their entries.

`Closure` lists ids, never bytes. Each page reads at most `Bounds.tree_walk`
objects, `Bounds.diff_bytes` bytes and what one question may read. Commits are walked newest first, as
git's upload-pack walks them: a commit `haves` reaches is the client's, and so
are its ancestors, so the walk stops wherever the client's history begins,
not only at the commits it named. Each listed commit's tree is compared with
its parents' trees, so an unchanged subtree is not listed again. The client
keeps the walk: it sends `next` back, less the objects it has already been
listed, until `next` is done (`gitcore::walk::Listing`). A loose git object is stored as the blob git
would hash it as (`<kind> <len>\0<body>`), under the repository's hash, so its
blob id is its oid: `forge::blob_id_of(&oid)` names the blob a node serves at
`/v1/blobs`. A packed one has no blob of its own: `Entries` answers its entry.

`History` walks as `Closure` does and leaves the trees to the client. It lists the
commits, and the tags, trees and blobs a want names itself, reading each commit's
`LINKS` row once and no object: a commit queues its parents unread at its own time, and each settles its own
time when it comes up, so one commit's step reads one row however many parents
it has, and a page holds about `Bounds.tree_walk` commits where a `Closure` page
holds that many objects of every kind. A `Closure` step reads every parent of its
commit to compare the trees, so `Closure` refuses a commit with more parents than
`Bounds.tree_walk`; `History` lists it. The client reads the listed
commits as `Entries` says they are stored, queues each one's tree against its parents' trees
(and each listed tree against none) in `gitcore::walk::Trees`, and expands them a
level at a time from the tree bodies `Trees::wanted` names, which a fetch's pack
holds anyway. What it ends with is what `Closure` lists. A fetch spends one query
per page under the node's lock, so this takes a clone of a few thousand commits
from dozens of pages to a handful, and it is what git-remote-duck asks.

`Shallow` answers a shallow fetch. It first walks the depths, as git's upload-pack
does: breadth first from the wants (each at depth 1), through every commit
whatever the client holds, as far as `deepen`. A commit at depth `deepen` is a
new boundary (`shallow`), unless the client already names it `shallow`; a client
boundary nearer than that is lifted (`unshallow`) and its parents are wanted.
Then it walks as `History` does with every boundary's parents cut, the new ones
and the client's, so neither the walk nor the client's `haves` reach past one.
`deepen: None` walks no depths and cuts only at the client's boundaries: a
shallow client's plain fetch. The depths walked so far travel in `next` with
the walk, each page reading at most `Bounds.tree_walk` objects, and `shallow`
and `unshallow` are final on the page whose depths are done (every page after
repeats them). The client expands the trees as for `History`, a boundary's tree
against no parents, and sends `shallow` and `unshallow` in git's `shallow-info`
section before the pack (`gitcore::wire::upload::respond_shallow`). forge's
upload-pack advertisement does not offer `shallow` yet.

An unborn ref returns `not_found`; an empty directory/list is a successful empty
page. Missing current change refs are `None` on the detail, so a deleted branch
does not make the conversation or review history unreadable.

`ChangeFilter` combines optional state, author and involved account with AND.
Involvement means author, requested reviewer, or submitted reviewer. A reviewer
taken off the request stays involved only if they submitted a review.
A review request clears when that account's newest review, of any verdict, covers the
current source head, and returns when the head moves past what it covers. Replies under anyone's line are
chat's to tell: forge reads no chat table to answer a query. Read/unread markers
and dismissals are local view state, not notification records or new operations.
Authors, reviewers and filters are accounts (`Principal`), never keys:
an account acts through any of its keys.

## What an act or a question may cost

An act costs what it brings or moves and a question what it lists or compares. Neither costs more
in a repository with a longer history or more branches, changes or folders: development grows, and
what costs a little of the repository each time is what gives out first. `tests/costs.rs` counts the
host work (rows read and written, ranges, blobs read) of the usual acts and questions on a small
repository and on ones grown one way at a time, and fails where one did more. A new op or
query gets a test there.

One cost follows a folder's width: a tree names all that stands in its folder, and a push asks after
each name it is to hold. `OBJECTS` answers that with one row a name that landed (two for an object in a
pack), and nothing looks at the objects themselves. Only a name of what has not landed is counted, in forge's
own runs after the push ("What forge holds"). And where a branch left its target is looked up by jumps
("How a long history is read"), a row or two more where the target is twice as long.

Where anything else grows, keep a row of what it looks up, as the listings below do, rather than a
bound that stops the walk: a bound only says when the act is refused.

## What the listings read

A listing reads rows forge keeps, never a repository's refs or changes to count them. Each
repository has one row in `REPO_INDEX`: its owner by ownership's record, and its branches, tags and
open changes from a branch. `REPOS_BY_OWNER` is the activity index by that owner, and `REPO_COUNT`
how many repositories the activity index holds. `src/listing.rs` moves them, called by the only
functions that write what they are made from: `state::save_repo` (activity, archive and restore),
`set_ref`, `delete_ref` and `save_change`.

Who owns a repository is ownership's to say, and a `Transfer` there writes nothing here, so the
ownership program tells forge of each hand-over (`changed_hands` of the trait `resource`; one built before
that sends `Transferred { event }`). Forge reads the record again rather than believe what it is told, so
anyone may tell it and none is out of date.

A repository made before this index has no row until its next write or the walk an
upgrade starts gives it one. `RepoCards` counts such a repository's refs and changes as it answers; `RepoCount` and
`OwnedRepos` are refused `wrong_state` until the walk is done, since a part of them would read as
the whole. forge's `init` does the walk on a new network, and an upgrade does it on one that ran an
earlier build.

The walk reads the owner again of every repository that has a row already, so one that was handed over
before forge was told of it is its new owner's once the walk is done. Forge is told from the block its
code lands in, whether the ownership role was filled before that or is only later.

## Blobs, diffs, and mergeability

`Blob` returns `Text`, `Binary` (NUL or invalid UTF-8), or `Oversize`. A blob up to
`Bounds.blob_bytes` is read and judged whole. A blob above it answers `Oversize`
when no range is asked. A range of it (at most `blob_bytes` long, as any range) is
read alone and judged on its own bytes: `Text` with them when it holds no NUL and
is UTF-8 but for a code point cut at either edge, else `Binary` in that range, its
`range` naming the bytes judged (a blob judged whole answers `Binary` with an empty
range). Binary/oversize replies carry no content bytes. Text ranges use byte
offsets, may split a UTF-8 code point, and clamp their end at EOF. Zero-length
text is valid.

`Diff` compares trees directly; use `base: None` for a root commit. For a change's
merge-base diff, first use `Compare.base`, then `Diff { base, head: from, ... }`.
An optional path selects one exact changed file, and only the folders above it are
read, so its cost doesn't grow with the comparison. Each file carries old/new paths,
OIDs, modes, sizes, status, content classification, additions/deletions and hunks.
Renames appear as delete/add, with no heuristic rename tracking. Gitlinks have
headers, not blob reads. A file is `Oversize` when either side is above
`blob_bytes` or its edit is too long to search under `merge_cost`. Binary/oversize
files have no hunks; line stats are zero and not applicable to those classifications.

Hunks have three context lines on each edge. A range starts at a **one-based**
line, except a zero-length range names the preceding line (0 at file start).
`DiffLine` is typed `Context | Added | Deleted`, with optional old/new line numbers
and its exact text including the original newline, if any: `Utf8` with the line
as text when it is valid UTF-8, else `Bytes`. Literal `++ x` is data,
not a patch header. Use endpoint trees/blobs to expand context or comment on any
line of a changed file. No text-patch parsing is needed in the view or host.

A `Diff` page is bounded inside a file too. It holds at most `limit` files, or
with a `path` at most `limit` lines of that file (a file without lines counts
one), and stops before its lines pass `Bounds.blob_bytes` bytes; a page always
holds at least one line. Its cursor names the file and the line to go on from.
A file cut short comes again first on the next page, with the same header and
whole-file counts and the hunks that follow; a hunk cut in two answers each piece
with the line ranges of its own lines. `join_diff_pages` folds a page into the
files before it, joining the file and the hunk a cut split, so the pages read in
order rebuild the whole diff. `DiffStat` pages whole files.

Files stand in the byte order of their paths, and a change of any size is listed: a page
walks the two trees from the path its cursor names and stops at the first file it has no room
for (`src/changed_files.rs`), so it costs what it lists. `total_files` is another question,
answered by a walk to the last file. The first page makes it with what it left of its budget, about
two thirds, and its cursor carries the number on. Where that is not enough `total_files`
is 0 beside files, on each page but the last, which has counted them. So 0 means that nothing
differs only where the page is empty. The last page can be empty after others that were not:
the one before it could not look whether a file was left.

`Compare` reports ancestry facts only: `UpToDate`, `FastForward`, `Diverged`
or `Unrelated`, with the merge base (the deterministic lowest-OID choice among
several) and ahead/behind counts. Whether diverged endpoints merge cleanly is
found by merging: a git client merges, pushes the result and the both-head CAS
of `Merge` decides whether it still applies, or `SquashMerge` merges in
consensus and refuses a conflict. Approvals and requested changes block neither,
save where the repository requires a review (`RequireReview`). `MergeStanding`
answers which of them merges a change now, or what stands in its way, by the rules
they refuse by (`src/merging.rs`), so no reader works that out from a comparison.

## Who an op is for

Authors are always the account the frame acts as (`ctx.sender_account()`), never
the payload: a signed frame's key's account, a program's own, or the agent a
program sends the op for (harness, for the agents it runs); the chain itself and a key
that holds no account are refused.

Who may write what is ownership's: each row an op writes is an owned key there, with an owner and the
policy it is linked to. A repository has two, which `Access { repo }` answers: what every push, merge and branch deletion
writes (`forge::owned_repo_key(repo)`) and what every change of the settings does (`forge::owned_settings_key(repo)`). Both
start as the creator's, linked to their default policy, which is "Only me" until they set another. The `owner` a
repository's row keeps stays the account that created it; `OwnedRepos` lists the repository under whom ownership records.

On a network where a program fills the access role, a write needs that program's leave beside the
policy (a founding fills none, and forge-view's Grant sets both). Its lists are kept at
`forge::repo_key(repo)`, `forge::settings_key(repo)` and `forge::change_key(repo, n)`, changed by
`access_role::Op::SetList`, whose `to` lets one come or go (`Letting::Amended`) or says the whole list
(`Letting::Whole`), and let in the owner alone where none is set. A repository created before forge kept that default (it has no row in
`REPOS_DEFAULTING_TO_OWNER`, `d/`) takes any account's writes there until its owner sets a list, and its
settings follow the repository's list unless they have one of their own.

A repository may sit in a space: its name is ~account/name, where account is the number of an
account the identity role holds (a person, an agent, a program's own account, an account of a
linked network), so forge knows no kind of identity, only what the role's `Profile` answers.
`Create` of such a name is that account's alone, which forge checks itself, and is refused for an
account the identity role does not hold; where a program fills the access role, the need of
`forge::space_key(account)` (~account) decides it, so the account may list others there
(`access_role::Op::SetList`). The space decides only who creates there: the repository is its creator's,
with its own key and owner default like any other. Plain names are unchanged and hold no ~.
`forge::key_of` reads back every key forge names (a space, a repository, its settings, a
change), and `forge::repo_in` takes the repository off a link's tail, where a name in a space is
two segments (forge/~21/notes/change/4).
Closing records the exact source
and target OIDs; merging retains the reviewed source and target OIDs. Removing or
moving their refs does not change those endpoints, reviews, or change text.
Closed records without saved endpoints retain the ref values still visible when
endpoint retention begins: each ref's value before its first subsequent mutation
is recorded once, including absence. Already-lost historical heads cannot be
reconstructed by this record. These initial ref values are endpoint lookup data,
not independent object-retention roots; a surviving change is what needs its OIDs.

## Asked twice

Two people, or one person on two devices, may ask for one thing. `src/already.rs` decides before an
op runs whether what it asks for stands already, for each op a second run of which would refuse, tell
everyone again, throw tested squashes away or list the repository as written to: `Archive`,
`RequireStatus`, `LivesAt`, `DeleteBranch` of a branch that was deleted, `ChangeClose`, `MergeLeave`, `MergeAsk`, a `Merge` or a `SquashMerge` without a
message of its own of a change that landed from the same head, and a `ReviewSubmit` that repeats its
sender's newest review there word for word, an `Approve` or a `RequestChanges`. Such an op is judged
as it always is, answers what stands, and nobody is told again. An op on a change that ended
otherwise is refused `wrong_state`, naming who merged or closed it.

## A push

A push's objects never ride inside its frame. The client puts git's pack as a
blob of kind `pack` (`forge::PACK_KIND`) with `ducktape blob put FILE --kind
pack --wait`, which returns once two thirds of the current validators hold it,
then submits the op naming the blob. `request` holds only git's ref commands
and capabilities, through their flush; a request with bytes after the flush is
refused. A shallow clone's `shallow <oid>` lines, which git sends before the
commands, name the commits it pushes without their parents: forge stores such a
commit though it holds no parent of it, and refuses any other object that names
one it lacks. forge reads the pack, checks it as git's receive-pack does, and puts
each object. A pack the blobs role does not hold is `not_found`; a held blob
of another kind is `invalid`.

A push of any size goes in as many runs as it takes, each a `Receive`, and forge
says how many: a run takes entries of the pack until its budget is spent, half a
second of a node's work (see "Bounds"), stores them, and answers in `next` the
byte the next `Receive` goes on from. Everyone waits for the block a run stands
in, so a large push takes more blocks and no longer ones.
Once the whole pack is in, it decides the refs in order on what is left of
the same budget, and answers those it came to; the sender asks the rest again
without the pack. A small push is one run, as a `Push` is, and one that is
refused stores nothing. forge keeps no cursor of its own, so a sender that breaks
off sends the same op again. A run always stores one object or decides one ref,
whatever that costs, so a push goes on wherever its largest object fits a run at
all.

A new ref whose name lies under another's or over it, `refs/heads/topic/deep` beside
`refs/heads/topic`, is refused: git keeps a ref as a file and `topic/` as a folder, so nobody could
clone a repository that has both. A `Receive` says so as that ref's `refused` and a `Push` is refused
whole. Refs are decided in the order asked, so a push may delete the one and make the other.

An object is stored only once every object it names is, since a ref asks no more
of its commit than that forge holds it. So a pack for `Receive` holds each entry
after every object it names and after the base of its delta, which it names by its
id (`REF_DELTA`): a run that starts in the middle knows nothing of the entries
before it but the objects they stored. git's own pack puts commits first and
names a base by its place, so git-remote-duck makes it over before it sends it,
and forge-sync builds its packs so. A pack past what a sender puts in one blob
goes in parts, each a pack of its own: with no refs a `Receive` stores a part, and
the last one brings the refs. forge keeps what a run stored until a ref reaches
it, however long the push takes, or until its sender gives it up with `Unstage`.

`Push` and `Stage` take a whole pack in one run, in any order: git's own push as it
is. They stay for who sends them already, and a pack past what one run may spend
is refused there.

## A merge

A merge requires a nonzero result that advances the target, correct endpoint
hash kinds, writer authority and matching current heads. A target branch the
repository does not have is `not_found`, naming the ref and the repository, as
a source branch is; a head that moved is `stale`, naming where it is now and
what the op expected. It does not validate
ancestry or possession of the client result; the writer is responsible for
publishing it first (e.g. push a prepared result ref). `change: None` changes only
the target ref when the repository does not require review.

With `RequireReview { required: true }`, both merge APIs require `change: Some(n)`
and an open change whose endpoints match, and `Merge` lands the approved source alone:
a `result` that is another commit holds what nobody approved, and is refused. A current named reviewer other than
its author must have an `Approve` that covers `expected_from`; its
`base_oid` records the target the reviewer saw and does not bind the merge.
Each reviewer's decisions are read from the newest back: an `Approve` that covers the source permits
the merge, one that does not says nothing against an older one that does (a change pointed back at a
head it was approved at stands approved), and a `RequestChanges` ends the reading, whatever stands
before it. A `Comment` saying PASS permits nothing.

A review covers the commit it is pinned at (`commit_oid`) and each commit after it that only
merges the change's target in: a commit with two parents, the first the commit before it on the
source and the second one the target's current head holds, whose tree is exactly the clean
three-way merge of those parents from the base a merge has ("What a squash was made from"), with no
conflict.
A merge that resolves a conflict, writes anything of its own or takes in a commit the target
does not hold covers nothing, so the next review is needed as after any other push. The walk
keeps to `Bounds.log_walk` commits and `Bounds.merge_cost`; past them the review does not cover
the head. `src/covers.rs` decides it for the merge gate and the review requests alike. A head
that moves between reading `expected_into`/`expected_from` and the merge
retains the existing `stale` refusal.
`ReviewRequired` answers the repository's current opt-in flag.

`RequireStatus` takes an account as `reporter` and refuses `root`, which reports nothing. A
status the program in the `ci` role would report is required only while that program is on for the
repository (its `Enrolled`): off, nothing would report it and no change could merge, so the refusal
names the op that turns it on. A commit that brings a workflow file to a repository where it is off
is answered with that op too (`checks` of `forge_commit`), since nothing starts the file.
With `RequireStatus { context, reporter, required: true }`, `Merge` and `SquashMerge` refuse
`wrong_state`, pointing to the merge line. `MergeAsk { repo, n, expected_from }` (whoever the
repository's policy admits, under the same review requirement as a merge) puts change `n` in
its target's line while its source is still at `expected_from`. Changes land in the order they first
asked. An ask for a change that waits there keeps its place, one for a change that landed from that
head answers `Merged`, and neither tells anyone again.

Each change has a turn: the number of the ask it first came in by (`MERGE_TURN`), kept until it
merges or closes. One that left asks again and comes in by that turn, in front of the changes whose
turn is later, but behind each one that is tested already, so nobody's test is thrown away for it
(`comes_in`, `src/line.rs`). So a clash, which the changes landing before it brought, costs a change
the time to settle it and not its place as well, in which more would land that it clashes with. The
turn is over, and the next ask is at the end, where a required check that ended `Failed` on its head
or squash took the change out, since each one behind a change that fails is tested again, and where
`MergeLeave` did. A turn is of one target: in another's line the change begins anew.

A push to a waiting change marks it (`MERGE_MOVED`), and the line's next step follows it to the new
head before anything else (`follow`), so that a push doesn't pay for reading the branch's history.
Where that head only merged the target in without a clash, by the rule an approval is held to
(`src/covers.rs`), the change stays where it is and is tested as it is now. Anything else is new work
and the change leaves, its turn kept. An ask at the new head that comes before that step keeps the
place, since it says that the new head is to land, and is from then on the ask the change waits by
(who merges it, and `MergeAskedAt`).

A change whose own head failed a required check does not enter: its squash would most likely fail
the same one, and every squash tested behind it would be built and tested again without it. The ask
refuses `wrong_state` naming what failed, and `MergeStanding` answers `Blocked` in the same words
(`failed_head`, `src/line.rs`). Only `Failed` from the reporter the requirement names counts. A check
that is pending, missing, `Errored` or `Superseded` on the head says nothing against the change and
holds nothing back, so nobody has to ask again once it ends, and one run again that passes lets the
change in. A head that fails while its change waits takes the change out when its turn to be tested
comes, before a squash is built for it. A squash that is being tested already is judged by its own
test.

As many of the line's changes as the repository's depth are tested at once, front first
(`SetMergeDepth`; the front one alone where it was never set). The front change's squash is built on
the target's current head and each next one's on the squash in front of it, so each change is tested
on exactly what the target will hold once all in front of it land. One whose test says already that
it would leave as the front one counts for nothing here: it holds its place until it is the front,
but the ones behind it are tested without it and the next change has its turn. One with no check left
to run counts for nothing either, and the next change is tested on its squash: it passed behind the
front, or its squash waits only for what its own head says, so no computer stands idle while the front
change is still linted there. Which checks wait so is the fact of the program in the role `ci`, and
forge asks it each time it counts (forge-ci's `WaitForHead`; `one_runs_at`, `src/checks.rs`); one that
has no such answer runs every check of a squash itself. A change whose turn
came once keeps it, so what is tested behind a front change that fails is tested again at once, the
ones that failed among it, though they are more than the depth then. `MERGE_TESTED` keeps what each place is tested as:
its squash (`Staged`), or why it has none on the commit in front of it (`Refused`). What a place
has is good while its `base` is still that commit, and one function reads the whole line by that
rule for the next thing to do (`next_work`, `src/line.rs`). forge does it in a step,
`MergeStage { repo, into }` (forge's own op; anyone else is refused): the step builds one squash at
most, keeps it and announces `Staged { repo, n, into, commit }`, and lands the front change or lets
it go. An ask runs a step in its own frame, for its answer. Every other step is booked for the next
block (the scheduler's `Book`), one after another while more is left to do, so each is a run
of its own: however many changes land or are built again in a row, each has the fuel of a whole run
and starts at the top of core's bound on nested messages. A booked step refused whole comes back as
`MergeStageRefused { repo, into, refused }`, and the change it was working on takes the refusal.

Only the front change lands or leaves by its test. When a status lands on its squash and every
required context is `Passed` from its reporter, forge checks the review again, moves the target to
the commit and marks the change merged; a status of the same context from anyone else does not
count. A required status `Failed`, `Errored` or `Superseded` there takes it out. What the ones
behind it do:

- **The front change lands.** The next one is the front, on a squash that stands on the target's new
  head already: its test goes on, or it lands at once where that passed before.
- **A change leaves**, by its test, by a head that failed before its turn, by new work on its source, by a
  close or by `MergeLeave { repo, n }` (its author, or whom the repository's policy admits).
  `Left { repo, n, into, reason }` is told (after `Closed` or `Merged` when the change ended), and
  after a `MergeLeave` its reason names who sent it. The squashes behind it held it, so each is built and
  tested again; those in front of it are not.
- **One behind the front fails.** It stays until it is the front, since the fault may be of a change
  in front of it that is yet to fail. So its failed check asks nobody to look (see "Announced"). The
  ones behind it are built and tested again without it at once, on what is in front of it: they land
  so where it leaves in its turn, and where a change in front of it fails they would all be tested
  again anyway.
- **One behind the front has no squash**: it conflicts with one in front of it, or the program in
  the role `ci` refused it. It keeps its place, because the one it conflicts with may still leave,
  and the ones behind it are tested on what is in front of it, as behind one that failed. Once all in front of it landed it
  leaves with that reason, and theirs still stand.
- **One conflicts with the target itself** as it is asked, has no squash on what is in front of it,
  and its source shares no commit the target lacks with any change there: what lands before it settles
  nothing, so it leaves at once with the conflict, not after hours in the line. One that does share such
  a commit (it stands on a change in front of it, or both on a third) waits as any other. The target is
  tried only after the ask's step, and only for a change that step gave no squash, since it conflicts
  there or its turn to be tested is yet to come (`refused_whatever_is_ahead`, `src/line.rs`): each try
  reads all the history the branch brings, and two would hold the one block an ask runs in twice as long. A line that is too long to tell by
  (`Bounds.log_walk`) counts as sharing.
- **The target moves another way**, or what the repository requires changes: every squash is built
  and tested again, and none built before lands.

`MergeLine { repo, into, page }` reads the front change's squash and the waiting changes, front
first; `MergeTested { repo, into, page }` reads the depth and what each place is tested as.
`MergeAsk` answers once the line's next squash was built, in its own frame: `OpReply::Change` while
the change is in its line, `Merged` when it landed at once (no status is required), `Left` with the
reason when it is out already (its squash conflicts, say). `MergeLeft { repo, n }` answers why, from
which target's line and at what height an open change last left, until it is asked again or its
source moves: a reader that came after `Left` was told reads it there. `MergeAskedAt { repo, n }`
answers the height of the op that asked for the merge, kept for good: a line lands a change long after
it was asked, and that op is what identity's `DoneBy` knows by its height where somebody else had it
sent as the one who merged. `ClosedAt { repo, n }` answers the same of the op that closed a change.
`MergeTimes { page }` answers how long merges took in each repository (`src/merge_times.rs`): `waited`, from the ask
of each change its lines landed until it was in, and `tested`, from when a squash was built until the required checks
that run on it judged it: each passed, or one failed (`checks::have_judged`). What a squash waits for after that,
those in front of it or what its change's own head says, is no part of `tested`, since the line tests the next change
meanwhile. A squash that is built anew before that, or one of whose checks broke or was superseded, counts for
nothing. So it says how long one test takes at any depth. Each is a sum and how many took how long, by the buckets of
`abi::spread`, and only grows. They are the two figures forge says of itself (`src/figures.rs`, the `figures` trait),
so a network that keeps figures sees a line fill before anybody waits too long: one that tests the front alone lands
no more in an hour than an hour divided by `tested`.
Nothing times a staged change out.

`Merge` moves the target to a commit the client built (`result`), which must hold the target's current
head: one built on an older head would drop what landed since, and is refused `wrong_state`.

## What a squash was made from

A squash has one parent, the target's head, so git's own history does not say that the target holds the
commits it was made from. A change that stands on another's branch would then conflict with what that one
landed, or bring back what the target deleted of it. So forge writes down, for each commit it builds
(`SquashMerge`, the merge line, `Rebase`), what it was made from (`MADE_FROM`): `commits`, each commit the
source held and the target lacked, with what those were made from in turn and without what belongs to
another change still open, and for a rebase `rebased`, the head it was rebased from. A merge reads them as
more parents of the commit (`src/made_from.rs`). That goes for `SquashMerge`, the merge line, `Rebase`, a
`forge_commit` with `merge`, `Folder`'s merge and what a review covers. Everything else reads git's history
as git has it: a fetch, a log, `Compare`, and whether a branch landed. A squash made before forge kept rows
has none; its tree says what landed, as below.

- **Changes may stand on each other.** Open the upper one from the lower one's branch. Once the lower one
  landed, the upper one merges only its own edits, wherever the target was by then, and also when either
  of them took the target in or was rebased since.
- **A change that has not landed lands whole.** Another branch may take it in, by its head or by the squash
  its merge line staged, drop its lines again and land first. That squash is then not made from any commit
  that headed another change still open (`HEADED`), nor from what the source reaches only through one, so the
  change that waits merges from where the two parted, with every line it has. Lines that the other branch kept
  are taken once, and lines that it changed conflict. The changes that land are the one named and each that
  stood at the source's head: what one of them stood at is its own, also below another change's head, unless
  the other stood there too. A commit that no change stood at, as one taken in before its change opened, and
  one whose change was closed count as the branch's own, as they do in git.
- **What builds before that rule wrote is corrected as forge is upgraded.** They wrote the commits of the change
  that waits down with that squash, and then a merge forge made, one of the target into the waiting change as
  well, took its lines for landed and undone and left them out with no word. A walk (`src/upgrade.rs`) looks at
  each commit forge made that a change stood at (`HEADED`) and takes out what headed another change that was
  open as forge made it and still is. Nobody has to merge anything for it. A squash that landed with no change
  named isn't found so, and lines that such a merge left out of a branch before the upgrade are put in again by hand.
- **A branch opened only after another landed without its lines** reads as landed and undone: forge can't tell it
  from a stack, and `forge_commit` with `merge` leaves the lines out too. Merge the target into it with git on a
  computer and push that. git knows nothing of what a squash was made from, so the merge holds the lines, and what
  lands from there has them. Look at the branch's files before it lands.
- **What the target undid stays undone.** Once a change landed, the target has decided on each of its
  lines, so a change that stands on it does not bring back what the target deleted or reverted since,
  and the same change merged again is refused as already held. To land it again, undo the undoing, as in git.
- **A squash keeps none of the commits it names.** It stands on its target for good, so a landed branch
  would never be let go of. A merge reads such a commit only where one of its two sides holds it itself, by
  git's history or by a rebase: whoever stands on a commit keeps it, however long ago the rest of its
  branch was deleted and let go of. What both sides know through squashes alone, as when one branch landed
  on two, counts for nothing, also while forge still holds it, so no merge comes out otherwise once
  it is gone. The base is then an older commit: what both sides changed alike is taken once, and later
  edits to those lines conflict, as they do in git.
- **A rebased commit keeps the head it was rebased from until it lands**, since the change that was rebased
  stands on it still. forge reads `rebased` as it reads a parent. Where that head is gone alone, the rebased
  commit is read as git has it. One that lands itself, as where a `Merge` forwards its target to it, stands on
  its target alone from then on, as a squash does: `rebased` goes from its row (`src/counts.rs`), so nothing
  keeps the old head for it, and `commits` says what it was made from. The tip that lands does so at once,
  one beneath it as the run that lands it comes ("What forge holds").
- A row goes with its commit. One pushed again after forge let go of it has none.

`SquashMerge` makes the result itself, with the same CAS, endpoint and change
checks. Its bases are the best commits both heads hold, read so (`log_walk` bounds the walk; none
is refused, `wrong_state`), unless the source's first-parent line, walked from
its head down to the first commit the target holds, has a commit whose tree a commit on
the target's own line, down to the first commit the source holds, also
has: then the newest such source commit is the base. The target's line is its spine ("How a long history
is read"), or its first parents where its commits have no places yet; the two part only at a merge whose
first parent holds fewer commits than another. Neither walk goes on into the
history both sides share, also when the source has merged the target in. A source that is its own base has landed, and
is refused as not advancing the target. Several bases, as a branch has that both stands on another and took
the target in, are merged into one first, and so are the older ones they share, all the way down, as git does
(gitcore's `merge::Base`; the commits it reads count toward `log_walk` together). From that base, gitcore's 3-way merge takes
each path changed on one side from that side and merges a file changed on both line by line, held to
`merge_cost` per file. What both sides changed alike is taken once, wherever each
side's diff to the base placed it (gitcore's README). Edits of the two sides that overlap or
touch (adjacent lines, two insertions at one point), a binary file or a mode both changed, a
change against a delete and a file against another kind are conflicts: the op
is refused `wrong_state` and writes nothing. The refusal message has one sentence,
which says how to settle it (a merge commit on the source, by `forge_commit`),
then a JSON object on the immediately following line, then one escaped plain line
per conflict hunk or nontext conflict. The JSON object's `conflicts` list has
string `path` values. Text entries have `kind` (`both-changed` or `add-add`) and
`base`, `target`, `change` ranges, each `{ "start": N, "count": N, "text": S }`,
where `text` is that side's lines in the hunk, newlines included (lossy UTF-8).
The texts of one refusal hold at most `Bounds.blob_bytes` together, cut at a line
end; a side cut short carries `"truncated": true` and keeps its whole range, so
the rest reads at that range. `target` and `change` ranges
refer to the original files, never the transient marked merge, and so does `base` where the two sides
have one base. Where they have several, `base` is what those merged into, which no commit holds: read its
`text`, not its range. A nonempty range
starts at a 1-based line; an empty range uses git's preceding-line position
(`0,0` before the first line). An `add-add` hunk has an empty base range.
Nontext entries instead have `reason`: `binary`, `mode`, `entry-kind`, `deleted`
or `too-large`, and no ranges. `too-large` means the existing `merge_cost`
search was exhausted; no guessed coordinates or hunk text are returned. These
JSON and human lines share one message string; the refusal ABI is unchanged.
The same format applies to `Rebase` and unresolved `forge_commit` merges.
The commit has
one parent, the target's head. Its message is `message`, or the change's
`<title> (change N)`, a blank line and its body; without a change, `message` is
required. The change's author is the commit's author and the caller its
committer (the caller is both without a change), each by their identity name at
`<account>@<chain id>`, at the block's time, so every validator makes the same
commit id.

`Rebase` rebuilds an open change on `onto` (a branch or a commit, usually the
change's target) with `SquashMerge`'s machinery: from `SquashMerge`'s base for the
change's head and `onto`, what the change's side changed is merged onto `onto`'s
tree, held to `merge_cost` per file, and a conflict is refused `wrong_state`,
naming every path, writing nothing. The result is one commit whose one parent is
`onto`; its message is the change's title, a blank line and its body, its author
the change's author and its committer the caller, each signed as a squash is, at
the block's time. The change's source branch moves to it (a commit source takes
the new id), under a CAS on `expected_head` (`stale` once the source moved). The
move needs no `allow_force`: the change keeps its number and reviews,
and reviews pinned at the old head read as outdated, as after any push. A rebase
is refused `wrong_state` when `onto` already holds the change, when the change
already sits on `onto`, and when its source is a protected branch.

`ChangeRepoint` points an open change at another source, a branch under
`refs/heads/` or a commit, checked as `ChangeOpen` checks one (it exists and
differs from the target's head); the number and reviews stay. `ChangeRetarget` sends an open change
into another branch, which must exist: what it brings, its number and reviews stay. It is refused
`wrong_state` while the change waits in its merge line.

A repository's head (`Settings.head`) is always protected; `Protect { branch,
protected }` adds or removes another protected branch (the head can't be
unprotected), and `Query::Protected` lists them. No `Rebase` moves a protected
branch and no `DeleteBranch` deletes one. In a repository that requires a review or a status
no `Push` or `Receive` moves a protected branch either: git's report refuses each command on it
(`protected branch: only its merge line moves it`), so only merges land commits there
(`line::moved_only_by_merges`). One that isn't there yet takes its first push, since a change needs
a branch to merge into. `DeleteBranch` deletes a branch still at
`expected` (`stale` otherwise) unless it is protected or an open change has it as its
source or target, which the refusal names (`state::open_changes_using`). It ignores `allow_delete`, which governs only
the deletions a git push asks for.

A merge that lands a change, whichever of `Merge`, `SquashMerge` and the merge line lands it,
deletes the change's source branch in the same step (`changes::delete_merged_source`) and
ignores `allow_delete` as `DeleteBranch` does. The branch stays when it is protected, when
another open change has it as its source or target, or when it is no longer at the head the
merge landed. A long-lived branch that is merged into another, such as a `dev` merged into
`main`, therefore stays only while it is protected. A merge that names no change, and a change
whose source is a commit, delete nothing.

`Prune { prefix, after, limit }` deletes, `limit` refs a block, every ref under `prefix` (a
ref name's start: `refs/heads/` for branches, `refs/tags/` for tags) whose work landed, and
keeps every other. A ref landed when the repository's head reaches the commit it names (a tag
peeled to its commit, its walk at most `Bounds.log_walk` commits), or when a merged change
from that branch recorded that exact commit as its source head (`MERGED_SOURCES`, which
`save_change` keeps and each repository fills once from its changes the first time it is
pruned): every repository squash-merges, so a merged branch's head is seldom one the head
reaches. What a merge kept because another open change used it goes here once that change ends.
A page reads at most `Bounds.push_walk` objects deciding landings, as a push walks at
most that many: a ref the rest of a page's reads cannot decide starts the next page, and one a
whole page's reads cannot decide stays. The head, a protected
branch and a branch an open change has as its source or target (`state::open_changes_using`,
over `OPEN_CHANGES_BY_SOURCE` and `OPEN_CHANGES_BY_TARGET`, kept and filled the same way)
always stay. It sends itself
the next page from the raw key it answers. `Retarget { from, into, after, limit }` points every
open change whose target is the branch `from` at the branch `into`, another one that must exist, `limit`
changes a block. It reads them from `OPEN_CHANGES_BY_TARGET`, where one it moved is no longer listed
under `from`, so each page starts at the first that is left and `after` changes nothing; it is refused `wrong_state` while `from`'s merge line holds a
change, and each change keeps its number, reviews and conversation. Both answer to the
repository's key, as `DeleteBranch` does; the pages they send themselves answer to none, since
forge sends them (`identity_role::by_itself`).

## How a long history is read

Where two histories meet, what one holds that the other lacks, whether a branch landed: by git's own
links each such question reads every commit the target gained since the branch left it, so a merge
costs more with each commit that lands, and is refused once those pass `log_walk`. forge therefore
leaves out what only the longest of the histories holds, and what the others stand on of it is found by rows
it keeps of each commit, which `src/placing.rs` writes and `src/spine.rs` reads:

- **A commit's spine** is the way down from it that goes on, at each merge, to the parent that holds the
  most commits. That is the target's own line, whichever of a merge's parents it was pushed as. `SPINES`
  holds each commit's place on it: its depth, the commit below, one further down to jump to, how many
  commits it holds in all and what it brought in. Two ways down are followed to where they meet by the
  jumps, so that takes some tens of rows on a spine of a million commits.
- **What a commit brought in** is a merge's other sides, or what a squash or a rebase was made from. A
  branch can stand on any commit of it, so `BROUGHT_BY` leads from the first commits of it, those with no
  parent in it, to the commit of the spine that brought them. Every walk down such a side ends at one.
  A side that a merge is the first of its spine to take in stands in `TAKEN_IN_BY` too, beside that merge:
  from there on the spine holds the side with all beneath it, and a walk ends there. It does not stand there
  where the spine held a squash already that was made from something the merge brings, since only a walk that
  goes on past the side finds that squash.
- **What landed in a squash** stands in `LANDED_IN` beside it, each commit of it, where the spine then holds all
  beneath it too: git's links say nothing of that. So a branch that goes on from its own head once it landed is
  walked down to there and no further, however often it landed. None of a squash stands there where one commit
  beneath was left out of it, being another open change's or none forge holds. A squash that forge gave its place
  before it kept `LANDED_IN` has no row there, nor has one made from more than some 3,500 commits, half of what a
  run may write.
- **A tree** that a commit of the source shares with one of the spine says the source landed so far by a
  squash forge did not make. `PLACED_BY_TREE` finds the deepest such commit of the spine, which tells as
  much as all of them would.

`Shortened` reads the histories a level at a time (`src/spine/levels.rs`). It walks from the others down onto
the spine of the longest one (`src/bringing.rs`), so what is read commit by commit is what the others hold beside
it. The commits of the longest that they stand on take the place of its parents, with the number of commits left
out above them. Where one of them holds all the others, it is the one base of the two, and nothing asked of these goes
beneath it. Where they lie on one line, that is all too. Else they are histories themselves, and the next level
reads them the same way. No level walks down its longest history, so a merge into a branch costs what came since the
two last met, however long the branch lived, however often it took the target in or landed there and whatever took
it in.

A merge's walk ends at what landed (`LANDED_IN`) and so passes over all beneath it. Where a squash of the longest
history was also made from a commit the walk took for new, or from one that such a commit was made from, that one may
lie there without being known to. Such a level is read once more, past what landed.

A merge stands on a history through squashes too: on a squash there that was made from something it brings, and
on whatever of that history a squash it brings was made from. The second is looked for only where there may be
some. The squash's place names the first commits it was made from, and a history that holds one holds all beneath
it. So the lowest commit on the way down from there that is not on the squash's own line is asked for first: where
that one is not held, nothing is, and a long open branch that the squashed one stood on is not walked for it.

gitcore's walks then run over what is left as over any history, so there is one set of them. Where rows are
missing they run over the whole history. Both ways count alike and say the same of what one side holds alone, but
they may start a merge from other commits. Each of those is a state both sides had, so either merge is right; from
the older one the same edits may conflict.

- **A squash leads back to more by places.** They tell of every commit left whether a side holds it. Read whole,
  only what some side lacks is known, since the rest is all of the history below. So by places a commit both
  sides hold is no base where another one they share was made from it.
- **Beneath several bases a squash may lead back to less.** All that both sides hold lies beneath the bases, by
  git's links and through squashes. The older commits that several bases are merged from hold all those share by
  git's links, but one that a squash alone leads to may be among what was left out above them.
- **A squash made outside forge is found on the longer line.** Read whole, the target's line goes on at a merge
  to its first parent, since which parent holds the most is known from the rows alone. So where a fast-forward
  pushed a merge whose first parent is the branch, one way finds such a squash on the line the merge took in, the
  other one on the branch's own.

The places themselves hold to this:

- **A place never changes.** It rests on the commit's own history alone, so no push, no moved ref and no
  deleted branch touches it. A commit whose parents forge does not hold, or that brought in more than one
  run reads, starts a spine of its own and claims nothing of what lies below it: a side that ends below
  there is read whole, and so are two that start apart, since neither count says how much is below.
- **A place costs what its commit brings.** The walk down the commit's other sides (`src/bringing.rs`) ends at
  the spine, or at a side that stands in `TAKEN_IN_BY`, so a branch that takes its target in every hour pays
  for the last hour each time. A merge that got its place before forge kept `TAKEN_IN_BY` has no row there,
  so the next merge above it walks on past its side once more. The walk down what a squash was made from ends at
  what stands in `LANDED_IN` as well.
- **Every commit another one stands on has its place first and loses it last**, but for those under a start,
  so forge gives places down to the first commit that has one and looks no further. A commit
  and its place go together, before all the commit names, so what goes over many blocks leaves no gap,
  and a commit that is pushed again gets its place again with all that went. A way down that lacks a place
  all the same is read whole, never as a history of its own.
- **A commit gets its place in forge's own run a block later** (`CarryOn`), parents first: `TO_PLACE` holds
  what waits, the new head of a branch and each commit forge makes, and `PLACING` how far down an
  unfinished run came. A push or a merge stands though the scheduler refuses that run, and what waits gets its
  place in the next one booked. A commit with no place yet is read itself, so a merge onto one that landed in the
  same block costs one commit more. A run ends once what it read and wrote costs what 100 written rows do, as every
  block commits what such a run writes (`crates/sdk/moves/README.md`, rule 5); only one commit that brought much
  in may cost more. So a long history pushed for the first time, or held since before forge kept places, gets
  them over many runs, some 20 commits in each, all but the first in turn with the rows other programs move
  (`scheduler_role::again_in_turn`), and is read whole until they are there: a merge then costs what git's
  own walk does, and is refused where its target is more than `log_walk` ahead. A question looks for a placed
  commit below the target's tip and gives up after `MOST_PLACES_A_RUN_GIVES` commits. What just landed waits
  for the next run and is fewer. A longer stretch is such a history, and to look through all of it would cost
  each question more than its answer does. `PLACED_TO` keeps where the next run takes both up.
  A run that looked for the first row instead would walk past every row taken out before it, which stay in the
  store until its files are merged (the same README, rule 3).
- **What a side holds alone is read commit by commit**: the source's commits of a merge, and of a `Compare`
  what the shorter of the two histories holds beside the longer, with what they stand on there. `log_walk`
  bounds that. Once the target has its places it bounds no merge by how old its branch is, and once the
  branch has its own a `Compare` costs no more the further ahead it is.

## What forge holds

forge keeps an object as long as something names it. It never searches for what may go: it counts. Until an
object lands, its row in `NAMED` says how often it is named and which objects it counts in itself. Each of
these counts once:

- an object forge holds that names it: a commit names its tree, its parents and, until it lands, the head it
  was rebased from, a tree its entries, a tag its object;
- a ref that stands at it;
- an open change that stands at it by its id, or has a review written at it (`NAMED_BY_CHANGES`);
- a merge line that tests it (`MERGE_TESTED`);
- an upload that goes on (`STAGED_IN`). Of what each of its runs stored it names only what no other object of
  the run does, until an object they bring later or a ref they set names that, or they send `Unstage`.

At none it goes, with its rows and its place, and each object it counted in loses one, so what it alone named
goes after it. No git object names itself, however long the way round, so what no root reaches always comes
to none. Deleting a branch therefore costs what goes with it, and nothing where another branch still
stands on it all.

An act counts only its roots itself. The rest is left to forge's own runs (`CarryOn`), from the next block on,
in two queues: `TO_COUNT`, what the objects a push brought name of what forge had not landed, and `TO_SETTLE`,
what lost a name or landed. A run empties the first before it takes up the second, so no object goes while
one that names it waits to be counted: what was named again meanwhile stays. A run writes about 100
rows, the places it gave among them, or fewer where those it reads hold thousands of names. It puts back what it did
not come to, and the next one takes its turn with the rows other programs move
(`scheduler_role::again_in_turn`). So a folder of any width and a
branch of any length are counted and let go of over many blocks. An object that a push brings and nothing in it
names is named once by the push itself, until the run after it.

While no other program waits for a turn, blocks of a second take 8.6 million such rows a day. A squash merge of
24 objects leaves about 100 of them, and a branch as big about 30 as it goes, so that is 86,000 merges or 280,000
branches a day. Past it the queues grow and what nothing names stays longer; nothing is lost. What to raise then is
`ROWS_A_RUN`, which every block that carries a run pays for (`crates/sdk/moves/README.md`, rule 5).

**What landed stays for good.** What the repository's head came to stand on, and the commit a change merged as,
move to `OBJECTS` with all beneath them, and are counted no more. Until a run comes to it, such a commit is named
once more for having landed, beside the ref that stands at it, and nothing takes that name away. So a head that is
moved back, even before that run, another default branch or the deletion of the branch a change merged into lets
none of it go. Nearly every name a push brings is
of something that landed, and counting those would write a row for each: a landing brings a few objects that hold
hundreds of names.

So a merged change keeps its diff after its branch is deleted: `change_heads::load` answers its merge commit as its
source head and the target as the merge found it as its target head. A closed one keeps no commit. Its diff reads
while its branch is there, and its record, reviews and conversation stay after that. A status keeps none either: its
row stays readable.

`OBJECTS` also lists for good what a build without counts stored. An object stored before that set existed is
listed as forge first meets it: as a root, as what a pushed or a made object names, or as it is sent again. So is
one that forge reads and only another program, or an upload in the blobs program's custody, holds. forge
takes a hold of its own as it lists it, writes the `LINKS` row of a commit or a tag, as for one that is
pushed, and what it names lands with it.

A build that let go of objects without counting may have left one whose names it no longer held, and a repository
that lost such a file gets it back only as someone pushes it again. So where an object that stays is sent again,
what it names lands too, unless it had: the next push of the same finds nothing left to write.

So a push asks after the blob of each object it brings that no row lists, and most often finds none, which core
asks the blobs program about: the dearest look of a push, about 0.1 ms, counted on its budget as `UNHELD`. It is
no matter of old objects alone, since another program or an upload may hold the same blob at any time. Without it such an
object would be counted from this push on, and go with its branch while an earlier one still names it.

What forge lacks and something it holds names, as the parent of a commit pushed from a shallow clone, has a
row in `NAMED` too, so it is counted already if it comes later. Those a build without counts left are counted
by the move `names of what forge lacks counted` as an upgrade lands. Until it is done `COUNTED` is missing, and all
that forge stores is listed to stay.

A count goes up and down in one place, `up` and `down` in `src/counts.rs`. Refs, changes and merge lines call it from
`src/roots.rs`, uploads from `src/stages.rs`. Whatever new thing is to keep an object calls it there, and joins the
acts of `tests/counted.rs`, which does all of them at random and compares the counts with a walk after each.

A retired table's rows may be left in place, so its prefix goes into `tables::RETIRED_PREFIXES` and is never declared
again; the contract's test refuses a declared key that equals another declared or retired one, or
lies under the prefix of a declared or retired map or set. What an earlier build packed stays for good.

A tool commit (`Tool`) lets go of the pack it put once its `Push` stored the pack's objects.

`Reaches { oids }` answers what each object names, at most `Bounds.push_walk` of them. Where they
are past what one question reads it answers the first of them, one at least, and its asker sends
the rest again. `Commits { packed, after, limit }`
pages every commit forge holds in oid order, the loose ones from `OBJECTS` and `NAMED` or, with `packed`,
the packed ones from `PLACES`, each with its parents, author, author time and summary line:
`limit` objects a page, at most `Bounds.push_walk` and fewer where they are past what one question
reads, skipping what is not a commit, resumed after the raw key `next` names. Its cursor is a key, not a
listing, so forge's writes do not restart a long paging. `Unreached` answers how many objects forge let go of
and their bytes.

## An archived repository

It leaves `Repos` because its activity row goes, so pages stay whole. Every op that names it is refused `wrong_state` before
anything is written, so its open changes stay as they are, and `Create` of its name still answers that the name is taken. Git's
wire (`Advertise`, `Upload`, `Closure`, `History`, `Shallow`) answers as before, so a pinned dependency keeps working.

## A copy of a repository elsewhere

A repository that one program or person keeps the same as another, such as forge-sync's mirror of a linked network's, takes no
change: whatever landed in it, the next copy would undo. Whoever keeps it says so with `LivesAt { repo, at }`, `at` being the
original's link, and forge holds that in `lives-at/`. `ChangeOpen` is then refused `wrong_state` and a commit by someone who may not
push `unauthorized`, each naming the link (`src/copies.rs`), and `forge_repos` answers it as `copy_of`. Pushes stay whoever's may push,
so the copy goes on. forge follows no such link and asks nobody whether it is right.

## A change's new heads

A push or a merge moving a change's source branch, `Rebase` and `ChangeRepoint` to another
commit announce `Head` for the change. forge finds the open changes a
moved branch is the source of in an index of open changes by source branch, kept as each change
is saved. The first time a branch of a repository moves under a forge that keeps the index, forge
indexes that repository's open changes once, so a change opened before the index existed is told
its new heads too.

## A change's conversation

A change's conversation is the resource `<forge>/change/<repo>:<n>`
(`change_conversation`, read back by `change_named`); `Conversation { repo, n }` answers it, null
where there is no such change. Whoever keeps the network's conversations asks forge of it by the
`resource` trait (`src/conversation.rs`): `access`, that anyone reads and posts at a change that
exists; `admits`, where a change's reviewers are not let `Answer` what a person says there to nobody
by name, since they answer what they were asked to review; and `describe`, the title
`<repo> #<n>: <title>` and path `[<repo>, change, <n>]`, read live, so a new title needs no step of
its own, and the change a change link names (Link previews). A change's
conversation stays open once it merges or closes. `Discussable`, `Label` and `Link` answer the same
to a program built before the trait.

With each event below it also tells the `messaging` role, in the op that made the event:

| event | who takes part from then on (`Changed { Joined }`) | notice group | status | detail | concerns |
|---|---|---|---|---|---|
| `Opened` | the author and the reviewers | `opened <repo> <n>` | Running | `opened, review requested`, or `opened` when nobody but its author is asked | the reviewers; or, when nobody but its author is asked and its author may not push to the repository, the repository's owners; and each account its body mentions |
| `Head` | | `head <repo> <n>` | Running | `new head <oid>` | the reviewers |
| `Edited` asking reviewers | the reviewers it asks | `requested <repo> <n>` | Running | `review requested` | the reviewers it asks |
| `Reviewed` | the review's author | `review <id> <repo> <n>` | Passed, Failed or Note by verdict | `review <id>: approved`, `changes requested` or `commented` | the author, the reviewers and each account its body or a line comment mentions |
| `Merged` | | `merged <repo> <n>` | Passed | `merged into <branch>` | the author and the reviewers |
| `Closed` | | `closed <repo> <n>` | Note | `closed` | the author and the reviewers |
| `Left` of an open change | | `left <repo> <n>` | Note | `left its merge line into <branch> without landing: <reason>` | the author and the reviewers |

A change that asks no one for a review is its author's to land, so it is told to the repository's
owners only where its author can't: where `Admits { repo, account, right: Push }` says no. They are
the accounts of the party ownership records as the repository's owner now (`src/listing.rs`'s
`owner_now`, `ownership_role::accounts_of`): the account itself, the one a program acts as, or
every member of a group. The `owner` in `Repo` stays the account that created it and is not asked.
The validators' vote has no account, so a repository it owns tells no one.

Each notice is a `Post` at the change's address with kind `change` (`NOTICE`), subject
`<repo> #<n>: <title>`, link `<forge>/<repo>/change/<n>`, message id `<forge>:notice-<k>` (`k`
counts forge's notices, `NOTICES`), and `by` the account that acted, which is never among the
concerns. A notice's `text` opens with a tag (`<@N>`) of each account the event hands the next
move to, whoever acted left out: the reviewers of an `Opened` change or a review request, and the
change's author for an approval or a change request; a comment, a new head, a merge, a close and
a leave tag no one. A review's notice carries its body and each line comment as `text` after
that tag. A mention is a
`<@N>` as the `messaging` trait reads it (`parse_message`, `mentioned`): one inside code
is none, and one of a number no account holds (identity contract `RequireAccount::holds_account`)
is dropped, so it never has the notice refused. A new head and a
request are posted only when they concern someone besides that account. A change that leaves
its line because it closed or merged is told by that `Closed` or `Merged` notice alone. A refusal of
any of it never fails forge's write (`try_post`, `try_changed`).


## Review requests at the notifications role

With each `Opened`, `Edited`, `Reviewed`, `Head`, `Closed` and `Merged` event forge works out the
accounts the change still asks to review it, as `ReviewRequests` reads them: its reviewers while
it is open, less each one whose newest review covers its current source head. forge reports that
set to the program seated at the `notifications` role, by its trait (`crates/traits/notifications`),
where a set that stands already changes nothing: the object
of kind `change` and id `<repo>:<n>`, the change itself, each asked account for the reason
`review`, by whoever made the event, at the strength of that actor (`Strength::of_act_by(actor, true)`: a review an account asks for alerts, forge's
own is quiet). So a reviewer's notice stands while the review is owed, is withdrawn as they
review the head or the change closes or merges, and is raised again by a new head. `Notifier::words`
words it for the role: `<author> asks for your review`, with the change's repository, number and
title, opening the change. The
report is `Reply::Wanted` and a refused `Relations` tells nothing, so a program at the role that
refuses either never fails
forge's write; the next event compares again with what the role holds, so a refused report, or a
role that moved to another program, is told again by it. A repository in an account's space has
a `/` in its name, which no object's id may hold, so forge reports no review asked there: the
notice in the change's conversation tells it. On a network that seats no program at the
role forge reports nothing. A change opened before forge reported is told by the walk
an upgrade starts (`src/upgrade.rs`) over every open change with reviewers, a page a run, once the program at the role has landed where both come together.

## Announced

forge announces each event below at the subscriptions role (`Announce`, sent with
`Reply::Wanted`: the role's refusal never fails forge's write), at the event's own duck:// path
on forge, with `borsh(Watched)` as its `event` and the account that acted as its `by`: a change's
at `<repo>/change/<n>`, a ref's at `<repo>/ref/<the ref name's segments>`, a check's at
`<repo>/commit/<oid>/check/<the context's segments>` and a dispatch at `<repo>`. A check names
as `related` every change whose head, merge or staged commit its commit was (`HEADED`, written
as a change opens, moves, merges or stages from this code on; a change open before it gains
its checks at its next push), so a change's subscribers hear its checks while each check is
announced once. The same rows say whose a commit is when another branch lands with it ("What a squash was
made from"). A pending check is not announced. `settles` says something one waits on ended
there: of a change that is its merge or its close, never a review or its leaving the merge line,
after which it is still to be merged, so work that needs the change is not told it may go on.
`asks` says that the change's people should look, and `closed` that nothing one waits on
happens there any more: true for every activity of a change that is merged or closed once it
applied, and for every check announced. `LinkEnds { paths, page }` answers, from the same rows, what
still ends a wait at each of those addresses, the link_ends contract (`store::ends`): `Comes` for a change
that is open, for a check until it has ended, for a commit until every check told of there has, and
always for a ref or a repository, whose next move settles; `Came`, with what it was, once that is
over; and null at a path forge announces nothing at, such as `<repo>/<n>`. What a path names is read
in one place, `Named` (`contract/src/links.rs`): each address here is written from one of its kinds, and
what ends a wait there, what it is called ("Link previews") and what `forge-view` opens at it each match
every kind, so a new one doesn't compile until all three say what it is:

| kind | `Watched` | settles | asks |
|---|---|---|---|
| `moved` | `Moved` | yes | no |
| `opened` | `Opened` | no | no |
| `pushed` | `Head` | no | no |
| `edited` | `Edited` | no | no |
| `reviewed` | `Reviewed` | no | yes |
| `approved` | none: the change came to be approved | no | no |
| `unapproved` | none: it is approved no more | no | no |
| `merge_asked` | none: somebody asked to merge it, and it is in its target's merge line | no | no |
| `merged` | `Merged` | yes | yes |
| `closed` | `Closed` | yes | yes |
| `staged` | `Staged` | no | no |
| `left` | `Left` | no | yes |
| `dispatched` | `Dispatched` | no | no |
| `passed`, `failed`, `errored`, `superseded` | `Status`, as it ended so | yes | when it failed or errored, unless its commit is a squash behind its merge line's front |

One review is not an approval: a change is `approved` while a reviewer it names, other than its author,
last approved it and that approval covers its source as it is now, the rule its merge is held to where
the repository requires a review (`changes::reviewed`). A change that names no reviewer never is. forge
judges it after a review, a new source head, an edit and a new target, in a run of its own
(`TellApproval { repo, n }`, `src/approval.rs`: any account may send it, and it announces nothing where
nothing moved), and keeps in `APPROVED` which open changes it announced so; `unapproved` follows a
request for changes, a push the approval does not cover, a reviewer taken off and a move into a target
(`ChangeRetarget`, `Retarget`) that lacks what the source merged in since the approval. A merge or a
close says neither. These two name no account as their `by` and carry no `event`.

All approvals that count are weighed in one walk (`src/covers.rs`). forge follows the source down its first
parents, by the commits' links alone, to the first approved commit under nothing but merges. Only where it
finds one does it make those merges again to compare them, each once: that reads the trees and all that the
branch alone holds, which on a branch of a thousand commits is a good part of a block. A reviewer's newest
review is held against the head the same way.

From `merge_asked` on somebody waits for the change to land, so whoever measures how long that takes
begins there and not at the approval, which its author may hold back on purpose. It names as its `by` who
asked, and carries no `event`. An ask while the change waits is not told
again, at a newer head either, and one after it left its line is told anew.

A watch a program kept from before is told each event as it always was (`deliver ++ borsh(Watched)`)
until that program drops it with `DropWatch`, once it is subscribed: no walk of an upgrade drops one,
since the program may be updated later than forge. A forge that tells watches alone has no `DropWatch`,
so a program that sends it is updated after forge and never stops the only telling there is. A program's
rename moves the watch it kept to its new id.

| `Watched` | when |
|---|---|
| `Moved { reference, old, new, by }` | a push, a merge or a squash moved a ref (`old` or `new` None where it was made or deleted) |
| `Opened { n, from, into, head, by }` | `ChangeOpen` |
| `Edited { n, asked, by }` | `ChangeEdit` and `ChangeAmend`, naming the reviewers they newly ask |
| `Head { n, head, by }` | a new source head (see "A change's new heads"); `by` None where a merge moved it as the chain |
| `Closed { n, by }` | `ChangeClose` |
| `Merged { n, oid, by }` | a merge naming the change |
| `Reviewed { n, id, verdict, by }` | `ReviewSubmit` |
| `Status { commit, status }` | `Status`: a reporter set `status` (its `CommitStatus` row) on `commit` |
| `Dispatched { event_type, payload, commit, by }` | `Dispatch` |
| `Staged { n, into, commit }` | the squash of change `n`, one of the first in `into`'s merge line, stands as `commit` on `into`'s head or on the squash in front of it |
| `Left { n, into, reason }` | change `n` left its merge line without landing |

## What whoever made a call hears later

An op answers at once, and some start work that goes on. A program that called forge and asked awaits
for the end of its call (awaits' README; harness asks it for every agent) hears it once
(`src/ends.rs`):

| Op | Its end |
|---|---|
| `MergeAsk` | the change merged, or left its line, and why; its answer where it did either at once |
| `Push`, `Receive`, `ChangeOpen`, `ChangeRepoint`, `Merge`, `SquashMerge`, `Rebase`, `Dispatch`, `Tool` | what came of the checks it started, as the program in the role `ci` says it; its answer where that program starts none |

forge holds its own call to the `ci` program for whoever called forge, and only then, so a push a
person signs costs awaits nothing. Every other op's answer is its end.

## What a CI program uses

forge holds no run and no check. The program that does fills the role `ci`, whatever its name (this
suite's is `crates/app/forge-ci`), and needs four things of forge:

- **What happened**: at the end of each op forge calls that program with
  `forge_ci_contract::Op::Happened` and every event of the op but `Status` (`src/ci.rs`); a staged
  squash goes in a call of its own, since a refusal of it is about it alone. Its refusal undoes
  nothing of forge's, so no fault of it refuses a push, and is not lost: forge puts an `Errored`
  status of its own, `ci refused this commit:
  <why>`, on the commit it told of, and where the commit is a staged squash that waits for that
  program's word, which will not come now, takes the change out of the line with the same words,
  once it is the front. A program that called forge hears the refusal as the end of its own op.
- **What a commit holds**: `Folder { repo, at, into, path, page }`, the files right under a folder at a
  commit, each as text or why it is not; with `into`, as a merge of the two would leave them,
  `Unmerged` where both sides changed one and the two do not merge.
- **Whom a repository lets in**: `Admits { repo, account, right }`, whether forge would take a push
  (`Push`) or a change of its settings (`Settings`) from the account now, by what the op itself is
  held to: the access role's rule where a program fills that role, over the lists kept there and the
  owners forge answers for its keys (`access_role::judge_own`), and the policy ownership links
  the repository's row to.
- **What it found**: `Status`, one state per commit, context and reporter. `RequireStatus` names the
  reporter's account, so only that program's word counts.

forge ran CI itself once, so a repository may require a status of forge's own account, which reports
no check any more. It stands for whatever program fills the role `ci`: `StatusRequired` answers that
program's account, its word is the one a merge line takes, and a network that gives the role to
another program changes no repository. Where nothing fills the role, a change that needs such a
status leaves its merge line, saying so. `LetChecksGo { after, limit }` (any account's, a page a block,
sending itself the next; a program that takes the role sends it as it arrives) tells that program,
alone, of each staged squash that waits for its word and has none, so what a merge line already
waited for is checked, and puts the rest away: it deletes the runs and checks forge kept, lets go of
the blobs it held for them, and marks the statuses of forge's own account still `Pending` as
`Superseded`, so whoever waits on one hears it ended.

An update of forge brings forge-ci with it: forge's code names the role, so where nothing fills it a
release of forge waits for review (`crates/app/release/README.md`), and the pack's catalog lists forge-ci
among what forge needs, so the Updates view lands both at one block.

Review OIDs and anchors receive syntactic validation, not object reads in
consensus. Paths must be relative, lines positive, bodies nonblank, and anchors
distinct within a batch. Old-side comments require a base. Empty approve/request
verdicts are valid; a comment verdict needs body text or line comments. Clients
validate positions against the displayed endpoint bytes, stage one draft per
anchor, and preserve drafts on failed submission.

## The forge_* tools

forge answers the forge_* agent tools itself. Their tool files are `crates/app/forge/tools/*.toml`
(`forge::tool::FILES`, its `Program::TOOL_FILES`): they come with its code, so harness offers them
wherever forge runs, and each sends one of:

- `Query::Tool(ToolQuery)`: repos, log, tree, read, find, grep, changes, change, with the tool's
  own arguments (a branch, a tag, a full ref or a commit id as text; a bare name is a branch, and
  a tag where no branch has it; the head branch where it is omitted).
  `Reply::Tool { height, json }` is the JSON text the tool shows. A tool file made of queries
  alone runs off the block path, as a read. A page of find or grep ends where one question's reads
  do, perhaps with nothing found yet, `next` goes on from there, and a page of grep says in `more` from which
  path on nothing is searched yet. A page of repos also gives
  the two steps that set a computer up before `git clone` works there. An open change without a
  check that has files in `.forge/workflows`, at its head or its target's, says in `why_no_checks`
  whether the program in the role `ci` is on there (forge-ci's `Enrolled`) and which op starts them.
  It asks nothing whose answer would need forge, which cannot be asked while it answers a query.
- `Op::Tool(ToolOp)`: change_open, change_comment and change_close run as the op they make
  (`ChangeOpen`; `ReviewSubmit` with the verdict Comment pinned to the change's current head, its
  body on the whole change or, given a path and a line's own words, one comment at the line that
  reads so, refused where the file reads so nowhere or at several lines;
  `ChangeClose`) and are judged by that op's needs; commit builds its commit in forge (sources read
  from files, span edits, copies, a 3-way merge), creates a missing repository and pushes, needing
  a write of the repository. One that brings more than one run takes in is refused before any of it is
  read ("Bounds and refusals"). A copy whose path and own path are both `""` puts the whole branch back
  as it was at the commit it names, files made since gone. A branch named as a tag is refused with
  the `Receive` that makes the tag, and so is a commit that changes no file and merges nothing.
  Someone who may not push is refused before anything is built, and told that its owner may sign
  the same op, that `Access` says how to be let in, and how to suggest a change. Each answers
  `ToolSaid { json, number }`: the JSON text, and the number of the change it acted on, which
  forge_change_open's tool file asks forge's `Conversation` with for the change's conversation it
  binds the calling conversation to.

`forge_change` keeps change metadata and returns a page of reviews with `next`, each naming its
number on the change as `id`, counted from 1. `limit` chooses
the review page size on the first call; the continuation keeps it. Default review history is
bounded at 4096 serialized-JSON bytes beside the change metadata. A large review body continues
across calls: `body_offset` and `body_bytes` name the returned UTF-8 slice; append it to the
preceding partial review. Pass `next` as `cursor` with the same repo and number until null.
`whole: true` returns the requested review page without this boundary.

`forge_commit` refuses an unresolved merge atomically, pushing nothing. Its message starts with
a sentence, then one JSON object with a `conflicts` list, then one escaped plain line per
hunk or nontext conflict. Text hunks name their path and kind (`both-changed`, `add-add`), with
`base`, `target`, `change` as git unified-diff `{start,count}` ranges (an empty
side uses the preceding line, `0,0` before the first), of the original files but for the `base` of two
sides that have several ("What a squash was made from"). Nontext conflicts have only a path and
`reason` (`binary`, `mode`, `entry-kind`, `deleted`, `too-large`). A resolution in `files` can
still edit the transient marked merge.

## Bounds and refusals

**No question grows past what a network founded with the default limits lets a run spend, however
large the repository.** A run pays core for what it makes the node read. A piece of a blob, 1 MiB at
most, costs its opening and its bytes, 2,000,000 fuel for a full one (`decoded` in core's
`crates/kernel/runtime/src/price.rs`). A node whose core is older charges a short one as a full one,
and so does a block below protocol version `BytesDecoded`. The default is 2,000,000,000 a run
(`Limits::default` in core's `crates/kernel/abi`), so a run is sure of fewer than 1,000 objects.
Forge counts a piece as a full one wherever the question can go on from a cursor: its page then ends
in time on any node. What no later page can take up it counts by the bytes
(`ObjectStore::without_a_page`): the folders on the way to the first file of a diff's page, that file,
the count of the files after its first page (`ObjectStore::the_page_is_read`), and the merge of a folder
both sides changed. Counted as full, a merge over 750 folders would be
refused though a run holds it many times over. The rest of a diff's page counts what its first file took
as full again (`ObjectStore::a_page_follows`), since a node may have charged it so, unless that alone is
past the budget as full pieces. Three rules keep forge inside it:

- What a commit or a tag names is a row. `LINKS` holds a commit's tree, parents and committer time,
  or the object a tag names, by oid. `ObjectWriter::flush` writes it with the object, and `ObjectStore::link` reads it. Every walk of
  history and every peeled tag asks `link` (`gitcore::Objects::link`), so it costs rows and
  opens no object. A new walk asks `link` too, never `get`. The object stays the truth: a
  commit or a tag an earlier build stored has no row until the move `commits and tags linked`
  (`src/upgrade.rs`) comes to it, and is read itself until then. Nor does a row say that forge
  holds the object: a build without `LINKS` lets go of one and leaves its row, so a
  row is read only where `OBJECTS`, `PLACES` or `NAMED` says it does (`ObjectStore::linked`).
- What a question reads is counted as it reads it, on one budget however many objects it was asked
  of: `BUDGET` (`src/objects.rs`), three quarters of the default. A row and a piece count at core's
  prices, and with them the work forge makes of what it read, as its wasm was measured: each byte of
  an object and each entry unpacked from a pack, each byte of a tree whose changes are listed, each
  line a diff compares or shows and its search (`src/diffs.rs`), each entry a find and each line a
  grep answers (`src/tool/mod.rs`). A grep looks for all its patterns in one pass over a line
  (`text_reads::grep`), so its page costs what it read and not how many were asked. Work that grows
  with what was read and is not among these is added to them (`ObjectStore::worked`). A paged
  question ends its page there and goes on from its cursor; one with no page is refused as
  `capacity`. `Bounds` cannot hold this number: a founding fixes them, and core's price is not the
  founding's.
- A push counts at the same prices what each object and each ref costs to take, and ends its run
  (`Receive`) at half a second of a node's work (`MOST_A_RUN_OF_A_PUSH_SPENDS`), a third of `BUDGET`.
  A question holds nobody up, and everyone waits for the block a push's run stands in.
  An object costs what storing it writes (`OBJECT_STORED`: its blob put, its row,
  the stage it may wait in; a row more for the link of a commit or a tag) and its bytes: those its entry in the pack unpacks to (`BYTE_INFLATED`), those it is made of,
  which are hashed and handed over (`BYTE_MADE`, and `TREE_BYTE_MORE` for the ids a tree names), and
  those of the delta's base it is made from (`BASE_BYTE`). Every run reads the whole pack
  (`PACK_BYTE_READ`). For one of 16 MiB, the most git-remote-duck sends at once, that is a third of
  what a run may spend, so a much smaller share would go into reading it again.
  A ref (`REF_MOVED`) costs its rows, and what the programs told of it spend of
  the same frame's fuel: the one in the role `ci` reads the commit's workflows. Its walk back to the
  old head counts as a question's reads do. The numbers are forge's wasm as it was measured. A
  network that votes itself a larger run gets no larger ones from forge: a run of thousands of
  objects holds a block for seconds.
- A commit made by `Op::Tool` is one run, all of it or nothing, so what it brings is weighed before a
  byte is read (`src/one_run.rs`): the files' sizes, as files lists them, how many they are
  (`FILE_COMMITTED`) and the folders it writes anew (`FOLDER_COMMITTED`), at what forge's wasm was
  measured to spend. After that it is too late: a run that reads files waits past its block, whose
  receipt says that it began, and a run past its fuel ends with no word of its size. What a run may
  spend is asked of the program in the validators' role (valset's `Limits`), not taken from `BUDGET`: a
  constant would refuse on a network of larger limits, or of none, what goes in there. A commit gets
  three quarters of the fuel, and the memory a run may hold over `TIMES_HELD`. The objects go straight to
  `ObjectWriter`, so their bytes are hashed and put once, and the ref then moves as a `Push` with no
  pack moves it.

`Upload`'s `ls-refs` alone is not counted: git takes every ref in one answer, which costs a row a
ref and two more a tag.

`tests/default_limits.rs` counts what the largest questions, and each run of a first push, make a
node do, at core's prices.

The bounds of a read are `page_size`, `log_walk`, `tree_walk`, `diff_bytes`, `blob_bytes`,
and `record_bytes`. A founding chooses them in its `forge.params`, which the template writes from
`founding::forge_bounds()`. `log_walk` bounds the commits a DAG walk
reads, not those left out of it ("How a long history is read"). A log with no `exclude` walks only as
far as its page: the commits before its cursor, the page and one more, in the walk's own order. A log with `exclude` walks to where the two histories meet.
Either refuses past `log_walk` commits rather than inventing partial ancestry,
and each page repeats its walk. A push reads the objects its pack brings and
only the refs its commands name; moving an existing branch walks from the new
tip until it meets the old one, within `push_walk`. Whether one commit is an
ancestor of another (here, in a review's cover and in a squash's base) is walked from
the later one, breadth first, whatever dates the commits carry; the bound counts that
side. Beside each commit read there, one of the other's history is read, and the
answer is no once all that is left to walk lies in both. `tree_walk` bounds
object reads in tree/blob queries, in a page of a diff (not in its count of the files after it, which
ends where the question's fuel does) and in a `Folder` at one commit; a log has a derived read
budget (`3 * log_walk + 2`), and so have a compare and a `Folder` with `into`, which walk two
histories (`2 * log_walk + tree_walk`), and `Compares`, which walks many at once (twice that).
`diff_bytes` bounds aggregate object bytes read, including metadata; existing
`merge_cost` bounds the Myers edit distance searched per file (in a merge, each side's to the
base, and twice it between the sides): the common head and
tail are matched first and a one-sided middle (a file added, deleted or grown in one
place) is not searched. A file past it is searched once more in the parts between the lines
that each side holds just once, all parts together within the same cost, which finds edits
though not always the fewest. One past that too is answered `Oversize`, and the rest of its page
comes. `record_bytes` bounds each encoded change/review.

The size of a new file is limited apart from the founded bounds, so a running network sets it:
`SetFileLimit { bytes }`, sent by the validators' vote or an account holding forge's name
(programs `Names`), and a founding sets none. `Bounds.max_object_size` stays what reads and
packs may hold, so lowering the limit closes no stored file. Every object forge stores passes
`ObjectWriter::flush`, which asks the limit of each blob forge does not hold yet (`OBJECTS`,
`PLACES`): a push, a stage, a squash or a rebase that would store a larger one is refused
whole as `capacity`, naming the file's path in the commit that brings it, its size and the
limit. A run that brings the blob before any commit that names it, a `Stage`'s or a `Receive`'s, has
no path to read, so it names the blob and the git command that prints its path. A blob forge holds already is never asked:
its file reads, clones, and is pushed again, to another repository too.

A UI query failure is an ABI `Refusal { reason, sentence }`. Stable reasons
include `object_not_held`, `capacity`, `invalid_input`, `not_found`, `stale`, and
`unexpected_reply`. Operation failures use ABI `Refusal`, including `unauthorized`
and `wrong_state`; no record/emit survives a rejected operation. Malformed Borsh
requests and Git protocol failures use the ABI refusal path.

The kernel answers a blob the chain does not hold as `None`, and forge refuses a read of such an
object `object_not_held`, with **no retry or wait loop in a query**. A blob the chain holds and this
node lacks is the host's own error (`BlobUnavailable`), raised before forge gets a reply: `BlobStat`
raises it too, so forge neither tells that case apart nor refuses it by name.

## For another client

- Decode Borsh using these exact types. Carry opaque cursors and answering heights;
  show typed refusals and restart stale pages. Do not embed a Git pack parser.
- Provide virtual lists for all paged collections, an identity picker/display
  resolver for keys, and the existing Markdown surface for bodies/README.
- The host code/diff surface needs byte text, typed hunk lines, old/new gutters,
  line/range selection, unified/side-by-side modes, anchors, and lazy context from
  Blob. Retain endpoint IDs and each line's side through event callbacks.
- Compose the conversation/thread component over the change's conversation
  (`change_conversation`). A review's root is the notice whose group is `review <id> <repo> <n>`;
  replies post in its thread. Different anchors share a review root; include the
  anchor when composing a reply. Subscribe to forge and chat state: a chat reply does not
  change forge.
- `Compare` does not return a merge pack. A merge commit for `Merge` is the
  client's to build and publish; a squash is forge's own (`SquashMerge`).
- Keep pending drafts, viewed-file checks, unread heights/reply sequences and
  last-reviewed filtering in view state. Do not silently retarget draft anchors.

`forge-view` says who can edit a repository (its Settings) and a change (its details) through `policy-view`'s item, and what it
offers follows their policies. The program runs natively over `MemorySandbox` (forge and chat seated on a `MockChain`), which
is where `fixtures/` comes from.

## Link previews

`LinkPreviews { paths, page }` returns `LinkPreviews(PageResponse<(Vec<String>, Option<String>)>)`,
the link_previews contract every program shares (`store::labels`).
Each path is the decoded tail of a link addressed to this program. Paths are sorted and
deduplicated; an omitted limit returns one reference, and `next` resumes the same batch.
A missing or unsupported target returns no label. Labels are plain text for the current
reader, not content to copy into a post. Queries are available to anyone.
Forge accepts `[repo, number]` and `[repo, "change", number]` change paths and labels the title and current state,
`[repo, "change", number, seq]` for the message `seq` of the change's conversation, labelled by
its author and words, a program's own notice by its words alone, under the change's name
(`messaging_trait::linked_message_label`),
and the path a check's end is announced at, `[repo, "commit", commit, "check", context…]` (`check_path`),
labelled by its repository, short commit and context whether or not the check reported yet, so a wait on it reads.
A code link (`[repo, "blob", commit, path…, "L<a>-L<b>"]`) is labelled by its file's name and its lines.
A repository is labelled by its name, a commit by its repository and short id, and a ref by what it is and where,
held or not, since a wait may name one still to come: `tag v2 in bakery-site`, `branch main in bakery-site`,
`tags in bakery-site` for all of them. A reader with little room shows what stands before the first ` · ` alone,
so that part says which thing it is.

`LinkStandings { paths, page }` answers how the changes those same paths name stand, the
link_standings contract (`store::standings`): merged or closed, or open and waiting on whoever
moves next: its checks while it is in its merge line, else the first of its reviewers it still asks for
a review (the ones `ReviewRequests` lists it for), else its author. `describe` of the `resource` trait says which
change a change link names, and the message where it names one, so an agent runner finds the conversations bound
to it from a link.

`LinkPreview { path, lines }` returns `LinkPreview(Option<program::preview::Preview>)`: what a
reader shows of one link to this program when it previews it. A code link
(`[repo, "blob", commit, path…, "L<a>-L<b>"]`) gives its lines from `a`, at most `lines` of
them and none past `b`; any other path its label as `LinkPreviews` gives it; null
where forge holds nothing the link names.

## Found by a search over every program

Someone who looks for a thing seldom says which program keeps it, so a search over every program asks each the
same two questions (`store::found`). `LinksFound { text, page }` answers what is called so: repositories by their
names, archived ones too, and then changes by their numbers and titles, the newest first. The words of both stand in
`CALLED`, kept by the writes that name either (`src/finding.rs`, on `words::Index`); an upgrade puts what stood before in
it, and until that is done the question is refused `wrong_state`, since a part would pass for the whole.

`LinksInside { texts, limit }` answers what files say, which no index holds: it would weigh more than the files. It reads
the default branch of each repository through, the one written to last first, and takes about 1 MiB in all
(`src/inside.rs`). A repository is read whole or not at all, because a part of one, in the order of its paths, tells a
reader nothing about the rest. `unread` names those it did not read, for `forge_grep` to read a page at a time.

## Lines of a list

`LinkThings { paths, page }` (the contract `store::things`) answers a reader that keeps lines of what
forge has, as a sidebar does: the change each link leads into, its conversation's messages too, called
`<repo> · #<n> <title>` (`change_title` in the contract, which forge-view names its tabs by too), or
the repository, by its name, where the link leads to anything else in it. How a change stands is left
to `LinkPreviews`, so a line is not renamed as it merges. Of a repository or a change forge does not
have it says nothing.
