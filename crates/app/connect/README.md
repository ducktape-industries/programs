# connect

How an outside AI agent product works on a ducktape network as an agent account of its own. Claude, ChatGPT and any other product that takes outside tools as a remote MCP server with OAuth connect the same way: the person names it on a page the product opens, approves it once in their app, and from then on the product acts as that account and as nothing else.

## Letting a product in

Whoever sets this up for a person does the first step and tells them the second, since the product signs in from the person's own browser.

1. connect runs on a node of the person's own. halo's `SlotsOf` says where it runs; where it runs on none of theirs, the node's owner sends halo `PlaceOn` with that node and `ducktape-industries/connect`, and the door opens some seconds later. A person may own several nodes: take the one on the computer the product runs on, or the one whose address they open this network at. halo's `Machine` says what a node's computer offers, and one it answers null for never came up, so nothing placed there opens a door. Where more than one is left, ask the person which computer it is.
2. The person adds the door's address in their product: the address they open this network's node at, which no program here knows, followed by `/v1/lane/ducktape-industries/connect/mcp/http/mcp`. On the node's own computer that is an `http://127.0.0.1:<port>` address. In Claude Code it is `claude mcp add --transport http --scope user <a name> <address>` and then `claude mcp login <a name>`; in Codex, `codex mcp add <a name> --url <address>`. A product that calls from its own cloud needs an https address (Serving it, below). The Outside agents page of the app shows the finished line, address and port filled in: an agent sends the person there for it, or has them take the port from the address they open this network at, and guesses none.
3. Their browser opens a page that asks what to call the product here, and then their app shows a card to approve. From then on it works here as an account they manage, until they disconnect it.

## How a connection goes

A person adds their node's MCP address to their agent product: `http://127.0.0.1:<port>/v1/lane/ducktape-industries/connect/mcp/http/mcp` for a product on the same computer, such as Claude Code or Codex, or `https://pond.example.org/v1/lane/ducktape-industries/connect/mcp/http/mcp` for one that calls from its own cloud, such as Claude or ChatGPT. The contract's `resource` and `issuer` build that address, for the door and for every view that shows it. The product finds the door's OAuth metadata there, registers itself (or names its client metadata document), and opens the door's authorize page in the person's browser.

The page names the product and the host it was verified from: the host of its metadata document's URL, or of the redirect URI it registered, which its display name cannot fake. The person gives one thing, the name the product takes here, already filled in with the product's own. The user is the node's owner, as halo says, so nothing asks for an account number. A name of an active agent account they already manage that connect runs goes on as that account; any other name makes a new one. Names are not unique: where several of those accounts share the name, the page lists each with its number, and the person presses the one to go on with. The page speaks Korean or English, by the browser's `Accept-Language`.

The door lands `Request`, which asks the person through approvals to answer, and shows a six-digit confirm code that the approval card also shows. A request never changes once it is made, so the card's answer names exactly what the card says, and nobody who learns of a waiting request can alter or withdraw it. The page carries a random value drawn as it was opened, and the door makes the code and the confirm code from the page as sent and a secret it keeps, so nobody chooses them and the same page sent twice (a double click, a resend) is the same asking and answers the same request and card. A page opened again is another request with its own card and confirm code. The door takes the form only from its own page (`Origin`): another site could otherwise have the person's browser send a page that its maker sends too, and so learn the code. Once a request is approved, sending its page again is refused until the product trades the code; once it is declined, or traded, nothing of it is kept, and the page sent again asks the person anew.

The person approves or declines in one card in their app: a choice whose two ops are connect's `Approve` and `Decline`, which connect settles in the frame either one runs. Approving makes the agent account with connect as its script and then hands it to the person as its manager, or checks that the account they go on with is theirs and runs connect. Where an account of the new name is theirs by the time they approve, it goes on as that one, as the card says: a page opened twice is two requests, and approving both connects one account, never two of one name. Declining drops the request.

The page in the browser goes on by itself. It opens the node's `/v1/heads` stream, which every network tells anyone, and asks the door `standing` when the stream opens and at each block; once the request no longer waits it follows its `continue` link. Where the stream does not open, the page shows that link for the person to press. `continue` sends the product its code, or, when the request is gone, `access_denied`, at a redirect URI it checks again against the client. The product trades the code (with its PKCE verifier) for an access and a refresh token, and every MCP call it makes from then on carries the access token.

An op the product sends is `Send`, which connect sends on as the account. Most ops answer in the run that sent them, and then that answer is `Send`'s own output and connect keeps nothing. Some answer in a later run, as workspace does once a command on a computer ended, or egress once a page of the web came; some answer and work on, as forge does with a change that waits to merge, and say through awaits that the end comes later. Of those connect keeps a row, under the access token's hash and a number the door drew for the call, and writes into it what comes: the answer, then the end. The door reads it with `Called`, writes it to the product, and then sends `Handed`, which drops the row. How long the door waits, and what the product is told meanwhile, is under The door.

`Connected` answers what a person has connected now: of the accounts identity's `Managed` says are theirs, the ones whose script calls connect, each with the products that hold a live access token for it. It reads on until the page is full or their accounts are through, so a page that holds fewer than asked for is the end and never the start of more: a person may manage hundreds of agents that no product connects. connect keeps no list of the accounts, whose manager and script are identity's facts; it keeps each token's product where the token is listed by account, and a token is live only while it is listed there, so what is shown and what may act are one fact. A suspended account is not listed, since nothing acts as it, and is again once resumed. The person disconnects an account with `Disconnect` whenever they like.

## Who owns what

connect keeps only the requests still under way, which live token hash connects which account, for which client and address, and the calls of a connection of which more is to come or to be read. A row goes with what it was kept for: a request when it is declined or traded for tokens, a token when it is refreshed, revoked or its account disconnected, a call when the product has read all of it or its connection ends. A refresh takes the calls along to the new token. Registering a product writes no row at all: its client id carries the name and redirect URIs it registered, and since anyone may register anything, an id someone wrote themselves is worth no more than one they registered. Everything else is its owner's:

- identity owns the account: who manages it, whether it is active, and whether its script calls connect. The kernel lets connect act as an account only while identity's `Runs` says connect runs it, so suspending the account or changing its script stops every connection at once.
- approvals owns the person's answer. approvals sends no op: the person runs `Approve` or `Decline` themselves, so its sender is the person.
- The program an op went to owns its answer, and awaits says whether the work goes on past it and brings its end. connect copies both for the one connection that sent the op, since a product that connects from outside is no program awaits could tell. A product's two connections share an account and not their calls: a row is found only by the token that sent it, and `Called` and `Calls` answer that token's own node alone, so nobody learns through them what another connection was answered.
- halo says which nodes place connect; connect records which of them took each request. That node alone issues, refreshes, revokes and acts with the request's code and tokens, so a hash read from a public frame is no credential to any other node, and a node takes a request only from a person halo names as its owner, and its tokens are live only while that owner manages the account: each person connects at a door of their own. That node alone keeps the key its door reads with, a reader key of the account (identity `AddReaderKey`, which identity's `ReadsAs` answers as the account), so the door reads as the account and never as the node.

Tokens are random bytes the node draws; the chain keeps their SHA-256 only, and every op names a token by its hash, because frames are public. A token has no expiry: revoking it, or disconnecting its account, is immediate on chain. Refresh tokens exist because some products require them.

`Disconnect` takes away the account's tokens, the requests approved for it but not yet traded, and every reader key identity holds for it, whoever added it, and bumps its generation, which each token and approved request records.

## Who may call each op

| Op | Who may call it | What it checks |
|---|---|---|
| `Request` | a node that places connect | halo `SlotOf` for the signing key; the client's id carries its registration, or its metadata document came with the request; the redirect URI is one of the client's, on any port when it is a loopback address (RFC 8252 7.3), since a product on the person's own computer opens a free one as it signs in; a PKCE challenge; the very same asking again only while its request waits; halo names the user as the node's owner |
| `Approve` | the request's user | the request waits; one approved already, from another device, answers the account it connected and writes nothing; for an existing account, the user manages it and its script calls connect; for a new one, the user does not already manage several of its name |
| `Decline` | the request's user | the request waits; one approved already is refused, naming the account it connected and that `Disconnect` ends it |
| `Issue` | the node that took the request | the request is approved; code hash, client and redirect URI are the request's; the verifier's base64url SHA-256 is its challenge, computed on chain; its generation is current; the token hashes are new |
| `Refresh` | the node that took the request | a live refresh token of the same client, of the current generation |
| `Send` | the node that took the request | a live access token of this node (its door the signing node, its generation current and the node's owner managing its account), issued for the same resource address; the connection keeps no call of the same number |
| `Handed` | the node that took the request | a live access token of this node; a call that is not over is refused, one no longer kept changes nothing |
| `Brought` | the program that fills the awaits role | a call no longer kept changes nothing |
| `Beside` | anyone; connect sends it to itself behind each op it sends on | it does nothing |
| `Act` | the node that took the request | as `Send`, which took its place: it stays for a door built before `Send`, and says nothing of an answer that comes in a later run |
| `Reader` | the node that took the request | as `Send`'s token; a key identity reads as another account is refused, one it reads as this account changes nothing |
| `Disconnect` | the account's manager, as identity says at that block | the account is a program account; while connect runs it, every reader key identity holds for it goes, and a suspended account that holds one is refused until it is resumed |
| `Revoke` | the node that took the request | a token no longer held is revoked already |

## Rows

- `c/` client id → `ClientRow { name, redirect_uris }`: the products registered as `dcr-<n>` before an id carried its registration. Nothing writes here any more.
- `r/` request id → `RequestRow`, numbered from `q`: its client, name and verified host, redirect URI, user, the agent asked for, PKCE challenge, the code's hash, confirm code, resource, approval number, the node that took it, and `Pending` or `Approved { account, generation }`. A row that says `Closed` was traded before trading dropped it.
- `t/` token hash → `TokenRow { account, client, resource, generation, refresh, partner, door }`: each token names the other of its pair, so revoking one drops both.
- `b/` the code's hash → the request that holds it, so the page sent twice answers that request instead of making a second one.
- `g/` account → its generation, which `Disconnect` bumps.
- `i/` (account, token hash) → `Product { name, host }`: each live token of the account and the product it was issued to. A token not listed here is not live.
- `u/` (account, request id): the requests approved for the account and not yet traded.
- `s/` awaits ticket → `CallRow { program, op, since, stands }`: an op sent on of which more came, or comes, than its own run answered. `op` is the op's tag alone, by which the program's schema names what it returns. `stands` is `Open`, `GoesOn` with the first answer, or `Over` with the answer and, where it came after that, the end.
- `o/` (access token hash, call number) → the ticket: the connection that sent it. A row stands in both tables or in neither.
- `a/`, `d/` and `k`: the sign-ins, reader keys and client numbers earlier code kept (`src/retired.rs`), read by nothing. They stay declared, so no table takes those prefixes.

## The door

The node code (`crates/halo-extension-connect/halo`) answers plain HTTP on halo's door for lane `ducktape-industries/connect/mcp`, which connect opens as it starts, or the node code as it loads (`OpenLanes`) where halo lists none. Paths are under `<scheme>://<host>/v1/lane/ducktape-industries/connect/mcp/http`, which is the OAuth issuer:

- `GET /.well-known/oauth-protected-resource` (and with `/mcp` after it): the resource `<issuer>/mcp` and its authorization server.
- `GET /.well-known/oauth-authorization-server` and `/.well-known/openid-configuration`: the endpoints below, S256 PKCE, public clients, client metadata documents. The door issues no ID token, but OpenID discovery requires `jwks_uri`, `subject_types_supported` and `id_token_signing_alg_values_supported`, and products built on MCP's own SDK refuse a document without them, so it names an empty key set (`GET /jwks`) and two empty lists.
- `POST /register`: dynamic client registration, answered by the door alone: it lands nothing.
- `GET /authorize`, `POST /authorize`, `GET /authorize/continue`: the pages above. A page that cannot go on says only that, and keeps the reason in an HTML comment for whoever builds the product.
- `GET /authorize/standing?request=<n>`: whether the request still waits, answered at once. The door never holds a request open for it.
- `POST /token`: the `authorization_code` and `refresh_token` grants.
- `POST /revoke`: token revocation.
- `POST /mcp`: MCP's JSON-RPC, one message a request, answered as JSON, with `network_schema`, `network_query`, `network_call` and `network_answer`. Without a live token it answers 401 with `WWW-Authenticate: Bearer resource_metadata=...`. Queries run at the node's head as the connected account: the door keeps one Ed25519 key for each account (secrets `Key`, named `reader-<account>`), lands `Reader` when identity does not read it as the account yet, and asks with `query.as`. Its own reads (tokens, the roster, code) are the node's. `Token` answers a token only to the node that took its request, so a node holding another door's reader key cannot read with that door's tokens. Every op is `Send`, as the connected account.

What `network_call` answers is what the op came to. The door draws the call's number, lands `Send`, and asks `Called` at the block it landed in: null means the output was all of it. Otherwise the request stays open while the door asks again at each block, until the answer is in or 45 seconds of the chain's time have passed since the request began, because MCP's TypeScript SDK gives a request up after 60 where its client sets no other limit. Then it answers `under_way` with the call's number. `network_answer` with that number waits the same way for what comes next, so a product asks it again until all of it came; with no number it lists the connection's calls still open or not read yet, for a client that was cut off before it learned the number. The door sends `Handed` after it wrote the answer and before it ends the stream, since the halo drops a door's run as its exchange ends. So a client cut off while the door waited still finds its answer, but one cut off after the halo took the answer's last bytes has lost it. An answer is JSON, read by the schema of the program that gave it: an HTTP answer as `status`, `headers` and `body`, a computer's as workspace's contract reads it (`said`). The door streams nothing, so an agent asks workspace and egress for delivery whole, and compute with an empty `deliver`, which then answers how the run ended.

Another door is written from the same ops: draw a number that names none of the token's kept calls, land `Send` with it, read `Called` until `stands` is `Over`, write that to the client, and send `Handed` before the exchange ends. A row that is never handed over stays until its connection ends.

## Serving it

A person runs connect on a node of their own, the one they connect at: Software has the button (its On a node section). The Outside agents view (`crates/app/connect-view`) places it there too, on Allow, shows the address each product takes, and disconnects what is connected. Its code states the grants it needs there (`Program::REQUIRES`): `Submit` (its ops land as the node), `Lane` (the door), `Secrets` (fresh randomness, and the keys its door reads with) and `Http` (client metadata documents). A product on the same computer reaches the door at the node's own loopback address. Cloud agent products need it at a public HTTPS address, such as a tunnel to the node (below). The door names itself by `X-Forwarded-Host`, or else `Host`, and by `X-Forwarded-Proto`, or else `http`, which is what a node speaks: a proxy that ends TLS must send `X-Forwarded-Proto`, or the door names an `http` address its clients refuse. Cloudflare tunnels, Caddy and Tailscale send it; nginx sends it only when told to (`proxy_set_header X-Forwarded-Proto $scheme`). A connection belongs to the node that took it and to that address, so moving connect to another node, or to a new address, makes clients connect again. A client that looks for OAuth metadata by RFC 8414's path insertion (`https://<host>/.well-known/oauth-authorization-server/v1/lane/...`) asks outside the door, so mapping that path to the door is the tunnel's job.

Everything the door serves is under `/v1/lane/ducktape-industries/connect/mcp/http`, and a tunnel opens that path alone. The same port answers the rest of the node's API, and on a network that names no readers and whose valset does not say `QueryPolicy::Closed` the node answers any key: a tunnel to the whole port lets whoever knows its address read all that is not encrypted there. A Cloudflare tunnel limits it by `path` in its `ingress` (its `service` takes none):

```yaml
ingress:
  - hostname: agents.example.org
    path: ^/v1/lane/ducktape-industries/connect/mcp/http(/.*)?$
    service: http://127.0.0.1:8844
  - service: http_status:404
```

## Not handled

- A connection's ops are not scoped beyond the account: the account's write lists bound what it may do.
- A connection reads nothing sealed to the account, which holds no key.
- What an op answers is public, here as anywhere: `CallRow` stands in connect's rows, which any node of the network holds, until the product has read it. Only the queries are bound to the connection. A network that limits who may read a program's rows limits connect's alike, or an answer that program kept from someone can be read in connect.
- An account whose script stops calling connect keeps its reader keys, since `Disconnect` can no longer act as it; its manager takes them away with identity `RemoveKey`, and they go when it gets another manager. Its tokens stop at once all the same.
- `/authorize` is open to anyone who reaches the door, so anyone may make the node ask its owner for an approval; nothing limits their rate. Each stays until the owner answers it.
