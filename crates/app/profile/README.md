# profile

A network shows itself by a few things it has one of: a logo, a line about itself, the place where its problems are
reported, and what its screens say. profile keeps them, and every ducktape network answers them the same way, so any app
draws any network's logo.

The owners of the network write them (`Owners` answers their group, ownership's `GroupWith` who is in it) and everybody
reads them. An agent is seldom among them: an op refused for that names whom to ask, through approvals. The network's
name was fixed as it was founded and is changed nowhere. A person's or an agent's own name and picture are identity's.

## Change the logo or the line about the network

Press the network's name, then **Logo and introduction**. If you own the network, you can pick a picture
or write the introduction and press **Save**. Saving an empty introduction removes it. To write the same line from a client, send:

```json
{"set": {"name": "bio", "value": {"text": "The boatyard and its berths"}}}
```

A logo is a square picture of at most 1 MiB, drawn small beside the network's name, so a mark reads there and a
photograph does not.

1. Put the picture in files. The tool `blob_put` with `{"source": "<its path>", "kind": "logo"}` answers its id and an
   `entry`; blobs `{"put": {"blobs": [<entry>]}}` keeps it.
2. `{"set": {"name": "logo", "value": {"blob": {"id": {"sha256": "<id>"}, "media": "image/png"}}}}`, signed by one of
   the owners. "Not held" means the first step is not through yet: a few seconds, then again.
3. Apps draw it within a moment, and the linked networks get their copy by themselves.

For a person with the picture on their own computer the screen is shorter: send them
`duck://example-0a1b2c3d/@ducktape-industries/profile`, where they pick the file.

## Report a problem

`{"entries": {"names": ["reports"]}}` answers the link of the conversation where this network's problems are read. Post
there what somebody did, what they saw, and what they expected, once, and give the person who told you the link. Null
means that nobody named one: say it in a room whoever runs this network reads, and have an owner name one with
`{"set": {"name": "reports", "value": {"text": "duck://example-0a1b2c3d/@ducktape-industries/chat/harbor-desk"}}}`,
which may be a room shared with another network that looks after this one. A screen or an app that stopped is reported
from the screen that says so, straight to whoever makes the app, and needs no post here.

## Say which web page opens this network's links

Somebody here shows one page or file to a person with no account by a link (identity's guide,
`## Show one thing to somebody with no account`), and a web page has to open it: it reads the link, asks this network and
draws what it is answered. That page sees the password in every link it opens, so a network trusts whoever keeps it with
all it shows outside. `{"entries": {"names": ["links"]}}` answers which page that is here, or null. A new network starts
with the page its founding pack recommends, where the pack names one that can find the network, and an owner sets the
first one or another:

```json
{"set": {"name": "links", "value": {"text": "https://link.ducktape.industries"}}}
```

That page opens the links of every network that its link finds at the coordinator new networks start with (valset's
guide, `### Reach it from outside`, step 2), with nothing to ask of anybody: the browser connects to the computer the
network runs on, and so whoever opens a link can see its internet address. Where the network has a web address, whoever
keeps the page can list it, and its links are asked for there instead. A network one of whose computers is registered at
a web address has to be listed, since its computers answer no browser: nobody is to learn there where they are. Or run a
page of your own: anybody may, and it begins with identity's query `Opens`.

`{"clear": {"name": "links"}}` takes the page away, and while none stands the app offers nobody here a link. Links already
sent go on leading where they did, whatever stands here since: whoever wants one to stop ends it on the page or the file.

## Say where people here get Ducktape

Invites, links to guides on a screen and what an agent tells somebody who wants to clone all lead to one site.
`{"entries": {"names": ["publisher"]}}` answers which, and null means `https://ducktape.industries`:
that is the `<site>` in every guide here. Name yours if people here run a Ducktape that you build, or if they are to
have it from a server of yours:

```json
{"set": {"name": "publisher", "value": {"text": "https://ducktape.example.org"}}}
```

It holds from the next invite and the next look at a screen, with no build and no update, and on no other network. Put
the site up first. Under its address these have to answer:

| Path | What stands there |
|---|---|
| `/download` | where a newcomer gets the app, shown to whoever makes an invite for a person or a device |
| `/join` | the script an invite's line runs on the computer it adds, with the invite as its argument: `curl -fsSL <site>/join \| sh -s -- '<invite>'`. Start from the one at `https://ducktape.industries/join`, which takes `halo` from the address in its `FROM` |
| `/ducktape/release.json` | the newest release, by platform (`linux-x86_64`, `linux-aarch64`, `macos-aarch64`): under `git` the `git-remote-duck` people clone with, under `commands` and `ducktape-sealed` what an agent keeps a secret with, each with its `url` and `sha256`. `ducktape-sealed-<platform>` stands beside it too |
| `/start.html#compute` | how a computer is added that runs builds and checks |
| `/start.md` | how an agent starts a network and puts a computer in it |
| `/docs/git` | how a person's computer is set up to clone and push |
| `/docs/computers.md` | what a computer of a network's does, and how it is looked after |
| `/docs/computers` | the same page, which the sidebar leads the owners of a network to while one computer alone keeps it |
| `/docs/troubleshooting.md` | what to do when something does not work |

Send on to `https://ducktape.industries` what you have nothing of your own for: a redirect does, but for
`/ducktape/release.json`, since an agent that asks for it is answered the redirect and not the file. Whoever adds a computer
runs what stands under `/join` there, as themselves, so an owner names only a site they would run a script from. A
computer that is here already goes on taking its updates from whoever built the `ducktape` it runs, whatever this says.

`{"clear": {"name": "publisher"}}` leads people back. Whoever hands out programs they build themselves builds their own
site in as the one that holds until a network names another, and then no network of theirs has to say anything.

## Word a screen another way

"Call the button Errand here" and "call the whole app Errands" are lines put here with `Say`: every screen on this
network says them from then on, with no build and no update, and no other network does.

1. **Find the sentence.** This answers what the program's screen says, a hundred sentences at a time (`next` goes on),
   each with the line this network has for it in that language:

   ```json
   {"sentences": {"program": "ducktape-industries/task", "of": null, "language": "en", "page": {"after": null, "limit": 100}}}
   ```

   `closed` is true for one no network may word, because somebody signs, votes or gives away by it. What the app says
   itself, its menus and Settings, is in `/app/sentences.json` of a node that serves the web app.
2. **Put the line**, `english` copied exactly:

   ```json
   {"say": {"language": "en", "lines": [
     {"of": "task-view", "name": "all_finished", "english": "All finished", "line": "All errands run"}
   ]}}
   ```

   A program's name, as the sidebar and its window show it, is a line for what its manifest shows, whose `of` is the
   view's with `/manifest`: `{"of": "task-view/manifest", "name": "tasks", "english": "Tasks", "line": "Errands"}`. What
   the program's own screen says of tasks are lines of `task-view`, each put by itself.
3. **Put it in each language people read here.** A line is heard in its own language alone, so on a network with Korean
   and English readers a new name is two ops, one with `"language": "ko"` and one with `"language": "en"`.
4. **Look at the screen.** A line that does not fit its English is refused by name, and then none of the op was kept. A
   line for a sentence no screen has is kept without a word and shows nowhere: its `of`, `name` or `english` is not what
   the code says. An app that is not updated yet may say a program's name its own way in a language it brings, whatever
   stands here.

`Worded` shows what stands, `Said` the lines of one crate. When an update changes a sentence its line falls silent until
it is put for the new English, so look after an update.

## Put the screens in another language

"Can it speak Japanese?" It can, in any language: each sentence is a line as above, put for that language. It goes screen by
screen: one can be used once all of its own sentences are put, and the others follow.

1. **Name the language**, with the name its readers have for it. Settings lists it by that:

   ```json
   {"say": {"language": "ja", "lines": [
     {"of": "ducktape-app", "name": "this_language", "english": "English", "line": "日本語"}
   ]}}
   ```

   Only an owner puts the first line of a network. Where that isn't you, ask one for it through approvals in one request
   with a second op, which lets you put all the others: ownership's `{"let_write": {"program":
   "ducktape-industries/profile", "key": {"utf8": "say"}, "name": "Who words the screens", "to": {"amended": {"add":
   [{"account": 41}], "remove": []}}, "like": null}}`.
2. **Put a whole screen, the one they use most, before you say that it is ready.** A screen speaks the language as soon
   as the crate named after it (`chat-view`) has one line, and what has none stays English, so somebody who reads no
   English can't use one that is done in part. Go through it with

   ```json
   {"sentences": {"program": "ducktape-industries/chat", "of": "chat-view", "language": "ja", "page": {"after": null, "limit": 100}}}
   ```

   and put a line with `Say` for each whose `line` is null and that is not `closed`, `of`, `name` and `english` as they
   stand and what is in `{}` kept, then ask again with `next` as `after`, until `next` is null. Do the same for the names
   the sidebar shows (`chat-view/manifest` and the others). Then the app's own menus (`ducktape-app`) and the next screen.
3. **Have them choose it**, on their own device: Settings, Appearance, **Language**. A device that is in that language
   already needs no choice. `{"languages": {"of": "ducktape-app", "name": "this_language"}}` answers what is listed there
   beside the languages the app brings.
4. **Ask a reader of it to look.** A sentence that can't be worded, since somebody signs, votes or gives away by it, stays
   as the app has it.

A language that every network should have goes into the program's own code instead (programs' guide has how to change a
program).

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/profile`: the logo and introduction, for an owner to change or clear.
- `duck://example-0a1b2c3d/valset/settings`: **About this network**, with the logo and introduction together.

# Inside profile

It fills the role `profile`, and every other program's screen reads it by the trait of that name
(`crates/traits/profile`, `src/by_trait.rs`): `Entries`, `LinkedLogos` and `Said`. Nothing is written by the trait.
What the profile takes, who writes it and which languages are listed is asked and set on its own screen, by its own
`Kinds`, `Owners`, `Languages`, `Set` and `Clear`, and **About this network** frames that screen for editing. `Say` is an owner's or whoever they let in.

## The network mark

The program ships `profile-view`. Its headless half reads `Entries` for `logo` on connection and again after changes. It passes the digest of the stored picture or an explicit clear to shells advertising `host.network_mark`. A failed read is not a clear. Other shells can still use the profile screen. The shell does not need to understand this program's entries or watch its tables.

The page and the editor ask `Entries` for `logo` and `bio` together through the `profile` trait.
The editor has no heading where the page frames it. It checks both entry kinds in `Kinds`, the group from
`Owners` and the writer's membership by ownership's `GroupWith` before offering edits. The program authorizes
both writes. A refused save leaves the writer's words in place, as does a new reading while they type. Only a
change of account or network discards an unsaved draft while the editor stays open.

Picking a file puts its bytes on the network; only after the network holds the blob does the view submit `Set`. Pictures are drawn from the network, never from the file picker. `Clear` removes the logo without changing any other entry.

By ear the picture says whose logo it is, or that the network has none and which letter stands for it, and a logo changed or removed is said as it lands, since the picture alone shows it. Remove asks first, since nothing brings the picture back: Remove and Keep stand in the presses' place, with what everyone will see instead, until it is kept or the network has answered. The question is about the logo it was asked of, so it ends where that one is gone or another stands.

While another picture goes up the logo that stands stays drawn and nothing under it moves: the press that took the file says how far it is (Choosing, Uploading, Saving), with Cancel beside it until the picture is being saved. The new one is drawn once its bytes are here, over the one before it.

## Entries

A profile takes the names `kinds()` lists (lib.rs), each with the kind of value it takes:

- `logo`: a blob whose media type starts with `image/`, of at most 1 MB (`LARGEST_LOGO`), by its sha256 id. Every linked network keeps a copy of it, without anybody there having asked for it, so `Set` refuses a larger one and a network takes no larger one from another. A linked network can ask for a blob by no other id, so `Set` refuses a sha1 one. One stored before either rule is told as no logo.
- `bio`: a text.
- `reports`: a text, the `duck://` link of the conversation of this network, such as a room, where an
  agent that has a problem to report posts it. A network whose reports are read by another names the pond
  room it shares with it.
- `links` (`LINKS`): a text, the `https://` address of the web page that opens this network's links for people with no
  account. `shareable-view` puts a link's own part after it and a `#`, and offers no link where there is no value.
- `publisher` (`PUBLISHER`): a text, the `https://` address under which people here get Ducktape and read its guides.
  Whoever sends somebody to an address under it asks `profile_trait::publisher`, a view its `follow_publisher`, and both
  answer `UNLESS_NAMED` (`crates/traits/profile`) where there is no value or no program fills the role: whoever hands
  out programs of their own puts their site there. It goes into a command people paste into a shell, so
  `is_a_publishers_site` lets nothing in it that a shell reads. Each path code sends somebody to is a function of
  `Publisher`, and a test holds the list above to them; the others stand in guides.

A new kind of information is a new name added at the end of that table. A name is never renamed, given another kind or removed, and `Value` (a text, or a blob with its media type) and `Kind` never gain a variant.

## The network's own words

A view brings what it says in the languages of its crate's `pack/` folder (view SDK README, "The language a view speaks"). They come with the program to every network that runs it, so a language for everyone is a file more in each pack and nothing here. A network that wants a sentence worded its own way, or a language its programs do not bring, in any that Unicode's CLDR knows, puts lines of its own here. Every view it runs says them from then on, with no build and no update of the app, and no other network does.

A line is kept by its language, the crate whose pack has the sentence, the sentence's name there and the English it was put for. The English is part of the place, so a changed sentence is never said with the translation of the old one, and lines for both stand side by side while views built from either run. What a running view says, in English and by name, is the section `ducktape.words` of its code: a line of JSON for each crate it draws with, and one for what its manifest shows (`chat-view/manifest`), its name among them. `Sentences` asks the programs role for it (`Carries`, with the program and that section) and answers it as text, each sentence beside the line kept here, so whoever translates needs no way to read bytes.

`Say` takes only lines that can be said: `language::fits` holds each to its English, and refuses one that takes a value the English does not give or leaves out one it shows. Whether a sentence may be worded at all is not known here: a view never says a network's line for a sentence its crate closed.

A view asks the trait's `Said` with its reader's languages and what it has of an earlier answer (`Has`), and hears it as a standing question. The answer is the language it speaks, for each crate it says sentences of the revision that crate's lines were last changed at, and the lines of those the view has not at that revision, so it opens without reading again what its device keeps. This program's own `Spoken` and `Said` answer the two apart. The first crate asked is the view's own: a language is spoken once that crate has a line in it, and what the network has no line for is said as the view brings it, else in English. `Spoken` carries the language's plural forms and digits with it (`Numbers`, from CLDR), so a view built before the language was put counts in it rightly.

The app's own sentences, its menus and Settings, are worded the same way, with no update of it. `profile-view`'s headless half (`words.rs`) hears from the app which languages its reader wants, which it brings itself and which of its crates speak (`host.words_wanted`), asks `Languages` for what Settings offers, every language any screen has a line in, and the trait's `Said` for the lines, and hands both to the app (`host.network_words`). The app draws the programs' names, groups and menu labels too, so it asks for `<view>/manifest` of each view in its rail beside its own crates. In a language the app brings, one line of any of these is enough to be heard; in another `ducktape-app` has to have one. The app checks each itself, and knows nothing of this program. Each sentence of its own that a network may word, in English, by its crate and its name, is in `/app/sentences.json` of a node that serves the web app; one of its crate `ducktape-app` names the language itself (`this_language`), and Settings shows a language with no line for that by its bare tag.

Who may put lines is ownership's to say, not this program's: one owned row, `say`, stands for them all. A member of the owners group sends the first `Say`, which gives the row to the group. From then on the row's policy judges, and an owner lets an account, a program or a group in with ownership's `LetWrite` on the key `say`.

## Linked networks

The profile also fills the `crosspond/profile` role (`crates/protocols/profile`), over every open link (`Takes`), and tells each linked network its logo there. A logo asks nothing of the network it reaches, so the program's code takes the role from every link (`every_link` of its entry; crosspond's README, "Protocol roles and carrying blobs") and no port or door has to name it. `Entry` carries one entry of the sender's by its name and its answer the receiver's under the same name, so one packet settles both. A profile sends and takes only `logo` today. One told a name it does not take answers with no value and drops it, so a new kind of information crosses as a new name, with no new version of the wire.

An entry is told with the revision its network counts it by, and one no newer than the one kept changes nothing. The picture's bytes come by crosspond's `Offer` and `Request`; `shown` stays the picture before until they are here, and a picture that did not come is asked for again as its network next tells the logo, or by the next `Exchange`. An entry is taken only from the program filling the role there, as every protocol takes what is no account's own word (`crates/sdk/protocol`).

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

## Blob lines

A blob entry's line is its name followed by one 0 byte. A linked network's logo is held on `linked/<link>` followed by one 0 byte. No name holds a 0 byte, so no line is a prefix of another: clearing `logo`, which lets go of the lines under `logo` and a 0 byte, never lets go of the blob a later `logo-dark` holds.
