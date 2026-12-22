# Agents view

`harness-view` ships in the harness program. The app renders its view tree.

## Home

On desktop the default and restored list open with Stats. Wide windows put the
list on the left. Narrow windows stack the two scrolling panes with Stats first.
Choosing an agent opens its details. Back or pressing the selected row in the
docked list returns to Stats. On phones the list opens first, with a separate
Stats tab. Explicit links and restored details keep their destination.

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
  `UsageSums` (`usage::ranked`): a name in neither cannot rank above those rows.
- The newest calls are read once; what stands is the calls since the newest one shown and each call
  that has yet to end (`usage::follow`), so no answer grows with the list.

## Model accounts

The accounts agents are served with are the `model` program's, and they are shown and changed
in its own view, Models (`crates/app/model-view`). This view only reads them:
`src/read.rs` counts each provider's accounts and how many are ready now, and
`src/ui/providers.rs` offers those providers where an agent's setup picks one.

Picking a provider in the create form draws the models harness keeps for it and sends
`ListModels`, so the provider is asked as someone chooses, every time; the form's question about
the kept list stands, so the models it changed redraw it. The list only fills the Model field, which
takes any name.
