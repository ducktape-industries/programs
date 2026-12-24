# forge-view

The forge program's view: repositories, their code, commits and refs, and the
changes a reviewer lives in. It links the contract crates of `forge` and `chat`,
and `ownership`'s with `policy-view` for who can edit.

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
- Who can edit (`policies.rs`): a repository's Settings tab (both designs) and a
  change's details (the desktop sidebar, the phone's Details tab) carry
  policy-view's "Who can edit" row for its `CUSTODY` and `AUTHORSHIP` keys, and
  the row's sheet shows its policy's page to anyone, and its owner relinks or
  transfers it there. A repository whose
  settings have a record of their own (`SETTINGS_CUSTODY`, kind `forge.settings`)
  also carries a "Who can change settings" row for it on the Settings tab.

## What a change adds and removes
The Files tab counts its lines up from nothing as the change's diff arrives, once, and draws a bar
that shares what was added against what was removed (`ui/counts.rs`, the SDK's `design::rolling_up`);
a file's row does the same for its own, the first ten one after another. A side with nothing is left
out. On the desktop a row counts only until the list is scrolled: a virtual list makes its rows
again, and they stand still then.

## Drawn files
A `.md` file is drawn by the SDK's `markdown`, its `mermaid` and `json-render` blocks by `fence-view` as the
diagram and the screen they write (in a change's description, a review and a reply too), and a `.schema` record by the SDK's `schema-view`
as its parts, variants and fields, a field's type opening beneath it when pressed (the open
fields kept in `Forge::schema_folds` for the blob on screen). Desktop draws them in place of the
lines; the phone's Source shows the text again. `blob.rs` reads each once per blob.

## A branch
Commits are dots on one line that draws down as the tab opens; a row scrolled to later stands drawn. A change's
head shows its target and its own branch, a dot for each commit it brings, up to four. Merged on screen, the
branch runs into the target once; a change opened merged stands so, and a closed one's branch is faint
(`ui/branch.rs`).

## The merge line and its checks
An open change that waits in its target's merge line says so under its head: how many merge before it,
the changes ahead of it and itself as cards, and on the front card the share of its checks that passed
on the squash forge staged. As the front one merges the cards move up a place and it goes in under the
branch's mark, which beats once (`ui/line.rs`). A change gone from the line has merged or left it, so
it is asked for its own state then, and the line stands as it was until that answer: only a merged one
goes in under the mark, and one still open is out of the line. A change in no line has no such lane.
Each change that waits is asked for by its number for its title, whatever else is open here.

A commit's checks lead with one bar, a segment each, those that ended first (`ui/segments.rs`): a
segment fills as its check ends on screen, green or red, and a band crosses the next two until they
end. Under the bar are the words of it, and then each check's row.

The bar, its words and the front card count one set of checks (`select.rs`, `standing_checks`). A
superseded check gave its place to a newer run, so it is left out once another status of the commit
says the same context, whoever reports it; one that no run says again still counts, as not passed.
Its row stays in the list either way.

## Conversation documents
Review bodies and discussion replies use the shared Markdown renderer on desktop
and phone, just like the change description. Formatting, fenced code, tables and
links retain the original text; relative links open in the repository, while web
and duck links use the host. Reviewer/verdict headers, outdated status and code-line
comment anchors remain separate from the document body.

## State
- `state.rs`: `Forge`, what the screen shows and what the reader typed; a
  snapshot keeps navigation and drafts, never wire records. `select.rs` reads
  the screens' facts out of it. Closed and merged changes compare and list commits by the retained
  endpoint OIDs returned by forge, never by refs that can be deleted or reused.
- `drafts.rs`: what the reader wrote and no block has carried. A change form, a
  review and a reply stand under the account that wrote them, the repository and
  the change (none for a new one), a new repository under its account; opening
  one takes up what was left there. A draft goes when its op is applied, less
  what was written since it was sent; refused, it stays with its words. Cancel
  drops one that is not out, and only puts by one that is. An edit of a change
  that someone else edited since it began says so before it is saved
  (`Forge::has_change_moved`). A refusal whose
  screen is not drawn is said in the notice (`Forge::draws`). A form, a review, a
  reply and an edited file are kept in the device's store as they are written, a
  record each (`view::unsent`), so they are there again in any pane and after the
  app was closed, and gone once sent or thrown away; what is only picked (a new
  repository's name, a verdict, the settings) is not. One that went out and was
  not answered in the pane showing it says so and is sent again by its button
  alone, since it may have landed.
- `sync.rs` and `queries.rs`: reads are a cache keyed by the query itself; `sync`
  asks what the screen needs and drops what it left.
- `navigate.rs`, `actions.rs`, `review.rs`, `tree.rs`: what an event changes.
- The Code tab as an editor (`editor.rs`, `ui/editor.rs`): the files read stay
  open as tabs per repository (a preview tab the next file replaces until it is
  pinned by pressing it again or editing it; on the phone, the Code tab's recent files), each with back and forward
  over the places a jump left. A Rust file has an outline and its names go to
  their definitions: Cmd held over a name underlines it and a card names its
  signature and doc line; Cmd+click opens it, or a menu when several match.
  `resolve.rs` finds them by the `symbols` crate's token scan, no compiler: the
  file's own items, then the files its `use` paths and module tree name, read
  at the browsed commit. Find in file (Cmd+F), Cmd+W, Ctrl+Tab, Cmd+[ and ].
  A Cmd-held name is a word of the row outside strings, comments and keywords
  (`symbols::names`, kept beside the file's items); one that names no item goes
  nowhere.
- The lines it shows (`sources.rs`): an open file and each diff are handed to
  the host once with `code.open` (the `code` capability), and each row is a
  rich text naming that source and its line (`code_line`), which the host
  colours. A source is let go with `code.close` at the first render after one
  that no longer drew it.
- An edit (`commit.rs`): Edit turns the file into a text field; Commit builds
  the blob, the trees above it and a commit in the view (`gitcore`), puts the
  pack and pushes it as the reader: onto a new branch from the commit the
  edit began at, with a change opened into the browsed one, or straight onto
  the browsed branch while the file there is still the blob the edit began
  from. A branch that moved refuses, and the dialog then offers a new branch;
  any other refusal shows forge's reason. Each file edited stands by itself
  (`Editor::edits`), under its account, repository and the ref it began on: its
  tab stays open until it is committed or cancelled. Binary and oversize files
  have no Edit. Its time is the node's (`chain.status`).
- What the reader may do: `may_write` (connected, with an account); for an item
  ownership has on record, its policy's answer (`may_change_repo` for merge and
  closing another's change, `may_configure` for the settings, by the settings'
  own record where there is one, else the repository's once the settings are
  read to have none, `may_edit_change`);
  for one with none, the rule from before policies (the owner and access's
  writers, the owner, the author). An author closes their own change, as forge
  lets them. The access list itself (Grant, Revoke) stays its owner's to set.

## Follows
`HostSession` and `HostRoute`. Every question on screen stands on the node, so an answer lands
again when a block moves it, behind another pane as in front of it. A value once shown stays when
its read again is refused; a read that never landed one says why, until its answer moves or the
reader retries.

What grows with the network or a repository is read a page at a time (`view::Paged`), further as the
list's end comes into view, on "Show more" where a list is drawn whole, and to its end while a filter
is typed: repositories, refs, changes, commits, and a change's conversation from its newest line back.
A figure over a list not read to its end says "+". A repository's screen counts from its one
`RepoCard`, reads the ref it browses by name, and lists refs only where they show; the Refs tab reads
the standing of the branches it lists in one `Compares`, and in the next the branches its answer did
not come to. Accounts are read by number as they are drawn (`view::accounts`), and by name in the pickers of people. A change's conversation carries its checks: forge's
`Statuses` of its head. A check that ends while its row is on screen closes its ring into a check
once; one that had ended before the row was drawn stands closed, and one that failed, or was
superseded, takes a still mark.

## Checks that have not run
Beneath a change's checks, one line says why its workflow files started nothing (`ci.rs`), and a
press ends it:

- Nobody turned CI on for the repository. Whoever may change its settings turns it on, which also
  starts what opening this change would have, or says CI begins with the next push where that is
  nothing; anyone else reads who can turn it on.
- CI is on and none of them ran at the change's head. Whoever may push starts them; anyone else reads
  who can.

The view asks the program that fills the `ci` role, by `forge_ci_contract`, whatever its name, so a network
that fills none shows no line.

## Links
The pane names a change it shows `<repo>/change/<n>` (`forge_contract::change_path`, the path forge's
conversations label gives the change), and asked by the host (`host.items`) it names any route to
a change that way (`navigate::item_of`), so a change's pane and its notices are one sidebar row.
Its notifier answers the sidebar's `notify.items_of` with the same function, with no pane open, and
posts no notice: forge reports each review it asks to the notifications role and words it
(`crates/app/forge/src/told.rs`), and sidebar's notifier raises it.

`HostRoute` hands the view a link's tail, `duck://<chain>/forge/<route>`:
`<repo>`, `<repo>/<n>` or `<repo>/change/<n>` (change n, read by `forge_contract::change_link`,
the same reading forge's link previews make), `<repo>/commit/<commit>/check/<context>` (the commit a check ran
on, read by `forge_contract::check_link`), `change:<repo>:<n>[/<seq>]`, or `<repo>:<n>[/<seq>]` from an older app (a change's
conversation: forge's manifest takes `forge/change`, `View::TAKES`, so the app opens a change's
conversations link, a notice's, here as `manifest::Taken`'s route, read by `Taken::of_taken`, and
it opens that change), `<repo>/<path>` on the default branch, or
`<repo>/blob/<ref>/<path>` and `<repo>/tree/<ref>/<path>` on a branch, a tag or a
commit. A ref with `/` in it is asked for by every name its path may begin with
(`RefsNamed`): the longest run of whole segments that names a branch (else a tag) wins,
and a first segment of the repository's oid length in lowercase hex is a commit.
A ref that names nothing says the branch doesn't exist (it may have merged) and
offers the same path on the default branch, split where the default branch's
root holds the path's first name. A file's Copy link mints `<repo>/<path>` on the
default branch and `<repo>/blob/<ref>/<path>` on any other.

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
is access's granted writer. `change_tests.rs`, `screen_tests.rs`,
`log_tests.rs` and `phone_tests.rs` (the phone at 390 wide) share its helpers;
`policies_tests.rs` puts keys on record (`owned`). `notifier/` tests forge's
notifier on its own host.
