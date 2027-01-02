# forge-view

The forge program's view: repositories, their code, commits and refs, and the
changes a reviewer lives in. It links the contract crates of `forge` and `chat`,
and asks who can edit of whatever program fills the `ownership` role (`policy-view`).

## Panes
- Desktop (`ui/`): the repositories rail, one content column (the list, a
  repository's tabs README · Code · Commits · Changes · Refs · Settings, or a
  change), and a docked panel (a repository's About; a change carries its own
  details sidebar, `ui/dock.rs`). Narrow windows fold the rail and the dock into
  toggles.
- Phone (`ui/phone/`): the Expo app's forge stack, one page at a time from
  `Nav::pages`, with one overlay over it (`Forge::overlay`: a ref picker, a
  sheet, New repository, Finish your review, or a policy sheet), which Back
  closes first.
- Last active in the repository list is the day of the last change, blank where the node no longer
  lists its time (`moments.rs`). On desktop only Open and Copy take a press in a repository row.
- The window's Back knows a page by its name (`Nav::named`, sent by `Forge::page_name`): the repository,
  the change, the commit, or the file or folder at its ref. The tab of a repository or of a change, the
  branch picked on a repository's page and the folders open in its tree are only how that page stands
  (`Nav::place`): they are no step, the app never hears of them, and a return shows them as they were
  left. The name holds the file by its path, never by the version it stood at: Back opens it as a
  link does (`Nav::goto`), at the ref's head by then. The lines a link marked are the file's: under a
  pointer they are named with it, on a phone they are how it stands; they go as it closes (`Nav::close_file`), and are scrolled to as the link opens it, not as
  Back returns, since the app puts the page back where it stood. A page over this one (a commit, a file
  in the code) is a visit of its own; the next file of a change's diff, beside the last, renames the
  visit it stands in (`Forge::settle_showing`).
- Who can edit (`policies.rs`): a repository's Settings tab (both designs) and a
  change's details (the desktop sidebar, the phone's Details tab) carry
  policy-view's "Who can edit" row for its `CUSTODY` and `AUTHORSHIP` keys, and
  the row's sheet leads anyone to its policy's page, and its owner picks another or
  transfers it there. A repository whose
  settings have a record of their own (`SETTINGS_CUSTODY`, kind `forge.settings`)
  also carries a "Who can change settings" row for it on the Settings tab.

## A page stands until the next is read
Each place that shows one page after another keeps the last until the next is read, over the SDK's
`Context::until_read`, so no page is empty for a moment and nothing beside it moves; a read that lasts is
shown over what stands. `stands.rs` names what each place shows and says once for all of them whether the
page is read (`Forge::is_page_read`): every question `sync.rs` says it needs, the open change's
conversation, and what decides how tall its rows are. How far a branch is from another is said on its row,
so nothing waits for it. The places of the desktop, each within the last: the columns, the page beside the
rail with its About, a repository's tab, and in it the changes a filter lists or the open file; in a change,
the tab with the details beside it. On the phone a page slides in at once, so what stands is under its tabs:
a repository's tab, the changes of a filter, branches or tags, a change's tab, and a commit whose parent was
pressed. What is pressed (a tab, a filter, a row of the rail) is outside the place it changes, so it answers
at once. A folder of the tree opens in one go, and says on its own row that it is read when that lasts.
`stands_tests.rs` holds these.

## What a change adds and removes
The Files tab counts its lines up from nothing once the change's diff is read, and draws a bar
that shares what was added against what was removed (`ui/counts.rs`, the SDK's `design::rolling_up`);
a file's row does the same for its own, the first ten one after another. A side with nothing is left
out. On the desktop a row counts only until the list is scrolled: a virtual list makes its rows
again, and they stand still then.

## Drawn files
A `.md` file is drawn by the SDK's `markdown`, its `mermaid` and `json-render` blocks by `fence-view` as the
diagram and the screen they write and its other blocks with their Copy (in a change's description, a review and a reply too), and a `.schema` record by the SDK's `schema-view`
as its parts, variants and fields, a field's type opening beneath it when pressed (the open
fields kept in `Forge::schema_folds` for the blob on screen). Desktop draws them in place of the
lines; the phone's Source shows the text again. `blob.rs` reads each once per blob.

## A branch
Commits are dots on one line that draws down as the tab opens; a row scrolled to later stands drawn. A change's
head shows its target and its own branch, a dot for each commit it brings, up to four. Merged on screen, the
branch runs into the target once; a change opened merged stands so, and a closed one's branch is faint
(`ui/branch.rs`).

A commit's first line heads its page. What it says past that has a room of its own on the desktop, a fifth
of the pane at most, which scrolls, so its files and their lines stand however much it says; the phone's
page scrolls whole.

## Merging a change
How a change merges is forge's to say (`MergeStanding`), and this view works none of it out: Merge sends
the op forge names, with the heads forge gave it (`Forge::merge_op`: `Merge` where the target
fast-forwards, `SquashMerge` where the two diverged, `MergeAsk` where the repository requires
statuses), and is off while that op is on its way, while the change waits in its line, and for a reader
the repository's policy leaves out, who reads that those who write to the repository merge its changes
(`Forge::merges_by_others`). What stands in the way, and why a change last left its line, is said
in forge's words beside it (`Forge::merge_said`), so a rule forge adds needs nothing here. A way this
view cannot read leaves Merge off and says so. Reviews are headed "required" or "advisory" as the
repository has it. A squash that conflicts is found by the op, which says so on the press; and a change
that waits in its line has no button to take it out (`MergeLeave`).

## The merge line and its checks
An open change that waits in its target's merge line says so under its head: how many merge before it,
the changes ahead of it and itself as cards, and on the front card the share of its checks that passed
on the squash forge staged. As the front one merges the cards move up a place and it goes in under the
branch's mark, which beats once (`ui/line.rs`). A change gone from the line has merged or left it, so
it is asked for its own state then, and the line stands as it was until that answer: only a merged one
goes in under the mark, and one still open is out of the line. A change in no line has no such lane.
Each change that waits is asked for by its number for its title, whatever else is open here, and a press
on any but the open one opens it.

A commit's checks lead with one bar, a segment each, those that ended first (`ui/segments.rs`): a
segment fills as its check ends on screen, green or red, and a band crosses the next two until they
end. Under the bar are the words of it, and then each check's row. Its log opens from that row
(`Forge::check_log`): in Files for a path, as the network's own checks give one, and on the web for an
address. What a check gives that is neither is written out.

The bar, its words and the front card count one set of checks (`select.rs`, `standing_checks`). A
superseded check gave its place to a newer run, so it is left out once another status of the commit
says the same context, whoever reports it; one that no run says again still counts, as not passed.
Its row stays in the list either way.

## By the keys, and unseen

Every list is one Tab stop, walked by the arrows: `list.rs` and `components::grid` on a desk,
`parts::Row` with `parts::option` on a phone. A row says all it draws, by one function a kind for both:
`repo_said`, `change_said`, `commit_said` and, in `words.rs`, `file_said`, `check_said`, `ref_said`,
`line_said` and `code_line`. What a row starts to draw goes into its function too. What a person hears
of a row before the next is its name, so `repo_said` describes a repository's row, called by the
repository's name alone, with what its README opens with last. A comment has no bound,
so it is never in a name: the line it stands on, and its row in the details, describe it. A diff
draws a comment in rows of one width, and it is heard in the lines it was written in (`Head::said`).

A line of a diff says whether it came or went, never by its colour alone. The lines of a file are a grid
(`Forge::draws_lines`), so a name on one is reached and opens its definition.

The keys follow a press (`turned.rs`): into the page, the field or the sheet it opened, and back to the
row the person left. Only a desk moves them, since a phone would raise its keyboard. They wait until the
page stands, as a `design::KeysOwed`, and stay where they are if the person pressed or typed elsewhere
meanwhile. A form sent without its name puts them where it is typed.

What happens elsewhere on the page is told once (`unseen.rs`): a write's end or refusal, a check that
ended, that closing is final. What stood as the view opened is not told. `unseen_tests.rs` holds these.

## What a press gives

A value a person takes elsewhere is a `design::value_to_copy`, answered in `OnPage::answers`: a
repository's address, a change's branch and the commits it stands between, a commit's hash and its
tree's, a file's path and the command that pushes a first commit. A row that opens a thing keeps its
name as words, and the copy is on the page it opens. The desktop's list of repositories alone has a Copy
in each row, always in sight. A line comment read under its review, a commit's
parent and a change waiting in the line each open what they name. What could not be read has a Try again
where it says so, a folder of the tree in its own row, and a write that was refused says its
reason until there was time to read it (its words stay in their form), while one nobody answered stays
until it is dismissed, since it may have gone through. A phone's reply box stands under the conversation, which goes to its end
once the reader's own reply is among its lines (`Forge::follow_the_reply`). A button that can't do what
it says is off beside the reason; one whose press gives the reason, as a review with nothing said does, stands
pressable and quiet (`submit_kind`). A review is offered while the change is open or one is under way
(`Forge::offers_review`). A link to a repository the network does not have opens one page that says
so and leads to the list (`ui::code::absent`), and a branch that could not be read says why on each tab
(`unresolved`). A change whose two ends could not be compared says why in Files, and one
whose branch is gone says that there and in Commits (`select::Uncompared`). A list read a page at a time
ends in `design::show_more` or in a row that reads on as it comes into view (`components::rest_of`):
both say when the next page is being read, and why it was refused, with the press that reads it again.
`press_tests.rs` holds these.

## A pane too small for its page

A narrow desk pane shows a file in the tree's place, and Files leads back to the tree. One shorter than a
page needs (`PAGE_LEAST_H`) lays the page out at that height and scrolls it, so the last part is never
pressed to nothing. A change's title, a commit's and a repository's name take as many lines as they need,
and what stands beside them stays in the pane. On the desktop each line of code stands on one line, and the
list of a file or a diff moves sideways to the end of its widest (`list::window`); another file's begins at
its own start (`list::lines_of`).

On a phone in large letters (`Ladder::narrow`, the view crate's README) the parts over a list would leave
it no room, so everything under the title scrolls as one (`parts::under_the_title`): a last part is as
tall as what it holds (`parts::rest`), and a list drawn a window at a time has a height of its own
(`parts::long`). Its rows are then as tall as their words (`parts::window`), a diff's lines wrap, and what
stands in words beside a drawing is not drawn as well. Commits, branches and tags have captions, so on a
phone their rows are that at every text size (`parts::Holds`). `narrow_tests.rs` holds these.

## Conversation documents
Review bodies and discussion replies use the shared Markdown renderer on desktop
and phone, just like the change description. Formatting, fenced code, tables and
links retain the original text; relative links open in the repository, while web
and duck links use the host. An account mentioned in any of the three (`<@17>`) reads by its name
(`Forge::written`); a file of the repository keeps its own words as they are. Reviewer/verdict headers, outdated status and code-line
comment anchors remain separate from the document body.

The conversation lists what was said at the change itself, forge's own notices among it as events and
reviews. What was answered in a thread under one of those stands folded there, with how many answers it holds
(`ui/answers.rs`), and is read once unfolded, newest page first; the reply box says at the change itself.
Forge's notice of anything else that happened is drawn only where it was answered or is the message a link
names (`ChangeEvent::Told`).

A change opened, reviewed, merged or closed by an agent as the person who entrusted it with that op
(identity's `Entrust`) names both, as in "orthory via tech", wherever the person is named for the act
(`via.rs`). forge keeps the person alone; identity's `DoneBy` says who had the op sent, by the block it
ran in and its name. A merge that waited in its line is asked about by the block it was asked for in
(forge's `MergeAskedAt`), and a close by the block forge keeps for it (`ClosedAt`).

## State
- `state.rs`: `Forge`, what the screen shows and what the reader typed; a
  snapshot keeps navigation and drafts, never wire records. `select.rs` reads
  the screens' facts out of it. A draw only reads: what follows from the state (the window's
  title, a search reading on, what the page left had asked for, the message a link names) is settled once after what
  changed it (`Forge::settle_all`), and what only a draw knows it lacks (a link's label, a text's
  colours) it notes, to be asked for after it. What a page has open or walked to (`OnPage`: a
  menu, a sheet, a cursor, unfolded answers, the message a link brought it to) goes whole as the reader moves. Closed and merged changes compare and list commits by the retained
  endpoint OIDs returned by forge, never by refs that can be deleted or reused.
- `drafts.rs`: what the reader wrote and no block has carried. A change form, a
  review and a reply stand under the account that wrote them, the repository and
  the change (none for a new one), a new repository under its account; opening
  one takes up what was left there. A draft goes when its op is applied, less
  what was written since it was sent; refused, it stays with its words. Cancel
  drops one that is not out, and only puts by one that is. A refusal whose
  screen is not drawn is said in the notice (`Forge::draws`). A form, a review, a
  reply and an edited file are kept in the device's store as they are written, a
  record each (`view::unsent`), so they are there again in any pane and after the
  app was closed, and gone once sent or thrown away; what is only picked (a new
  repository's name, a verdict, the settings) is not. One that went out and was
  not answered in the pane showing it says so and is sent again by its button
  alone, since it may have landed. A write shows on the screen of what it was for (`Scope`: a
  repository's changes or settings, a change, its reply) and on no other.
- The desktop's settings (`SettingsForm`), one for each repository under its name
  (`Forge::settings_forms`), hold only what the reader changed, drawn over what forge last answered.
  Save sends those choices alone (`SettingsEdit`) and nothing where none differs from what stands, so
  what someone else changed meanwhile is kept and one repository's change never reaches another. One
  goes once it is saved or its Settings tab is pressed again, all of them once the session names
  another account.
- `sync.rs` and `queries.rs`: reads are a cache keyed by the query itself; `sync`
  asks what the screen needs and drops what it left. A change's conversation is
  read on each of its tabs, which count its lines, and its diff from the first
  time its Files are opened (from the start on the phone).
- `amend.rs`: an edit of a change. It sends what its writer changed of the change they opened
  (`ChangeAmend`), and forge puts that into what stands by then, so what someone else edited
  since stands too and nobody is asked to choose.
- `navigate.rs`, `actions.rs`, `review.rs`, `tree.rs`: what an event changes.
- The Code tab as an editor (`editor.rs`, `ui/editor.rs`), an entity a repository
  (`Forge::editors`), so what one looks up or commits lands on it wherever the reader is by then;
  it tells the view what it cannot do alone (`Told`). The files read stay
  open as its tabs (a preview tab the next file replaces until it is
  pinned by pressing it again or editing it; on the phone, the Code tab's recent files), each with back and forward
  over the places a jump left. A Rust file has an outline and its names go to
  their definitions: Cmd held over a name underlines it and a card names its
  signature and doc line; Cmd+click opens it, or a menu when several match.
  `resolve.rs` finds them by the `symbols` crate's token scan, no compiler: the
  file's own items, then the files its `use` paths and module tree name, read
  at the browsed commit. Finding in the file, the trail back and forward, closing a file and going to the
  next or the previous one are shortcuts of the person's (`editor.rs`). Those that close and step through
  files come with no key, since the app takes Cmd+W and Ctrl+Tab for its own.
  A Cmd-held name is a word of the row outside strings, comments and keywords
  (`symbols::names`, kept beside the file's items); one that names no item goes
  nowhere.
- The lines it shows (`sources.rs`): an open file and each diff are handed to
  the host once with `code.open` (the `code` capability), and each row is a
  rich text naming that source and its line (`code_line`), which the host
  colours. What a page had open is let go with `code.close` once the next one
  stands in its place; a text the host refuses is asked for once and stays plain.
- An edit (`commit.rs`): Edit turns the file into a text field; Commit builds
  the blob, the trees above it and a commit in the view (`gitcore`), puts the
  pack and pushes it as the reader: onto a new branch from the commit the
  edit began at, with a change opened into the browsed one, or straight onto
  the browsed branch while the file there is still the blob the edit began
  from. A branch that moved refuses, and one someone deleted meanwhile is said
  before anything is sent; the words stay and the dialog then offers a new
  branch. Any other refusal shows forge's reason, in the notice too once the reader is elsewhere, and
  a commit that lands then moves nobody. Each file edited stands by itself
  (`Editor::edits`), under its account, repository and the ref it began on: its
  tab stays open until it is committed or cancelled. Binary and oversize files
  have no Edit, nor has a file read on a tag or a commit, since an edit goes onto
  a branch or into a change of one (`browses_a_branch`). A commit is dated by the newest block (`view::block_clock`).
- Whether the reader could come to write at all: where no key opens here (`only_reads`, from `WatchKey`)
  what writes is left out on both layouts, the reply box, a line's comment and the words that say how
  to begin included, and what it shows of the repository stays. A key with no account, or one still
  locked, sees the same controls drawn off.
- What the reader may do: `may_write` (connected, with an account); for an item
  ownership has on record, its policy's answer (`may_change_repo` for merge and
  closing another's change, `may_configure` for the settings, by the settings'
  own record where there is one, else the repository's once the settings are
  read to have none, `may_edit_change`);
  for one with none, the rule from before policies (the owner and access's
  writers, the owner, the author). An author closes their own change, as forge
  lets them. The access list itself (Grant, Revoke) stays its owner's to set, and each press sends
  who comes or who goes (policy-view `link::between`), so two devices that change it at once both
  stand. A number typed to grant stays in its field until its account writes.

## Follows
`HostSession`, `WatchKey` and `HostRoute`. Every question on screen stands on the node, so an answer lands
again when a block moves it, behind another pane as in front of it. A value once shown stays when
its read again is refused; a read that never landed one says why, until its answer moves or the
reader retries.

An op this view sent stands beside what it changes until it is known how it ended (`submitted`, over
the SDK's `Host::ended`): one in doubt is waited out until the block that carried it says, or none can
carry it any more, and meanwhile the screen takes no second one. One nobody can tell of any more says
so, keeps its draft, and leaves it to the reader to look before they send it again. An op stands under
the account that sent it (`Pending::by`): another the session names later is neither shown it nor told
how it ended, and a commit that lands then opens no change in their name. A session that names no
account is nobody else (`view::Whose`). A reply has landed as soon as its line is read, which may come
before how its op ended (`Forge::settle_the_reply_whose_line_is_read`).

What grows with the network or a repository is read a page at a time (`view::Paged`), further as the
list's end comes into view, on "Show more" where a list is drawn whole, and to its end while a filter
is typed: repositories, refs, changes, commits, and a change's conversation from its newest line back.
A figure over a list not read to its end says "+". A diff opens with its first page and its count of
files, its last row says that the rest is being read, and what it adds and removes is said once all of
it is. A cursor forge sends back (`stale`) starts that reading over behind what is shown. Between two
commits a diff never changes, so one read to its end is followed by its first page alone. A
repository's screen counts from its one
`RepoCard`, reads the ref it browses by name, and lists refs only where they show; the Refs tab reads
the standing of the branches it lists in one `Compares`, and in the next the branches its answer did
not come to. A new change says how its two branches stand (`Forge::form_standing`): asked in the press that
opens it or picks one, its line holding its place until then. Accounts are read by number as they are drawn (`view::accounts`), and by name in the pickers of people. A change's conversation carries its checks: forge's
`Statuses` of its head. A check that ends while its row is on screen closes its ring into a check
once; one that had ended before the row was drawn stands closed, and one that failed, or was
superseded, takes a still mark.

## Checks that have not run
Beneath a change's checks, one line says why its workflow files started nothing (`ci.rs`), and a
press ends it:

- Nobody turned CI on for the repository. Whoever may change its settings turns it on, which also
  starts what opening this change would have, or says CI begins with the next push where that is
  nothing and the head has no check from someone who turned it on first; anyone else reads who can
  turn it on.
- CI is on and none of them ran at the change's head. Whoever may push starts them; anyone else reads
  who can.

The view asks the program that fills the `ci` role, by `forge_ci_contract`, whatever its name, so a network
that fills none shows no line.

## Links
The pane names a change it shows `<repo>/change/<n>` (`forge_contract::change_path`, the path forge's
conversations label gives the change), and asked by the host (`host.items`) it names any route to
a change that way (`navigate::item_of`), so a change's pane and its notices are one sidebar row.
Any other route it names by its repository, so the branches and files a reader passes through are
one row too. A route that names no more than the item on screen (`Forge::stands_in`), as a row
pressed again does, leaves the reader on the tab, branch or file they are at.
The program answers the sidebar the same of a link (`LinkThings`, `crates/app/forge/README.md`), and the
view's notifier an older sidebar's `notify.items_of`, by the same function with no pane open. The view
posts no notice: forge reports each review it asks to the notifications role and words it
(`crates/app/forge/src/told.rs`), and sidebar's notifier raises it.

`HostRoute` hands the view a link's tail, `duck://<chain>/forge/<route>`, and `forge_contract::Named` reads
it, the one reading forge's announcing and its link previews make too; `open_route` opens each kind it knows:
`<repo>`, `<repo>/<n>` or `<repo>/change/<n>` (change n), `<repo>/change/<n>/<seq>` (a message of its
conversation, which opens the change at it), `<repo>/commit/<commit>` and
`<repo>/commit/<commit>/check/<context>` (the commit a check ran on), `<repo>/ref/<full ref name>` (the files of a
branch, a tag or another ref), `<repo>/ref`, `<repo>/ref/refs/heads` and `<repo>/ref/refs/tags` (the Refs
tab), `change:<repo>:<n>[/<seq>]`, or `<repo>:<n>[/<seq>]` from an older app (a change's
conversation: forge's manifest takes `forge/change`, `View::TAKES`, so the app opens a change's
conversations link, a notice's, here as `manifest::Taken`'s route, read by `Taken::of_taken`, and
it opens that change), `<repo>/<path>` on the default branch, or
`<repo>/blob/<ref>/<path>` and `<repo>/tree/<ref>/<path>` on a branch, a tag or a
commit. A ref with `/` in it is asked for by every name its path may begin with
(`RefsNamed`): the longest run of whole segments that names a branch (else a tag) wins,
and a first segment of the repository's oid length in lowercase hex is a commit.
Until those are read the link is a place of its own (`Nav::linked`), one visit from the press on: on a
phone a page named for the file, with no depth, since the ref decides how many folders the file is in,
and with why and a way to ask again where they are refused.
A ref that names nothing says the branch doesn't exist (it may have merged) and
offers the same path on the default branch, split where the default branch's
root holds the path's first name.

A browsed ref the repository does not hold, whether a link named it or someone deleted it meanwhile, is said
to be gone as a branch, a tag or a ref, and `Open on <default branch>` leaves it. Nothing keeps that:
it is read off the refs (`Forge::lost_ref`), so a tag a reader waits for shows its files once it is
pushed. The route on screen names it `<repo>/ref/<full ref name>` meanwhile, which says the same wherever it
is opened. A file already open stays open beside the notice. The default branch is never one: without it the
repository has no commits yet.

A link to a message opens the change's conversation and goes to that message once, marked (`landing.rs`).
Whichever program keeps the conversations says which line it was said under (`view::talk::message`), the lines are read back as far as that one,
the answers under it are unfolded where the message is among them, and the page is shown once it is there.
It goes there once every name on the page is read, of who said each line and of what each link leads to
(`Forge::is_what_was_said_named`): a line that comes in above the message, or a link that takes two lines
once it is named, would push the message out of view, and nobody would go after it. A
message the change does not have is said on a line over the page that stays until the reader goes on
(`OnPage::lost_link`), as is a file that a link names and the ref does not hold, in a window, and, over the
repositories, a route that names no repository at all. Following the
link again goes there again; Back to the change does not.

In a link's card (`view::Given::inline`) the card's own lines say which change it is and how it stands,
and a press on them opens it, so the view draws what they name and nothing of the screen around it
(`card.rs`). A link to a change shows its description over what became of it and what was said of it,
with no title, tabs, checks, merge bar or field, as tall as that is; a file or a commit of the change
pressed there opens the change's screen in its place, and a file those words link to opens in the app. A link to a message of its conversation shows that message
alone, as conversations draws it, and reads nothing of the change. Until the host has said what frames the
view (`Forge::framing_heard`) it reads and draws nothing, and a change's card draws nothing until the change
and all that is shown of it are read (`Forge::settle_card`), so it opens once.

`Browsed::route` names a path at a revision for everything that leads there: the route on screen,
Copy link, and the address a tree row, a link in a document and a listed ref are carried by. It is
`<repo>/<path>` on the default branch, unless the path begins with one of the words other links do
(`Named::WORDS`) or is a number, and `<repo>/blob/<ref>/<path>` there and on any other, or
`<repo>/blob/<commit>/<path>` where the ref and the path would be read as another ref by the rule
above: a longer name, or the branch of a tag's own name. Those are read once for a revision
(`Forge::refs_past_browsed`, `Forge::head_query`), and not while no link of it names a ref. A ref that is
neither a branch nor a tag is never read by that rule, so its root is `<repo>/ref/<full ref name>` and its
files are named by the commit too.

A `blob` or `tree` link may end in `L<a>` or `L<a>-L<b>` (`forge_contract::line_range`), a
segment of its own since a duck link carries no fragment:
`<repo>/blob/<commit>/<path>/L120-L148` opens the file scrolled to line 120 with
lines 120 to 148 marked, on the desktop and the phone. Opening another file drops
the mark.

## Tests
`tests.rs` replays the forge program's own reply bytes
(`crates/app/forge/fixtures/replies.bin`); its `configure` answers chat, access
and ownership (no record for any key), and an unhandled ask panics. Accounts: 1
Ada owns `project` and wrote change 1, 2 Rae reviews and holds no write, 9 Wren
is access's granted writer. `apart_tests.rs` (what one repository, change or page
holds never shows in another), `change_tests.rs`, `screen_tests.rs`,
`log_tests.rs`, `landing_tests.rs` (links to what was said on a change), `via_tests.rs`, `stands_tests.rs`, `unseen_tests.rs`, `narrow_tests.rs` and
`phone_tests.rs` (the phone at 390 wide) share its helpers;
`policies_tests.rs` puts keys on record (`owned`). `notifier/` tests forge's
notifier on its own host.
