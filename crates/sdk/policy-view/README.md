# policy-view

What a view shows of the `ownership` program's policies, written once for every
view that links it (settings-view's Policies pane; chat-view's, files-view's, forge-view's
and harness-view's "Who can edit" rows; members-view's policy pages). It links
`ownership`, `identity`, `forge`, the `messaging` and `resource` traits, `store`, `view` and `ducklink`; its writes are the item sheets' `Relink` and `Transfer`, and `link`'s
`Create`, `Relink`, `AmendItem` and access `Set` and `Amend`, which it returns as steps of the
caller's one `op.bulk`.

- `KINDS`: every kind of owned item (`chat.channel`, `chat.message`,
  `forge.repo`, `forge.settings`, `forge.change`, `forge.review`,
  `harness.agent-conversation`, `egress.service`, `email.address`, `files.path`,
  `profile.say`), the program that
  keeps it, what a person calls it, and the table and shape of its key there;
  `PROGRAMS`, the programs that keep them, each once; `kind(name)`. A test holds
  `KINDS` to the kinds the programs' owned tables claim (each
  `Map<_, Owned<T>>`'s `kind()`), and another reads a key each program makes for
  every one of them.
- `called` (inside the crate): what an item under a policy is called. A path, a
  repository, a change, a service and an address say it in their key ("/shared/rota",
  "core #12"); a room's name is asked of its program (the `resource` trait's `Describe`), a message's
  author and first line of the program that keeps what is said (the `messaging` trait's
  `Message`), an agent's name of identity, each once for a page of items. A room its program
  does not know is "A room that is gone" and a message without a row "A message that is gone". One it
  refuses as `unauthorized` is kept from this reader alone, so its row reads "A
  message you can't read" and the others stand; any other refusal is the list's.
  An item of a program no kind names shows its key's text, or its bytes.
  An item's program is known by the id the network runs it under (`Session::runs_as`),
  which `PolicyPage` follows for itself.
- `writers(write, owner, reader, names)`: who may write the items on a policy,
  besides its owner, in words: "Anyone", "Only you", "You, Ada and board (group)" to
  the owner, "Only Maya" to anyone else. `party(party, names)` and `scope(scope, names)`
  ("Everything", "Everything in Chat", "Chat messages") use the running view's title
  in the reader's language. A program with no screen can go by what it keeps
  ("External services"). An owner or writer keeps its address beside the title:
  two programs may call themselves the same thing. Without a title or a name for
  what it keeps, only the address identifies it. `policy_name(policy, reader)`: the name its owner gave it,
  but an owner's built-in "Only me" is "Only its owner" to anyone else.
- `holdings(host, owner)`: one owner's side read whole (every page of
  `Policies` and `Defaults`, `Open`, `OnlyMe`, and the name of each account
  and group and the title of each program a policy names), as `Holdings`, whose `default_of(scope)` is the
  owner's own choice there and `inherited(scope)` what the guard falls back to
  without one (a kind's program, then everything, then the owner's "Only me",
  `None` until ownership makes it). `with_scopes(host, owner)` also reads the titles
  for Settings' default choices, including those set outside the known kinds.
  These are defaults for future items, including the first one of each kind.
- `items(host, policy)`: how many items are on a policy, as `Items`. ownership
  keeps no count, so this counts one page of `Linked` and says "20+ items" past
  it; a screen asks it once, when a sheet that needs the number opens, never for
  a list.
- `item` (with `Item`, `Label`, `Standing`, `Held`): "Who can edit"
  on one item a view keeps. An item is an entity: its reads, its open sheet, a
  person looked up in it and the write sent from it are its own, so no answer
  is told of another item, and it reads again by itself when ownership changes.
  Its `Label` is the name everyone gives it or, where it has none ("this message"),
  words said in the reader's language; a policy made for it is kept under one name,
  which everyone who opens the policy reads.
  The view keeps a `Held` for each row it shows. `hold(item, reader, cx)`, from
  the input that names the item and never while drawing, reads the item's
  `Record` and `Effective` policy (and the names of the accounts and groups they
  name) when it is another item or reader than the one held; `let_go(cx)` holds
  none. An item left while its relink or transfer is still out is kept until it
  is shown again, and says a refusal then: on its row, or in the open sheet.
  `owns(item)` is whether the reader acts for its owner: is the account or the
  program that owns it, or is in the group that does. `admits(item)` is whether
  they may change it: its owner may, and of anyone else ownership's `Admits`
  answers, so a writer it knows and this crate does not is never refused here.
  It is `None` before the read lands and for an item with no record, where the
  view keeps the rule it had before policies; `standing(item)` is all that was
  read.
  `row(id, ..)` draws "Who can edit" with who
  may write it, said once ("Only you", "You and Ada"), the row growing with its
  words, and the shape of a line until that is known, unseen while the read is a
  moment old, as every wait is. It is a
  press for its owner and, once a policy governs it, for anyone.
  `sheet(id, chain, ..)` is the sheet over the view, which `close_sheet(cx)`
  closes. Pressed on the row, it stands once its page was read whole, so it never
  grows under the hand; the row shows a spinner until then. `open_sheet(cx)` opens it
  for an item with no row to show that: it stands at once, as the shape of what comes. In it
  are the governing policy's `page`, then for the owner Change
  policy… (`Relink`, among their live policies) and Transfer… (an account found
  by name or `#number`, then a plain confirm that names it). An item with no
  record reads "Anyone (no policy yet)". `item::find` is that lookup.
  `row_titled` is the row under another title (harness-view's "Who can
  start its conversations"), `item::row_saying` the same row with words of the
  view's own and nothing to press, for an item with no record whose program
  keeps a rule until there is one, and `item::about(standing, reader)` what a
  `Standing` read with `item::standing` says, for a list that reads one per row.
  By ear, a refusal is said over what is being read, the confirm of a transfer is said as it
  comes and its button names who takes the item, and once a relink or a transfer landed the row
  says who may write it now. Transfer… gives the keys to the field that asks who.
- `page` (`PolicyPage`): one policy read for a page of its own, in Members and
  in every item's sheet, an entity that reads for as long as it is kept and
  again when ownership changes. `PolicyPage::open(shows, cx)` reads the policy
  `Shows` names: `Policy` by its number (Members), or `Effective` for an item
  (the sheet), so a relink or a switch moves the sheet's page with the item. It
  reads identity's name for each account and ownership's `Group` name for each
  group the policy names, and the policies whose items it governs: itself and
  each of its owner's policies whose `switched_to` leads to it (switch keeps
  `Linked` at the old policy and needs both to share an owner, so the owner's
  `Policies` say it), none once it is switched away. It pages `Linked` of each
  of them in turn as Show more asks (a `Paged`, at the program's own page size).
  `page::render(page, id, chain, opened, ..)` draws its owner, its name, who can
  edit (each account or group a link to its Members page,
  `duck://<chain>/identity/<n>` or `.../identity/group/<id>`), whether it is in
  use, retired or replaced (a link to `.../identity/policy/<id>`), and the items
  under it, each by what `called` says it is and its kind's words (its program's
  id where no kind names it), one from a switched policy marked with it. An item is a link to
  where its program shows it (`Called::way`: a path in Files, a repository or a change in Forge, a
  room, a message where it was said, an agent), and does not press where nothing shows it: a
  service, an address, a room or a message that is gone, a message kept from the reader. A press runs `opened`
  first, with which a sheet closes, since the item may open in the view under it; a
  switched policy's page says its items follow the one it was switched to.
  `PolicyPage::is_whole` says when all it opens with is read or refused, and `title()` is the
  policy's name once that is known. A policy
  a program names in its own settings (an egress route) links no item, and the empty
  list says so. A row's title keeps its width and its value wraps beside it, and what
  follows a name in a sentence (`,`, ` and`) stands inside the name's link, whose box
  is wider than a short name.
- `link`: who writes an item, set to what a person picked ("Only me", a list,
  anyone). `link::link(host, item, owner, write, first)` returns the steps that
  relink it to one of its owner's live policies whose writers are exactly `write`
  (`link::same`): the `Relink` alone, or `Create` under the item's label and a
  `Relink` whose policy is filled from that `Create`, which runs as step `first`
  of the caller's bulk. It sends nothing: the caller sends its whole act through
  `view::bulk::send`, so the act lands whole or not at all. `link::access_step` is
  access's own list as a step, while programs' `Roles` still binds the access
  role, and none once it's unbound. A person let in or taken off is another act: sent as the
  whole list it would undo what someone else changed since the list was read, so a caller holds
  what was done as a `link::Act`: `Pick` for who may write picked whole, or `Change` for who comes
  and who goes (`Change::between` the parties a form opened with and the ones it holds), whose
  steps are one ownership `AmendItem` and access's `Amend`. `link::step` makes any program's op a
  step.
  All of it speaks ownership's `Writers` and `Party`, which name groups and the vote: access's
  lists name neither, so they are read into ownership's words (`link::writers`, `access_writers`)
  and never the other way, and letting a group in is refused while they are in force.
  `link::narrower` is who both of two lists let write. files-view, forge-view and harness-view
  narrow who writes through it.

## Repository overview

what a view shows of the ownership role's policies, once for every view: each kind of
owned item and what a person calls it (held to the kinds the programs' owned tables
claim by a test), a policy, a party and a default's scope in words, and one owner's
policies, open policy and defaults read whole (`holdings`), with `items` counting the
items on one policy up to a page of them, `item`: "Who can edit" on one item (its row, its policy's
page, and for its owner the Relink and Transfer sheets), an entity per item, and `page`:
one policy's page, each person and group in it a link to Members
