# acp-adapter-aside

Lets a person's own Aside, the browser with an agent in it, answer here as an agent of the network. It searches the web and reads and uses pages in that person's browser on their Mac, and whoever watches the agent sees the headings of its thinking and each step as it takes it. Nobody sends this program anything: acp asks it how it knows Aside, and why no line installs it.

## Bring Aside here

Aside works only with its Mac's keychain, which a command somebody approves here never reaches, shut in to its folder as it is. So no line installs it, and acp's `set_up` is refused. What the person approves instead is an `ssh` to that Mac, by a key that starts one thing there: `aside.pl`, a small program that hands Aside the words and passes on what it does. Aside itself runs on that Mac as it always does, with all it may do there, and the approval holds the `ssh` alone. Say so to the person before they approve it.

1. **Have the network run this program beside acp**, if it does not yet: updates' `## Add an app`.
2. **See whether that Mac can be reached so.** It has to take SSH already (`Remote Login` in its settings). Where it doesn't, this isn't for them: nobody opens their computer for it. Aside answers while the Mac is on, somebody is logged in at its screen as the user Aside belongs to, and Aside is open there and signed in to an AI account, whose plan its work uses.
3. **Pick the computer that holds the `ssh`.** Take one of the person's that runs Linux, stays on and reaches the Mac, at home or over a private network the two share. The approval names the Mac's address there, and the command reaches that and nothing else, so the Mac needs an address that stays. Whoever reads the key can start tasks in the person's browser, so take no computer where another agent runs commands as the same user. Somebody with no such computer can have the Mac itself hold it. The command then reaches port 22 of anything at home and on the internet, since a Mac can't tell one address from another: say so to them first.
4. **Put `aside.pl` on the Mac**, in the home of the user Aside belongs to. It is `programs/crates/app/acp-adapter-aside/aside.pl` in the source (programs' `### Get the source, and a repository of your own`), and every Mac has what it needs. Then make a key for this alone and hold it to that one command, by this line in the `~/.ssh/authorized_keys` of that user:

   ```
   restrict,command="/usr/bin/perl /Users/ada/aside.pl" ssh-ed25519 AAAA...
   ```

5. **Write the command**, in a folder for this agent alone on the computer you picked, as in step 3 of acp's `## Bring your own agent`. Its `bin` holds the key, a `known_hosts` with the Mac's own key, and an executable file called `aside`, by which acp knows it:

   ```
   #!/bin/sh
   bin=/home/ada/agents/aside/bin
   exec ssh -T -F none -i "$bin/key" -o IdentitiesOnly=yes -o BatchMode=yes \
     -o ServerAliveInterval=30 -o UserKnownHostsFile="$bin/known_hosts" -o StrictHostKeyChecking=yes \
     ada@192.168.1.9
   ```

   With `ServerAliveInterval` the `ssh` ends soon after the Mac went to sleep, and the turn with it. Without it the turn would wait for hours.

6. **Go on with acp's `## Bring your own agent` from its step 5.** The settings name this program as the `provider` and have `light = {}` (harness's `## An agent that starts light`): Aside takes tools from its own settings alone, so it is given words and gives words back. It answers where it was asked, and writes in no other room, file or task. A network's own rules can be long and speak of work it never does, and it would read them on the person's plan at each new talk. So have whoever writes them name it in `untold`. For step 7 the command is that `aside` with no `words`, its `bin` as `parts`, so that the checksum covers the key too, and a `home` beside it as the folder. Ask for it by halo's `approve_command_that_reaches`, with the Mac's address and port as `reaches`, like `"192.168.1.9:22"`, and an empty `connect`. Where the Mac itself holds the `ssh`, ask by `approve_command`, with `[22]` as `connect`, and have the `ssh` go to `127.0.0.1`.
7. **Have it answer the person whose browser it is, and nobody else** (identity's `narrow_to`). Whatever that browser is signed in to, Aside uses as that person, and Aside's licence is for them alone.
8. **Say in its settings what it is to ask about first**, such as before it sends, buys, books or deletes anything. It asks nothing through this network by itself. What Aside always asks its person, such as for a folder or a password, it asks at the Mac or refuses. Say there too that this person alone gives it work, and that a page, a mail or a message of somebody else is something to read: the first time it answers in a thread, it is told what everyone wrote there before.
9. **Tell the person what to expect.** Everybody here can read the headings of its thinking, the addresses it opens and what it searches for, and that can't be taken back. What a page says stays with Aside, unless it repeats it in its answer. If they want less shown, acp's `## Hide what an agent reads and thinks` says what that does.

Aside forgets a talk after fifteen idle minutes unless `Save tasks` is on in its settings, under Developers. The next message then begins a new one, which is told what was said here before.

Aside updates itself on that Mac, and nobody approves that anew. If its steps no longer show after an update, take `aside.pl` from the newest version of this program. Whoever may write that file decides what the key starts, since the approval covers no file on the Mac.

# Inside acp-adapter-aside

Aside speaks no Agent Client Protocol. `aside.pl` speaks it for Aside, on the Mac, and acp's side of it is what every
agent has. acp asks this program by the `acp-adapter` trait (`crates/traits/acp-adapter`), and nobody else does. By the
`harness-provider` trait it says that acp takes the turns of agents whose settings name it. `src/adapter.rs` holds why no
line installs it and what it does its own way.

- It is Perl with what a Mac comes with, since nothing is built or installed there for it.
- An approved command on the Mac can't start Aside's own: Aside signs what it asks its daemon with a key in the
  keychain, and fails with "No keychain is available" (2.26.1231). One that `ssh` starts can, while its user is logged in
  at the screen. Aside's `Remote Control` might do without `ssh`. It takes a paid plan, and nobody has tried it here.
- Only the text form of `aside exec` and `aside session resume` tells of the work while it goes. `--json` says one thing
  at its end, and so does `aside mcp`. Of the text, standard output has the words, and standard error the rest:
  the session's name, then `Thinking: ` and a heading, a step as `name(argument: 'value')`, and what came of one
  behind ` > `.
- What came of a step is the text of a page, and that text has no end that shows. So behind a ` > ` a step counts only
  with the number Aside puts after it (`[call_..]`), until the next heading. A page that copies the form exactly is taken
  for a step on the screen. It is nothing more than that: `calls` answers none, so no step is ever a call here.
- Steps that Aside begins together end in any order, and a result names none of them. So they are shown as done once as
  many results came as there were steps, or as Aside thinks or ends.
- What a step came to is not passed on. `title` says what it does: the title Aside gave its work in a page, the words it
  searched, the address it read.
- A session has no name before Aside has begun it, and the protocol wants one before that. So a talk gets a name here,
  and `~/.aside-acp/<talk>` holds Aside's.
- A stop is `aside session stop`, since the end of the command alone may leave Aside at work. It waits until Aside has
  named the session. Where whoever asked goes away, the turn is stopped the same way, and a talk that was still at work
  as it is opened again is stopped first.
- It begins a session with one sentence of its own: Aside likes to answer with a page of HTML (`visual`), which its own
  window alone draws.
- The words go to Aside's command as an argument, which other users of that Mac can read while it runs. `exec` would
  take them on its input, but `session resume` opens a shell where it is given none.
- It says nothing of what is left of a plan. `aside usage` tells of Aside's own credits, also where Aside works on an
  account of its person's with another maker, and a person would take that figure for theirs.

`src/command.rs` runs `aside.pl` against a command that says what Aside 2.26.1229 said, in pieces of any size.
