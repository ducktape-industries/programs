//! What halo tells an agent of its ops and queries. Both enums are the halo role's, defined in
//! abi, so markers carry each variant's words and a working value of it.
use ::program::schema::Return;
use ::program::tools::{Described, Tool, example};

use abi::open::Open;

use crate::{Capability, Class, Command, Coordinator, Grants, Op, Query, Share, Terms};

pub const ENDS: &str = "\
    Open at_once\nSet at_once\nClose at_once\nRegister at_once\nLeave at_once\n\
    Unplace at_once\nClaim at_once\nPlaceOn at_once\nTerms at_once\n\
    Optional at_once\nGrants at_once\nAllow at_once\nAttach at_once\n\
    PlacersOf at_once\nUnlist at_once\nCoordinators at_once\nHears at_once\n\
    Lacks at_once\nCarryOn at_once\nFollow at_once\nChangeAllowed at_once\n\
    ChangeTerms at_once\nChangeGrants at_once\nChangeOptional at_once\n\
    ChangeCoordinators at_once\nStartAgain at_once\nPlaceFor at_once\n\
    ForOwners at_once\nLendTo at_once\nTakeOut at_once\nBeside at_once\n\
    RegisterInvited at_once\nAllowProgram at_once\nOpenByLink at_once\n\
    ApproveCommand at_once\nTakeBackCommand at_once\nLimitUse at_once\n\
    Lends at_once\n";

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
    const ABOUT: &'static str = "The network's computers: whose each one is, what it can do, and which programs work there for what no block can do, such as running commands, building code, answering AI models and reaching the web. Reach for it when somebody asks whether a computer of theirs can do something, wants one used for something, wants to add, lend, restart or remove one, or says that one does not answer. NodesOf lists a person's computers and Does answers in one read what one does, what it lacks and why: read it before you say what a computer can do. No program uses the internet, keeps keys, runs commands, or opens a folder, a shell, the screen or the keyboard of a computer before its owner said yes to that program and that power (AllowProgram), so a new computer runs nothing. PlaceFor then puts a program to work there for its owner and their agents, Unplace takes it off; the owner signs most of it, and the validators' vote what works for everyone. Not here: commands and files on a computer are workspace's, the toolchains it builds with compute's, AI accounts model's, and who validates valset's, whose guide also says how a network is reached from outside (## Opening the network to the public). The guide has ## Put a program to work on a computer, ## Bring a computer in and ## When a computer is in trouble.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Open",
                "List a lane, a name under which a program's node code answers over halo: 1 to 64 printable ASCII bytes not listed yet, served and not pinned. The validators' vote, or the program the name is namespaced under (<program>/<name>), which opens its own as it starts, so nobody has to send it by hand. cap is the class its streams are served at most. It takes the next id, and an id is handed out once, in order from 0; a lane opened after 254 has 255, which all such share, and is reached by its name.",
                Op::Open {
                    name: lane(),
                    cap: Class::Member,
                },
            ),
            op(
                "Set",
                "Change a listed lane's cap and whether it is served; its id stays. A pinned lane is never paused. Whoever may Open that name.",
                Op::Set {
                    name: lane(),
                    cap: Class::Client,
                    enabled: true,
                },
            ),
            op(
                "Close",
                "Unlist a lane; its id is never handed out again. A pinned lane is never closed. Whoever may Open that name.",
                Op::Close { name: lane() },
            ),
            op(
                "Register",
                "A computer sends it by its own key as its halo starts: list the signing key as a node and ask the account owner to Claim it. Listed already, its owner stays until the asked account claims it, and it keeps its since. On a computer that came so no program does more than speak to the network, and the chain places nothing on it, until its owner says otherwise (AllowProgram, Attach).",
                Op::Register { owner: 15 },
            ),
            op(
                "RegisterInvited",
                "A computer sends it by its own key when somebody runs on it the line an invite is in (identity's InviteNode). Where its owner made that line on a device of their own, the computer is theirs at once, its key gets an account named name, and the invite is used up. Where anybody else made it, an agent of theirs too, the computer asks: it stands in Asking under name until they claim it, and that uses the invite up. Nothing runs on it for having come so: once it is theirs, they say what each program may do there (AllowProgram, then PlaceFor). name is what the computer calls itself, 1 to 255 bytes. proof is the Ed25519 signature of invite's secret, under identity's INVITE_NAMESPACE, over InviteUse { network, the Ed25519 scheme, the signing key }. Refused whole, saying why, where no such invite stands, where it was made for a person, where the proof does not verify, where another account owns the node, and, here or at the claim, where the key held an account before.",
                Op::RegisterInvited {
                    name: "shed".into(),
                    invite: vec![9; 32],
                    proof: vec![0; 64],
                },
            ),
            op(
                "Leave",
                "The signing key leaves halo's list with the slots on it and their terms, for a computer that stops lending itself: Unlist, sent by the computer. It answers the slots it took away and whether more remain, and while more do the key stays listed and Leave again goes on. Its membership in valset stays; TakeOut gives up both.",
                Op::Leave,
            ),
            op(
                "Unplace",
                "Switch a program off on a computer, by the id of its slot (Placements lists them): what it was doing there ends and nothing new is handed to it, while what it kept on the computer's disk stays. The computer's owner, its own key, the program itself, once it has nothing left to do there, or, on one its owner attached, the program's placers or the validators' vote. One taken away already changes nothing.",
                Op::Unplace { id: 3 },
            ),
            op(
                "Claim",
                "Say that a computer is yours, by its key: one that names your account and waits for your word, as Asking lists them. You become its owner, who says what each program may do there (AllowProgram) and switches what it runs (PlaceFor). Where another account owned it, it comes to you as one that just joined: every slot there ends, no program keeps a yes, and the chain places nothing on it. Its key gets an account of its own that halo manages, so it can write to the chain; Writes says which, or why it got none. One that brought an invite uses it up here and is named as it calls itself; that claim is refused where the invite was used or withdrawn meanwhile. Claiming starts nothing. Anybody can call a computer anything, so compare the key with the one its own terminal shows, and turn away one that isn't yours with Unlist. Sent again by its owner it only gives the key its account.",
                Op::Claim { node: node_key() },
            ),
            op(
                "PlaceOn",
                "Put a program to work on a listed computer for everybody: the validators' vote sends it, or an account the vote lets place that program (PlacersOf), on a computer its owner attached. Sent by an owner whom the chain does not let place there, the slot answers that owner alone and none of their agents, and only a call that names the computer by its own label node=<key hex>: for yourself and your agents send PlaceFor. folder names the folder under the node's own root that its process and workdir act in, the program's name if null. Refused where the program has no grants row (Grants), where the computer can't do what the row names, with its own reason where it told one, and where its owner, whoever sends this, hasn't said yes to what the program does there: the refusal writes out the AllowProgram that says it, which goes first, in the same request where one person signs both. A program that stands there keeps its id and terms, and naming the folder it runs in changes nothing.",
                Op::PlaceOn {
                    node: node_key(),
                    program: "ducktape-industries/compute".into(),
                    folder: None,
                },
            ),
            op(
                "PlaceFor",
                "Put a program to work on one computer for its owner and their agents, or change whom it answers there. callers null: the owner, every agent of theirs whenever it was made, and whoever they lend their computers to (LendTo), which a program takes only where ForOwners answers for it. A list: those accounts alone, so name the owner too where the owner calls it; an empty one is refused. The computer's owner sends it, or whoever PlaceOn admits there, and like PlaceOn it is refused until the owner said yes to what the program does there (AllowProgram). Nobody else can call it at any moment. A new slot is called by naming the computer, whose own label is node=<key hex>; one that stands keeps its id, labels and folder, and where the owner sends this it is one they placed from then on, whoever placed it before. Refused, with the computer's own reason, where it cannot do what the program needs. Unplace switches it off.",
                Op::PlaceFor {
                    node: node_key(),
                    program: "ducktape-industries/workspace".into(),
                    callers: None,
                },
            ),
            op(
                "Terms",
                "Rule whole whom one slot takes, or clear it with null, which opens it to everybody: callers, the accounts that may call it (null for anyone); labels, the names a call can want it by; reserved, whether it takes only calls that want one of them. On a computer its owner attached, the program's placers or the validators' vote; the owner changes callers alone, to one or more accounts. A slot that answered its owner's agents (PlaceFor with callers null) answers only the accounts named from then on. ChangeTerms changes one label or caller and leaves the rest.",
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
                "Name the grants a program can do without, whole, or none to clear them: it is handed each on every computer that takes it, beyond those its Grants row needs. The validators' vote alone, refused, naming each computer, where the program runs on one that would then hand it a power its owner hasn't said yes to (AllowProgram). ChangeOptional adds and takes back one and leaves the rest.",
                Op::Optional {
                    program: "ducktape-industries/workspace".into(),
                    grants: vec![Capability::Screen, Capability::Input],
                },
            ),
            op(
                "Grants",
                "Set what a program needs on a computer, whole, or clear it with null: the grants its node code is handed, and the other programs, by name, its node signature may reach besides its own. The validators' vote alone. It says what the network lets the program ask for, and gives nothing by itself: no computer runs a program without a row, and where one runs it already, its owner says yes to a power the row adds (AllowProgram) before this vote passes; it is refused until then, naming each. Clearing is refused while the program still runs in a slot. ChangeGrants adds and takes off one and leaves the rest.",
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
                "Replace the whole list of what a computer lets any program do: its owner alone. It is for taking back from every program at once: what the list leaves out no program does there any more, a slot whose program needs it is taken away, and the answer names each. It lets no program do more, which is AllowProgram's, one program at a time; a list that would hand one already there a power its owner hasn't said yes to is refused.",
                Op::Allow {
                    node: node_key(),
                    grants: vec![Capability::Process, Capability::Workdir, Capability::Submit],
                },
            ),
            op(
                "Attach",
                "Say whether the network places programs on a computer too: its owner alone. On, each program's placers and the validators' vote place, unplace and rule terms there beside the owner. Off, only the owner does: slots already there stay, each back on the owner's terms (the owner's calls alone, by the computer's own label), and one that works for the owner's agents goes on doing so. On again, each slot answers whom it did before, save one the owner ruled anew meanwhile, and none where the computer went to another owner.",
                Op::Attach {
                    node: node_key(),
                    attached: true,
                },
            ),
            op(
                "PlacersOf",
                "Let accounts decide on their own, with no vote each time, which computers run one program, such as compute for the network's builds: they place and unplace it and rule its terms on every computer whose owner attached it. policy is the ownership policy that admits them, which ownership's Create makes, or null, which leaves it to the vote again. The validators' vote, or that program itself.",
                Op::PlacersOf {
                    program: "ducktape-industries/compute".into(),
                    policy: Some(150),
                },
            ),
            op(
                "Unlist",
                "Take a computer off halo's list, by its key, with the slots on it and their terms, or turn away one that asks to be yours and isn't. It stays a member of the network if it was one: TakeOut takes it out whole, this with it. Its owner, the account it asks while nobody owns it, or the validators' vote. It answers the slots it took away and whether more remain, and while more do the node stays listed and Unlist again goes on. Once it is off, its key's account stops acting, the key comes back only as a new one, and every program clears what it kept of the computer (Hears).",
                Op::Unlist { node: node_key() },
            ),
            op(
                "TakeOut",
                "Take a computer out of the network whole, by its key, when it was sold, lost, broke or is no longer wanted: it goes off halo's list with its slots, its seat and votes in valset go, its key's account stops acting, and in the next block each program clears what it kept of it, such as logins, secrets' values, its build offer and what agents reach there. One op is enough, and either key of a computer that keeps the chain names the whole of it (Beside). The account that owns it (NodesOf), from any device they sign on, its own key, or the validators' vote. Refused whole where valset refuses: the last validator, a seat that a voted version about to begin counts on, or, sent by its owner or its own key, a validator that would go too soon after others changed, with the block from which to send it again; the validators' vote waits for that block by itself. It is final for the key: the computer comes back only under a new one. It stops nothing on the computer itself. A key its person put on an account of theirs stays there until they send identity's RemoveKey. To keep the computer in the network and only stop lending it, send Unlist; to only give up its seat, valset's Leave.",
                Op::TakeOut { node: node_key() },
            ),
            op(
                "Beside",
                "A node and the halo beside it send it by themselves as they start: the signing key says which other key is of the same computer, since a computer that keeps the chain has one for each. It holds once each has said so of the other, and TakeOut of either then takes out both. The key of a computer on halo's list or of a member of valset, for itself; its last word stands, and goes with the computer.",
                Op::Beside {
                    key: vec![0x0b; 32],
                },
            ),
            op(
                "Coordinators",
                "Name the coordinators the network's nodes meet at, the whole list: each a 32-byte node key and the host:port it takes halo links on over UDP, at most 100, no key twice; an empty list names none. Each node keeps a link to every one listed and is introduced through them to the nodes it has no direct link to. The sequence goes up by one. One the new list leaves out no longer has the network found by its link either (OpenByLink): it forgets the network, and where no other was chosen the link opens the network no more. The validators' vote alone. ChangeCoordinators lists and takes off one and leaves the rest.",
                Op::Coordinators {
                    list: vec![Coordinator {
                        key: node_key(),
                        at: "coordinator.example.org:9100".into(),
                    }],
                },
            ),
            op(
                "Hears",
                "A program names, for itself, the op of its own it hears by when a computer takes less of its work: lost is that op's place among the program's ops, and the op's fields are the node's key and a limit, a u64. The scheduler runs it on the program in the next block each time one of its slots is taken away, goes idle because the computer no longer offers a needed grant or cannot run the program's code, loses a grant it ran with or has its terms changed, so the program gives back what it handed that node and refuses what no node takes any more. It runs too once a node is off halo's list, on every running program that named one, so the program clears what it kept of the computer. The op reads halo to tell them apart: a node that still holds the slot has lost none of its calls, and one that Node no longer answers is gone for good. So it says ok where it finds nothing to do, and it takes halo as its sender. The last name stands.",
                Op::Hears { lost: 13 },
            ),
            op(
                "Lacks",
                "A computer's own halo sends it by its key, once an account claimed it: why the computer can do none of a grant, or not all of one it takes (a shell it cannot confine), one sentence for each, the whole list. The query Lacks answers it, and PlaceOn's refusal says it to whoever places there. It follows each word of what the computer can do, which clears what was said before.",
                Op::Lacks {
                    grants: vec![(
                        Capability::Process,
                        "bwrap is not on this computer's PATH".into(),
                    )],
                },
            ),
            op(
                "LimitUse",
                "Say how much of a computer this network may use: its owner's word, by the owner's account alone, whole each time. cpu is in hundredths of a CPU (1600 is 16 CPUs), memory and disk are in bytes. A kind left null has no limit, and all three null, like never sending this, lets the network use as much as the computer is set up to give (Lent's most). Everything programs start there (builds, agents' commands, other apps) stays inside it together, what goes on already too, and nothing starts again for it; what the node and its halo do themselves, such as agents' answers, is outside it. Work waits longer under a limit on cpu. A run that needs more memory than the limit is ended and says that memory ran out. disk is what builds keep between runs, the stalest emptied first. Another network on the same computer has a limit of its own. Refused for 0, since that would leave programs waiting (Unplace switches one off), and for a kind the computer has not said it can hold: read Lent's most first.",
                Op::LimitUse {
                    node: node_key(),
                    to: Open::of(&Share {
                        cpu: Some(1600),
                        memory: Some(64 << 30),
                        disk: None,
                    }),
                },
            ),
            op(
                "Lends",
                "A computer's own halo sends it by its key, once an account claimed it: the most it can hold what the network runs there to, in the units of LimitUse, none of a kind it can hold to no limit, such as cpu on a Mac. The query Lent answers it. It follows each word of what the computer can do, which clears what was said before.",
                Op::Lends {
                    most: Open::of(&Share {
                        cpu: Some(2400),
                        memory: Some(128 << 30),
                        disk: Some(900 << 30),
                    }),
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
                "Take a power such as shell back from every program on a computer at once, or put one back on the list, and leave the rest as they are: its owner alone. To let a program do more send AllowProgram, which sees to this list too. A grant on the list already, or not on it, changes nothing. A slot whose program needs one taken back is taken away, and the answer names each; an addition that would hand a program there a power its owner hasn't said yes to is refused.",
                Op::ChangeAllowed {
                    node: node_key(),
                    add: Vec::new(),
                    remove: vec![Capability::Shell],
                },
            ),
            op(
                "AllowProgram",
                "Let one program do more on one computer, or less: the computer's owner only. add and remove name powers: http (the web), secrets (keys kept there, sealed), process (commands in a sandbox), workdir (a folder of its own), shell (any command, as the computer's user), screen, input, loopback (the servers that listen only inside that computer, such as a model its person runs) and command (the commands a person approves for it one by one, which ApproveCommand lets with the command itself). A program has none of them on a computer before its owner says yes to it here, by name: placing it, a vote on its grants and an update of its code give it nothing by themselves, and a yes to one program is none to another. The app asks the person with a card of the network's own that names the program and each power, whoever wrote the op, so nobody they entrusted with this op (identity's Entrust) adds one as them, unless they agreed ahead to all that one asks (AgreeAhead); such an account may take back. Send it before PlaceFor or PlaceOn, in one request where a person signs both; Does says what each program still asks for on a computer (asks), so one that already runs and wants more is let do it here with nothing else to send. A yes stays when the vote or a placer takes the program off, so either may place it there again, and ends when the owner takes it off (Unplace), the computer leaves the list or another account becomes its owner. Taking back is never refused. It takes the program's slot away, and the answer names it, where the program needs that power, and where the program may only have it besides but a yes to another program keeps it on the computer's list. loopback and command reach only what the owner placed there themselves: a yes to either for a program somebody else placed takes that slot away too, so send PlaceFor first, which keeps it. Taking command back takes every command approved for that program there along. Refused while the program has no grants row.",
                Op::AllowProgram {
                    node: node_key(),
                    program: "ducktape-industries/workspace".into(),
                    add: vec![Capability::Shell, Capability::Workdir],
                    remove: Vec::new(),
                },
            ),
            op(
                "ApproveCommand",
                "Let one program start one command that is on one computer, and talk with it while it runs, such as a coding agent signed in to its person's own account. A person alone sends it: whoever owns the computer or, where an agent owns it, manages that agent. An agent, one they entrusted with this op (identity's Entrust) too, and the validators' vote are refused, so ask that person through approvals: their app shows them a card of the network's own with the command, its folder and its ports before their key signs. Where they agreed ahead to all you ask (AgreeAhead), that request goes through at once. name is what the program calls the command by, 1 to 64 bytes; one approved under it before is replaced, and stopped where it runs. In command, file is the file to start, words what it is started with, folder its home and the one place it writes, made there if it is missing, connect the TCP ports it reaches (443 for the web, and 53 to resolve names). The computer takes all of that from here and nothing from the program. sha256 is the checksum of the file, compared at each start, so an update of it starts only once a new approval names it. Send null at first: nothing starts then, the program is told the checksum the computer finds, and a second approval names that one. Where the command is more than one file, parts is the folder of the rest, which the checksum covers too, else null. What starts runs shut in a sandbox as the computer's user: it reads its folder, its own files and the system's, on Linux it reaches nothing of that computer or its network, on a Mac the ports in connect there too, where other programs also reach what it serves, and nobody is asked again once it may start. This says yes to the program's power command as well (AllowProgram), so what AllowProgram says of that yes holds: the program has to have it in its grants, a slot of it that somebody else placed ends and the answer names it, and the approval ends with the yes, as the owner takes the program off, the computer leaves the list or changes hands. Refused where a path is not whole (from / down, no . or ..) and where a text holds a character that would not show on the card.",
                Op::ApproveCommand {
                    node: node_key(),
                    program: "ducktape-industries/acp".into(),
                    name: "agy".into(),
                    command: Command {
                        file: "/home/ada/.local/bin/agy".into(),
                        words: vec!["acp".into()],
                        parts: None,
                        sha256: None,
                        folder: "/home/ada/agy".into(),
                        connect: vec![53, 443],
                    },
                },
            ),
            op(
                "TakeBackCommand",
                "Take back a command approved for a program on a computer (ApproveCommand), by the name it was approved under: the computer stops it where it runs and starts it no more. The computer's owner, an agent too, or the person who manages that agent. The program keeps its power command, which starts nothing by itself, and every other command approved for it. One that is not approved changes nothing.",
                Op::TakeBackCommand {
                    node: node_key(),
                    program: "ducktape-industries/acp".into(),
                    name: "agy".into(),
                },
            ),
            op(
                "ChangeTerms",
                "Let one more account or label into a slot, or take one off, and leave the rest as they are; reserved null keeps it. Who may change what is as for Terms. Refused where it takes a caller off a slot anyone may call, which lists none, and where it takes one off that the slot takes for its computer's owner: LendTo, or a PlaceFor that names the callers, leaves that one out.",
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
                "Add grants and targets to a program's grants row and take some off it, and leave the rest as they are; a program with no row gets one, unless the change only takes off. The validators' vote alone, refused as Grants is, so where the owner of a computer it runs on hasn't said yes to a grant added.",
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
                "Add grants to those a program can do without (Optional) and take some back, and leave the rest as they are: the validators' vote alone, refused where Optional is.",
                Op::ChangeOptional {
                    program: "ducktape-industries/workspace".into(),
                    add: vec![Capability::Screen],
                    remove: Vec::new(),
                },
            ),
            op(
                "ChangeCoordinators",
                "List coordinators the network's nodes meet at and take others off by key, and leave the rest as they are; one listed already is listed at the address named now. The sequence goes up by one where the list changes. One taken off no longer has the network found by its link either, and one listed in its place is not chosen for that by itself. So to replace a coordinator the query OpensByLink names, list the new one, choose it with OpenByLink, and take the old one off last. The validators' vote alone. Which one to name, and what it opens: valset's guide, ## Opening the network to the public.",
                Op::ChangeCoordinators {
                    add: vec![Coordinator {
                        key: node_key(),
                        at: "coordinator.example.org:9100".into(),
                    }],
                    remove: Vec::new(),
                },
            ),
            op(
                "OpenByLink",
                "Let this network be found by its link, duck://<name>-<eight characters>, from anywhere, or no longer. through is the whole choice, by key, among the coordinators listed; empty turns it off. Listing a coordinator is no such choice, and taking one off the list ends its part in this one. Each one chosen keeps the network's name, the digest of its first block and the public keys of the computers that run it with each change of them, never an address, and tells that to whoever has the link. It forgets the network once the choice is taken back and a computer of the network that caught up is connected to it, or once none was for 90 days. The validators' vote alone. Before you ask for it, tell whoever votes those three things: what is kept, that anyone with the link can look it up, and for how long. Whether the link leads here yet is in valset's Speaks: found-by-link.",
                Op::OpenByLink {
                    through: vec![node_key()],
                },
            ),
            op(
                "StartAgain",
                "Have a computer start its halo again, with the node that runs it, when only a new start ends what ails it: node is its key. The computer's owner, an agent of theirs, or whoever they lend their computers to (LendTo) with the agents of those, and no person has to say yes first. It needs no program there and no shell. Read its log before, since a new start empties it, and look for the cause: ## When a computer is in trouble in the guide says how, and how to see that it is back. What pauses for some seconds is the halo's own work: agents' answers, of which one it is in the middle of is asked again, new calls, and word of how its runs go. Commands and builds already running there go on, and it finds them again. Where the computer is the network's only validator (valset's Validators), no block comes until then. The op applies at once and the computer does it as it hears of that block, or, where its own node no longer follows the network, once the next epoch closes. It reaches no computer that is off, asleep or without a network, nor one whose halo is down. Refused for one whose release is from before this op: its person starts it there.",
                Op::StartAgain { node: node_key() },
            ),
            op(
                "ForOwners",
                "Have a program work for a computer's owner, their agents and whoever they lend their computers to: PlaceFor then takes callers null for it. It starts nowhere by itself, not on a computer added later either: each owner says what it may do on theirs and switches it on (AllowProgram, then PlaceFor). So starts true and false say the same, and null takes the program off, which leaves the computers it runs on as they are. The validators' vote alone.",
                Op::ForOwners {
                    program: "ducktape-industries/workspace".into(),
                    starts: Some(false),
                },
            ),
            op(
                "LendTo",
                "Lend every computer you own, now and later, to more accounts, or to some no longer. Each, with every agent it manages, may then use what runs there for its owner (PlaceFor with callers null) and have a computer start again (StartAgain), as your own agents may with nothing said. While one starts again, for some seconds, its agents answer nobody, and where it is a network's only validator that network makes no block. Use it for an agent that manages itself, as the first team of a network does, and for another person. It speaks of the sender's own computers: a person whose they are signs it themselves (approvals AskFrom), and your why tells them both. One lent to already, or not lent to, changes nothing.",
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
                "One lane by name, or null where none is listed under it.",
                Query::Lane { name: lane() },
            ),
            query(
                "Nodes",
                "Every computer that listed itself with halo, whoever's it is, in key order after a key, at most limit (100 if omitted), with next to read on. One account's alone are NodesOf's. It is not who belongs to the network: valset's Members answers that, and a member that runs no halo is not here.",
                Query::Nodes {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Node",
                "One computer by its key: whose it is, whom it asks while nobody's, and since when; null for none.",
                Query::Node { key: node_key() },
            ),
            query(
                "Placements",
                "The programs that run on one computer: its slots in id order after an id, each with the code it runs, its folder and its grants, at most limit (100 if omitted), with next to read on. Whose calls each takes, and what is missing for one that does not run, Does says in one read.",
                Query::Placements {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Placement",
                "One slot by id, with the code it runs and its grants, or null.",
                Query::Placement { id: 3 },
            ),
            query(
                "Terms",
                "One slot's terms as its owner or the chain ruled them: callers, null for anyone's; its labels; and reserved, whether it takes only calls that want one of them. Null where none are ruled: it takes everybody's. A slot that works for its computer's owner names nobody here for that: Does says whom each answers, and Takes whether it takes one account.",
                Query::Terms { id: 3 },
            ),
            query(
                "Machine",
                "The grants a computer can do as it told them, or null: it told none, and can do every grant but screen and input.",
                Query::Machine { key: node_key() },
            ),
            answered(
                "NodesOf",
                "Nodes",
                "The computers one account owns, in key order after a key, at most limit (100 if omitted), with next to read on: where to start when a person says my laptop. What each is called is the name of the account Writes answers for its key.",
                Query::NodesOf {
                    owner: 40,
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Optional",
                "The grants a program can do without and is handed on each computer that takes them, empty where the vote named none.",
                Query::Optional {
                    program: "ducktape-industries/workspace".into(),
                },
            ),
            query(
                "Grants",
                "What one program needs on a computer: the grants its node code is handed and the other programs its node signature may reach, or null where the vote set none, and then no computer runs it.",
                Query::Grants {
                    program: "ducktape-industries/compute".into(),
                },
            ),
            query(
                "Hosting",
                "What one computer's owner rules for it: chain_places, whether the network places programs there too, allowed, the grants the owner lends, and takes, those of them the computer can do. One in allowed and not in takes this computer cannot do, however it is set up. Null for an unlisted key.",
                Query::Hosting { key: node_key() },
            ),
            query(
                "PlacersOf",
                "Who places each program with no vote: its ownership policy, in program order after a program, at most limit (100 if omitted), with next to read on. A program not listed is placed by the vote.",
                Query::PlacersOf {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "GrantsOf",
                "The programs a computer of this network can run, each with what it needs there (Grants), in program order after a program, at most limit (100 if omitted), with next to read on.",
                Query::GrantsOf {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "SlotsOf",
                "The computers that run one program: its slots, each with its node, id, code and grants, in node key order after a node key, at most limit (100 if omitted), with next to read on. None means that nobody does that program's work. Whose calls each takes is in Terms.",
                Query::SlotsOf {
                    program: "ducktape-industries/compute".into(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "SlotOf",
                "One program's slot on one computer, by its key, where it can run there now: its id, code and grants; null for none.",
                Query::SlotOf {
                    program: "ducktape-industries/compute".into(),
                    node: vec![0x7d; 32],
                },
            ),
            query(
                "PlacedSlot",
                "One program's slot on one computer, by its key, whether the computer can run it now or not: its id, folder, who placed it and since when; null where none is placed. Read it for what a node keeps in its slot, which outlasts a while it cannot run; SlotOf says whether it runs.",
                Query::PlacedSlot {
                    program: "ducktape-industries/compute".into(),
                    node: vec![0x7d; 32],
                },
            ),
            query(
                "Beside",
                "The other key of the computer this key is of: a member's node and the halo beside it have a key each, and this names the one by the other, once each has said so (the op Beside). Null for a computer with one key, or one of whose two has not said so yet.",
                Query::Beside { key: node_key() },
            ),
            query(
                "OpenSlot",
                "The newest of one program's slots that take a call from anyone naming no label, or null: the one computer the whole network trusts with something. The validators' vote or the program's placers make such a slot; one its computer's owner places is not open until they rule it so. It is answered while its computer is off or cannot run the program too: SlotOf, with the slot's node, says whether it runs there.",
                Query::OpenSlot {
                    program: "ducktape-industries/compute".into(),
                },
            ),
            query(
                "Coordinators",
                "The coordinators the network's nodes meet at, each a node key and the host:port it takes halo links on over UDP, and the list's sequence, which goes up by one with each change and never goes back. They introduce a phone or computer that is somewhere else to this network's, so while the list is empty no invite leads anybody in: valset's guide, ## Opening the network to the public, says which to name.",
                Query::Coordinators,
            ),
            query(
                "OpensByLink",
                "The coordinators this network is found by its link through, by key, and none where its link opens it only for who has been here or holds an invite. OpenByLink says what each keeps of the network.",
                Query::OpensByLink,
            ),
            query(
                "Writes",
                "Whether a listed computer can write to the chain: the account its key acts as, whose name in identity is what the computer is called, or why it acts as none, such as identity's refusal of the last Claim or an account that stopped. Both null until its owner claims it; null for an unlisted key.",
                Query::Writes { key: node_key() },
            ),
            query(
                "Unrunnable",
                "The slots on one computer whose program's live code it told it cannot run, each with its id, program, code and why, in id order after an id, at most limit (100 if omitted), with next to read on. No other listing answers such a slot and no work is handed there until the program's code changes or the computer starts again. Does says the same of each program it lists.",
                Query::Unrunnable {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Running",
                "The release each listed computer's halo says it runs, in node key order after a key: the commit it was built from (null where the build names none), the voted core it became (null when it runs a binary a person put there, or inside its node), and the highest protocol version it executes, at most limit (100 if omitted), with next to read on. One whose halo has said nothing is absent.",
                Query::Running {
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Asking",
                "The computers that wait for one account to say they are its own, in key order after a key, at most limit (100 if omitted), with next to read on: each by its key, since when it is listed, the name it calls itself where it came by an invite (null for one that said none), and starts, which is always false: nothing runs on one yet, and claiming it starts nothing. The account takes one with Claim, or turns it away with Unlist.",
                Query::Asking {
                    account: 40,
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Lacks",
                "What one computer cannot do and why, as it told, by its key: each grant with the sentence that says what is missing there, such as a package to install. Empty where it told nothing. Read it before you say that a computer cannot do something, and pass the sentence on.",
                Query::Lacks { key: node_key() },
            ),
            query(
                "Lent",
                "How much of one computer this network may use, by its key. share is what its owner said (LimitUse), null for each kind they set no limit on, so all null is as much as the computer gives. most is that: the most its halo can hold the network to as the computer is set up, so what the system holds the halo itself to counts, none of a kind it can't limit, and null where it said nothing, as one whose release knows no limits. cpu is in hundredths of a CPU, memory and disk in bytes. What programs use there now is compute's to say. Null for an unlisted key.",
                Query::Lent { node: node_key() },
            ),
            query(
                "Does",
                "What one computer does and could do, in one read: each program the vote lets run on computers and that runs on this network, in program order after a program, at most limit (100 if omitted), with next to read on. stands is its slot there, null while it is switched off: whom it answers (callers, null for anyone; for_its_owner, the owner, their agents and whom they lend to) and why the computer cannot run its code (unrunnable). lacks is what it needs that the computer cannot do, each with the computer's reason or null where it gave none, and kept_back what it needs that the owner doesn't let it do yet. asks is all the network lets it ask for there that the owner hasn't said yes to, needed or not, loopback and command left out where somebody else placed the program, and may what they said yes to: AllowProgram takes asks as its add. One that stands runs where lacks, kept_back and unrunnable say nothing; one in lacks for a part it can do without runs without it. for_owners says PlaceFor takes callers null for it. Empty for an unlisted key.",
                Query::Does {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Takes",
                "Whether one slot takes a call: caller the account that calls, null for one with no account, and labels what the call wants, by its terms or as one it takes for its computer's owner. False for a slot that is gone. A program that hands its nodes work asks this rather than read Terms.",
                Query::Takes {
                    id: 3,
                    labels: vec![crate::node_label(&node_key())],
                    caller: Some(21),
                },
            ),
            query(
                "May",
                "What one computer's owner lets each program do there (AllowProgram), in program order after a program, at most limit (100 if omitted), with next to read on. A program that is not in it may do nothing there but speak to the network. Does has it beside what the program does and still asks for.",
                Query::May {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Commands",
                "The commands people approved on one computer (ApproveCommand): for each, the program that may start it, the name it calls it by, the command itself with its folder, ports and checksum, and by, the person who approved it. In the order of program and name after the pair given, at most limit (100 if omitted), with next to read on. Empty for a computer nobody approved one on.",
                Query::Commands {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "ForOwners",
                "Whether a program works for a computer's owner and their agents by the vote's word: null for one that does not, and else what the vote said as starts, true or false, which are the same. It starts nowhere before a computer's owner switches it on there.",
                Query::ForOwners {
                    program: "ducktape-industries/workspace".into(),
                },
            ),
            query(
                "LentTo",
                "The accounts one owner lends each computer of theirs to, in number order after an account, at most limit (100 if omitted), with next to read on. The owner's own agents may use them with no line here, and so may the agents each account here manages.",
                Query::LentTo {
                    owner: 40,
                    after: None,
                    limit: Some(20),
                },
            ),
        ]
    }
}
