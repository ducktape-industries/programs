# task

One row per piece of work. A task has a number, a title, a status, an owner and a requester, and NOW: the one line saying what is being done on it now. It links duck:// resources (a page, a file, a forge change, another task) by address alone, and every change to it lands as a step, so its steps read as how the work went. Its conversation is the conversations program's conversation at `task/<n>`: task never opens it, it answers the hooks conversations asks, and a finished task's conversation takes no more posts.

## Params

`Params { first }`: the number the first task takes, read once, at the Set that adds task; a later Set keeps the numbering it has. Empty params number from 1; `first: 0` is refused.

## Rows

- `t/` n → `TaskRow { id, title, status, owner, requester, now, created, updated, finished, steps }`. `created`, `updated` and `finished` are `Stamp { by, height, time }`; `finished` is the first move into done or cancelled, cleared by a move out of them; `steps` counts the task's steps.
- `next` → the number the next task takes.
- `l/` (n, address): the duck:// addresses a task links. The linked side stores nothing.
- `s/` (n, seq) → `Step { task, seq, at, what }`, append-only: `Opened`, `Now`, `Status`, `Owner`, `Title`, `Linked`, `Unlinked`, `Note`.
- `b/` (status, n): tasks by status. `n/` (u32::MAX − n): tasks newest first, for the river. `i/` (account, n): the open tasks each account owns or asked for; an owner leaves it when another takes the task, unless it is also the requester, and both leave it while the task is done or cancelled.

## Its conversation

At every Set task sends conversations `Register` with two hooks, `Discussable` and `Label`, for kind `task` and id `<n>`:

- `Discussable` answers anyone reads it, and posting `Anyone` while the task is open, `Closed` once it is done or cancelled. That status is the one owner of whether the conversation is closed; task registers no `MayPost`.
- `Label` answers the task's title and the path `[n]`.

`Create` sends `Follow` for the owner and the requester, and `Assign` for the new owner. A move into or out of done or cancelled, and a rename, send `Retell` so conversations reads the task again. A move into done or cancelled from an open status also sends harness `CloseBound { resource: task/<n> }`, which closes every agent conversation bound to the task's conversation or a thread in it; harness refusing it refuses the move.

## Who may call each op

Anyone may call every op, on any task (no check in the code reads the sender beyond stamping it).

- `Create { title, owner, requester, now, links }`: anyone. A blank title, or a link that is not a duck:// address naming something, is refused. Returns the task's number.
- `SetNow { task, now }`, `SetStatus { task, status }`, `Assign { task, owner }`: anyone. Unchanged writes nothing.
- `Retitle { task, title }`: anyone; a blank title is refused.
- `Link { task, link }`, `Unlink { task, link }`: anyone. Linking one already linked, or unlinking one not linked, writes nothing.
- `Note { task, text }`: anyone; a blank note is refused.

## Queries

Answered for anyone, each bounded by its page: `Task { task }`, `Tasks { status, page }`, `Links { task, page }`, `Steps { task, page }` (oldest first), `NewestSteps { task, page }` (newest first, read without the older ones), `River { page }` (newest first), `Lines { page }` (what a ranker reads, in rank's item shape: id, title, status, and the NOW as `note`), `LinkPreviews` (a link `[n]` reads as the task's title), `Involved { account, page }` (the open tasks an account owns or asked for, which its sidebar lists). `Discussable` and `Label` are conversations' hooks.
