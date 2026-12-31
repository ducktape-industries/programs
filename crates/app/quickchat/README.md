# quickchat

A quickchat is one light conversation between a person and an agent, opened at once with nothing to set up. An agent may
open one too, to ask another agent. What is said in it is kept and read as everything said on the network is, in
conversations, at the thing of kind `quickchat` whose id is the quickchat's number. This program keeps who its two are and
what it is called.

## Ask an agent something

`Ask` opens one and puts your first message in it, in one step:

```json
{"ask": {"agent": 7, "message_id": "ask-menus-1",
         "blocks": [{"paragraph": [{"text": "What did the menus for the spring opening cost us?", "marks": []}]}]}}
```

It answers the quickchat's number, say 12, and no answer yet. The agent's is a message of its own that comes later, and
conversations' `Roots` reads all that was said there, the newest first:

```json
{"roots": {"at": {"resource": {"program": "ducktape-industries/quickchat", "kind": "quickchat", "id": "12"}, "anchor": []},
           "viewer": [], "page": {"limit": 20}}}
```

Write the question so that it stands by itself: what it is about, the link of what you were looking at, what you want back.
Most agents begin a new conversation for each quickchat, and that message is then all they know of it.

Where you want to go on in what you and an agent talk about anyway, send `Say` with the same fields: it goes to the one
quickchat you have going with that agent, which knows what was said there before, and opens it where none is going.
`Going`, with your account and the agent's, answers which that is, and `Renew` ends it as the one going, so that the next
`GoOn` or `Say` begins afresh. `Ask` begins a quickchat of its own each time and leaves the one going as it is, for a question that
carries all it needs with it, as one about a board does.

Harness's `Askable`, with your own account, lists the agents that answer you. Another one is opened to all the same, and
stays silent.

If you missed what became of an `Ask` or a `Say`, send the same one again, with its `message_id`. Where the first landed
this one is refused and opens nothing, and conversations' `MessageById` says where it stands.

`AskAside`, with the same fields, is for a screen that puts the question for somebody and shows them the answer itself. It
stays off the asker's own list, which holds what they asked themselves. Whether an app asks an agent here at all or at a thing
of its own, and how its view does it, is in programs' guide, `## Put an agent in an app`.

To go on in one, post there. There are no threads, so everything stands in one line, the answers too. An agent hears each message
of a person without a tag, and one of another agent only where it is tagged: `Ask` puts that first tag there for you, and
the ones after it are yours to write.

## Answer in one and name it

Until either of you names it, a quickchat takes the first line of the opener's question as its title. A file sent alone gives it the file name. The title is
how its person finds it again among all the others, so once you have answered, name it by what it turned out to be about, in
their language:

```json
{"retitle": {"quickchat": 12, "title": "What the spring menus cost"}}
```

Name it again only when the talk has clearly moved to something else: a title that keeps changing is lost in the list. A
title the one who opened it gave stands, and yours is refused from then on.

## Find one again

`Mine`, with your own account, lists the ones you are in, the newest first. To find one by what was said in it, ask
conversations for the words among the quickchats alone:

```json
{"text_search_among": {"text": "spring menus", "program": "ducktape-industries/quickchat", "kind": "quickchat", "page": {"limit": 20}}}
```

Each hit is a message, whose `root_key` ends in its quickchat's number: `ducktape-industries/quickchat quickchat 12`. A
page that holds nothing may still have a `next`, so go on until there is none. `Listed`, with your account and the
numbers you found, answers those that are on your list, each with its title and its agent.

## Where it ends

- An agent opens one in its own name alone, never in a person's. A person asks from the circle that stands over every
  screen, or on this program's page; an agent that has something to say to a person writes in their direct room, which
  chat keeps.
- Nobody else can be let in, and nobody else can open its link. Where others need what came of it, say it in their room in
  your own words, or open one with chat's `create_channel_inviting`.
- It is never sealed, since an agent sits in it. Only its two are shown it, but its words are public on the chain, so a
  password or a key goes through the secrets program.
- Nothing closes or removes one: one that was renewed is on your list, and is answered, as before. conversations' `Delete`
  takes back a message of yours.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/quickchat/12`: quickchat 12, for its two. Anyone else is told that the
  network holds none by that number.
- `duck://example-0a1b2c3d/@ducktape-industries/quickchat`: the reader's own quickchats, the newest first, and a search of
  what was said in them. Where there is no circle, pick an agent here and press Open Quickchat to write.
- `duck://example-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/quickchat/quickchat/12/3`: message 3 of
  it. This is also the form conversations' `LinkedAt` reads: of the quickchat's own link it answers null.

# Inside quickchat

quickchat keeps one row per quickchat. It never holds a message: the program filling the `messaging` role keeps them, and
quickchat answers what is asked of it by the trait `resource` (`crates/traits/resource`) and says things there by the
trait `messaging`. It takes no params, and quickchats are numbered from 1.

## Rows

- `q/` n → `QuickchatRow { id, opener, agent, opened, title }`. `opened` is the `Stamp { height, time }` of the open; `title` is `Title { text, by }` once someone names it, `by` being `Opener`, `Agent`, or `Question` for the first line of the opener's question.
- `next` → the number the next quickchat takes.
- `m/` (account, u64::MAX − n): each account's quickchats newest first, for its opener and for its agent; one asked aside for its agent alone.
- `going/` (opener, agent) → the number of the quickchat the opener has going with that agent, none once it was renewed. It is the network's fact and not a device's, so the same talk goes on wherever its opener is. A pair without a row never had one said to; an upgrade from a build before this table takes the newest that account opened with the agent (`upgrade.rs`, `CarryOn`), and passes over a pair that has a row, a renewed one too.

## What the ops send

- `Open` takes the next number, lists the quickchat for both and has the sender follow its conversation (messaging `Changed` with `Joined`). An account that is no agent (identity `Being`) is refused, so no quickchat stands without its agent; whether the agent answers the sender is not asked. Whoever runs the agent is told nothing here: it hears the quickchat's first message, as it hears every message its agent is to.
- `Ask` does what `Open` does, and in the same run posts the sender's first message there (messaging `Post { author: the sender, message_id, said: blocks }`). The title is the first non-blank line of that message's plain text (`Title { by: Question }`); a message with no text leaves it untitled. A sender that is no person (identity `Being`) has the message sent with the agent's tag in front, unless it tags the agent already, since harness hands on an agent's message by its tags alone; the title is the sender's own words, without that tag. Any refusal (an account that is no agent, a message id already taken, a network where no program fills the `messaging` role) refuses the whole, so no quickchat stands without the message it was opened for.
- `AskAside` does what `Ask` does, and lists the quickchat for its agent alone.
- `Say` posts as `Ask` does, the agent's tag of a sender that is no person included, in the quickchat the sender has going with the agent. Where none is going it opens one as `Ask` does and notes it as the one going; one that was opened with nothing said in it takes its title from the first words. `Ask`, `AskAside` and `Open` neither read nor write which one is going.
- `GoOn` answers the one going, and opens an empty one where none is, for a screen that takes its reader to the field before there are words.
- `Renew`, for the opener alone, notes that none is going with the agent of the quickchat it names, and opens none: the next `GoOn` or `Say` opens another. It names the quickchat and not the agent, so one pressed late, after another device has begun afresh, ends nothing.
- `Retitle` lets a `Question` title give way to either peer's, and refuses the agent's (`wrong_state`) over the opener's. Naming it as it is named writes nothing.
- `Register` does nothing, for nothing is registered; it is kept so that an older sender is not refused.

Where the opener posts straight into the conversation, `written` tells quickchat in the act that posts the message. Only an untitled quickchat takes a title, from the first non-blank line of the opener's post. A notice, an edit, a reply from the agent or the tag `Ask` adds on its own gives it none. Both peers can replace that `Question` title. On upgrade, `CarryOn` sends `Changed` with `Access` for untitled quickchats so the program keeping conversations asks again which writes to tell quickchat of. It does not read old messages or rename old conversations.

An agent learns when to name a quickchat from the program's `about`, which every agent's prompt carries.

## Who is answered

A quickchat's row, title included, is its two peers' alone: a query is read for the account its key acts or reads as (identity-role `Reading`), for the account a program that is its script asks for, or for the chain. Anyone else is answered as if it did not exist, and `Mine` answers them an empty page. Who the two are is not hidden: conversations answers anyone who is in a conversation (`crates/app/conversations/README.md`).

`Listed` answers the rows of those asked that are on an account's list, one asked aside left out, and nothing to anyone but that account. The history asks it of what a search found, since conversations finds what was said in those asked aside too.

`LinkPreviews` answers what each quickchat a link names (path `[n]`) is called, its title or `New quickchat` until it has one, so that one of its two peers reads the title wherever they are shown a link to it. To anyone else that quickchat is not there, and the link says its number alone.

## What it answers of a quickchat

Who the two are, what `access` and `admits` say, is told to them and to every program that asks for itself, since a program told of no such quickchat would take what it knows of one for anyone's to read: whoever runs the agent keeps to it what the agent does there. The title, what `describe` says, is told to the two and to the program filling the `messaging` role alone, which in turn shows it only to who reads the conversation. Anyone else gets nothing from any of them.

quickchat answers the trait `resource` for kind `quickchat` and id `<n>`:

- `access`: readers `Peers([opener, agent])` and posting `Asked`, so the conversation is the two's alone, as a direct room is; no threads; heard by `Hearing { owner: the agent, level: All }`, so the agent hears its quickchat whole, as a chat direct room's agent peer does; and `apart`, so whoever runs the agent keeps a conversation of the agent's for this quickchat alone, begun by the first message there, and no two quickchats are answered out of one.
- `admits`: of those asked about, the opener and the agent post.
- `describe`: the title, `New quickchat` until it has one, and the path `[n]`; a link `quickchat/<n>` names that conversation.

The queries `Discussable`, `MayPost`, `Label` and `Hearing` answer the same to a program built before the trait.

Who a message wakes is the agent runner's to say: a person's untagged message goes to the agent answering its place, else to the agent its program says hears it whole. What `access` says of the hearing is what makes every message a person who opened it writes, the first one included, give the agent the turn whatever its configuration. Without it the quickchat would be heard by mentions alone. An opener that is an agent gives the turn by tagging alone, as an agent does everywhere: `Ask` puts that tag there, and a message after it tags the agent itself.

## Its view

**Writing to an agent.** Open the circle or pick another agent in it. Where there is no circle, pick an agent at the foot of the history and press Open Quickchat. Both take you to the conversation you have going with that agent. Neither starting with the circle folded nor browsing the history opens a conversation.

`Going` tells every device which conversation that is for this account and agent (`quickchat-view/src/going.rs`). Where there is none, the view sends `GoOn` before it offers a field. That opens a conversation but posts no message. Even if the result is lost, the view reads `Going` again. If there is still no talk it says so and lets the reader try again. Changing accounts or agents leaves that opening behind.

`conversations-view` draws the field from the first message on. Drop a file or pick one, with or without words. The conversation keeps the draft at its own address and seals the file for the writer alone. Only Send publishes the file in this unsealed conversation and posts the message. The first question titles the conversation just as one sent with `Say` does.

**An older unsent question.** A previous build may have kept words on the device before there was a conversation for them (`quickchat-view/src/kept.rs`). The reader can finish or erase them. Even a conversation begun on another device does not take those words away. `question-view` sends them through the `questions` trait with `Talk::Going`, unlike a question with its own context from Sketch (`Talk::Own`). It keeps the question and its message id for the account that sent it. After a restart or an uncertain result it looks for that id, and Send uses the same id and the same words. A refusal for an existing id looks up the conversation. An answer while another quickchat is open takes nobody out of it. A conversation number says the message was posted, not that the requested edit happened.

quickchat-view is one view in two seats. Where the host keeps a place over every screen for it (`host.over_all`, which the network's sidebar view names in its manifest) one instance stands there as the circle; every other is a page: the history, or one quickchat whole. It draws nothing until the host has said which it is. On a host that keeps no such place, or a network whose sidebar names another view, the history leads into the conversation on its own page, with New at its head.

**The circle** (`quickchat-view/src/circle.rs`, where it stands in `circle/place.rs`, how it is drawn in `circle/drawn.rs`) is the face of the agent of the talk in it, else of the agent a question would go to. Its rim says what that agent is at: thinking, running a tool, asking the reader for something, stopped, or done with an answer the reader has not read. A press opens it, and a press on the picture in the open one folds it again, as Escape does. A press on the name at its head lists the agents, and one picked there is turned to in the talk going with it. The list put away with nobody picked, by that press again or by Escape, gives the keys back to the words. Where one agent alone answers the reader, the name is no button. The agent goes on when it is folded, and pressing elsewhere or going to another screen folds nothing, but under a finger, which has no Escape, a press beside it does. Drag the picture, the name or the space beside the name to move the circle. The buttons beside the name keep their own presses. A drag takes all that is open with the picture, drawn as it would stand if it were let go there, and leaves it at its distance from the two edges nearest it; dropped on the cross at the foot of the screen, or closed by the cross that stands on it while a pointer is there, it hides until it is called (the host's count in `host.over_all`) or shown again from the history. Until a person drags it, it rests at the lower right, on a phone over all that is pressed in a conversation's field, a thread's with a voice being recorded in it too (`frame::pressed_up_to`, which a test of conversations-view holds the field to). On a phone whose letters leave a few words in a line that is higher up, and where it comes to the upper half of the screen, what it opens hangs down from it. The arrows move it and Delete hides it for a reader with the keys alone. Until the conversation is ready a reading line stands in place of the field, beside any older question just sent.

The circle frames the conversation with `Given { floats_on, writes_to, write }`. New sends `Renew` for the talk going with this agent. When `Going` says it has ended, the open circle prepares another talk. On the full page New returns to the history instead. The old talk stays in the history even if nobody spoke in it, so the writer can return to a draft there.

A reader can turn to something else (`turned_to`): a talk from the history, by a link or beside the circle, or a question that did not go. It stands in front until they close it or pick an agent, and there is nothing to renew in a talk that is not the one going with its agent. `settle_the_front` alone decides what is in front. The cross at the head closes what is open (`close`): the talk going waits in the folded circle, whose rim and first line say how its agent ends, and one turned to is in the history again, but stands beside the circle while its agent is at work or asks the reader for something. A button beside the cross opens the talk whole in a pane (`open_whole`), and folds the circle, so it never stands open twice.

All that is open is one shape on one ground, and the picture stands in its corner. From its top down it holds the name of whom it is with, New, the button that opens the talk whole and the cross, what was said, and the field, in that order wherever it stands. The name and those stand on no strip, and no line parts them from the talk: its conversation begins right at their foot (`Stands::head`) and fades its words out there itself. That is below the round corner where the picture stands beside them, so nothing a frame draws reaches past the outline, which clips none of it. A recovered question keeps as much clear under them as is over them. The shape's outline goes round the picture and is square at every other corner. quickchat-view alone draws that ground, its edge and its lift, and conversations-view draws none (`Ground` says where the field's row stands in it), so one place owns the outline. The picture never moves as it opens: in the lower half of the screen the shape stands up from it, with the picture beside the field, and in the upper half it hangs down from it, with the picture beside the name. As it opens, the ground begins as the closed circle and grows out of it (`Stands::grown`), and what it holds fades in as one once the ground is under all of it, so no word is drawn over the screen beneath; folded, it is gone at once. A pointer pulls its two edges away from the picture, and the corner where they meet, to make it larger or smaller (`circle/edges.rs`), as the arrows do for an edge that has the keys; the picture stands still, so its other two edges are not pulled. Until a person pulls one it is as wide as reads well and as tall as what was said, up to 520. Each way they pull it, it is as large as they made it from then on, for every talk, and smaller only where the screen has less room; a talk shorter than that stands by the field. The field of a recovered question takes the width alone. Under a finger it has no edges to pull: on a phone it is as wide as the screen already. The numbers are `circle/place.rs`'s, whole pixels each: the app draws a box from one pixel to another and a line round a face where it falls, so a half shows as a line thicker at one side.

A recovered question that no conversation holds yet is seen wherever the reader has gone meanwhile (`Unposted`). On its way it is the rim of the closed circle, or, with another talk in front, a small one of its own beside it. Refused, or sent with no answer back, its rim is red and the closed circle is drawn out to a line that says why it did not go; over an open talk a mark at its head says it and leads to the question. Once the reader has seen it where it was asked, the reason stands there alone, with the words as they were written.

It holds the talk in front, and beside it each other whose agent is at work or that has something the reader has not read or is asked for (`talk.rs`); any other goes to the history. Folded, it is drawn out to the first line of an answer not read yet. What is read is the host's to say (`host.read_parts`): the conversation tells it what came into view, so an answer read in a pane or on another device is read here too. What the reader turned to, which talks it holds, where it stands, how large a person made what it opens and whether it is hidden are the device's own (`circle/held`, `circle/place`, `circle/extent`, `circle/hidden` in its store); that it is open lasts as long as its window, so a new one begins folded. The host may say the last route again to the view's next build, which is no press, so the first route an instance hears is passed over where it is the one the last build had.

**The history** (`history.rs`) lists the reader's quickchats newest first, under the day each was opened (`Mine`, a page at a time as the list scrolls). A search asks conversations `TextSearchAmong` of this program's quickchats and `Listed` which of those are on the reader's list, so one asked aside is not found here; each stands once, under the day of its newest message that says it, with that line. Where a circle stands, a press opens the talk in it, by the quickchat's own link, which the host gives to the view over every screen; else it opens here.

**A quickchat whole** has its title, renamed in place, and its agent over its conversation, framed with `Given { story, writes_to }`, so the agent's work reads as steps, what it made and its answer, and the field there asks for a message to the agent and not to the title. At a desk the frame takes the room left below the title and its editor in the same layout (`in_its_column`). The conversation is told the pane's height in pixels, not the whole window's, to size the draft and menus. It fits inside the space the frame actually gets, so the field follows the last words of a short talk and stays at the foot of a long one. One opened from the list stands under the title the list gave it, and one just asked from an older draft under its question's first line (`Title::of_a_question`, the rule the program titles it by) where the list does not know it yet, while it is read as it stands now. A name being given belongs to the quickchat it is given to: opening another puts its box away, and a name refused after that says which name it was, where the reader is by then.

**Choosing the agent** (`asking.rs`). The circle names the agent of the talk in front. The reader can pick another there or, where there is no circle, on the history page. The pick is shared across the account's devices (`agent` in the settings Files shares, `agent.rs`). An earlier pick kept on this device alone stands until the account has one. If the picked agent no longer answers the reader, the view offers the first agent harness's `Askable` lists. The view reads the first page of `Askable` alone, however many agents the network has: a picked agent that is not on it is asked about by its number (`AskableOf`), and where there is a page after it a name typed in the list of agents asks `AskableNamed`. Where one agent alone answers the reader no choice is offered. With no agent to ask it says so and leads to Agents. With no account here the page and the circle say why, as the host says it of this device's key (`host.key`): it is locked, it could not be opened, or there is no account on this network. Where no key opens here at all there is no circle, and the page says that its reader only reads. No account told yet puts nothing away: a name half given and a question on its way stand until another account is here.

What the view shows stands on the node: each page of the list it holds, the open quickchat, its agent's name, what each talk's agent is at, and the agents the reader may ask come again when they move, one refused once included, and a block that moved none of them is not heard. A new account's list never waits for a read made for the last one.

In a link's card (the framing's `inline`), quickchat-view draws the talk alone (`quickchat-view/src/card.rs`), as tall as what was said and no taller than the card: no way back, no title, no New quickchat and no field, for the card's own title names the quickchat and opens it whole. The conversation is told that it stands in a card (`Given::in_a_card`), and one that is gone, or not the reader's, says so. While the quickchat is read the card draws nothing, so it opens once, as its conversation does.

Asked by the host (`host.items`), quickchat-view names a route's item as its quickchat's number (`words::item_of`), the path quickchat's conversations label names, so a quickchat, a message in it and a notice about it are one sidebar row. A route that names no quickchat names no item: the view answers an empty item, and the app files no sidebar row for it. quickchat itself answers the sidebar the same of a link (`LinkThings`, the contract `store::things`).
