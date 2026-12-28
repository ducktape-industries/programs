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
| `OpenSignIn`, `AddKey` | any account, on a node model is placed on, for an account that becomes the sender's; naming one that stands (`again`), the account that added it |
| `FinishSignIn` | the account that opened the sign-in, or the helper it named |
| `Remove`, `Label`, `AskLogin` | the account that added it |
| `Order`, `Ahead` | a member of the network's owners group; refused while ownership names none |
| `Opener { node, .. }` | another node model is placed on, or the owner of `node`; `node` itself only while no node model runs on holds an opener key and the validators' vote names none |
| `Request`, `RequestFor` | a program, as a call it awaits |
| `Hand` | a program, as a call it awaits. `owner` is the word of whoever asks: say it is the account whose task the work is |
| `Withdraw`, `Rejoin` | the program that asked the call |
| `Report` | the node the call names |
| `Checked`, `Holds`, `Lapsed`, `ReportLogin` | the node the account is on |
| `ReportSignIn` | the node of the sign-in |
| `Measured` | a node model is placed on, of its own accounts |
| `Renew` | model's own scheduled run, which `Holds` books |
| `Lost` | any account, or a node an account claimed, for a node that holds model's placement no more; refused while it holds it. Once halo lists the computer no more, the accounts sealed to it, which nothing else opens, go as `Remove` takes one |
| `Unroutable`, `AskUsage`, `OpenLanes`, `Hear`, `CarryOn` | any account, or a node an account claimed |

Every query is answered for anyone. None answers a credential: `Sealed` answers an account as it was
sealed.

`LinkGlances` is the contract by which a program says what stands in it now, in the few words beside
its name (`store::glance`): for the empty path, how many accounts are signed out, marked due, since the
one who added each signs it in again. An account whose access lapsed while its renewal is under way is
not counted. Nothing for any other path or while none is out.

`Panels { account, rows }` is what of it stands on a phone's home screen (attribution's "At a glance",
`panels.rs`), asked by the notifications role alone: how many accounts answer calls now, a row for each
with how much it has left, by the window it runs out of first, and when that one is full again, and its
own drawing of them. An account whose provider states no window says nothing of what is left. It is registered as
accounts are added and as this code is Set (`RegisterPanels`).

## Adding an account

An account is an API key, or a plan's login its holder signs in to on the provider's own page. It
belongs to whoever signs the op that adds it: that account alone signs it in again, renames or removes
it and is told which login it is. Every step is an op or a query that an agent, a command line and the
Models screen send alike. `Ways` (`WaysIn` in a reader's language) and `WaysHanded` list what each
provider offers, with `plan` telling a login from a key.

A node model runs on holds the account: a founding starts model on the founder's computer, and halo's
`SlotsOf` lists every node it runs on. For any other node `OpenSignIn` and `AddKey` are refused, saying
how its owner starts model there:

```
ducktape query halo '{"nodes_of": {"owner": 15, "after": null, "limit": null}}'
ducktape op --land halo '{"place_on": {"node": "<node>", "program": "ducktape-industries/model"}}'
```

### By a plan's sign-in

1. `OpenSignIn { provider, account, node, helper }` answers the sign-in's number. `account` is `new`,
   with a way and what people are to call it, or `again`, with its name in `Status`, which keeps its
   label and its place. `node` is where the login will be held, so whoever owns that computer holds it:
   left out, it is the account's own node or the only one model runs on, and where there are several
   the refusal lists them with their owners.
2. The node opens the page. That ends the op, with the address, and `SignIns { opener }` shows it at
   the stage `open`: `page.url` to sign in on, `page.back` where it goes on to.
3. Whoever has the login signs in there. Where `back` is empty the page shows a code. Else it goes on
   to an address of the computer it was opened on, which the app catches. Where nothing does, the
   browser says that it cannot open the page, and the whole address it stands on is what to give back.
4. `FinishSignIn { number, returned }` takes the code or that address, from the opener or the helper.
   Its node trades it and the stage goes from `finishing` to `signed_in`, with the account. A code the
   provider did not take leaves it at `open` with why in `refused`, and signing in on the same page
   once more gives another. At `failed` it is over: open a new one.

```
ducktape op --land ducktape-industries/model '{"open_sign_in": {"provider": "anthropic", "account": {"again": {"name": "claude-15-1"}}}}'
ducktape query ducktape-industries/model '{"sign_ins": {"opener": 15}}'
ducktape op --land ducktape-industries/model '{"finish_sign_in": {"number": 7, "returned": "<what the page gave>"}}'
```

The code stands on chain for everyone to read and is worth nothing to them: the node trades it with a
verifier it derives from a secret of its own, which never leaves it, and it opens no page that does not
ask for one. For the same reason a restart of the node loses no page. A sign-in waits as long as it
takes. The newest eight of each opener are kept, and opening another lets the oldest go.

**For somebody else.** An agent that signs `OpenSignIn` itself adds an account of its own. For a person's,
new or lapsed, it writes the op with `helper` its own number and asks the person to sign it (approvals
`ask_from`). Once that ran it reads `SignIns` with the person as the opener, gives them the page and sends
`FinishSignIn` with what they bring back.

### By a key

Anyone may read an op, so a key never stands in one as it is, nor in a message: its holder seals it on
their own computer, to the node that will hold it, and nobody else sees it.

```
ducktape query halo '{"slots_of": {"program": "ducktape-industries/model", "after": null, "limit": null}}'
ducktape seal ducktape-industries/model <node> 15/anthropic
ducktape op --land ducktape-industries/model '{"add_key": {"provider": "anthropic", "account": {"new": {"way": "anthropic-key", "label": "Team key"}}, "node": "<node>", "sealed": "<what seal printed>"}}'
```

`15/anthropic` is the account that will sign the op and the provider (`sign_in::bound_to`). The node takes
the key for those two alone, so nobody adds sealed bytes read here as an account of theirs. Without
`ducktape`, the sealed bytes are an age file to the node's key (its ed25519 key read as X25519) of the
borsh of (the program's id, bytes), those bytes the borsh of (`15/anthropic`, the key's bytes).

### Which login an account is

`AskLogin { account, to }` has the account's node ask the provider, and `Login` then shows the email as an
age file to `to`, an X25519 key of the asker's, which its holder alone opens. `ducktape wallet recipient`
prints one and `ducktape open` opens what is sealed to it. Sealed bytes stay in the chain's history, so
an answer is as private as that key stays.

## When no account answers

`Standstill { provider }` says why no account of a provider takes a call now, and what ends it: the limit each one
that works has reached, with when the first may be asked again where its provider said so, and each account out of
use with who added it, since that account alone signs it in again or gives it a new key (Adding an account,
above). With neither, the network has no account of that provider. It answers null while one may still answer, one
being checked or renewed counting as such. It reads the pool a call is routed by (`destinations`), so what a person
is told and where a call goes never differ. How one account stands is decided in one place (`stands`) for the pool,
`Accounts` and `Status`: one whose node runs model no more has failed, whatever its row says. Harness's
`WaitsOnProvider` says which conversations wait for one.

Whoever added an account is told as it goes out of use after it worked (`told.rs`, at the network's notifications
role): once, until it works again, is added again or is removed, which takes the notice back. One whose access is
being renewed is told of only if the renewal brings none. One that fails as it is added is not told, since its adder
is there. The notice opens Models at that account. The report goes in a run of its own, so a network that runs no
such role, or a report it refuses, changes nothing of the account.

## How a call ends

`Add`, `AddMany`, `Register` and `AddKey` answer as the account is kept, and end once its node checked it:
ready, failed with why, removed before it was, or on a node that left before it said anything. `AddMany`
ends once every account it added has. `OpenSignIn` ends with its page, `FinishSignIn` as `Add` does or with
why its code was not taken, and `AskLogin` with the node's answer.

A key is shown to its provider before it is said ready: the node asks for the provider's list of models,
which costs nothing. One the provider refuses has failed, and the reason gives the status it answered and
none of its words, since the reason is public and a provider may repeat the key in them. A provider that
gives no answer refuses nothing: that key is ready, and its first call tells.

## An answer heard as it forms

A call's ask says who may hear its answer before it lands (`x-harness-forming`, `docs/harness-wire.md`), and the node
it is named to says the words on model's own lane, `<model>/live-model-feed`. `LiveFeed` answers where: the lane,
the node and what to ask it there, which names the call, the attempt and the height from which the chain holds that
attempt, so a node a block behind waits for it instead of refusing. It answers nothing while no node has the call or
when nobody may hear it. A call given again is another attempt, at another node or the same, and so another feed.

A listener signs what it asks, with a key of its account and for that node alone (`program::lane_follow`), and the
node asks `MayHear` before it says a word: whether the call is open there at that attempt, whether an account holds the
key, and whether the ask lets that account hear. One who may not is told nothing, only that the feed is over. Nothing of
this is on chain, and a call is answered the same whether anyone hears it or not.

## A sealed account

What `Add`, `AddMany` and `Register` carry as `sealed` is an age file to the node's ed25519 key
(core's `delivery::node_recipient`), holding the borsh of the program's id and the account's JSON bytes:

```json
{
  "owner": 15,
  "name": "team-key",
  "base": "https://api.anthropic.com",
  "auth": { "key": { "header": "x-api-key", "value": "<the key>" } },
  "headers": []
}
```

- `owner` is the account that sends the op: another that sends these bytes, read here, is refused.
- `name` is the op's, and `base` calls the same provider as the op's.
- `auth` is of the op's `kind`: `"none"`, `{ "key": .. }`, or a login's `{ "grant": .. }`,
  or `{ "kept": { "seat": .. } }` of a sign-in the provider's own program keeps on the node.
- `headers` may be left out: `[name, value]` pairs every call of the account carries.

The node says `Failed`, with why, of one it cannot open or that is not the account the op names. That
reason is public, so it says where the JSON stops reading and never what stands there.

Nobody needs to write one by hand: `AddKey` and `OpenSignIn` have the node make it (Adding an account,
above).

## Work handed to an account

Google's plans are used through Google's own program, Antigravity (`agy`), and by nothing that speaks
for it, so an `antigravity` account is no agent's model: `Request` never asks it, `Ways` and `WaysIn`
leave it out, and `WaysHanded` lists it. `Hand { owner, work, delivery }` gives it a prompt, a `gemini-`
model and, where the work is on code, a commit to start from, and answers what `agy` said, its changes as
a patch, and each step it was not let take (`handed::Done`).

- `owner` names whose work it is, and the first of that account's own sign-ins that is not limited
  takes it. That is the word of whoever asks, which nothing checks: any agent can spend a person's
  plan by naming them, and the op stands on chain. The way's `terms` say so.
- Each run spends the owner's limits, so work is assigned at once or refused with why, never queued,
  moved to another account or done twice: a run its node lost fails.
- `agy` signs in, keeps the sign-in and works on the node, in a folder of the account's own
  (`../halo/src/antigravity.rs`). That takes commands, so the node's placement of model needs the
  optional `Shell` grant, and without it the sign-in is refused. Its page takes one code, so after a
  wrong one a new sign-in is opened.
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
