# sidebar

The sidebar is the app's own list of a network, and the first thing a person sees of it. It holds nothing itself: it
draws what the other programs answer, for the one person looking. How they arranged it is theirs alone, sealed to
their devices and the same on each of them. So for somebody's sidebar you are a guide and not a hand, but what you do
elsewhere changes what they see in it.

## Where things are

From the top down, on a computer; on a phone the dock switches between Desk, Folders and Resources.

| Part | What is in it | What puts something there |
|---|---|---|
| Now | the last three things others did here | anything anyone does that this person may see |
| What waits on you | questions, and requests to sign, only this person can answer | approvals, task and any program that keeps such a list |
| Desk | what this person opened, starred or was told of | opening it, a mention, a direct message, a request |
| Folders | the network's folders with the rooms, pages and tasks filed in them, the same for everybody, and this person's direct messages | filing it in hierarchy |
| Resources | every app that has a screen here, with a word on how each stands | adding the program |

A new tab on a computer shows a field that finds anything by its name, then what this person last had in front of them on
that computer and shows in no tab now, then the apps.

What people ask most:

- *"I can't find the page you made."* It is filed nowhere, or they never opened it. File it in Folders, and give
  them its link.
- *"How do I send someone its link?"* Right-click the item or app, or hold a finger on it, and choose Copy link.
  The link opens the thing itself. Sending it gives nobody permission to read it.
- *"How do I keep it there?"* The star on its row keeps it on Desk when you press Clear, and on a computer so does
  having it open in a window or tab then. To take off just that row, even a starred or open one, choose Remove from
  Desk in its menu or press ×. The page or room itself stays.
- *"My Desk is a mess."* Tidy, beside Clear, asks an agent they pick to group the rows and take some off, in their own
  words if they give any, and Undo puts it back. A row's menu (right click, or a long press) has Put in a group.
- *"Where did that room go?"* It was archived, most likely: that takes a room out of every list, with all that is
  filed under it, and only a starred row of it stays. Search finds it by its name, marked Archived: at the top for
  whoever types how its name begins, below the rest under Chat for another word of it. Whoever may change the room
  opens it again there with Unarchive, and it is back where it was.
- *"Where did my page go? It was in Folders."* The room or the task it was filed under was archived or finished, most
  likely, which takes everything under it out of Folders. hierarchy's `trails` says what it is under. Search still finds
  the page by its name, and filed elsewhere it is listed again.
- *"How do I search?"* ⌘K on a Mac, the magnifier beside a place's name on a phone. It finds things by name and by what
  they say.

## Put something in front of somebody

File what should last: a page or a room in the folder it belongs to is found by everyone, next month too.
Mention the person for what they should see today: it lights a row on their Desk, and a phone (attribution's
`## Reach a person who is away`). Doing both for every small thing teaches people to ignore the second.

You can't read somebody's Desk, star a row, or tell what they have seen there.

## Have your program show here

A program you write shows up by what it answers. None of this is registered with the sidebar, which knows no program by
name.

| What a person gets | What the program answers |
|---|---|
| finds its things in search, and so does an agent with `network_search` | the query `links_found`, and `links_inside` where it keeps no index of what they hold |
| sees a name, not a bare link, for its things | `link_previews` |
| sees a name for a screen of it that a link opens | nothing: its view's `PLACES` names each by its route |
| sees in Resources how it stands | `link_glances`, for the program's own address |
| gets its questions in what waits on them | a list registered with attribution (`RegisterAsks`) |
| finds a row on Desk when it concerns them | a notice through attribution (`ReportWorded`) |
| sees a dot on a thing's row while a conversation there has something new for them | the trait `resource`'s `Describe`: of the conversation its `Label`, whose path is the row's link, and of that link the conversation. A conversation whose id shares its words with a row's link, as `12-0-3` and `12` do, is taken for that row's without the second, and so alone one row stands for several conversations: give no conversation the words of another thing's link |

An app in Resources is a program whose view has a screen of its own.

When a view of yours stops, the person sees that and can copy what happened: ask them to paste it to you. The report
they can send with a press goes to whoever makes the app, who can't mend your view, so the app offers it for their own
views alone.

Another sidebar altogether is a program of yours in the `sidebar` role, with a view that sits in the app's sidebar slot.

## Links

The sidebar has none worth sending: it is the frame the others open beside. Link the thing itself, from its program's
own `## Links`.

# Inside sidebar

What only somebody who changes the sidebar needs. The program answers no query and takes no op; it exists so that its
view (`crates/app/sidebar/view`) rides its code and the `sidebar` role can name it (`Program::FILLS`).

## What the view does

The app seats the view of the program in the `sidebar` role in its sidebar slot, and once more in each empty
tab of a computer ("In an empty tab"). The view declares `Capability::Slot`, and only a view seated there is
answered on `slot.*`:

- `slot.windows`: every window and its panes, each pane as its program, its item and its title.
  The item is what the pane's view answers `host.item` for its `host.showing`, else that
  `host.showing`; the title is the view's `host.title`, which names the place its
  `host.showing` reports by the end of the same turn. While a pane's item is still asked it names none, and it names none when its view answers an empty
  item: the route is none of that program's items.
- `slot.showing_from`: one item each time a pane comes to show an item (its window, program, item and
  title, and what the pane showed until then in `before`, empty when it showed none), and each time
  the title of the item a pane shows changes (`retitled`, with `before` empty), in order. Each comes
  with the number of the visit whose item the change opened (`link.visit`'s `origin`), and with none
  for any other change: the places a view shows on its way there, and every change after it. A host
  before level 54 refuses it `unknown_request`, and one before level 76 names no visit.
- `slot.close`: the view closes every pane of its network, in any window, that shows an item.
- `notify.held` and `notify.menu` (level 119, the notifier): the notices this device holds, of which the
  notifier picks what the computer's menu bar lists (`menu_bar.rs`): whoever rings the reader, then what
  waits for them, three rows between them and one that says how many more; then what is unread, a row
  for each thing it is about, four of them. Pressing one opens its newest notice. The list of them all,
  under the bell and in a phone's Notifications tab, is `ducktape-industries/notices`
  (`crates/app/notices/view`), which the view names in its manifest (`View::NOTICES`).
- The view that stays over every screen (level 128) is `ducktape-industries/quickchat`, which this one
  names in its manifest (`View::OVER_ALL`), for whoever fills the sidebar decides what a person of this
  network has at hand on every screen. A network whose sidebar names none, or names one that does not
  run, has nothing there.
- What stands in an empty tab (level 142) is a page of this view, which it names in its manifest by its route
  (`View::SPOTS`): "In an empty tab", below.
- `slot.unread` (level 65): the items of this network with notices that show as new, which leaves out
  one of a message its conversation is read past, each with its program, its title, how many there are
  and when the newest was posted.
  The sidebar's notifier reads the reader's notices by the `notifications` trait's `Told` (on a first run what
  stands and the newest number there is, so it reads none of the account's past; from then on what came after
  the last it read, a page of them finished in one ask) and files each under the place its object sits at, by
  the item that place's label names. A
  notice is filed only where its strength tells the person (`model::tells`, the rule Desk's rows
  follow too): `ring` and `alert` always; `present` while it is followed as it happens, passed
  over when caught up on; `quiet` never, so no notification row,
  banner or push shows a quiet notice. It is the one notifier that raises what a program reports,
  whatever program that is, in the words the role answers: a `ring` is handed on as a
  call, with the link that leaves it, and what `waits` on the reader alone as one that needs their
  attention. A ring that still stands is raised however late this device reads it and whatever
  another device received, since someone waits now. Any other notice made while this device was away is
  new, a banner, only past the change through which the account's devices received their notices
  (`received`, which each page says). One already received on another device
  raises no banner and stays unread, since that a device showed it says nothing of whether the
  person looked; one taken back meanwhile comes without words and is never filed. A notice is
  followed as it happens when the answer that brings it is of the block that made it, so one made while
  the ask after another notice is on its way is read as one missed. The notifier hands each to the
  host finished (`notify.filed`): its words, the link it opens, the program and item it is filed under,
  the thread it is a reply in and when it was made, as the notifications role says it, under a tag of
  the object it is about, by which one taken back comes down (`notify.unfiled`). A host before level 118
  takes `notify.told` and finds the link itself, and one before that `notify.change`, which files a received
  one read. What was said sealed the role words without its text, so before it hands such a notice over the
  notifier has the host open it on this device (`notify.unseal`), where a view that reads there lent it what
  opens it, and puts what it opened to in the words (attribution contract, `NoticeWords::opened`): a message's
  first line, or a mail's writer above its subject. The device keeps those words in its own list of notices, as
  it keeps those of a message that was never sealed. This device's own `Received` never passes what
  its notifier already showed (Desk tells it from there, below), so the gate is decided
  only by what other devices showed, never by how this device's views race. A notice its program has no
  words for is passed and the reader's place moves past it; a page the host or node did not answer keeps
  the place. A page that told something is let go for the one after it, so nothing it held is worded a
  second time; one of quiet notices alone stands until there is more. The strength alone decides: a
  reply in a thread the reader took part in, or a message of a room they listen to, is `quiet` in the record
  and raises nothing, its row's dot being the involved place's (below), until the reader asks to be
  alerted of such notices (attribution's `AlertMeOf`), and then it is an `alert` there and is told as
  any other. Whatever a program tells a reader who turned it off (`KeepQuiet`) is `quiet` there too.
  A pane showing that place is the same item: its view answers `host.item` with that path for
  any route to the place, so a place, its notices and its panes are one row.
  The view dots each row whose item is here, and each row whose place the reader is involved in
  holds something new, tagged or not (`involved.rs`). The centre keeps a read position of every place
  the reader ever took part in (`host.read_places`, per rail program), thousands over the years, so the view
  asks `messaging`'s `Heads` (`Places::Unread`) only about those under a row on the screen: Desk's rows, the
  entries of the Folders levels unfolded and the list of the app a finger is in. A place is asked
  about from when its row comes until it leaves, as its position moves or its head does, so a row that
  has just come wears its dot once that is answered. A lit place is filed under the item its `Label`
  names: only its program knows which row that is. Which places go with a row is first told by their
  names, which costs no question (`rows_shown.rs`): each word of the place's id stands in the row's
  item, or each word of the item in the id, in one program by the name it runs under now. A row that
  no place goes with so has its program asked which conversation its link is about (the trait
  `resource`'s `Describe`), and that one is asked about with the rest. That is a question a row, and
  a Desk full of what the reader never opened has many such rows. Every place of the program is asked about
  in place of the links where that takes fewer questions even with each of them unread, which is one more
  for its label: neither many rows nor many places alone make a start ask much.
  The places are asked about on pages of twenty. A page first asks `host.read_parts` where this
  device began showing activity, and follows any starts not yet given.
  For that question alone, `since` is the later of that start (`display_after`)
  and the reader's `since`. Without a start the read position alone counts. An old reply thus
  stays old on a first visit, without passing a single post or hiding a notice. A new position
  replaces the question for that page without waiting for an answer at the old position. The
  centre owns reads, so a read anywhere on the device takes the dot away. Neither source of dots
  raises a row: a row comes from a notice the person was told (below). A host before
  level 65 refuses `slot.unread` `unknown_request`, and only involved places are dotted.
  Pressing a row, in Desk or Folders, by tap, click, Enter or Space (each reaches the view's one
  press), puts out the light of everything its item holds, threads included, and of every involved place
  lit under it (`read.rs`): for each row that shows as new under it in the centre, the view asks the
  oldest such link (`slot.oldest_unread`), and tells that link's conversation read through its own
  newest message (`messaging`'s `Heads`, of a resource or of a part of it such
  as a page block's comments; `host.shown` with `since` and `read_to` at it), until none is left in a
  conversation not yet told. It says that nobody looked at any of it (`unseen`), so each notice stays
  listed and unread until its own message is on a screen, or it is opened or cleared: with the light
  out, it is how the person finds what they have not seen. A notice linked to no conversation is read as
  the pressed item's pane comes to the front; that changes what the centre shows as new, and the press
  goes on from there until nothing the item holds does. A notice can also come before its conversation
  lists the message it names (a sealed one no block carries yet): the press goes as far as the
  conversation does and goes on once it lists that message. An involved place is told read through its
  own newest message the same way. The press closes and moves no pane.
- `slot.rail`: the programs the app offers, with their labels, groups, unread badges and faces (the
  icon and tint each one's view manifest names).
- `slot.findable`: the view hands the host the rows Search can find by nothing else. An app itself is
  left out, on Desk or filed in Folders: Search finds every app by itself. From level 116 what a
  program answers `links_found` for is left out too, since that program is asked (below), but for a thing
  the program says it finds by no such title (`Thing::is_found`), as an HTML page of Files, which is found
  by its name and called by the title inside it. A host before it is handed every row.
- `slot.askable` and `slot.questions` (level 118): what the person presses in the app itself
  for this network, which the notifier does (`errands.rs`). They can ask the agents that hear them (`agents`' `Askable`), while a program here takes
  questions (the trait `questions`); a question goes on in the conversation the person has going with that agent
  (`Talk::Going`), under the message id `ask-<key>`, and with no words it opens that one (`Open`). Each
  key is posted once: it is looked for before it is sent and after an answer that does not say, so what
  the person sends again is found where it is there already. What is out as another account takes the seat
  ends in doubt, since it was not that one's press.
- `slot.typed` and `slot.found` (level 116): what a person looks for in Search, told to this program's
  notifier on every connected network, and what it finds there (`finding.rs`). What a session outside the
  app asks beside it (`SlotTyped::asks`) is answered apart, once and whole, and moves nothing the person sees. It asks every program whose
  schema has `links_found` (`store::found`), all at once, so a program nobody here has heard of is found
  as chat and pages are. The answers are one list: what is called that comes first, the best fit
  (`words::Fit`) leading and each program's first before any one's second, so that twenty tasks bury no
  room; what says it follows by the program that keeps the words, and last, under its own program too, what
  is put away (`FoundBy::NamePutAway`), as chat's archived rooms are, and has the text further on in its name. One whose
  name begins so stands with what is called that, behind what fits as well and is not put away: twenty messages that
  mention an archived room would hide it from whoever types its name. A thing stands once, where it
  fits best, and one found by a name is a row of the program its address names, whoever answered it: the
  hierarchy finds the room `all` by its folder, as `engineering / all`, and the row is Chat's. It tells
  what it has as each program answers, whether more may come, and whether one could not be asked, since
  an app says that nothing matches only once all have answered. No more than twenty rows come from one program, and nothing says so: past them a longer text
  is typed, and what a program calls each thing stands as it answered it, its own words in English. What was found
  for one letter and fits the next stands for that at once, until the program that found it answers; where
  nothing of it fits, all of it stands until something is found. Which programs have the
  query is read of each code once and kept (`view::schema::part_in`), at the first text on a network no
  view of which is seated. A host before level 116 refuses both `unknown_request`.
- `slot.trails` (level 85): the view hands the host, for each item Desk or a pane shows that sits within
  something in Folders, the names of what it sits within, outermost first, and the host draws
  them muted after the item's title in the title strip of a pane that shows it
  (`Pages  Title  Specs / Launch`): a folder by its name, an entry as Folders calls it (below)
  and an app itself by the rail's name for it. A trail is handed once every name in it is read,
  and one of an item on Desk before any pane shows it, so a pane that turns to it changes its folders and its title at once. The view reads them, by the `hierarchy` trait's `Located`, for
  every item Desk or a pane shows, in one live read. On a computer Desk gives an item one
  line. At the default width every row shows just its title. Desk adds the nearest folder
  before each filed title when an ordinary row has room for 48 design pixels including
  the slash, a 2 pixel gap and 120 for the title (268 pixels for the view at normal size,
  including the scroll bar). An unread row in a group has 102 for the title at that width.
  This is one decision for the whole list before layout,
  independent of the titles. The muted folder gives way first, down to 48 or its own width
  if shorter. The title takes the rest. A screen reader hears the folder at either width.
  In large type the names can wrap instead, both at body size. An Ungrouped item, or one filed at the top, shows its title alone. A host before it refuses it `unknown_request`, and its
  strips show titles alone.
- `slot.creatables` (level 57): what the app's views make, a row per label their manifest's
  `creates` line names (chat's Chat, pages' Page, task's Task). A host before level 57 refuses
  it `unknown_request`, and the + offers New folder alone.
- `slot.create` (level 57): asks the view of a row's program to make one thing of its label. The
  host opens that program and hands its view the ask (`host.create_asks`); the view answers once
  (`host.created`), and the sidebar hears `Made` with the item or `Cancelled`.
- `link.visit`: a press on a row in Folders opens it with a number, where the host names one back
  (`host.methods` lists `slot.showing_from`), so the change it makes is known for a look. Elsewhere
  the line opens as any link does.
- `clipboard.write`: Copy link sends the address the line would have opened when its menu was asked for
  (`Sidebar::address_of`), not the pane in front. A filed address keeps its encoded path, even for names
  like `보고서 #1`. The view declares `Capability::Clipboard` and never asks to read it. It says
  Link copied only once the host answers yes, or shows what the host refused. A later copy replaces the wait
  for that answer, and a change of reader puts it away.
- `host.acts` (level 89): the view offers each Desk row's acts through `view::acts`: Star or
  Unstar, whichever the row is not, and Remove, each named by what it does and the row's key, so
  Spotlight and the app gateway can run them. It offers them only while Desk is ready to write
  (`desk_ready`: the seated account's shared rows read, `Sharing::shared_loaded`, and this
  device's store read, the one condition every Desk write obeys), and withdraws them all when
  `host.session` moves. A run (`host.act_runs`) acts on the row its act names, if Desk still
  holds it, and is answered (`host.act_ran`) Done only once the write landed, as the row's own
  star and × would; a write Desk did not take answers refused, and closes no tab.

Above Desk the view draws Now: the last three things other people and agents did, newest at the bottom
(`now.rs`). The row with a face, words and place is shared with Now in a very narrow pane
(`crates/lib/screens/now-line`). They are the subscriptions role's `Newest`, the newest activity of each account that this reader may read, as a
standing question, read and worded by `newest-view`, which the screen of Now alone (`crates/app/subscriptions/view`)
words its lines with too. A line is shown only where the program that announced it names the thing to this reader
(`link_previews`, a posted message's own row through `messaging`), so what the reader may not see leaves no
trace. The reader's own acts are left out, and so is what a program did by itself, by its own account
(`Control::System`): compute keeping a run's log is no line. The view reads the newest four (the three lines and the
reader's own) and, where those hold fewer than three lines it may show, the rest of one page in one question more;
fewer than three are then the whole answer. A new line comes in from below, the
dot beside the head beats once, and all rests until the next. A network whose subscriptions has no `Newest`
shows no Now.

Desk, the + and the list stand under Now, so its room is there from the first frame, three lines tall under its
name, and the lines come in without moving a row (`Now::room`). Where fewer come, or none, the room goes to what was found only
while the sidebar is left alone (`Sidebar::is_left_alone`): no pointer is over it and no menu, name or ask is open
there. The first line of a network where nobody had done anything waits for that too.

On a phone it stands in Desk, between the title and the tabs, as one row a finger high: the dot,
the newest line, and a chevron. A newer line rolls the one before it up and out within that row. A press unfolds
Now to its head and the three lines, and a press on the head folds it. The lines stand in one element whose
height grows and shrinks (`design::unfolded`), so the tabs and the rows under Now go along with them. The view
keeps which it is and tells no one, so it starts folded, and does again for another account or network.

Now's head says `See all`, and a press on it opens the screen of Now, who works at this moment and every
account's last act, by its link
(`@ducktape-industries/subscriptions/now`), as any line opens. The head offers it only while the subscriptions
program stands on the rail, which is while its code carries that view, so a network without it is offered nothing
that leads nowhere. On a phone the unfolded head then opens the screen, and its chevron alone folds Now.

Between Now and Desk stands one line saying how many things wait on the reader (`waits.rs`), while any do.
It counts the readable rows of the notifications role's `Asks` for the account, the same question Now stands.
A press opens Now at those requests when `See all` is available. Only the count adds `/waits` to the link;
`See all` opens Now at the top.
The words of the requests and the buttons to answer them belong to that screen (`subscriptions-view`).

It comes and goes only while the sidebar is left alone, since it moves Desk. So that it doesn't push Desk down
each time the app starts, the device also keeps whether anything waited as the line was last drawn
(`shape/waited`). Where something did, one line's room is held, with a placeholder in it, until what waits is
read. What was read comes into that room under a pointer too, for the count moves nothing there; the room
goes, once the sidebar is left alone, where nothing waits any more, and at once where the read was refused. The
first Desk of a device holds no room, since nothing is known of it yet.

From these the view keeps the user's rows on the device, in the view's store, which is their one
owner: a row is added only by an opening the host tells (`slot.showing_from`) other than the sidebar's own looks, a notice the person was told
(below), by Desk itself as it begins (below), or a double click on an item line of Folders, or Put on Desk or Star in an item
line's menu. The app itself can be a row too, one that names a program and no item (`OpenItem::is_an_app`):
only the person puts it there, from Resources (below) or by the same two acts on an app filed in
Folders, never an opening of it, and it leaves by the person's own acts alone. A row is taken over only by an
opening that turns a pane away from the row's item (the new item takes its place; a starred row
or one in a Desk group stays, and the new item gets a row of its own, in no group), renamed only by a
retitle of its own item or a title its program tells (What a program says of its things, below), never by being
opened again. While a pane shows an item its own view retitled, that title is drawn over what the program tells of
it: the view knew the title first, so what is told then is that title or an older one, such as its first letters
while a person still types. It is let go at the next answer after no pane shows the item. The row itself keeps
what its program says all the while, as the account's other devices do. An app's row is renamed by the
label the rail gives that app (`name_apps_as_the_rail_does`, on this device and shared with none). A row is removed by
the user (its × removes one row, Desk's Clear every unstarred row that is not open, Tidy those its agent names that
are not open), or when its program says that nothing is left there for them (`leaves_lists`), unless the row is
starred. An app's row names no item, so no program is asked its title, its end or where it belongs, there or where
it is filed in Folders, whose line and trails call it as the rail does (`model.rs`'s `names_an_app` says which
they are).

A row is open while a pane of this device shows what it names, in any window, tab or split (`slot.windows`;
`keys_in_windows` in `desk.rs`), an app's row while a pane shows its program with no item. Clear and Tidy close
nothing and take no open row, so what a person has open stays on Desk; only a row's own × or Remove from Desk closes
its panes. Whichever device applies a tidy's answer, it takes neither what was open where the tidy was asked
(`Tidying::open_when_asked`) nor what is open there. Under a finger no row is open: a phone has no window or tab,
its panes are one seat a program, most out of sight and kept to go back to.

Someone new lands on the app's own welcome page with the sidebar beside it, and on no program: the view names
nothing in its manifest for a new window to open first (`View::STARTS`), since a program that opens unasked
behind the welcome is a second page to make sense of. Where they can go next stands on Desk. Whoever founded
the network lands in the room where the team's lead welcomes them, which opens as their Desk begins
(below).

A Desk no row has ever stood on begins with the places whose conversations its person already follows
(`begins.rs`), so a newcomer finds the rooms the network seated them in on the first Desk they see. The copy
that files notices asks `messaging`'s `Heads` of what they hear (`HeardBy`), as many as its window shows, and
each one's program what it is called, and puts them on Desk in one write, as rows like any other. It asks once
the renames are heard and it knows what the account keeps, and only while no device of the account ever kept
a row (`Shared::has_ever_kept`): a Desk its person emptied, or one in use, gets none. It knows that once the
shared settings have settled, and of an account that has shared none yet at once (`Shared::kept_none`): the
folder this device then makes for them takes blocks, which nobody new waits for. The question stands
while Desk holds no row, so a person who follows nothing yet gets the first room they are seated in. Beside
each label it asks for the first message there (`messaging`'s `Messages`), and the first place where that
message calls this person by name opens in front, unless a program is open already. The first message of the
team's lead calls whoever founded the network, so they land there. Whoever joins later is not
the one it calls and stays on the welcome, as a founder with no team does. A place whose label is not theirs to read is left out, and a network where nothing
fills `messaging` leaves Desk empty. A phone says that nothing is on Desk only once this was answered.

A notice raises a row only where the person was told of it (one filed under the talk Tidy
holds aside, below), as the notifications role
(attribution) says, never where Desk judges some activity worth a row.
Only the copy that files notices (`slot.windows`, below) reads them: attribution's
`ToldSince` to the session's account after Desk's point, a page of them finished at a time, as a
standing question that the next block with a new notice answers again. A notice raises a row when it adds a
relation at `ring` or `alert`, or at `present` while Desk follows as it happens, not on the pages
it catches up on after it loads; a `quiet` one, a withdrawal or a transfer raises none. On a page
it catches up on, only notices that still stand have words and raise a row, so one
taken back while Desk was away raises none. Its item
is the one its words file it under (`filed`, as the role answers them), as the sidebar's notifier
files it too, read through the renames and folded by its program's items as any row is; one filed
under nothing raises no row. A notice about an item already a row adds nothing, and after
each page that told something or has more behind it Desk moves its point to the last notice the page
went through, so a row the person removed stays gone
until a later notice. A page the host or node did not answer keeps the point where it was, as the
notifier keeps its place; a notice its program has no words for is passed. With no
point yet, Desk reads attribution's `Head` and starts after it, so a first launch takes in only
what comes from then on.

The point is one for all the account's devices. Each keeps its own (`noticed`), and a device
that adds a row to Desk or takes one off shares its point with that write, in the shared field
`desk/noticed`; a device behind that number goes on from it, so a row taken off on one device is not
raised again by another that was closed and catches up. A page that moves no row shares nothing, and
the notices behind it raise no row on another device either, since their rows are there. Desk reads
notices only once its shared settings have settled (`Shared::settled`), so it never catches up on a
Desk it has not read yet. Until a node answers, Desk shows the rows it kept and raises none, and goes
on by itself at the block that ends the wait; settings a device cannot read for another reason (it
waits for its key, or Files refused) have settled, and Desk takes notices in beside the rows it has.
A device that joins an account that has a Desk drops the point it had, which was its own
Desk's, and starts at the shared one, or at attribution's `Head` where no device has shared one. An
earlier build shared none, so what came while the device it served was closed is only that device's
to take in: a device goes on from its own point until it has caught up once (`noticed-shared`),
whatever another device shared meanwhile, and shares its own where none is.

Desk also tells the notifications role, as the account, how far this device has
shown the account's notices: the sidebar's notifier keeps that number (`stream/<account>/shown`) as
it hands each page of notices to the host, apart from its place in them (`stream/<account>`), since a
device that never read starts at the newest with nothing shown. While that number is past what
that role holds (`received` of the page Desk follows), as it moves or as Desk opens, the copy that files
notices sends `Received { through }`, so another device catching up raises no banner for it, and the push
sender knows that a device is up here: it gives an alert a minute to be seen before it wakes the phone,
and wakes no phone for one that was. While no sidebar is open nothing is told, a notifier sending no op,
and the push sender wakes the phone at once. A page Desk takes in tells nothing by itself. Beside a notice and how Desk begins, nothing raises a row by itself: not the centre's unread list, and
not an entry filed in Folders.

### What a program says of its things

Which thing a link belongs to, what a line calls it and whether the line stands are its program's to
say, never the sidebar's: it cuts no address and matches no title. By the names of places it only saves
questions (`rows_shown.rs`, above). It asks the program itself, by a
question any program may answer (`link_things`, the contract `store::things`), of every row of Desk, every
entry of Folders and of a trail, every address with something unread, and each thing those were
said to be in (`said.rs`). Whether a program answers is read off the schema its code carries
(`view::labels::Things`), so the sidebar knows none by name, a program registers nowhere, and one added to
the network by anybody is asked as the rest are. The questions stand: the node answers again as the
program writes, so a renamed room or a removed page moves its lines by itself. They are asked as the
account whose lines they are, and all of them anew when another account or network is seated, since what is
not theirs to read is told by who asks. What was said last is kept with the view's state, so new code
draws by it at once.

- A program that says nothing of a link, as one without the question, leaves its line as it stands: a
  row of Desk keeps its title, and an entry of Folders goes by its link's label. Only a program's own
  word takes a line away: a question that is refused is no such word, so what the program said last
  stands through it, and a thing it never said anything of goes by its label meanwhile.
- A row whose link belongs to another thing, which the program also says is one of its own, folds into
  that thing's row: that row keeps its title and place and is starred if either was, and where there was
  none the folded row takes its key. Without the second word two answers that name each other would move
  a row back and forth for ever, and write the account's Desk each time.
- A row whose link belongs to no thing, as one to a program's front screen, is dropped.
- A thing that leaves lists (`leaves_lists`: removed, put away, or not theirs to read) takes its row
  off Desk, unless it is starred, and only while an account is seated, since that is whom the answer is for.
  A program that will not name such a thing leaves the title empty: a starred row keeps the title it had, and
  Folders draws no line of it. A finished task is no such thing: it is still there to read, and keeps its row.
- A thing can have a title that is encrypted, as a conversation with an agent does. Its program then says
  that the title it answers is a label (`is_a_label`), and the pane gives Desk the title itself, for example
  the first line it opened or a name the reader gave the conversation. The sidebar asks for no key or message
  to name a row. Until the pane knows the name, Desk keeps the title it has or shows the label where it has
  none. Where the program that takes questions says nothing of it, or nobody has said yet which program that
  is, Desk writes no answered title over a kept one either.
  When the pane or another device gives Desk a title that such a program doesn't say, what it said before
  that change no longer decides: Desk asks it once more what the thing is called, and keeps the new title
  until the answer is there.
- A thing nobody named keeps an empty title, on Desk and in what this device remembers of Folders, and is
  worded where it is drawn, `Untitled`: that word is never written, or two devices of the account in two
  languages would rename a row at each other.

A notice about an address raises the row of the thing the program says it belongs to, and that row
carries the notice's dot; one the program has not answered yet raises a row at its address, which folds
once it answers, and one of no thing raises none. A row raised so, or one Desk begins with, is
written by the title its program said already, where it did.

A row is kept under the id its program runs under now, which the programs role owns. A program
renamed since (chat to `ducktape-industries/chat`) is still named by its former id in rows stored
before the rename, in panes a device kept since, and by another device or an older client, and
each of those would otherwise give one item a second row. Desk reads the role's `Renames` at its
`Roster`'s height when it attaches, when its network changes and on every block that writes to
programs (`program.changes`), so a rename that lands while the app runs is taken in as it lands.
Every program id that reaches Desk (an opening, the front pane, a notice, a star) is read through those renames before Desk keys a row
by it or asks the program about it, so a question goes to the program that runs now. A row stored under a former id folds as rows fold by item, at
every point Desk folds: into the same item's row under the current id, which keeps its title,
takes the earlier place of the two with that row's rank, and is starred if either was; where there
was none the folded row moves there with its place and rank. Until a network's renames are first
heard Desk reads no notices, so no notice raises a row under a former id. A refused read is logged
and leaves what was heard before, until the next block of programs or a reopened node link
(`program.changes`) asks again. Openings and stars still land meanwhile,
each under the id Desk can read then, and fold once the renames are heard.

Desk's rows follow the reader across the account's approved devices. Each row is four fields
of the sidebar's shared settings, kept sealed in the sidebar's personal Files folder through
files-sealed's `settings` (see its README): `desk/row/<hex program>.<hex item>` (program, item
and title, the title as its view, a notice or its program last gave it), or for an app
`desk/app/<hex program>.` (program and the label it had, shown once the rail no longer names it),
`desk/star/…`, `desk/place/…` and `desk/group/…` (the name of the Desk group the row sits in;
absent, it sits in none), so a star on one device never undoes a move on another. An app has a family
of its own because a sidebar from before it asks which item a row under
`desk/row/` belongs to, hears none and takes the row off for every device; a field it does not declare
it keeps and never shows. A group is
only the rows that name it: there is no list of groups, and one goes when its last row leaves it.
A row under `desk/row/` with no item, as a double click on an app filed in Folders once made, is read as
the app's too. The fields go together whenever a row leaves Desk, and when a device joins the account they give
way together, with the folds and with what Tidy keeps of those rows (`Field::joins_with`), so no
star, group or fold stays without its row. A write carries only the fields that moved. A row is in a
group only where a tidy or the person's own hand put it: nothing opened or raised joins one. While a
group is folded, `desk/folded/<hex group>` holds its name, so it is folded on every device; the write
that leaves the group no row outside the stars takes its fold too, so a group that comes back under
that name, made or by unstarring a row, starts unfolded. A row new to this device is given its place as
an added value (`Write::Add`), so a row
another device placed, grouped or starred meanwhile keeps that. The rows this device kept under
`open/<hex program>.<hex item>` before are offered at each opening (`Write::Offer`): the account's
first device shares them, and a device that joins later shows the account's Desk as it stands,
without what it had piled up itself.

What keeps Desk from being the same on the person's devices is said above its rows (`notes.rs`), and
a Desk in step says nothing (files-sealed's `Shared::abreast`). It asks for another device to be
opened once while it waits for the key, and says the Desk is coming while it is read for the first
time. Where the last pass was refused it says that the Desk didn't sync, that what the person changes
is kept on this device, and the reason in the words of what refused it, with a press to try again.
Where Files on this network is missing or too old to share a Desk, it says so with where to get a newer
one, and only to a person with another device: with one device nothing is amiss. A note names other
devices only where the account has some. A phone that waits for its Desk draws no empty Desk under
that line. A Desk that started again says so in the same place, until the person puts it away. Neither is said before the seated reader's own Desk is read, so
nothing said of one reader's devices is shown to the next. A note comes in while no pointer is over
the sidebar and no menu, name or ask is open there, since it pushes the rows down under a hand about to
press one; once it stands, what is said may change in its place. A screen reader is told at once. It
opens and shuts by its height (`design::unfolded`), so the rows go along with it.

A row's dot shows while `slot.unread` names its item or a place filed under it has new activity
for the reader. Both Desk and Folders use that same mark.

Tidy asks an agent to tidy Desk's unstarred rows. It asks by the trait `questions`, which nothing may fill
on a network, so Desk offers it only while something does (`view::Seat`), and
from the block it does. Pressing it first asks how (`asking.rs`), in a popover under Desk's head or
a sheet on a phone: one line that may stay empty, the last three lines said, each a press that tidies
so again, and who tidies. The arrows go from the line into those three and Enter sends what they are on,
else the line. While the last tidy can be taken back, Undo of it stands there too, and Desk offers Tidy
for that alone when there is nothing to ask: no unstarred row, or nobody to take a question. The agent is the one the person picks there, among those `agents`' `Askable` answers, kept in the
shared field `desk/tidier` (an account number); with none kept, Tidy asks who first and goes on
once one is picked, and no agent is assumed. The choice lists the first page of `Askable`; where more
answer the reader, a field over it finds them by name (`Whom::Named`, its first page), so what it asks
stays the same however many agents there are. Those questions stand only while who tidies is asked. Another place turned to, a tidy begun on another device or a
Desk left with nothing to ask and no tidy to take back closes it. Its sentences and those under Desk's head are in the
reader's language, as every sentence is.
Tidy asks the agent once through `question-view`'s `send`, with `Talk::Aside`. The person stays where
they are and their list of talks leaves this one out, since Tidy reads the answer itself. The request
numbers each unstarred row by its item's duck link and names its current group. Only a question gets a
label on its link, and only when its program gave one in its public list. Everybody can read the
request, so Tidy never sends a title Desk kept or a pane opened on this device. The request
asks for one message holding one
code block whose language is `desk-tidy`, holding
JSON `{"groups": [{"name": …, "rows": [numbers]}], "remove": [numbers to take off]}`. Tidy asks
for no order: Desk keeps its own. What the person said heads the request (`Tidy my Desk: …`), so it
names the talk it opens and is as readable there as the rest; it comes before what the request says
otherwise, and only then does the request offer `"folded"` on a group and ask that a row out of the
way for now go in a folded group rather than off Desk. It is for this tidy alone: a row that comes
later joins no group by it. The last three said, newest first, are the shared field `desk/tidy-said`,
sealed as every field here is and written with the record as an ask starts. Until the ask ends, the
shared text field `desk/tidying` is the
one record every device reads: JSON of `ask` (the message id), `agent`, `talk` once opened (where it is, and the path that opens it),
`sent` (the row keys, in the request's numbering) and `said`, if anything was. Every device shows the
record under Desk's head,
and any of them stops it: the button that asks says Stop while an ask is open. Every sidebar
reads the record's talk, when the record changes and when something is said there or an agent's turn
there moves. On every device the one that files notices (`slot.windows`) ends the ask, and while the
record of an ask, open or ended, names no talk yet, settles it by `questions`' `Put`,
never sending it again. The agent's first standing
message there ends the ask either way, in one shared edit that clears the record and keeps how it
ended in the shared text field `desk/tidied`: JSON of `ask`, `agent`, `talk` and `said` (as the
record had them; an end kept before any of `ask`, `talk` and `said` reads as naming none) and `end`, which is the tidy applied
with what Undo needs (`before`, the rows it changed as they were, `folds`, how each fold it changed
stood, and `left`, every row's place, star and group as it left Desk), a block that does not read or
words with no block (Desk as it was). An ask the person stopped ends the same way, as `Stopped`, though no
message of the agent's is read for it: the agent goes on in its chat, so the line says that they
stopped it, with See chat, and what the agent answers there after that changes nothing on Desk. It is the
one end that may come before the ask's talk is known: the ask still goes out, so its talk is
taken into `desk/tidied` as it would have been into `desk/tidying`. An end
stays kept until the next ask or Undo clears it, since
Undo needs it; whether it still has something to say is a second fact, kept apart from it: the shared
text field `desk/tidy-heard` is the `ask` whose end the person heard last. So an end is told once, on
whichever device they look at Desk first, and an ask that ended while they were away is told as they
come back, also when Desk has moved on and it can no longer be undone. A new end has a new `ask`, and
an end that names none, kept before it was written, is not told again. An end is told also when
nobody takes questions any more: only an ask still open needs it. A refused ask clears the record and
is said under Desk's head of the sidebar that pressed Tidy alone: it answers
one press, so no other device keeps it.

`tidy/line.rs` owns that line. An end or a refusal is in sight once it is drawn where the person can see
it, and heard once they went on from it. An act of theirs says so, never time:

- on a phone, the sidebar left the screen (`host.visible`: a row, See chat or anything else was opened over
  it) or was turned to another place. A tap alone moves nothing under the finger;
- under a pointer, they opened something from the sidebar and the pointer is off it, so no row moves
  under a second press; by the keys, at once. See chat is a part of the line and is not such an opening.
  Folding Desk says it too;
- its ×, on both, which stands once the ask is over.

Undo leaving the line is no such act: a notice that raises a row ends it too, on a computer nobody is at.
The line then stays without Undo until one of these.

Every device that reads the message reaches the same end,
so one applying after another writes
the same rows and names the same `ask`. An agent that never answers leaves the record until Stop is pressed.

While the ask is open the line says how it stands by the same facts the agent's own page shows:
`agents`' `At` names the agent's turn in the ask's talk, and `working-view`'s `Turns` follow what it is
at and whether an AI account answers it. It says that the agent tidies, waits for an AI account, is reaching
its computer or stopped on an error. Until a turn is named there, and where none is because the
agent is paused or gone, it says only whom was asked. Stop and See chat stand in each case, since the ask
is still open: it goes on once an account answers, or once somebody has the agent try again in its chat.

The talk a tidy was asked in is Tidy's channel, not a Desk row: the agent's answer there is a
direct message to the person, and while `desk/tidying` or `desk/tidied` names that talk, a
notice filed under it raises no row (Desk's point moves past it as past any notice), since Desk's
line shows or has shown what the answer did. That line opens it: while the record or the end names a
talk, See chat stands at the line's end, beside Undo, and a press opens it
for a look, which puts no row on Desk. The ask opens a talk, so See chat stands from the
first drawing of the line, pale and with nothing to press, until the record names it: a word that came late
could push the rows down under the hand. An ask stopped on its way keeps it so where it was sent from. An
ask not yet known to have gone through has none. The words that
name the agent are unseen until its name is read (`Accounts::once_named`). The line says who tidied and how many rows left Desk, then
the person's own words, which are cut first; what still does not fit beside the presses takes a second
line, and the × keeps its corner. Once
the next ask or Undo clears both, a later notice there raises a row as any does.
An answer touches only rows it was sent that are still on Desk and unstarred, so a row removed
meanwhile never comes back. One it removes that is open stays as it was, its group included.
An answer with `groups` gives every sent row its group: a row in a group joins it (the first group
naming it, and removal wins), and a sent row in none and not removed leaves its group. A name is
trimmed, and a group whose name is blank or holds a line break is ignored whole. A group that says
`folded` and ends with a row the answer put in it is folded (true) or unfolded (false); one that does
not say stays as it was. An answer
without `groups`, such as one in the shape before groups (`order` and `remove`), leaves groups as
they are and its `order` is not read.
Clear stops an open tidy in the same edit and marks its end heard: whoever pressed it did not wait for
the tidy, so no line says that somebody tidies what is left.
Undo, on any device, writes back the rows and folds it changed and clears `desk/tidied`; it is offered
only while every row stands as the tidy left it, so a row moved, regrouped, added or removed since takes
it away, and a group folded or unfolded to look inside does not. It stands beside the line and, once the
line is heard, in what Tidy asks.

The same settings hold what the person chose about the app itself, such as its language, its colours
and its shortcuts (`app/<name>`: the number and the words of a `Choice`; `view/src/choices.rs`),
so each is the same on every device they use. What a choice is named is the app's to say, any text at
all, and a setting's name is one segment, so a `/` of the name is kept as `%2F` and a `%` as `%25`.
The app owns the choices and says its own (`slot.choices`); the view
keeps a later one for the account, and hands the app one another device made later
(`slot.choices_taken`), by the wire's one rule (`Choice::is_later_than`). It waits for the settings
to settle first, so a device that joins takes the account's before it says its own. The view asks
for them only where the app lists `slot.choices` in `host.methods`; an app before wire level 98 does
not, and its choices stay on its device. So do the choices of an app that shows no sidebar, since
nothing there carries them.

The device store keeps four kinds of key:

- `open/<hex program>.<hex item>`: the rows kept here before Desk followed the account; read
  only to offer them to an account that keeps no Desk yet, never written.
- `noticed`: Desk's point in the person's notices on this device, the number of the last one it
  has read or another device shared having read (`desk/noticed`, above), so a relaunch reads on
  from there and raises no row twice.
- `noticed-shared`: whether this device goes on from the point the account's devices share
  (above): set as it joins an account that has a Desk, or once it has caught up from its own.
- `shape/…`: the sidebar's own shape, which every sidebar built anew (an app launch, another
  network, another account seated) reads back once as it starts: `shape/mode` the way picked below
  the picker, `shape/held/<hex>` each folder or entry the user last unfolded,
  `shape/closed/<hex>` each one they last folded and `shape/node/<hex>` each Resources group, or a program's Ungrouped in its list, left unfolded (the hex
  of its borsh), `shape/desk-folded` while Desk is folded, `shape/desk-height` the height set for it
  and `shape/recent` the apps last opened
  from Resources. Each is written as the user changes
  it. `shape/lately` is what stood in front last ("In an empty tab"). `shape/waited` is no choice of theirs: it stands while something waited on them as that line was drawn
  last, and is written as what was read is drawn, never for a read that was refused. Nor is `shape/known`: for each entry of the levels Folders shows, the title its
  program told last, or that it has none, or that it left every list and is not named to who asks, so
  that such a one is not drawn before its program answers either. It is written whole as one of
  these moves once every level shown is read, and each entry
  goes by it until its program tells it here. Nor is `shape/stood`: how many lines Desk held and the
  folder each of its rows named, once nothing more was on its way to it. A kept fold whose folder or entry is gone reads nothing: a level is read only under one that
  shows. Where the store answers that no `shape/mode` is kept yet (a new account or device, or a
  sidebar swapped in from code that kept none), the shape the view holds is kept whole; a read the
  host refuses neither applies nor writes anything.
The per-device groups this view once kept (`group/` and `in/` keys) are removed as it loads: which
folder a thing sits in is for the hierarchy program to say, not a title or a device. So are the `pushed/` marks and the `arrived` point of the unread posts and
new items in Folders that raised rows before only notices did, the `tidy/asked` mark Tidy kept
while only the device that asked read the answer, and the lists of programs a computer's Resources once
unfolded in place (`shape/node/01…`). A row's section is whether it is starred.

Desk sits at the top, above the mode picker, the same in every mode: every row, the starred ones
pinned first, then the rest in the order they came, each group gathered where its first row comes
and drawn as Folders draws a folder, by the same `resources::line`: a head that a press folds and
unfolds, then its rows one step in. So the row after a group that is in none stands back at the
edge, a gap below. A folded group's head wears the unread dot while a row in it is unread. A row
dragged onto another of its section takes its place and, when
unstarred, that row's group (none when that row has none). Over a group's head an unstarred row
lands as a line does over a folder's: on its top quarter above the group and in none, on its middle
last in the group, and on its bottom quarter first in it or, while it is folded, below it and in
none. A starred row draws outside its group
and goes back into it when unstarred.

A group's head has a gear, always in sight, between its unread dot and its fold; a press on it, a right
press on the head or the Menu key opens the group's menu. Rename writes the name in place: one line,
trimmed; an empty one changes nothing and Escape leaves it as it was. The rows then name the new group,
the starred ones too, and its fold goes with it; given the name of another group the two become one,
where the first of them stands and folded as the other was. Move up and Move down take the group past what stands next to
it, a group or a row in none, and are offered where there is somewhere to go. Delete, keep its rows
takes only the group away: its rows stay where they were shown, in none. The head is carried too, save while its name is being
written, and takes the group whole: it lands above or below the group or the row in none it is let go over, and
nowhere among the starred. A Desk row's menu opens the same ways as an item line's (below) and offers, while the
row is not starred, Put in a group (Change its group when it is in one): a second menu with New
group, named in place over the row (the name of a group there is puts the row in that one), each group
there is, which takes the row last, and Take out of its group, which leaves the row right after it. All of this only rewrites the rows' groups and places
(`crates/app/sidebar/view/src/groups.rs`), so it follows the account, and it ends a tidy's Undo as any move does.

Every row a pointer can carry, here and in Folders, is
carried by the view SDK's `design::CarriedRows`, which keeps it as it was drawn until what it shows
moves and clicks under the hand (`Haptic::Tick`) at each new place it would land. Keys carry the same
rows to the same places (Keys and a screen reader, below). Desk's head folds it (kept in the store) and offers Clear
while it would take a row, and Tidy while an unstarred row is there and a program takes questions; Tidy also stands
while the last tidy can be taken back. Until its height is set it takes at most half the column's
height and scrolls inside it past that. The line under it sets that height: pressed and dragged it
follows the pointer (the host holds Desk at the drag once a height is set), and focused, up and down
move it a step; the wheel over it moves nothing. Each grows or shrinks
Desk from the height it is drawn at, never below its head and one row nor past the column less the
line and the mode picker, and keeps the height set
in the store; a column grown shorter than that height shrinks Desk to fit, and over Desk's rows the wheel scrolls them.
Desk draws as many lines, heads and rows, as the column fits, and that many more each time it is scrolled near where
they end (Scrolling on, below). A row raised to Desk while it is on screen comes in, and a row that
moves or closes a gap slides to its new place, with the heads of the groups; rows scrolled to stand still.
The sensor that tells a row's place stands around the row, so a drag lands by where the rows come to
rest and a slide tells the view nothing. With no rows it is not drawn, save
for its head and Tidy's line while a tidy that ended is not heard or can be taken back, and save while
rows are on their way to it by themselves (`coming.rs`, `desk_is_coming`): then shapes stand under its
head, one for each entry last shown on this device (`shape/stood`), or as many as it may take where
none was kept. On a computer each shape takes one ordinary row, as does an item or group head.
Reading a folder later changes only the words on that line. A group break adds a gap, and in
large type a name and the buttons can take more lines. The count is kept once Desk holds all it will (`desk_is_all_there`), and never before the session names an
account: a Desk nobody was asked about yet is not an empty one.
Beside that number stands the folder each row named, ready to show from the first frame where it fits. Nothing
under Now is drawn before the store has told the sidebar's shape, so all the store keeps is asked for at once,
never one value after another (`read_store` in `lib.rs`). New code that takes over a running sidebar, as at
a Set, holds in its state what the host and the store told the code before it, so its first picture is the
one that stood, and it reads all of it again from there (`go_on` in `lib.rs`): what the person sees never
empties to fill again, and a Desk with no row that nothing was on its way to gets no shapes (`desk_rested`). Each row has a star and a ×, in
the columns a group's gear and fold stand in. Below the
picker the view shows one of two ways, picked there and kept in the store (a view state saved with
the Linear way this view once had reads as Folders). An item line of either opens its menu by a right press or the
Menu key: Put on Desk while Desk holds no row of it and it has not left every list, Add to Folders while the hierarchy holds it
Ungrouped (filed last at the top, and Folders shows), and Star or Unstar. A line that can be carried
has Move up and Move down there too, each while there is a place that way: they are for whoever has no
drag, and go past a folded head, not into it (`design::moves_beside`). An app's line in Resources opens its
own the same ways: Open, Put on Desk while Desk holds no row of it, and Star or Unstar. Copy link follows
Star on every item or app with an address, on Desk too. A folder or a group that only unfolds has no link.
A row of Desk offers Add to Folders too: what `Located` answers of it says as well whether it is Ungrouped (`Stands::Loose`). A room's name, a
page's or a task's is its program's own, renamed in that item's view. What the hierarchy refuses
shows as one line at the top:

- Folders (the default): the top level, as everyone sees it, of whatever program fills the role
  `hierarchy` (all of it is asked and sent by the `hierarchy` trait), its folders (folding
  heads) and entries in the one order the hierarchy keeps; pressing a head unfolds that folder's level one step in, in place,
  every line above and below staying. An entry shows its program's icon and the title its program
  tells. Until that is told here it goes by the one told last on this device (`shape/known`). Where the
  program says nothing of it, it goes by its link's label (`link_previews`), which is asked for those
  alone, and one whose program gives it no label reads as its link does in a message: by the name of the
  screen it opens, else as its app and where in it. Until one of these is read its row stands in its
  place with a bar where the name goes, pressed and carried as any other, so no row under it moves as
  names come. One that leaves lists and is not named to who asks is not drawn. What is over, an
  archived room or a finished task, has no row here, and neither has anything filed under it: hierarchy lists none of
  it (hierarchy's README, What is over), and all of it is back once the room is unarchived. A press opens its item for a look (a `link.visit` with a number, which the host names back
  on `slot.showing_from`), which leaves Desk alone, and a double click puts it on Desk, which holds what has left every list only while it is starred; an entry that something is filed under (the first
  page of one of the level under it, so a chevron shows only there) unfolds the same way. Each level shown is one standing
  `Beneath` read for as many lines as the column fits, that many more each time it is scrolled near
  where it goes on, and a row two shown levels both hold is drawn only under the one hierarchy
  read at the later block. The folders at the top, a personal folder among them, start unfolded, and all
  else, a page or a room at the top too, starts folded, until the user
  folds or unfolds it: their last word on each folder or entry is kept in the store, per device, network
  and account, and holds wherever it is moved. Once shown, its levels stay read while Resources
  is, so it stands as it was left when the reader comes back. Direct Messages follows: the reader's own
  direct rooms, one standing read of the level `Few` for the seated account, newest first, shown at once and never filed in the shared tree.
  Its head shows for every seated account, with no room under it as with many, and a read that
  fails says so under it as any level does. Folders
  holds no Ungrouped and reads no program's own list; what is filed nowhere is found in its program's own
  view, and is filed from its row on Desk once it was opened there.
  A line or a folder's head dragged and let go lands
  where the pointer is, or goes back when that is off the part of the list that is seen: on a folder's head, its top quarter right before that folder, its bottom
  quarter right after it (first inside it when it is unfolded, as the line under it is its first),
  and in between last inside it; on an entry, its top half right before it and its bottom half right
  after it, in the level it sits in; the quarters are every tree's
  (`Lands::on_a_holder` in `crates/sdk/view/src/design/carried.rs`). Let go where it stands, nothing is sent. An entry and a folder are filed there by one op
  (`File`); while a filed line is carried a Move to Ungrouped line shows last, and the line
  let go on it is taken out (`Place::Out`). What leaves a personal folder is asked about first, and only then does the
  op say that others may read it (`shown`), without which it is refused. Nothing lands in itself or in what it holds, a folder never
  lands under an entry, and a direct room is not carried. A line let go is drawn there at once,
  whatever else is read meanwhile, until its op is answered and each level it left or went into has
  been read again after that; from then on, or once it is refused or in doubt, it is drawn where
  hierarchy has it. Only the
  top level is spaced: a gap opens above each top-level folder and above the first top-level line
  after a folder's lines, and nothing nested gets one (the view SDK's `design::sidebar_gaps`, which
  chat's room list draws by too). The + offers New folder, made last at the top; a folder's head, by a right press or the Menu key, offers New folder inside it and a
  New for each creatable, made and filed there (by two ops, so what is made stands last at the top until the second lands), then Rename, Describe and Delete; a new or renamed
  folder is named in place, in a field that says what is named and keeps a personal folder's lock beside it,
  and Escape there drops the name. Delete (`deleting.rs`) first reads what is in the folder from the
  hierarchy (`Emptying`). Where a person would see nothing in it, it goes at once. Otherwise a
  popover under its line, or a sheet under a finger, says what is deleted, cancelled or closed, what
  stays and where that goes, and offers two ways: with everything in it, or the folder alone. Either
  sends the ops the hierarchy named for it, a page of things to an act, and stops at the first refused.
  Pages, tasks and channels are worded as their apps word them, and the things of any other app by
  its name. A personal folder that holds what would still stand without it is not deleted: the
  question names the thing and offers to open it, since everyone could read it outside.
  Any account of this network writes to Folders; an account of a
  linked network is refused by the hierarchy. What the hierarchy refuses (a filing, a move, a
  folder op) shows as one line at the top of Folders until there was time to read it, it is pressed or the next op is
  sent, and one that holds a name or a description the person wrote, which is nowhere else by then, stays until it is pressed;
  where several were refused, each is said in turn, and one op going through takes back none.
- Resources (`apps.rs`): the apps, which is every program `slot.rail` names, each standing once, and a press
  on one opens its own view. A group named `Settings` is left to the app's Settings, and a program
  `slot.doorless` names is left out: its view has no door of its own (`manifest::doorless`), such as
  Conversations or Workspace profile, and a link opens it; a host before wire level 90 refuses
  `slot.doorless`, and every program on its rail is listed. No program's list unfolds here: what an app holds is
  found in its own view.

  On top, under Recently opened, are the apps last opened from here (`recent.rs`), four at most, each in the
  place it took: one opened again stays put, and a new one takes the place of the one opened longest ago, or of
  one no longer offered. An app opened from Desk or from a link does not count, since Desk keeps those already.
  They are this device's own (`shape/recent`), and with none opened yet there is no such part. Those in one
  line share its width, so an app alone in a line fills it. Under a pointer they move only while the sidebar is
  left alone, as Now's room does, so nothing goes from under a hand about to press. Under a finger they stay as
  they are while Resources' own page is on screen (`host.visible`): an app opened from it takes its new place
  once its page covers the list, and not while that page is still on the way over it. Each says under its name what
  stands in it now (`glances.rs`): its program's own answer to `link_glances` (`store::glance`) for the program's
  own address, asked by the program's schema through `view::labels::Glances` and followed as the program writes,
  so the sidebar knows no program by name. The words are grey, in Highlight where something is at work, and amber where a
  person's hand is wanted. A program that answers no such query, or has nothing to say, has its name alone. They
  are asked while Resources is shown.

  Under them stand the other apps by name, in as many columns as the width holds whole names in, read down, then
  each group the rail names (a view's `GROUP`), as one line that says what it holds and unfolds in place, kept on
  this device (`shape/node/`). A group is drawn as the reader reads it (`group_said`) and known by its one English
  name. A group whose every app is on top is not shown. Icons are grey: colour stands only
  where it says something. How much is new in an app stands beside its name, and a folded group that holds
  such an app wears a dot.

  Put on Desk, at the end of the first line, ends every app in a + or, where the app is on Desk, a check, and a
  press on an app then puts it on Desk or takes it off, until Done, Escape or leaving Resources. An app has no room
  for a second thing to press, so one button turns what the whole of it does; its menu puts one on Desk at any
  time.

Scrolling on: nothing in the sidebar is pressed for more rows. Where a list goes on past the rows it
shows (Desk, a level of Folders wherever it sits in the tree, a program's list), it ends in a mark
whose sensor reaches one column's height above it: the next rows are asked for as the scroll comes
that near, before the lines after the mark are in view, so rows that land do not move what is on
screen. The mark is named by how many rows it follows. While more are on their way the list ends in
a reading line instead, so one ask is out per list, and the rows that land bring a new mark, which
asks again if it is already near. A list has no mark once its owner says nothing follows, and one
folded away reads nothing. A page that fails leaves the rows above it and ends the list in the
refusal with Try again; only a press on it asks again.

A thing made from a folder's menu is filed there: when `slot.create` answers `Made`, the view files
the item's address last in that folder.

What was made here, by the + or a folder's menu, and what Add to Folders put there, stands last where
it went, mostly out of sight, so the list goes to it (`made.rs`). On a computer the sidebar turns to
Folders. On a phone the new page covers it, so it stays at the place the person was at. The folder it
went into unfolds, and the level is read on until the row is there. Once that is drawn where the person
can see it, with no menu over it, the row is picked, which brings it into sight, and lit once. Whoever
opens another thing before then has gone on, and nothing is lit.

### Keys and a screen reader

Desk and the list are each one keyboard stop, a `Tree` whose rows say their depth and whether they are
unfolded: ↑ ↓ pick a row, and Enter presses it. Folders
and Resources walk their lines the same way: → unfolds a folder or a group of apps and, on an unfolded one, picks
its first line; ← and Escape fold an unfolded line, and on any other pick the line it sits under.
On Desk they do the same with a group. The apps are walked as they are read, down one column and then the next, and
while Put on Desk is on Escape ends it first. Whatever a row's own press does has a key of the list, so none of
them (star, ×, gear) is a keyboard stop of its own:

| A person wants | Keys on the picked row |
|---|---|
| its menu: copy its link, star it, put it on or take it off Desk, group it, file it or rename a folder or a group | the Menu key or Shift+F10; a screen reader's own menu action |
| it off Desk | Delete or Backspace; the keys go to the row after it, else the one before |
| it somewhere else | Alt+↑ or Alt+↓ takes it up, ↑ and ↓ go from place to place, Enter or Space lets it go, any other key leaves it; a screen reader's actions Move up and Move down move it one place, on a phone too |

What is drawn as a dot, an icon or a star is said: a row's name ends in `unread`, a folded group's in
`unread inside`, and a row's description is its program (an app's row says App), the folder it is in and that it is starred. A
line of Now says who, what and where. What happens while the person is elsewhere in the sidebar is told
once by `told.rs` (`design::Told`): a change the network refused, where Tidy stands, a note of Desk's and
each place a carried row comes to. A press that goes away with what it did (Clear, a tidy's Undo, a note's
Dismiss) leaves the keys on Desk's rows, or on the list below while Desk has none.

A row shows its program's icon, as that program's view manifest names it, its title, Star and ✕. The
icon is the one `slot.rail` tells with the program: the app keeps each program's face on the device,
so it is there from the first frame, with no node, and changes when the program's new view names
another. For a program the rail tells no face of, as every one is on an app built before it did, the
view reads the manifest itself: its code from the programs roster, then `blob.manifest`. ✕ and Remove from Desk,
last in a Desk row's menu, both remove the row with its star and close every pane of this network
showing it, in any window, as a browser closes a tab; an app's row closes none, since a pane that shows
no item may be one whose item is still asked. Clicking a row opens its link, which
raises the window that already shows the item or opens one, and the window shows the item alone. An app's row
opens the app's own view, and is the row in front while the pane in front shows that app and none of its items.
The app itself opens by one link wherever it is pressed (`app_link`): the program's alone, or for Now, whose own
screen says it shows `now`, with that name. The host keeps a closed window, and finds an open one, under what it said it
showed, so an app opened by any other link starts again and waits for the network.

Under the pointer, the row it is on shows its preview beside it, in the view's deferred layer,
which the host draws over the whole window for the sidebar's slot: the card
its program answers for the row's link (`link_preview`, read by the view SDK's `preview`), its title,
its caption and its words or lines. It takes no pointer, so what it lies over is still pressed. In a pane of its own the
view draws each row whole, so there the card comes only once it has more to say than the row, and stands short of the
row's star and ×. An app's row has none. It follows the row the pointer moves to at once, letting the
read before go, and closes when the pointer leaves the sidebar, the rows scroll under it or a row is opened. A row
that comes under a pointer at rest, as what stands above it grows or goes, is lit but shows none: only a move over
it says that the hand went there. A row of Desk the
arrows come to shows its own too, until Escape or the keys leave Desk: `on_focus_within` says so, and
under a host that never tells it (wire level below 104) the arrows open none, since none would close.

`slot.windows` says which row is in front and which copy files notices: the copy in the focused
window, else, while no window of this network is focused, the copy in its lowest-numbered window.

### Who holds what

In `crates/app/sidebar/view/src`, what the host, the network or the person does only changes what
the sidebar holds. `lib.rs`'s `settle` then runs before the draw and asks for what follows from it:
the lists and levels shown, their titles, the trails, the notices, and what the host is handed. A
step that walks rows runs only once something it reads has moved: `settled.rs` names what each reads.
The draw only reads, and lowers again only the rows of which something shown moved.

- `slot.rs`: what the app's slot told last. It stays when another account is seated.
- `desk.rs`: Desk's rows, the openings that wait for them, and the row previewed. `model.rs` is the
  rows' own state machine: what each opening, retitle, notice and placing adds, which section each
  row is in, and the lines they show as. `sharing.rs` keeps them in the account's shared settings,
  with each group's fold and the point in the notices. It opens those only once this device's store
  is read, so the rows kept here are offered before the account's are taken in, and nothing writes
  Desk before both are read. `groups.rs` answers what naming a group, taking it apart, moving it
  whole or putting a row in it writes.
- `coming.rs`: whether Desk's rows are on their way, the shapes that stand for them, and what Desk
  stood as last on this device.
- `waits.rs`: the count of requests as it was read and as it stands drawn, and its link to Now.
- `notices.rs`: the page of notices being read, being filed, and how far this device showed them.
- `workspace.rs`: each level read of the hierarchy, the lines let go and not yet read there, the
  acts out and what was refused. `trails.rs` holds where each item sits.
- `made.rs`: what was last made here, until the person has gone on from it.
- `apps.rs`: the apps of Resources, drawn one way under a pointer and under a finger, whether a press puts
  one on Desk, and which stand on top: `recent.rs` keeps those last opened and `glances.rs` what each says of itself.
- `lists.rs`: the list of the app a finger is in. `resources.rs` draws its lines and those of Folders, and
  holds nothing.
- `rows.rs`: a row of Desk, Folders or an app's list as it is drawn, from what it is handed alone, and
  what a press on it does: it holds its own spot, never its place in the list, which moves under it.
- `said.rs`: what each program says of the things the sidebar keeps something of, and how Desk's rows follow
  it. `answering.rs`: which programs answer one question, read off their code.
- `titles.rs`: what each thing is called: the title a pane's view wrote, the one its program said or told last
  on this device, the labels asked where a program says nothing, what each app on Desk or in Folders is
  called, and the icons. `local_titles.rs` keeps a title that is encrypted over the label everybody is shown.
- `new_tab.rs`: what an empty tab shows, how much of it goes by the size of its pane, and which choice is
  picked. `lately.rs` is what was in front on this device and when it was left. `find.rs` finds by name, for an
  empty tab and for a phone's page (`phone/find.rs`).
- `menu_bar.rs`: what the notifier has the computer's menu bar list of the notices this device holds.
- `menu.rs`: what is over the lines, a menu, a name being written or what Tidy asks, which `asking.rs`
  holds and draws. `offered.rs` is who may tidy, as `agents` answers it. `carried.rs` is what the pointer holds, `picks.rs` the row picked and what a press or a key does to it.
- `read.rs`: each item pressed until what it holds is read. `involved.rs`: where each place was read, and
  what is unread of those with a row; `rows_shown.rs` tells by name which have one.
- `choices.rs`: settles what the app says the person chose (`slot.choices`, held in `slot.rs`) with
  the account's settings, as either is told and only once the seated reader's Desk is read. None of
  it is drawn, so it asks for no draw.
- `tidy.rs` (with `tidy/line.rs`), `now.rs`, `acts.rs`, `phone.rs` (with `phone/apps.rs`)
  and `shape.rs`: each its own section
  here. `lib.rs` keeps how the person is at the sidebar, on screen and under the pointer, for Tidy's line.

When another account is seated, or this one on another network, the sidebar begins again from nothing:
`begin_again` names what stays, so what one reader read, asked or was refused never reaches the next. An
opening told before any key was seated is the first key's. While no account is told the rows are read
again, and a name being typed, what Tidy asks and what is on its way or refused in Folders wait for the
account they are of.

### In an empty tab

On a computer an empty tab is a page of this view (`new_tab.rs`), which the app seats in the tab and tells the
route `new-tab`. From then on that copy is this page alone. `slot.windows` names it no window (`here` is 0), so
it never files a notice nor writes Desk, as the copy in the sidebar slot does.

- The field on top has the keys, and keeps them through a press on what stands under it. What is typed is found as on
  a phone's page (`find.rs`). Both show each destination once: the first match in order of fit and place
  among names, then what mentions it only if no name matched. What was left lately is found at once,
  by the title kept here, and where a word of it starts with what was typed it stands above what programs find: Enter
  opens the same thing before they answer and after. The arrows move what is picked and Enter opens it, at first the
  first one. The pointer picks nothing by passing over it.
- Recently opened is what stood in front on this device, the last one left first (`lately.rs`, `shape/lately`,
  48 at most). It is written down as something else comes before it in its window, by the copy that files for
  this reader, with the chain's time then. Desk can't say it, since its rows keep no time and are the account's,
  so each turn from one tab to another would be a write on the network. An app's own screen is written down too
  and never a row here: the app is a row below, and it is in use.
  What shows in a pane now is left out: to pick it would only bring that tab forward. So is what its program
  says is gone, and whatever is in an app Resources doesn't offer.
- Apps are the apps in use, and under them one line, All apps, that says how many there are and unfolds every
  other one. Each is a row as those of Recently opened are, its icon and its name, and beside the name what it
  says of itself as in Resources (`glances.rs`), or under it where the two don't fit: no name is cut. In use is
  an app in no group of the rail that is in a pane now, then left lately, then opened from Resources, then by
  how much of it stands in Folders, then what makes things that go there (`slot.creatables`), such as Chat
  and Pages on anybody's first day. They stand by name, in columns read down, and fill whole lines, as many as
  those in use begin: the last one is filled up with the next apps by name. Where none is in use yet, any app is
  as good as another and they fill what fits.
- How much stands beside each other goes by the size of the pane, never the window's, in the smallest text's
  pixels (`Fits`): apps to a line and lines of them, how far down Recently opened goes and whether it goes on in
  a second column, each then over whole columns of apps. It follows each size as the pane is dragged. A title too
  long for its row goes on in a second line before any of it is cut.
- Nothing but the field is drawn until what the rail offers and what this device keeps are read, or the apps
  would change places.
- What is picked opens in this tab. Where it shows in another tab already, that one comes forward and this one
  closes, which the app does.

### On a phone

Under a finger (`window.touch()`) the view is the phone's main screen and shows one place at a
time (`phone.rs`): Desk, Folders or Resources, which its manifest names (`View::PLACES`) for the
app's dock.

- `host.route` turns the view to the place the dock hands it (`desk`, `workspace`, `resources`; any
  other route is passed), and the view tells the place it shows as `host.showing`, so the dock
  lights the cell of what is on screen, also when the view turned by itself: a new folder asked for
  on Desk is named in Folders.
- Each place opens with its name as a large title and scrolls whole, and the name goes up into the
  app's bar as it does (`TitleRow.rises`), in place of the network's name, with the button beside it.
  The app says the network and the account small under it, and opens the networks where it is pressed.
  What acts on the rows stays in sight under it (`.stays()`): the tabs of Desk, an op the network
  refused, and what Tidy is doing. Now and the notes scroll away with the rows.
- Desk has the same rows and groups as on a computer. Unread filters All to the Desk items marked
  unread. An empty result says nothing about the activity in Now or unread notices under the bell.
  A tap on a group's head folds or unfolds it and one on its gear opens the group's menu on a sheet.
  A tap opens a row, its cross takes it off and closes it, and a starred row's star unstars it. A long
  press offers Remove from Desk even on a starred row. Its rows come in and slide as a computer's do,
  and the notes above them say what a computer's say. All and Unread each hold rows of
  their own (`tab_of_its_own`), so a row both show is put in its place as the tab turns and crosses no
  other. Shapes stand in their place while
  they are on their way, as a computer's do.
  Now stands above them, one row until it is pressed, then three, each as tall as a finger, under a head
  that opens Now's own screen. The same count of requests stands under Now, over the tabs. A tap opens
  the requests in Now.
- Folders is the same tree. A tap opens a line for a look, which puts nothing on Desk.
- In large letters a line's words take the next line rather than end in "…", each place's buttons stand
  under its name, and the apps of Resources go one across, so a program's name is always whole.
- Resources is the same apps, each as tall as a finger, with Put on Desk beside the place's name. An app on top
  shows the faces of up to three accounts its words count, too.
- The magnifier beside the name of every place opens a page of its own (`phone/find.rs`), a field that
  finds anything by its name (`find.rs`). Until something is typed it holds every app, whatever group it is in and
  whatever stands on top. Then one list has the apps, the places inside them (`View::PLACES`), the app's
  own pages (`host.pages`) and what the network's programs hold, found as the notifier finds it for a
  computer's Search, the best fit first, an app and a place fitting by their English name too whatever
  language they are drawn in (`SlotRow.also`), and a page of the app's own by any word of its name or of
  what else it is called (`Fit::of_the_apps_own`); what says the text follows by program. The field stands
  in a title row that rises, as each place's name does, so the bar keeps the network's name and its height
  as the pages move; what is found scrolls in a box of its own under it. Back leaves the page. What was
  opened out of it does too, once that covers the sidebar (`find_is_covered`): two screens never move at
  once.
- A place pulled down from its start by a finger opens that same page (`phone/pull.rs`). The page goes after
  the finger, Desk's rows with it: they slide by themselves only once the page is let go and Desk holds other
  rows (`settle_pull`), or they would trail behind their own tabs. The field comes out over the place's name;
  once it stands whole the phone taps, the field is
  lit, and letting go opens it as the field of that page. Short of that the place goes back. A program's list
  one level in, which has no magnifier, takes no pull, and neither does any place in an app that does not tell
  of one (`Hosted::pulls_down`, from wire level 117).
- A tap on a program with a list shows that list one level in, flat, without folders: Back and the dock's
  Resources show the apps again, and Open opens the program. A program with no list opens. Which programs
  keep one is read off their code while a finger holds the sidebar (whoever answers `links_listed`, the
  contract `store::things`), and the list is what the program answers whoever asks, in the program's own
  order. It is read for as many things as the screen fits, and that many more each time it is scrolled
  near where it goes on, always from its start, since a list whose order moves would else repeat or miss
  some, and Search offers its rows while it is shown. Above it stands Ungrouped, folded, while the
  hierarchy's level `Loose` holds any of the program's resources: what it registered that is filed nowhere,
  read the same way, each unfolding what is filed under it. A list that fails says so at its end, and with
  neither a row nor Ungrouped it says `Nothing here`. A long press on an app opens its menu on a sheet at
  any time.
- What an app says of itself stands in its row on Desk too, where a row of a thing in a program says the program,
  and App where it says nothing. A computer's row there shows none, so it asks for none.
- An op the network refused is said on every place until there was time to read it, and a tap takes it away at once.
- A long press on a row, a line or an app opens on a sheet what a right click opens in a menu
  (`shows_its_menu` in `rows.rs`): the app tells it as an aux click and never as a click.
- Clear and Tidy stand at the end of the line of All and Unread, and do
  what a computer's do, but that no row is open here: one tap on Clear takes every unstarred row off Desk with
  nothing to undo it, and Tidy says Stop while an ask is open, whose tap ends it. They stand over All alone, since
  they act on the whole Desk and Unread shows a part of it. Tidy opens its line on a sheet, and the keyboard comes
  only as the line is pressed; a press on who tidies opens them on a sheet over it, and Back or a pick returns to
  the line as it was written. Here and on a computer that list says so while it is read, when the read is refused,
  with the way to try again, and when there is no agent to ask. What
  Tidy is doing and, until the person went on from it, how it ended, with See chat, its Undo and its ×,
  stand on the line under them, over All and Unread both, also when nothing is left on Desk.
- Dragging, the preview and Desk's height stay on a computer; a row and a group are moved from their menus, and a
  screen reader moves any row by its actions Move up and Move down.

A network that seats no such view, or whose view names no places, keeps the app's own list of
programs on the phone.
