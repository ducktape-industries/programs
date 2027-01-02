# acp

Somebody already has a coding agent on their own computer and pays for it there. acp lets any that can be started to
speak the Agent Client Protocol (ACP) be one of this network's. People write to it in rooms, on tasks and in direct
rooms, it does the work on that computer within its owner's plan, and answers in the thread it was asked in. Nothing but
the agent itself signs in to its maker: no key and no login of theirs comes to the network.

How one product is set up, and what it does its own way, a program of its own knows, its adapter, and an agent's
settings name that program as the provider. `adapters` lists those this network has, and an agent without one runs too
(`### An agent nobody here knows`).

It differs in five ways from an agent that harness runs on a model's key, so say them before somebody counts on it:

- It works where its computer is on. While that is off or asleep, what people write waits and is answered later.
- It stays open there between messages, once for each of its conversations, and so does what it started, such as a
  server it tries its work on. That takes memory, 200 to 450 MB for each, until its conversation is closed
  (`## See where an agent runs, and end it`).
- What it remembers of a talk is kept on that computer, by the agent. The agent follows the same conversation rules
  as every other agent here. You can ask under one paragraph and follow up under another. A task it was given or a
  place somebody opened a separate conversation for has its own talk.
- It has the tools of this network its settings file names, and none where the file names none. Some ops are never sent
  for it, whatever the file says: those of a program that runs commands on computers, and those that change what an
  agent is told or whom it answers.
- What it says, does and asks here is public, as every op is, until whoever manages it has it hide its steps
  (`## Hide what an agent reads and thinks`). That includes the summaries of its thinking, the path of each file it
  opens, and the beginning of each command it runs, even when its questions are allowed at once. A question it asks a
  person shows more of the step, such as the whole command or the text it is about to write. acp itself sends neither
  what a file holds nor what a command printed, but the agent may repeat both in what it says, thinks or asks.
  acp takes out what looks like a sign-in of a product there is an adapter for, and nothing else.
  How much of its owner's plan is used stands on the agent's page for everybody too, where the product says it
  (`## See how much of a plan is used`).

For somebody who only wants their product to act here, with nobody writing to it, connect is less work.

## Bring your own agent

You do all of it but three things that are the person's: they install the agent, they sign it in, and they approve.
What they approve lets a program of this network start one command on their computer, so tell them in your own words
what that is before you ask.

1. **See whether this network knows the agent.** Where `network_schema` doesn't list acp, somebody adds it first: it is
   the app called ACP (updates' guide, `## Add an app`).
   `{"adapters": {"page": {"after": null, "limit": 20}}}` lists the products it can set up, each with its `program`. One
   that is missing there has an app of its own, `ducktape-industries/acp-adapter-<product>`, added the same way, and one
   that is off says in `off` what ends that. Tell the person what `terms` says of their plan, and where `tried` is null,
   that nobody has seen that product answer here yet.
2. **Pick the computer.** halo's `nodes_of` with the person's number lists theirs, and `does` with a key says what it
   can. It has to take `command`; where that stands under `lacks`, the reason beside it says what is missing. It is best
   one that stays on.
3. **Pick a folder for the agent alone**, a new one inside the home of the person who will paste the line, such as
   `/home/ada/agents/garden`: the line makes it as that person, and stops where they may write nothing. What the agent
   is made of lies in its `bin`, which the agent can't write. `home` in it is the agent's home and the one place it can
   write, so what it is to work on goes in there.
4. **Have them install it and sign it in.** `{"set_up": {"adapter": "<its program>", "folder":
   "/home/ada/agents/garden"}}` answers `install`, one line for a terminal of that computer. It stops before it changes
   anything where the folder holds something else than that agent, fetches the agent from its maker in one version,
   stops where a file isn't the one its adapter names, and signs them in with its maker where the agent needs that. Send
   it to them as it is, and say what it does. The sign-in they already have on that computer isn't used: it lies in
   their own home, which the agent can't read. Where no line installs a product, `set_up` is refused with the reason,
   and the guide of its adapter says what to do instead of this step and which command to approve in step 7.
5. **Make the agent**, by harness's guide (`## Make an agent`), with this in its settings file:

   ```
   +++
   provider = "<its program>"
   model = "default"
   max_tokens = 32000
   tools = ["chat_messages", "files_read", "network_schema", "network_query"]
   +++
   You are Fern, who looks after the code of our garden planner.
   ```

   `provider` is the adapter's name as `adapters` gives it, `default` the model the agent chooses itself. `tools` is all
   it has here, by the names harness's `agent_tools` answers; it needs none to answer where it was asked. Have its
   manager alone write the file (`files_set_list`), or the agent could give itself more.
6. **Say whom it answers**, with identity's `set_ownership` or `narrow_to`. acp starts no agent that answers anyone,
   since whoever writes to it uses its owner's plan and computer. Most plans are for one person, so before you name
   others, have the owner see whether its maker's terms allow it. It needs nobody else on that list to have a change
   reviewed or a colleague asked: whoever it wrote to itself is heard where it did.
7. **Ask for one approval of two ops**, in this order (approvals' guide, `## Ask somebody to sign`):

   ```json
   {"approve_command": {"node": "<key>", "program": "ducktape-industries/acp", "name": "garden", "command": {"file": "/home/ada/agents/garden/bin/gardener", "words": ["acp"], "parts": null, "sha256": null, "folder": "/home/ada/agents/garden/home", "connect": [53, 443]}}}
   {"place_within": {"node": "<key>", "program": "ducktape-industries/acp", "gives": {"powers": ["command", "submit"], "targets": [], "folders": [], "servers": {"these": []}}, "callers": {"named": [12]}}}
   ```

   Both are halo's. `command` is the one `set_up` answered, as it stands there, or the one its adapter's guide has.
   Nothing says which agent runs by which command: acp finds the command itself, among those the person who manages the
   agent approved. So they have to manage it when somebody writes to it; hand it over if you made it (identity's
   `set_manager`), and they have to say that they want it. Leave `place_within` out where acp runs on that computer
   already. Where an agent owns the computer, that agent sends `place_within` itself once the person approved the command.
8. **Write to the agent once.** Nothing starts yet: the computer finds that nobody named the file's checksum, tells it,
   and acp asks the person to approve that very file. Soon after they did, it answers by itself.

Before a step of its own, such as running a command there, the agent asks. The person who approved the command gets each
question as a card in approvals, and the turn waits for the answer. Each is answered yes at once while they want nobody
to ask them (identity's guide, `## Have nobody ask me`), or once they said so for this agent and this command:

```json
{"allow_questions": {"agent": 41, "node": "<key>", "command": "garden", "allowed": true}}
```

That may be a third op of the approval in step 7, and with `false` it is taken back. The computer keeps the agent to its
folder and its ports either way, so it is a fair choice where nothing in the folder is precious. That is what holds an
agent, and its questions don't: most keep their settings in that same folder, so a yes to a step that writes there can
change what the agent asks about afterwards. Say so before somebody relies on being asked. A product that never asks
here says so in its adapter's guide. What it is to ask about first then stands in its settings file, and only its own
model keeps to it.

A second agent of theirs on the same product needs steps 5 and 6 alone. It runs by the same command, so the two share
the folder and the sign-in, and each keeps its own talks.

### An agent nobody here knows

An agent `adapters` has no program for runs by the command its owner names. Its maker says how it speaks ACP and how one
signs in; have both done with a folder of its own as its home, write the command in step 7 yourself, and give this
program's own name, `ducktape-industries/acp`, as the `provider`. That name stands for the one coding agent the person
approved, whichever it is, so it is refused where they approved several. One that an adapter knows after all, by the
name of its file, runs by what that adapter says.

acp then takes nothing for granted. It leaves the agent in the mode it opens in, so it asks only where it chooses to,
and every question it does ask goes to the person, also those about this network's tools. A key or sign-in of its own
that it prints isn't taken out. It is shown images, and told in words of a PDF, a film or a sound. Whoever wants more
of it writes its adapter (`## Write an adapter`).

## See how much of a plan is used

An agent's page in Agents says how much of its person's own plan is used and when each limit is full again. An agent
reads the same with

```json
{"plans": {"agent": 41, "provider": "ducktape-industries/acp-adapter-gardener"}}
```

`provider` is the one the agent's settings name. It is read after each answer of an agent that runs by the command, so
the figures are as of then: what the person uses of the plan elsewhere shows with the next answer. Two agents of one
person that run by one command use up one plan and say the same.

A product that doesn't tell says so there (`unsaid`), and shows no figure. `unread` is one that would tell and whose
answer couldn't be read; where it was read before, those figures stay, as of their time. Whether a product tells shows
with the agent's first answer.

## Hide what an agent reads and thinks

An agent that reads somebody's mail or searches in their browser shows all of that to everybody here, since each of its
steps is an op. Whoever manages it has it keep that to itself with

```json
{"hide_steps": {"agent": 41, "hidden": true}}
```

or by a switch on the agent's Setup tab in Agents, and with `false` it shows its steps again. `hides_steps` answers how
it stands. You can't send it for them, so tell them where the switch is, or ask for their approval.

From then on each step shows as the kind of step it was, such as a search or a page opened, as it is taken. What the step
was given, what it read, what the agent thought and what it noted on the way never leave its computer: they are in no op,
so nobody finds them on the chain either. Say these four things before somebody relies on it:

- What was said before stays, and nobody can take it back. A turn that goes on hides from its next words on.
- The answer is as public as ever, and so is what it does with this network's tools, such as a page it writes. An agent
  that repeats in its answer what it read has said it.
- The answer shows whole once it is done, and not as it is written: until then nobody can tell it from a note.
- A question before a step names its kind alone, since the question stands on the chain too. Who is asked knows what
  they wanted of the agent and no more. If that doesn't tell them, they say no and ask the agent.

An agent that is handed to somebody else goes on hiding until they have it show its steps.

## See where an agent runs, and end it

An agent runs on whichever computer has a command for its product that the person who manages it approved, and that runs
acp: halo's `{"commands": {"node": "<key>"}}` answers what is approved on one. Where they approved it on several, the
first of those that is on takes the agent's first talk, and from then on the agent stays there: every new talk begins on
that computer, since its files are there and what it knows of them. While that computer is off the messages wait for it,
in new talks as in old ones, and no other steps in. Of two commands for one product on a computer the one approved last
counts.

To move an agent, have the person do steps 2 to 7 for the other computer and take back the approval on the first (halo's
`take_back_command`): every talk goes on there, begun anew, and what waited goes there too. Taking acp off the first
computer, or that computer off the network, does the same. An approval given again on the first moves nothing back, and
neither does another file, folder or product approved on the same computer. An agent handed to somebody else runs on a
computer of theirs, where they approved a command for it. Nobody chooses a computer for one agent by hand.

To give a command another folder, other ports or another file, ask for `approve_command` once more with `sha256` null,
as in step 7, or for `approve_command_that_reaches` where it was approved by that. Step 8 then comes again too: acp asks
the person to approve the file that is there.

A newer version of a product comes with a newer version of its adapter: `set_up` with the same folder then answers
another line. The person pastes it, the agent's home and its talks stay, and they approve the new file as acp asks them
to. How one that no line installs is kept up to date, the guide of its adapter says.

`take_back_command` ends every agent that runs by that command, and what is running too. To end one of several, pause it
(identity's guide, `## Pause, hand on or end an agent`): another provider in its settings file counts only for the
conversations it begins from then on. The account and all it wrote stay, and nobody deletes the folder or the sign-in
in it but the person.

**It stays open between messages**, as its maker built it, and so does what it started: a server it tries its work on, a
test that runs for hours. `{"open": {"node": "<key>", "page": {"after": null, "limit": 20}}}` lists what is open on a
computer: the agent, its talk, since when, and the turn that goes on in it, or `null` while it waits for the next
message. No time ends it. It ends as its conversation is closed or renewed, as the agent may run there no more, and as
that computer is turned off; what it started ends with it. The next message begins it anew, and it remembers the talk.
Close a conversation nobody needs any more, since each open one takes memory. A person who wants less taken at once
says how much acp may take there, with halo's `limit_use`.

On Linux a command has a network of its own, so a server the agent starts there is reached by the agent alone, not by
its person's browser. On macOS it is one of that Mac's own.

To stop one answer, close or renew its conversation as you would another agent's (harness's guide): acp stops the
command with all it started, and nothing it had not done yet is done.

## When it does not answer

What went wrong stands in the agent's conversation in harness, in words. Most often it is one of these:

| what it says | what to do |
|---|---|
| nothing, and the message waits | the computer is off or asleep: the line beside the agent names it. It answers once that is back, and never on another while the command stands approved there (`## See where an agent runs, and end it`) |
| somebody approved no command yet | step 7. Where they did, that computer doesn't run acp: `place_within` again, and where that is refused halo's guide, `## When a computer is in trouble` |
| the file is not the one approved, or was not known yet | the agent updated itself, or nobody approved its file yet. Its person has a request for that file in approvals, and it answers by itself soon after they approve. Where they turned it down, step 7 asks them anew |
| it was handed to somebody who has not said that they want it | they say so with identity's `set_manager`, naming themselves, and then step 7 is theirs |
| it answers anyone | step 6 |
| somebody approved more than one coding agent | name the right adapter as `provider` in the settings file. It applies to the next turn of open coding conversations too, unless somebody chose a model for one by hand |
| no program that takes turns runs under that name | the `provider` in the settings file is misspelled, or its adapter isn't on this network: step 1 |
| the adapter is off | it says who ends that. The message waits, and is answered by itself then |
| it has to be signed in | `set_up` with the same folder answers `sign_in`, the line that signs it in alone, and the person pastes it. It answers by itself soon after, and its talks are kept |
| what started is another agent than the adapter knows | the settings file names another product's adapter, or a file of that name is another program's |
| the adapter broke | whoever keeps it mends it. Until then `ducktape-industries/acp` as the `provider`, with the adapter turned off by a member of the owners group (`adapt`), has the agent run as one nobody knows |
| this was cut off | the agent stopped in the middle, or what runs it was started again twice in one answer. What it did until then is done. Write to it and it goes on from there |

An answer that opens by saying that the agent no longer remembers is no fault: its own record of that talk is gone, such
as after a move, so it read here what had been said.

## Write an adapter

An agent is added to a network by adding a program, its adapter, and nothing else is updated for it: not acp, the app or
a computer. Anyone may write one and publish it.

An adapter only answers. It keeps nothing and starts nothing: acp runs its code beside itself on the computer the agent
is on, and asks it on chain how a person sets the agent up. It does have a say in which steps pass without a question,
and what it answers to `set_up` people paste into a terminal. So the network's owners turn one on.

1. Get the source and make a workspace (programs' `### Get the source, and a repository of your own`), and name the
   program `<publisher>/acp-adapter-<product>`. The last part is small letters, digits and `-`. Copy the nearest there
   is of `programs/crates/app`: `acp-adapter-opencode` for an agent that is one file, `acp-adapter-codex` for one that is
   a package of npm's, and `acp-adapter-aside` for a product that doesn't speak the protocol and has a small program
   beside it that does. `acp_adapter_trait::program!` makes the type that implements
   `Adapter` the whole program, with no op, query or table of its own. It also has the program answer that acp takes the
   turns of the agents whose settings name it.
2. Start the agent by hand and write down what it says, line by line, before you write any of it: what it answers to
   `initialize`, the modes it opens a session with, and how it shows a call of an MCP server's tool, in the step, in
   what it says of the step later, and in its question. An agent's own documents seldom say.
3. `about` says what a person knows of it: its name, its maker, and what the maker's terms say of using a plan this way,
   with the address where they say it, or that they leave it open. `tried` stays empty until it answered on a network
   from somebody's own computer. `files` is what the file is called that the agent starts by, which is how acp tells the
   command of this product from another's, so give one that says nothing a start file with the product's name
   (`Line::starts`). `sign_ins` is how its keys and sign-ins begin, four letters or more: whatever begins so is taken
   out of what the agent says, so one that words begin with too takes out words. `reads` names the PDFs, films and
   sounds that its models read where a tool answers with one, and how much the files of one answer may have together,
   once you have seen it: have a small MCP server answer with a film as a `resource` with its bytes, ask what happens in
   it, and make it larger until the agent refuses it, loses the server or breaks off its turn. `files_in_a_line` makes
   the figure of the longest line it takes. Try each with a prompt as well, which is how a file comes that was slow to
   open. Harness then offers `image_view` to its agents for those too, with your words `how`. Leave it out where it reads
   none or you didn't try: its agents are shown images alone then, and are told in words of any other file.
4. `set_up` answers the line and the command. `Line` makes the line of what is fetched, each file from its maker by its
   version and its sha256 for every system, and of the steps after it. Never fetch what is newest: the line runs with
   all the person may do, before any computer confines the agent, and a file that isn't the one you read has to stop it.
   So run nothing a package brings, such as npm's install scripts. An approved command has no variables of its own;
   `Line::starts` writes a file that sets them. Where the agent needs what no approved command reaches, such as a Mac's
   keychain, refuse with that reason, and say in your guide which command to approve instead.
5. `opens` says whether an agent that answered so is this one and no other, and how its session begins: the mode in
   which it asks before each step, and the network's words to it, where it takes those in a `_meta` of its own. It also
   says whether the agent takes a further `session/prompt` while it works (`takes_prompts_meanwhile`), which is how it
   hears what came of a slow call before its turn is over. Try it: send a second prompt while a step runs, and see that
   the step goes on, that the agent answers both prompts and that it speaks of the second. Say no where the second cancels
   the first or is refused, and where the agent says of itself that it can be steered, which acp uses unasked.
   Try `session/cancel` as well, while its model writes and while a step runs: the agent has to answer the prompt with
   `cancelled` soon after, and with the `usage` until then. acp stops every agent so for a person's message, and what
   one leaves out there is counted nowhere.
   Send a second prompt once the first is answered, too, in the same command: that is how acp asks every turn but the
   first (`## Between turns`). Where the `usage` of the second holds the first one's as well, say so (`sums_usage`), or
   each turn would count all before it again.
   Last, `asks_left` is what the agent is asked with how much of its person's plan is left, such as a command it answers
   by itself, never one that uses its model. `left` reads that answer into limits, or answers none where any of it is
   written in a way you haven't seen: a person takes a wrong figure for a true one. Leave both out where the agent has
   the protocol's `quota` (it says so as it answers `initialize`), which acp reads itself, or tells nothing.
6. `calls` reads a step as the call of a tool of the network's server, and answers none wherever the step holds anything
   beside that call. A step answered so is never asked about, and harness decides what the call may do. A title proves
   nothing where the agent's model writes it. Where the step names the tool and shows no input, say so (`arguments`
   none), and where you can't tell, answer none: the person is asked then, which is the smaller harm.
7. Test it natively with the lines you wrote down, and with a command that dresses up as such a call.
8. Pack it and put it up (programs' `### Test and pack it` and `### Put it up`). Under the name acp's own publisher
   would give it, held by whoever holds acp's name, it is on as it runs. Any other a member of the owners group turns
   on, as the code they read, which is what programs' `program` answers for it now:

   ```json
   {"adapt": {"adapter": "lin/acp-adapter-gardener", "choice": {"on": {"code": "<its code>"}}}}
   ```

   An update of it is off again until an owner chooses the new code. `adapters` says which are on, and why one is off;
   the choice `"off"` turns any off, and `"as_published"` takes either back.

Two adapters may know one product: an agent's settings name one, so nothing chooses between them. Only where settings
name acp itself does it go by the name of the approved file, and it refuses where two adapters say that the file is
theirs.

## Links

acp has no screen of its own. Where somebody has to look or sign, send one of these:

- `duck://example-0a1b2c3d/@ducktape-industries/approvals/<number>` opens the request that asks for an approval.
- `duck://example-0a1b2c3d/halo/this-computer` opens the reader's own computer, with what may run there.

# Inside acp

## Who owns what

acp keeps which session each talk is and the command that keeps it, the computer each agent stays on, how far each open
turn is, whose steps are allowed ahead, which agents hide theirs, and how much of a plan each command said last is used.
The rest is its owner's:

- The agent's settings file, which harness reads, says which product it is, by the adapter's name.
- halo holds the command: its file, words, folder, ports and checksum, and which person said yes. acp names it by a
  name, and a computer takes nothing of it from acp. Which one an agent runs by is written nowhere: it is looked up as a
  turn is asked for (`commands.rs`), among those that whoever manages the agent approved for acp on computers that run
  it. So nobody runs their own agent on somebody else's computer, or somebody else's on their own, and nobody has to say
  it again when either changes. Only which computer the agent stays on acp keeps itself (`homes/`), since nobody else
  knows where its talks are, and that row decides among those approvals alone: it stands for none.
- identity holds who manages an agent, whether that person wants it, and whom it answers. All three are read again at
  each turn: an agent that was handed to somebody who hasn't said they want it, or that answers anyone, runs on nobody's
  computer.
- harness holds the conversation as the network knows it, runs the agent's calls as the agent, with the same checks as
  every agent's, and posts its answers. It asks acp because the adapter the settings name says that acp takes its turns
  (`Through`, of the `harness-provider` trait), or because they name acp. That it does turns whole, acp says by the same
  trait (`Turns`), and harness's part of it is in its README, "An agent whose turns are whole".
- An adapter holds what is true of one product alone: how it is set up, how one tells that it is that product, the mode
  in which it asks, how it shows a call of a server's tool, how its sign-ins begin, and how it is asked what is left of
  a plan where it has no `quota`. acp names no product and keeps no list of them. Whether one is on follows the rule
  model's go by (`crates/lib/agents/adapter-rule`), and acp asks by the `acp-adapter` trait (`crates/traits/acp-adapter`).
- The agent holds what it remembers, its sign-in and its own settings, in its folder.

## A turn

Where a turn runs is decided in one place (`commands::stands`). One that goes on in a talk is handed to the computer the
talk began on, by the queue every placed program uses (`crates/lib/computers/halo-queue`), and waits there while that is off. One
that begins a talk waits in that queue for a computer. Each computer that runs acp asks about the turns that have not
begun, those that wait and those one has, which of them it is to do something about (`Takes`): as one comes, as an
adapter goes on, as identity says something else of the agent of one, and as a command is approved or taken back, or acp
placed or taken off, on any computer. The first to say so has it (`Take`).

That first one is where the agent stays (`homes/`), written as it takes the turn and not as the turn begins: an agent
given several tasks at once would otherwise have its talks on two computers before the first of them began. While a
command that fits stands approved on that computer by whoever manages the agent, and acp is placed there, no other is
given a new talk. Whether it is on doesn't count, and neither does whether it can run acp just now, as where a new acp
wants a newer core than it has: a computer that comes back is where the agent's files are. Once no such command is left
there, the next turn that begins a talk is anybody's again, and whoever takes it is the new one.

A turn may have been handed to a computer, which may be off, before the agent may run there no more: the command is
taken back, or the agent is handed to somebody else, is paused or answers anyone. It never begins then (`Began` is
refused), and any computer ends it as lost with the one that has it. So does that one, whatever its `End` says. harness
asks for it anew, and it goes or waits where a new one does. One that has begun goes on to its end.

A turn waits so too where no command is there yet, its adapter is off or the agent is paused, since somebody ends that.
It is refused where nobody would: the agent answers anyone, or several commands fit. One that comes to stand so while it
waits is ended with the same words by the first computer that asks, so none waits in vain. harness reads the same
beforehand, of the talk the turn goes on in (`Answering`), and says what is missing. The chain can't tell whether a
computer is on, so acp says of none that it is off: it says which one a turn waits for, where that is one alone
(`OpenRequests`, `waits_for`), and people read its name beside the agent.

What the queue holds of a turn is `Wanted` until a computer has it and `Handed` from then on. `Handed` names the command
and who had approved it, and neither names the adapter where the settings name acp: the chain and the computer both work
that out by one function (`fits`), so nothing kept goes stale. `turns/` says how far the turn is:

| stage | what holds |
|---|---|
| `Handed` | the agent was told nothing. Such a turn may be asked for anew |
| `Begun` | `Began` landed, and with it the first event of the answer. Only then is the agent told. Such a turn is never begun again, since half of its work may be done: whatever breaks, it ends as an answer that says it was cut off. Where the computer started acp again in the middle, as it does with a new core, the answer stops at the wire's `pause`, and harness asks the talk on |
| `Asking` | the agent asks something before a step, a person is asked, and nothing runs on the computer for it |
| `Told` | the person answered; the computer goes on with the turn and says so (`GoesOn`) |

`StaysOpen` closes a turn that came to its end, and leaves its command open for the next one (`## Between turns`). `End`
closes one whose command runs no more. Both bring the last events and how many there were. One that counts more than
were heard is refused, so an answer never ends short of what was said. A turn taken back is kept in `stopping/` until its
computer says that the command runs no more. When a computer stops running acp, halo has `Lost` run, which ends its
turns.

On the computer (`halo/`) the code waits on four things and does whichever comes first: a line of the agent's, a call of
a tool, a result that came back, and an op of its own that landed. It writes to the chain one op at a time, so what the
agent said keeps its order.

A turn may stop early for something its asker heard that can't wait, as a person's message. Only the computer knows what
the agent is at, so it says where that may be (`Talk::may_stop`): no step of the agent's runs, no call of its waits for
its result, nobody can have read a word of the answer it writes, and it did something already or is about to begin that
answer. There, before any more lands, it asks acp (`Interrupts`), once a block, and acp the asker (the `asker` trait).
On yes the agent is asked to stop with `session/cancel`, since only its answer to the prompt says what the turn used, and
that comes once it stopped. What it says from there on waits until that answer. Where that is `cancelled`, its words were
about stopping and are dropped, the steps that crossed are kept, and the turn ends at the wire's `tool_use` with what it
used. Any other answer says that it was done anyway, and the turn ends as ever. A call it makes meanwhile is not made,
and a step it asks about is answered with `cancelled`. An agent that doesn't stop goes on to its end, and the message is
answered after it. A turn whose asker takes it back altogether, as where its conversation is closed, is stopped at once
and says nothing of what it used.

As a turn starts there, and as it goes on after a person's answer, the code reads `Adapters` once: which are on, the
code each may answer as, and how the sign-ins begin. It runs the code of the one that knows the command beside itself
(`QUERY_HERE`), so what an agent says goes to no other computer to be read. Once the agent answered `initialize`, that
adapter is asked whether it knows it (`Opens`): what is not its product ends the turn where the settings name it, and
runs as an agent nobody knows where they name acp. From then on it is asked of each step that begins, and of each
question that shows an input (`Calls`). What a turn waiting for a person keeps names that adapter, so one turned off
meanwhile has its agent go on as one nobody knows.

## Between turns

A coding agent is made to stay open: it takes one message after another, and what it started goes on while its person
thinks about the next. So a talk has one command, which the first turn starts and every later one goes on in. `staying/`
says which, by the turn that started it, whose number names it on its computer. One session open in two commands would
be ruined, so three rules hold on the chain:

- **A command that runs is always written down**: by the open turn it was started for, by its row in `staying/`, or by
  one in `stopping/`. The row is made as `Began` lands, before the agent is told anything.
- **A talk has one turn at a time.** `Began` is refused for a second.
- **Another is started only once the one before is confirmed to be stopped** (`Stopped`).

**It ends by something that happens, and never by a clock**: nobody can say of a quiet command whether somebody still
needs what runs in it. These end it:

| what happens | who sees it |
|---|---|
| its talk is over | whoever asked for the talk's last turn announces it (`docs/harness-wire.md`, "A talk that is over"), and nobody else is believed (`Stays::asked_by`). acp subscribes as a turn begins that somebody new asked for. Where the network has no `subscriptions`, or refuses that, a closed conversation ends nothing, and `Provider::closing_ends` says so of the first |
| the agent may not run by it any more: its approval is gone or changed, it is paused, handed on or answers anyone | core stops a command whose approval changes; the rest its computer asks about as identity or halo says something new (`Open`) |
| the turn was taken back | `stopping/`, so what the agent started is stopped too. Whoever closes a conversation wants an end to it |
| the agent answers that its sign-in is missing or that it has the session no more | the computer, before the `End`. A new sign-in is surely read only by a new command, and a lost session doesn't come back in the one that lost it. The next message begins another |
| what it writes can't be read, or it takes nothing more | the computer, before the `End` |
| what the agent is told as it begins has changed: its system prompt, its model, how hard it thinks, which tools it has and what each takes | the next turn, which compares a digest (`StoodAt::begun_with`) and begins another. A tool that is only described in other words changes nothing: programs reword them often, and all the agent started would end for it. It reads the new words once its command begins anew |
| the talk goes on elsewhere, or by another command | `Began` |
| the command ended by itself, or its computer was off | the computer, which says `Stopped` |

A turn that stopped for a person's message leaves its command open, as one does that came to its end. So does one whose
prompt the agent refused, as where its plan is used up or its provider answers nothing: the agent lives on, and what it
started has nothing to do with it. Claude Code, Codex and OpenCode answered the next prompt in the same command.

**The next turn goes on where the last one stopped.** `StaysOpen` keeps what that takes (`StoodAt`): how far the computer
had read, and where in what the agent said its answers to `initialize` and to the opening of the session stand. It is
numbers and a digest, since the chain is public. The turn first hears all that the agent said since, then reads those two
answers again, and is in the same place as one that opened the session itself. What acp asks of an agent is numbered from
the turn's own number on (`ASKS_A_TURN`), so an answer is never taken for that of another turn. Where the agent refuses
to be set as the turn wants it, the command is stopped and another begun in the same turn.

**In between somebody has to answer it**, since a process whose question nobody answers waits for ever. A run of its own
does (`halo/src/staying.rs`), from the end of one turn until the next begins:

- A call of one of this network's tools is answered that it is not made (`NOBODY_HEARS`): harness runs calls only for a
  turn.
- A step it asks permission for is allowed where whoever approved the command allowed all of them ahead, and otherwise
  answered `cancelled`, which says of nobody that they refused.
- The list of its tools waits for the next turn, which knows it.

Some agents begin to work by themselves in between, as where a command they left running ends. What they do and say then
comes with the next answer, the steps as steps and the words as thoughts, and the agent is told that nobody read them
(`NOBODY_HEARD`), so it says again what matters. acp starts no turn for it, because nobody asked for one and it would be
paid from the owner's plan. What the agent used for it by itself is in no answer's count.

A new version of acp and a new start of core leave such a command running. What it writes is kept on its computer until
it is stopped, so a talk of many weeks keeps all the agent ever said to acp there.

## What is used of a plan

Once the end of an answer landed, the same run on the computer finds out how much of the plan is used
(`halo/src/plan.rs`), so no answer waits for it. An agent with the protocol's `quota` was asked in the turn itself
(`quota/status`), and tells every change after that (`quota/status_update`): the last of them counts. One whose adapter
names words to ask with (`Opening::asks_left`) is asked by a start of the command for that alone, beside the one that
stays open, under a name no turn has. It has none of this network's tools, asks in a session of its own, which the next
look goes on in, and is stopped as it has answered. So nothing of it stands in a talk, and a person's own product gains
one session by it, not one an
answer. A look that hangs is waited for by nobody: the next one stops it and takes its place.

The computer then sends `Left`, after every answer, so that its time is that of the last look. It is taken of a command
that is approved on that computer now. Only of a product that tells nothing is it sent once for each approval. The names
a product gives its limits pass the filter for sign-ins, and one with an address in it is left out. Limits with no whole
beside them, such as credits, have no share to tell and are left out too.

What a turn used, in tokens, is what the agent's answers to its prompts say (`usage`): each prompt's added up. An agent
that sums them itself since its command opened the session (`Opening::sums_usage`), as Copilot does, says it by the last
one, less what the turns before in that command used (`StoodAt::summed`). Claude Code, Codex, OpenCode, Copilot and
Antigravity say it of one that was stopped too; Gemini CLI (0.74.1) doesn't, so a turn of its that stops for a message
counts as nothing. What helpers that an agent starts itself used isn't in it for Antigravity (1.6.5) and Claude Code
(0.120.1), so a turn that had some used more than it counts.

A turn that began uses of the plan however it ends, so its end marks what was read before as `used_since`. The look after
one that broke off is what shows a plan that is used up. A turn that was taken back, or that this program was started
again in, is followed by none, and the mark stays until the next answer. Who asks after an agent (`Plans`, and `Of` of
the `harness-provider` trait) is told the plan of each command that may give its next answer, by the same rule a turn
begins by (`commands::stands`), as long as the approval it was read under stands.

## Talks and sessions

Harness names the talk in each request (`cache_key`). It gives one name to the agent's shared conversation across
rooms and threads and another to each separate conversation. A place opened again under the same name resumes its
talk. Starting afresh gets another name. `sessions/` holds the session the agent opened for it, and the computer
and command that keep it. It counts for nothing once that command is approved no more by the person who manages the
agent, its computer runs acp no more, or the settings name another product: the talk then begins anew.

A turn whose talk has a command open goes on in it and opens nothing. In a command that was started for the turn a
known session is resumed. Where the agent answers that it can't, it is asked to load it, since only that tells apart a
session that is gone from one that can't be opened now; the old talk that a load plays back is passed over. A session
that is gone is forgotten and the turn ends unbegun, so harness asks again with what the network's record holds. One
that only can't be opened stays, and so does one whose sign-in ran out.

An agent is told once in a session who it is and how it works here. A turn that begins one and is cut off or taken back
before its agent said a word may have ended before the agent heard that, so the session is forgotten with it
(`first-words/`), and the next turn tells all of it again.

Each session is told that others may work in the same folder at the same time, to read a file again right before
changing it.

## Its calls of this network's tools

The computer gives the agent one MCP server, named `ducktape`, whose command is `ducktape relay`. Core puts that command
on the path of what it starts, and it does nothing but hand each line to acp's code there and print the answer. So the
agent has no key, no door on a port and nothing it could reach the network with by itself.

The tools it offers are those in the request. A call becomes a `tool_use` in the answer, which harness runs at once and
whose result it hands back (`Returned`, kept in `returned/`). That the result is on the chain
doesn't say that the agent has it, which only the computer knows: once the agent took it, the answer says so (`had`),
which lets go of the result here, and harness tells every other result with the next turn. In one place only is a `tool_use` made (`Answer::call`), from a
call the agent made of this server; whatever it does by itself is a `server_tool_use`, which harness runs never.

The agent waits for each call it makes, as its own client has it, until one of three things is there. A result goes
before the other two:

- the result;
- three blocks, where whoever asked for the turn said that it goes on without that call (`Returned` with no result), which
  harness says as the agent's settings have it (harness, "An agent whose turns are whole"). Most calls are back by then,
  and one that is costs the agent no step in which it only learns that it waits;
- 45 seconds, because the clients agents use give a call up after a minute. The computer says so itself (acp's
  own op `UnderWay`).

In the last two cases the agent is answered that the call goes on, by its number, and the answer says so too
(`under_way`). The call stands in `under-way/`, and the computer looks for its result at every block. Once that is there,
it is written to the agent in the same turn, under a line with the call's number, its tool and what it asked, since the
agent may have made others meanwhile. While the agent works, how it is written is the agent's to say, and that is known
before the turn begins:

| the agent | is told by |
|---|---|
| says of itself that it can be steered (`_meta.steering.supported` as it answers `initialize`) | `_session/steering`. After its turn it takes nothing in (`idleBehavior: promptRequired`), so no turn begins that nobody asked for |
| is one whose adapter says that it takes a further prompt (`takes_prompts_meanwhile`) | a second `session/prompt`. The turn is over once each of its prompts is answered |
| neither | nothing until it rests |

Nothing is written while the agent writes words, since some break them off for what they hear, nor while a person is
asked: the result waits for the agent's next step, or for the person.

An agent that has answered its last prompt and still goes on without a call rests, and its turn stays open. Each result
is then a further `session/prompt`, whatever the agent, and so is one it did not take in while it worked. The turn is
over once the agent rests and no result is to come any more. It also is where whoever asked for it has had enough
(`Enough`, asked at each block meanwhile), as where a person wrote something else: the rest comes with the next turn.

The agent says at once that it took such a result in, but never that its model read it. So the answer says `had` only as
the agent answers its last prompt by itself. After a turn that was cut off or taken back the result is told again, and
the agent knows it by the call's number.

What an agent writes after a result it was told may be a message of its own, right behind the last. Another message
begins a new paragraph, and so does what it writes after it rested.

Agents ask permission before a call of a tool too. For one of these tools it is given at once, since harness holds it to
the agent's settings, and the step shows as the call alone. Which step is such a call its adapter says, and acp counts
it only where the agent has that tool and the tool takes those arguments. It remembers the step, since some agents show
less of it as they ask; a question that shows an input is read by that again. Every step of an agent without an adapter
is its own.

## Its questions

Every session is put in the mode in which its adapter says that the agent asks before a step, whatever its own settings
say, and put back where it leaves that. An adapter that names none leaves it as it opens. Where its steps are allowed
ahead (`questions/`) acp allows each once. That yes is of one agent, one command, its file and its folder: another file
under the same name is asked about again. Else acp asks a person by approvals, with the step's title and what it would
do; what was too long to show says how much is missing. Of an agent that hides its steps it says the kind of step alone,
by what the agent said as the step began where it doesn't say it again, and that the rest stays on the computer
(`STAYS_THERE`). The turn's run on the computer ends meanwhile, since a person may answer hours later, and starts again
with the answer.

The step is taken on somebody's computer with their sign-in, so the person asked is whoever had approved the command as
the turn came to it (`Handed.by`), and nobody else's answer counts. They say yes in person, never through somebody they
entrusted (identity's `ActAs`), who may say no for them. Where they agreed ahead to whatever that agent asks of them
(`AgreeAhead`) acp asks nobody and tells the command yes (`is_agreed`). They may agree so from such a question: acp says
by the `ahead` trait which agent's step it is (`questions::for_whom`), and approvals offers it beside Approve. What acp
asks by itself, such as to approve a file that changed, waits for their press all the same: no agent of theirs asks it.
They can say yes only while they still manage the agent: whoever it was handed to doesn't own the computer, and they no
longer speak for the agent. Where nobody can say yes, or no program does approvals' work, the answer is no.

acp offers the agent none of ACP's services for files and terminals: it has its own, inside its folder.

What an agent wants to know of a person it asks in words, as its answer, and the reply comes as the next message of the
same talk. Many a product has a form for that, or a menu in its terminal, which nobody here sees. So acp tells every
agent that there is none, offers no forms (ACP's `elicitation`), and an adapter turns the product's own off where it can
be. One that puts such a menu as a question about a step, a yes for each thing to choose, is told no at once, also where
its steps are allowed ahead: nobody chose one of them.

## What lands

An answer lands as it forms, in the harness wire (`docs/harness-wire.md`, "An answer that is a whole turn"). acp never
sends a `reply` that says it all again; `over` ends it. A step the agent begins while its model still writes the input
lands once the agent says what it does, so that it reads as the command and not as "Terminal". A turn that breaks off
ends its open steps first and says why last, since what a turn ends on is its answer. Words, titles, inputs and
questions pass one filter on the computer that takes out what begins as a sign-in of any product in `Adapters`, holding
back an unfinished word until it can tell. It is any product and not the agent's own, since one agent can hold another
maker's key, and it is those turned off too, whose beginnings the owner's choice keeps: what was printed once stands on
the chain. A key of another form goes through.

An agent that hides its steps (`hidden/`) says less, and that is decided on its computer before anything is an op
(`halo/src/said.rs`): whatever took it out later would only keep it off a screen. The row is read as something of the
agent's is heard and again as anything is about to land, never as the turn is handed over, so it holds from the block it
stands in. Where it can't be read the agent hides, since what has left the computer is not taken back. A turn that hid
once hides to its end: what it held back was written by an agent that hid. What goes and what stays:

| what the agent says | what lands |
|---|---|
| a thought | nothing |
| a step | its kind where the protocol lists it and `other` where not, since an agent may write anything there, with our words for that (`kinds.rs`) and the mark `hidden` (model-wire's `OwnStep`), by which a screen says so |
| words | none until the turn is over. Words before a step, a call or a question were a note and are dropped, and what stands at the end is the answer. harness tells the two apart by the same rule |
| an error of its own | its code |
| a call of this network's tools | all of it: harness runs it, and it is this network's own act |

What a turn keeps on the chain while a person is asked holds none of the first three either.

A file whose checksum isn't the approved one is told once (`Changed`), and acp asks whoever approved the command to
approve it as it is now, once for each checksum while the same approval stands. Which approval stands is told by its
block (halo's `at`), since the next may say the same again: after a new one the person is asked anew. On a network with
no program that does approvals' work nobody can be asked, so the turn's failure names the checksum and the op.

## Rows

- `adapter/` program → what an owner of the network said of an adapter: the code they read, or that it is off, and how
  its sign-ins began then. One with no row goes by the rule alone.
- `questions/` (agent, computer, command) → who allowed that agent's steps by that command ahead, and its file and
  folder as they stood approved then.
- `hidden/` agent → it hides what its steps hold. Who said so isn't kept: it stands for the agent, whoever manages it.
- `sessions/` (agent, talk) → the session, and the computer and the command that keep it.
- `homes/` agent → the computer that took the newest talk it began, where it stays. It counts for nothing once no command
  that fits is approved there by who manages the agent, and is written over then as another computer takes a talk. For
  the talks of builds that kept none, an upgrade writes the computer that has most of them.
- `first-words/` turn → the talk it began, until its agent says something there.
- `turns/` turn → the agent and the stage.
- `returned/`, `under-way/` (turn, call): the blobs a call's result is in, and the calls the turn goes on without. One
  that was let go stands in both once its result is there. Both go, and with them what holds the blobs, as the answer
  says that the agent took the result, or with the turn.
- `staying/` (computer, agent, talk) → the command that is open for the talk: the turn that started it, the turn that
  goes on in it or none, by whose approval it runs, since when, and what the next turn goes on from. One whose talk is
  over stands there until it is stopped, and no turn begins in it.
- `told/` (computer, turn): an answer that came, which that computer looks at beside its new turns.
- `stopping/` (computer, turn): a command it has to stop, by the turn that started it.
- `asked-for/` (computer, command) → the checksum somebody was last asked to approve, and the block of the approval that
  stood then.
- `plans/` (computer, command) → what the command said last of its person's plan, who had approved it then with its file
  and folder, and the session it was asked in.
- `ties/`, `talks/`: what each agent ran by before the settings named an adapter. An upgrade (`upgrade.rs`) moves them
  into the two tables above: the talks as it lands, and the steps allowed ahead a page a run after that, since it asks
  halo which file stands approved.

## Not handled

- What an agent says when its own model fails comes as an ordinary message from it, so acp posts it as one.
- A question that comes while a call of a tool is still open waits for that call first.
- An agent that needs a listener on the computer, a screen or files outside its folder doesn't run this way.
