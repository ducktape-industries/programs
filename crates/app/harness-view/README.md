# Agents view

`harness-view` is the library the Agents views are drawn by: what is read of harness, what is kept,
and each screen. It exports no view. Three crates do, each one line over it with a look of its own:

| crate | look | what opens first | an agent's first tab |
| --- | --- | --- | --- |
| `agents-work-view` | `Look::Work` | everyone's work: what stopped on an error, what waits on a person, what is being worked on, what finished in the last day, and, folded, what waits on something else | that agent's work, then what it was asked outside of any |
| `agents-activity-view` | `Look::Activity` | the list of agents beside Stats | each ask it was given with the answer that came of it |
| `agents-log-view` | `Look::Log` | the list of agents beside Stats | its conversations, each opening to its log |

harness ships one of them. `crates/app/harness/Cargo.toml` names it, `[package.metadata.ducktape]
view`, and that line is the only place that does. Another is packed from the same commit with
`make wasm-program P=harness V=agents-log-view`, and Setting harness with that code gives it to
everyone, with no app update. All three keep the same state, so a swap restores what a person had
open; a screen the new look lacks opens the nearest one it has (`Agents::wear`).

A look decides only what is drawn. The reads, their bounds and the folds are shared, so a fix to one
of them reaches every look: a look that needs a read of its own belongs in this library, not in its
crate.

## Work

`src/work.rs` reads which conversations moved in the last day (`UsageThreadHours`), where each is
bound (`ThreadPlaces`) and how each stands (`StandingOf`). Conversations
bound to one resource are one piece of work, whoever holds them; one bound to a room, or to nothing,
is its own, called by the topic its agent set. Work with no title is drawn all the same, by its
room, its resource's kind and id, or its conversation's number. How a resource stands is its
program's to say, through its link's standing. A piece of work waits on a person when harness's own
record, or its program's standing, names an account identity says is a user. A question an agent
only asked in words is recorded nowhere, so the page says it lists recorded waits alone, and a shelf
with nothing in it is not drawn.

`src/record.rs` reads the last frames of the newest conversations of a screen, and `src/entries.rs`
folds them into asks and answers. Nothing here is summed up by a model: a line is what was said, what
was done, or the topic the agent wrote. Of the tools an agent calls it knows harness's own by name;
any other is the network's, so it is counted as a tool called and shown by its name.

## Home

In the looks that open with Stats, wide windows put the list on the left and narrow ones stack the
two panes with Stats first. Choosing an agent opens its details. Back or pressing the selected row in
the docked list returns home. On phones each is a tab. Explicit links and restored details keep their
destination.

A figure of Stats that changes on screen rolls to its new number, a table's cell is washed green or red
under an arrow as it goes up or down, and its rows slide to their places as a column's head reorders them.

## A prompt being written

What a person writes in the prompt of a new agent, or of one they edit, is kept in the device's
store until it is sent or the form is cancelled (`src/prompts.rs`, over the view crate's `Records`),
one a form: Back, another pane and the next run of the app find it there. Where the agent's prompt
was changed since they began, the form says so and theirs still stands in it. The rest of the form,
its name and choices, starts from what stands.

## A network with no agents

While harness runs no agent, the list, and on a phone the Work page too, offers "Set up the team":
chief, tech and reviewer with the founding's own files and rooms, sent as one bulk
(`crates/sdk/starting-team`), then the notice that calls chief to greet. It is offered where a model
account is ready; else the page leads to Models. A network that runs no bulk yet (`view::bulk`)
makes no part of the team, and the page says so. If agents appeared meanwhile, the press goes back to
the list. "Create an agent…" stays beside it.

## What it follows

Every screen stands the questions it is drawn from and reads again when one of their answers moves
(`crates/sdk/view/README.md`); no table or key of harness, identity, model, files or ownership is
named here. An answer that moves crosses whole, so what moves alone is asked alone, and a list is
the numbers in it and one question for each row drawn:

- The list asks `Agents`, then each agent's `Card`, `Conversing`, `ConversationsOpened` and
  `WaitsNotOver`, and `SessionRows` for each conversation the row names. Whether a node serves it is
  model's to say (`Ready` of its provider).
- An agent's conversations are `SessionNumbers` and one `SessionRows` for each. More asks for more
  numbers, so every row shown is followed.
- An open conversation asks its own parts (`read::parts`) and the reply forming from after the pieces
  it holds (`PartialSince`). Model's open calls are read once as it moves and never stood: that
  answer holds every agent's calls and moves at each.
- Usage of the hours that are over and of the hour being spent are two questions. A table is the
  first rows of the hours that are over and, for each name `UsageNames` says is used now, one
  `UsageSums` (`usage::ranked`): a name in neither cannot rank above those rows. Only the open tab is
  followed: Metrics its sums, Calls its calls. Behind every tab stands the number of calls,
  which the Calls tab is labelled with (`usage::count`).
- The day's work asks, of each agent that moved in it, `UsageThreadHours` for the hours that are
  over and for the hour being spent. The conversations those name are asked in blocks of neighbouring
  numbers, `ThreadPlaces` and `StandingOf` for each block: hundreds move in a day, so one question
  for each would be hundreds that stand, and one for them all would cross whole at every move. Each
  of these questions is a part of its own (`work::Part`): one that moves reads itself alone, one that
  is refused leaves what it last said, and the shelves are put together once a wake, after all it
  moved has landed. The list says which agents, so the day is read again when it or the hour names
  others. A name asks `Topic` and its place's label, and a refused one is asked again while the
  others stand.
- Each conversation shown by what it was asked stands its `Thread` in a slot of its own while a
  screen draws it, and reads only the frames it gained, since one written never changes (`src/record.rs`).
- The newest calls are read once; what stands is the calls since the newest one shown and each call
  that has yet to end (`usage::follow`), so no answer grows with the list.

## Model accounts

The accounts agents are served with are the `model` program's, and they are shown and changed
in its own view, Models (`crates/app/model-view`). This view only reads them:
`src/read.rs` counts each provider's accounts and how many are ready now, and
`src/ui/model_pick.rs` is the one picker of what an agent answers with, a provider, one of its
models and how hard it thinks: a new agent, an agent's Setup and the first team all draw it.

The picker draws the models harness keeps for its provider and sends `ListModels` once as it opens
on one and at every pick of one, so the provider is asked as someone chooses; its question about
the kept list stands, so the models that changed redraw it. In the create form the list only fills
the Model field, which takes any name.
