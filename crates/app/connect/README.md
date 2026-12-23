# connect

How an outside AI agent product works on a ducktape network as an agent account of its own. Claude, ChatGPT and any other product that takes outside tools as a remote MCP server with OAuth connect the same way: the person approves it once in their app, naming a new agent account or one they manage, and from then on the product acts as that account and as nothing else.

## How a connection goes

A person adds the network's MCP address to their agent product, such as `https://pond.example.org/v1/lane/ducktape-industries/connect/mcp/http/mcp`. The product finds the door's OAuth metadata there, registers itself (or names its client metadata document), and opens the door's authorize page in the person's browser.

The page names the product and the host it was verified from: the host of its metadata document's URL, or of the redirect URI it registered, which its display name cannot fake. The person gives their account number and either a name for a new agent account or the number of one this product used before. The door lands `Request`, which asks the person through approvals to run `Approve`, and shows a six-digit confirm code that the approval card also shows. A request never changes once it is made, so the number on the card names exactly what the card says, and nobody who learns of a waiting request can alter or withdraw it. The page carries a random value drawn as it was opened, and the door makes the code and the confirm code from the page as sent and a secret it keeps, so nobody chooses them and the same page sent twice (a double click, a resend) is the same asking and answers the same request and card. A page opened again is another request with its own card and confirm code. Once a request is answered, sending its page again is refused and the sign-in starts over from the product.

The person approves in their app. `Approve` makes the agent account with connect as its script and then hands it to the person as its manager, or checks that the account they named is theirs and runs connect. Back in the browser, Continue sends the product its code; a declined approval sends it `access_denied`. The product trades the code (with its PKCE verifier) for an access and a refresh token, and every MCP call it makes from then on carries the access token.

The person disconnects the account with `Disconnect` whenever they like. Their connections are identity's `Managed` accounts whose script calls connect, so connect keeps no list of its own.

## Who owns what

connect keeps only which token hash connects which account, for which client and address. Everything else is its owner's:

- identity owns the account: who manages it, whether it is active, and whether its script calls connect. The kernel lets connect act as an account only while identity's `Runs` says connect runs it, so suspending the account or changing its script stops every connection at once.
- approvals owns the person's answer. approvals sends no op: the person runs `Approve` themselves, so its sender is the person.
- halo says which nodes place connect; connect records which of them took each request. That node alone issues, refreshes, revokes and acts with the request's code and tokens, so a hash read from a public frame is no credential to any other node, and a node takes a request only from a person halo names as its owner, and its tokens are live only while that owner manages the account: each person connects at a door of their own. That node alone keeps the key its door reads with, a reader key of the account (identity `AddReaderKey`, which identity's `ReadsAs` answers as the account), so the door reads as the account and never as the node.

Tokens are random bytes the node draws; the chain keeps their SHA-256 only, and every op names a token by its hash, because frames are public. A token has no expiry: revoking it, or disconnecting its account, is immediate on chain. Refresh tokens exist because some products require them.

`Disconnect` bumps the account's generation instead of walking its tokens: every token, and every request approved but not yet traded for tokens, records the generation it was made at, and one made before the account's current generation is void.

## Who may call each op

| Op | Who may call it | What it checks |
|---|---|---|
| `RegisterClient` | a node that places connect | halo `SlotOf` for the signing key; at least one redirect URI |
| `Request` | a node that places connect | the client is registered, or its metadata document came with the request; the redirect URI is one of the client's; a PKCE challenge; the very same asking again only while its request waits; halo names the user as the node's owner |
| `Approve` | the request's user | the request waits; for an existing account, the user manages it and its script calls connect |
| `Issue` | the node that took the request | the request is approved; code hash, client and redirect URI are the request's; the verifier's base64url SHA-256 is its challenge, computed on chain; its generation is current; the token hashes are new |
| `Refresh` | the node that took the request | a live refresh token of the same client, of the current generation |
| `Act` | the node that took the request | a live access token of this node (its door the signing node, its generation current and the node's owner managing its account), issued for the same resource address |
| `Reader` | the node that took the request | as `Act`; a key identity reads as another account is refused, one it reads as this account changes nothing |
| `Disconnect` | the account's manager, as identity says at that block | the account is a program account; while connect runs it, every reader key identity holds for it goes, whoever added it |
| `Revoke` | the node that took the request | a token no longer held is revoked already |

## Rows

- `c/` client id → `ClientRow { name, redirect_uris }`, numbered `dcr-<n>` from `k`.
- `r/` request id → `RequestRow`, numbered from `q`: its client, name and verified host, redirect URI, user, the agent asked for, PKCE challenge, the code's hash, confirm code, resource, approval number, the node that took it, and `Pending`, `Approved { account, generation }` or `Closed` once its code was traded.
- `t/` token hash → `TokenRow { account, client, resource, generation, refresh, partner, door }`: each token names the other of its pair, so revoking one drops both.
- `b/` SHA-256 of the node and the whole asking → the request it made, so the page sent twice answers that request instead of making a second one.
- `g/` account → its generation, which `Disconnect` bumps.
- `a/` and `d/`: the sign-ins and reader keys earlier code kept (`src/retired.rs`), read by nothing. They stay declared, so no table takes those prefixes.

## The door

The node code (`crates/halo-extension-connect/halo`) answers plain HTTP on halo's door for lane `ducktape-industries/connect/mcp`, which connect opens as it starts, or the node code as it loads (`OpenLanes`) where halo lists none. Paths are under `https://<host>/v1/lane/ducktape-industries/connect/mcp/http`, which is the OAuth issuer:

- `GET /.well-known/oauth-protected-resource` (and with `/mcp` after it): the resource `<issuer>/mcp` and its authorization server.
- `GET /.well-known/oauth-authorization-server` and `/.well-known/openid-configuration`: the endpoints below, S256 PKCE, public clients, client metadata documents.
- `POST /register`: dynamic client registration.
- `GET /authorize`, `POST /authorize`, `GET /authorize/continue`: the page above. Nothing waits on a timer: Continue reads the request as it stands.
- `POST /token`: the `authorization_code` and `refresh_token` grants.
- `POST /revoke`: token revocation.
- `POST /mcp`: MCP's JSON-RPC, one message a request, answered as JSON, with `network_schema`, `network_query` and `network_call`. Without a live token it answers 401 with `WWW-Authenticate: Bearer resource_metadata=...`. Queries run at the node's head as the connected account: the door keeps one Ed25519 key for each account (secrets `Key`, named `reader-<account>`), lands `Reader` when identity does not read it as the account yet, and asks with `query.as`. Its own reads (tokens, the roster, code) are the node's. `Token` answers a token only to the node that took its request, so a node holding another door's reader key cannot read with that door's tokens. Every op is `Act`, as the connected account.

## Serving it

A person runs connect on a node of their own, the one they connect at: Apps has the button (its On a node section). No view shows the address to add in the product or sends `Disconnect` yet. Its code states the grants it needs there (`Program::REQUIRES`): `Submit` (its ops land as the node), `Lane` (the door), `Secrets` (fresh randomness, and the keys its door reads with) and `Http` (client metadata documents). Cloud agent products need the door at a public HTTPS address, such as a tunnel to the node; a tunnel that passes `X-Forwarded-Host` and `X-Forwarded-Proto` names the public address. A connection belongs to the node that took it and to that address, so moving connect to another node, or to a new address, makes clients connect again. A client that looks for OAuth metadata by RFC 8414's path insertion (`https://<host>/.well-known/oauth-authorization-server/v1/lane/...`) asks outside the door, so mapping that path to the door is the tunnel's job.

## Not handled

- A connection's ops are not scoped beyond the account: the account's write lists bound what it may do.
- A connection reads nothing sealed to the account, which holds no key.
- An account whose script stops calling connect keeps its reader keys, since `Disconnect` can no longer act as it; its manager takes them away with identity `RemoveKey`, and they go when it gets another manager. Its tokens stop at once all the same.
- `/register` and `/authorize` are open to anyone who reaches the door, so anyone may make the node land registrations and approval asks to a named account; nothing limits their rate.
