# software-view

Software: what this network runs, from the node itself to each app, beside the newest version of each,
and the vote that brings what is new. It is also where a network looks after the apps it made itself (below).
It has a row for the core, for the halo, for the web app, for every program and view that runs, and for each
app that could be added. Each row says the version's day and one word for
how it stands; the pane beside it says the rest and holds the one press there is. What only a read of the
picked app tells (its last update, its part on a node, its code) stands in the pane under what is known
without it, and comes all at once (`ui/detail.rs` `read`), so nothing a reader is at moves. For the same reason
the list is drawn only once all that says where a row stands in it is read (`Software::laid_out`), and the page
keeps all of that for when it opens next (`Shelf`). Under a finger, and
where the two do not fit (`design::one_page`), the list is a page and each row opens one of its own.
A link whose `host.route` is the id an app runs by opens that app; one that names an app the network
does not list leaves the page at its list and is said over it once everything that fills the list is read
(`Software::unlisted`): while a part of it could not be, only that is said. A page of its own is a visit of the
window's history (`Place::address`): Back from one a link opened leaves for where the link was pressed, and the
list is the button beside its title. Beside the list a picked row only renames the visit that stands.

Everyone on the network reads it, and anyone with an account may start a vote. Nothing here approves one: only the
validators' approval changes what is offered here, and each of their people gives it from a request in Approvals.
An app the network made itself is changed by whoever holds its name, with nobody asked.
The open votes themselves are the Operations page (crates/system/valset/network-view).

The view rides the updates program (crates/app/updates), which the founding and the catalog name as
`ducktape-industries/updates` and title Software. A network that added its apps from a page of this name
before gets this one as an update of it, so nobody has to add it. One whose old page could only add apps adds
it there.

It names no program it asks, only roles: what runs and what is to come is asked of whoever fills `programs`, the
votes of whoever fills `validators`, what an app may do on computers of whoever fills `halo`, and the links of
whoever fills `crosspond` (docs/roles.md, crates/roles). Its code says which of their questions it asks
(`ducktape.asks`), so an update of it lands only where the programs that run know them, and until then the page
before it stays. A program in one of those roles may leave a feature out. Where that is taking votes or changing
what runs, the page says so in that program's own words and starts nothing. What a vote would carry beside new
code (what the code does on nodes, who holds the name of an app that was split off, a role opened to linked
networks) is asked for only where the program there reads such an op (`vote_view::reads`), since a vote whose
one part nobody can take is refused whole.

## Starting a vote

Every press that changes what runs goes one way (`acts.rs` `ask`), whichever row it stands under:

1. The network is read again, and where it is not what the pane showed, the press ends with those words.
2. What goes is put together as an `Update` (crates/lib/screens/updating), the core, the web app, the programs, who
   holds the name of one that was split off, what the new code does on nodes, and what keeps an app heard by
   linked networks, and becomes one motion.
   release builds the request for what a followed network sends with the same crate, so the same update
   asked for by both is the same bytes, and its votes count together.
3. Files only the connected node has are put on the network one at a time (`acts.rs` `bring`), since
   a motion whose files are not held is refused. The halo's file goes before the node's, and one that
   is held already is answered at once, so a press that stopped half way goes on from where it was.
4. `Propose` sends the validators' people their request, with the note.

An open vote that brings another version than the one offered (a newer one came out before enough of the
validators agreed) holds back nothing: the new version is voted on by itself. The pane where that vote
starts says that the other is open, and leads to it (`Pack::other_vote`, `ByVote::others`), since whoever
started it would else take it for gone. One vote can bring the very version offered of one app and an older
one of another, so the pane for everything new tells of each vote once, with both (`ui/all.rs` `Told`).

A press can let one op ask the person, and only for a few seconds. Reading and putting often takes longer, and
then the host refuses what comes last and says that it is for the press alone (`view::host::needs_press`).
The pane shows no failure for that: it says that everything is ready, and the next press sends it
(`Went::NeedsPress`). What the person declines on the app's card leaves the pane as it stood
(`Went::Declined`).

The note is what whoever approves reads: the reader's own words where they typed some, else the note each
release came with. What approving gives beyond new versions is added whatever was typed: each app that is new
here because another's new code split it off, each role an app takes on that nothing here fills yet, each it
comes to take from every linked network, and each thing new code may newly do on the computers it runs on
(`Update::note`).

Taking back one's own change, and adding an app under a name one holds, ask no validator, and are sent as they
are.

## Everything new

"Ask to update all" opens a pane that lists all that is new, the core first, each with a tick. It is judged as
the pane opens and again at each tick, since leaving one out can keep another from fitting. What does not
fit has no tick and says why; what something ticked cannot go without is ticked for good. What goes only once
others have landed has no tick either, and does not bring them in. "Ask" puts what is ticked in one
vote, and after it passes programs lands the apps in the order they need.
What each app needs of the others is named to programs (`Step::after`), and one whose code or whose
base is not what was judged by then is left out alone, with those that need it (programs' README,
`Schedule`).

New rules of the network are never in it. They cannot be undone, so they are a vote of their own, and the
pane says that under "Not in it", with what is not here yet and what changes an app's own settings.

The button stands only where more than one thing can go: a single one has its own pane.

## Adding an app

An app is added with each need it names that the network lacks and has not scheduled yet
(`adding::to_add`), in catalog order. It lacks one that does not run, unless a program of the network's
own fills its roles (schedule-view `lacks`). An app that takes a role is `Publish`ed with it, a view alone
`SetView`, the rest `Set`. A role another program fills is not taken, and the pane says which program goes
on filling it.

- Where the reader holds every name, or nobody holds the namespace a new one falls under, and the code
  asks for nothing on nodes, they add it by themselves: one `Schedule` for each, one after another.
- Anywhere else all of it is one vote, with what its code does on a node beside it, because whoever
  approves the app gives it that too.
- A new name with no namespace has to name its owner, which only a founding can. So the page offers no app so
  named that does not run here (`Pack::drops_what_only_a_founding_adds`): the pack carries the code of one that
  no founding starts with any more for the networks that run it.

Nothing holds a new name to what it calls, so an app built for newer ones than run
here would land and answer nothing. The press judges it first as an update is judged ("Whether new code
fits"), and where something here has to be updated before it, says what and sends nothing
(`pack::check_adding`).

Once it is scheduled its pane says when it starts, with what starts beside it, and offers Take back until
then. A holder the node refuses to answer for shows in the app's pane, not over the list.

## How to recognise an app

The roster says which code runs. Its view gives the name the sidebar uses, even when this node's catalog
has no entry for the app or calls it something else. Without a view the name comes from the catalog or,
for an app outside it, from the words after the owner in its address. The row says what the app does even
after an update. Where the catalog does not name it, the first sentence comes from the view's description
or the program's own introduction. A missing description costs no app its row.

Anyone can call a view by another app's name. So `names.rs` keeps the real address with a name the catalog
does not give that app. It compares the two English names, not the translation the reader sees with the
English catalog. The list wraps it, search includes it, the pane gives it a line of its own and the
vote names the same app. These words decide neither where a row stands nor what can be installed.

## The apps a network made itself

They stand in a group of their own over the others, whatever is under way for them (`Group::Own`), and each has
a pane of its own (`ui/own.rs`): its versions, a file chosen as the next one, who looks after it, and taking it
off. `own.rs` says which they are and in which code each is offered.

**What tells them apart is the publisher**, the word before the `/` in an app's name (`Providers`). Whoever makes
what is offered here, the apps of the node's catalog and those other networks sent, provides every app of that word,
one no longer offered among them. A name with no `/` came with the network's founding, and one that this network
gave a provided app is that app still (`Renames`). Every other app is the network's own. No list of names stands in
the code, since this page is the same on every network. A catalog and releases that both read successfully can be
empty: there are then no outside publishers. If either cannot be read, nobody can tell and there is no such group.
`Shelf::lists_all` also requires the current plan to be read before Software offers to add an app from a file.

**An own app is offered by the network itself** (`Pack::chooses`): in the code that is scheduled for it, else in the
file the reader chose, else in the code an open vote brings, else in the one that runs. So all that the page
knows of an app that is offered holds for it too, from whether its new code fits to taking it back.

**Neither kind moves the other.** A network has its updates from outside going in by themselves while its own apps
change several times a day, and one press is for one of the two:

- a new version of an own app brings nothing with it. Where it calls what only a newer version of another app
  answers, the pane says which app has to be updated first, and nothing is sent (`Pack::joining`);
- an update from outside brings no own app, is not held back for one, and the vote for everything new leaves them
  out, as the count of new versions does (`Shelf::outdated`, `Shelf::updates`);
- taking a change of the one back leaves a change of the other to land (`Pack::is_ours`);
- an update from outside that a running own app needs cannot be undone under it, as for any other app.

**Whoever holds the name changes it alone** (`alone.rs`), as programs lets them: the press sends the change as the
reader, and it lands `NOTICE` blocks on, until when it can be taken back. Where the version needs what an update
still on its way brings, the change names that app (`Step::after`) and programs lands it behind that one. Whoever
does not hold it gets the same presses, and each of them asks for approval. So does the holder where the update carries more than the code (something
the code newly does on a node), where the app is one that programs lets only the vote change, and for taking off
an app that fills a role or hears of every op, which programs lets no account do.

**The first version can be a file too.** Add your own app leads to the app-making guide and to a local file picker.
The `.wasm` names the app and carries its code, screen, guide and declared requirements; no Files folder or earlier
registration is involved. Before the first upload `file.rs` checks whether this is a named app of the network's
own, whether another change is pending and which declared programs and roles are missing. It does not
bring missing dependencies. A file for a running own app goes to its update pane. Leaving the chooser's pane
before upload disarms the upload and releases the returned file handles. Once uploaded the file is readable by
workspace members and remains even if the reader cancels. With the code held, the same judge that checks other
additions checks compatibility. The preview explains what the screen can do on behalf of the person who opens it.
Only Add sends anything to Programs or asks for approval: the existing name and role authority decides which.
The schedule names any required earlier code changes (`Step::after`), without bringing their code itself.

**A new version is a file** (`file.rs`): one `.wasm`, which holds the app's name, its code, its screen and what it
needs. It is told apart on the reader's computer, by the name its code states, before the network keeps it, since it
keeps every code it was given. It has to be of the app whose pane it is, by the name the app runs by here or the one its
running code states. A screen with no program behind it states no name, so its file is taken for the screen whose pane
it is. Then it is judged as every update is, and the pane says what it was built from, whether it fits and whether the
version that runs now can come back. Choosing changes nothing yet. The file stands there until its code runs, so a
change the network refused says why beside it, and Cancel leaves it.

**Versions** are the one that runs and the one before it, which is all programs keeps. Who put the running one on
and when is `brought` of `Names`, and where programs is too old to say, only when is said. Each code says the
repository and commit it was built from, where it was built from one.

**Taking an app off** deletes everything it keeps, which nothing brings back, so the pane says that over the press,
and the app says it again where the reader confirms. A screen alone keeps nothing. Once an app is gone, or its coming
was taken back, the reader is left at the list (`has_gone_from`). One thing happens to an app at a time: while a file
is chosen or a change is to come or asked for, the other presses are not there.

## An app the network runs by another name

A name the pack gives an app and the name the network runs it by can differ, and then they are one app
all the same (`names.rs`). Two things make them differ. A network founded before a name had to say its
owner runs `chat` where the pack says `ducktape-industries/chat`; nothing records that, so the page
takes an app of that bare name for the pack's. And a network renames an app to a name of its choice,
which programs records and answers (`Renames`, at the height the page reads): the page takes it from
there and guesses at no name. The page lists such
an app by the network's name, as one that runs, and neither adds nor updates it from the pack: added by
the pack's name it would be a second, empty one, published over the roles the first fills, and code
built for one name does not run under the other. Where updates come from the pack, its pane says both
names. Where the network runs release, a release that names the app as it was before its rename is that
app's update, as release itself lands it.

Code names the apps it calls. So new code that calls or needs an app the network runs by another name
breaks the update, also where that code can run without it, since the network would lose what it has
now; and an app that needs one is not added. Each says which app that is, by both its names, and waits
until they are the same. A network that runs `chat` can rename it (programs' `Change::Rename`, which
this page does not make). One that renamed the pack's own name away cannot take it back, since programs
keeps a name that was renamed retired, so there the pack is what has to name the app as the network does.

## Where new versions come from

One of two owners says which versions are new:

- where a program fills release's role (`crosspond/release`), the networks that program follows;
- else the pack the connected node keeps, so a network founded before release existed, or one that
  never added it, updates from its app alone.

The pack stops where release starts because it says only that two codes differ, never which is newer;
release takes only a followed channel's newest release, so it knows. There the pack still offers what the
network does not run yet, to add.

What a followed network sent stands in the place of the pack's code for that app (`channel.rs`
`Brought::over`). It is found by the name this network runs the app by, whatever the release named it. What
came from a channel no longer followed is left out, so nobody puts on what a network they stopped trusting
sent. An app that was a screen alone and became a program can have a newest release of each kind under one
name. Of the releases that are updates, `channel::updates` takes the one of the kind the roster says runs
here. Only where there is none does the other stand there, so the pane can say why it cannot go in. The
pane, the list of codes here and the vote all take that same release. The pane says who sent it, by the
name their link goes by, its release and its note.

- What is not here yet, or failed to come, is fetched first (release `Go`), where release takes that from
  the reader. What is on its way is stopped by Stop fetching (`Withdraw`).
- What also changes an app's own settings has no press here, since the page keeps the live params. Its
  pane says that whoever holds the app's name does that.
- What release held for review waits like the rest: the check here judges it with all that goes beside it.

A followed network sends its releases one by one. While they are still coming (release `Coming`) a line
over the list says how many are here, and release asks the validators by itself once the sender said that it is done, so
most people never press anything here. Where that ask was refused, the line says why, and where some are on their way
while crosspond says that not everything gets through (`refused` of its `Link`), it says that.

release is told nothing of a vote. It hears from whoever keeps the programs and the votes what became of what
it brought. The
view knows release by the role and never by a name (crates/lib/screens/releaser), so a network may run a release of
its own. Whom the network follows, and whether what they send installs by itself, is a setting of the
whole network, and the line that says it follows none, or isn't linked yet with the one it follows, leads there.

### Which of two codes is the newer

Only a channel's numbers say it (release README). For each update that came, the page reads what the
network that sent it says of the code that runs here (release's `Origins`). A release with a lower number
than that code's own on the same channel is no update and is left out. Where the numbers do not say, since
that code came with the founding, by hand or by another channel, the update is offered with a line that it
may be older (`Update::may_be_older`) wherever its vote starts, since an older version may not read what a
newer one wrote. A release that takes no such query leaves the page as it was.
A network without release is offered its node's pack, which carries no numbers at all, so the list says
that over it.

## Whether new code fits

A press on an app brings its new code onto the network and judges it, which changes nothing that runs, and
starts the vote at once where nothing more would change than the person asked for
(`Pack::is_all_that_was_asked`). Where more apps have to go along, some have to wait or do not fit, or the
new code does more on a node, the pane shows that and the next press starts it. What was judged holds
only beside the codes it was judged beside and for the codes that were offered then, so the page drops it
once any of either changes (`Pack::still_judged`): no vote starts for code that nobody judged.

A check belongs to the pane its press was made in (`Asked::place`). An app's pane shows and starts only what
was asked for that app, also right after "Ask to update all", and the pane for everything new only what was asked
for all of it (`Software::checked_for`). A vote whose check outlasts the reader's stay on its pane is said by
the name it was pressed for. Only why an app does not fit stands on its pane whichever press found it
(`Software::unfit`), since the pane for everything new sends the reader there for it.

The check puts the code of the apps asked for from the node's archive (`op.put`), save what a followed
network sent, which the network holds already. It then grows the set until nothing joins it: each need the
catalog names that the network lacks (`Judge::needed`: an update leaves off one this network took off, unless
the new code itself requires it), each app the new code split off that does not run here, each whose
newer code it has to come after, and each app the new code calls whose live code does not meet what
that code was built against, where another code is offered for it. Programs call each other both ways, so
most update only together.

A put ends once enough validators hold the code, and where too few of their computers are on it goes on
waiting with no refusal. So the pane says what it waits for from the start of a put to its end, whichever press made it
(`puts.rs`), and says nothing where the network holds the code already.

The set is judged as the network will run it, by the judgment release's own check makes
(`program::schema::judge`), over sections of the code read through the host (`blob.section`):

- the new code is of the kind that runs: a screen alone, or a program. A name is one of the two, so programs
  refuses either over the other, and the two share no interface that could tell whether what one made opens
  in the other. How such an app is changed over stands in the guide agents read (updates README);
- the new code reads the bytes of the code it replaces as that code did (`judge::breaks`). An answer
  that gained a kind earlier readers can't read (`Change::Outgrown`) is no reason to stay behind: the
  contract gate refuses it before a pack is made, and a network founded before such a change has only
  this code to go to;
- each program the new code calls meets it: it reads each op and query the new code can send as the
  new code writes it, and answers with nothing the new code cannot read (`judge::meets`, over that
  program's `ducktape.schema` and `ducktape.answers`). That program's code is the set's where it is
  in the set, else the code scheduled for it, else its live code. One the network does not run stops the
  update only where the new code's `ducktape.requires` section says it cannot run without it
  (`judge::Call::stops`);
- each app the new code split off since the code it replaces (`Program::SPLIT_OFF`) runs here or is in the
  set, and where newer code is offered of an app it lands after (`Program::LANDS_AFTER`), so is that (release
  README, "An app that was split off"). Where that newer code does not fit, this one waits as well: it would
  fail beside the code that runs. An app that the replaced code named already is no need, so one this network
  took off again is not added by a later update;
- each app its screens ask, which its `ducktape.asks` section names (`program::asks`), knows what they ask of
  it, where the network runs that app. So does each app that a screen with no program behind it asks. Code
  from before that section names none;
- the network runs the protocol version the new code runs since (`ducktape.since`, `judge::since`).
  Code for newer rules waits, and its pane leads to Core, where those begin. Rules begin at a block that
  writes nothing, so no answer moves then: the plan holds that block (`Pack::next_rules_begin`), is read again as
  it passes, and holds the version in force at the tip read with it, never at the block what runs or what
  the network recorded was answered at: nothing but schedule-view's `rules` can make one. A check says which
  version it judged by, and stands no longer than that version does.

An app that breaks one of these stays on the code it runs, and so does every app that needs it. Its pane
says what has to come first and whether it has come (`Checked::unfit`, `judge::Reason::says`); what the two
codes differ in (`Reason::shows`) is for whoever reads code, in the closed Code row. It holds nothing else
back: the rest is judged again without it, and goes. Anyone may run an app of their own under any name, so
the pack's app of that name may never fit, and it must not keep a network from the updates that do.

An app whose new code calls another's new code, needs an app the set adds, or names one it lands after goes
after it (`Checked::after`). So does an app that needs one here whose change gives it a role, since the one that
needs it may ask that role as it lands. Every need is said, also where two need each other: which of them
goes first, or that they go as one, is programs' to say by the rules of the block they land in. An app that
needs none goes with none, so programs knows it was judged and reads no order off its code.

Apps that need each other change all in one block or not at all (programs' README, "Changes that land as
one"). The page says so of each such set before the vote starts and while its change is to come
(`Pack::as_one`), only where programs says that it lands them so (`as_one` beside `Changes`). What only one side
needs stands as "It changes once Forge has".

### The page's own newer version

What does not fit is this page's judgment, and one built before codes said a thing of themselves reads what it
does not know as a break. A page from before 29 December 2026 took each new trait of a program for one, held back
Programs and six others for it, and with them its own update, which waited for Programs: nothing was left to ask
for, and only the page that was held back could have told. So two judgments of this page hold back no newer version
of it (`Pack::this_page`): what it finds in that version's interface, and that the pack's programs, which the version
would land after, does not fit. All else holds for it as for any app. Where the pack's programs fits, it goes after
that one ("The pack's programs goes first"). It stays where it could not run here, and where it would ask what runs
here for something that does not know it, since a page with an empty list tells nobody more than the one before it.

Where it goes and something else stays behind, the pane says to look here again once it has changed
(`Pack::looks_again`). Its role is how it is known among what is offered, whatever name the network runs it by.

### One that was not updated

Where the version offered was sent before and did not go in, the app's row says "Not updated", and its pane
that it runs as it did, and why (`tried.rs`, `Pack::did_not_change`). Two owners know it, and both are
asked: programs, that the network refused the change (`Changes` that did not land), and whoever takes the votes,
that one passed and the program its part went to refused that part whole, or left this app out (`Votes` that
passed, the last ten).
The last try is the one told, and where both tell of the same one, programs' reason is. Of a set each app
says it, with the one that was refused by its title. The vote can be started again there. The line is gone
once another version is offered, a change is to come or a vote is open, and an app somebody took back never
had it.

### The pack's programs goes first

Whether a change is taken is programs' to say, by the rules of the code it runs when the change comes,
never by those of the code the pack carries. One built before a role name could hold a namespace refuses a
chat that fills `crosspond/messaging`.

A change that puts new code under an app that runs, or adds an app beside others of its namespace, names
nothing the running programs has not taken already. One that adds an app of a namespace nothing here runs
in, or fills a role nothing fills here, does (`Pack::may_be_refused_by_older`). So where the set has such a
change and the programs that runs is not the pack's, the check answers the smallest set that puts
the pack's programs on: programs, and what must update with it, with the web app and the old page's removal
where they were asked for. The pane says which apps come after it (`Checked::later`).
That first set is judged by the older programs too, so nothing in it may name what only a newer one takes:
programs calls no app that fills a role in a namespace (crates/founding/tests/updating.rs). So what only
a screen of that set asks of another app brings that one along no earlier than the rest, right after: until
then that part of the screen is empty (`Judge::leaves_screens_for_later`).

### A role an app takes on

A role the offered code fills and nothing fills here is published with the roles the app fills already: the
code states them (`Stated::fills`), and of code another network sent the view reads them itself once this
network holds it (`channel::roles_filled`). A role is the network's to give, so the pane names each one before the
press and the note names it to whoever approves. release asks for a seat by itself, with the code that takes it
on, and leaves an office to a person here (its README, "One vote for all that came"), save one of an app that
comes along with an update and that linked networks don't come by (its README, "An app that was split off"). A role a program of the
network's own fills stays with it.

A role linked networks' packets come by (`crosspond/…`) starts closed to all of them, while they send by it as
soon as they hear that the app speaks it. So the vote that gives an app such a role also opens it like the
roles the app fills already (`linked.rs`, `OpenLike`): the network has said by those who may reach that app. Which
linked networks that is, and whether one that joins later is among them, the program that keeps the links works out
as the vote passes. One that leaves `OpenLike` out opens a new app to each linked network by itself, and is asked
for nothing.

An app may take such a role from every linked network by its own code (`Stated::every_link`), and then
the links open it once the app fills it, and the vote opens nothing for it.
That is a power whoever approves gives too, so it is said wherever new code brings it, with a role the
app fills already as well (`linked.rs` `EveryLink`): in the pane as it opens, and in the note. Code that
is here only once a press put it is read then, and what it says is shown before a second press asks for
the vote. An app that is added says it the same way, and where its code cannot be read once it is put,
no vote is asked for.

## Taking a change back

Take back stands in the pane of an app with a change to come, whoever made it, and cancels it with what
cannot stay without it (`Pack::goes_back_with`), which the pane lists:

- with each update that goes back, the updates for its block or a later one, which were judged with it in
  place;
- what names a new app that goes back as a need, or lands after it;
- a new app that was added only for what goes back.

What the reader scheduled they cancel by themselves; the rest is one vote for all of it. Where both are
among them that is two presses, and the app whose pane it is goes last, so the button stays until all of
it is sent. A change that brings no code (an app removed or renamed, a hook) stands in the same place with
who made it, since an account that holds an app's name changes it with nobody asked, and this is where the
others see it in time.

Take back cancels changes to what runs, and nothing else. What the vote allowed on a node stays allowed to
the app, on the code it keeps.

## Undoing the last update

An app whose code changed can go back to the code it ran before, by a vote its pane starts, or by one press of whoever
holds an app the network made itself, with no node or network to ask for it: programs keeps that code (`before` of
`Names`) with when it changed, and the network runs on whatever it wrote since. Nothing here restores old records. So
the version before comes back only where it still reads them, and the page says before an update, and after it, where it
does not (`undo.rs`):

- its records are kept alike: the two codes declare the same tables of the same rows, and the newer one
  names no walk over old rows that the older one does not (`Program::WALKS`, `judge::no_way_back`). A
  table only the newer one keeps ends the way back too, since the older one leaves it as it was and the
  next update would trust it. Code built before walks were named, which keeps places of them all the same,
  leaves it open which ones it made, so an update from it to code that names some cannot be undone;
- the update gave the app no role: it stays with the app, and the older code never filled it. programs
  keeps no way back from such a change;
- no app that runs needs the newer code: each program's `ducktape.calls` is met by the running version and
  not by the one before. Where that app's own last update brought the need, the pane says to undo that one
  first. This reads the code of every program, so it is asked by the press and not as the pane opens.
  A screen that asks what the version before does not know holds no undo, its own or another app's: undoing
  is the way out of a bad update, and part of a screen left empty is less than being held in one.

What an update would leave no way back from is said before its vote starts (`Checked::for_good`). The pane
says it as it opens where that can be read then: of a role, which the offer names, and of code a release
brought, which is held already. The rest of the node's pack comes by the press, so there the page stops
and asks once more. The one vote for all names every app whose update cannot be undone.

An undoing is a change like any other: the page offers the version before in place of what came for the app
(`Pack::turn_back`), judges what that code calls, and it is voted for, waited for and taken back as an
update is. The version before is of the kind that runs, not necessarily the kind the pack offers: taking
an app off to change its kind leaves no version before. A page opened later finds an undo under way by the
code that is scheduled or voted for
(`Pack::goes_back`). Once it landed programs says the newer code was undone, and neither the pack's copy of
it nor a release of the same code is offered again: the next other code is. The version before, where the
pack still carries it, is never an update either; a release that brings it is one, since its network
numbered it as newer. An app the network made itself is put on that update again by its file. Where programs names
no code before, no pane offers this.

## The web app

The web app is an update like the apps, in the same list and by the same presses, but programs does not land
it: it goes up as the vote passes (`WebUpdate`, which names the page it replaces, so an older vote that
passes late brings nothing back). It needs no app and no app needs it.

The node lists what its pack holds with each blob's kind (`tells::Pack`), and the page takes the one of kind
`web` (`validators_role::web::KIND`), puts it under that kind and passes over every kind it does not know. It is
new where the archive the network serves (`web` of `Settings`) is another, or where the network has voted for none.
The page served before that one, which stands beside it, is no update where only the pack carries it: a network
that voted for a newer page by hand would else be offered the way back as news until its nodes run a newer
ducktape. Of any other page nothing says which is newer, so the pane says that it comes with the ducktape
this node runs. An app or a node too old for it lists no row for it, and the rest updates as it did.

## Core and Halo

The core is what every computer of the network runs: the node, and the halo that does the apps' work. They
are one version and one vote. On a computer that has a node the halo runs inside the node's own process, so
the two are never apart there; the halo's own file is for the computers that have no node, and voting them
apart would leave the same code at two versions for good. The page still lists them as two rows, since a
reader looks for either, and each row's pane lists its own computers: the members of the network for the nodes
(`validators_role`'s `Computers`), and those of halo's `Computers` whose key is no member's for the halos. The halo inside somebody's app tells neither
the commit it was built from nor a voted core, so nobody can say from the page whether it is behind: it reads
"Not said" and counts as behind only once it tells that it went back from a voted core.

Which core is newest is the connected node's to say (`tells::Core`), and it offers none older than itself,
since a core that cannot execute the network's protocol would stop it. The page sets that beside the core
the validators voted (`core` of `Settings`). A core a followed network sent stands in place of the node's offer; one
for an older protocol than the network runs is no update, nor is one release holds in `Review` because it may
be older than what runs (release README, "A newer core"). Where the vote took it up already it still
stands there, or the node would offer its own older build back. The pane names the node's offer by the commit it was built from,
as it names what runs, and says only that the node offers it where the node cannot tell the commit.

A vote for a core is a `CoreUpdate`. It names the files, the source they were built from
(`tells::CoreSource`) and the decision it was made on (`decisions` of `Settings`), so one left open does nothing
once the network decided otherwise. Where an open vote names no source, or another than this page was given for the same
files, the pane says so with both and the name of somebody who voted for it, to ask before approving: the
source is the word of whoever opened the vote, and `ducktape core check` holds the files against it. A core
a followed network sent names no source, and the pane says instead which release it came from.

Validators restart into a voted core one at a time (`turns` of `Settings`), the first of them on trial, and the
pane follows that (`core/turning.rs`): who tries it first, who restarts now, who is still to come, and how many
run it. One vote can be needed on the way:

- *Ask to try it again*, after the first went back to the version before. The network goes on as it
  was, and the pane says so first.
- *Ask to let another go first*, while the first is away and seven or more validators can spare a
  second. With fewer the pane says what is left: its owner, by name, starts its computer again, or the
  validators vote it out (four to six).
- *Ask to begin the new rules*, once a quorum of the validators executes a newer version than the network
  runs and none is on trial (`Begin`). It names no block, so a request answered days later still
  begins them. A validator still on an older version stops following the network then, and the pane says so.

A network whose protocol is older than `Version::Running` does not hear what its nodes run, and nodes built
before it take no voted core by themselves. Its first jump is an `UpgradeVouched`, which speaks for the
voter's own node, so nothing is asked for here: the pane gives the command to run on each validator's
computer, with the numbers of the open vote that can still pass where there is one, since votes with other
numbers do not count together. Such a vote names the block the rules begin at, which has to be ahead as each
vote is cast, so the command follows the chain while the page is open (`Core::by_command`). With no vote open
its block leaves at least three minutes for each vote it takes, and every page names the same one meanwhile.

Where nobody votes on a core (the program that takes the votes takes none, or names no `decisions`), both panes say
that whoever runs a computer updates Ducktape on it themselves, and start nothing. The computers are listed all the
same, and a row says how many are updated where one is behind (`Stands::ByEachOwner`).

A core is judged beside no app: no version it brings needs an app's update (core `abi::version`).

## An app's part on a node

An app whose code runs partly on nodes states what it asks for there (`Program::REQUIRES`, packed as
`ducktape.requires`). The picked app shows that in plain words, whether or not the connected node offers the
app, and one button that opens the page where somebody chooses the nodes that run it
(`duck://<network>/<whoever fills halo>/run/<the app>`): placing an app on a node is no update, and is asked
and answered there for every app alike. It is left out for a running
app the network allows nothing yet: the vote above it lists all the app asks for, and no node may run it before. A
running app that the network lets run on computers and that none runs reads "Needs a node" in the list.

Only the validators' vote gives an app more. Halo takes back what a new version stops naming, from
both the network's grants and the computer owners' permissions. A later version has to ask again. The page asks `computers_view::unvoted` what the vote has yet to say of the code an app is added with,
the code an update brings and the code that runs. On first install, optional powers reserved to the
computer's owner, such as reaching local servers, stay out as at founding. The rest is one op, `Permit`:

- for the first two it goes in the same vote, and the pane shows it above the button. Where the network lets
  computers run the app already, a new power over a computer (any grant but writing to the
  network and taking connections) goes in no update, with whatever else that app would newly do there
  (`Row::waits_for_owners`): each computer's owner says yes to it apart from any update, and an app whose code
  needs it stands under "Not allowed yet" once it lands. It allows nothing
  the check did not show, so one that may do less since then stands there too. The vote leaves such a part out
  where the change it is for was left out;
- a running app that lacks something its code needs stands under "Not allowed yet", with a vote of its own to
  allow it. halo takes that vote once the owner of each computer that runs the app said yes to what it would do
  there, so on the reader's own computers their yes goes with the vote as one act (`Ask::yes`), and the pane
  says so over the button. Where the computer is somebody else's, halo's refusal names whom to ask;
- what the code states as optional it does its work without, so an app that lacks nothing else stands among
  those that run, and its pane offers the same vote quietly, under "On people's computers" (`Row::offers`).

Nobody can agree to what is not said to them, so where the code asks for a grant this page is too old to
name, the page asks for none of that app's, and says so where the button would stand (`Row::vote`,
`Row::unnamed`). The app is added or updated all the same, and stands under "Not allowed yet" until a newer
page allows it.

The lanes that part of an app answers on need no vote: its code opens them itself once a node runs it
(`halo_role::placed_opens`).

## One page on every network

A network once had two of these pages: `ducktape-industries/apps`, a view alone, which could only add apps,
and an Updates page, which rode the updates program. A page that can only add takes a name the network does
not run yet and can never replace itself, so this page keeps the updates program's name.

Where the network still lists the old page, it is one of what is new (`old_page.rs`), and the vote removes
it (programs `RemoveView`). Nothing needs the old page and it needs nothing. A node whose older pack still
offers it offers it to nobody here.

## What is read, and what a refusal costs

The page is put together from these reads (`lib.rs`, `shelf.rs`):

- what the node offers, its catalog (`tells::Catalog`) and the web app of its pack (`tells::Pack`), by the names
  of `node_wire::tells`;
- what runs, what ran before it and who fills each role (programs `Roster`, `Names`, `Renames`, `Filled`);
- what others sent (release `Latest`, `Follows`, `Wanted`), and the roles its code fills where it is here;
- what is planned over those three: what is scheduled and in which order (`Changes`), the open votes and whom they
  wait on (`Votes`, `Voters`), what release says of the codes that run (`Origins`), the rules in force
  (`Settings`), the clock;
- the networks whose updates come here, by name (`senders.rs`), and what is still coming (`Coming`);
- how the apps that run stand on a node: what the vote has yet to allow the code of each, and which run on none
  (`nodes.rs`);
- the core, with its own reading of the open votes, so nothing refused there costs an app its row.

What the node offers, its apps and its core, follows the release channel the node was built from, and no block
says that the channel moved. So both are read as the page opens, for another reader, after each press, and each
time the page comes back into sight (`host.visible`): an app keeps an open page for as long as it runs. A page
that stood open can still name a file of the release before, which its node no longer has to give. So a put the
node refuses is held beside what it offers now (`puts.rs` `refused`), and where that has moved on the press says
so in place of the node's words, and the next one brings what took its place.

The rest are programs' answers, and those stand: the node says when one moved, and the page also reads them
after each press and as a block something waits for passes, one a change lands in or one newer rules begin at.
That is once for each such block (`read_anew_at`): in a browser or on a phone the reads take longer than a block
where many newer versions wait, and begun again at each head they would never all be in.
What is planned is made of the first three, so it starts once none of those is on its way, and the page changes
once that and how the apps stand on a node are in: an app that has just landed is not shown as one to update
between two reads, and one that waits to be allowed is not first shown among those that run.

What an older release does not answer yet costs nothing here: what it would have told is left out
(`all_where_known`), since a network may run a release of its own.

What the node does not tell this reader (`host::stands`), as at an address that shows a visitor less, is one
line with no Try again, which would be answered the same: over the list for the apps it offers, and in the
core's pane for whether the version that runs is the newest.

What was read stays as it was where a later read of it is refused. One that was never read costs its own part
of the page, which a line over the list, or the pane it belongs to, says with a Try again of its own. The line
stands as it is while the press on it reads, with a circle where it was pressed, and goes once the page is laid
out with what was read: were it to go and come back, the list under it would jump twice. Without
what is planned the list stands and nothing is added, updated, undone or taken back, since it may be
scheduled already. Without what runs nothing tells an app that runs from one to add, so there is no list, and
Try again reads the whole page.

## By the keys and by ear

The list is one Tab stop (`design::composite`): an arrow picks the next row and its pane follows beside
the list, so the next Tab is the pane's own act. Where the page covers the list an arrow only moves and
Enter opens: the keys go to the page's Back, and Back gives them to the list, at the row it left. A row is
named by its app and describes itself by its state and its words, and a search says how many rows it leaves.

A press turns until the page has read what came of it, so the vote it started stands in its place, and what
was sent is said then (`Software::sent`), since the pane that changed may be out of sight. What it was
refused for is an alert, and what a check found is the pane's own line, said as it comes. A code is drawn
whole, and a press on it copies it (`design::value_to_copy`).

## What the pane says

The pane leads with the name, how it stands and its id. On a page of its own the page's head says the name
and the id, so there the pane leads with how it stands. With nothing picked the pane beside the list is
Core.

Nobody decides anything by a hash, so the codes, where the new one comes from, the block a change lands at,
what two codes differ in and release's reason for holding one stand behind one closed row, Code, at the
pane's foot.

Where the program filling release's role answers for checksums (`Checksums`), each code there also says
the network that released it, what it was built from, how many validated there then, and its checksum,
which a press copies as the whole text, since that is what anyone needs to compare a file with it. A code
and what is said of it stand together, apart from the next code: one that came with no checksum says
nothing more, and must not read as built from what the next one was. Under the codes a reader pastes a
checksum they were given, and the pane says whether it is of the live code, of the new one, of the one
before, of another file, or not as it was issued (release README, "The checksum of a release"). That is
worked out here from the pasted text alone, with the reading release's own `Compare` uses. A release too
old to answer leaves the codes as they are, and the host's log says why. Core, Halo and the web app have no
such row: their checksums are read with `Checksums`.

When a change lands is said as a time of day, which `view::block_clock` counts from the newest block and the
blocks still to go. Each head corrects it once it is a minute off (`BlockClock::heard`), so the page redraws
only where something it shows changed, and blocks that come late move the time. A change's block is the first it can land in: programs
keeps it scheduled past that block while the network has not prepared its code, or while an earlier change
of the same app still waits (programs' README). Such a change stays on the page, is not offered again and can
still be taken back, and the pane says "once the network is ready for it" in place of a time. One sent to
land after others names them in its pane while they wait (`Came::Waits`).

What a press leads to is said under it, how far it is as much as why it was refused, so the press keeps
its place under the pointer. It stands in the pane it was pressed in, and not on the row picked next. It stays
while no account is told, and goes once another account is here, with the page as it was read for the last
one and with what is left of a press under way, so nobody signs the rest of what another began. Where search
or a filter leaves nothing listed, the list says "No apps match".
