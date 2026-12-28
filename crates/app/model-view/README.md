# model-view

Models: the view of the `model` program. It shows the model accounts the network's nodes serve
agents with, as model's `Status` query tells them, and writes them with model's own ops. It keeps
no fact of model's: reading it sends no provider request and changes nothing on chain. Agents read
the same usage and limits in each turn; this view is where a person looks at them.

## What a row shows

One row an account, grouped under its provider in the order model asks them. Every word comes from
`words.rs`, so both layouts say the same, and the desktop's columns have fixed widths so they line
up from row to row. The words are made as `Status` is read and are all the view keeps of an account
(`words::Told`): Status also counts each call and says when it was asked, so it moves with every
call an account answers, and the page draws again only when one of a row's words changed. Every word
wraps inside its own column and never runs over the next: a text is stretched in a column, never a flex
item of a row, whose least width would be its whole line. Under a finger a row's head holds only
its name and menu; Rename is in the menu and **Sign in again** or **Enter a new key** is a full-width
button under the row. In large letters, where they have no room beside each other, the menu goes under the name.

- **Name.** The public display name its registrant gave it (`Register`'s `label`, changed with
  `Label`), or the key it was added under when it has none; with a name, the key follows it.
- **Which login it is.** To the account that added a subscription sign-in, the sign-in email
  (below). To everyone else, who added it, by the name identity holds for that account
  (identity's `Get`, asked once for each registrant), never its number. When the provider names no
  login, the row says only that, never the node's reason.
- **Standing.** One short word with its tone: Ready, Limited, Not reached, Waiting, Signed out (Key
  refused, of an API key) or Not running. To everyone but the account that added it, an account out of
  use also says who can mend it. Not reached is an account whose node could not send its last call (model's
  `Unreached`), with when and why under it; calls still go to it, and the word leaves once its
  provider answers one.
  The word never carries a time, so it fits its column. Under Limited, the limit its provider said
  was hit (model's `Limits`, named as its meter is), then its end, unless a meter's reset already
  says that time. Model's own reasons for a lapsed sign-in (the
  provider's raw answer) are not shown; the row says the provider no longer takes the sign-in.
- **Usage.** Every usage item model holds is a meter with its reset, whatever its provider, then
  when it was read and whether the account was used since. Where model holds no reading the row
  says "Usage unknown" and why; it never draws 0%. Where the last read failed, **Read again** sends
  `AskUsage`, and the row says "Reading it now" as model asks. An item is labelled from its own name as its
  provider gave it: a part that names a length is said as one (5 hours, 7 days), every other part
  as the provider wrote it (`unified · 7d_oi`). The view names no provider and no item, so an item a
  provider starts reporting shows with no change here.
- **Times** are absolute, in the app's time zone. Nothing on the page counts down.

## What a person does here

- **Add an account…** opens the form. The provider (Anthropic, OpenAI, Google, Google Antigravity) is
  picked from a searchable picker (`design::picker`), then that provider's ways (a subscription sign-in, an API
  key) when it has more than one, a name, and the node that holds it, called by whom it belongs to
  (halo's `Node`, then identity's name) and picked the same way where there is more than one. While
  no node is known to run model the form holds none of these: it says it is reading, why it could not
  with a way to try again, or that no node runs Model, with **Open Nodes**. Then come either an API key
  or the provider's sign-in page. The providers and their ways are what model answers to `Ways`
  and, for an account that is handed work and answers no agent's turn, `WaysHanded` (read with the
  nodes that run model), so a provider or a way model adds joins the picker and the
  form with no change here and no app release; this view holds no fact of any provider. A way with a
  `terms` line shows it under the provider, before and after the sign-in page is opened. An account that
  is handed work is held only by a node that lets model run a command (its placement's `Shell` grant), so
  the form offers those nodes alone, and says so where there is none.
- **A link** opens the form somebody needs next (`linked`): `<provider>`, the form that adds an account of
  it; `<provider>/<name>`, for whoever added that account, the sign-in or key that puts it back in use. An
  account that needs neither of its reader opens no form, and its row says how it stands. model's notice of an
  account out of use and the line a conversation shows while no account answers open these.
- On the rows they added a person sees **Rename** (`Label`), **Show email** on a subscription
  sign-in whose email this device does not hold yet (never on one that is handed work, whose node is
  told no email), and on one out of use **Sign in again**, or
  **Enter a new key** for an API key: the same form and the same ops, with the account named as it stands.
- A field left empty as the form is sent (the name, the key, the code) says so where it is, until something
  is typed in it (`accounts::Problem`); what else went wrong stands over the form's buttons.
- One form is open at a time, and closing it (Cancel, Back) frees the rest of the page, whether a node
  has answered or not. A write already sent is not taken back by closing its form. How it ended is said
  on the form that sent it, or on the page once that form is closed, and never on another form. A write a
  row sent with no form (a move, **Read again**) shows on that row while it is on its way, and why it was
  refused after (`OnRow`). Each is counted
  until it ends, so another press puts away only what was said already, never what is still to come;
  where the row is gone by then, the page says it.
- The row's menu holds **Move up** and **Move down** for a member of model's owners group
  (`Ahead`, naming the account it passes, so it says the same whatever moved since the row was
  drawn) and, on a row they added, **Remove…** (`Remove`, which model takes from that account alone),
  which asks before it sends and closes as done where another device removed it already. A **Rename** left as it was sends nothing. model moves an account that
  cannot answer to the end by itself once another takes its calls, so a limited one moved up goes
  back down at the next call.

- Each row is a group named by its account and its place in the order, so **Rename** or **More
  actions** is heard after whose it is. How a write ended, where a moved account stands now, the login
  a press asked for and what a sign-in waits for are told from one place (`unseen.rs`), since each
  shows away from where the person is.

## The sign-in and the key

The view sends model's ops and follows its rows, and holds none of the procedure: that is in model's guide
(`crates/halo-extension-model/chain/README.md`, Adding an account), where an agent and a command line
read the same steps.

- **Continue** sends `OpenSignIn` and keeps the number it answers, in the view's saved state too, so a
  window opened anew goes on where the last one was. From then on `SignIns` says what the form shows:
  waiting for the node, the page, why a code was not taken, or that it is over.
- **Open the sign-in page** opens it one of two ways. When it returns to this computer (a loopback `back`)
  and the host answers `link.catch`, the view asks it to open the page and hand back the address the
  browser returns to; the ask is sent inside the press, which a browser open needs. Otherwise it opens
  the page with `link.visit` and the person pastes what it gave into **Code**. The page's address stands
  under the button and is copied by a press, for whoever signs in in another browser. **Finish**, or the
  address caught, is sent as `FinishSignIn`.
- **Add**, or **Save**, of an API key seals it here (`sign_in::sealed_key`, over `host.random`) and sends
  `AddKey`. A key or a code being typed is in neither the view's saved state nor its store: closing the
  pane loses it, and the rest of the form stays.

## The lane it shares

An answer is heard as it forms on model's `live-model-feed` lane, and views of other programs draw it. This
view is model's word on which of its lanes they may follow (`SHARED_LANES`), so it names that one and
neither of the two above. It follows none itself.

## The sign-in email

Which provider login an account is stays with the node that holds its grant and is told only to
the account that added it. On **Show email** the view draws a one-time X25519 key (`host.random`), sends
`AskLogin` with it and waits for model's `Login` to hold the answer, which it opens with that key. The
view shows it on the row and keeps the emails it was told in this device's secret store
(`store.secret_set` under `logins`, apart per network and account), so the row shows it from then on
without another press. The store holds one list, so an email told is added to
the list as the store has it then, never to what the view happens to hold. It stands on chain only sealed
to that key, is in neither the view's saved state nor the public name, and no other account is shown it.

## What draws

The page is one part. It draws again when a word of a row, the nodes or ways offered, a name it shows,
or the form changed. Each read stands at the node, so a block that moves none of them draws nothing.

## Files

- `lib.rs`: the view's state, the row menu, who added each account and the emails kept on this
  device.
- `accounts.rs`: what is read of the network (`Served`: model's accounts, the nodes that run it with
  each one's owner, the ways it offers, the sign-ins this account opened), and the add form (`Adding`):
  the way and node chosen, the sign-in it follows and the op each press comes to.
- `form.rs`: the one form open (add, rename or remove), each write sent and where its end is said.
- `login.rs`: the ask for a login's name.
- `linked.rs`: what a link to Models names, and the form it opens.
- `words.rs`: every word a row says, from one `AccountStatus`.
- `unseen.rs`: what is told to a person who does not see the page.
- `ui.rs`: both layouts.
