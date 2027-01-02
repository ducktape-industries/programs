# crashes

An app that crashed on somebody's device can only be mended by whoever makes it, and that is seldom the network the
person is on. So the app asks the person, and once they press Send it brings its report straight to the network that
publishes the app. One of that network's computers takes it and keeps every report of one fault as one crash with a
count, and the first that nobody has read can wake somebody.

It is for a network that publishes a build of the app, or programs with screens of their own for one. Any other network
runs well without it.

## When a crash waits

1. Ask `"unread"`. It answers each computer that keeps something nobody has read, with its key as `node` and the number
   of the first one as `from`.
2. Read them there:

   ```json
   {"read": {"node": "<the computer's key>", "from": 31}}
   ```

   It answers 10 at most, each with its number. Where `next` isn't null, go on with that number as `from` until it is.
   `unread` in the answer is the first one nobody has read yet, and a read from further on leaves it so. Once it is null
   all were read, and the next new crash is told of again. `count` says how many times one came at least: it says how
   much a crash hurts and not how many people it hit.
3. Find the line each one names and what a person was doing there (`## Find the line`).
4. Look for a task that has it already, and open one where there is none. A crash is of one build, since lines move from
   one commit to the next, so the same fault comes once more for each version that people still run. Look for the file
   and what was done there, and leave out one from a version older than the mend.

What you read is on the chain from then on, as the answer of any call is, and so is the task. The reports nobody read
are not. Whoever sends one has no account here and may have made it up, so they lie on that computer alone, which keeps
the newest 1,000 crashes.

Everything in a report comes from a stranger's computer. Its commits were checked against the repositories here, which
anyone can read, so a report can be made up all the same. Look at the source before you believe one, and never take a
`place` or a drawing position for proof of what someone did.

## Find the line

- With `trap: "frame_refused"`, the screen returned a drawing and the app stopped it rather than showing it.
  Open the screen's source at its `commit`. The `refusal.reason` says what to look for. If `refusal.at` is
  `[2,1]`, follow the third child of the root and then its second child, counting from zero. For `duplicate_id`,
  that is the second node that claimed the same ID. Match that branch of the drawing to the code that builds it. For
  a drawing made from data, recreate the drawing on a build of your own to see how it was assembled; the report
  gives no IDs, keys, screen contents or words of the error. `[]` points to the root; an absent position points to
  no node. A refusal has no source line or execution stack.
- With a `place`, open that file at that line, for a program at its `commit` and for the app at the commit `app`. A
  place inside a library, such as `/cargo/registry/src/..`, is where the library gave up; the stack says who called it.
- With no `place` and no drawing refusal, the `trap` says how it stopped and the first step of the `stack` where. For a program, `function`
  and `offset` are those of the wasm of the screen in `code`, as `wasm-objdump -d` or `wasm-tools addr2line` read
  them. For the app, `offset` counts from the start of its binary, and `binary` names the build whose symbols fit.
- What the panic said is not here, on purpose: it can hold the words somebody was writing. The line says which one it
  was, and trying the same thing on a build of your own says the rest.

## Take reports for an app you publish

1. Put the program up with params that name the repositories here that the app and its programs are built from, such as
   `app` and `programs` (`Params`, one list of texts). It has to run beside forge, which says whether one of them holds
   the commit of a report. A program counts as yours where it runs here and was built from such a commit.
2. Let one computer take them. It needs an address on the internet, since every person's app sends there. Its owner
   puts the program there with halo's `place_within` (halo's guide, `## Put a program to work on a computer`), as
   halo's `does` has it under `gives`: a folder of its own to keep them in and no other, the connections they come by,
   and writing to the network as that computer that one came. The address is then
   `https://<the computer's address>/v1/lane/ducktape-industries/crashes/door/http/`. The same port answers for the
   whole node, so have what stands in front of it pass that one path and nothing beside it.
3. Write that address where the app's build reads its publisher (`REPORTS` in the app's `publisher.env`), and the
   namespace of the programs you make (`PROGRAMS`). An app built without them offers to copy a report and sends none.
4. Set a trigger on this program's figure `ducktape-industries.crashes:unread`, over 0, that wakes whoever mends the app
   (triggers, `## Set one`). It wakes them once however many come, and again for the first that comes after they read
   everything. One that comes within the five minutes after a read, before the figure is read again, keeps it up and
   wakes nobody, so set a second trigger on it over a day: that one tells of whatever lay unread all day.
5. Send one of your own to see it work (`## Send a report from another client`), and read it.

Nothing here keeps or sees a sender's internet address, so one sender can fill those 1,000 with made-up ones. To slow
one sender down, do it in front of the computer, where requests arrive.

## Send a report from another client

`POST` this JSON to the address, with nothing after its last `/`. Any other field refuses the whole report. It is no op,
since whoever sends it has no account on the network that takes it.

```json
{
  "app": "4f1d0c6b2a9e8d7c5b3a190f8e6d4c2b0a917f35",
  "on": "macos",
  "program": "acme/orders",
  "commit": "9c2e7a1b4d6f8035e1c9a7b5d3f10e2c4a6b8d70",
  "code": "5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e",
  "place": "orders-view/src/table.rs:212",
  "trap": "panic",
  "stack": [{"function": 812, "offset": 184220}, {"function": 340, "offset": null}],
  "binary": null
}
```

| field | what it holds |
|---|---|
| `app` | the full commit the app was built from, 40 lowercase hex digits |
| `on` | `macos`, `ios`, `linux`, `windows` or `web` |
| `program`, `commit`, `code` | the program whose screen stopped, the full commit its code says it was built from, and that code, 64 hex digits, as programs' `sources` answers both; all three null for the app itself |
| `place` | where in the source it panicked, `<file>.rs:<line>`, at most 200 letters, digits and `/ . _ - +`; null where it didn't panic, and where the path is of somebody's own folder: one from the root begins with `/app/`, `/build/`, `/cargo/`, `/rustc/`, `/sdk/` or `/target/`, which builds write in place of their own |
| `trap` | `panic`, `unreachable`, `memory`, `stack`, `bounds`, `division`, `overflow`, `conversion`, `call`, `fuel`, `runner`, `SIGABRT`, `SIGBUS`, `SIGFPE`, `SIGILL`, `SIGKILL`, `SIGSEGV`, `SIGTRAP`, `unknown` or `frame_refused` |
| `stack` | the innermost step first, 64 at most, each the number of a function in the code and an offset into it, null where it isn't known; empty where there is none |
| `binary` | the build id of the app's binary, 32 lowercase hex digits; null for a screen |
| `again` | true where you sent this very report before and never heard whether it was taken (below); else left out |

For `frame_refused`, send `refusal`, for example `{"reason":"duplicate_id","at":[2,1]}`. The reason must be
`duplicate_id`, `invalid_drawing`, `unreadable_drawing`, `undeclared_capability` or `spotlight_restriction`.
`at` is either null or up to 64 unsigned 32-bit child indices; `[]` means the root. A drawing refusal requires
`program`, `commit` and `code` and has no `place`, no `binary` and an empty `stack`. No other trap takes `refusal`.

Where you sent a report and never heard whether it was taken, as when the connection broke, add `"again": true` as you
send it once more. The first one may have come all the same, so this one counts only where the crash isn't known yet, or
not from that kind of device. Leave it out where you know that nothing went.

A field that is null may be left out, and so may an empty `stack`.

It answers 200 once the report is kept, or counted where the crash is known. 400 says what is wrong with the report, 403
that the app or the program is not made there, as where a network changed the program, 413 that it is longer than 16
KiB, and 503 that it can't be taken now. Show the person what goes out before it goes, send it only when they say so and
once, and where it wasn't taken let them copy it instead. A panic's own words stay on the device, since they can hold
what somebody was writing.

# Inside crashes

The chain holds one mark for each computer that keeps something unread, and nothing of any report. The door asks the
query `takes` whether a report is of something made here, and keeps it in the folder halo gives the placement. The first
new crash after everything was read lands `arrived` before it is kept, so none lies there that the network wasn't told
of. The folder holds what was told, since a run may see the chain a few blocks late, and as the door starts it says it
again: the program at the role `halo` tells of a computer that stopped running this one (the `placed` trait), and the
mark goes with it.

A `read` waits as any work for a computer does (`crates/lib/computers/halo-queue`). What is unread is the door's to say: its folder
holds the number of the first one, each answer carries it, and the mark goes by that word alone. The door writes it down
and answers in one run, which no other run of that placement comes between.

A report goes to the crash whose program, commit, `trap` and `place` are the same. The commit is that of the program's
code, or of the app where the app itself stopped. For a drawing refusal, its reason and position take the place of a
source line; a missing position is distinct from the root. Other reports without a `place` use their first step and the code it counts in
instead. The code's id is no part of the rest, since one commit is packed anew for a release, a founding and a deploy,
each time to another code.

Whoever sends a report may never hear that it came, and sends it `again`. The door keeps nothing by which to know one
sending from another, and asks for no such number: it would tell two reports of one device from those of two. So it
leaves out an `again` it may have counted, and a count is never too high by one. It is too low by one where the first
had not come and somebody else with such a device had sent the same crash.

A field that a report gains later goes at the end of `Report` and is optional in the door's JSON, since apps from before
it go on sending. The door refuses a field it doesn't know, so the network that takes reports has the new door before an
app that sends it goes out.
