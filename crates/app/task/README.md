# task

One row per piece of work. A task has a number, a title, a status, an owner and a requester, and NOW: the one line saying what is being done on it now. It links duck:// resources (a page, a file, a forge change, another task) by address alone, and every change to it lands as a step, so its steps read as how the work went. While a task is open, what happens on the resources it links (a change opened, pushed, reviewed, merged or closed, a check ending on its head or on the commit it merged as, a post in a linked resource's conversation) and every post in its own conversation lands as a step too, and every step but a post sends a notice that concerns each agent involved in the task (among its owner, its requester and its participants) except whoever made it. A post is its own message, in its own conversation or a linked one, so task sends no notice of it. A person involved is told of a status change alone, and reads every other step on the task itself. This stream is the one way a task's updates reach the agents involved in it. Its conversation is the conversations program's conversation at `task/<n>`: task never opens it, it answers the hooks conversations asks, and a finished task's conversation takes no more posts.

## Writing a task

A task is read by people, chiefly its requester, so whoever writes it writes for them. It holds decided work only; an idea still being discussed stays in its discussion.

- **NOW** says, in one or two plain sentences in the requester's language, what is being handled right now and what happens next. It carries no commit ids, change, run or check numbers, block heights or rule citations. If the requester has to ask where a task stands, its NOW was written wrong.
- **The brief** says what the task is for, as the requester would put it.
- **A note** is a step a person reads, so it is written as plainly as NOW. It does not repeat what a linked change already tells: an opened change, a push, a review, a merge or a check lands as a step by itself, and a reader shows it with what forge keeps for it (the change's description, the commit's message, the review's words).
- Detail between agents (heads, runs, checks, who waits on whom) goes in the task's conversation, not in NOW, the brief or a note.

## Params

`Params { first }`: the number the first task takes, read once, at the Set that adds task; a later Set keeps the numbering it has. Empty params number from 1; `first: 0` is refused.

## Rows

- `t/` n → `TaskRow { id, title, status, owner, requester, now, created, updated, finished, steps }`. `created`, `updated` and `finished` are `Stamp { by, height, time }`; `finished` is the first move into done or cancelled, cleared by a move out of them; `steps` counts the task's steps.
- `next` → the number the next task takes.
- `l/` (n, address): the addresses a task links. The linked side stores nothing.
- `la/` (n, address) → the `Stamp` of who linked it and when; a link kept before stamps were kept has none.
- `lk/` (n, address) → the kind the link is marked with, any short name (`Specification`, `Related chat`); a link with no mark has no row, and unlinking drops it.
- `s/` (n, seq) → `Step { task, seq, at, what }`, append-only: `Opened`, `Now`, `Status`, `Owner`, `Title`, `Linked`, `Unlinked`, `Note`, `Brief`, `Happened { link, happened }` (what happened on a linked address, or in the task's own conversation when `link` is none: `Opened`, `Pushed`, `Reviewed` (heard before a review's id was kept), `Merged`, `Closed`, `Checked`, `Said`, `Review` (a review by its id on the change, so a reader asks forge for its words)), `Kind { link, kind }` (the kind a link was marked with, empty once cleared).
- `r/` n → `BriefRow { text, at }`: the task's brief, what it is for.
- `p/` (n, account): the task's participants: its owner, its requester and everyone who changed it with an op. What task hears from forge and conversations makes no participant.
- `kc/` (repo, change, n), `kp/` (resource, n) and `kt/` (resource, seq, n) → address: the open tasks linking each change, each place and each message's thread. `kk/` (repo, commit, n) → address: the open tasks linking a change that merged as that commit, kept as the link is kept when forge's `Change` already answers it merged, and as forge tells the merge. Which one a link names is its owner's to say, asked once as the link is kept: forge's change link (`<repo>/<n>` or `<repo>/change/<n>`, on this network alone) for `duck://<network>/forge/…`, and conversations' `Linked` for any other: a message link through its program's link hook, naming the message's thread, or a link in conversations' own form. A room link names the room and a page link the page, through their programs' link hooks; a task link names nothing yet. A link no owner names stays in `l/` and is heard by none. Each place an open task's link names is sent to harness as `Covers { resource: task/<n>, place, covered: true }` as it is kept, and `covered: false` as it is dropped or the task finishes, so the conversation bound to `task/<n>` hears and posts there. Finishing a task drops its rows; reopening it keeps them again.
- `heard` → where `Hear` stopped in `l/`.
- `withdrawing` → where `WithdrawPostNotices` stopped in `s/`.
- `b/` (status, n): tasks by status. `bn/` (status, u32::MAX − n): each status's tasks newest first. `bc/` status → how many tasks `bn/` files under it, kept as a task opens and as its status moves. `filing` → where `FileByStatus` stopped in `t/`. `n/` (u32::MAX − n): tasks newest first, for the river. `i/` (account, n): the open tasks each account owns or asked for; an owner leaves it when another takes the task, unless it is also the requester, and both leave it while the task is done or cancelled.

## Its conversation

At init task sends conversations `Register` with two hooks, `Discussable` and `Label`, for kind `task` and id `<n>`, and `RegisterHearing` with the `Hearing` hook (`Hear`'s first page sends it again, for a running network):

- `Discussable` answers anyone reads it, and posting `Anyone` while the task is open, `Closed` once it is done or cancelled. That status is the one owner of whether the conversation is closed; task registers no `MayPost`.
- `Label` answers the task's title and the path `[n]`.
- `Hearing` answers the task's owner hearing its whole conversation (`Level::All`), unless the owner chose otherwise there; none where there is no such task. With threads off (`SetThreads`), a task's conversation is one discussion, and harness's turn rule (harness README) hands a person's untagged post there to the last agent that wrote there unless it cut the place to `Mentions` or `Off`, else to the agent bound there, else to the owner; with threads on, its top level is a room where the agent bound there answers first, then a listener (the one that answered there last, else the first to listen), then the last agent that wrote there, then the owner.

`Create` and `Open` send `Follow` for the owner and the requester, and `Assign` for the new owner. A move into or out of done or cancelled, and a rename, send `Retell` so conversations reads the task again. A move into done or cancelled from an open status also sends harness `CloseBound { resource: task/<n> }`, which closes every agent conversation bound to the task's conversation or a thread in it; harness refusing it refuses the move. `Hand { task, owner, conversation }` sets the owner as `Assign` does and sends harness `BindFor { account, thread: conversation, place: task/<n> }`, with the account that sent `Hand` as `account`, so the conversation that works on the task hears its conversation from the same update. harness judges that account as `Bind` judges its own sender, and its refusal refuses the update; task keeps nothing of the binding, which is harness's alone.

## Where it sits in the workspace

A task opened with `OpenUnder` sits in the workspace under the resource it was made in. `parent` is that resource's address as the workspace files it: its duck:// path on this network without `duck://` and the network (`chat/<room>`, `@ducktape-industries/pages/<id>`, `@ducktape-industries/task/<n>`). Before writing anything, task asks its env for the program filling the hierarchy role (`hierarchy::ROLE`) and refuses the open when none does. With the task written, it sends that program `File` with the task's own address (its id from `ctx.env().program`, then `/<n>`) last under the entry `parent`, as its own message and as its own account, as it sends conversations and harness theirs. The workspace lets every account of this network file, and task files only the task it just made, so it files nothing its opener could not. The workspace's refusal (a parent not in its one spelling) refuses the whole open, so a task never opens without the place it was asked for. task keeps nothing of it: where a task sits is the workspace's, which moves it with its parent and keeps it under a parent filed nowhere yet. `Create` and `Open` file nothing.

## Who it relates to

task tells attribution who each task relates to, as object kind `task` and id its number at
revision its step count: the owner as `Assignment` and the requester as the defined reason
`requester` (`task::REQUESTER`) while the task is open, and neither once it is done or cancelled.
Open, Assign and a Status change into or out of finished report it, so each reaches that
account's `ChangesTo` and `LiveTo`, the app's one notify stream. `Index { limit }` reports, from
where the last call stopped, up to limit open tasks (todo, then active, then waiting) with an owner
or requester that attribution holds nothing for, as one `AttributeBatch` whose actor is the task
program itself: a relation that already held before task reported it is no account's act, so the
stream does not read it as new. It writes no step and wakes no one, returns true once the walk has
passed every open task, and the next call starts a new walk, which reports only what is still unheld.

## What it hears

At init, and on the first page of `Hear`, task sends forge `Watch` (delivered as `Forged`) and conversations `WatchPosts` (delivered as `Posted`). A forge event on a change goes to the open tasks in `kc/` under it. A check that ends goes to those under the repo's changes whose source head, as forge's `Change` answers it, is the checked commit, and to those in `kk/` under the checked commit, each task once; a pending or superseded check is no step. So a task hears its changes' push checks after they merge, and a release cut as a change into main once it links that change. A post goes to the open tasks in `kp/` under its resource and, in a thread, to those in `kt/` under its resource and the thread's first seq; a post in `task/<n>` goes to task n with `link` none. Each gets one `Happened` step, stamped with who acted (the forge event's actor, the post's author). Notices are not steps, so the notices task posts never come back as steps. Edits, deletes and reactions are not steps.

Every write to a task (an op or a heard event) sends conversations `Notify` at `task/<n>` concerning each agent involved in it, and each person involved too when the write changes its status: its owner first, then its requester, then its participants (`p/`), each once, with identity's `Profile` saying which are agents (a program account), leaving out whoever made the write. A heard post is the one step that sends none: the post is its own message, in `task/<n>` or in the place the task links, so task keeps its step and writes nothing beside it. A status change is sent while the task's conversation takes posts: the one that finishes a task before the Retell that closes its conversation, the one that reopens it after the Retell that opens it again. Nothing else on a finished task is sent, nor a write that leaves no one. conversations relates each account the notice concerns in attribution, which a person reads in their notify stream. That relation passes no turn: harness passes a notice's turn only to an agent its text tags, and a task's notice carries no text and tags no one, so it wakes no agent but one whose message wait is on `task/<n>`.

## Its view's notifier

The task view (`crates/app/task-view`) carries a notifier that answers the sidebar's `notify.titles`: each item asked that names a task (`<n>`) is told as the task's pane titles its tab, its status mark then `T-<n> · <title>`, read once when asked and again only when a block of task writes that task's row (`tables::TASKS`, which task exports for this), or every asked task when the node link was reopened. An item naming no task, or a task task does not hold, is not told. With no ask open it reads nothing.

Asked by the host (`host.items`), the view names a route's item as its task's number (`words::item_of`), the path task's conversations label names: a task, its conversation's messages and a notice about it are one sidebar row. A route that names no task names no item: the view answers an empty item, and the app files no sidebar row for it. The notifier answers the sidebar's `notify.items_of` with the same function, with no pane open.

## Its view's opened task

The opened task's title row (title, status, the fold of its preamble, open separately) stays at the top. Under it the preamble folds whole from that row, and the choice is kept across tasks: who and when, its people, its brief and NOW, and its links, which fold again on their own inside it. A preamble taller than its share of the page scrolls itself. The conversation is an ordinary filled frame under the preamble, so it opens on its newest message, follows new ones, keeps the reader's place and offers its own way back to the latest, as a chat room does. A route that names a message of the task's conversation (`<n>/<seq>`) opens the conversation on that message: the view names the seq in the frame's link until the frame tells `conversations.landed`.

## What its view reads again

The task view reads each list once when it opens and then only what a block of task writes, from the keys `tables` names (`TASKS`, `COUNTS`, `BRIEFS`, `LINKS`, `LINK_KINDS`, `STEPS`, `PARTICIPANTS`): each task row written is read by `Numbered` and put in place in each open section; the counts only when `COUNTS` is written; the open task's head, brief and steps only when their row names that task; each of its links a block wrote (`LINKS`, `LINK_KINDS`) read alone by `KindedLinksOf` and put in place; and its participants from the `PARTICIPANTS` keys alone, since a participant is never taken out. A reopened node link reads everything again.

## Who may call each op

Anyone may call every op on any task except `Forged` (forge only), `Posted` (conversations only), checked by the sending program, and `SetThreads`, task's own setting, which only the validators' vote or an account holding task's name (programs `Owner`) sends.

- `Create { title, owner, requester, now, links }`: `Open` with an empty brief.
- `Open { title, owner, requester, now, links, brief }`: anyone. A blank title, or a link that is not a duck:// address naming something, is refused. Returns the task's number. It files nothing in the workspace.
- `OpenUnder { title, owner, requester, now, links, brief, parent }`: anyone. `Open`, and the task filed under `parent` in the workspace (Where it sits in the workspace, above). A network filling no hierarchy role, or a filing the workspace refuses, refuses the whole open.
- `SetBrief { task, brief }`: anyone; a step; unchanged writes nothing, empty removes the brief.
- `Forged(Watched)`: forge only. `Posted(Posted)`: conversations only.
- `Hear { limit }`: anyone. On its first page registers the hearing hook and subscribes as init does, then keeps up to `limit` more `l/` rows of open tasks in `kc/`, `kp/` and `kt/` from where the last call stopped, writing only what `l/` holds; returns whether it reached the end. A Set that adds the event stream to a running network is followed by `Hear` until it answers true.
- `WithdrawPostNotices { limit }`: anyone. Task once sent a notice for each post it heard; a post is its own message, so those notices go. Reads up to `limit` more `s/` rows from where the last call stopped and, for each step that records a post, sends conversations `Delete` for its notice (`task-<n>-step-<seq>`) where one still stands at `task/<n>`; it touches no other notice and writes no step. Returns whether it reached the end, and the call after that starts a new walk. A Set that stops the notice of a post on a running network is followed by `WithdrawPostNotices` until it answers true.
- `SetNow { task, now }`, `SetStatus { task, status }`, `Assign { task, owner }`: anyone. Unchanged writes nothing.
- `Hand { task, owner, conversation }`: an account whom harness lets bind that conversation (its agent, or whom its lists admit, such as its manager). Refused for a finished task.
- `Retitle { task, title }`: anyone; a blank title is refused.
- `Link { task, link }`, `Unlink { task, link }`: anyone. Linking one already linked, or unlinking one not linked, writes nothing. An open task's link is named by its owner as it is kept or dropped.
- `Note { task, text }`: anyone; a blank note is refused.
- `FileByStatus { limit }`: anyone. Files up to `limit` more `t/` rows, from where the last call stopped, in `bn/` and `bc/` under the task's status, skipping one filed already, so a status moved before the walk reaches a task is counted once; returns whether it reached the end, and the call after that starts a new walk. A Set that adds `bn/` and `bc/` to a running network is followed by `FileByStatus` until it answers true.
- `SetThreads { on }`: only the validators' vote or an account holding task's name. Sends conversations `Switch { Threads, on }` as task, and task keeps nothing of it: conversations holds the switch. Off, a reply in a thread at `task/<n>` is refused and the app offers none; threads already there stay readable. Threads are on until it is sent.
- `SetLinkKind { task, link, kind }`: anyone. Links the address first when it is not linked (a `Linked` step), then marks it with the trimmed kind, a blank kind clearing the mark; each change is a `Kind` step and unchanged writes nothing. A link that is not a duck:// address naming something is refused.

## Queries

Answered for anyone, each bounded by its page: `Task { task }`, `Tasks { status, page }`, `Links { task, page }`, `Steps { task, page }` (oldest first), `NewestSteps { task, page }` (newest first, read without the older ones), `River { page }` (newest first), `Lines { page }` (what a ranker reads, in rank's item shape: id, title, status, and the NOW as `note`), `LinkPreviews` (a link `[n]` reads as the task's title), `Involved { account, page }` (the open tasks an account owns or asked for), `Brief { task }`, `LinkStamps { task, page }` (each link with its Stamp or none), `Participants { task, page }`, `LinkKinds { task, page }` (the marked links with their kinds, in address order), `NewestInStatus { status, page }` (one status's tasks, newest first), `Numbered { tasks, page }` (the tasks of the numbers given, in their order, a page at a time; a number with no task is left out), `KindedLinksOf { task, links, page }` (of the links given, the ones the task holds, in the order asked, each with its kind), `Counts` (how many tasks each status holds, every status in order, zero included), `KindedLinks { task, page }` (every link with its kind, or none for a link marked with none, in address order). `Discussable` and `Label` are conversations' hooks.
