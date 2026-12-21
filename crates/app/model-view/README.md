# model-view

Models: the view of the `model` program. It shows the model accounts the network's nodes serve
agents with, as model's `Status` query tells them, and writes them with model's own ops. It keeps
no fact of model's: reading it sends no provider request and changes nothing on chain. Agents read
the same usage and limits in each turn; this view is where a person looks at them.

## What a row shows

One row an account, grouped under its provider in the order model asks them. Every word comes
from `words.rs`, so both layouts say the same, and the desktop's columns have fixed widths so
they line up from row to row. Every word wraps inside its own column and never runs over the next:
a text is stretched in a column, never a flex item of a row, whose least width would be its whole
line. Under a finger a row's head holds only its name and menu; Rename is in the menu and **Sign
in again** is a full-width button under the row.

- **Name.** The public display name its registrant gave it (`Register`'s `label`, changed with
  `Label`), or the key it was added under when it has none; with a name, the key follows it.
- **Which login it is.** To the account that added a subscription sign-in, the sign-in email
  (below). To everyone else, who added it, by the name identity holds for that account
  (identity's `Get`, asked once for each registrant), never its number. When the provider names no
  login, the row says only that, never the node's reason.
- **Standing.** One short word with its tone: Ready, Limited, Waiting, Signed out or Not running.
  The word never carries a time, so it fits its column. Under Limited, the limit its provider said
  was hit (model's `Limits`, named as its meter is), then its end, unless a meter's reset already
  says that time. Model's own reasons for a lapsed sign-in (the
  provider's raw answer) are not shown; the row says the provider no longer takes the sign-in.
- **Usage.** Every usage item model holds is a meter with its reset, whatever its provider, then
  when it was read and whether the account was used since. Where model holds no reading the row
  says "Usage unknown" and why; it never draws 0%. An item is labelled from its own name as its
  provider gave it: a part that names a length is said as one (5 hours, 7 days), every other part
  as the provider wrote it (`unified · 7d_oi`). The view names no provider and no item, so an item a
  provider starts reporting shows with no change here.
- **Times** are absolute, in the app's time zone. Nothing on the page counts down.

## What a person does here

- **Add an account…** opens the form. The provider (Anthropic, OpenAI, Google) is picked from a
  searchable picker (`design::picker`), then that provider's ways (a subscription sign-in, an API
  key) when it has more than one, a name, and the node that holds it, picked the same way and
  called by whom it belongs to (halo's `Node`, then identity's name). Then come either an API key
  or the provider's sign-in page and the code it shows. The providers and their ways are one table,
  `Kind` in `accounts.rs`, so a new kind joins the picker with no change to the form. The app seals
  the credential for the chosen node (`op.model_seal`); the view sends `Register`. A Google AI
  Ultra plan sign-in also says, as Google's terms ask, that its requests follow Google's Unpaid
  Services terms.
- On the rows they added a person sees **Rename** (`Label`), **Show email** on a subscription
  sign-in whose email this device does not hold yet, and **Sign in again** on a lapsed one, which
  sends `Add`, replacing that login and keeping its name.
- The row's menu holds **Move up** and **Move down** for a member of model's owners group
  (`Order`) and **Remove…** (`Remove`), which asks before it sends.

## The sign-in email

Which provider login an account is stays with the node that holds its grant and is told only to
the account that added it. On **Show email** the view draws a one-time X25519 key
(`host.random`), has the device's key sign `(node, registration, reply key)` under
`model-login/v1` (`key.sign`, which needs the person's press), and sends the ask to that node on
the lane `<the name model runs as>/login` (`lane.call`). The node checks the signature against
identity, checks the signer is the registrant, reads the provider's own answer and seals it to
the one-time key. The view shows it on the row and keeps the emails it was told in this device's
secret store (`store.secret_set` under `logins`, apart per network and account), so the row
shows it from then on without another press. It is never written to chain, to the view's saved
state or to the public name, and no other account is shown it. Because the lane is named after
the view's own program, this view rides `model`. A founding lists the lane (`model/login`) and
grants model's placed code the lane capability (`crates/sdk/founding`, `halo_lanes` and
`HALO_GRANTS`); a network already running opens the lane by its validators' vote.

## Files

- `lib.rs`: the view's state, what each press does, who added each account and the emails kept
  on this device.
- `accounts.rs`: the read of model's accounts and nodes (with each node's owner), the providers
  and their ways (`Kind`), and the add form's steps.
- `login.rs`: the ask for a login's name.
- `words.rs`: every word a row says, from one `AccountStatus`.
- `ui.rs`: both layouts.
