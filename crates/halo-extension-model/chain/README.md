# model

model keeps the network's AI accounts, the API keys and subscription logins (Claude, ChatGPT, Gemini) that answer its agents, in one pool. Whoever adds one adds it for everybody whom the computer it lies on answers, which on the computer a new network starts with is the whole network: each agent is answered by whichever account its provider has ready there, and no agent has an account or a key of its own. The key itself lies on one computer of the network, sealed so that this computer alone can open it. What everybody can read is who added an account, how it stands and how much of it is left.

## Adding an account

Whoever has the login adds it, on their own screen. Asked to add somebody's account, or to put one back in use, answer with a link:

- `duck://example-0a1b2c3d/@ducktape-industries/model/anthropic` opens the form that adds an account of that provider. `ways` lists the providers, and whether each gives a key, a subscription or both; one that is not there yet comes with its adapter (`## Write an adapter`).
- `duck://example-0a1b2c3d/@ducktape-industries/model/anthropic/work` opens the form that puts the account `work` back in use, for whoever added it. `status` says who that is; `work` is its `name` there, not the label beside it.

They sign in on the provider's own page, or type the key, and it goes from their screen to the computer that will hold it. Never ask for a key, a password or a sign-in code in a message, and refuse one that is offered: every message and every op is read by all, for good. A key that was already posted is no secret any more, so have its owner make a new one at the provider.

Say before they press what they give: a subscription or a paid key added here answers every agent its computer answers, on most networks all of them, other people's too, and the provider's bill stays with them. halo's `does` with the computer's key says whom model answers there.

You see it worked when `status` shows the account `ready`. A key is tried at its provider as it is added, so a mistyped one says `failed` at once, with why. An agent whose settings name a model of that provider answers from then on; which model it uses is set there, not here (harness's guide), and harness's `list_models` then `provider_models` say which the provider has.

The form needs a computer that runs model. A new network's first one does. Where none does, the form says so: halo's `## Put a program to work on a computer`, whose owner says there whom model answers.

### A model on a computer of your own

A server that answers on a computer of the network, such as llama.cpp's or vLLM's on somebody's graphics card, asks for no key, so nobody signs in and one op is the whole account. Where the network runs no adapter for it yet, add that program first, as any app.

1. The computer's owner has model run there and reach the servers inside it: one request of halo's `place` for this program, `does` naming `loopback`, with `http` and `secrets` beside it where that computer is to hold accounts of providers too, and `callers` naming the agents it answers, or everyone (halo's guide, on a server that listens only inside a computer). No network lets model ask for `loopback` of itself: the validators' vote adds it once, by halo's `permit`, which the refusal of `join` writes out while it is missing.
2. The same owner sends `join` with the provider (`llamacpp`, `vllm`), that computer's key, a name, the address as the computer itself calls it (`http://127.0.0.1:8080`), `kind` `none` and `sealed` empty.

An account takes the calls its computer takes, and that computer's owner says whose those are, in `callers` as they place model there, and at any time by Change beside Models in Nodes. Nobody comes in by who manages them: a new agent of the owner's is let in as any other. It needn't be named ahead. An agent that no computer answers can ask nobody, so model asks for it: the owner of a computer that could answer it gets one request to let it in, whoever manages the agent before anybody else, and its call waits for the yes. The owner is asked once of an agent, whatever they answer, until model is taken off that computer and placed again. Such a computer is often meant for one agent alone: its owner names that one, and the other agents go on by the other accounts. The list of the models an account reaches (`/models`, harness's `list_models`) uses none of it, so it is read for anybody, as `ask_usage` is: at a computer that takes whoever asks where one holds an account, and at any other where none does. So its owner sees the models before there is any agent.

Whoever answers an agent steers it, since an answer can have it send any op it may. So a computer on which its owner placed model answers that owner and the agents they manage, and an agent of somebody else gets no answer there, even where the owner names it in `callers` or opened the computer to everyone. An agent of somebody else, and one that manages itself, is answered by a computer the network sends its calls to: one whose slot the validators' vote or an account it lets place model made such a one, and whose owner lets that agent in. halo's guide says how, under `## Put a program to work on a computer`, and the refusal of its call names it.

## See how much is left

`usage` says for each account how much of each of its windows is used, such as five hours or a week, and when it fills up again. `used` counts in millionths: 130000 is 13% used, 87% left. `reset` is in Unix milliseconds. A key that is paid by the call has no such window, and what it cost stands at its provider. `ask_usage` has it read again now. Which agents used it up is harness's `usage_by_agent`.

`in_short` says the same with one number an account: how much is used of the window it runs out of first, and how the account stands. The figures model says of itself (`figures.rs`, the `figures` trait) are read from it, so a network that keeps figures shows how full each account was at any time. `open_since` is when the answer that is open longest of an account was asked of its computer, and null while none is open. An answer that hangs is in no count of the ones that ended, so this alone shows it, whichever computer it hangs on.

`under_way` lists those open answers, with whom each is for, so it shows whether an account is at work or only ready. Status counts what each has answered so far.

model asks one account until it is full and then goes on to the next by itself, in the order `order` answers, so no agent has to choose. That makes a second account the cheapest insurance there is. With one, every agent falls silent at the same moment, often in the middle of the week's work, and the only person who can help may be asleep. Say so while there is still time: "The Claude account is 87% used and fills up again on Thursday; at this pace the agents stop tomorrow. Would you add a second one?" with the link under it.

A member of the network's owners group puts one account before another with `ahead`, such as the subscription before the key that costs by the call. One that ran full goes to the end and stays there after it fills up again. So a subscription ends up behind the key that costs by the call, until somebody moves it up once more.

## When no account answers

Agents that fall silent all at once mostly wait here. Ask `standstill` with the provider:

- `null`: an account answers, or soon will. The cause is elsewhere, such as a computer that is off with calls given to it: harness's `## An agent that does not answer` goes through them.
- `limited`: every account that works is full. `until` is when the first may be asked again. Adding another ends the wait sooner.
- `out`: accounts of no use until somebody acts, each with who added it (`owner`) and why in its `state`. `lapsed` is a login that was signed out or a key the provider refused, and that person alone mends it, with the second link above. model told them itself when it happened, so ask once. `failed` never worked, the computer that holds it runs model no more, or no adapter of its provider is on, which `adapters` explains.
- neither: the network has no account of that provider. Give the first link to whoever wants the agents to answer.

A call refused as `unauthorized` waits for nothing: there are accounts, no computer that holds one takes the calls of whoever asked, and its owner could not change that alone (`### A model on a computer of your own`), or that owner could be asked for nothing, since this network has no program that puts a request before a person or that program refused, and the refusal says why and carries the op they would send. Where the owner can let the agent in, its calls wait instead, and harness shows whose yes they wait for. An owner who said no, or took the agent off, lets it in under Models on that computer's page in Nodes, or by halo's `place` with the agent in `callers`. `Standstill` speaks of the provider and says nothing of it, while others are answered: harness's `serving` with the agent does, in the same words and before anybody asks it.

What waits goes on by itself as soon as one account can answer. Nobody has to ask an agent again; harness's `waits_on_provider` says which conversations are waiting.

`unreached` names an account whose computer could not reach the provider, with why: mostly that computer's own internet.

## Take an account away

`remove` with its provider and name, by the account that added it. The computer forgets the key and the pool goes on without it. The login itself lives on at the provider, so when a computer was sold or stolen, have its owner sign out or revoke the key there as well. When a computer leaves the network, the accounts it held go with it and are added again on another.

## Write an adapter

A provider is added to a network by adding a program, its adapter, and nothing else is updated for it: not model, harness, the app or a computer. Anyone may write one and publish it.

An adapter only answers. It is shown no key, sends nothing and keeps nothing: model runs its code beside itself on the computer that makes a call, sends what it wrote to the account's own server and nowhere else, and puts the key in. It does read the conversations it is asked about, and says what the model answered, tool calls among it. So the network's owners turn one on.

1. Get the source and make a workspace (programs' `### Get the source, and a repository of your own`), and name the program `<publisher>/model-adapter-<provider>`. The last part is the provider's word: small letters, digits and `-`. An agent's settings give that word as `provider`, or the program's whole name, which means the same. Copy the nearest adapter there is: `programs/crates/app/model-adapter-llamacpp` for a server that speaks OpenAI's chat completions, as most local and many hosted ones do (`programs/crates/lib/chat-completions` holds all but what is one server's own), or `model-adapter-anthropic`, `model-adapter-openai` and `model-adapter-google` beside it. `model_adapter_trait::program!` makes the type that implements `Adapter` the whole program, with no op, query or table of its own.
2. `about` says what a person knows of the provider: its word, its name, and each `Way` to an account with its address and what it takes, a key and its header or a sign-in by OAuth. A way with no address leaves it to the owner of the computer the account is called from. An address inside that computer is that owner's to give even where a way names it, and a sign-in's code is never traded inside one. A way's `id` is for good, since an account that came by it is signed in again by the same one. `seals` says who reads the reasoning the provider sealed: get it wrong and a conversation sends one model's seal to another, which refuses it.
3. `write` answers the call for each `Ask`: `Turn` and `Summary` with the request in the harness wire (`programs/docs/harness-wire.md`), already fitted to its reader, `Model` and `Models` about its models, `Usage` and `Login` of a login. A path is under the account's base (`OfBase`) or from the root of its server (`OfServer`), and names no other server. One with a step such as `..` in it, as a model's name out of somebody's settings may bring, is refused and nothing is sent. The one header the key rides in, `host`, `accept-encoding` and those that say where a request ends (`content-length`, `connection` and the like) are model's to write, and a call is refused where it names one or the way its account came by does. What a provider can't be asked is a `Failure` that says so; what needs no call is `Known`.
4. `hear` is given an answer as it comes, whole lines at a time, with the state it answered to the piece before, and answers what the harness wire says of it. For server-sent events implement `events::Fold` and answer `events::heard`, which also ends an answer as `dropped` once its model writes nothing but blanks in a tool call; an answer read another way has to be ended by the adapter, or it goes on for as long as the provider lets it. The last thing said is one `reply` or `failed`. A provider with no way to summarize is asked with `summary::as_a_turn` and heard as `summary::Summing`.
5. `read` is given an answer whole: a list, a usage, or any refusal. `Told::Refused` is for an account the provider turns away whatever it asks, and puts it out of use until its holder signs it in again, so a limit, a word the provider won't answer or a model it lacks is a `Failure` of its own class. `limits` reads the windows in an answer's headers, under the names `read` gives the same ones in a usage, since what is read last of a name replaces what was read before, `plain` puts a block the provider sealed or cited in words for any other reader, and `draws` chooses the model that draws; each has an answer for a provider that has none.
6. Test it natively: give `write` a request and compare the body, and give `hear` a stream you recorded from the provider, whole and cut in the middle of a line.
7. Pack it and put it up (programs' `### Test and pack it` and `### Put it up`). Under the name model's own publisher would give it, held by whoever holds model's name, it is on as it runs. Any other an owner of the network turns on with `adapt`, naming the provider, the program and the code they read, which is what programs' `program` answers for it now. An update of it is off again until an owner chooses the new code, so nobody's later code reads a conversation unseen. `adapters` says which program each provider goes by, and why one is off; `adapt` with nothing chosen goes back to the publisher's.
8. Add an account (`## Adding an account`), then ask harness's `list_models` with the provider. An agent whose settings name the provider is answered by it from then on.

One adapter calls a provider at a time. An adapter that fails fails its call with the reason and no other provider's: a conversation that went on elsewhere goes without the words that adapter would have given. One that is off leaves its accounts where they are, their calls waiting as for any account out of use.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/model` opens Models: every account, how it stands and what is left.
- The two that open a form are under `## Adding an account`. The one that puts an account back in use opens Models for anybody but whoever added it, and for an account that needs nothing; its row says how it stands.

# Inside model

Shapes: `../contract`; the placed code: `../halo`. An account is added sealed to a node model runs on, which alone opens it; the chain holds who added it, which node holds it, whether it is ready and what it has left. A call goes to the first account in its provider's order that may answer it and whose computer takes the asker's calls (halo's terms, asked as a call that names that computer, since the account lies on no other). The asker is the account a call is sent as: an agent's, where harness asks for one, and harness's own where a person has it list a provider's models, since no program acts as a person. That list alone goes to any computer where none takes its asker (`Whose`).

model knows no provider: which call asks one something, how its answer reads and how a person signs in to it, the provider's adapter says, over `crates/traits/model-adapter`. A program asks model by the `harness-provider` trait (`crates/traits/harness-provider`), which another program at the role of that name would answer as well. It names a provider by its word, such as `anthropic`, or by the program that adapts it, as an agent's settings do; an adapter so named says that whoever fills the role takes its agents' turns (`Through`, written by `model_adapter_trait::program!`), and model goes by the word from there on (`adapters::word_of`). The harness of a network that took no update since asks by the trait's old name, `model` (`crates/traits/model`), which hands each question on to the same work. What an asker has to know of a provider, which program the settings of a new agent name for it among that, it asks there too (`Provider`, `Draws`), and whom to ask where nobody named one (`Choice`: the first provider, by its word, that has an account which answers that asker now), so no program but an adapter keeps a list of providers.

Whether a computer the network didn't choose may answer an agent is `steered.rs`'s. Whose owner could let an agent in, and who was asked of which (`asked-to-let-in/`, by computer and agent, until the slot goes), is `letting_in.rs`'s; the code on that computer follows its slot's terms and has the waiting calls looked at again as they change (`../halo`, `whom.rs`). Released code of model never asked halo whom a slot names, and the first of it asked no more whose the computer is, so a slot there answered anyone. Two walks keep that for the slots that held an account as this code came: which of them answered anyone (`answered-before/`), and whom halo named for each (`answered-past/`). Such a slot goes on past that list, so that no agent falls silent by an update: one of the first with anyone, any other with its owner and the agents they manage. Once its owner says another list, as halo tells model, it goes by their lists for good, and once model is off that computer, by nothing it did before. An agent that falls silent by the owner's list has the owner asked for it, as any other. Where earlier code of model had asked halo already, the second walk keeps nothing, and a row of the first may name accounts: those and the agents they manage go on being answered there, and nobody named later joins them.

Earlier code of model called Anthropic, Google and OpenAI itself. So an update from it brings their adapters along (`Program::SPLIT_OFF`; release README, "An app that was split off"), held as model is, and an adapter held so is on as it runs. An update that found an account no adapter would call then is refused as it lands (`adapters::every_account_is_called`), and the old code runs on. The update goes in after the newer code of harness, approvals and halo (`Program::LANDS_AFTER`). model hears a request as the agent's it is for, and older code of harness asked as itself. It asks a computer's owner to let an agent in by the `approvals` trait, and older code of approvals answers no trait: the ask would be refused, and they would never hear of it. It asks halo how it stands on one computer (`DoesThere`) and has owners sign halo's `Place`, neither of which older halo knows.

No query answers a credential: `Sealed` answers an account as it was sealed.

`LinkGlances` is the contract by which a program says what stands in it now, in the few words beside its name (`store::glance`): for the empty path, how many accounts are signed out, marked due, since the one who added each signs it in again. An account whose access lapsed while its renewal is under way is not counted. Nothing for any other path or while none is out.

`Panels { account, rows }` is what of it stands on a phone's home screen (attribution's "At a glance", `panels.rs`), asked by the notifications role alone: how many accounts answer calls now, a row for each with how much it has left, by the window it runs out of first, and when that one is full again, and its own drawing of them. An account whose provider states no window says nothing of what is left. It reads what each window says, kept apart from how that became known (`readings/rows.rs`), which every answer changes: so the role asks again as a window says otherwise, not at each answer. Model tells the notifications role that it has them (`notifications_trait::introduce`) as accounts are added and as this code is Set.

## Add an account from a client of your own

The Models screen does this, and any other client does it by the same steps, for a person who has the key or the login at hand:

1. Choose a way, a node and a name. `WaysIn` lists what each provider whose adapter is on offers, with `plan` telling a login from a key. The node is one whose slot of model has `http` and `secrets` among its `grants` (halo's `SlotsOf`), since the account's server is outside it and its key is kept there, and the name one no account of that provider has, such as `claude-15-1`. An account that is signed in again keeps its name.
2. For a key, have its holder type it. For a plan, draw 32 random bytes three times and write each in base64url without padding: the verifier, the state and the nonce. Ask `SignIn` with them, `challenge` being the SHA-256 of the verifier's text in the same base64url, and have the holder sign in on the page it answers. Where `back` is empty, that page shows a code to paste. Else it sends the browser to `back` on this computer, and the whole address it arrives at is what came back.
3. Hand the key, or what came back, to the node (below). It answers the account, sealed to itself.
4. Send `Register` with the `base`, `kind` and `sealed` it answered and a label everyone reads, or `Add` where an account is signed in again. Its end says whether the account is ready.

The key, the code and the verifier go to that node alone and never stand on chain. The sealed account does.

The ops `OpenSignIn`, `FinishSignIn`, `ReportSignIn`, `AddKey`, `AskLogin` and `ReportLogin` and the queries `SignIns` and `Login`, which once did this on chain, are refused. Their shapes stay, so that what names them can still be read.

`Add`, `AddMany` and `Register` find the provider by the server `base` is on; `Join` names it. A server of one's own needs `Join`, since its address says nobody's name, and may be one inside the account's computer, which is why that computer's owner adds it. An address that is inside it is that owner's to add by each of the four. `Adapters` lists every provider with its ways, their addresses and what an account of each holds.

### Handing a node the key or the code

The halo lane is `<model>/sign-in`, `<model>` being the id model runs as. The client opens a stream to the node, writes its ask, ends its side and reads the answer to its end. All of it is borsh: a number is little-endian, and `text` and `bytes` begin with their length as a u32.

- The ask is `bytes file`, an age file to the node as an account's is (A sealed account, below), which holds `text <model>, bytes given`.
- `given` is for a key the byte 0 and `u64 owner, text provider, text way, text name, text key`. For a plan it is the byte 1 and `u64 owner, text provider, text way, text name, text returned, text state, text verifier, text nonce` and 32 bytes no node reads.
- `owner` is the number of the account that will send the op. The node seals the account for it alone, so nobody else can add those bytes. `returned` is the code or the address that came back.
- The answer is the byte 0 and `text base, byte kind, bytes sealed`, `kind` being 1 for a key and 2 for a login, or the byte 1 and `text why`. The node trades a code at the provider itself, and a provider takes a code once: a sign-in that failed there starts again at its page.

A client can check itself against these. The verifier `dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk` has the challenge `E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM`. Account 15 gives the key `sk-example` by the way `openai-key` of `openai`, to be named `openai-key-15-1`. Where model runs as `ducktape-industries/model`, what goes into the age file is, in hex:

`190000006475636b746170652d696e64757374726965732f6d6f64656c42000000000f00000000000000060000006f70656e61690a0000006f70656e61692d6b65790f0000006f70656e61692d6b65792d31352d310a000000736b2d6578616d706c65`

### Which login an account is

The account that added one asks its node which login it is, over the halo lane `<model>/login`, in the same way. The ask is `text provider, text name, option u64 number, 32 bytes to, bytes key, bytes signature`: `number` is the account's `registration` in `Status`, and `to` an X25519 public key made for this ask.

- `signature` is by `key`, a signing key of the asker's account, under `ducktape/view-sign/v1` over `text <model>, text "model-login/v1", bytes message`, the message being `bytes node, text provider, text name, option u64 number, 32 bytes to`.
- The answer is the byte 0 and `bytes wrapped, 24 bytes nonce, bytes body`, the byte 1 and `text why` where the provider names no login, or the byte 2 and `text why` where the ask is refused.
- `wrapped` is a random key and `body` the login's email under it, both as a room sealed before MLS has them (conversations' guide, Every form). There `model-login/named/v1` is the wrap's channel and the body's message id, the asker's account is the wrap's epoch and the body's author, the body's channel is `text provider, text name, option u64 number` in hex, and its epoch is 0.

## How an account stands

`left` (`contract/src/usage.rs`) decides how much of an account is left, for `InShort`, for the drawing a phone's home screen shows and for the order of the Models page: by the window it runs out of first, nothing while its provider refuses it, and unknown where the account is not ready or states no window that holds for all its calls.

`Standstill` reads the pool a call is routed by (`destinations`), so what a person is told and where a call goes never differ. The `harness-provider` trait's `Answering` reads that pool too, for the one who would ask: of the accounts on the computers that take their calls it says whether one is ready, comes back by itself or waits for somebody, and where no such computer holds one, the words `requested` would refuse the call with. How one account stands is decided in one place (`stands`) for the pool, `Accounts` and `Status`: one whose node runs model no more, or does not let it do what the account needs, has failed, whatever its row says, and so has one whose provider has no adapter on. The program that asked learns by the `harness-provider` trait's `Waiting` which of its requests are still at no account, and harness's `WaitsOnProvider` says which conversations wait for one.

What an account needs follows from its address and its kind (`needs`): `http` for a server outside its computer or `loopback` for one inside it, and `secrets` for a key or a login. halo says what a slot was given, so an owner who takes a power back stops the accounts there that need it at once, their calls go on to other accounts, and they answer again as soon as it is given back.

Whoever added an account is told as it goes out of use after it worked (`told.rs`, at the network's notifications role): once, until it works again, is added again or is removed, which takes the notice back. One whose access is being renewed is told of only if the renewal brings none. One that fails as it is added is not told, since its adder is there. The notice opens Models at that account. The report goes in a run of its own, so a network that runs no such role, or a report it refuses, changes nothing of the account.

`Waiting` is read from the calls that wait and never from the queue, which moves with every call, so whoever keeps that question standing is answered again only as a request begins or ends to wait.

## How a call ends

`Add`, `AddMany` and `Register` answer as the account is kept, and end once its node checked it: ready, failed with why, removed before it was, or on a node that left before it said anything. `AddMany` ends once every account it added has.

A key is shown to its provider before it is said ready: the node asks for the provider's list of models, which costs nothing. One the provider refuses has failed, and the reason says that and none of the provider's words, since the reason is public and a provider may repeat the key in them. A provider that gives no answer refuses nothing: that key is ready, and its first call tells.

A turn or a summary ends with its provider's answer, unless whoever asked takes it back first or its node loses model. The node sends the request for the row that names the call to it (halo-queue's `placed_http_open`), so its halo then closes the connection to the provider, in the middle of the answer too, and the node reports nothing more of that call.

## An answer heard as it forms

A call's ask says who may hear its answer before it lands (`x-harness-forming`, `docs/harness-wire.md`), and the node it is named to says the words on model's own lane, `<model>/live-model-feed`. The program that asked learns where by the `harness-provider` trait's `Feed`, and anyone who names that program by `LiveFeed`: the lane, the node and what to ask it there, which names the call, the attempt and the height from which the chain holds that attempt, so a node a block behind waits for it instead of refusing. It answers nothing while no node has the call or when nobody may hear it. A call given again is another attempt, at another node or the same, and so another feed.

A listener signs what it asks, with a key of its account and for that node alone (`program::lane_follow`), and the node asks `MayHear` before it says a word: whether the call is open there at that attempt, whether an account holds the key, and whether the ask lets that account hear. One who may not is told nothing, only that the feed is over. Nothing of this is on chain, and a call is answered the same whether anyone hears it or not.

## Words that stay the person's

A person and an agent may say to each other what nobody on the network reads (conversations' guide, With an agent). What their conversation asks a model then stands on chain encrypted, and what opens it is told by an app of the person's to the one computer that answers, over the halo lane `<model>/talk`. That computer has the text while the call runs and nothing of it afterwards. It has no key of the conversation and is never given one. Whoever runs it could still read what passes there, and so could the company whose model it asks: a provider takes the login and the text in one request.

The program that runs the agent asks by the `harness-provider` trait: `RequestOwn` for a round of the model, whose body says by `Request.sealed` that its words are encrypted (`docs/harness-wire.md`), and `LookUpOwn` for what the agent looks up on the network, which that computer asks as queries of that program. `Own` says whose the words are, in which conversation, and what the names of the answer's parts begin with. `model` takes either only from the program that runs the agent (identity's `Runs`), as that agent, and answered whole. Where the person has a computer of their own with an account of that provider, and the agent acts for them, that computer alone answers.

An app does this for its person, and any other client does it by the same steps. All of it is borsh:

1. **Read which rounds wait.** `OwnRounds { person }` answers each with what it asks and, once a computer has it, `at`: the computer, the attempt and the block it was given in. Every client of the person's does the rest, and any one of them is enough.
2. **Open the words.** Fetch the blobs of `Asks::Model` and join them, or take the look-up's `input`, and find each `[[sealed:<item>:<check>:<sealed>]]` and `[[sealed-files:…]]` in it (`crates/lib/sealed-words`). Open those whose item begins with the agent's number and a slash, each by its item, with the program in the role `encryption` (its guide, A client of your own), and pass over every other: one copied from elsewhere opens for nobody. What a part opens to is 32 bytes of salt and then its text. Where your account's devices went on without the key of one, as after all of them were lost, leave it out (the same guide's `Comes`); where that key is only not on this device yet, wait for it and bring nothing, since another device of the person's can.
3. **Bring them.** Draw 32 random bytes as a key, encrypt them under the conversation's key by the name `<own.item>/heard`, and seal `Told { key, for_devices, texts }` to the computer as an account is sealed (below), over `text <model>, bytes told`. Send `Talk::Brings` on a stream to it, signed for that computer as every ask to hear a feed is (`program::lane_follow`), and it checks with `MayTell` that the signing key is the person's.
4. **Hear the answer.** Each frame is a `u32` length and its bytes. The first is `Begun { item, key, salt }`, whose key any device of the person's opens by that item. It is not yours where another client of theirs was first: hear on all the same. Each later one is encrypted by the segments of `crates/lib/seal` under the SHA-256 of `sealed-words feed 1`, that key and that salt, the frames counted from 0. It opens to `Said::Words`, what was said so far, or last of all to `Said::Answer`, an `Answered { signed, texts }`.
5. **Have it landed.** Encrypt each of `texts` under the conversation's key by its item, in their order, and send `Talk::Lands` with `signed` as it came. The computer checks its own signature, so no client has the agent say or do what it did not, puts each in its place and lands the answer. `KeyBehind` says that the key moved on: encrypt the same texts again.

Where a stream breaks, wait for a block and read `OwnRounds` again: an attempt that went to another computer is there no more. Where no node answered you, do the same step again once one does. A computer that is off is a state that ends too, and no other answers for a person's own: the network's node then refuses the stream `wrong_state`. Keep the round, say which computer it waits for, and ask that one at each block for the attempt's feed, which is short, until a stream opens. Then do the step again, the words told whole. Where the stream broke before the first frame, or that frame was your own and the feed ended short of an answer, or you never can do one of these steps, send `Talk::Broke`: the round fails instead of being asked over and over, but for one that another client's words are being answered in, and a computer that is away hears nothing of it. What an own round lands is refused unless it is whole and each part of it encrypted by the name it should have under the key that stands (`chain/src/own.rs`). An answer with nothing to encrypt, such as a limit or a failure, lands by itself, without the provider's words. A computer that lets model keep no secrets can neither open nor sign, and says so.

## A sealed account

What `Add`, `AddMany` and `Register` carry as `sealed` is an age v1 file to one X25519 recipient, the node's ed25519 key in its Montgomery form. It holds in borsh `text <model>, bytes json`, the id model runs as and the account:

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
- `name` is the op's, and `base` is on the same server as the op's.
- `auth` is of the op's `kind`: `"none"`, `{ "key": .. }`, or a login's `{ "grant": .. }`.
- `headers` may be left out: `[name, value]` pairs every call of the account carries.

The node says `Failed`, with why, of one it cannot open or that is not the account the op names. That reason is public, so it says where the JSON stops reading and never what stands there.

Nobody needs to write one by hand: a node makes it of the key or the code it is handed (Add an account from a client of your own, above).
