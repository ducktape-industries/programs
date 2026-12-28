# quickchat

A quickchat is one light conversation between one person and one agent, opened at once with no room to create or name. One asked with a first message opens titled with that message's first line, and its agent may rename it after its first answer, so a person's list of quickchats stays readable without anyone titling them. quickchat keeps one row per quickchat; its messages are the conversations program's conversation at `quickchat/<n>`, which quickchat never holds: it answers the hooks conversations asks.

## Params

None. Quickchats are numbered from 1.

## Rows

- `q/` n → `QuickchatRow { id, opener, agent, opened, title }`. `opened` is the `Stamp { height, time }` of the open; `title` is `Title { text, by }` once someone names it, `by` being `Opener`, `Agent`, or `Question` for the first line of the message it was asked with.
- `next` → the number the next quickchat takes.
- `m/` (account, u64::MAX − n): each account's quickchats newest first, for its opener and for its agent.

## Ops

- `Open { agent }`, any account: the sender opens a quickchat with `agent`. It takes the next number, is listed for both, and the sender follows its conversation (conversations `Follow`). quickchat sends harness `OpenThread { agent, place: quickchat/<n> }`, so a conversation of the agent's own is bound to this quickchat alone, or, for an agent whose configuration keeps one conversation, that one conversation hears it as it hears every place. harness's refusal (an account that is no agent) refuses the open, so no quickchat stands without its agent. Returns the number.
- `Ask { agent, message_id, blocks }`, any account: what `Open` does, and in the same run quickchat relays the sender's first message to conversations (`Relay { author: the sender, write: Post { blocks, message_id } }`), and the quickchat opens titled with the first non-blank line of that message's plain text (`Title { by: Question }`); a message with no text leaves it untitled. A sender that is no person (identity `Being`) has the message sent with the agent's tag in front, unless it tags the agent already, since harness hands on an agent's message by its tags alone and the agent asked would else never have the turn; the title is the sender's own words, without that tag. Either refusal (an account that is no agent, a message id conversations already holds) refuses the whole, so no quickchat stands without the message it was opened for, and a resend under the same message id is refused rather than opening a second quickchat. Returns the number.
- `Retitle { quickchat, title }`, the quickchat's opener or its agent: names it. A blank title is refused. A `Question` title gives way to either peer's name. Once the opener has named it, the agent's `Retitle` is refused (`wrong_state`), so a name the person gave stays. Naming it as it is named writes nothing.
- `Register`, any account: sends conversations the same `Register`, `RegisterHearing` and `Switch` as init. An upgrade sends them itself, so nobody has to.

An agent learns when to name a quickchat from the program's `about`, which every agent's prompt carries: after its first answer in a quickchat, and again only when the topic has clearly changed. Its title until then is the first line it was asked with; a quickchat opened by `Open`, with no first message, stays `New quickchat` until a peer names it.

## Queries

A quickchat's row, title included, is its two peers' alone: a query is read for the account its key acts or reads as (identity-contract `Reading`), for the account a program that is its script asks for, or for the chain. Anyone else is answered as if it did not exist. Who the two are is not hidden: conversations answers anyone who is in a conversation (`crates/app/conversations/README.md`).

- `Quickchat { quickchat }`: its row, or null.
- `Mine { account, page }`: a page of the quickchats the account opened or is the agent of, newest first; empty for anyone but that account.
- `Titles { quickchats }`: each asked quickchat's title in the order asked, null for one not named yet; one that does not exist, or whose reader is no peer, is left out.

## Its conversation

The hooks below answer conversations and the two peers; anyone else gets nothing from them. conversations in turn shows a label only to who reads the conversation.

At init quickchat sends conversations `Register` with three hooks for kind `quickchat` and id `<n>`, `RegisterHearing` with its hearing hook, and `Switch { Threads, on: false }`, so its conversations take no thread replies:

- `Discussable` answers readers `Peers([opener, agent])` and posting `Asked`, so the conversation is the two's alone, as a direct room is.
- `MayPost` answers whether the sender is the opener or the agent.
- `Label` answers the title, `New quickchat` until it has one, and the path `[n]`.
- `Hearing` answers `Hearing { owner: the agent, level: All }`: the agent hears its quickchat whole, as a chat direct room's agent peer does.

Who a message wakes is harness's turn: a person's untagged message goes to the agent answering its place, else to the agent its program says hears it whole. `OpenThread` makes the agent answer the quickchat only when it binds a conversation there; for an agent that keeps one conversation it binds nothing. The hearing hook is what makes every message a person who opened it writes, the first one included, give the agent the turn whatever its configuration. Without it conversations would leave the quickchat heard by mentions alone. An opener that is an agent gives the turn by tagging alone, as an agent does everywhere: `Ask` puts that tag there, and a message after it tags the agent itself.

## Its view

`quickchat-ask` sends the same first message from Quickchat and from a contextual composer such as Sketch. The composer supplies the chosen agent and the question. It holds the question whole, by the account that asked, until its outcome is known: if the result is uncertain, Send sends that same question under the same message id, whatever the draft says by then, and a refusal for an existing id looks up that conversation. quickchat-view keeps the words, and once they went out the question with its message id, in the device's store until it is posted (`quickchat-view/src/kept.rs`), so after the app was closed the question is there again, is looked for under its id, and goes again only under that id. A question answered while another quickchat is open takes nobody out of it: refused, it says so there. A conversation number establishes that the message was posted, not that the requested edit happened.

quickchat-view draws the reader's quickchats newest first (`Mine`, read a page at a time by its cursor as the list scrolls) beside the open one, whose header holds its title, renamed in place, and its agent over its conversation, framed with `Given { story, writes_to }`, so the agent's work reads as steps, what it made and its answer, and the field there asks for a message to the agent and not to the title. One opened from the list stands under the title the list gave it, and one just asked under its question's first line (`Title::of_a_question`, the rule the program titles it by), while it is read as it stands now. What the view shows stands on the node: each page of the list it holds, the open quickchat, its agent's name and the agents the reader may ask come again when they move, one refused once included, and a block that moved none of them is not heard. The notifier's list and titles stand the same way, and a new account's list never waits for a read made for the last one. A name being given belongs to the quickchat it is given to: opening another puts its box away, and a name refused after that says which name it was, where the reader is by then. With no account here the list and the composer say why, as the host says it of this device's key (`host.key`): it is locked, it could not be opened, or there is no account on this network; while the key opens they are still reading. No account told yet puts nothing away: a name half given and a question on its way stand until another account is here. With no quickchat open, or after New quickchat, a composer sends `Ask` to the agent the reader picked with its agent chip, one pick for all of the account's devices (`agent` in the settings Files shares, `quickchat-view/src/agent.rs`; one an earlier build kept on a device alone is offered there and stands until the account holds one), while it still answers the reader, else to the first agent harness's `Askable` lists. The view reads the first page of `Askable` alone, however many agents the network has: a picked agent that is not on it is asked about by its number (`AskableOf`), and where there is a page after it the choice holds a field whose typed name asks `AskableNamed`. Where one agent alone answers the reader there is no chip: the field and the line under it name that agent. With no agent to ask it says so and sends nothing. Under a finger the view shows one thing at a time: the list with the composer under it, or the open quickchat with a way back to the list; the question has a line of its own there, over the agent chip and Send, and where there is no chip the line that names the agent stands beside Send in its place.

In a link's card (the framing's `inline`), quickchat-view draws the talk alone (`quickchat-view/src/card.rs`), as tall as what was said and no taller than the card: no way back, no title, no New quickchat and no field, for the card's own title names the quickchat and opens it whole. The conversation is told that it stands in a card (`Given::in_a_card`), and one that is gone, or not the reader's, says so. While the quickchat is read the card draws nothing, so it opens once, as its conversation does.

Asked by the host (`host.items`), quickchat-view names a route's item as its quickchat's number (`words::item_of`), the path quickchat's conversations label names, so a quickchat, a message in it and a notice about it are one sidebar row. A route that names no quickchat names no item: the view answers an empty item, and the app files no sidebar row for it. Its notifier answers the sidebar's `notify.items_of` with the same function, with no pane open.
