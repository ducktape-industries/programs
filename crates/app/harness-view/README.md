# Agents view

`harness-view` ships in the harness program. The app renders its view tree.

## Home

On desktop the default and restored list open with Stats. Wide windows put the
list on the left. Narrow windows stack the two scrolling panes with Stats first.
Choosing an agent opens its details. Back or pressing the selected row in the
docked list returns to Stats. On phones the list opens first, with a separate
Stats tab. Explicit links and restored details keep their destination.

## Model accounts

The accounts agents are served with are the `model` program's, and they are shown and changed
in its own view, Models (`crates/app/model-view`). This view only reads them:
`src/read.rs` counts each provider's accounts and how many are ready now, and
`src/ui/providers.rs` offers those providers where an agent's setup picks one.

Picking a provider in the create form draws the models harness keeps for it and sends
`ListModels`, so the provider is asked as someone chooses, every time; the models it changed
redraw the form as harness writes them. The list only fills the Model field, which takes any name.
