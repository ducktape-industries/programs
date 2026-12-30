# policy-view

What a view shows of who may change something, written once for every view that links it: "Who can edit" on one
item, one policy's facts, and a policy and a party in words. It asks whoever fills the roles `ownership`, `identity`
and `access`, by their role crates, and knows no program by name, so it goes on as it is on a network where another
program fills one of them. What it asks is `Rule`, `Policies` and `GroupWith`; what it sends is `LetWrite` and
`Transfer`. Everything else about policies (which one an account's new things start on, what lies under one, retiring
one) is on the screen of the program that fills the role, and `Screens` says where that is.

- `item` (with `Item`, `Label`, `Standing`, `Held`): "Who can edit" on one item a view keeps. An item is an entity:
  its reads, its open sheet, a person looked up in it and the write sent from it are its own, so no answer is told of
  another item, and it reads again by itself when ownership changes. Its `Label` is the name everyone gives it or,
  where it has none ("this message"), words said in the reader's language; a policy made for it is kept under one
  name, which everyone who opens the policy reads.
  - The view keeps a `Held` for each row it shows. `hold(item, reader, cx)`, from the input that names the item and
    never while drawing, reads the item's `Rule`, which says whose it is, which policy governs it and whether the
    reader may write it, and the names of the accounts and groups in it, when it is another item or reader than the
    one held. `let_go(cx)` holds none. An item left while its change is still out is kept until it is shown again,
    and says a refusal then: on its row, or in the open sheet.
  - `owns(item)` is whether the reader acts for its owner: is the account or the program that owns it, or is in the
    group that does. `admits(item)` is whether they may change it: its owner may, and of anyone else the role
    answers (`Rule`'s `lets`), so a writer it knows and this crate does not is never refused here. It is `None` before
    the read lands and for an item nobody recorded, where the view keeps the rule it had before policies.
    `standing(item)` is all that was read, with the item itself in `owned`.
  - `row(id, ..)` draws "Who can edit" with who may write it, said once ("Only you", "You and Ada"), the row growing
    with its words, and the shape of a line until that is known, unseen while the read is a moment old, as every wait
    is. It is a press for its owner and, once a policy governs it, for anyone. `row_titled` is the row under another
    title (harness-view's "Who can start its conversations"), `item::row_saying` the same row with words of the
    view's own and nothing to press, for an item nobody recorded whose program keeps a rule until there is one, and
    `item::about(standing, reader)` what a `Standing` read with `item::standing` says, for a list that reads one per
    row.
  - `sheet(id, chain, ..)` is the sheet over the view, which `close_sheet(cx)` closes. Pressed on the row, it stands
    once what it says was read whole, so it never grows under the hand; the row shows a spinner until then.
    `open_sheet(cx)` opens it for an item with no row to show that: it stands at once, as the shape of what comes. In
    it are the policy's facts, "Under this policy", which leads to that policy's page, where every item under it is
    listed, and for the owner Change policy… and Transfer… An item nobody recorded reads "Anyone (no policy yet)".
  - Change policy… lists the owner's live policies and sends a `LetWrite` of the chosen one's writers, `like` that
    policy, so the item lies under the very one they chose. Transfer… finds an account by name or `#number`
    (`item::find`), then asks once more with a plain confirm that names it.
  - By ear, a refusal is said over what is being read, the confirm of a transfer is said as it comes and its button
    names who takes the item, and once a change landed the row says who may write it now. Transfer… gives the keys to
    the field that asks who.
- `facts` (`Facts`): one policy as its page and the item's sheet say it: its owner, who can edit, owner first, and
  whether it is in use, retired or replaced. Each account and group leads to its page, and a policy that replaced it
  to that one's. A row's title keeps its width and its value wraps beside it, and what follows a name in a sentence
  (`,`, ` and`) stands inside the name's link, whose box is wider than a short name. `facts::parties(policy)` are all
  whom it names, for whoever reads their names.
- `Screens`: the programs whose screens show people, and teams and policies here, as `Screens::here(host)` reads them
  of the roles `identity` and `ownership`. `party` and `policy` make the links, by the ways that each role crate says
  (`identity_role::link`, `ownership_role::link`), and none where no program fills the role.
- `writers(write, owner, reader, names)`: who may write the items on a policy, besides its owner, in words: "Anyone",
  "Only you", "You, Ada and board (group)" to the owner, "Only Maya" to anyone else. `party(party, names)` likewise, a
  program by its screen's title in the reader's language with its address beside it ("Channels (chat)"), since two
  programs may call themselves the same, and by its address alone where it has no title. `policy_name(policy, reader)`: the name its owner gave it, but an owner's
  built-in "Only me" is "Only its owner" to anyone else.
- `holdings(host, owner)`: an owner's policies, every page of them, with the name of each account and group that one
  names and the title of each program, as `Holdings`. `named(host, parties)` reads the names alone.
- `link`: who writes an item, as one step of the caller's bulk (`view::bulk::send`), so that the caller's whole act
  lands or none of it. What a person did is ownership's own `Letting`: `Whole` where they picked who writes ("Only me",
  a list, anyone), `Amended` where they let somebody in or took somebody off, since the whole list would undo what
  someone else changed since it was read. `between(was, now)` says who came and who went between two lists.
  - `let_write(host, item, to)` is one `LetWrite`. ownership puts the item under a policy of its owner's that says
    just that, or makes one named after the item, so nobody looks for one here.
  - `access_step(host, program, key, to)` is the list that the role `access` keeps of the same key, one `SetList`,
    and none while no program fills that role. Its lists name neither groups nor the vote, so they are read into
    ownership's words (`writers`, `access_writers`) and never the other way, and letting a group in is refused while
    they are in force.
  - `narrower` is who both of two lists let write. files-view, forge-view and harness-view narrow who writes through
    it. `step` makes an op of the view's own program a step.

## Repository overview

what a view shows of who may change something, by the ownership role: "Who can edit" on one item (its row, its
policy's facts, and for its owner the sheets that give it another policy or another owner), an entity per item; a
policy's facts, a policy and a party in words; an owner's policies read whole; and the steps that set who writes an
item, beside the access role's list where one is kept
