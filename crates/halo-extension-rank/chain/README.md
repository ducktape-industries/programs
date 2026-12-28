# rank

rank picks the few that matter out of many. It takes a question and a list, has a scoring model outside the network judge every item of the list against the question, and answers the best ones with a score from 0 to 1. A new network has none of these scoring models: somebody gives it one, with a key of theirs. Until then read the list yourself.

## Pick the few that matter

Reach for it when a search or a listing brought more than you can read well: ninety finished tasks, a year of a room's threads, every page with "roof" in it. A list of twenty titles you judge sooner yourself.

Ada asks what was ever settled about the shed's roof. You have the titles of ninety tasks, and send this with `network_call`:

```json
{"find": {"ask": {"question": "What was decided about the roof of the shed?", "limit": 5, "items": [
  {"key": "duck://example-0a1b2c3d/@ducktape-industries/task/41", "name": "Shed: which roof", "text": "done. Took the steel sheets, Ben orders them"},
  {"key": "duck://example-0a1b2c3d/@ducktape-industries/task/58", "name": "Paint the fence", "text": "waiting for dry weather"}
]}}}
```

It answers `found`, best first, each with its `key`, `name` and `score`, and `of`, how many it judged.

- **Give each item its link as `key`.** Then what comes back opens, and you can hand it on as it is.
- **Put the words that decide into `text`**: the last line of a thread or a task's NOW says more than its first.
- **Gather wide and read narrow.** The score says what is worth opening and never what stands there. Open the few whole before you tell Ada what was decided. Where even the best score is low, say that nothing was found.
- Everything you put in is on the chain for all to read, and goes to the company that runs the scoring model. So nothing out of a sealed room or a sealed folder.

## Give the network a ranker

This needs a computer that runs rank for everybody (halo's `## Put a program to work on a computer`) and a key of the one service rank speaks to today, Jev at `https://api.typesafe.ai/v1/systemone`. `rankers` lists what the network has, each with how it stands.

The key never stands in a message or an op in the clear. Whoever has it keeps it in a file on their own computer and seals it there for the computer that runs rank, whose key halo's `running` answers. `ada` is account 15:

```sh
python3 -c 'import json; print(json.dumps({"ranker": "jev", "owner": 15, "url": "https://api.typesafe.ai/v1/systemone", "key": open("jev-key.txt").read().strip()}))' | ducktape seal ducktape-industries/rank <that computer's key>
```

What it prints goes into the op, sent by the same account 15:

```json
{"add_ranker": {"node": "<that computer's key>", "name": "jev", "service": {"wire": "jev", "url": "https://api.typesafe.ai/v1/systemone", "model": "jev-latest", "sealed": "<what seal printed>"}}}
```

`ready` in `rankers` says that the seal opened and holds a key. Whether the service takes that key shows at the first `find`: a key it refuses makes the ranker `failed`, with the service's words. `add_ranker` again under the same name puts another key in its place, and `remove` takes the ranker away, both by the account that added it. The bill of the service is theirs, whichever agent asks.

## When it is refused

| It says | What to do |
|---|---|
| `no ranker is ready to take this ask` | `rankers` says whether there is none or one that failed, and whose. Read the items yourself meanwhile |
| `ranker … is not ready on a node whose rank slot's terms take this ask` | you named one: leave `ranker` out and any ready one judges |
| `… is not an address rank's params name` | this network allows other addresses: the refusal lists them, and the validators' vote changes them |
| `rank is not placed on node …` | that computer doesn't run rank: `running` in halo says which do |
| `its service refused its key` | whoever added it adds it again with a key that works |

# Inside rank

Shapes: `../contract`; the placed code: `../halo`. The pool is one row a ranker (`pool/`), with an index of which node holds it, which wait for their node and which are ready. An ask is an entry of halo-queue (`crates/lib/halo-queue`), which parks the call that sent it, names it to a node and ends it: answered, failed, withdrawn by the program that asked, lost with its node, or expired where its asker named a `wait`.

An ask that names no ranker goes to the node with the fewest asks open, of those that hold a ready ranker and whose slot's terms take the account that asked, and there to the first ready ranker by name. So a name alone puts no ranker ahead of one on another node. A ranker whose service refuses its key fails, and its ask goes to the next ready one, unless it named that ranker.

A seal is opened by the node alone and holds the ranker's name, the account that added it, the address and the key as JSON, so bytes copied from somebody else's op add nothing. The addresses a ranker may be called at are rank's params (`Config`), jev's own where the network states none: otherwise whoever adds a ranker could have a computer of the network call any address.

The node asks the service for all items at once and in halves where it finds them too long (`../halo/src/jev.rs`). A service that speaks another protocol is another `Wire`, added at the end.
