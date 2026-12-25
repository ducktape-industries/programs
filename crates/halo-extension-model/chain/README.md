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
| `Withdraw`, `Rejoin` | the program that asked the call |
| `Answer`, `Events`, `End`, `Limited`, `Refused`, `Report` | the node the call names |
| `Account`, `Checked`, `Holds`, `Lapsed` | the node the account is on |
| `Usage`, `Measured` | a node model is placed on, of its own accounts |
| `Renew` | model's own scheduled run, which `Holds` books |
| `Lost` | anyone, for a node that holds model's placement no more; refused while it holds it |
| `Unroutable`, `AskUsage`, `OpenLanes`, `Hear`, `Migrate`, `CarryOn` | anyone |
| `Expire`, `Renews` | anyone; they change nothing |
| `Serving`, `SetOwners` | no one: refused |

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
- `auth` is of the op's `kind`: `"none"`, `{ "key": .. }`, or a login's `{ "grant": .. }`.
- `headers` may be left out: `[name, value]` pairs every call of the account carries.

The node says `Failed`, with why, of one it cannot open or that is not the account the op names.

Nobody needs to write one by hand. A device that holds a key, or what a plan's sign-in page returned,
gives it sealed to the node over the lane `<model>/sign-in` (`sign_in::request`), and the node answers
the account sealed to itself, ready to add. `WaysIn` lists the ways a provider offers and `SignIn` the
page a plan opens.
