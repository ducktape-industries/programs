# egress

Outbound HTTP for programs. A service registered here is served by any
key that serves it, member node or not, or only by the keys its owner assigns when it
assigns any, and a program's call is answered by one of them, whole, as individual events or as ordered event batches. Shapes: `src/lib.rs`; checks: `src/rules.rs`.
Three services are egress's own and never registered: `http`, `relay` and
`crosspond`. Any key that serves one may be elected for it unless the validators'
vote `Assign`s it keys, and
each is asked only as its own `Request` variant (`Http`, `Relay`,
`Crosspond`).

## Reading a node's release catalog

A registered service can name `catalog:` instead of an HTTP base URL. A whole
`POST /` with a JSON object (`after`: previous `next` id, `limit`: positive page
size, both optional) reads one page from the elected halo's upstream node. No URL,
headers or credentials go to that node. The `catalog` host call reads the same
release shelf as Apps, independent of the chain roster. The result names the
serving halo key, its `offered` entries (id, title, summary and `needs`) and
`next`, null at the end. The normal store page size applies by default, bounded
by halo's page size. A refused read fails the request; it is not an empty page.

The founding procedure assigns `app-catalog` to the founder's halo, with only
Submit to egress itself. Its tool file calls that service. This neither enables
outbound HTTP nor lets a caller put or schedule an offer. Another node may have
a different release shelf. Existing networks keep their own services and tools.

## Request failures

A request's lifecycle is halo-queue's (`crates/lib/halo-queue`): egress elects its node,
hands a declined one on and evicts a deaf node; the queue parks the call, orders its events
and expires it. Expiry resolves a request with error code `egress::EXPIRED`
(`queue_expired`); `EndStream::Cut` resolves it with `egress::STREAM_CUT` (`queue_stream_cut`).
A request's row says `made` as the height its node was given it, a handoff's included.
`Answer::Failed` keeps `wrong_state`; it reports the serving node's failure,
not an expiry or a cut. Callers classify these by code, never by message text.

## A node that declines or stays silent

A node answers `Answer::Declined` when it does not serve the request's service and sent
nothing. Egress takes the node off that service (its `serving/` row, and the service in its
`node/` row) and elects the next node serving it, keeping the request's id, wait and expiry.
With none left the request fails with `wrong_state`, as `Answer::Failed` does, and so does a
`Declined` that comes after the node sent an event, which takes nothing off. A request that
expires before its node answered or sent an event, after the node held it for at least
`DEFAULT_WAIT` blocks, takes the node off that service too, and only that request fails:
nothing is sent again, since the node may already have sent it upstream. A shorter hold, a
wait the requester chose or what a hand-off left of it, says nothing about the node, and its
expiry takes nothing off; nor does the expiry of a request older than the node's latest
`Serve`, since a node that signs is running. A running node sees that it no longer serves the service and signs `Serve` again;
a node that stopped answering stays out.
HTTP errors such as 429 or 503 remain HTTP responses, not egress errors.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Register { service }` | any account for a new name; it owns the service from then on. Who owns it is ownership's record of its row (`service/<name>`), so an ownership `Transfer` hands it on: `Service`/`Services` report that owner as a party (`RegisteredService.owner`), and `Assign`, `Endpoint` and `Unregister` are its; a row ownership never recorded (no ownership program runs, or the vote registered it) is its registrant's. For a service owned by a group or the vote, access names no owner for `services/<name>` (the lists set there decide), and `Unregister` is refused `wrong_state`, since an unregistered name stays reserved to one account: transfer it to an account first. An unregistered name stays reserved to its last owner: that owner or the validators’ vote may register it again, retaining that owner. `box-<key>` (`box-` and 64 lowercase hex) is never registered: it is the box with that key |
| `Assign { service, nodes }` | the service's owner, or whom the access list on `services/<name>` names; for `http`, `relay` and `crosspond`, the validators' vote. A non-empty list admits only the keys it names to serve the service; an empty one admits nobody. Either replaces the service's `Servers` |
| `Servers { service, servers }` | the same write as `Assign`. `Nobody` (where `Register` starts a service), `Anyone`, or `Policy(id)`: a key is elected only when identity names its account (`OfKey`) and ownership `Admits` that account under the policy, asked at each election, so an edit of the policy counts from the next request and a key it no longer admits is passed over until it admits it again. An election asks `Admits` of the serving keys in turn from where the last one left off, so it costs one ask per serving key the policy passes over. A key with no acting account is never admitted, so a capability its `Offer` claims counts only as far as the policy's admission of its account vouches for it. A retired or unknown policy is refused. Replaces the `Assign` list; the `Servers` query answers it (null while a key list decides). A service with neither (`http`, `relay` and `crosspond` until the vote sets them, or one registered before `Servers` whose `Assign` list is empty) is served by any key whose egress placement holds its endpoint's needs, and by nobody while it has none |
| `Serve { services }` | any key, signed by its own key, for any service, member or not: egress is permissionless. A registered service is elected only to the keys its `Servers` or `Assign` admits. `box-<key>` is served by the key it names and refused to any other, with nothing registered or assigned: a box on someone's computer is reached by its own key, so two boxes never share a name. A key with no node of its own serves through a member's node (core's halo node). An empty list stops its serving |
| `Offer { capabilities }` | any key, signed by its own key: the capabilities its host grants (`http`, `stream`, `files`, `chain`, `submit`, `process`, `secrets`, `workdir`), the network's capability table (`Capabilities { key }`). An empty list offers none |
| `Endpoint { service, endpoint }` | the same service-key write as `Assign`: its owner, or whom its policy admits; for `http`, `relay` and `crosspond`, the validators' vote. `Some(Endpoint { code, needs })` names a code (a blob on the network, which `Coded` lists services by) and the capabilities a serving key's egress placement needs; a node runs egress's live code (halo follows the programs roster), so the code chooses no server; a request to it is elected only to a key whose `Offer` covers `needs`. `None` leaves the service to hosts that forward to the base their operator gives it. `Unregister` drops it with the service |
| `Request { request, delivery, wait }` | programs only: a call from another program (`Cause::Call`), which awaits the answer. An account's own frame is refused, so an account off the chain reaches a service only through a program (agents through harness). It needs a scheduler role on the network |
| `RequestInjecting { request, delivery, wait, inject }` | retired, always refused: no request takes a secret. The op and the `Injects { id }` query, which answers empty, keep their tags and shapes so nothing later takes their place |
| `Answer`, `Events`, `EndStream` | the key the request was elected to, signed by it, in a later block than the request |
| `Expire { id }` | egress's own scheduled run for that request |
| `Migrate { height, first, last }` | anyone: rewrites each open request's `requester` by the programs role's `Renames(height)` (a height already reached), over the requests `first..=last` by id. Its renames come from the role, never from the sender, so a second run changes nothing |
| `Unregister { service }` | the same service-key write as `Assign`: its owner, or whom its policy admits. Its `Assign` list goes with it. Removes it from `Service`/`Services`, keeping its last owner under `retired/<name>`. Open requests do not block it and remain answerable by their elected node until they expire; new requests are refused |

Every query is answered for anyone. `Sender { id }` answers the account an open
request was sent as: the agent's when a program sends it as an agent (harness for
an agent's tool call), else the sending program's own, or `None` when the frame
acted as no account. Its row goes when the request closes. A service the request
reaches reads it to know who asked, unforgeably, by the `ducktape-request` number
the node puts on the call.

## Repository overview

a program's call to something outside the chain, bound to the egress role
(`egress-contract`, whose `Op` and leading queries it speaks). A `Request` names a
service: `Relay` carries a note and is answered with nothing, a later block's call back;
`Http` names a service, an `http::Head` (a method, a target, headers) and the body as
blob parts. For the reserved `http` service the target is a full `http://` or `https://`
URL on the public internet; any other service is registered (`Register`) by an account,
which owns the name and may list the keys that alone serve it (`Assign`), and its
target is a path under the base the serving host's operator gives it. A key says which
services it serves (`Serve`). A program calls egress with a request and
awaits it; egress checks the head (the framing headers and every `ducktape-` header are
the node's to set) and that its parts are on the network, then elects the next key after the one it elected last among the
keys serving that service, reading one row after it (for a service with an endpoint, one
for each capability set covering its needs, from `eligible/`, which `Serve` and `Offer`
keep by what each key offers), wrapping round, only those its owner assigned when it assigned any, and for a
service with an endpoint only those whose `Offer` covers its needs; that key alone answers (`Answer`), in a later block than the request, and its
answer, or its reported failure as a refusal, resolves the program's call. An `Http`
request's call answers an encoded `http::Response`. One that asks for its reply as
events (`Delivery::Events { deliver }`) hears each event of a `text/event-stream` reply
(`Event`) as its own op, `deliver` followed by the encoded event, and its call answers
the stream's end (`EndStream`). `Delivery::Batches { deliver }` instead receives
`deliver` followed by an encoded `Vec<Event>`: the ordered events ready from one
contiguous request group in the delivered frame, including events whose gap just
filled. Empty groups emit nothing. This adds no timer or wait for later frames.
Both streaming modes answer `Complete` as an encoded `http::Response` with the
stream status and headers and an empty body, and a cut as a refusal (`egress::STREAM_CUT`, `queue_stream_cut`);
`Answer::Failed` keeps `wrong_state`, and expiry uses `egress::EXPIRED`
(`queue_expired`). Each event moves its expiry `wait` blocks on, and any other reply comes whole. An event's `seq` counts from 0 per call the node
makes: a repeated `seq` is a repeat, and a `seq` back at 0 is the node calling the
service again (it restarted), which voids what came before; egress passes `seq` through
in order, retaining early events until their gap fills and dropping repeats. A relay is answered whole, and asking one with
either streaming delivery is refused. A request waits `wait` blocks, `DEFAULT_WAIT` (64) when
the caller names none: egress schedules its own `Expire` for that height through the
scheduler role as it records the request (a network with no scheduler role refuses every
request), cancels it when the answer comes, and an `Expire` from that scheduled run
alone drops the request and answers the call with a refusal that says it expired; a
later answer is refused. The node itself does the answering: ducktape's `noded` reads
this program after each block, calls what it was elected for with the services its
`egress.toml` names, and signs `Answer` and `Serve` with its key
