# model

model keeps the network's AI accounts, the API keys and subscription logins (Claude, ChatGPT, Gemini) that answer its agents, in one pool. Whoever adds one adds it for everybody whom the computer it lies on answers, which on the computer a new network starts with is the whole network: each agent is answered by whichever account its provider has ready there, and no agent has an account or a key of its own. The key itself lies on one computer of the network, sealed so that this computer alone can open it. What everybody can read is who added an account, how it stands and how much of it is left.

## Adding an account

Whoever has the login adds it, on their own screen. Asked to add somebody's account, or to put one back in use, answer with a link:

- `duck://example-0a1b2c3d/@ducktape-industries/harness/accounts/anthropic` opens the form that adds an account of that provider. `ways_to_add` lists the providers, and what each takes: a key, a subscription, a sign-in. One that is not there yet comes with its adapter, an app of its own: the Software page offers those that are made, dozens of AI companies among them (updates' `## Add an app`), and any other is written (`## Write an adapter`).
- `duck://example-0a1b2c3d/@ducktape-industries/harness/accounts/anthropic/work` opens the form that puts the account `work` back in use, for whoever added it. `status` says who that is; `work` is its `name` there, not the label beside it.

Where **AI accounts** is not a tab of **Agents** yet, the same forms open at `duck://example-0a1b2c3d/@ducktape-industries/model/anthropic` and `duck://example-0a1b2c3d/@ducktape-industries/model/anthropic/work`.

They sign in on the provider's own page, or type the key, and it goes from their screen to the computer that will hold it. Never ask for a key, a password or a sign-in code in a message, and refuse one that is offered: every message and every op is read by all, for good. A key that was already posted is no secret any more, so have its owner make a new one at the provider.

Say before they press what they give: a subscription or a paid key added here answers every agent its computer answers, on most networks all of them, other people's too, and the provider's bill stays with them. halo's `does` with the computer's key says whom model answers there.

You see it worked when `status` shows the account `ready`. A key is tried at its provider as it is added, so a mistyped one says `failed` at once, with why. An agent whose settings name a model of that provider answers from then on; which model it uses is set there, not here (harness's guide), and harness's `list_models` then `provider_models` say which the provider has.

The form needs a computer that runs model. A new network's first one does. Where none does, the form says so: halo's `## Put a program to work on a computer`, whose owner says there whom model answers.

### A model on a computer of your own

A server that answers on a computer of the network, such as llama.cpp's or vLLM's on somebody's graphics card, asks for no key, so nobody signs in and one op is the whole account. Where the network runs no adapter for it yet, add that program first, as any app.

1. The computer's owner has model run there and reach the servers inside it: one request of halo's `place_within` for this program, with what halo's `does` answers under `gives`, less `http` and `secrets` where that computer is to hold no accounts of providers, and beside it `loopback` among its `powers` and the server under `servers`, as `{"these": ["127.0.0.1:8080"]}`, and `callers` naming the agents it answers, or everyone (halo's guide, on a server that listens only inside a computer). Model names `loopback` as optional. Neither founding nor an ordinary first installation gives it: the validators' vote adds it once, by halo's `permit`, which the refusal of `join` writes out while it is missing.
2. The same owner sends `join` with the provider (`llamacpp`, `vllm`), that computer's key, a name, the address as the computer itself calls it (`http://127.0.0.1:8080`), `kind` `none` and `sealed` empty.

An account takes the calls its computer takes, and that computer's owner says whose those are, in `callers` as they place model there, and at any time by Change beside AI accounts in Nodes. Nobody comes in by who manages them: a new agent of the owner's is let in as any other. It needn't be named ahead. An agent that no computer answers can ask nobody, so model asks for it: the owner of a computer that could answer it gets one request to let it in, whoever manages the agent before anybody else, and its call waits for the yes. The owner is asked once of an agent, whatever they answer, until model is taken off that computer and placed again. Such a computer is often meant for one agent alone: its owner names that one, and the other agents go on by the other accounts. The list of the models an account reaches (`/models`, harness's `list_models`) uses none of it, so it is read for anybody, as `ask_usage` is: at a computer that takes whoever asks where one holds an account, and at any other where none does. So its owner sees the models before there is any agent.

Whoever answers an agent steers it, since an answer can have it send any op it may. So a computer on which its owner placed model answers that owner and the agents they manage, and an agent of somebody else gets no answer there, even where the owner names it in `callers` or opened the computer to everyone. An agent of somebody else, and one that manages itself, is answered by a computer the network sends its calls to: one whose slot the validators' vote or an account it lets place model made such a one, and whose owner lets that agent in. halo's guide says how, under `## Put a program to work on a computer`, and the refusal of its call names it.

## See how much is left

`usage` says for each account how much of each of its windows is used, such as five hours or a week, and when it fills up again. `used` counts in millionths: 130000 is 13% used, 87% left. `reset` is in Unix milliseconds. A key that is paid by the call has no such window, and what it cost stands at its provider. `ask_usage` has it read again now. Which agents used it up is harness's `usage_by_agent`.

`in_short` says the same with one number an account: how much is used of the window it runs out of first, and how the account stands. The figures model says of itself (`figures.rs`, the `figures` trait) are read from it, so a network that keeps figures shows how full each account was at any time. `open_since` is when the answer that is open longest of an account was asked of its computer, and null while none is open. An answer that hangs is in no count of the ones that ended, so this alone shows it, whichever computer it hangs on.

`under_way` lists those open answers, with whom each is for, so it shows whether an account is at work or only ready. Status counts what each has answered so far.

model asks one account until it is in its last percent and then goes on to the next by itself, in the order `order` answers, so no agent has to choose. That makes a second account the cheapest insurance there is. With one, every agent falls silent at the same moment, often in the middle of the week's work, and the only person who can help may be asleep. Say so while there is still time: "The Claude account is 87% used and fills up again on Thursday; at this pace the agents stop tomorrow. Would you add a second one?" with the link under it.

A provider stores a conversation it was sent for a while, for the account that sent it alone, and reads it again there at a small part of the price. So a call that names the account that still holds its conversation (`x-harness-account`, `programs/docs/harness-wire.md`) goes on there while that one has room, whatever stands before it in the order. Every other call goes to the first that is not in its last percent, and to one that is only where no other has room. Providers tell in whole percents how much is used, so that is the last reading before an account is full. So an account that fills up, or that somebody puts behind another, takes nothing new and loses the conversations it holds one by one: harness has a long one summarized there first, and a short one leaves once it is summarized or has rested too long to be held. `takes` in what the `harness-provider` trait says of a provider names the accounts with room, that first which such a new call goes to.

A member of the network's owners group puts one account before another with `ahead`, such as the subscription before the key that costs by the call. New conversations go there from then on, while the ones the key still holds stay on it for a time, as above, so it goes on costing a little. One that cannot answer or is in its last percent goes to the end and stays there after it fills up again. So a subscription ends up behind the key that costs by the call, until somebody moves it up once more.

## When no account answers

Agents that fall silent all at once mostly wait here. Ask `standstill` with the provider:

- `null`: an account answers, or soon will. The cause is elsewhere, such as a computer that is off with calls given to it: harness's `## An agent that does not answer` goes through them.
- `limited`: every account that works is full. `until` is when the first may be asked again. Adding another ends the wait sooner.
- `out`: accounts that cannot answer, each with who added it (`owner`) and why in its `state`. For `lapsed`, the owner can sign in again or replace a refused key at the second link above. When a provider cuts a login short, model asks for a new access token first. It tells the owner if that renewal brings no token or the provider turns the new token away too. `failed` never worked, the computer that holds it runs model no more, or no adapter of its provider is on, which `adapters` explains.
- neither: the network has no account of that provider. Give the first link to whoever wants the agents to answer.

A call refused as `unauthorized` waits for nothing: there are accounts, no computer that holds one takes the calls of whoever asked, and its owner could not change that alone (`### A model on a computer of your own`), or that owner could be asked for nothing, since this network has no program that puts a request before a person or that program refused, and the refusal says why and carries the op they would send. Where the owner can let the agent in, its calls wait instead, and harness shows whose yes they wait for. An owner who said no, or took the agent off, lets it in under AI accounts on that computer's page in Nodes, or by halo's `place_within` with the agent in `callers`. `Standstill` speaks of the provider and says nothing of it, while others are answered: harness's `serving` with the agent does, in the same words and before anybody asks it.

What waits goes on by itself as soon as one account can answer. Nobody has to ask an agent again; harness's `waits_on_provider` says which conversations are waiting.

`unreached` names an account whose computer could not reach the provider, with why: mostly that computer's own internet.

Where one call stands still, the log its computer keeps of model says how far it came: a line as the call is taken, as the provider is asked, as it answers with which status, and as the call is over. halo's `read_log` reads it (`## Read what a program said on a computer` in halo's guide).

If the connection breaks during a summary, look in harness's `usage_names` with `facets: "reasons"`. The first event count is how many events reached the chain. A summary goes there whole, so that count is zero even if the model wrote for minutes. Where the adapter counts them, the reason also gives the provider events it received, the characters written and how many blanks came in a row at the end. It gives none of the text.

## Take an account away

`remove` with its provider and name, by the account that added it. The computer forgets the key and the pool goes on without it. The login itself lives on at the provider, so when a computer was sold or stolen, have its owner sign out or revoke the key there as well. When a computer leaves the network, the accounts it held go with it and are added again on another.

## Write an adapter

A provider is added to a network by adding a program, its adapter, and nothing else is updated for it: not model, harness, the app or a computer. Anyone may write one and publish it.

An adapter only answers. It is shown no key, sends nothing and keeps nothing: model runs its code beside itself on the computer that makes a call, sends what it wrote to the account's own server and nowhere else, and puts the key in. It does read the conversations it is asked about, and says what the model answered, tool calls among it. So the network's owners turn one on.

1. Get the source and make a workspace (programs' `### Get the source, and a repository of your own`), and name the program `<publisher>/model-adapter-<provider>`. The last part is the provider's word: small letters, digits and `-`. An agent's settings give that word as `provider`, or the program's whole name, which means the same. Copy the nearest adapter there is: `programs/crates/app/model-adapter-llamacpp` for a server that speaks OpenAI's chat completions, as most local and many hosted ones do (`programs/crates/lib/chat-completions` holds all but what is one server's own, which its `Server` says as data), or `model-adapter-anthropic`, `model-adapter-openai` and `model-adapter-google` beside it, whose words are libraries too (`anthropic-messages`, `openai-responses`, `gemini-generate`), for a server of somebody else that takes them. One code can run under many names, a provider each: it finds in `under` the name it is asked as, and `programs/crates/app/model-adapter-hosted` is one. `model_adapter_trait::program!` makes the type that implements `Adapter` the whole program, with no op, query or table of its own.
2. `about` says what a person knows of the provider: its word, its name, and each `Way` to an account with its address and what it takes (`Entry`): a key and its header, a sign-in by OAuth, a page that hands over a key of its own once somebody signed in on it (`KeyPage`), or a key together with the parts of the address that are each customer's own (`KeyAt`). Such a part stands in the address as `{name}`, is asked for by the `Blank` of that name, and is filled in with letters, digits and hyphens alone, so that a key never goes to another server. A model older than an entry offers none of the ways that have it, and for now model passes over a way with `KeyPage`, `KeyAt` or `terms` the same way (`takes`, in `../contract`). `terms` is what a person is told before they take a way, in each language you have it in, English first. A way with no address leaves it to the owner of the computer the account is called from. An address inside that computer is that owner's to give even where a way names it, and a sign-in's code is never traded inside one. A way's `id` is for good, since an account that came by it is signed in again by the same one. `seals` says who reads the reasoning the provider sealed: get it wrong and a conversation sends one model's seal to another, which refuses it.
3. `write` answers the call for each `Ask`: `Turn` and `Summary` with the request in the harness wire (`programs/docs/harness-wire.md`), already fitted to its reader, `Model` and `Models` about its models, `Usage` and `Login` of a login. A path is under the account's base (`OfBase`) or from the root of its server (`OfServer`), and names no other server. One with a step such as `..` in it, as a model's name out of somebody's settings may bring, is refused and nothing is sent. The one header the key rides in, `host`, `accept-encoding` and those that say where a request ends (`content-length`, `connection` and the like) are model's to write, and a call is refused where it names one or the way its account came by does. What a provider can't be asked is a `Failure` that says so; what needs no call is `Known`.
4. `hear` is given an answer as it comes, whole lines at a time, with the state it answered to the piece before, and answers what the harness wire says of it. For server-sent events implement `events::Fold` and answer `events::heard`, which also ends an answer as `dropped` once its model writes nothing but blanks in a tool call; an answer read another way has to be ended by the adapter, or it goes on for as long as the provider lets it. The last thing said is one `reply` or `failed`. A provider with no way to summarize is asked with `summary::as_a_turn` and heard as `summary::Summing`.
5. `read` is given an answer whole: a list, a usage, or any refusal. `Told::Refused` says the provider turned away the credential. When a call gets a 401 on a login, model handles the refused token as in `### When a provider cuts a login short`. Any other refusal of a call's credential puts the account out of use until its owner adds it again. A limit, words the provider won't answer or a model it lacks is a `Failure` of its own class. `limits` reads the windows in an answer's headers, under the names `read` gives the same ones in a usage, since what is read last of a name replaces what was read before. `draws` chooses the model that draws. For any other reader, `plain` describes what a server tool did or found in words, not call syntax. For cited text it gives the text itself followed by the sources on separate lines. The model program quotes the activity and sources in the next user message, not as words the assistant wrote.
6. Test it natively: give `write` a request and compare the body, and give `hear` a stream you recorded from the provider, whole and cut in the middle of a line.
7. Pack it and put it up (programs' `### Test and pack it` and `### Put it up`). Under the name model's own publisher would give it, held by whoever holds model's name, it is on as it runs. Any other an owner of the network turns on with `adapt`, naming the provider, the program and the code they read, which is what programs' `program` answers for it now. An update of it is off again until an owner chooses the new code, so nobody's later code reads a conversation unseen. `adapters` says which program each provider goes by, and why one is off; `adapt` with nothing chosen goes back to the publisher's.
8. Add an account (`## Adding an account`), then ask harness's `list_models` with the provider. An agent whose settings name the provider is answered by it from then on.

One adapter calls a provider at a time. An adapter that fails fails its call with the reason and no other provider's: a conversation that went on elsewhere goes without the words that adapter would have given. One that is off leaves its accounts where they are, their calls waiting as for any account out of use.

## Links

- `duck://example-0a1b2c3d/@ducktape-industries/harness/accounts` opens AI accounts in Agents: every account, how it stands and what is left.
- The two that open a form are under `## Adding an account`. The one that puts an account back in use opens AI accounts for anybody but whoever added it, and for an account that needs nothing; its row says how it stands.
- Direct links under `duck://example-0a1b2c3d/@ducktape-industries/model` with the same endings still open the same forms on their own. Use those on a network where Agents has no AI accounts tab yet, harness does not run Agents or model does not serve its calls.

# Inside model

Shapes: `../contract`; the placed code: `../halo`. An account is added sealed to a node model runs on, which alone opens it; the chain holds who added it, which node holds it, whether it is ready and what it has left. A call goes to the first account in its provider's order that may answer it and whose computer takes the asker's calls (halo's terms, asked as a call that names that computer, since the account lies on no other). The asker is the account a call is sent as: an agent's, where harness asks for one, and harness's own where a person has it list a provider's models, since no program acts as a person. That list alone goes to any computer where none takes its asker (`Whose`).

model knows no provider: which call asks one something, how its answer reads and how a person signs in to it, the provider's adapter says, over `crates/traits/model-adapter`. A program asks model by the `harness-provider` trait (`crates/traits/harness-provider`), which another program at the role of that name would answer as well. It names a provider by its word, such as `anthropic`, or by the program that adapts it, as an agent's settings do; an adapter so named says that whoever fills the role takes its agents' turns (`Through`, written by `model_adapter_trait::program!`), and model goes by the word from there on (`adapters::word_of`). The harness of a network that took no update since asks by the trait's old name, `model` (`crates/traits/model`), which hands each question on to the same work. What an asker has to know of a provider, which program the settings of a new agent name for it among that, it asks there too (`Provider`, `Draws`), and whom to ask where nobody named one (`Choice`: the first provider, by its word, that has an account which answers that asker now), so no program but an adapter keeps a list of providers.

Whether a computer the network didn't choose may answer an agent is `steered.rs`'s. Whose owner could let an agent in, and who was asked of which (`asked-to-let-in/`, by computer and agent, until the slot goes), is `letting_in.rs`'s; the code on that computer follows its slot's terms and has the waiting calls looked at again as it begins there and as they change (`../halo`, `whom.rs`). Released code of model never asked halo whom a slot names, and the first of it asked no more whose the computer is, so a slot there answered anyone. Two walks keep that for the slots that held an account as this code came: which of them answered anyone (`answered-before/`), and whom halo named for each (`answered-past/`). Such a slot goes on past that list, so that no agent falls silent by an update: one of the first with anyone, any other with its owner and the agents they manage. Once its owner says another list, as halo tells model, it goes by their lists for good, and once model is off that computer, by nothing it did before. An agent that falls silent by the owner's list has the owner asked for it, as any other. Where earlier code of model had asked halo already, the second walk keeps nothing, and a row of the first may name accounts: those and the agents they manage go on being answered there, and nobody named later joins them.

Earlier code of model called Anthropic, Google and OpenAI itself. So an update from it brings their adapters along (`Program::SPLIT_OFF`; release README, "An app that was split off"), held as model is, and an adapter held so is on as it runs. An update that found an account no adapter would call then is refused as it lands (`adapters::every_account_is_called`), and the old code runs on. The update goes in after the newer code of harness, approvals and halo (`Program::LANDS_AFTER`). model hears a request as the agent's it is for, and older code of harness asked as itself. It asks a computer's owner to let an agent in by the `approvals` trait, and older code of approvals answers no trait: the ask would be refused, and they would never hear of it. It asks halo how it stands on one computer (`DoesThere`) and has owners sign halo's `Place`, neither of which older halo knows.

No query answers a credential: `Sealed` answers an account as it was sealed.

`LinkGlances` is the contract by which a program says what stands in it now, in a few words (`store::glance`). The AI accounts tab in Agents shows its warning, not a separate row in Resources. For the empty path it says how many accounts are signed out, marked due, since the one who added each signs it in again. A login awaiting renewal, early or scheduled, is not counted. Nothing for any other path or while none is out.

`Panels { account, rows }` is what of it stands on a phone's home screen (attribution's "At a glance", `panels.rs`), asked by the notifications role alone: how many accounts answer calls now, a row for each with how much it has left, by the window it runs out of first, and when that one is full again, and its own drawing of them. An account whose provider states no window says nothing of what is left. It reads what each window says, kept apart from how that became known (`readings/rows.rs`), which every answer changes: so the role asks again as a window says otherwise, not at each answer. Pressing the panel opens AI accounts in Agents where the tab shows these accounts, and the accounts directly elsewhere, as a sign-in notice does. Model tells the notifications role that it has them (`notifications_trait::introduce`) as accounts are added and as this code is Set.

## Add an account from a client of your own

The AI accounts tab does this, and any other client does it by the same steps, for a person who has the key or the login at hand. For now model takes a key or a plan's sign-in alone: a way with blanks, with a page that hands over a key or with terms is listed nowhere and refused, so what is said of those below waits.

1. Choose a way, a node and a name. `WaysToAdd` lists what each provider whose adapter is on offers: `gives` says whether it takes a key, a login to a plan or a sign-in that makes a key, `terms` what the person is told first, and `blanks` what it asks for beside the key. An older model doesn't know it and answers `WaysIn`, with `plan` telling a login from a key; a newer one leaves out of that list what has blanks. The node is one whose slot of model has `http` and `secrets` among its `grants` (halo's `SlotsOf`), since the account's server is outside it and its key is kept there, and the name one no account of that provider has, such as `claude-15-1`. An account that is signed in again keeps its name.
2. For a key, have its holder type it, and beside it each blank by its `label`, with its `example`. For a plan or a sign-in that makes a key, draw 32 random bytes three times and write each in base64url without padding: the verifier, the state and the nonce. Ask `SignIn` with them, `challenge` being the SHA-256 of the verifier's text in the same base64url, and have the holder sign in on the page it answers. Where `back` is empty, that page shows a code to paste. Else it sends the browser to `back` on this computer, and the whole address it arrives at is what came back. Not every page gives the state back; one that gives another than yours answers somebody else's sign-in.
3. Hand the key, or what came back, to the node (below). It answers the account, sealed to itself.
4. Send `Join` with the `provider` of the way, the `base`, `kind` and `sealed` the node answered, and a `label` everyone reads, or none where an account is signed in again. Its end says whether the account is ready.

The key, the code and the verifier go to that node alone and never stand on chain. The sealed account does.

The ops `OpenSignIn`, `FinishSignIn`, `ReportSignIn`, `AddKey`, `AskLogin` and `ReportLogin` and the queries `SignIns` and `Login`, which once did this on chain, are refused. Their shapes stay, so that what names them can still be read.

`Add`, `AddMany` and `Register` find the provider by `base`: the one whose address it is, else the one whose server it is on, and where that is several they refuse. `Join` names it. A server of one's own needs `Join`, since its address says nobody's name, and may be one inside the account's computer, which is why that computer's owner adds it. An address that is inside it is that owner's to add by each of the four. `Adapters` lists every provider with its ways, their addresses and what an account of each holds.

### Handing a node the key or the code

The halo lane is `<model>/sign-in`, `<model>` being the id model runs as. The client opens a stream to the node, writes its ask, ends its side and reads the answer to its end. All of it is borsh: a number is little-endian, and `text` and `bytes` begin with their length as a u32.

- The ask is `bytes file`, an age file to the node as an account's is (A sealed account, below), which holds `text <model>, bytes given`.
- `given` is for a key the byte 0 and `u64 owner, text provider, text way, text name, text key`. For a plan or a sign-in that makes a key it is the byte 1 and `u64 owner, text provider, text way, text name, text returned, text state, text verifier, text nonce` and 32 bytes no node reads. For a key whose way has blanks it is the byte 2 and what the byte 0 has, then how many blanks there are as a u32 and `text name, text filled` of each; the byte 0 with such a way is answered with why not.
- `owner` is the number of the account that will send the op. The node seals the account for it alone, so nobody else can add those bytes. `returned` is the code or the address that came back.
- The answer is the byte 0 and `text base, byte kind, bytes sealed`, `kind` being 1 for a key and 2 for a login, or the byte 1 and `text why`. The node trades a code at the provider itself, and a provider takes a code once: a sign-in that failed there starts again at its page.

A client can check itself against these. The verifier `dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk` has the challenge `E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM`. Account 15 gives the key `sk-example` by the way `openai-key` of `openai`, to be named `openai-key-15-1`. Where model runs as `ducktape-industries/model`, what goes into the age file is, in hex:

`190000006475636b746170652d696e64757374726965732f6d6f64656c42000000000f00000000000000060000006f70656e61690a0000006f70656e61692d6b65790f0000006f70656e61692d6b65792d31352d310a000000736b2d6578616d706c65`

The same key by the way `azure-key` of `azure`, to be named `azure-key-15-1`, with the blank `resource` filled with `contoso-east`:

`190000006475636b746170652d696e64757374726965732f6d6f64656c5f000000020f0000000000000005000000617a75726509000000617a7572652d6b65790e000000617a7572652d6b65792d31352d310a000000736b2d6578616d706c6501000000080000007265736f757263650c000000636f6e746f736f2d65617374`

### Which login an account is

The account that added one asks its node which login it is, over the halo lane `<model>/login`, in the same way. The ask is `text provider, text name, option u64 number, 32 bytes to, bytes key, bytes signature`: `number` is the account's `registration` in `Status`, and `to` an X25519 public key made for this ask.

- `signature` is by `key`, a signing key of the asker's account, under `ducktape/view-sign/v1` over `text <model>, text "model-login/v1", bytes message`, the message being `bytes node, text provider, text name, option u64 number, 32 bytes to`.
- The answer is the byte 0 and `bytes wrapped, 24 bytes nonce, bytes body`, the byte 1 and `text why` where the provider names no login, or the byte 2 and `text why` where the ask is refused.
- `wrapped` is a random key and `body` the login's email under it, both as a room sealed before MLS has them (conversations' guide, Every form). There `model-login/named/v1` is the wrap's channel and the body's message id, the asker's account is the wrap's epoch and the body's author, the body's channel is `text provider, text name, option u64 number` in hex, and its epoch is 0.

## How an account stands

`left` (`contract/src/usage.rs`) decides how much of an account is left, for `InShort`, for the drawing a phone's home screen shows and for the order on the AI accounts tab: by the window it runs out of first, nothing while its provider refuses it, and unknown where the account is not ready or states no window that holds for all its calls.

`Standstill` reads the pool a call is routed by (`destinations`), so what a person is told and where a call goes never differ. The `harness-provider` trait's `Answering` reads that pool too, for the one who would ask: of the accounts on the computers that take their calls it says whether one is ready, comes back by itself or waits for somebody, and where no such computer holds one, the words `requested` would refuse the call with. How one account stands is decided in one place (`stands`) for the pool, `Accounts` and `Status`: one whose node runs model no more, or does not let it do what the account needs, has failed, whatever its row says, and so has one whose provider has no adapter on. The program that asked learns by the `harness-provider` trait's `Waiting` which of its requests are still at no account, and harness's `WaitsOnProvider` says which conversations wait for one.

What an account needs follows from its address and its kind (`needs`): `http` for a server outside its computer or `loopback` for one inside it, and `secrets` for a key or a login. Naming a power in the code gives it to no account. Halo says what a slot was given, so an owner who takes a power back stops the accounts there that need it at once, their calls go on to other accounts, and they answer again as soon as it is given back.

Whoever added an account is told as it goes out of use after it worked (`told.rs`, at the network's notifications role): once, until it works again, is added again or is removed, which takes the notice back. When a call gets a 401 during renewal, the notice waits for the result. If the login is still out of use then, the owner is told. An account that fails as it is added sends no notice, since its adder is there. The notice opens that account in Agents where harness runs Agents, its running view declares the AI accounts tab and model serves its calls. As for the phone panel, `told::link` reads that declaration from the view manifest when asked for the link. Where it is absent or unreadable the account opens in model itself. The account it is filed under is always model’s. The report goes in a run of its own, so a network that runs no such role, or a report it refuses, changes nothing of the account.

`Waiting` is read from the calls that wait and never from the queue, which moves with every call, so whoever keeps that question standing is answered again only as a request begins or ends to wait.

### When a provider cuts a login short

A 401 on a login refuses the access token the call used. If the node already holds a newer token, the call goes on. Otherwise the first early refusal asks the node to renew now, through the same check that wakes it for a scheduled renewal. Other calls refused on that token share the check. They go to another ready account or wait for the replacement. Neither a usage reading nor a second announcement of the same token ends that wait.

The login's node locks the registration, reads the token again and keeps the provider's answer before it releases the lock. The original token and tokens kept by older versions are named by expiry (`Holds`, `RefusedAccess`). The node numbers each renewal from one within the registration (`Renewed`, `RefusedRenewal`), so a replacement that expires sooner still wins. The tokens themselves stay on the node. A late report for an older token cannot put the replacement out of use.

If the provider refuses the refresh token, the node says `Lapsed` and the owner must sign in again. If the early renewal ends without a new token or an explicit refusal, the node remembers the attempt and says `Unrenewed` for the token it still holds. The owner hears that the login is out of use, but the ordinary renewal can still bring it back. After a restart the node can give that answer again without asking the provider twice.

In either case, calls refused on that token go to another ready account or end with the reason once no account is being checked. A new call that no account has tried yet still waits for one as usual.

A 401 on the replacement itself tells the owner to sign in again rather than starting another renewal. Only after a turn or summary assigned since the renewal completes can a 401 bring the next renewal forward.

## How a call ends

`Add`, `AddMany` and `Register` answer as the account is kept, and end once its node checked it: ready, failed with why, removed before it was, or on a node that left before it said anything. `AddMany` ends once every account it added has.

A key is shown to its provider before it is said ready: the node asks for the provider's list of models, which costs nothing. One the provider refuses has failed, and the reason says that and none of the provider's words, since the reason is public and a provider may repeat the key in them. A provider that gives no answer refuses nothing: that key is ready, and its first call tells.

A turn or a summary ends with its provider's answer, unless whoever asked takes it back first or its node loses model. The node sends the request for the row that names the call to it (halo-queue's `placed_http_open`), so its halo then closes the connection to the provider, in the middle of the answer too, and the node reports nothing more of that call.

If reading the stream of a summary fails, the node asks the adapter once more with `last: true`, its state so far and no more bytes. It appends only what `summary::public_counts` can say to the original error. Even if the adapter can finish the summary or fails to answer, the call still ends with that error.

## An answer heard as it forms

A call's ask says who may hear its answer before it lands (`x-harness-forming`, `docs/harness-wire.md`), and the node it is named to says the words on model's own lane, `<model>/live-model-feed`. The program that asked learns where by the `harness-provider` trait's `Feed`, and anyone who names that program by `LiveFeed`: the lane, the node and what to ask it there, which names the call, the attempt and the height from which the chain holds that attempt, so a node a block behind waits for it instead of refusing. It answers nothing while no node has the call or when nobody may hear it. A call given again is another attempt, at another node or the same, and so another feed.

A listener signs what it asks, with a key of its account and for that node alone (`program::lane_follow`), and the node asks `MayHear` before it says a word: whether the call is open there at that attempt, whether an account holds the key, and whether the ask lets that account hear. One who may not is told nothing, only that the feed is over. Nothing of this is on chain, and a call is answered the same whether anyone hears it or not.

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
