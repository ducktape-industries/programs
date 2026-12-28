# profile

`ducktape-industries/profile` is a network's own profile: named entries, each a text or a blob the program holds, such as the network's logo. Every ducktape network founds it under the same id (`crates/sdk/founding/founding.toml`), so an app reads any network's logo the way it reads its own. It also keeps what the network words its own way in its screens. The members of the network's owners group (ownership's `Owners`) write the entries, and with whom they let in the words; anyone reads both.

## The network mark

The program ships `profile-view`. Its headless half reads `Entries` for `logo` on connection and again after changes. It passes the digest of the stored picture or an explicit clear to shells advertising `host.network_mark`. A failed read is not a clear. Other shells can still use the profile screen. The shell does not need to understand this program's entries or watch its tables.

The screen is `logo-view` (crates/sdk/logo-view), which Network settings (crates/app/network-view) shows too. It reads `Kinds`, `Owners` and ownership's `InGroup` before offering edits. The program still authorizes each write. Picking a file puts its bytes on the network; only after the network holds the blob does the view submit `Set`. Pictures are drawn from the network, never from the file picker. `Clear` removes the logo without changing any other entry.

## Entries

A profile takes the names `kinds()` lists (lib.rs), each with the kind of value it takes:

- `logo`: a blob whose media type starts with `image/`, of at most 1 MB (`LARGEST_LOGO`), by its sha256 id. Every linked network keeps a copy of it, without anybody there having asked for it, so `Set` refuses a larger one and a network takes no larger one from another. A linked network can ask for a blob by no other id, so `Set` refuses a sha1 one. One stored before either rule is told as no logo.
- `bio`: a text.
- `reports`: a text, the `duck://` link of the conversation of this network, such as a room, where
  problem reports are posted: the sidebar's notifier posts one there when a person reports a view that
  stopped, and an agent that has a problem to report asks this entry and posts there the same way. With
  no value they go to the network's one open room called `qa`. A network whose reports are read by
  another names the pond room it shares with it.

A new kind of information is a new name added at the end of that table. A name is never renamed, given another kind or removed, and `Value` (a text, or a blob with its media type) and `Kind` never gain a variant.

## The network's own words

A view brings what it says in the languages of its crate's `pack/` folder (view SDK README, "The language a view speaks"). They come with the program to every network that runs it, so a language for everyone is a file more in each pack and nothing here. A network that wants a sentence worded its own way, or a language its programs do not bring, in any that Unicode's CLDR knows, puts lines of its own here. Every view it runs says them from then on, with no build and no update of the app, and no other network does.

A line is kept by its language, the crate whose pack has the sentence, the sentence's name there and the English it was put for. The English is part of the place, so a changed sentence is never said with the translation of the old one, and lines for both stand side by side while views built from either run. What a running view says, in English and by name, is the section `ducktape.words` of its code, which programs' `Carried` answers: a line of JSON for each crate it draws with, and one for what its manifest shows (`chat-view/manifest`), its name among them.

`Say` takes only lines that can be said: `language::fits` holds each to its English, and refuses one that takes a value the English does not give or leaves out one it shows. Whether a sentence may be worded at all is not known here: a view never says a network's line for a sentence its crate closed.

A view asks `Spoken` with its reader's languages and hears it as a standing question. The answer is the language it speaks and, for each crate it says sentences of, the revision that crate's lines were last changed at, so the view reads `Said` only for what moved. The first crate asked is the view's own: a language is spoken once that crate has a line in it, and what the network has no line for is said as the view brings it, else in English. `Spoken` carries the language's plural forms and digits with it (`Numbers`, from CLDR), so a view built before the language was put counts in it rightly.

The app's own sentences, its menus and Settings, are worded the same way, with no update of it. `profile-view`'s headless half (`words.rs`) hears from the app which languages it has none of its own in and which of its crates speak (`host.words_wanted`), asks `Languages` for what Settings offers and `Spoken` and `Said` for the lines, and hands both to the app (`host.network_words`). The app draws the programs' names, groups and menu labels too, so it asks for `<view>/manifest` of each view in its rail beside its own crates. The app checks each itself, and knows nothing of this program. Each sentence of its own that a network may word, in English, by its crate and its name, is in `/app/sentences.json` of a node that serves the web app; one of its crate `ducktape-app` names the language itself (`this_language`), and that crate has a line in each language Settings offers.

Who may put lines is ownership's to say, not this program's: one owned row, `say`, stands for them all. A member of the owners group sends the first `Say`, which gives the row to the group. From then on the row's policy judges, and an owner lets an account, a program or a group in with ownership's `AmendItem` on the key `say`.

## Linked networks

The profile also fills the `crosspond/profile` role (`crates/protocols/profile`), over every open link (`Takes`), and tells each linked network its logo there. A logo asks nothing of the network it reaches, so the program's code takes the role from every link (`every_link` of its entry; crosspond's README, "Protocol roles and carrying blobs") and no port or door has to name it. `Entry` carries one entry of the sender's by its name and its answer the receiver's under the same name, so one packet settles both. A profile sends and takes only `logo` today. One told a name it does not take answers with no value and drops it, so a new kind of information crosses as a new name, with no new version of the wire.

An entry is told with the revision its network counts it by, and one no newer than the one kept changes nothing. The picture's bytes come by crosspond's `Offer` and `Request`; `shown` stays the picture before until they are here, and a picture that did not come is asked for again as its network next tells the logo, or by the next `Exchange`. An entry is taken only from the program filling the role there (`Peer::speaks_for_its_network`, which crosspond answers), since any account of the other network can `Send` to the port.

Nobody starts it. crosspond sends the program `Linked` as it comes to take the role and as each link's other end is known, and the logo is told then; one packet brings each network the other's. Of two networks that come to it on different days the later one's telling is the one taken. A later change of either logo is told by itself. The people of a linked network are identity's, and crosspond brings their changed cards (its README, "Cards").

## Compatibility

The profile carries no version number. What keeps every app and every network readable to each other is that its shapes only grow:

- A live op, query, reply or stored type never changes: no variant is reordered or removed, and no field is added. A new need is a new op or a new query.
- `Entries` answers null for a name this network's code does not take, so an app newer than the network shows what it shows for no entry.
- `Kinds` answers the names this network takes, so an app offers to set only those.
- The tests pin the bytes each shape encodes to, the variants of each enum and the name table, so a change in place fails them.

## Tables

- `e/` (name) → `Entry { value, set_by, height }`: the value, the account that set it and its block.
- `linked/` (link) → `LinkedLogo { revision, told, bytes, shown }`: the logo of the network over that link.
- `told/` (link) → `Told { revision, offered, taken }`: the revision of this network's logo that link was told, the picture offered to it, and whether it took it.
- `logo_revision` → how many times this network's logo has changed.
- `owners` → the group the vote named here before ownership kept the network's owners, read only while ownership names none.
- `wording/` (language, crate, sentence, English) → the network's line for that sentence.
- `worded/` (crate, language) → the revision its lines were last changed at, while it has any.
- `say` → `Say { revision }`, owned: how many times the network's words have changed, and the row whose policy says who changes them.

## Ops

- `Set { name, value }`, a member of the owners group: sets one entry, a logo of at most 1 MB. The group that owns the network is ownership's one fact, named by the validators' vote with ownership's `NameOwners`, and the profile asks it at each write. While ownership names none, the group a vote named here before still writes it; where none was, no one does, and the refusal says which vote is missing. Of two that set it the later stands, and one that names the value it holds writes nothing. A name the profile does not take, or a value not of its kind, is refused. A blob value names a blob the network holds, which the profile holds on the entry's line, letting go of the blob that line held; a blob the network does not hold is refused.
- `Clear { name }`, a member of the owners group: removes one entry and lets go of the blob on its line. A name the profile does not take is refused, and an entry with no value writes nothing.
- `Say { language, lines }`, a member of the owners group, and from the first one on whom the row `say` lets in: puts the network's line for each sentence named, or takes it away where the line is empty. All of an op's lines are kept or none, and a refusal names every line that does not fit. A tag not written as Unicode writes it is refused with the right one. Lines that stand already write nothing.
- `Linked { link }`, crosspond alone: tells that link the logo it lacks, or every link where it names none.
- `Exchange { after }`, any account: does by hand what `Linked` does, for a network that refused before: tells each link the logo it lacks, asks again for a picture that did not come, and answers the page's links whose other end has not confirmed them, over which nothing is sent. A network that refused the logo and never took one, as one where no program fills the role, is told it again.
- `Answered` and `Carried`, crosspond alone: how a told logo was answered, and how a picture's request ended.

## Queries

- `Entries { names }`: each asked name with its entry, in the order asked; null for none.
- `Names { page }`: a page of the names that hold a value, in name order.
- `Owners`: the owners group that writes the profile now, or null.
- `Kinds`: every name the profile takes and its kind, in the order they were added.
- `LinkedLogos { links }`: the logo of the network over each asked link, in the order asked; null while its other end has told none.
- `Spoken { languages, own, of }`: the language a view speaks to a reader of `languages`, given the ones it brings itself (`own`), with its `Numbers` and the revision of each asked crate that has lines in it.
- `Said { language, of, page }`: a page of one crate's lines in one language, by sentence and then by the English each was put for.
- `Worded { page }`: a page of the crates the network has lines for, in each language, with the revision.

## Blob lines

A blob entry's line is its name followed by one 0 byte. A linked network's logo is held on `linked/<link>` followed by one 0 byte. No name holds a 0 byte, so no line is a prefix of another: clearing `logo`, which lets go of the lines under `logo` and a 0 byte, never lets go of the blob a later `logo-dark` holds.
