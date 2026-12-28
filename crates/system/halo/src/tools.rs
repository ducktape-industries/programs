//! What halo tells an agent of its ops and queries. Both enums are the halo role's, defined in
//! abi, so markers carry each variant's words and a working value of it.
use ::program::schema::Return;
use ::program::tools::{Described, Tool, example};

use crate::{Capability, Class, Coordinator, Grants, Op, Query, Terms};

pub const ENDS: &str = "\
    Open at_once\nSet at_once\nClose at_once\nRegister at_once\nLeave at_once\n\
    Unplace at_once\nClaim at_once\nPlaceOn at_once\nTerms at_once\n\
    Optional at_once\nGrants at_once\nAllow at_once\nAttach at_once\n\
    PlacersOf at_once\nUnlist at_once\nCoordinators at_once\nHears at_once\n\
    Lacks at_once\nCarryOn at_once\nFollow at_once\nChangeAllowed at_once\n\
    ChangeTerms at_once\nChangeGrants at_once\nChangeOptional at_once\n\
    ChangeCoordinators at_once\nStartAgain at_once\nPlaceFor at_once\n\
    ForOwners at_once\nLendTo at_once\nTakeOut at_once\nBeside at_once\n\
    RegisterInvited at_once\n";

pub(crate) struct Ops;

pub(crate) struct Queries;

fn op(variant: &'static str, description: &'static str, value: Op) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: "",
        deprecated: None,
    }
}

fn query(variant: &'static str, description: &'static str, value: Query) -> Tool {
    answered(variant, variant, description, value)
}

fn answered(
    variant: &'static str,
    reply: &'static str,
    description: &'static str,
    value: Query,
) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply,
        deprecated: None,
    }
}

fn lane() -> String {
    "files".into()
}

fn node_key() -> Vec<u8> {
    vec![7; 32]
}

impl Described for Ops {
    const RETURNS: &'static [Return] = <crate::Contract as ::program::Interface>::RETURNS;
    const ABOUT: &'static str = "What the network's machines can actually do. Before saying the network can't do something, look here: each node lists what its computer offers (http, a shell, a screen, input and the like) and which programs' off-chain code it runs (egress, compute, workspace, model and others); the toolchains a node builds with are its compute offer's and its provider accounts are model's. What a computer does for the network is the programs placed on it (Placements, by its key), while Hosting says what it is allowed to do. A computer that something is wrong with is looked after here too: this program's guide says how under ## When a computer is in trouble, and its owner, an agent of theirs or whoever they lend it to has it start again with StartAgain. A node's owner places and unplaces programs on it here, and the validators' vote lets an account decide on its own which computers run one program, such as compute for the network's builds, with no vote each time (PlacersOf). What every halo runs: the lanes halo carries (a name with a wire id, the class its streams are served at most, whether it is served and whether the founding pinned it), the nodes that list themselves by their own key with what each one's computer can do, and the slots placed on them, each running the code its program runs on chain (the programs roster's), with its grants. A lane opens, changes or closes by the validators' vote or by the program its name is namespaced under. Each node's owner switches it by op: which programs it runs (PlaceFor for the owner and their agents, or for some accounts alone, PlaceOn, and Unplace), what each does there and what is in its way (Does, one read), whom it lends every computer of its own to beside its agents (LendTo), which grants it takes, shell included (ChangeAllowed adds or takes back one, Allow replaces the whole list; a new node takes every default grant but shell), and whether the chain places on it too (Attach; off on a new node). Where the owner attached the node, each program's placers (PlacersOf) and the validators' vote place, unplace and rule terms as well. A node leaves the list by its own key (Leave), or its owner or the validators' vote take it off (Unlist), so one whose key is lost leaves too. That takes a computer off this list alone. TakeOut takes one out of the network whole, sold, broken or no longer wanted, as one op of its own key, its owner or the validators' vote: off this list, out of valset's Members, and out of what every program kept of it. Which computers belong, listed here or not, is valset's Members. Someone's computer that asks to join the network is on this list already and becomes theirs when they claim it (Claim); one that came by a line they made for themselves is theirs at once. One that came by such a line, theirs or an agent's, starts by itself, as it becomes its owner's, what the vote has work for owners (ForOwners), such as the workspace the owner's agents run commands in; on any other its owner switches each on (PlaceFor). A claim gives the node's key an account of its own, which halo manages and stops when the node leaves the list.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Open",
                "List name, 1 to 64 printable ASCII bytes not listed yet, at the next id, served and not pinned. An id is handed out once, in order from 0; a lane opened after 254 has 255, which all such share, and is reached by its name.",
                Op::Open {
                    name: lane(),
                    cap: Class::Member,
                },
            ),
            op(
                "Set",
                "Change a listed lane's cap and whether it is served; its id stays. A pinned lane is never paused.",
                Op::Set {
                    name: lane(),
                    cap: Class::Client,
                    enabled: true,
                },
            ),
            op(
                "Close",
                "Unlist a lane; its id is never handed out again. A pinned lane is never closed.",
                Op::Close { name: lane() },
            ),
            op(
                "Register",
                "List the signing key as a node and ask an account to claim it as its owner; listed already, the owner stays until the asked account claims it, and it keeps its since. A new node takes every default grant but shell and loopback and does not let the chain place on it, until its owner says otherwise with Allow and Attach.",
                Op::Register { owner: 15 },
            ),
            op(
                "RegisterInvited",
                "List the signing key as a node by the invite it brought (identity's InviteNode), as a computer does itself when somebody runs on it the line that invite is in. Where the person it is for made it, the computer is theirs at once and its key gets its account, named name, in the same op, which uses the invite up. Where somebody else made it, an agent of theirs too, the computer asks: it stands in Asking under name until they claim it, and that claim uses the invite up. name is what the computer calls itself, 1 to 255 bytes. invite is the invite's key and proof its secret's Ed25519 signature, under identity's INVITE_NAMESPACE, over InviteUse { network, the Ed25519 scheme, the signing key }. It is refused whole, saying why, where no such invite stands, where it was made for a person, where the proof does not verify and where another account owns the node; it, or the claim, where the key held an account before, so none comes to anybody with something running on it. The new owner's computer takes every default grant but shell and loopback, does not let the chain in, and starts what ForOwners says starts by itself, with the grants that needs.",
                Op::RegisterInvited {
                    name: "shed".into(),
                    invite: vec![9; 32],
                    proof: vec![0; 64],
                },
            ),
            op(
                "Leave",
                "Unlist the signing key with the slots on it and their terms, a page of slots at a time: it answers the slots it took away and whether more remain, and while more do the key stays listed and Leave again goes on. Once it is off the list, the account identity keeps for the key at halo's word stops acting, so the key signs nothing more, and every program that hears (Hears) clears what it kept of the computer. Its membership in valset stays; TakeOut gives up both.",
                Op::Leave,
            ),
            op(
                "Unplace",
                "Take a slot away with its terms: the node's owner, the node's own key, or, on a node its owner attached, the program's placers or the validators' vote. One taken away already changes nothing.",
                Op::Unplace { id: 3 },
            ),
            op(
                "Claim",
                "Claim a node whose Register asks your account, as a person's own computer does once it is told to join: node is its key, which Nodes lists with that account as asks, so nobody need be asked for it. You become its owner, who switches what it runs (PlaceFor), the grants it takes and whether the chain places on it. Its slots stay. One that brought an invite uses it up here, gets its account by the name it calls itself and starts what ForOwners says starts by itself, for you, your agents and whoever you lend your computers to; Asking says so of it beforehand (starts). That claim is refused where the invite was used or withdrawn meanwhile: Unlist turns the computer away. halo then has identity give the node's key an account of its own that halo manages, if the key never held one, so the node writes as that account. The node's owner may claim it again, which only gives the key its account. Without an invite a refusal from identity never fails the claim: ask Writes for the account the node got, or why it got none.",
                Op::Claim { node: node_key() },
            ),
            op(
                "PlaceOn",
                "Run a program's live code on a listed node within the program's grants row: its owner, or, on a node its owner attached, the program's placers or the validators' vote. A slot its owner places takes calls only from the owner, and only from a want naming the node's own label node=<key hex>. Optionally one folder name under the node's own root that its process and workdir act in (the program's name if none). Refused when the program has no grants row, or when the node takes none of a grant the row names (its owner's grants within what its computer can do), saying why where the computer told (Lacks). A second PlaceOn of the same program on that node keeps its id and terms, and one naming the folder it runs in already changes nothing. Where the sender both owns the node and is admitted by the chain there, it places for the chain. Where the owner allows loopback and the program is offered it (Optional), the owner alone places it. To place it for some accounts alone, send PlaceFor.",
                Op::PlaceOn {
                    node: node_key(),
                    program: "ducktape-industries/compute".into(),
                    folder: None,
                },
            ),
            op(
                "PlaceFor",
                "Switch a program on on one computer, or change whom it answers there, in one op. callers null: the computer's owner, every agent of theirs whenever it was made, and whoever they lend their computers to (LendTo), which only a program the vote has work for owners takes (ForOwners). A list: those accounts alone, so name the owner too where the owner calls it. Nobody else may call it at any moment, also where the sender is one the chain lets place there, whose PlaceOn would open it to everyone. The same senders as PlaceOn; the owner's own allows the grants the program needs with it. A new slot takes only a want naming the node's own label node=<key hex> and works in the folder named as the program; one that stands keeps its id, labels and folder. Refused, with the computer's own reason, where it cannot do what the program needs. Unplace switches it off.",
                Op::PlaceFor {
                    node: node_key(),
                    program: "ducktape-industries/workspace".into(),
                    callers: None,
                },
            ),
            op(
                "Terms",
                "Rule one slot's terms, or clear them: the labels a want names it by, whether it takes only wants naming one of them (reserved), and the accounts that may call it (anyone when none). On a node its owner attached, the program's placers or the validators' vote rule them whole; the node's owner changes only who may call, to one or more accounts. It names whole whom the slot takes, so one that took its computer's owner's agents and whom they lend to (PlaceFor with callers null) takes only the accounts named from then on. ChangeTerms changes one label or caller and leaves the rest.",
                Op::Terms {
                    id: 3,
                    terms: Some(Terms {
                        labels: vec!["host=a".into()],
                        reserved: false,
                        callers: None,
                    }),
                },
            ),
            op(
                "Optional",
                "Name the grants a program's halo code is handed beyond the ones its grants row names, on each node that takes them, or none to clear them: the validators' vote only. A node that takes none of them still runs the code with its own grants. loopback, the right to call the servers that listen only inside a computer, is offered here and never in Grants: the program is handed it only where the computer's owner allows it and placed the program. Where an owner allows it and somebody else placed the program, offering it takes that slot away, and the program hears so (Hears). ChangeOptional adds and takes back one and leaves the rest.",
                Op::Optional {
                    program: "ducktape-industries/workspace".into(),
                    grants: vec![Capability::Screen, Capability::Input],
                },
            ),
            op(
                "Grants",
                "Set a program's grants row, or none to clear it: the grants its node code is handed and the other programs, by name, its node signature may reach besides its own. The validators' vote only. A node runs a slot only while its program has a row, and every node the program runs on must take every grant named. Clearing is refused while the program still runs in a slot. No row names loopback, which each computer's owner gives or doesn't: Optional offers it. ChangeGrants adds and takes off one and leaves the rest.",
                Op::Grants {
                    program: "ducktape-industries/compute".into(),
                    grants: Some(Grants {
                        grants: vec![Capability::Process, Capability::Submit],
                        targets: vec!["blobs".into()],
                    }),
                },
            ),
            op(
                "Allow",
                "Replace the whole list of grants a node takes, shell included: its owner only, and one it leaves out is taken back. To add one, send ChangeAllowed. A node takes the grants its owner allows that its computer can do; a slot whose code needs a grant its owner no longer allows is taken away, and the answer names each one. ChangeAllowed leaves the rest as it is, and says what loopback does.",
                Op::Allow {
                    node: node_key(),
                    grants: vec![Capability::Process, Capability::Workdir, Capability::Submit],
                },
            ),
            op(
                "Attach",
                "Turn on or off whether the chain places on a node: its owner only. On, each program's placers and the validators' vote place, unplace and rule terms there beside the owner; off, only the owner does: slots already placed stay, each back on the owner's terms (calls from the owner alone, by the node's own label). On again, each slot answers whom it did before, save one the owner ruled anew meanwhile, and none where the computer went to another owner.",
                Op::Attach {
                    node: node_key(),
                    attached: true,
                },
            ),
            op(
                "PlacersOf",
                "Let accounts decide on their own, with no vote each time, which computers run one program (compute for builds): they place and unplace it and rule its terms on every node whose owner attached it. Names the ownership policy that admits them, which ownership's Create makes, or none, which leaves it to the vote again. By the validators' vote or that program itself.",
                Op::PlacersOf {
                    program: "ducktape-industries/compute".into(),
                    policy: Some(150),
                },
            ),
            op(
                "Unlist",
                "Take a computer off halo's list, by its key, with the slots on it and their terms: off that list alone. One that is a member of the network stays one: TakeOut takes it out of the network whole, this with it. It goes as Leave does, a page of slots at a time: it answers the slots it took away and whether more remain, and while more do the node stays listed and Unlist again goes on. Its owner, or the account it asks while it has no owner, who so turns away a computer that is not theirs; or the validators' vote, so a node whose key is lost still leaves the list. Once it is off the list, its key's account stops acting, and every program that hears (Hears) clears what it kept of the computer.",
                Op::Unlist { node: node_key() },
            ),
            op(
                "TakeOut",
                "Take a computer out of the network whole, by its key, wherever the network knew it: it gives up its membership and its votes in valset as its own Leave there would, it goes off halo's list with its slots and their terms, its key's account stops acting, and every program that asked to hear is told in the next block, so each clears what it kept of the computer: the logins and the secrets' values it kept, its build offer, what agents reach there. One op is enough: past a page of slots halo books the rest itself. Its own key, the account that owns it on halo's list (NodesOf) or the validators' vote may send it, so one that was sold, lost or broke goes from any device its owner signs on, a seat in valset with it. A computer that keeps the chain runs a halo beside its node, each with a key of its own (valset's Members has the one, Nodes the other): either key names the whole computer, once each has said so of the other (Beside). A key its person put on an account of theirs stays there until they send identity's RemoveKey. What valset refuses refuses all of it: the last validator, or a seat a voted version about to begin counts on. It is final for the key: the computer comes back only under a new one. It stops nothing on the computer itself, which its node does. To keep the computer in the network and only stop lending it, send Leave or Unlist; to keep it lending and only give up its seat, send valset's Leave.",
                Op::TakeOut { node: node_key() },
            ),
            op(
                "Beside",
                "The signing key says which other key is of the same computer: a node that keeps the chain runs a halo beside itself with a key of its own, and nothing else tells the network that the two are one. It holds once each of the two has said so of the other, and from then on TakeOut of either takes out both, by the key of either. A node and its halo send it by themselves as they start; the last word of a key stands, and it goes with the computer. The key of a computer on halo's list or of a member of valset, for itself.",
                Op::Beside {
                    key: vec![0x0b; 32],
                },
            ),
            op(
                "Coordinators",
                "Name the coordinators the network's nodes meet at, the whole list: each a 32-byte node key and the host:port it takes halo links on over UDP, at most 100, no key twice; an empty list names none. Each node keeps a link to every one listed and is introduced through them to the nodes it has no direct link to. The sequence goes up by one. The validators' vote only. ChangeCoordinators lists and takes off one and leaves the rest.",
                Op::Coordinators {
                    list: vec![Coordinator {
                        key: node_key(),
                        at: "coordinator.example.org:9100".into(),
                    }],
                },
            ),
            op(
                "Hears",
                "A program names, for itself, the op of its own it hears by when a node takes less of its work, as that op's tag: its place among the program's ops. The op's fields are the node's key and a limit, a u64. Each time a node stops running the program, because its slot was taken away, its computer no longer offers a grant the program needs or the node told it cannot run the program's code, and each time a slot it keeps loses a grant it ran with or has its terms changed, the scheduler runs that op on the program in the next block with the node's key and a page's limit, so the program gives back what it handed that node and refuses what no node takes any more. It runs too once a node is off halo's list, on every running program that named one, whether or not the node ran it, so the program clears what it kept of the computer. The op reads halo to tell them apart: a node that still holds the slot has lost none of its calls, and one that Node no longer answers is gone for good. So the op says ok where it finds nothing to do. It comes from halo, not from the program itself, so the op must take halo as its sender. The last name stands.",
                Op::Hears { lost: 13 },
            ),
            op(
                "Lacks",
                "Say why the signing node's computer can do none of a grant, or not all of one it takes (a shell it cannot confine), one sentence for each, the whole list: PlaceOn's refusal then says it to whoever places there, and Lacks answers it. The node's own halo sends it after it tells what its computer can do, which clears what was said before.",
                Op::Lacks {
                    grants: vec![(
                        Capability::Process,
                        "bwrap is not on this computer's PATH".into(),
                    )],
                },
            ),
            op(
                "CarryOn",
                "The next page of what halo's rows from earlier builds need. An upgrade starts it and halo books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account.",
                Op::CarryOn,
            ),
            op(
                "Follow",
                "Move the next page of a renamed program's slots to the id it runs under, given that id. halo books it itself until every slot has moved, so nobody needs to send it; any account may, and once they have it does nothing.",
                Op::Follow {
                    program: "ducktape-industries/compute".into(),
                },
            ),
            op(
                "ChangeAllowed",
                "Add grants to those a node takes and take some back, and leave the rest as they are: its owner only. Adding loopback lets each program the owner placed there that is offered it (Optional) call the servers that listen only inside that computer, whatever they are, and takes away the slot of one that is offered it and that somebody else placed, for the owner to place anew; nobody but the owner gives it, and it goes when the computer changes hands. One allowed already, or not allowed, changes nothing. As with Allow, a slot whose code needs a grant its owner no longer allows is taken away, and the answer names each one.",
                Op::ChangeAllowed {
                    node: node_key(),
                    add: vec![Capability::Shell],
                    remove: vec![Capability::Input],
                },
            ),
            op(
                "ChangeTerms",
                "Change one slot's terms label by label and caller by caller and leave the rest as they are; reserved null keeps it. Who may change what is as for Terms. Refused when it takes a caller off a slot anyone may call, which lists none, and when it takes one off that the slot takes for its computer's owner (PlaceFor), whom LendTo or a PlaceFor that names the callers leaves out.",
                Op::ChangeTerms {
                    id: 3,
                    add_labels: vec!["host=a".into()],
                    remove_labels: Vec::new(),
                    reserved: None,
                    add_callers: vec![21],
                    remove_callers: Vec::new(),
                },
            ),
            op(
                "ChangeGrants",
                "Add grants and targets to a program's grants row and take some off it, and leave the rest as they are; a program with no row gets one, unless the change only takes off. The validators' vote only, refused as Grants is where a node the program runs on takes none of a grant added.",
                Op::ChangeGrants {
                    program: "ducktape-industries/compute".into(),
                    add: Grants {
                        grants: vec![Capability::Submit],
                        targets: vec!["blobs".into()],
                    },
                    remove: Grants::default(),
                },
            ),
            op(
                "ChangeOptional",
                "Add grants to a program's optional ones (Optional) and take some back, and leave the rest as they are: the validators' vote only.",
                Op::ChangeOptional {
                    program: "ducktape-industries/workspace".into(),
                    add: vec![Capability::Screen],
                    remove: Vec::new(),
                },
            ),
            op(
                "ChangeCoordinators",
                "List coordinators the network's nodes meet at and take others off by key, and leave the rest as they are; one listed already is listed at the address named now. The sequence goes up by one where the list changes. The validators' vote only.",
                Op::ChangeCoordinators {
                    add: vec![Coordinator {
                        key: node_key(),
                        at: "coordinator.example.org:9100".into(),
                    }],
                    remove: Vec::new(),
                },
            ),
            op(
                "StartAgain",
                "Have a computer start its halo again, with the node that runs it, when only a new start ends what ails it: node is its key, which Nodes lists. The node's owner sends it, or an agent of theirs, or whoever they lend their computers to (LendTo) with the agents of those, and no person has to say yes first. It needs no program there and no shell, so it works where the owner switched those off. What pauses for some seconds is the halo's own work: agents' answers, of which one it is in the middle of is asked again, new calls, and word of how its runs go. Commands and builds already running there go on, and it finds them again once it is back. Where the computer is the network's only validator (valset's Validators), no block comes until then. Read its log first, since a new start empties it, and look for the cause: this guide's ## When a computer is in trouble says how. The op applies at once and the computer does it as it hears of that block, or, where its own node no longer follows the network, once the next epoch closes, as another computer's word needs that proof. A node's /v1/health says that it is back: build.started_ms of the node that answers, since_ms of another one under halo. Then tell the owner, where they will see it, that you started it again and why. It reaches no computer that is off, asleep or without a network, nor one whose halo is down. One that runs a release from before this op is refused, and its person starts it there.",
                Op::StartAgain { node: node_key() },
            ),
            op(
                "ForOwners",
                "Have a program work for a computer's owner, their agents and whoever they lend their computers to: PlaceFor then switches it on for them with callers null. starts true also starts it by itself, with the grants it needs, on each computer that comes to its owner by an invite for a computer from then on, at once or as they claim it; false leaves that to the owner, and null takes the program off. Computers owned before stay as they are either way, and one whose owner switched it off is not switched on again. The validators' vote only: it says what agents may do on every computer added after it.",
                Op::ForOwners {
                    program: "ducktape-industries/workspace".into(),
                    starts: Some(true),
                },
            ),
            op(
                "LendTo",
                "Lend every computer you own, now and later, to more accounts, or to some no longer. Each may then use what runs there for its owner (PlaceFor with callers null) and have a computer start again (StartAgain), as your own agents may with nothing said, and so may every agent it manages. While one starts again, for some seconds, its agents answer nobody, and where it is a network's only validator that network makes no block. Use it for an agent that manages itself, as the first team of a network does, and for another person. It says it of the sender's own computers: a person you ask for theirs signs it themselves (approvals AskFrom), and your why tells them both. One lent to already, or not lent to, changes nothing.",
                Op::LendTo {
                    add: vec![17],
                    remove: Vec::new(),
                },
            ),
        ]
    }
}

impl Described for Queries {
    fn tools() -> Vec<Tool> {
        vec![
            query(
                "Lanes",
                "Every listed lane, in id order: its name, id, cap, whether it is served and pinned, and the block that opened it.",
                Query::Lanes,
            ),
            query(
                "Lane",
                "One lane by name, or null when none is listed under it.",
                Query::Lane { name: lane() },
            ),
            query(
                "Nodes",
                "The computers that listed themselves with halo, everybody's, in key order after a key, at most limit (100 if omitted), with next to read on; one account's alone are NodesOf's to list, by its number as owner. It is not who belongs to the network: valset's Members answers that, and a member that runs no halo is not here.",
                Query::Nodes {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Node",
                "One node by key, or null.",
                Query::Node { key: node_key() },
            ),
            query(
                "Placements",
                "The slots on one node in id order after an id, each with its program's code in the programs roster and its grants (whose calls it takes is in Terms), at most limit (100 if omitted), with next to read on.",
                Query::Placements {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Placement",
                "One slot by id with its program's code in the programs roster and its grants, or null.",
                Query::Placement { id: 3 },
            ),
            query(
                "Terms",
                "One slot's terms as its owner or the chain ruled them: whose calls it takes (callers, null for anyone's), its labels and whether it takes only calls that want one of them (reserved). Null where none are ruled: it takes anyone's. A slot that works for its computer's owner names nobody here for that: Does says whom each answers, and Takes whether it takes one account.",
                Query::Terms { id: 3 },
            ),
            query(
                "Machine",
                "The grants a node's computer can do as it told them, or null: it told none, and can do every grant but screen and input.",
                Query::Machine { key: node_key() },
            ),
            answered(
                "NodesOf",
                "Nodes",
                "The nodes one account owns, in key order after a key, at most limit (100 if omitted), with next to read on.",
                Query::NodesOf {
                    owner: 40,
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Optional",
                "The grants a program's halo code is handed beyond its own on each node that takes them, empty when the vote named none.",
                Query::Optional {
                    program: "ducktape-industries/workspace".into(),
                },
            ),
            query(
                "Grants",
                "A program's grants row: the grants its node code is handed and the other programs its node signature may reach, or none when the vote set none.",
                Query::Grants {
                    program: "ducktape-industries/compute".into(),
                },
            ),
            query(
                "Hosting",
                "What one node's owner rules for it: the node, whether the chain places on it, the grants its owner allows (allowed) and those of them its computer can do (takes): one in allowed and not in takes is what this computer cannot do, however it is set up; null for an unlisted key. What the computer does for the network is the programs on it, which Placements answers.",
                Query::Hosting { key: node_key() },
            ),
            query(
                "PlacersOf",
                "Each program's placers policy in program order after a program, at most limit (100 if omitted), with next to read on.",
                Query::PlacersOf {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "GrantsOf",
                "Each program's grants row (the grants its node code is handed and the other programs its node signature may reach) in program order after a program, at most limit (100 if omitted), with next to read on: the programs a node can host.",
                Query::GrantsOf {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "SlotsOf",
                "The slots of one program, on every computer that runs it (those its grants row admits; the slots of one computer are Placements', by its key as node), each with its node, id, code and grants (whose calls it takes is in Terms), in node key order after a node key, at most limit (100 if omitted), with next to read on. A slot keeps its id when it is placed again on the same node, and a new slot gets a higher id than every slot before it.",
                Query::SlotsOf {
                    program: "ducktape-industries/compute".into(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "SlotOf",
                "One program's slot on one node, by node key, if its grants row admits it: its id, code and grants (whose calls it takes is in Terms); null for none.",
                Query::SlotOf {
                    program: "ducktape-industries/compute".into(),
                    node: vec![0x7d; 32],
                },
            ),
            query(
                "PlacedSlot",
                "One program's slot on one node, by node key, whether the node can run it now or not: its id, folder, who placed it and since when; null once it is taken away, or where none was placed. Read it for what a node keeps in its slot, which outlasts a while it cannot run; SlotOf says whether it runs.",
                Query::PlacedSlot {
                    program: "ducktape-industries/compute".into(),
                    node: vec![0x7d; 32],
                },
            ),
            query(
                "Beside",
                "The other key of the computer this key is of: a member's node and the halo it runs beside itself have a key each, and this names the one by the other, once each has said so (the op Beside). Null for a computer with one key, or one of whose two has not said so yet.",
                Query::Beside { key: node_key() },
            ),
            query(
                "OpenSlot",
                "The newest of one program's slots that take everyone's calls: the slot with the highest id whose terms take a call from anyone that names no label. A slot the validators' vote or the program's placers place is open to everyone; one its node's owner places is not, until they rule its terms so. Null for none. Read it for the one computer the whole network trusts with something, never for where a program runs now: the slot is answered while its node is off or cannot run the program too, and SlotOf, with the slot's node, says whether it runs there.",
                Query::OpenSlot {
                    program: "ducktape-industries/compute".into(),
                },
            ),
            query(
                "Coordinators",
                "The coordinators the network's nodes meet at, each a node key and the host:port it takes halo links on over UDP, and the list's sequence, which goes up by one with each change and never goes back.",
                Query::Coordinators,
            ),
            query(
                "Writes",
                "Whether a listed node can write to the chain: the account its key acts as, or why it acts as none, such as identity's refusal of the last Claim or an account that stopped; both null until its owner claims it, and null for an unlisted key.",
                Query::Writes { key: node_key() },
            ),
            query(
                "Unrunnable",
                "The slots on one node whose program's live code the node told it cannot run, each with its id, program, code and why, in id order after an id, at most limit (100 if omitted), with next to read on. No other listing answers such a slot and no work is handed there until the program's code changes or the node is started again: read this when a slot placed on a node is missing from Placements.",
                Query::Unrunnable {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Running",
                "What each listed node's halo says it runs, in node key order after a key: the commit it was built from (null where the build names none), the voted core it became (null when it runs a binary a person put there, or inside its node), and the highest protocol version it executes, at most limit (100 if omitted), with next to read on. A node whose halo has said nothing is absent.",
                Query::Running {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Asking",
                "The computers that wait for one account to say they are its own, in key order after a key, at most limit (100 if omitted), with next to read on: each by its key, since when it is listed, the name it calls itself where it came by an invite (null for one that said none), and starts, whether claiming it also starts there what ForOwners says starts by itself, as on each that came by an invite. Each came in naming that account and nobody owns it yet, so nothing runs on it. The account takes one with Claim, or turns it away with Unlist.",
                Query::Asking {
                    account: 40,
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Lacks",
                "What one computer cannot do and why, as it told, by node key: each grant with the sentence that says what is missing there, such as a package to install. Empty where it told nothing. Read it before you say that a computer cannot run something, and pass the sentence on.",
                Query::Lacks { key: node_key() },
            ),
            query(
                "Does",
                "What one computer does and could do, one read: each program the vote lets run on nodes and that runs on this network, in program order after a program, at most limit (100 if omitted), with next to read on. stands is its slot there, null while it is switched off: whom it answers (callers, null for anyone; for_its_owner, the computer's owner, their agents and whom they lend to) and why the computer cannot run its code (unrunnable). lacks is what it needs that the computer cannot do, each with the computer's reason or null where it gave none, and kept_back what the owner does not allow yet, which the owner's PlaceFor allows. One that stands runs where lacks, kept_back and unrunnable say nothing; one in lacks for a part it cannot do runs without it. for_owners says PlaceFor takes callers null for it. Empty for an unlisted key.",
                Query::Does {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Takes",
                "Whether one slot takes a call: caller the account that calls, null for one with no account, and labels what the call wants. By its terms (Terms), or as one it takes for its computer's owner, who has every agent of theirs and whoever they lend their computers to call it too. False for a slot that is gone. A program that hands its nodes work asks this rather than read Terms.",
                Query::Takes {
                    id: 3,
                    labels: vec![crate::node_label(&node_key())],
                    caller: Some(21),
                },
            ),
            query(
                "ForOwners",
                "Whether a program works for a computer's owner and their agents by the vote's word, and then whether it starts by itself on each computer that comes to its owner by an invite for a computer; null for one that does not.",
                Query::ForOwners {
                    program: "ducktape-industries/workspace".into(),
                },
            ),
            query(
                "LentTo",
                "The accounts one owner lends each computer of theirs to, in number order after an account, at most limit (100 if omitted), with next to read on. The agents the owner manages may use them with no line here, and so may the agents each account here manages.",
                Query::LentTo {
                    owner: 40,
                    after: None,
                    limit: Some(20),
                },
            ),
        ]
    }
}
