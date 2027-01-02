# updates

updates carries the Software page: a list of what this network runs, each beside the newest version there is of it. Its
rows are the core and halo of the network's computers, the web app, every app that runs, and at the end each app that
could be added. The apps this network made itself stand at the top, apart from those it is offered. Everyone reads it,
and anyone with an account may start a vote there. What changes is then up to the validators' people, who each find the
request in Approvals; whoever holds an app's name changes that one alone.

New versions come from the network this one follows (release). Where it follows none, they come with the ducktape that the
reader's own node runs, so two people on different nodes may be offered different ones.

## Add an app

1. **Look whether something here does it.** `network_schema` with no program says what each app that runs is for, and one of
   them doing it well enough is better than one more to look after.
2. **Read what can be added.** A search over every program names an app that is not here yet beside what is (`links_found`),
   each with its link. For somebody who asks what there is, the query `{"offered": {"page": {"limit": 20}}}` lists them all, each
   with the same link, its title and a line on what it is for; `coming` is true where the vote has passed and the app comes by
   itself. The page lists what the reader's own node offers, which may have one more or one less.
3. **Say what they get.** The app by its title and what it does for what they asked, and what it needs beyond Add. Where
   other apps have to come along, the page names them before the person agrees. The app's own line names an https address,
   an account or a key where it wants one, and one that works on a computer reads "Needs a node" until somebody lets it run
   on one (halo). They decide by this whether to press at all, so it goes in the message that has the link and not in a
   later one.
4. **Send the link to that app,** `duck://example-0a1b2c3d/@ducktape-industries/updates/ducktape-industries/sketch`. They press Add
   there, once more where the page shows that something else comes along, and the validators' people approve it. **You can't do it for
   them:** the code lies with the node the page is open on, and only the page puts it on the network. A link into the app
   itself opens nothing until it runs here, so never send that one alone.
5. **See it run, and go on.** They may press in a minute or tomorrow, and nobody should have to come back and tell you. A task of
   yours that awaits `duck://example-0a1b2c3d/programs/program/ducktape-industries/sketch` wakes you once the vote has passed and the
   app is in, or could not go in; the link of step 4 can't be awaited. A no, or a press that never comes, wakes nothing, so tell
   them in the same message what you do as soon as it is there. Then `network_schema` with its name says how to use it: finish what they
   wanted it for, and tell them, with a first thing to try.

Nothing offered does it? Say so plainly, and say what would: an app of the network's own (programs, `## Build an app of your
own`) where an agent here has a computer to build on.

## Say what is new, or why it stands still

What came from another network is in release: `latest` has the newest version of each app, what it brings and where it
stands. What a node offers by itself only the page shows. The words people quote from it mean:

| on the page | what it means | what to do |
|---|---|---|
| "Ask to update all" | several new versions fit together | press it, look through the list, press Ask. New rules of the network are never in it, since they can't be undone and take a vote of their own |
| a vote is open | the validators' people have been asked | valset `asked` says who has yet to answer |
| "Updates first" | other apps have to be updated before or with this one | its pane names them |
| "Not updated" | this very version was tried and did not go in, and all runs as before | its pane has the reason, as programs `unlanded` has. Ask again once that is mended |
| "It may not open what was made in the version that runs here" | one of the two is a screen alone and the other a program, and a name is only ever one of them | leave what runs in place. If the offer is a program in place of a screen, see below. If an older node offers the screen over the program, keep the program |
| "Needs a node", "Not allowed yet" | the part of the app that works on a computer runs nowhere, or was not given what it asks for | the pane has the button, or the vote, for it |
| "Made here" | the network made this app, and nobody outside sends it new versions | `## Look after the apps this network made` |
| "It cannot read all that the version running here wrote" of several apps at once, and no button | most often the page is older than what it judges, and misreads it | bring the page alone, as below. Look again once it has changed |
| it fits nowhere | an app of that name was changed here | the network looks after that one itself (programs, `## Change an app that runs here`) |

An update changes an app for everyone at once and keeps what is in it. Read its note where one came, say what will be
different for the people here, and start with one app rather than all where they depend on it today.

**A page too old to judge what is new is brought alone.** A newer page comes by itself even where much else does not
fit, but one from before January 2027 can hold itself back, most often on a network that took only a part of a large
update. Nobody can press anything there, so you ask for it, and one approval brings it:

1. Programs `{"program": "ducktape-industries/updates"}` answers the code that runs. The newer one is on Software's pane
   for itself, under Code, or in release `latest` where another network sent it. Blobs `{"held": {"blob": {"sha256":
   "<the newer code>"}}}` says whether it is here: a press on "Ask to update all" brought it along with the rest.
2. Ask valset for it, and say in the note that the rest of the update follows:
   `{"propose": {"motion": {"role": {"role": "programs", "op": {"schedule_over_in": {"blocks": 60, "change": {"publish": {"entry": {"program": "ducktape-industries/updates", "code": {"sha256": "<the newer code>"}, "params": ""}, "roles": ["software"]}}, "expected": {"sha256": "<the code that runs>"}}}}}, "note": "<in the person's own language>"}}`.
3. Once it runs, they open Software again and ask for the rest there, in one vote or two.

**Replacing a screen with a program is not an update.** A followed network's note is in release `latest`. A node's pack
has no such note. Check the new app's guide too. If there is a way to move the work, keep the originals and check the
copies with the people who made them. If there are no instructions or no way to convert it, tell them that the files stay
as they are but the new app may not open them. Keep the screen until they agree to the change knowing that. Only then
may whoever holds the name take the screen off (programs `schedule_over_in`, change `remove_view`, expecting the running
screen's code). Once it is off, add the program as above.

## Add an app from a file

Open Software and choose **Add your own app…**. If you don't have an app yet, tell an agent what you need or
follow the app-making guide (`<site>/docs/make-a-tool`, on the publisher named in the workspace profile).
If you already have it, choose its `.wasm` file. The file holds the name, code, screen, guide and declared dependencies.
No separate registration or Files folder is needed. If another app has to run first, Software names it and does not add it for you. For an app
already running here, the file opens the update pane instead.

Workspace members can read the uploaded file, and cancelling does not remove it. Before adding, read what the
screen can do in the name of whoever opens it. Press **Add** if you may add it yourself, or **Ask to add** if it
needs approval. It shows up under **Made here**, where you can see when it will start or take it back before then.

## Look after the apps this network made

Software has them at its top, under "Made here": every app whose name begins with a word that nothing offered here
begins with. Its pane says which version runs, who put it on and when, what each version was built from and who looks
after the app. Whoever looks after it puts a new version on there from its `.wasm` file, goes back to the version
before, or removes it, each by one press. For anybody else the same presses ask for approval. Updates from outside and
these apps never move each other: where a new version of one of them needs a newer app from outside, its pane names that
app, which is updated first and by itself.

**You do all of it without the page,** with programs: `names` answers who holds each name, what brought the code it runs
and the code before it, `## Change an app that runs here` puts a new version on, and `## Take a change back` goes back.
Before you remove one, say that everything it keeps goes with it for good, and hear yes from whoever looks after it.
Somebody who has a file and wants to do it themselves gets the link to that app's pane (`## Links`), never a command.

## Put an app back as it was

"Take back" stands in the pane of an app whose change has not come yet. After it came, the pane has "Ask to undo it", or
"Go back to this" for an app this network made, for as long as the version before can still read what the app has kept
since, and says why where it can't. An agent does the same with programs (`## Take a change back`), and has to look at
that itself.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/updates` opens Software at its list. Send it to somebody who asks what is new.
- `duck://example-0a1b2c3d/@ducktape-industries/updates/ducktape-industries/chat` opens it at one app, by the name it runs or is offered
  under. Send it with whatever you ask to be pressed there. One that names an app that is neither running nor offered opens the list and says so.
  The core, the halo and the web app have no link of their own: name the row.

# Inside updates

The program that carries the Software page (crates/app/updates/software-view): what a network runs, beside the newest
version of it, and the vote that brings what is new. A page needs a program to ride on, and this one's
name is on every network that updates its apps from a page, so an update of it reaches them all.

The page starts its votes with `Propose`, and what one brings lands by `Schedule`. Both are ops of whoever fills
the roles `validators` and `programs`. The page's code says which of their questions and ops it needs, so an
update of it lands only where the programs that run know them (software-view's README).

## Whole and Scheduled

An older page sends a set of apps as one `$bulk`, which core keeps whole or not at all, and ends it with
`Whole`. A change the validators vote is a step that does not refuse: valset counts the vote and takes the
refusal of the op it passed, so where programs refuses one change of the set, the others would stay
scheduled without it. `Whole` names every change the frame schedules or cancels, by block, name and code,
and reads what waits at programs (`Changes`) as those steps left it. It applies where all of them stand or none does, and
refuses where only some do, naming the smaller part, so core undoes the frame. A change that waits already
with the same code for another block is named with who scheduled it and for which: programs takes the very
same change sent again as done, so no step refused anything.

`Scheduled` answers which of the changes asked stand.

Both stay while a network can still run the page that sends them. Nothing here sends them now: `Schedule` is one
op, and leaves out alone what cannot land. An agent asks the validators for it with `Propose`.

## WholeNow

An older page votes itself on a network that knows neither of those two ops, with a
`ScheduleOverIn` for each change. That one counts its blocks from the vote that passes it, so nobody can name the
block, and `WholeNow` names the changes by name and code alone: it applies where all of them wait for one
block, and refuses where only some do, so core undoes the frame.

None of them scheduled is told apart by `passes`, which the sender sets where their votes pass every one.
Without it the votes are still being counted. With it programs refused them all, and since valset takes the
refusal of what it passed, this op is where the sender hears of it.

## The apps that could be added

Somebody who wants an app that is not here looks for what it does, and nothing on the network says it until the app
runs. So `LinksFound { text, page }`, which a search asks of every program (`store::found`), answers the apps of the
founding's catalog (`crates/founding/catalog.toml`, read by `build.rs`) that neither run nor stand listed here, by
their titles and then by their lines. `Offered { page }` answers all of them, for an agent that is asked what there is to add: a
person sees them at the end of the page's list. The programs role says which are here, as it is asked (`Names`), so nothing
is kept.

The catalog a node offers is the node's, and only the page reads it. What this program knows is the catalog of the
release it was built with. Where the two differ, the link opens Software at its list, which says that the node offers no
such app.
