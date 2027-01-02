# model-view

AI accounts is a tab of Agents. The view still runs as part of `model`: it shows the accounts the network's nodes serve
agents with, as model's `Status` query tells them, and writes them with model's own ops. It keeps
no fact of model's: reading it sends no provider request and changes nothing on chain. Agents read
the same usage and limits in each turn; this view is where a person looks at them.

Agents opens this view in a frame that flows with its page. A direct link to the program still opens the
same form in a pane of its own, with a link to **AI accounts** where harness holds the agents seat, its running view lists the tab and it frames this provider. This
is a press, not navigation on the person's behalf. Neither screen sends a credential through Agents.

## What is shown, and in which order

A person opens this page to see whether agents have an account to run on, and when the next one is back. Three
choices narrow it to that (`sifted.rs`). They are this reader's look at the accounts and write nothing.

- **A tab for each standing** there is one of, with how many accounts stand so, and **All**. A press shows
  those alone. A tab that is picked stays when its last account leaves it, over a line that says so and shows
  every account again. Where all accounts stand alike there are no tabs.
- **The order**, inside each provider, since only accounts of one provider stand in for each other: the order
  calls use (**Order of use**), **Most left first** or **Next reset first**. How much is left is told by
  the item an account runs out of first, as model counts it for `InShort` too
  (`model_contract::usage::left`). An account nobody read comes after those that are known, never as 0%
  used, and one out of use comes last.
- **Who added them**, once two people did. The tabs count the accounts of whoever is picked, so a tab's number
  is what a press on it shows.

The two buttons say what is on, so nobody takes the accounts a choice hides for gone, and the view keeps the
choices with its saved state. A row whose press is still answered stays in sight whatever is picked. A link to an
account that is not shown, and an account just added, put the choice of standing and adder away.

The heading and the picture count all the accounts, whichever are shown below. With several, the heading
says how many are ready and when the next one will be back. With one, it says how much is left and when
it refills. Each column shows one account in order of use, grouped by provider. The level is the share left;
a dash means it was not measured, and while none of them was, there is no picture, since columns with nothing in
them read as a page still loading. A limited account names the day it returns, one out of use has a warning.

## What moves

- **An account at work** says how many answers are on the way and shows the faces of whoever they are for (model's
  `UnderWay`, read by `at_work.rs`). A light goes over the words while there is one, and the number turns as calls
  begin and end. The faces stand in the order of their accounts' numbers, so a call that comes or goes
  does not reorder those that stay. On a narrow column the faces overlap more rather than run into the next.
  Each row's mark and each column's level are parts of their own (`cx.part`).
  A change of count alone moves just the mark. A different set of faces or the start or end of work also
  redraws that account's level. Learning a name for the first time is a separate change: the shared
  account reader redraws the view when identity answers. No calls are followed while the page is hidden.

- **An account that comes to stand another way** has its standing lit once in its new tone, and a row that gets
  another place slides there.
- **Time** moves some words with nothing written: a limit ends, an item is reset. No answer of model's changes by
  that, so the view follows the network's time while it is drawn, and once that is past the soonest such moment
  (`words::turns_at`) it reads the accounts again.

## What a row shows

One row an account, grouped under its provider. The person who added the account, its name and the
menu lead the row. On a phone the menu sits beside the percentage, with its tap target reaching
into the margin. If they do not fit in large type, the menu wraps below. The number beside the
name is its position in the order calls use. The bar runs from the name to the right edge of the
row, whether or not there is a menu. The line below the bar keeps room for a face even while the
account is idle. For a pointer the page stops growing at
`ui::WIDEST`. The words are made as `Status` is read and are all the view keeps of an account
(`words::Told`). Status also counts each call, but the view need not draw again for a new count alone.

- **Name.** The public display name its registrant gave it (`Join`'s `label`, changed with
  `Label`), or the key it was added under when it has none; with a name, the key follows it.
- **Which login it is.** To the account that added a subscription sign-in, the sign-in email
  (below). To everyone else, who added it, by the name identity holds for that account
  (identity's `Get`, asked once for each registrant), never its number. When the provider names no
  login, the row says only that, never the node's reason.
- **Standing.** One short word in its tone (`words::Stand`): Ready, Limited, Not reached, Waiting, Signed out (Key
  refused, of an API key) or Not running. To everyone but the account that added it, an account out of
  use says who can mend it. Not reached is an account whose node could not send its last call (model's
  `Unreached`), with when and why under it; calls still go to it, and the word leaves once its
  provider answers one.
  Under Limited the row names the limit its provider said was hit. It says when the account returns
  unless a limit in the row already gives that reset time. Model's own reasons for a lapsed sign-in (the
  provider's raw answer) are not shown; the row says the provider no longer takes the sign-in.
- **Usage.** The bar and the percentage show what remains in the most used account-wide period
  still standing (`model_contract::usage::fullest`). The other limits have their own numbers and
  reset times below. A period that reset since the reading says so instead of giving an old number.
  A signed-out account has no live bar. Where model holds no reading the row says why instead of
  showing zero. Where the last read failed, **Read again** sends
  `AskUsage`, and the row says "Reading it now" as model asks. An item is labelled from its own name as its
  provider gave it: a part that names a length is said as one (5 hours, 7 days), with what it holds for
  where the name goes on (`seven_day_fable`: 7 days, Fable), every other part
  as the provider wrote it (`unified · 1d`). The view names no provider and no item, so an item a
  provider starts reporting shows with no change here.
- **Times** are absolute, in the app's time zone, and say their year only where the day alone could be another
  year's. Nothing on the page counts down.

## What a person does here

- **Add an account…** opens the form. The provider (Anthropic, OpenAI, Google) is
  picked from a searchable picker (`design::picker`), then that provider's ways (a subscription sign-in, an API
  key) when it has more than one, a name, and the node that holds it, called by whom it belongs to
  (halo's `Node`, then identity's name) and picked the same way where there is more than one. While
  no node is known to run model the form holds none of these: it says it is reading, why it could not
  with a way to try again, or that no node runs Model, with **Open Computers**. Then come either an API key
  or the provider's sign-in page. The providers and their ways are what model answers to `WaysToAdd`
  (read with the nodes that run model), so a provider or a way model adds joins the picker and the
  form with no change here and no app release; this view holds no fact of any provider. A way may ask for more
  than the key, as Azure's does for the name of its owner's resource: the form has a field for each blank it
  names, and the node makes the account's address of them. What
  the person gives is made into an account by the chosen node (see The sign-in below); the view
  sends `Join`, which names the provider. A way with a `terms` line shows it under the provider, before and after the
  sign-in page is opened.
- **A link** opens the form somebody needs next (`linked`): `<provider>`, the form that adds an account of
  it; `<provider>/<name>`, for whoever added that account, the sign-in or key that puts it back in use. An
  account that needs neither of its reader opens no form, and its row says how it stands. A provider no node
  offers, or an account there is none of, opens no form either, and the page says so. model's notice of an
  account out of use and the line a conversation shows while no account answers open these.
- On the rows they added a person sees, on one out of use, **Sign in again**, or
  **Enter a new key** for an API key, which sends `Join` with no
  label, replacing the login and keeping its name. Its menu holds **Rename…** (`Label`) and, on a subscription
  sign-in whose email this device does not hold yet, **Show email**.
- A field left empty as the form is sent (the name, the key, the code) says so where it is, until something
  is typed in it (`accounts::Problem`); what else went wrong stands over the form's buttons.
- One form is open at a time, and it holds what it asks for: closing it (Cancel, Back) ends that,
  whether its node answers or not, and the rest of the page is free. A write already sent is not taken
  back by closing its form. How it ended is said on the form that sent it, or on the page once that
  form is closed, and never on another form. A write a row sent with no form (a move, **Read again**)
  shows on that row until the page has read what came of it, and why it was refused after (`OnRow`).
  Each is counted until then, so another press puts away only what was said already, never what is
  still to come; where the row is gone by then, the page says it.
- The row's menu also holds **Move up** and **Move down** for a member of model's owners group
  (`Ahead`, naming the account it passes, so it says the same whatever moved since the row was
  drawn), offered only while the accounts stand in the order calls use and passing the neighbour that is shown,
  so a move does what the eye sees, and, on a row they added, **Remove…** (`Remove`, which model takes from that account alone),
  which asks before it sends and closes as done where another device removed it already. A **Rename** left as it was sends nothing. model moves an account that
  cannot answer to the end by itself once another takes its calls, so a limited one moved up goes
  back down at the next call.

- Each row is a group named by its account and its place in the order, so **Sign in again** or **More
  actions** is heard after whose it is. How a write ended, where a moved account stands now, the login
  a press asked for and what a sign-in waits for are told from one place (`unseen.rs`), since each
  shows away from where the person is.

## The sign-in

A subscription sign-in is the OAuth code flow with a proof key, run from this view. On
**Continue** the view draws 128 bytes (`host.random`), the verifier and the state among them. It asks
model's `SignIn` with the verifier's challenge and the state, which answers the page to open and where
it returns, and shows
**Open the sign-in page**. Pressed, that page opens one of two ways. When it returns to this
computer (a loopback `back`) and the host answers `link.catch`, the view asks it to open the page
and hand back the address the browser returns to; the ask is sent inside the press, which a
browser open needs. Otherwise (Claude's page shows a code, or an app that predates `link.catch`)
it opens the page with `link.visit` and the person pastes the code into **Code**. The page's
address stands under the button and is copied by a press, for whoever signs in in another browser.

What came back, or an API key, is then made into an account by the node that will hold it: the view
seals `(the name model runs as, Given)` to that node's key (model's `sign_in::request`) and
calls the lane `<the name model runs as>/sign-in` on it (`lane.call`). The node's model halo opens
it, reads the code from what came back and checks its state, trades it at the plan's token URL
itself, checks the grant, and answers the account
sealed to its own key with its base and kind, or why it failed. The view sends that as `Join`
(with no label on a sign-in again). The verifier and the code never reach the chain, and the app knows
nothing of any provider. A key or a code being typed is a secret, so it is in neither the view's
saved state nor its store: closing the pane loses it, and the rest of the form stays.

## The lane it shares

An answer is heard as it forms on model's `live-model-feed` lane, and views of other programs draw it. This
view is model's word on which of its lanes they may follow (`SHARED_LANES`), so it names that one and
neither of the others. The page follows none itself, and the notifier follows `talk` (below).

## What it tells for the person's agents

What a person says to an agent in their own conversation nobody on the network reads (model's guide, Words that stay the person's). While
the app is open, this view's notifier (`notifier.rs`) keeps `OwnRounds` standing and does each round's part on this device
(`talks.rs`): it opens what the round asks and tells it to the computer that answers. That one has the words from then on, answers
the later rounds by them and encrypts the answers, so the app may be closed. The view has no key itself. The program the words
were said in opens them, asked on the device (`encryption_role::decrypt`), and that program says that it may
(chat-view's `RoomAnswers`).

- Nothing goes by time. A round is taken up as the chain names its attempt, and a step that no node answered is done again once
  one does, so a connection that broke off costs no round. The computer says nothing back: the chain does (`is_told`), and until
  then the round is told again at each block.
- What the person says while a round is under way (`Asks::Said`) is told at once beside it, since the next round holds it and the app
  may be closed by then. Where this device never can, the round goes on and the next one says so.
- A computer that can't be reached is waited for (its lane is refused with `wrong_state`): a person's own may be off for days, and no other answers in its
  place. At each block it is asked for the attempt's feed, which is a few bytes, and it is told the words once it is there. The
  conversation says meanwhile which computer it waits for (conversations-view).
- Where this device lacks a key that another one of the person's has, it tells nothing and looks again at each block: the other can
  tell the round meanwhile. It knows by encrypting a text of no words for the conversation and opening it, since the device that
  hands on the newest key hands on every older one with it. What does not open then was said under a key this device went on
  without, as one that was set up while the person's others were lost or off: only one of those could still bring it, and nobody
  waits for that. It is told to be gone, and the agent reads that it could not be decrypted.
- A step that never can be done ends the round (`Talk::CannotTell`), so that the person reads that the answer failed and can ask again.
- Every open app tells the same round, and the computer takes whichever is first.
- What it opened of a conversation stays in memory until the next round it tells, which asks most of it again. Nothing of it is
  written down.

## The sign-in email

Which provider login an account is stays with the node that holds its grant and is told only to
the account that added it. On **Show email** the view draws a one-time X25519 key
(`host.random`), has the device's key sign `(node, registration, reply key)` under
`model-login/v1` (`key.sign`, which needs the person's press), and sends the ask to that node on
the lane `<the name model runs as>/login` (`lane.call`). The node checks the signature against
identity, checks the signer is the registrant, reads the provider's own answer and seals it to
the one-time key. The view shows it on the row and keeps the emails it was told in this device's
secret store (`store.secret_set` under `logins`, apart per network and account), so the row
shows it from then on without another press. The store holds one list, so an email told is added to
the list as the store has it then, never to what the view happens to hold. It is never written to chain, to the view's saved
state or to the public name, and no other account is shown it. Because the lane is named after
the view's own program, this view rides `model`. model opens both lanes (`<model>/login`,
`<model>/sign-in`) itself as it is founded, added or upgraded, and its code states the lane grant its
placed code needs (`Program::REQUIRES`); a node that places model sends model's `OpenLanes` as it
loads for the ones halo does not list yet.

## What draws

The page is one part but for the marks and levels above. It draws again when a word of a row, the nodes or
ways offered, a name it shows, what is picked or the form changed. Each read stands at the node, so a block
that moves none of them draws nothing, and a call that begins or ends changes only the parts that show the work.

## Files

- `lib.rs`: the view's state, what each menu offers, who added each account and the emails kept on this
  device.
- `accounts.rs`: what is read of the network (`Served`: model's accounts, the nodes that run it with
  each one's owner, the ways it offers), and the add form (`Adding`): the way and node chosen, the
  sign-in begun and the account made on the node's sign-in lane.
- `sifted.rs`: what is picked of the accounts and in which order they stand.
- `at_work.rs`: which accounts answer calls now, and for whom.
- `form.rs`: the one form open (add, rename or remove), each write sent and where its end is said.
- `login.rs`: the ask for a login's name.
- `notifier.rs`, `talks.rs`: the rounds of the person's own talks with agents, told while the app is open.
- `linked.rs`: what a link to AI accounts names, and the form it opens.
- `words.rs`: every word a row says, from one `AccountStatus`, and the values it is sorted by.
- `unseen.rs`: what is told to a person who does not see the page.
- `ui.rs`: the page and the forms, in both layouts; `ui/controls.rs` the tabs, the choices and every menu,
  `ui/rows.rs` the accounts and `ui/tanks.rs` the picture above them.
