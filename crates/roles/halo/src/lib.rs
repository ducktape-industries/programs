//! What every program asks of whichever program fills the role `halo`: the lanes, the network's
//! computers and whose each is, which programs run on them and for whom, and what a program may ask for
//! there; and the helpers it is asked by.
mod asking;
mod commands;
pub mod examples;
pub mod given;
pub mod link;
mod powers;

use ::program::{Feature, Interface};
use abi::AccountNumber;
pub use abi::carrier::Runs;
pub use abi::open::{Later, Open};
pub use abi::role::halo::{
    Capability, Class, Coordinator, Coordinators, Given, Grants, Lane, LaneId, LogLines, MAX_NAME,
    MAX_PAGE, Opened, Placement, PlacementId, Servers, Share, Slot,
};
pub use asking::{
    claimed_owner, commands_asked, commands_of, computer, is_put_on, listed, open_lane,
    placed_commands_of, placed_listed, placed_opens, placed_slot_of, placed_takes,
    signed_by_an_account_or_node, slot_asked, slot_of, slot_told, slots_of, standing_asked, takes,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use commands::{place_named, place_said};
pub use powers::{
    Placing, allows, asks_an_owner, asks_to, given_there, lacking, letting_in, named_by_place,
    offering, placing, unheld, waits_for_owners,
};

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Act,
)]
#[act(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Lists `name` at the next free id, served and not pinned.
    #[tool_op(ends = at_once, description = "List a lane, a name under which a program's node code answers over halo: 1 to 64 printable ASCII bytes not listed yet, served and not pinned. The validators' vote, or the program the name is namespaced under (<program>/<name>), which opens its own as it starts, so nobody has to send it by hand. cap is the class its streams are served at most. It takes the next id, and an id is handed out once, in order from 0; a lane opened after 254 has 255, which all such share, and is reached by its name.", example = crate::examples::open)]
    Open { name: String, cap: Class } = 0,
    /// The signing key leaves the list of computers, for one that stops lending itself.
    #[tool_op(ends = at_once, returns = Removed, description = "The signing key leaves halo's list with the slots on it and their terms, for a computer that stops lending itself. It answers the slots it took away and whether more remain, and while more do the key stays listed and Leave again goes on. Its membership among the validators' computers stays; TakeOut gives up both.", example = crate::examples::leave)]
    Leave = 4,
    /// The account a computer asks, or the one that owns it, says that it is theirs.
    #[tool_op(ends = at_once, description = "Say that a computer is yours, by its key: one that names your account and waits for your word. You become its owner, who puts programs on it (Place) and says who may use them. Where another account owned it, it comes to you as one that just joined: every slot there ends, with all that the other owner let the programs do. Its key gets an account of its own that halo manages, so it can write to the chain. One that brought an invite uses it up here and is named as it calls itself; that claim is refused where the invite was used or withdrawn meanwhile. Claiming starts nothing. Anybody can call a computer anything, so compare the key with the one its own terminal shows, and claim none that isn't yours. Sent again by its owner it only gives the key its account.", example = crate::examples::claim)]
    Claim { node: Vec<u8> } = 8,
    /// The signing computer says why it can do none of a grant, or not all of one it takes.
    #[tool_op(ends = at_once, description = "A computer's own halo sends it by its key, once an account claimed it: why the computer can do none of a grant, or not all of one it takes (a shell it cannot confine), one sentence for each, the whole list. The refusal of a Place that needs the grant says it. It follows each word of what the computer can do, which clears what was said before.", example = crate::examples::lacks)]
    Lacks { grants: Vec<(Capability, String)> } = 21,
    /// A computer leaves the network whole, by any key of its.
    #[tool_op(ends = at_once, returns = Removed, description = "Take a computer out of the network whole, by its key, when it was sold, lost, broke or is no longer wanted: it goes off halo's list with its slots, its seat among the validators and its votes go, its key's account stops acting, and in the next block each program clears what it kept of it, such as logins, secrets' values, its build offer and what agents reach there. One op is enough, and either key of a computer that keeps the chain names the whole of it (Beside). The account that owns it, from any device they sign on, its own key, or the validators' vote. Refused whole where the program at the validators role refuses: the last validator, a seat that a voted version about to begin counts on, or, sent by its owner or its own key, a validator that would go too soon after others changed, with the block from which to send it again; the validators' vote waits for that block by itself. It is final for the key: the computer comes back only under a new one. It stops nothing on the computer itself. A key its person put on an account of theirs stays there until they send identity's RemoveKey. To only give up its seat, send Leave to the program at the validators role.", example = crate::examples::take_out)]
    TakeOut { node: Vec<u8> } = 33,
    /// The signing key says that `key` is of the same computer, a node and the halo beside it.
    #[tool_op(ends = at_once, description = "A node and the halo beside it send it by themselves as they start: the signing key says which other key is of the same computer, since a computer that keeps the chain has one for each. It holds once each has said so of the other, and TakeOut of either then takes out both. The key of a computer on halo's list or of a member the program at the validators role keeps, for itself; its last word stands, and goes with the computer.", example = crate::examples::beside)]
    Beside { key: Vec<u8> } = 34,
    /// Lists the signing key as a computer named `name`, owned by whom `invite` is for.
    #[tool_op(ends = at_once, description = "A computer sends it by its own key when somebody runs on it the line an invite is in (identity's InviteNode). Where its owner made that line on a device of their own, the computer is theirs at once, its key gets an account named name, and the invite is used up. Where anybody else made it, an agent of theirs too, the computer asks: it waits under name until they claim it, and that uses the invite up. Nothing runs on it for having come so: once it is theirs, they put each program there (Place). name is what the computer calls itself, 1 to 255 bytes. proof is the Ed25519 signature of invite's secret, under identity's INVITE_NAMESPACE, over InviteUse { network, the Ed25519 scheme, the signing key }. Refused whole, saying why, where no such invite stands, where it was made for a person, where the proof does not verify, where another account owns the node, and, here or at the claim, where the key held an account before.", example = crate::examples::register_invited)]
    RegisterInvited {
        name: String,
        invite: Vec<u8>,
        proof: Vec<u8>,
    } = 35,
    /// A person lets one program start one command on one computer, and talk with it while it runs.
    #[tool_op(ends = at_once, returns = Removed, description = "Let one program start one command that is on one computer, and talk with it while it runs, such as a coding agent signed in to its person's own account. A person alone sends it: whoever owns the computer or, where an agent owns it, manages that agent. An agent, one they entrusted with this op too, and the validators' vote are refused, so ask that person through approvals: their app shows them a card of the network's own with the command, its folder and its ports before their key signs. Where they agreed ahead to all you ask, that request goes through at once. name is what the program calls the command by, 1 to 64 bytes; one approved under it before is replaced, and stopped where it runs. In command, file is the file to start, words what it is started with, folder its home and the one place it writes, made there if it is missing, connect the TCP ports it reaches (443 for the web, and 53 to resolve names). The computer takes all of that from here and nothing from the program. sha256 is the checksum of the file, compared at each start, so an update of it starts only once a new approval names it. Send null at first: nothing starts then, the program is told the checksum the computer finds, and a second approval names that one. Where the command is more than one file, parts is the folder of the rest, which the checksum covers too, else null. What starts runs shut in a sandbox as the computer's user: it reads its folder, its own files and the system's, on Linux it reaches nothing of that computer or its network (ApproveCommandThatReaches lets it reach one place there), on a Mac the ports in connect there too, where other programs also reach what it serves and it also sees what each other program of that user was started with, its arguments and its environment, and nobody is asked again once it may start. This lets the program have its power command there as well, which it has to have in its grants, and Place puts the program there, before this or after. The approval ends as the program is taken off, and as the computer leaves the list or changes hands. Refused where a path is not whole (from / down, no . or ..) and where a text holds a character that would not show on the card.", example = crate::examples::approve_command)]
    ApproveCommand {
        node: Vec<u8>,
        program: String,
        name: String,
        command: Command,
    } = 41,
    /// The signing computer says the most its halo can hold what it starts to.
    #[tool_op(ends = at_once, description = "A computer's own halo sends it by its key, once an account claimed it: the most it can hold what the network runs there to, none of a kind it can hold to no limit, such as cpu on a Mac. The query Computers answers it, in lent. It follows each word of what the computer can do, which clears what was said before.", example = crate::examples::lends)]
    Lends { most: abi::open::Open<Share> } = 44,
    /// Puts a program on a computer by its powers' names, as every network before `PlaceWithin` does.
    #[tool_op(ends = at_once, returns = Placed, description = "PlaceWithin for whoever has only the names of a program's powers to say, as the releases from before that op do: send PlaceWithin. It gives does and, with it, all that no name there says: writing to this network as the computer and acting so in the other programs it may write to, connecting to other computers and to computers outside this network, putting files from there on it, reading any folder with process, and calling every server inside the computer with loopback. The card asks its owner for all of that. callers and what it answers are as in PlaceWithin.", example = crate::examples::place)]
    Place {
        node: Vec<u8>,
        program: String,
        does: Vec<Capability>,
        callers: Callers,
    } = 45,
    /// The vote lets a program do more on computers and takes nothing from it.
    #[tool_op(ends = at_once, description = "Let a program do more on computers, and take nothing from it: add names what it needs there and the other programs its node signature may reach (targets), and optional what it can do without and a computer's owner may let it have besides. It is all that a new app, or a new version of one, asks of computers, in one vote. The validators' vote alone. It gives nothing by itself: where a computer runs the program already, its owner lets it have there each need this adds, a target too (PlaceWithin), before the vote passes, and it is refused until then, naming each. What the program may do already changes nothing.", example = crate::examples::permit)]
    Permit {
        program: String,
        add: Grants,
        optional: Vec<Capability>,
    } = 48,
    /// A person approves a command as `ApproveCommand` does, and one place on their own network it reaches.
    #[tool_op(ends = at_once, returns = Removed, description = "ApproveCommand for a command that also has to reach one place on the computer's own network, such as a NAS or another computer at home: the same approval by the same person, with reaches, one IPv4 address and a TCP port of it, like 192.168.1.9:22, no name. The card shows them that place. It takes only an address a private network gives out: 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, or 100.64.0.0/10, as a private network over the internet does. The command reaches that place and nothing else there; connect stays the ports of the internet, so leave it empty where the place is all the command needs. Either op takes the place of what the other approved under that name. Only a computer on Linux can hold a command to one address: a Mac doesn't start one approved so and says why, and a computer whose core is older than this op starts it and lets it reach no such place. All else is as ApproveCommand says it.", example = crate::examples::approve_command_that_reaches)]
    ApproveCommandThatReaches {
        node: Vec<u8>,
        program: String,
        name: String,
        command: Command,
        reaches: String,
    } = 49,
    /// The signing computer answers an ask that `abi::role::halo::LOG_ASKS` keeps for it.
    #[tool_op(ends = at_once, description = "A computer's own halo sends it by its key, once it finds an ask there that it may answer: the lines of the log it keeps of one program, or why it has none to give. ask is the ask's number. Whoever asked gets them as the answer of their own call. Refused once nobody waits for that ask, as when the computer's owner took it back.", example = crate::examples::log_read)]
    LogRead {
        ask: u64,
        read: Result<abi::open::Open<LogLines>, String>,
    } = 51,
    /// Puts a program on a computer, with all it may do there and who may use it.
    #[tool_op(ends = at_once, returns = Placed, description = "Put a program to work on a computer, or let one that stands there do more or answer more: the computer's owner alone. This one act is the whole of it, and nobody is asked anything again. gives is all it may do there. powers: http (the web), secrets (keys kept there, sealed), workdir (a folder of its own), submit (write to this network as that computer), lane (connect to other computers of it) and abroad (to computers outside it), upload (put files from there on it, where everyone in it reads them), process (commands in a sandbox, which can use the internet and the network that computer is on), confined (commands that open only folders you give, and use its network whole), shell (any command, as the computer's user), loopback (servers that listen only inside that computer, such as a model its person runs) and command (the commands a person approves for it one by one, with ApproveCommand). targets: the other programs it may act in as that computer. folders: what the commands of process and confined may open beside the program's own folder, each a whole path with no link in it, and whether they may write there; what lies in one they may write opens with the whole of it or not at all, and what that computer keeps for its network, its key above all, stays out of every one. servers: which servers loopback calls, {\"these\": [\"127.0.0.1:8080\"]} or \"every\". Permits, asked with the computer's key as node, answers under given the one to send. callers says who may use it there: {\"named\": [<accounts>]}, who join whoever may already, the owner being one from the start, or \"everyone\" in the network, an agent of anybody's too. A program does on a computer what this says and nothing more. No vote, no update of its code and no other program placed there adds to it, so a new version that wants more waits for this op with what it wants. The app asks the person with a card of the network's own that names the program, each part and who may use it, whoever wrote the op, so an account they entrusted with it is refused, unless they agreed ahead to all that one asks. An agent places on its own computers with nobody's yes. One that stands keeps its slot and all it had: this op takes nothing away. A new slot is called by naming its computer, whose own label is node=<key hex>. It answers the slot, and which powers wait for the validators' vote, since the network lets the program do that on no computer yet (Permit). Refused where the network lets the program run on no computer, where the computer cannot do what it needs, with its own reason where it told one, and where gives leaves out something the program would do there: that refusal writes the op out whole. A computer whose core is from before this op opens everything a power can, so there gives has to say so (every folder with process, every server with loopback) until its core is updated.", example = crate::examples::place_within)]
    PlaceWithin {
        node: Vec<u8>,
        program: String,
        gives: abi::open::Open<Given>,
        callers: Callers,
    } = 54,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The lane listed under a name.
    #[ask(Reply::Lane(Option<Lane>))]
    #[tool_query(description = "One lane by name, or null where none is listed under it.", example = crate::examples::lane)]
    Lane { name: String } = 1,
    /// Whose one computer is, which anyone may ask of a network they are no part of yet.
    #[ask(Reply::Node(Option<Node>))]
    #[tool_query(description = "One computer by its key: whose it is, whom it asks while nobody's, and since when; null for none.", example = crate::examples::node)]
    Node { key: Vec<u8> } = 3,
    /// The coordinators the network's computers meet at.
    #[ask(Reply::Coordinators(Coordinators))]
    #[tool_query(description = "The coordinators the network's nodes meet at, each a node key and the host:port it takes halo links on over UDP, and the list's sequence, which goes up by one with each change and never goes back. They introduce a phone or computer that is somewhere else to this network's, so while the list is empty no invite leads anybody in: the guide of the program at the validators role says which to name.", example = crate::examples::coordinators)]
    Coordinators = 18,
    /// The other key of a computer that has two.
    #[ask(Reply::Beside(Option<Vec<u8>>))]
    #[tool_query(description = "The other key of the computer this key is of: a member's node and the halo beside it have a key each, and this names the one by the other, once each has said so (the op Beside). Null for a computer with one key, or one of whose two has not said so yet.", example = crate::examples::other_key)]
    Beside { key: Vec<u8> } = 30,
    /// The coordinators the network's own link leads through, of those its computers meet at.
    #[ask(Reply::OpensByLink(Vec<Vec<u8>>))]
    #[tool_query(description = "The coordinators this network is found by its link through, by key, and none where its link opens it only for who has been here or holds an invite. The coordinators its computers meet at can be more: whoever looks the link up at one that is not named here finds nothing.", example = crate::examples::opens_by_link)]
    OpensByLink = 38,
    /// The commands a person approved on one computer.
    #[ask(Reply::Commands { height: u64, commands: Vec<Open<ApprovedCommand>>, next: Option<(String, String)> })]
    #[tool_query(description = "The commands people approved on one computer (ApproveCommand): for each, the program that may start it, the name it calls it by, the command itself with its folder, ports and checksum, by, the person who approved it, and reaches, the one place on the computer's own network it reaches, null for none. In the order of program and name after the pair given, at most limit (100 if omitted), with next to read on. Empty for a computer nobody approved one on.", example = crate::examples::commands)]
    Commands {
        node: Vec<u8>,
        after: Option<(String, String)>,
        limit: Option<u32>,
    } = 39,
    /// Where a program runs now, and whose calls it takes there.
    #[ask(Reply::Slots { slots: Vec<Open<Working>>, next: Option<Vec<u8>> })]
    #[tool_query(description = "The computers that run one program now: its slots, each with placement (the computer's key, the slot's id, the code it runs and its grants) and terms, whose calls it takes: callers, the accounts named, or null for anyone; labels, the names a call can want it by; and reserved, whether it takes only calls that want one of them. node asks of one computer alone. taking leaves only the slots that take such a call: caller, the account that calls, null for one with no account, and labels, what the call wants. A program that hands its computers work asks this rather than read the terms. In key order of the computers after a key, at most limit (100 if omitted), with next to read on; a page may hold fewer and still have next. A slot whose computer cannot run the program now is not here.", example = crate::examples::slots)]
    Slots {
        program: String,
        node: Option<Vec<u8>>,
        taking: Option<Call>,
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    } = 42,
    /// What the network lets programs do on computers, and what each does on one of them.
    #[ask(Reply::Permits(Vec<Option<Open<Permitted>>>))]
    #[tool_query(description = "What the network lets each of these programs, at most 100, do on computers, in the order asked: grants, what it needs there, with the other programs its node signature may reach (targets), and optional, what it can do without and a computer's owner may let it have besides. Null for a program the network lets run on no computer. With node, the key of one computer, given is what a PlaceWithin names there: all that the program may do there now where it runs there, and what putting it there takes where it doesn't. It is null where node is null, for a computer that is not listed, and while halo still notes what earlier versions of it kept. placed says whether it was put there, also while the computer can't run it, as before it has a core new enough. does is given for whoever still sends Place, its powers alone. What a program does on one computer is for that computer's owner to say.", example = crate::examples::permits)]
    Permits {
        programs: Vec<String>,
        node: Option<Vec<u8>>,
    } = 43,
    /// The network's computers, and whose each is.
    #[ask(Reply::Computers { computers: Vec<Open<Computer>>, next: Option<Vec<u8>> })]
    #[tool_query(description = "Computers that listed themselves here: which says those with these keys (keys), those one account owns (of), or every one (all), in key order after a key, at most limit (100 if omitted), with next to read on. Each has its key; owner, whose it is, null while nobody claimed it; since, the block it came at; beside, the other key of the same computer, null where it has one alone, since a member's node and the halo beside it have a key each; runs, the release its halo says it runs, null where it said none; and lent, how much of it the network may use (share), the most its halo can hold the network to (most), and whether every program there answers everyone in the network (anyone). A key that is not listed is left out. What a computer is called is the name of its key's account in identity.", example = crate::examples::computers)]
    Computers {
        which: Which,
        after: Option<Vec<u8>>,
        limit: Option<u32>,
    } = 44,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Lane(Option<Lane>) = 1,
    Node(Option<Node>) = 3,
    Coordinators(Coordinators) = 17,
    Beside(Option<Vec<u8>>) = 30,
    OpensByLink(Vec<Vec<u8>>) = 38,
    Commands {
        height: u64,
        commands: Vec<Open<ApprovedCommand>>,
        next: Option<(String, String)>,
    } = 39,
    Slots {
        slots: Vec<Open<Working>>,
        next: Option<Vec<u8>>,
    } = 42,
    /// In the order asked, none for a program the network lets run on no computer.
    Permits(Vec<Option<Open<Permitted>>>) = 43,
    Computers {
        computers: Vec<Open<Computer>>,
        next: Option<Vec<u8>>,
    } = 44,
}

/// Who may use a program its computer's owner placed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Callers {
    /// Every account in the network, now and later.
    Everyone = 0,
    /// These, beside whoever may already.
    Named(Vec<AccountNumber>) = 1,
}

/// What `Op::PlaceWithin` answers: where the program stands, and what of it is not in force yet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Placed {
    pub slot: PlacementId,
    /// What its owner lets it do there and the network lets it do on no computer. It has each of these there
    /// as soon as the validators' vote lets it.
    pub waits_for_vote: Vec<Capability>,
}

/// Which computers `Query::Computers` asks for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Which {
    /// Those listed under these keys, at most `MAX_PAGE`.
    Keys(Vec<Vec<u8>>) = 0,
    /// Those one account owns.
    Of(AccountNumber) = 1,
    All = 2,
}

/// A computer that listed itself, by the key its halo signs with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Computer {
    pub key: Vec<u8>,
    /// The account that claimed it, none while nobody did.
    pub owner: Option<AccountNumber>,
    /// The block it was listed at.
    pub since: u64,
    /// The key of the node beside its halo, once each has said so of the other.
    pub beside: Option<Vec<u8>>,
    /// What its halo says it runs, none where it said nothing.
    pub runs: Option<Open<Runs>>,
    pub lent: Open<Lent>,
}

impl Computer {
    /// Whether it opens to each program there what its owner gave that one and nothing more. One whose core is
    /// from before the rows of that opens all that a power can (`given::with_all_that_opens`).
    pub fn holds_each_to_its_own(&self) -> bool {
        let runs = self.runs.as_ref().and_then(Open::read);
        runs.is_some_and(|runs| runs.reads_given.0)
    }
}

/// Who may use a computer and how much of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lent {
    /// What its owner said, none of a kind they set no limit for.
    pub share: Open<Share>,
    /// The most its halo says it can hold the network to, none of a kind it can hold to no limit; null
    /// before it said so, as one does whose release knows no limits.
    pub most: Option<Open<Share>>,
    /// Whether every program there answers everyone in the network.
    pub anyone: Later<bool>,
}

/// One computer as `Query::Node` answers it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Node {
    pub key: Vec<u8>,
    /// The account that claimed the node: it says what the node runs, takes and lets the chain place.
    pub owner: Option<AccountNumber>,
    /// The account the node's own Register asks to claim it.
    pub asks: Option<AccountNumber>,
    pub since: u64,
}

/// A call a slot is asked to take: the labels it wants the slot by, and the account that calls.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Call {
    pub labels: Vec<String>,
    pub caller: Option<AccountNumber>,
}

/// A slot that runs, and whose calls it takes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Working {
    pub placement: Placement,
    pub terms: Terms,
}

/// One slot's terms: the labels a want names it by, whether it takes only wants naming one of
/// them, and the accounts that may call it (anyone when none).
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Terms {
    pub labels: Vec<String>,
    pub reserved: bool,
    pub callers: Option<Vec<AccountNumber>>,
}

impl Terms {
    /// Whether the terms alone take the call. A slot placed before `Op::Place` was may answer more than it
    /// names: `Query::Slots` with `taking` answers for every slot.
    pub fn takes(&self, wanted: &[String], caller: Option<AccountNumber>) -> bool {
        let carried = wanted.iter().all(|label| self.labels.contains(label));
        let named_when_reserved = !self.reserved || !wanted.is_empty();
        let called = match (&self.callers, caller) {
            (None, _) => true,
            (Some(callers), Some(caller)) => callers.contains(&caller),
            (Some(_), None) => false,
        };
        carried & named_when_reserved & called
    }

    /// The label that names `node` itself, where the slot there carries it: a call that names the
    /// computer wants it, since the slot its owner placed asks for it and an older one has none.
    pub fn naming(&self, node: &[u8]) -> Option<String> {
        let label = node_label(node);
        self.labels.contains(&label).then_some(label)
    }
}

pub fn node_label(node: &[u8]) -> String {
    format!("node={}", abi::hex(node))
}

/// What the network lets one program do on computers, where their owners say yes to it.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Permitted {
    /// What it needs, without which no computer runs it.
    pub grants: Grants,
    /// What it is handed besides, on each computer that takes it.
    pub optional: Vec<Capability>,
    /// What an `Op::Place` names of it on the computer the question names, empty where it names none.
    pub does: Vec<Capability>,
    /// Whether it was put on that computer, also while the computer can't run it.
    pub placed: bool,
    /// What an `Op::PlaceWithin` names of it there: all its owner gave it where it was put there, and what
    /// putting it there takes where it was not. None where the question names no computer, and from a network
    /// whose halo is from before that op or still notes what the one before kept.
    pub given: Later<Option<Open<Given>>>,
}

/// A command as a person approves it. What the computer starts is this and nothing else.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Command {
    /// An absolute path on that computer, as is `parts` and `folder`.
    pub file: String,
    /// What the file is started with, after itself.
    pub words: Vec<String>,
    /// The folder of the rest of it, where it is more than one file.
    pub parts: Option<String>,
    /// The checksum the computer finds as it starts it (`abi::role::halo::Approved`). With none nothing
    /// starts, and the program is told the one that is there.
    pub sha256: Option<[u8; 32]>,
    /// Its home, and the one place it writes.
    pub folder: String,
    /// The TCP ports it reaches on the internet, 53 among them where it resolves names.
    pub connect: Vec<u16>,
}

impl Command {
    /// The file and its words as a person reads them: in quotes where one would read as several, or as
    /// none.
    pub fn line(&self) -> String {
        let each = std::iter::once(&self.file).chain(&self.words);
        let quoted = each.map(|word| {
            let reads_as_one = !word.is_empty() & !word.contains([' ', '"', '\'', '\\']);
            match reads_as_one {
                true => word.clone(),
                false => format!("{word:?}"),
            }
        });
        quoted.collect::<Vec<_>>().join(" ")
    }

    pub fn ports(&self) -> String {
        let ports: Vec<String> = self.connect.iter().map(u16::to_string).collect();
        ports.join(", ")
    }
}

/// A command one program may start on a computer, the person who approved it, and the block they did in,
/// by which one approval is told from another that says the same.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ApprovedCommand {
    pub program: String,
    pub name: String,
    pub command: Command,
    pub by: AccountNumber,
    pub at: u64,
    /// The one place on the computer's own network it reaches, as the card named it.
    pub reaches: Later<Option<String>>,
}

/// The slots an op took off a node, and whether more are left for the same op sent again.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Removed {
    pub slots: Vec<PlacementId>,
    pub more: bool,
}

/// The halo role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::HALO);
    const BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
    const OPTIONAL: &'static [Feature] = &[
        Feature {
            name: "joining",
            without: "no computer joins by an invite here, and nobody can take one out",
            asked: &["op Claim", "op RegisterInvited", "op TakeOut"],
        },
        Feature {
            name: "owners",
            without: "only the network puts programs to work on computers here, and nobody puts one on their own",
            asked: &["op Place"],
        },
        Feature {
            name: "giving",
            without: "a computer's owner is not told which programs one acts in as their computer, nor which folders and servers it opens there",
            asked: &["op PlaceWithin"],
        },
        Feature {
            name: "commands",
            without: "nobody can approve a command that a program runs on their computer",
            asked: &["op ApproveCommand", "query Commands"],
        },
        Feature {
            name: "reaching",
            without: "nobody can let a command on their computer reach a place on that computer's own network",
            asked: &["op ApproveCommandThatReaches"],
        },
        Feature {
            name: "permitting",
            without: "an update can't bring with it what its program newly needs on computers",
            asked: &["op Permit"],
        },
        Feature {
            name: "leaving",
            without: "a computer can't take itself off the list",
            asked: &["op Leave"],
        },
        Feature {
            name: "beside",
            without: "a node and the halo beside it aren't known to be one computer",
            asked: &["op Beside", "query Beside"],
        },
        Feature {
            name: "lacking",
            without: "a computer can't say which programs it is unable to run, and why",
            asked: &["op Lacks"],
        },
        Feature {
            name: "lending",
            without: "a computer can't say how far it can hold the network to a limit",
            asked: &["op Lends"],
        },
        Feature {
            name: "logs",
            without: "nobody reads from here what a program logs on a computer",
            asked: &["op LogRead"],
        },
    ];
}

/// A lane the network is founded with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Founded {
    pub name: String,
    pub cap: Class,
    pub pinned: bool,
}

/// What a founding hands whoever fills the role: its lanes in order from id 0, then what each program
/// may do on computers. The `Coordinators` the founder's node held may follow, list and sequence.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Genesis {
    pub lanes: Vec<Founded>,
    pub grants: Vec<(String, Grants)>,
    pub optional: Vec<(String, Vec<Capability>)>,
    /// Read past, and written empty: who may use a program on a computer is what its owner says as they
    /// place it. Params written before that was so name programs here, and the `Coordinators` stand behind.
    pub for_owners: Vec<(String, bool)>,
}
