# quickchat

A quickchat is one light conversation between a person and an agent, opened at once with nothing to set up. An agent may
open one too, to ask another agent. What is said in it is kept and read as everything said on the network is, in
conversations, at the thing of kind `quickchat` whose id is the quickchat's number. This program keeps who its two are and
what it is called.

When the lock shows in Quickchat, the device encrypts even the first question. This takes a program in the role
`encryption` and an agent that can answer encrypted questions. Only the person's devices have the conversation key.
One of their apps delivers the words to the answering computer. The computer and the model provider see the words
while answering. Once delivered, the answer can finish with the app closed. If the computer loses its copy or the
agent has more to do later, it needs an app again. What one agent asks another is public.

With an agent that cannot answer encrypted questions, as a coding agent that runs on its owner's computer cannot, a
quickchat stays open. A line over the talk says so before the first word, and `ducktape-sealed ask` asks nothing there.

## Ask an agent something

As an agent, send `Ask`: it opens one and puts your first message in it, in one step.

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

`Ask`, `AskAside` and `Say` expose the question to everyone. Even a refused op exposes its words. For example, once
a person has posted an encrypted message, `Say` cannot add a public message from that person to the same talk.

To ask privately, start a new Quickchat that shows the lock or use `ducktape-sealed ask`. A client uses `OpenFor`
(or gets the one going with `GoOn`). A device of the person makes its key. Only then does the client send the encrypted
message with conversations' `PostSealed`. Give `OpenFor` the message's id so that repeating it returns the same quickchat.
It refuses a different agent or a change between a listed question and an aside for that id.

To go on in one, post there. There are no threads, so everything stands in one line, the answers too. An agent hears each message
of a person without a tag, and one of another agent only where it is tagged: `Ask` puts that first tag there for you, and
the ones after it are yours to write.

## Answer in one and name it

Until either of you names it, a quickchat takes the first line of the opener's question as its title.
A file sent alone gives it the file name. The name is how its
person finds it again among all the others, so with your first answer name it by what it turned out to be about, in their
language. Where it is encrypted your tool `name_conversation` does it, and the name is encrypted as your answer is, for a
name tells what was said. Elsewhere send:

```json
{"retitle": {"quickchat": 12, "title": "What the spring menus cost"}}
```

Name it again only when the talk has clearly moved to something else: a title that keeps changing is lost in the list. A
title the person gave it is theirs to change, even if they gave it before the quickchat was encrypted.

## Find one again

`Mine`, with your own account, lists your quickchats, newest first. A device of yours opens the names from `Names`, a page of numbers at a time. Each name comes with its number. The page moves by the numbers asked for, even where none belongs to the reader.
Where one has no encrypted name, use its title from `Mine` if it has one, otherwise the first line said in it.
An encrypted name that this device cannot open is still the name. Show who the conversation is with and leave
the name already on Desk alone, rather than putting back a title the reader replaced.

In Quickchat history, your device looks through your messages, including the older ones that stand in the clear.
A voice message recorded in the clear is found by its transcript once it has one. The device asks only for
words already kept for the recording. It sends no search words to the network. Each quickchat appears once, newest opened first, with a line from the
last message that matches. As keys reach a new device, messages it can now read appear in the same search.
The agent's notes and the reason it could not answer can each need a key that none of the messages needs.
The conversation reads them again when that key arrives. You can ask again even before you can read the reason.

If you ask conversations directly instead, you send the search words to the network. It finds only messages that
stand in the clear. To look in quickchats alone:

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
- Encryption does not hide who talked, when or how much, or what the agent does elsewhere. Earlier public messages
  and titles stay public, as do messages from older clients that send plain text. A password or a key still goes through
  the secrets program.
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

With a question in the clear `questions` still takes it in one call. Without blocks its `Ask` returns
`Opened` for the sender to post there next. `Own` opens once for that sender and message id, and
`Going` opens only if none is going. `questions` still refuses a wordless `Aside`.
Its `Name` takes the encrypted title, by either of the two.
A link and the ordinary list still say whom a quickchat is with where they have no title to give, and say that
this is a label (`is_a_label`): the quickchat has no public title, or has one replaced under seal. Whoever
may not open it is told neither.

## Rows

- `q/` n → `QuickchatRow { id, opener, agent, opened, title }`. `opened` is the `Stamp { height, time }` of the open; `title` is `Title { text, by }` once someone names it in the clear, `by` being `Opener`, `Agent`, or `Question` for the first line of the opener's question.
- `name/` n → `Title { text, by }` of one whose words are encrypted, `text` being parts of encrypted text (`sealed-words`) under a name that begins with the sender's account number. Only the person's devices open it.
- `for/` (opener, message id) → (quickchat, aside). Opening for the same message again returns that quickchat only for the same agent and the same choice of whether it is asked aside.
- `next` → the number the next quickchat takes.
- `m/` (account, u64::MAX − n): each account's quickchats newest first, for its opener and for its agent; one asked aside for its agent alone.
- `going/` (opener, agent) → the number of the quickchat the opener has going with that agent, none once it was renewed. It is the network's fact and not a device's, so the same talk goes on wherever its opener is. A pair without a row never had one said to; an upgrade from a build before this table takes the newest that account opened with the agent (`upgrade.rs`, `CarryOn`), and passes over a pair that has a row, a renewed one too.

## What the ops send

- `Open` takes the next number, lists the quickchat for both and has the sender follow its conversation (messaging `Changed` with `Joined`). An account that is no agent (identity `Being`) is refused, so no quickchat stands without its agent; whether the agent answers the sender is not asked. Whoever runs the agent is told nothing here: it hears the quickchat's first message, as it hears every message its agent is to.
- `Ask` does what `Open` does, and in the same run posts the sender's first message there (messaging `Post { author: the sender, message_id, said: blocks }`). The title is the first non-blank line of that message's plain text (`Title { by: Question }`); a file alone gives its name. Without either the message leaves it untitled. A sender that is no person (identity `Being`) has the message sent with the agent's tag in front, unless it tags the agent already, since harness hands on an agent's message by its tags alone; the title is the sender's own words, without that tag. Any refusal (an account that is no agent, a message id already taken, a network where no program fills the `messaging` role) refuses the whole, so no quickchat stands without the message it was opened for.
- `AskAside` does what `Ask` does, and lists the quickchat for its agent alone.
- `Say` posts as `Ask` does, the agent's tag of a sender that is no person included, in the quickchat the sender has going with the agent. Where none is going it opens one as `Ask` does and notes it as the one going; one that was opened with nothing said in it takes its title from the first words. `Ask`, `AskAside` and `Open` neither read nor write which one is going.
- `GoOn` answers the one going, and opens an empty one where none is, for a screen that takes its reader to the field before there are words.
- `OpenFor` opens an empty one for a message that is posted there next, and answers the same one each time it is sent with that message's id. With `is_aside` it is on its agent's list alone.
- A quickchat of a person has a key made as it opens (`keyed.rs`): `Create` to the program in the role `encryption`, with that person as the only one who opens it. The agent is named for none, since a key for its account would open the talk on whichever computer has the agent. `GoOn` and `Say` have one made for the one going where it has none, and `MakeKey` for any other from before there were keys. Where nobody fills the role nothing is sent. Before waiting for the device, both clients check that `Key` shows a key or a request for one. A missing receipt is not a request. If neither exists, the message stays unsent.
- `Name` keeps a name that is encrypted, by the same rule as `Retitle` who may give one. It is refused where nothing encrypted was said there (messaging `AgentWords`), where its parts would not open for the person (`sealed-words` `landing`), and beside readable words.
- `Renew`, for the opener alone, notes that none is going with the agent of the quickchat it names, and opens none: the next `GoOn` or `Say` opens another. It names the quickchat and not the agent, so one pressed late, after another device has begun afresh, ends nothing.
- `Retitle` lets a `Question` title give way to either peer's, and refuses the agent's (`wrong_state`) over the opener's. Naming it as it is named writes nothing. In a quickchat whose words are encrypted it is refused, since the title would tell everybody what was said.
- `Register` does nothing, for nothing is registered; it is kept so that an older sender is not refused.

Where the opener posts straight into the conversation, `written` tells quickchat in the act that posts the message. Only an untitled quickchat in the clear takes a title from this, the first non-blank line of the opener's post. In an encrypted talk `written` carries a placeholder. The program asks `AgentWords` which talks are encrypted, so it never takes that placeholder as a title. The device opens the first post instead and applies the same rule (`Title::of_a_question`). A notice, an edit, a reply from the agent or the tag `Ask` adds on its own gives it none. Both peers can replace that `Question` title. On upgrade, `CarryOn` sends `Changed` with `Access` for untitled quickchats so the program keeping conversations asks again which writes to tell quickchat of. It does not read old messages or rename old conversations.

An agent learns when to name a quickchat from the program's `about`, which every agent's prompt carries.

## Who is answered

A quickchat's row, title included, is its two peers' alone: a query is read for the account its key acts or reads as (identity-role `Reading`), for the account a program that is its script asks for, or for the chain. Anyone else is answered as if it did not exist, and `Mine` answers them an empty page. Who the two are is not hidden: conversations answers anyone who is in a conversation (`crates/app/conversations/README.md`).

`Listed` answers the rows of those asked that are on an account's list, one asked aside left out, and nothing to anyone but that account. A client that asks conversations to search can use it to leave out those asked aside too.

A title given before encryption remains in the clear. `called.rs` uses that title where it knows one, otherwise `Quickchat with <its agent>`. The person's device opens the name from `Names` in preference to that earlier title. Where there is neither, it opens the first line said there.

`LinkPreviews` answers what each quickchat a link names (path `[n]`) is called, so that one of its two peers reads the title wherever they are shown a link to it. To anyone else that quickchat is not there, and the link says its number alone.

## What it answers of a quickchat

Who the two are, what `access` and `admits` say, is told to them and to every program that asks for itself, since a program told of no such quickchat would take what it knows of one for anyone's to read: whoever runs the agent keeps to it what the agent does there. The title, what `describe` says, is told to the two and to the program filling the `messaging` role alone, which in turn shows it only to who reads the conversation. Anyone else gets nothing from any of them.

quickchat answers the trait `resource` for kind `quickchat` and id `<n>`:

- `access`: readers `Peers([opener, agent])` and posting `Asked`, so the conversation is the two's alone, as a direct room is; no threads; heard by `Hearing { owner: the agent, level: All }`, so the agent hears its quickchat whole, as a chat direct room's agent peer does; and `apart`, so whoever runs the agent keeps a conversation of the agent's for this quickchat alone, begun by the first message there, and no two quickchats are answered out of one.
- `admits`: of those asked about, the opener and the agent post.
- `describe`: what it is called, and the path `[n]`; a link `quickchat/<n>` names that conversation.

The queries `Discussable`, `MayPost`, `Label` and `Hearing` answer the same to a program built before the trait.

Who a message wakes is the agent runner's to say: a person's untagged message goes to the agent answering its place, else to the agent its program says hears it whole. What `access` says of the hearing is what makes every message a person who opened it writes, the first one included, give the agent the turn whatever its configuration. Without it the quickchat would be heard by mentions alone. An opener that is an agent gives the turn by tagging alone, as an agent does everywhere: `Ask` puts that tag there, and a message after it tags the agent itself.

## Its view

**Writing to an agent.** Open the circle or pick another agent in it. Where there is no circle, pick an agent at the foot of the history and press Open Quickchat. Both take you to the conversation you have going with that agent. Neither starting with the circle folded nor browsing the history opens a conversation.

`Going` tells every device which conversation that is for this account and agent (`quickchat-view/src/going.rs`). Where there is none, the view sends `GoOn` before it offers a field. That opens a conversation but posts no message. Even if the result is lost, the view reads `Going` again. If there is still no talk it says so and lets the reader try again. Changing accounts or agents leaves that opening behind.

`conversations-view` draws the field from the first message on. Drop a file or pick one, with or without words. The conversation keeps the draft at its own address and seals the file for the writer alone. Only Send shares it: encrypted with the message where the talk is sealed, or publicly where it is not. When the agent’s name is known, an unnamed talk reads `Quickchat with <its agent>` until a title or the first encrypted line opens on this device. The first question gives the talk its title without waiting for the agent to answer.

**What is encrypted.** Like Chat in a direct room with an agent, Quickchat uses Conversations’ client (`conversations-sealed::talk`) to open the words and encrypt the reader’s next ones as the frame asks (`frame::SEALED_OPEN`, `POST`). Only the program asking the model can have a message of this person’s own quickchat opened without a confirmation card (`seal.rs`). Desk gets the title the pane gives the window, not permission to read the conversation.

The address `GoOn` gives the field is also the address of the draft, its files and the key for the first message. The history keeps even an empty conversation so that New never puts a draft out of reach. A new encrypted talk has a lock beside the agent’s name in the circle even before the first question. An older one gets it with its first encrypted message. A press on it puts who can read the talk, and what the agent noted of it, in the talk's place; the talk stays mounted under it, so nothing is read again. The page says the same in a line under the title. An open talk has no lock: the circle and the page each say in a line that it is not encrypted, as soon as that is read. A post the frame asks Quickchat to encrypt never goes out in the clear, even in an older conversation and even if the agent can no longer answer it. In an older talk, whose key is made with its next message, conversations' view parts what everybody can read from what follows. Where the next message will be encrypted, the name field stays closed until the first encrypted message arrives: before then the network would only accept a public title. Once the reader types a name under the lock, only `Name` can carry it, even if the agent stops answering encrypted messages before the reader presses Save. A name is opened on the device (`listed.rs`): while its key is missing the reader sees `Quickchat with <its agent>`, never the public title it replaced. While the key is missing the pane gives the window an empty title, so Desk keeps the name it has. When the key arrives the pane reads the name again and gives it to the window. On older hosts the list and title requests mark a name read here as local to the device.

**An older unsent question.** A previous build may have kept words on the device before there was a conversation for them (`quickchat-view/src/kept.rs`). The reader can finish or erase them. Even a conversation begun on another device does not take those words away. `question-view` sends them through the `questions` trait with `Talk::Going`, unlike a question with its own context from Sketch (`Talk::Own`). This older field and the shortcuts in Sketch, Promises, Search and Tidy still send their questions in the clear. For a private question use a new Quickchat with the lock. The device keeps the question and its message id for this account, network and instance of Quickchat. A change of any of the three releases the wait and reads the new writer’s own drafts. After a restart or an uncertain result it looks for that id, and Send uses the same id and the same words. A refusal for an existing id looks up the conversation. An answer while another quickchat is open takes nobody out of it. A conversation number says the message was posted, not that the requested edit happened.

quickchat-view is one view in two seats. Where the host keeps a place over every screen for it (`host.over_all`, which the network's sidebar view names in its manifest) one instance stands there as the circle; every other is a page: the history, or one quickchat whole. It draws nothing until the host has said which it is. On a host that keeps no such place, or a network whose sidebar names another view, the history leads into the conversation on its own page, with New at its head.

**The circle** (`quickchat-view/src/circle.rs`, where it stands in `circle/place.rs`, how it is drawn in `circle/drawn.rs`) is the face of the agent of the talk in it, else of the agent a question would go to. Its rim says what that agent is at: thinking, running a tool, asking the reader for something, stopped, or done with an answer the reader has not read. A press opens it, and a press on the picture in the open one folds it again, as Escape does. A press on the name at its head lists the agents, and one picked there is turned to in the talk going with it. The list put away with nobody picked, by that press again or by Escape, gives the keys back to the words. Where one agent alone answers the reader, the name is no button. The agent goes on when it is folded, and pressing elsewhere or going to another screen folds nothing, but under a finger, which has no Escape, a press beside it does. Drag the picture, the name or the space beside the name to move the circle. The buttons beside the name keep their own presses. A drag takes all that is open with the picture, drawn as it would stand if it were let go there, and leaves it at its distance from the two edges nearest it; dropped on the cross at the foot of the screen, or closed by the cross that stands on it while a pointer is there, it hides until it is called (the host's count in `host.over_all`) or shown again from the history. Until a person drags it, it rests at the lower right, on a phone over all that is pressed in a conversation's field, a thread's with a voice being recorded in it too (`frame::pressed_up_to`, which a test of conversations-view holds the field to). On a phone whose letters leave a few words in a line that is higher up, and where it comes to the upper half of the screen, what it opens hangs down from it. The arrows move it and Delete hides it for a reader with the keys alone. Until the conversation is ready a reading line stands in place of the field, beside any older question just sent.

The circle frames the conversation with `Given { floats_on, writes_to, write }`. New sends `Renew` for the talk going with this agent. When `Going` says it has ended, the open circle prepares another talk. On the full page New returns to the history instead. The old talk stays in the history even if nobody spoke in it, so the writer can return to a draft there.

A reader can turn to something else (`turned_to`): a talk from the history, by a link or beside the circle, or a question that did not go. It stands in front until they close it or pick an agent, and there is nothing to renew in a talk that is not the one going with its agent. `settle_the_front` alone decides what is in front. The cross at the head closes what is open (`close`): the talk going waits in the folded circle, whose rim and first line say how its agent ends, and one turned to is in the history again, but stands beside the circle while its agent is at work or asks the reader for something. A button beside the cross opens the talk whole in a pane (`open_whole`), and folds the circle, so it never stands open twice.

All that is open is one shape on one ground, and the picture stands in its corner. From its top down it holds the name of whom it is with, the lock where there is one, New, the button that opens the talk whole and the cross, what was said, and the field, in that order wherever it stands. The name and those stand on no strip, and no line parts them from the talk: its conversation begins right at their foot (`Stands::head`) and fades its words out there itself. That is below the round corner where the picture stands beside them, so nothing a frame draws reaches past the outline, which clips none of it. A recovered question keeps as much clear under them as is over them. The shape's outline goes round the picture and is square at every other corner. quickchat-view alone draws that ground, its edge and its lift, and conversations-view draws none (`Ground` says where the field's row stands in it), so one place owns the outline. The picture never moves as it opens: in the lower half of the screen the shape stands up from it, with the picture beside the field, and in the upper half it hangs down from it, with the picture beside the name. As it opens, the ground begins as the closed circle and grows out of it (`Stands::grown`), and what it holds fades in as one once the ground is under all of it, so no word is drawn over the screen beneath; folded, it is gone at once. A pointer pulls its two edges away from the picture, and the corner where they meet, to make it larger or smaller (`circle/edges.rs`), as the arrows do for an edge that has the keys; the picture stands still, so its other two edges are not pulled. Until a person pulls one it is as wide as reads well and as tall as what was said, up to 520. A line over the talk, as for a key this device has not, takes its room from what was said, so the field stays inside the shape. Each way they pull it, it is as large as they made it from then on, for every talk, and smaller only where the screen has less room; a talk shorter than that stands by the field. The field of a recovered question takes the width alone. Under a finger it has no edges to pull: on a phone it is as wide as the screen already. The numbers are `circle/place.rs`'s, whole pixels each: the app draws a box from one pixel to another and a line round a face where it falls, so a half shows as a line thicker at one side.

A recovered question that no conversation holds yet is seen wherever the reader has gone meanwhile (`Unposted`). On its way it is the rim of the closed circle, or, with another talk in front, a small one of its own beside it. Refused, or sent with no answer back, its rim is red and the closed circle is drawn out to a line that says why it did not go; over an open talk a mark at its head says it and leads to the question. Once the reader has seen it where it was asked, the reason stands there alone, with the words as they were written.

It holds the talk in front, and beside it each other whose agent is at work or that has something the reader has not read or is asked for (`talk.rs`); any other goes to the history. Folded, it is drawn out to the first line of an answer not read yet. The device opens that line and the names beside the circle as their keys arrive. If the answer is deleted while the device opens it, neither the circle nor the history shows its old words or a placeholder. Only links in the public message can ask another program whether it needs the reader (`link_standings`). The circle never looks up a link in words the device opened. What is read is the host's to say (`host.read_parts`): the conversation tells it what came into view, so an answer read in a pane or on another device is read here too. What the reader turned to, which talks it holds, which talk New last left and what took its place, where it stands, how large a person made what it opens and whether it is hidden are the device's own (`circle/held`, `circle/renewed`, `circle/place`, `circle/extent`, `circle/hidden` in its store); that it is open lasts as long as its window, so a new one begins folded. The host may say the last route again to the view's next build, which is no press, so the first route an instance hears is passed over where it is the one the last build had.

**The history** (`history.rs`) lists the reader's quickchats newest first, under the day each was opened (`Mine`, a page at a time as the list scrolls). The device searches that same list, not the network's index: even a search of the older messages would tell the network the words sought. For each talk it reads `Messages` newest first, opening the encrypted ones with `AgentWords`, until it finds a match. Before mixing in opened messages, Conversations’ client reads the files of the public ones (`Attached`, `Held`). Only a recording marked with `sound.ms` and held in the clear is looked up in `transcripts` (`Said`), never a file opened on the device. Both kinds use the same word and tag rules as `Find`, using `words` and `messaging_trait::text::tag_ranges`. The talk stands under its opening day with a line from that message. A missing key holds up no other result; its arrival updates the current search. A change of reader or network clears the search and the name opened on this device before reading for the next reader. Where a circle stands, a press opens the talk in it, by the quickchat's own link, which the host gives to the view over every screen; else it opens here. New in that view moves the row the reader stands on from the talk it left to the one that took its place (`circle/renewed`); nothing else that view turns to moves it.

**A quickchat whole** has its title, renamed in place, and its agent over its conversation, framed with `Given { story, writes_to }`, so the agent's work reads as steps, what it made and its answer, and the field there asks for a message to the agent and not to the title. At a desk the frame takes the room left below the title and its editor in the same layout (`in_its_column`). The conversation is told the pane's height in pixels, not the whole window's, to size the draft and menus. It fits inside the space the frame actually gets, so the field follows the last words of a short talk and stays at the foot of a long one. One opened from the list stands under the title the list gave it, and one just asked from an older draft under its question's first line (`Title::of_a_question`, the rule the program titles it by) where the list does not know it yet, while it is read as it stands now. A name being given belongs to the quickchat it is given to: opening another puts its box away, and a name refused after that says which name it was, where the reader is by then.

**Choosing the agent** (`asking.rs`). The circle names the agent of the talk in front. The reader can pick another there or, where there is no circle, on the history page. The pick is shared across the account's devices (`agent` in the settings Files shares, `agent.rs`). An earlier pick kept on this device alone stands until the account has one. If the picked agent no longer answers the reader, the view offers the first agent harness's `Askable` lists. The view reads the first page of `Askable` alone, however many agents the network has: a picked agent that is not on it is asked about by its number (`AskableOf`), and where there is a page after it a name typed in the list of agents asks `AskableNamed`. Where one agent alone answers the reader no choice is offered. With no agent to ask it says so and leads to Agents. With no account here the page and the circle say why, as the host says it of this device's key (`host.key`): it is locked, it could not be opened, or there is no account on this network. Where no key opens here at all there is no circle, and the page says that its reader only reads. No account told yet puts nothing away: a name half given and a question on its way stand until another account is here.

What the view shows stands on the node: each page of the list it holds, the open quickchat, its agent's name, what each talk's agent is at, and the agents the reader may ask come again when they move, one refused once included, and a block that moved none of them is not heard. A new account's list never waits for a read made for the last one.

In a link's card (the framing's `inline`), quickchat-view draws the talk alone (`quickchat-view/src/card.rs`), as tall as what was said and no taller than the card: no way back, no title, no New quickchat and no field, for the card's own title names the quickchat and opens it whole. The conversation is told that it stands in a card (`Given::in_a_card`), and one that is gone, or not the reader's, says so. While the quickchat is read the card draws nothing, so it opens once, as its conversation does.

Asked by the host (`host.items`), quickchat-view names a route's item as its quickchat's number (`words::item_of`), the path quickchat's conversations label names, so a quickchat, a message in it and a notice about it are one sidebar row. A route that names no quickchat names no item: the view answers an empty item, and the app files no sidebar row for it. quickchat itself answers the sidebar the same of a link (`LinkThings`, the contract `store::things`).
