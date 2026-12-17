# Agents view

`harness-view` ships in the harness program. The app renders its view tree.

## Home

On desktop the default and restored list open with Stats. Wide windows put the
list on the left. Narrow windows stack the two scrolling panes with Stats first.
Choosing an agent opens its details. Back or pressing the selected row in the
docked list returns to Stats. On phones the list opens first, with a separate
Stats tab. Explicit links and restored details keep their destination.

## Model accounts

`src/accounts.rs` reads the accounts and their order from model, and asks ownership
whether the reader belongs to model's owners group. It keeps the account draft and
handles each press. An account added is sealed by the host for the node chosen and for
the program whose slots listed that node, by the id programs names it on this network,
since a node opens a sealed value only for that program. `src/ui/accounts.rs` turns those results into the same account
names, states, available moves, sign-in and removal actions for both layouts.

The desktop section places actions beside each account. On a phone,
`src/ui/phone/accounts.rs` owns the page title and the scrolling body. The explanation
and form use the width between the list insets. Account kinds and nodes are vertical
choices. Each account's text and sign-in action sit above separate Up, Down and Remove
positions. An unavailable move leaves its position empty, not a button.
