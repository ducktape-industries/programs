# model

The model extension's chain side (program `ducktape-industries/model`): one network pool of AI
provider accounts, and the model calls programs ask of it. An account is added sealed to a node
model runs on, which alone opens it; the chain holds who added it, which node holds it, whether it
is ready and what it has left. A call goes to the first account in its provider's order that may
answer it. Shapes: `../contract`; the placed code: `../halo`.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Add`, `AddMany`, `Register` | any account, on a node model is placed on. A name another account added at that provider is refused. On a name of the sender's own, `Add` replaces the account, `AddMany` keeps it as it is and `Register` is refused |
| `Remove`, `Label` | the account that added it |
| `Order`, `Ahead` | a member of the network's owners group; refused while ownership names none |
| `Opener { node, .. }` | another node model is placed on, or the owner of `node`; `node` itself only while no node model runs on holds an opener key and the validators' vote names none |
| `Request`, `RequestFor` | a program, as a call it awaits |
| `Hand` | nobody: it is always refused, and only its shape is left, for a harness built while model still handed work to a provider's own program |
| `Withdraw`, `Rejoin` | the program that asked the call |
| `Report` | the node the call names |
| `Checked`, `Holds`, `Lapsed` | the node the account is on |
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

An account is an API key, or a plan's login its holder signs in to on the provider's own page. It belongs to
whoever signs the op that adds it: that account alone signs it in again, renames or removes it and is told
which login it is. A person adds one on the Models screen, and any other client does it by the same steps:

1. Choose a way, a node and a name. `WaysIn` lists what each provider offers, with `plan` telling a login from
   a key. The node is one model is placed on, and the name one no account of that provider has, such as
   `claude-15-1`. An account that is signed in again keeps its name.
2. For a key, have its holder type it. For a plan, draw 32 random bytes three times and write each in base64url
   without padding: the verifier, the state and the nonce. Ask `SignIn` with them, `challenge` being the SHA-256
   of the verifier's text in the same base64url, and have the holder sign in on the page it answers. Where
   `back` is empty, that page shows a code to paste. Else it sends the browser to `back` on this computer, and
   the whole address it arrives at is what came back.
3. Hand the key, or what came back, to the node (below). It answers the account, sealed to itself.
4. Send `Register` with the `base`, `kind` and `sealed` it answered and a label everyone reads, or `Add` where
   an account is signed in again. Its end says whether the account is ready.

The key, the code and the verifier go to that node alone and never stand on chain. The sealed account does.

The ops `OpenSignIn`, `FinishSignIn`, `ReportSignIn`, `AddKey`, `AskLogin` and `ReportLogin` and the queries
`SignIns` and `Login`, which once did this on chain, are refused. Their shapes stay, so that what names them can
still be read.

### Handing a node the key or the code

The halo lane is `<model>/sign-in`, `<model>` being the id model runs as. The client opens a stream to the node,
writes its ask, ends its side and reads the answer to its end. All of it is borsh: a number is little-endian, and
`text` and `bytes` begin with their length as a u32.

- The ask is `bytes file`, an age file to the node as an account's is (A sealed account, below), which holds
  `text <model>, bytes given`.
- `given` is for a key the byte 0 and `u64 owner, text provider, text way, text name, text key`. For a plan it is
  the byte 1 and `u64 owner, text provider, text way, text name, text returned, text state, text verifier, text
  nonce` and 32 bytes no node reads.
- `owner` is the number of the account that will send the op. The node seals the account for it alone, so nobody
  else can add those bytes. `returned` is the code or the address that came back.
- The answer is the byte 0 and `text base, byte kind, bytes sealed`, `kind` being 1 for a key and 2 for a login, or
  the byte 1 and `text why`. The node trades a code at the provider itself, and a provider takes a code once: a
  sign-in that failed there starts again at its page.

A client can check itself against these. The verifier `dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk` has the
challenge `E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM`. Account 15 gives the key `sk-example` by the way
`openai-key` of `openai`, to be named `openai-key-15-1`. Where model runs as `ducktape-industries/model`, what goes
into the age file is, in hex:

`190000006475636b746170652d696e64757374726965732f6d6f64656c42000000000f00000000000000060000006f70656e61690a0000006f70656e61692d6b65790f0000006f70656e61692d6b65792d31352d310a000000736b2d6578616d706c65`

### Which login an account is

The account that added one asks its node which login it is, over the halo lane `<model>/login`, in the same way. The
ask is `text provider, text name, option u64 number, 32 bytes to, bytes key, bytes signature`: `number` is the
account's `registration` in `Status`, and `to` an X25519 public key made for this ask.

- `signature` is by `key`, a signing key of the asker's account, under `ducktape/view-sign/v1` over `text <model>,
  text "model-login/v1", bytes message`, the message being `bytes node, text provider, text name, option u64
  number, 32 bytes to`.
- The answer is the byte 0 and `bytes wrapped, 24 bytes nonce, bytes body`, the byte 1 and `text why` where the
  provider names no login, or the byte 2 and `text why` where the ask is refused.
- `wrapped` is a random key and `body` the login's email under it, both as a room sealed before MLS has them
  (conversations' guide, Every form). There `model-login/named/v1` is the wrap's channel and the body's message
  id, the asker's account is the wrap's epoch and the body's author, the body's channel is `text provider, text
  name, option u64 number` in hex, and its epoch is 0.

### For somebody else

Whoever adds an account signs in or types its key themselves. An agent asked to add one, or to put one back
in use, answers with a link and never asks for a key or a code:

- `duck://<network>/@ducktape-industries/model/anthropic` opens Models at the form that adds an account of
  that provider. `WaysIn` lists the providers.
- `duck://<network>/@ducktape-industries/model/anthropic/Work` opens the form that puts the account `Work`
  back in use, for whoever added it. `Status` says who that is.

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

`Add`, `AddMany` and `Register` answer as the account is kept, and end once its node checked it: ready,
failed with why, removed before it was, or on a node that left before it said anything. `AddMany`
ends once every account it added has.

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

What `Add`, `AddMany` and `Register` carry as `sealed` is an age v1 file to one X25519 recipient, the node's
ed25519 key in its Montgomery form. It holds in borsh `text <model>, bytes json`, the id model runs as and the
account:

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
- `auth` is of the op's `kind`: `"none"`, `{ "key": .. }`, or a login's `{ "grant": .. }`.
- `headers` may be left out: `[name, value]` pairs every call of the account carries.

The node says `Failed`, with why, of one it cannot open or that is not the account the op names. That
reason is public, so it says where the JSON stops reading and never what stands there.

Nobody needs to write one by hand: a node makes it of the key or the code it is handed (Adding an account,
above).
