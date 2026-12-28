# egress

Outbound HTTP for programs. A program's call to a service registered here is answered by one of
the nodes that run egress, whole, as individual events or as ordered event batches. Shapes:
`contract/`; checks: `src/rules.rs`.
Three services are egress's own and never registered: `http`, `relay` and
`crosspond`. The validators' vote says who answers them, and
each is asked only as its own `Request` variant (`Http`, `Relay`,
`Crosspond`).

## Give an outside system a name

An agent or a person who wants a system outside the network called by a name, so that nobody has to
know its address, sends three ops as the account that is to own the name:

1. `Register { service }` reserves the name. By itself it answers nothing.
2. `Endpoint { service, endpoint }` gives it its address: `base` the url its requests go under,
   `needs` `["http"]`, `code` the code id programs `Program` answers for egress itself. A request
   to the service with the target `/orders` reaches `<base>/orders`.
3. `Servers { service, servers: "anyone" }` lets any node that runs egress answer it. `Register`
   starts it at nobody.

Then a `Request` to that service, from any agent, is the proof that it works. `Unregister` takes it
away again.

## Who answers a service

**Which nodes run egress, and with which grants, is halo's fact alone.** Egress keeps no list of
nodes and no node says what it serves: each election reads egress's slots from halo (`SlotsOf`, or
`SlotOf` for each node an `Assign` list names) and takes, of the nodes that hold every grant the
service's endpoint needs, that its `Servers` or `Assign` admits and whose slot's terms take the
request, the one holding the fewest open requests, in turn from the last one elected and no further
than the first idle one. So a node halo placed egress on a block ago answers, one it unplaced is
passed over at once, and there is no copy to bring back in step. `ServingPage` answers that same
reading. What egress keeps is its own: who registered a service, who may answer it, its endpoint and
its open requests.

**A slot's terms hold whatever a service says.** halo keeps them for the node's owner and hands out
no work, so egress asks them itself (halo's `Terms::takes`), with the account the request is sent as
(`Sender`). A slot placed with no terms, as the vote and egress's placers place one, answers anyone.
A slot the node's owner placed names that owner alone and is reserved to the label `node=<key>`. An
agent and a program send as accounts of their own, so the owner adds each one to let in with halo's
`ChangeTerms`; and a request names a label nowhere but by its service's `Assign` list, which names a
node by its key, so such a slot answers only the services whose list names its node. The validators'
vote opens it to every request with halo's `Terms`, once its owner lets the network place on the
node (`Attach`). Where nodes could answer a service and none takes the request, it is refused
`unauthorized`, saying what the first of them asks for. Terms are asked when a node is elected,
never again: a request it already holds goes on to its end.

A node answers a service by its endpoint, so a service that names none is answered by no node and a
request to it is refused at once. `http` alone takes none: its requests name their own url, and a
node answers them with the `http` grant.

## The public web

A new network has the public web from its first block: egress chooses `Servers` `Anyone` for `http`
as it starts, and its code states `http` among the grants a node may hand it (`Program::REQUIRES`,
optional, since a node whose owner keeps `http` back still serves the rest). Each node egress is
placed on with that grant then answers `http` for the accounts its slot's terms take, whoever owns the
node: for everyone where the vote placed egress, as a founding does, and for no one where the node's
owner did and the vote has not opened the slot since.

Who answers `http` is the whole switch, and the validators' vote sets it: `Servers { service: http,
servers: nobody }` turns the web off, and a request to `http` is then refused with the words of
`egress_contract::WEB_OFF`; `anyone` turns it on. Either replaces an `Assign` list, so one vote is
enough whatever stood before. An `Endpoint` for `http` is refused, naming `Servers`, so the switch
has one owner. Network settings has it (`network-view`), for whoever votes.

A network that ran egress before it stated this keeps what it had, since a program starts once: the
web is off there where no vote chose who answers `http`, and where the nodes an old `Assign` list
names no longer run egress (`Servers` answers null, `ServingPage` no node, and a request is refused
saying the list is why). It is on once halo's `Optional` (or `Grants`) names `http` for egress and
the vote chooses `anyone`. The switch sends both, the first read from what egress's running code
states.

Turning it off stops `http` alone. A service someone registered has an endpoint and servers of its
own, so it still reaches the web it names: any account may register one, and closing them all with
`http` would also stop the model accounts and push that go out that way. What stops them on a node is
its owner taking `http` back from egress there, since the node refuses every outside call of a
program without that grant. A command an agent runs on a node uses that computer's network, and a
provider's own web tools (`server_tools` in an agent's configuration) run at the provider.

## Reading a node's release catalog

A registered service can name `catalog:` instead of an HTTP base URL. A whole
`POST /` with a JSON object (`after`: previous `next` id, `limit`: positive page
size, both optional) reads one page from the elected halo's upstream node. No URL,
headers or credentials go to that node. The `catalog` host call reads the same
release shelf as Software, independent of the chain roster. The result names the
serving halo key, its `offered` entries (id, title, summary and `needs`) and
`next`, null at the end. The normal store page size applies by default, bounded
by halo's page size. A refused read fails the request; it is not an empty page.

The founding procedure assigns `app-catalog` to the founder's halo, with only
Submit to egress itself. Its tool file calls that service. This neither enables
outbound HTTP nor lets a caller put or schedule an offer. Another node may have
a different release shelf. Existing networks keep their own services and tools.

## Reading what a node says of the chain

A registered service can name `health:` as its base. A whole `GET /`, or
`GET /?since=<block>`, then reads what the elected halo's own node answers at
`/v1/health`: its status and its JSON body, as they came. The halo asks as itself
(the `health` host call), so the answer comes also on a network that answers its
own accounts and computers alone, where the node's address refuses an outside
reader. No other path of the node is reached this way.

## Request failures

A request's lifecycle is halo-queue's (`crates/lib/halo-queue`): egress elects its node; the queue
parks the call and orders its events. What ends a request is an event of the one who does the work or
asked for it: its node answers, ends or cuts it; its caller withdraws it, by the delivery it asked for
(`Withdraw`, `egress::WITHDRAWN`), whether or not its node is awake;
its node loses egress's placement (`Lost`, `egress::NODE_LOST`). No number of blocks says it
failed, since a slow service is still at work, unless its caller chose a `wait` of its own:
then its expiry resolves it with `egress::EXPIRED` (`queue_expired`). `EndStream::Cut` resolves it with `egress::STREAM_CUT` (`queue_stream_cut`).
A request's row says `made` as the height its node was given it.
A server may send without end, and an answer comes back in a block, so its node reads no further than
one block carries (`abi::BLOCK_BYTES`): a whole answer that goes on past it is `Answer::Failed`, and
a stream is cut where a single event does. The events that ended before it are already on chain.
`Answer::Failed` keeps `wrong_state`; it reports the serving node's failure,
not an expiry or a cut. Callers classify these by code, never by message text.

## A node that falls silent or leaves

A silent node's requests are not sent again, since it may already have sent them upstream. Nor does it take more work while others answer: an election picks the node
holding the fewest open requests, in turn from the last one elected, so a node that answers
nothing keeps what it holds and gets no more until every other node holds as many.

A node leaves when halo has no egress placement of it any more: its owner unplaced it or took
it off the list. No election finds it from then on, and `Lost` ends its open requests with
`egress::NODE_LOST`. A computer that dies while its placement stays gives no such event; its
owner's `Unlist` does.
HTTP errors such as 429 or 503 remain HTTP responses, not egress errors.

## Who may call each op

| Op | Who may call it |
|---|---|
| `Register { service }` | any account for a new name; it owns the service from then on. Who owns it is ownership's record of its row (`service/<name>`), so an ownership `Transfer` hands it on: `Service`/`Services` report that owner as a party (`RegisteredService.owner`), and `Assign`, `Endpoint` and `Unregister` are its; a row ownership never recorded (no ownership program runs, or the vote registered it) is its registrant's. For a service owned by a group or the vote, access names no owner for `services/<name>` (the lists set there decide), and `Unregister` is refused `wrong_state`, since an unregistered name stays reserved to one account: transfer it to an account first. An unregistered name stays reserved to its last owner: that owner or the validators’ vote may register it again, retaining that owner |
| `Assign { service, nodes }` | the service's owner, or whom the access list on `services/<name>` names; for `http`, `relay` and `crosspond`, the validators' vote. A non-empty list admits only the nodes it names, by key; an empty one admits nobody. Naming a node by key is also what a slot reserved to `node=<key>` asks for, and lets no account in that the slot's terms leave out. Either replaces the service's `Servers` |
| `Servers { service, servers }` | the same write as `Assign`. `Nobody` (where `Register` starts a service), `Anyone`, or `Policy(id)`: a key is elected only when identity names its account (`OfKey`) and ownership `Admits` that account under the policy, asked at each election, so an edit of the policy counts from the next request and a key it no longer admits is passed over until it admits it again. An election asks `Admits` of the nodes that run egress in turn from where the last one left off, so it costs one ask per node the policy passes over. A key with no acting account is never admitted. A retired or unknown policy is refused. Replaces the `Assign` list; the `Servers` query answers it (null while a key list decides). A service with neither (`relay` and `crosspond` until the vote sets them, or one registered before `Servers` whose `Assign` list is empty) is answered by any node whose egress placement holds its endpoint's needs, and by nobody while it has none. `http` with neither is answered by nobody |
| `Endpoint { service, endpoint }` | the same service-key write as `Assign`: its owner, or whom its policy admits; for `relay` and `crosspond`, the validators' vote; refused for `http`, which takes none. `Some(Endpoint { code, needs })` names a code (a blob on the network) and the capabilities a node's egress placement needs; a node runs egress's live code (halo follows the programs roster), so the code chooses no server; a request to it is elected only to a node whose placement holds `needs`. `None` clears it, and no node answers the service until it has one again. `Unregister` drops it with the service |
| `Request { request, delivery, wait }` | programs only: a call from another program (`Cause::Call`), which awaits the answer. An account's own frame is refused, so an account off the chain reaches a service only through a program (agents through harness). One that names a `wait` needs a scheduler role on the network |
| `Rejoin { delivery }`, `Withdraw { delivery }` | the program that made a request, naming it by the delivery it asked for: wait on it again from this run, or end it. A streamed request is named by its `deliver`, one answered whole by the name it was asked with (`Delivery::Named`); `Delivery::Whole` names nothing, so its caller waits until it ends |
| `CarryOn` | any account, or a node an account claimed: the next page of what an upgrade began (`crates/sdk/moves`), here letting go of the rows that kept who said it serves what |
| `Lost { node, limit }` | any account, or a node an account claimed: it does nothing while the node holds egress's placement, and answers whether more of its requests are left |
| `Answer`, `Events`, `EndStream` | the key the request was elected to, signed by it, in a later block than the request. `Answer::Declined` is retired, always refused, and the request stays with its node; it keeps its tag and shape so nothing later takes its place |
| `Expire { id }` | egress's own scheduled run for a request that named a `wait` |
| `Unregister { service }` | the same service-key write as `Assign`: its owner, or whom its policy admits. Its `Assign` list goes with it. Removes it from `Service`/`Services`, keeping its last owner under `retired/<name>`. Open requests do not block it and remain answerable by their elected node; new requests are refused |

Every query is answered for anyone. `Sender { id }` answers the account an open
request was sent as: the agent's when a program sends it as an agent (harness for
an agent's tool call), else the sending program's own, or `None` when the frame
acted as no account. Its row goes when the request closes. It proves nothing
to the service the request reaches: the node puts no request number on the call, and
a number would be no proof if it did, since open requests are public and anyone who
reaches the service could name one. A service that must know its caller asks for a
credential or a signature in the request itself.

## Repository overview

a program's call to something outside the chain, bound to the egress role
(`egress-contract`, whose `Op` and leading queries it speaks). A `Request` names a
service: `Relay` carries a note and is answered with nothing, a later block's call back;
`Http` names a service, an `http::Head` (a method, a target, headers) and the body as
blob parts. For the reserved `http` service the target is a full `http://` or `https://`
URL on the public internet; any other service is registered (`Register`) by an account,
which owns the name and says who may answer it (`Servers`, `Assign`), and its
target is a path under the base its endpoint names. A program calls egress with a request and
awaits it; egress checks the head (the framing headers and every `ducktape-` header are
the node's to set) and that its parts are on the network, holds those until the request ends, so
whoever put them may end their upload meanwhile, then elects a node ("Who
answers a service", above); that key alone answers (`Answer`), in a later block than the request, and its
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
`Answer::Failed` keeps `wrong_state`, and an expiry uses `egress::EXPIRED`
(`queue_expired`). Each event moves the expiry of a request that named a `wait` on by it, and any other reply comes whole. An event's `seq` counts from 0 per call the node
makes: a repeated `seq` is a repeat, and a `seq` back at 0 is the node calling the
service again (it restarted), which voids what came before; egress passes `seq` through
in order, retaining early events until their gap fills and dropping repeats. A relay is answered whole, and asking one with
either streaming delivery is refused. A request stays open until it is answered, withdrawn or lost with its node. One whose caller
names a `wait` ends after that many blocks at the latest: egress schedules its own `Expire`
for that height through the scheduler role as it records the request, cancels it when the
answer comes, and an `Expire` from that scheduled run alone drops the request and refuses the
call; a later answer is refused. The node itself does the answering: egress's placed code
(`crates/halo-extension-egress`) follows the requests elected to its node, calls each one's
service, and signs `Answer`, `Events` and `EndStream` with the node's key.
