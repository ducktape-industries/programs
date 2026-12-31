# access

Two kinds of list: who may write under one key of a program, and who may read a whole program. **On most networks
neither is in force.** They count only while this program fills the network's `access` role, and a founding leaves
that role empty. Ask programs `"roles"` before you use anything here.

## Where it is not in force

There ownership alone says who may write, and everyone who may read the network reads every program. `set_list`,
`list`, `writers` and `judge` are refused and name ownership, while `lists` and `readers` still show what is
kept from an earlier time. What people ask for is then done elsewhere:

| asked | done with |
|---|---|
| let somebody change something, or say who may | ownership |
| keep something for a few to read | an encrypted place: a members-only room sealed in chat, a sealed folder of files |
| keep out whoever has no account here | valset's `QueryPolicy`, by the validators' vote |
| let only some read one program | this program, once the vote has given it the role |

`set_readers` isn't refused there, and it keeps nobody out either. So never tell somebody that a program is closed
to others before `roles` shows this one under `access`.

The validators' vote gives a program a role as it publishes it (programs). It counts for the whole network at once:
from then on every write has to pass the lists here and ownership's policies both. Say so to whoever asks for it,
and that one program for a few readers is seldom worth it where an encrypted place would do.

## Who may write a key, where it is in force

A key is a path of the program's own, such as files' `/home/ada/notes`. The nearest list decides: the key's own,
else that of the closest path above it, else what the program says for its owner, else anyone writes.

1. `{"writers": {"program": "ducktape-industries/files", "key": "/home/ada/notes/may.md"}}` answers who may write
   there, where the list that decides it stands, and whose key it is.
2. Its owner lets somebody in or takes them out with `set_list`, which leaves everyone else on it:

   ```json
   {"set_list": {"program": "ducktape-industries/files", "key": "/home/ada/notes", "to": {"amended": {"add": [{"account": 30}], "remove": []}}}}
   ```

   The list now stands at that key and covers all beneath it. For somebody else's key, approvals asks its owner.

## Who may read a program, where it is in force

1. Make an ownership policy that lists the readers, best a team (ownership's guide).
2. Ask the validators (valset's guide, `## Have the validators decide something`) for an op of the role `access`,
   `{"set_readers": {"program": "ducktape-industries/files", "policy": 12}}`. `null` opens it to everyone again.
3. `{"readable": {"reader": {"account": 30}}}` lists the programs that account may not read.

The nodes keep to it: whoever the policy leaves out gets no answer from that program. Blocks and transactions
hold every program's writes, so those go only to a reader every list lets in. What was read before stays read.

No link opens here.

# Inside access

What other programs and their screens ask, whichever program fills the role, is `crates/roles/access`: `SetList`
and `Move`, `Writers`, `Readable` and `JudgeOwn`. The rest is this program's own, `Set` and `Amend` among it, the two
halves of `SetList` as callers built before it send them.

A program that fills the role answers all of it. Every node asks `Readable` before it answers a read, and answers none
where it hears nothing, so one that keeps no list of readers says that everyone reads everything. What a key may read
is also part of what `programs` answers to it, and code on a computer keeps such answers by the rows they were read
from. So a program in this role implements the trait `followed`: without it no computer on the network can keep any.

Before every op it executes, the kernel asks the target program what the op needs (`Program::access`: a
`Need::write(key)` or `Need::delete(key)` per key) and, with any need, asks this program
`access::Ask::Check { program, actor, needs }`, which reaches `Program::kernel` and is no `Op`. A program keeps its
owners itself and answers a key's owner and default list from what it stores (`Program::resource`: `Resource {
owner, default }`); this one keeps only the lists set on keys (`LISTS`) and who reads each program (`READERS`).
[roles.md](../../../docs/roles.md) has each program's keys ("Who may write a key") and who asks for the readers
("Who may read a program").

A delete is also allowed to the owner of any key above it, and drops the lists at and below it. A write refused off a
list nobody goes by would mislead, which is why the ops and queries about writing are refused without the role: they
once told askers that anyone may write what only one account may.

Every program an op or query names, and each one a list or an actor names, is read as the id it runs under now (the
programs role's renames), so an id a rename moved away from reaches the same lists.

`Judge` judges any actor on another program's keys by the function `Check` runs (`src/judge.rs`), and drops nothing. A
program that must know whether an account may write a key of its own (forge `Admits`, harness `MayStart` and `BindFor`)
calls `access_role::judge_own`, which asks `JudgeOwn`: the same rule, over the lists here and what the program says of
itself in `kept`, whose each key is and the list that stands where nobody set one. It says so because `Judge` would ask
the key's program for its owner, and the kernel refuses to ask a program anything while it is answering a query on that
stack.
