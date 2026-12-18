# model-view

Models: the view of the `model` program. It shows the model accounts the network's nodes serve
agents with, as model's `Status` query tells them, and writes them with model's own ops. It keeps
no fact of its own: reading it sends no provider request and changes nothing on chain.

## What a row shows

One row an account, grouped under its provider in the order model asks them.

- **Name.** The public display name its registrant gave it (`Register`'s `label`, changed with
  `Label`), or the key it was added under when it has none. Everyone on the network sees it, so
  the form asks to leave the login's address out.
- **Who added it** and the first bytes of the node that holds it.
- **Standing.** Ready, limited until a time (or limited with no end told), waiting for its node,
  sign-in lapsed, or refused by its node, with the reason model recorded.
- **Usage.** Each account-wide window model holds as a meter with its reset, each narrower window
  as a line, then where the reading came from (a call's reply or a direct ask), when, and whether
  the account was used since. Where model holds no reading the row says "Usage unknown" and why;
  it never draws 0%. Claude's windows carry their length in the provider's own names (5 hours,
  7 days); ChatGPT's are Primary and Secondary because model holds no length for them.
- **Times** are absolute, in the app's time zone. Nothing on the page counts down.

## What a person does here

- **Add an account…** opens the form: its kind, a name, the node that holds it, then either an
  API key or the provider's sign-in page and the code it shows. The app seals the credential for
  the chosen node (`op.model_seal`); the view sends `Register`.
- **Sign in again** shows on a lapsed sign-in to the account that added it and sends `Add`, which
  replaces that login and keeps its name.
- The row's menu holds the rest: **Rename…** (`Label`), **Show sign-in email**, **Move up** and
  **Move down** for a member of model's owners group (`Order`), and **Remove…** (`Remove`), which
  asks before it sends.

## The sign-in email

Which provider login an account is stays with the node that holds its grant and is told only to
the account that added it. The view draws a one-time X25519 key (`host.random`), has the device's
key sign `(node, registration, reply key)` under `model-login/v1` (`key.sign`), and sends the ask
to that node on the lane `<the name model runs as>/login` (`lane.call`). The node checks the
signature against identity, checks the signer is the registrant, reads the provider's own answer
and seals it to the one-time key. The view shows it on the row and keeps it in memory only: it is
not written to chain, to the view's saved state or to the public name. Because the lane is named
after the view's own program, this view rides `model`. A founding lists the lane (`model/login`)
and grants model's placed code the lane capability (`crates/sdk/founding`, `halo_lanes` and
`HALO_GRANTS`); a network already running opens the lane by its validators' vote.

## Files

- `lib.rs`: the view's state and what each press does.
- `accounts.rs`: the read of model's accounts and nodes, and the add form's steps.
- `login.rs`: the ask for a login's name.
- `words.rs`: every word a row says, from one `AccountStatus`.
- `ui.rs`: both layouts.
