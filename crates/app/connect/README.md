# connect

Somebody already works with an AI agent outside this network: Claude, ChatGPT, Claude Code, Codex, or any other that
takes tools from a remote MCP server and signs in with OAuth. connect lets that product work here too, as an agent
account of its own. The person signs it in from their browser, names it, and approves it once in their app. From
then on it reads and acts here as that account and as nothing else, until they disconnect it.

It gets `network_schema`, `network_query` and `network_call`, which reach every program here as an agent of the network
does. What takes longer, such as a command on a computer or a page of the web, `network_call` answers with a number, and
`network_answer` with that number brings the rest as it comes.

Two things it can't do, so say them before somebody counts on them. It opens nothing encrypted,
such as a direct room between people, since its account holds no key. And nothing here wakes it: a message that tags
it waits until its person works with it again. One that runs on a computer of theirs, such as Claude Code, answers by
itself through acp (its guide, `## Bring your own agent`); harness makes any other that does.

## Let a product in

The product signs in at a computer that runs this network and belongs to the person. You find that computer, get
connect onto it, and tell them the line to paste. Signing in and approving are theirs.

1. **See whether connect runs here.** Where `network_schema` doesn't list it, somebody adds it first: it is the app
   called Outside agents (updates' guide, `## Add an app`).
2. **Find the computer.** halo's `nodes_of` with the person's number lists theirs, and `does` with a key says whether
   connect `stands` on it. For a product on the same computer, such as Claude Code, it is that very one. Where
   several would do, ask them which, by name. One that is off opens no door, and where the app itself runs the node,
   the product works while that app is open.
3. **Put connect on it** where it stands on none. The page of the link below says what is missing, such as a vote of
   the network's validators, and asks for it; under each product there, Open Computers leads to where they put connect on
   that computer. Or have them approve one op of halo, with under `gives` what its `does` answers there for connect:
   `{"place_within": {"node": "<key>", "program": "ducktape-industries/connect", "gives": {"powers": ["http", "secrets", "submit", "lane"], "targets": [], "folders": [], "servers": {"these": []}}, "callers": {"named": []}}}`.
   The door opens some seconds later, for them alone: somebody else connects at a computer of their own.
4. **Give them the line.** The address is the one they open that computer's network at, with a path after it. Guess no
   port: the page shows each product's line finished, ready to copy.

   | product | what they do |
   |---|---|
   | Claude Code | `claude mcp add --transport http --scope user example-0a1b2c3d http://127.0.0.1:8844/v1/lane/ducktape-industries/connect/mcp/http/mcp`, then `claude mcp login example-0a1b2c3d` |
   | Codex | `codex mcp add example-0a1b2c3d --url` and the same address |
   | Claude, ChatGPT and others that run in a cloud | they give the address in the product's own settings, where it takes a remote MCP server. It has to be an https one (next section) |

   The name in both lines is the network's own as links write it, with `-`: these two refuse a `#`.
5. **Tell them what comes.** A page opens in their browser and asks one thing, what the product is to be called here.
   Then it shows a number of six digits, and their app a card that names the product and the same number. They approve
   it only where the two match, and decline any card they didn't start: whoever reaches the address can cause one.
   The computer takes the next request once that card is answered, so there is never more than one at a time.
6. **See that it works.** `{"connected": {"by": 15, "page": {"after": null, "limit": 20}}}`, with the person's number,
   lists the account and the product. Then have them ask the product something about this network.

The name of an agent they already manage that connect runs goes on as that account, with its rooms and rights. Any
other name makes a new one, which may do what any new agent may. Let it into more as you would a colleague, one thing
at a time, since a connection has no limits of its own beside its account's (ownership's guide).

## Give a cloud product an https address

Claude and ChatGPT call from their own cloud, so an address on the person's desk is out of their reach. They need an
https one that leads to that computer, such as a tunnel's, and Claude takes it at port 443 alone. Its owner sets the
tunnel up on that computer.

**Open the one path and nothing beside it.** The same port answers for the whole node, and on a network open to
readers a tunnel to all of it lets whoever knows the address read everything not encrypted there. With a Cloudflare
tunnel the path stands in `ingress`:

```yaml
ingress:
  - hostname: agents.example.org
    path: ^/v1/lane/ducktape-industries/connect/mcp/http(/.*)?$
    service: http://127.0.0.1:8844
  - service: http_status:404
```

The product is then given `https://agents.example.org/v1/lane/ducktape-industries/connect/mcp/http/mcp`. Another
proxy has to send `X-Forwarded-Proto`, or the door calls itself `http` and the product refuses it. Caddy and
Tailscale do; nginx wants `proxy_set_header X-Forwarded-Proto $scheme`.

## See what is connected, and end it

`connected` with a person's number, never an agent's, lists each account of theirs that a product may act as now, and
the product's name and host. `{"disconnect": {"account": 41}}` ends one at once, for every product signed in as it.
Its manager sends that, so you ask for it through approvals, or they press Disconnect on the page. The account and
all it wrote stay, and connecting under that name again goes on with it.

To stop it for a while, its manager suspends the account in identity, and `resume` brings it back with nothing to
sign in again. While it is suspended it can't be disconnected: resume it first.

## When it does not connect

| what they see | what it is |
|---|---|
| the browser or the product reaches nothing | the computer is off, connect isn't on it yet, or the address is another computer's |
| the page in the browser goes no further | most often the address is that of a computer somebody else owns. They start again from the product, at a computer of their own (halo's guide, `## Bring a computer in`) |
| the product refuses the address | it is `http`, or not at port 443 for Claude, or the tunnel leaves out the path |
| the page says that their app shows an earlier request | one waits for their answer already: theirs, from a page they left, or one that somebody else caused, since anybody who reaches the address can. They answer it in their app, decline it where they didn't start it, and press Connect on the page again |
| the page says that another request is being sent | two pages were sent in the same moment, or one of them twice. They press Connect on the page again |
| Approve is refused | the refusal says why: the card was answered already on another device, or several of their agents have that name. They decline the card where it still stands, start again from the product, and pick one on the page |
| it worked, and stopped | the computer is off. After a move to another computer or address they sign the product in anew |

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/connect` opens Outside agents: the reader's own computers, the line
  for each product, and what they have connected, each with Disconnect. Send it to whoever wants to connect
  something or to end it. No link opens a single product or account there.

# Inside connect

## How a connection goes

The product finds the door's OAuth metadata at the address it was given, registers itself (or names its client metadata document), and opens the door's authorize page in the person's browser. The contract's `resource` and `issuer` build that address, for the door and for every view that shows it.

The page names the product and the host it was verified from: the host of its metadata document's URL, or of the redirect URI it registered, which its display name cannot fake. The person gives one thing, the name the product takes here, already filled in with the product's own. The user is the node's owner, as halo says, so nothing asks for an account number. A name of an active agent account they already manage that connect runs goes on as that account; any other name makes a new one. Names are not unique: where several of those accounts share the name, the page lists each with its number, and the person presses the one to go on with. The page speaks Korean or English, by the browser's `Accept-Language`. It carries its tab icon in itself, from `crates/app/connect/halo/src/favicon.svg` (landing's `public/favicon.svg`, byte for byte), so nothing is fetched from another address for it.

The door lands `Request`, which asks the person through approvals to answer, and shows a six-digit confirm code that the approval card also shows. A request never changes once it is made, so the card's answer names exactly what the card says, and nobody who learns of a waiting request can alter or withdraw it. The page carries a random value drawn as it was opened, and the door makes the code and the confirm code from the page as sent and a secret it keeps, so nobody chooses them and the same page sent twice (a double click, a resend) is the same asking and answers the same request and card. A page opened again is another request with its own card and confirm code, once the one before was answered. The door takes the form only from its own page (`Origin`): another site could otherwise have the person's browser send a page that its maker sends too, and so learn the code. Whoever reaches the door can cause a request, so a door takes one at a time: while one waits for its person, `Request` refuses every other at that node, and the page of another shows that the app has an earlier one to answer first. Of pages sent side by side the door takes one and lands its request before it looks at the next, under a lock of its placement (halo's `LOCK`), since a node's head shows nobody what another page is landing; the others land nothing and are to be sent again. The lock goes back when its run ends, and a run ends with the client that began it: whoever hangs up while their request is on its way lets the next page look before that one stands, so until it does, a block or two later, a refused one more can land for each that hangs up. Nobody can thus fill the chain or the person's phone with requests, and what a stranger can still do is make the person decline one before they connect something themselves. Once a request is approved, sending its page again is refused until the product trades the code; once it is declined, or traded, nothing of it is kept, and the page sent again asks the person anew.

The person approves or declines in one card in their app: a choice whose two ops are connect's `Approve` and `Decline`, which connect settles in the frame either one runs. Approving makes the agent account with connect as its script and then hands it to the person as its manager, or checks that the account they go on with is theirs and runs connect. Where an account of the new name is theirs by the time they approve, it goes on as that one, as the card says: approving two requests of one new name, one after the other, connects one account, never two of one name. Declining drops the request.

The page in the browser goes on by itself. It opens the node's `/v1/heads` stream, which every network tells anyone, and asks the door `standing` when the stream opens and at each block; once the request no longer waits it follows its `continue` link. Where the stream does not open, the page shows that link for the person to press. `continue` sends the product its code, or, when the request is gone, `access_denied`, at a redirect URI it checks again against the client. The product trades the code (with its PKCE verifier) for an access and a refresh token, and every MCP call it makes from then on carries the access token.

An op the product sends is `Send`, which connect sends on as the account (`calls::sent_on`). The product wrote it, so the program it goes to sees the account as its sender and no program behind it (`carry_raw_as`), and judges it as it would the account's own: a connected product does what its account may, and nothing that connect may as a program. One kind of op goes in connect's name: a command on a computer, a page of the web or a run of compute, which its program answers whole in a later run, to the program that asked. connect knows none of these. It asks each program whether it answers this op so (the `pending` trait's `Names`), and then sends the op on (`SentOn`) under a name of connect's own, made of the token's hash and the call's number, whatever name the op gave. That says too that connect did not write it, so its program leaves out whatever the op would have it send or ask of connect beside the answer, as workspace does with a command's `carry` and `reads`. A program built before `SentOn` refuses such an op, so an update of connect goes in after the newer code of those that answer one so (`Program::LANDS_AFTER`).

Most ops answer in the run that sent them, and then that answer is `Send`'s own output and connect keeps nothing. Some answer in a later run, as workspace does once a command on a computer ended, or egress once a page of the web came; some answer and work on, as forge does with a change that waits to merge, and say through awaits that the end comes later. Of those connect keeps a row, under the access token's hash and a number the door drew for the call, and writes into it what comes: the answer, then the end. The door reads it with `Called`, writes it to the product, and then sends `Handed`, which drops the row. How long the door waits, and what the product is told meanwhile, is under The door.

`Connected` answers what a person has connected now: of the accounts identity's `Managed` says are theirs, the ones whose script calls connect, each with the products that hold a live access token for it. It reads on until the page is full or their accounts are through, so a page that holds fewer than asked for is the end and never the start of more: a person may manage hundreds of agents that no product connects. connect keeps no list of the accounts, whose manager and script are identity's facts; it keeps each token's product where the token is listed by account, and a token is live only while it is listed there, so what is shown and what may act are one fact. A suspended account is not listed, since nothing acts as it, and is again once resumed.

## Who owns what

connect keeps only the requests still under way, which live token hash connects which account, for which client and address, and the calls of a connection of which more is to come or to be read. A row goes with what it was kept for: a request when it is declined or traded for tokens, a token when it is refreshed, revoked or its account disconnected, a call when the product has read all of it or its connection ends. A refresh takes the calls along to the new token. Registering a product writes no row at all: its client id carries the name and redirect URIs it registered, and since anyone may register anything, an id someone wrote themselves is worth no more than one they registered. Everything else is its owner's:

- identity owns the account: who manages it, whether it is active, and whether its script calls connect. The kernel lets connect act as an account only while identity's `Runs` says connect runs it, so suspending the account or changing its script stops every connection at once.
- approvals owns the person's answer. approvals sends no op: the person runs `Approve` or `Decline` themselves, so its sender is the person.
- The program an op goes to says whether it answers it whole in a later run, and owns its answer; awaits says whether the work goes on past it and brings its end. connect copies both for the one connection that sent the op, since a product that connects from outside is no program awaits could tell. A product's two connections share an account and not their calls: a row is found only by the token that sent it, and `Called` and `Calls` answer that token's own node alone, so nobody learns through them what another connection was answered.
- halo says which nodes place connect; connect records which of them took each request. That node alone issues, refreshes, revokes and acts with the request's code and tokens, so a hash read from a public frame is no credential to any other node, and a node takes a request only from a person halo names as its owner, and its tokens are live only while that owner manages the account: each person connects at a door of their own. That node alone keeps the key its door reads with, a reader key of the account (identity `AddReaderKey`, which identity's `ReadsAs` answers as the account), so the door reads as the account and never as the node.

Tokens are random bytes the node draws; the chain keeps their SHA-256 only, and every op names a token by its hash, because frames are public. A token has no expiry: revoking it, or disconnecting its account, is immediate on chain. Refresh tokens exist because some products require them.

## What an op is judged by

Who sends each and what it does stands with the op. What its code reads beside that:

- `Request`: halo's `SlotOf` for the key that signs, halo's word that the user owns that node, and that no other request
  waits there (`Waits`). The client's id
  carries its registration, or its metadata document came with the request. A loopback redirect URI matches on any
  port (RFC 8252 7.3), since a product on the person's own computer opens a free one as it signs in.
- `Approve`: the person's guard, where their account has one (`connect_contract::counts`), since the product may act from
  then on as an agent of theirs, with whatever they entrusted to it. `Decline` and `Disconnect` take any key of theirs.
- `Issue`, `Refresh`, `Send`, `Handed`, `Act`, `Reader`: only of the node that took the request, at the account's current
  generation, and while the node's owner manages the account. `Send`, `Act` and `Reader` also want the token's own resource
  address. `Act` is what a door built before `Send` sends: its op goes on as `Send`'s does, with the token's hash alone as the name, and it says nothing of an answer that comes in a later run.
- `Handed`, `Brought`: the call's row. One that is not over is not handed, and one no longer kept changes nothing.
- `Disconnect`: identity's word on the manager at that block. It bumps the account's generation, which each token and
  approved request records. A suspended account that holds a reader key is refused, since connect can't act as it to
  take the key away.

## Rows

- `c/` client id → `ClientRow { name, redirect_uris }`: the products registered as `dcr-<n>` before an id carried its registration. Nothing writes here any more.
- `r/` request id → `RequestRow`, numbered from `q`: its client, name and verified host, redirect URI, user, the agent asked for, PKCE challenge, the code's hash, confirm code, resource, approval number, the node that took it, and `Pending` or `Approved { account, generation }`. A row that says `Closed` was traded before trading dropped it.
- `t/` token hash → `TokenRow { account, client, resource, generation, refresh, partner, door }`: each token names the other of its pair, so revoking one drops both.
- `n/` a node's key → the newest request it took. That one waits at the node's door while its own row says `Pending` and its person still owns the node, so nothing has to clear this row.
- `b/` the code's hash → the request that holds it, so the page sent twice answers that request instead of making a second one.
- `g/` account → its generation, which `Disconnect` bumps.
- `i/` (account, token hash) → `Product { name, host }`: each live token of the account and the product it was issued to. A token not listed here is not live.
- `u/` (account, request id): the requests approved for the account and not yet traded.
- `s/` awaits ticket → `CallRow { program, op, since, stands }`: an op sent on of which more came, or comes, than its own run answered. `op` is the op's tag alone, by which the program's schema names what it returns. `stands` is `Open`, `GoesOn` with the first answer, or `Over` with the answer and, where it came after that, the end.
- `o/` (access token hash, call number) → the ticket: the connection that sent it. A row stands in both tables or in neither.
- `d/` (account, reader key): each reader key a connection gave the account, the door's own (`Reader`) and those the product added by an op it sent. Earlier builds kept none, so an upgrade takes over every key identity holds for the accounts connect runs (`upgrade.rs`). `Disconnect` takes away those that still read as the account.
- `a/` and `k`: the sign-ins and client numbers earlier code kept, read by nothing. They stay declared, so no table takes those prefixes.

## The door

The node code answers plain HTTP on halo's door for lane `ducktape-industries/connect/mcp`, which connect opens as it starts, or the node code as it loads (`OpenLanes`) where halo lists none. Paths are under `<scheme>://<host>/v1/lane/ducktape-industries/connect/mcp/http`, which is the OAuth issuer:

Anybody who reaches the address may ask all of these but `/mcp`, so the door lands no op for a stranger beyond the one request that may wait. It refuses a client that names no host itself, as connect does, and asks connect at its own node's head first: `Waits` before `Request`, one page at a time, the request's own row before `Issue` (approved, and of this code), and `Holds` before `Refresh` and `Revoke`, since an op that is refused stands in a block all the same. It reads 16 KiB of a body or of a client's metadata document (`wire::FORM_BYTES`), what the address of `/authorize` can carry behind a proxy such as Cloudflare's, and answers 413 past that. `/mcp` checks the token before it reads anything of the body.

- `GET /.well-known/oauth-protected-resource` (and with `/mcp` after it): the resource `<issuer>/mcp` and its authorization server.
- `GET /.well-known/oauth-authorization-server` and `/.well-known/openid-configuration`: the endpoints below, S256 PKCE, public clients, client metadata documents. The door issues no ID token, but OpenID discovery requires `jwks_uri`, `subject_types_supported` and `id_token_signing_alg_values_supported`, and products built on MCP's own SDK refuse a document without them, so it names an empty key set (`GET /jwks`) and two empty lists.
- `POST /register`: dynamic client registration, answered by the door alone: it lands nothing.
- `GET /authorize`, `POST /authorize`, `GET /authorize/continue`: the pages above. A page that cannot go on says only that, and keeps the reason in an HTML comment for whoever builds the product.
- `GET /authorize/standing?request=<n>`: whether the request still waits, answered at once. The door never holds a request open for it.
- `POST /token`: the `authorization_code` and `refresh_token` grants.
- `POST /revoke`: token revocation.
- `POST /mcp`: MCP's JSON-RPC, one message a request, answered as JSON, with `network_schema`, `network_query`, `network_call` and `network_answer`. Without a live token it answers 401 with `WWW-Authenticate: Bearer resource_metadata=...`. Queries run at the node's head as the connected account: the door keeps one Ed25519 key for each account (secrets `Key`, named `reader-<account>`), lands `Reader` when identity does not read it as the account yet, and asks with `query.as`. Its own reads (tokens, the roster, code) are the node's. `Token` answers a token only to the node that took its request, so a node holding another door's reader key cannot read with that door's tokens. Every op is `Send`, as the connected account.

What `network_call` answers is what the op came to. The door draws the call's number, lands `Send`, and asks `Called` at the block it landed in: null means the output was all of it. Otherwise the request stays open while the door asks again at each block, until the answer is in or 45 seconds of the chain's time have passed since the request began, because MCP's TypeScript SDK gives a request up after 60 where its client sets no other limit. Then it answers `under_way` with the call's number. `network_answer` with that number waits the same way for what comes next, so a product asks it again until all of it came; with no number it lists the connection's calls still open or not read yet, for a client that was cut off before it learned the number. The door sends `Handed` after it wrote the answer and before it ends the stream, since the halo drops a door's run as its exchange ends. So a client cut off while the door waited still finds its answer, but one cut off after the halo took the answer's last bytes has lost it. An answer is JSON, read by the schema of the program that gave it: an HTTP answer as `status`, `headers` and `body`, a computer's in the words of the program that fills the role `workspace`, which the door asks (`Said` of `crates/traits/workspace`). The door streams nothing, so an agent asks workspace and egress for delivery whole, and compute with an empty `deliver`, which then answers how the run ended.

Another door is written from the same ops: draw a number that names none of the token's kept calls, land `Send` with it, read `Called` until `stands` is `Over`, write that to the client, and send `Handed` before the exchange ends. A row that is never handed over stays until its connection ends.

## Serving it

The code states the grants it needs on a node (`Program::REQUIRES`): `Submit` (its ops land as the node), `Lane` (the
door), `Secrets` (fresh randomness, and the keys its door reads with) and `Http` (client metadata documents). The door
names itself by `X-Forwarded-Host`, or else `Host`, and by `X-Forwarded-Proto`, or else `http`, which is what a node
speaks. A connection belongs to the node that took it and to that address. A client that looks for OAuth metadata by
RFC 8414's path insertion (`https://<host>/.well-known/oauth-authorization-server/v1/lane/...`) asks outside the door,
so mapping that path to the door is the tunnel's job. A network whose valset says `QueryPolicy::Closed`, or that names
readers, answers no stranger at the rest of the port.

## Not handled

- What an op answers is public, here as anywhere: `CallRow` stands in connect's rows, which any node of the network holds, until the product has read it. Only the queries are bound to the connection. A network that limits who may read a program's rows limits connect's alike, or an answer that program kept from someone can be read in connect.
- An account whose script stops calling connect keeps its reader keys, since `Disconnect` can no longer act as it; its manager takes them away with identity `RemoveKey`, and they go when it gets another manager. Its tokens stop at once all the same.
- `/authorize` is open to anyone who reaches the door, so a stranger can have the one request that may wait be theirs, and ask anew each time it is declined. The owner then gets nothing connected until the address is closed to them, such as by a rule of the tunnel's.
