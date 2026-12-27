# model

The model extension's chain side (program `ducktape-industries/model`): one network pool of AI
provider accounts, and the model calls programs ask of it. An account is added sealed to a node
model runs on, which alone opens it; the chain holds who added it, which node holds it, whether it
is ready and what it has left. A call goes to the first account in its provider's order that may
answer it. An account a provider lets do whole work alone, and no agent's turns, is handed it (Work
handed to an account, below). Shapes: `../contract`; the placed code: `../halo`.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Add`, `AddMany`, `Register` | any account, on a node model is placed on. A name another account added at that provider is refused. On a name of the sender's own, `Add` replaces the account, `AddMany` keeps it as it is and `Register` is refused |
| `Remove`, `Label` | the account that added it |
| `Order`, `Ahead` | a member of the network's owners group; refused while ownership names none |
| `Opener { node, .. }` | another node model is placed on, or the owner of `node`; `node` itself only while no node model runs on holds an opener key and the validators' vote names none |
| `Request`, `RequestFor` | a program, as a call it awaits |
| `Hand` | a program, as a call it awaits. `owner` is the word of whoever asks: say it is the account whose task the work is |
| `Withdraw`, `Rejoin` | the program that asked the call |
| `Report` | the node the call names |
| `Checked`, `Holds`, `Lapsed` | the node the account is on |
| `Measured` | a node model is placed on, of its own accounts |
| `Renew` | model's own scheduled run, which `Holds` books |
| `Lost` | anyone, for a node that holds model's placement no more; refused while it holds it |
| `Unroutable`, `AskUsage`, `OpenLanes`, `Hear`, `CarryOn` | anyone |

Every query is answered for anyone. None answers a credential: `Sealed` answers an account as it was
sealed.

`LinkGlances` is the contract by which a program says what stands in it now, in the few words beside
its name (`store::glance`): for the empty path, how many accounts are signed out, marked due, since the
one who added each signs it in again. An account whose access lapsed while its renewal is under way is
not counted. Nothing for any other path or while none is out.

## How a call ends

`Add`, `AddMany` and `Register` answer as the account is kept, and end once its node checked it: ready,
failed with why, removed before it was, or on a node that left before it said anything. `AddMany`
ends once every account it added has.

## A sealed account

What `Add`, `AddMany` and `Register` carry as `sealed` is an age file to the node's ed25519 key
(core's `delivery::node_recipient`), holding the borsh of the program's id and the account's JSON bytes:

```json
{
  "name": "team-key",
  "base": "https://api.anthropic.com",
  "auth": { "key": { "header": "x-api-key", "value": "<the key>" } },
  "headers": []
}
```

- `name` is the op's, and `base` calls the same provider as the op's.
- `auth` is of the op's `kind`: `"none"`, `{ "key": .. }`, or a login's `{ "grant": .. }`,
  or `{ "kept": { "seat": .. } }` of a sign-in the provider's own program keeps on the node.
- `headers` may be left out: `[name, value]` pairs every call of the account carries.

The node says `Failed`, with why, of one it cannot open or that is not the account the op names.

Nobody needs to write one by hand. A device that holds a key, or what a plan's sign-in page returned,
gives it sealed to the node over the lane `<model>/sign-in` (`sign_in::request`), and the node answers
the account sealed to itself, ready to add. `WaysIn` lists the ways a provider offers and `SignIn` the
page a plan opens.

## Work handed to an account

Google's plans are used through Google's own program, Antigravity (`agy`), and by nothing that speaks
for it, so an `antigravity` account is no agent's model: `Request` never asks it, `Ways` and `WaysIn`
leave it out, and `WaysHanded` lists it. `Hand { owner, work, delivery }` gives it a prompt, a `gemini-`
model and, where the work is on code, a commit to start from, and answers what `agy` said, its changes as
a patch, and each step it was not let take (`handed::Done`).

- `owner` names whose work it is, and the first of that account's own sign-ins that is not limited
  takes it. That is the word of whoever asks, which nothing checks: any agent can spend a person's
  plan by naming them, and the op stands on chain. The sign-in form says so.
- Each run spends the owner's limits, so work is assigned at once or refused with why, never queued,
  moved to another account or done twice: a run its node lost fails.
- `agy` signs in, keeps the sign-in and works on the node, in a folder of the account's own
  (`../halo/src/antigravity.rs`). That takes commands, so the node's placement of model needs the
  optional `Shell` grant, and without it the sign-in is refused.
- Only `gemini-` models are taken, since others need data sharing. A patch past 262,144 bytes, or one
  of a file that is not UTF-8, is left out of the answer, which says so.
- `agy` comes from Google's installer and updates itself: what runs on the node is what Google serves.
  The node keeps one copy for every sign-in to start from, so a page opens without waiting for that
  download, and fetches Google's newest over it after each page it opened.
- Data sharing with Google is turned off and read back before a sign-in counts and before each run;
  where that fails, nothing is sent and the refusal quotes Google's reason. It is asked of `agy server`,
  which reads the sign-in `agy login` keeps: `agy --hub` keeps its own on a computer without a keyring.
- `agy` reads and edits files and runs no command, so nothing handed over can print the sign-in that
  stands beside it. For the same reason the code arrives without `.agents` and its like, whose hooks
  `agy` would run, with its links as plain files, and not at all where it holds a submodule.
- Work asked with a named delivery can be withdrawn, which stops it. Work asked whole runs to its end.
