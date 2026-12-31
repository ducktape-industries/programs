//! What halo tells an agent of its ops and queries: markers carry each variant's words and a working value
//! of it, and the role's own are said once, in `halo_role`.
use ::program::schema::Return;
use ::program::tools::{Described, Tool, example, of_role};
use halo_role as role;

use abi::open::Open;

use crate::{
    Capability, Class, Coordinator, Given, Grants, LogSeen, Op, Opened, Query, Share, Terms,
};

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
    Lends at_once\nPlace at_once\nOpenMachine at_once\nSendWork at_once\n\
    Permit at_once\nApproveCommandThatReaches at_once\nReadLog at_once\nLogRead at_once\n\
    AnswerLogAsk at_once\nChangeLogReaders at_once\n\
    PlaceWithin at_once\nTakeBack at_once\n";

pub(crate) struct Ops;

pub(crate) struct Queries;

const INSTEAD: &str = "send PlaceWithin, which says in one op what a program may do on a computer and who may use it there";

fn op(variant: &'static str, description: &'static str, value: Op) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: "",
        deprecated: None,
    }
}

/// An op or a query of the releases before `PlaceWithin`, with what is used in its place.
fn older(
    variant: &'static str,
    reply: &'static str,
    description: &'static str,
    instead: &'static str,
) -> Tool {
    Tool {
        variant,
        description,
        example: None,
        reply,
        deprecated: Some(instead),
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
    const ABOUT: &'static str = "The network's computers: whose each one is, what it can do, and which programs work there for what no block can do, such as running commands, building code, answering AI models and reaching the web. Reach for it when somebody asks whether a computer of theirs can do something, wants one used for something, wants to add, lend, restart or remove one, or says that one does not answer. NodesOf lists a person's computers and Does answers in one read what one does, what it lacks and why: read it before you say what a computer can do. A new computer runs nothing. Its owner puts a program on it with PlaceWithin, which says in one act what that program may do there, such as using the internet, writing to the network as that computer or running commands, and who may use it. No vote, no update and no other program gives it more. TakeBack takes part of it away, Unplace the program with all of it, and OpenMachine lets everyone in the network use a whole computer. The network's say is which computers get the work that names none. Not here: commands and files on a computer are workspace's, the toolchains it builds with compute's, AI accounts model's, and who validates valset's, whose guide also says how a network is reached from outside (## Opening the network to the public). The guide has ## Put a program to work on a computer, ## Bring a computer in and ## When a computer is in trouble.";

    fn tools() -> Vec<Tool> {
        vec![
            of_role::<role::Op>("Open"),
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
                "A computer sends it by its own key as its halo starts: list the signing key as a node and ask the account owner to Claim it. Listed already, its owner stays until the asked account claims it, and it keeps its since. Nothing runs on it for having come so: its owner puts each program there (PlaceWithin).",
                Op::Register { owner: 15 },
            ),
            of_role::<role::Op>("RegisterInvited"),
            of_role::<role::Op>("Leave"),
            op(
                "Unplace",
                "Take a program off a computer, by the id of its slot (Placements lists them), with all its owner let it do there: what it was doing there ends and nothing new is handed to it, while what it kept on the computer's disk stays, and the program finds it there once it is placed again. The computer's owner, its own key, or the program itself, once it has nothing left to do there. One taken away already changes nothing.",
                Op::Unplace { id: 3 },
            ),
            of_role::<role::Op>("Claim"),
            of_role::<role::Op>("PlaceWithin"),
            op(
                "TakeBack",
                "Take back part of what a program was given on a computer (PlaceWithin), and leave the rest and the program there: the computer's owner alone, with no card, from any device of theirs. takes names what goes, in the shape PlaceWithin gives it: powers, targets, folders and servers (Does, under given, says what it was given). A folder goes with every folder in it. What goes with a power is all it opened: with submit the programs it acted in, with lane abroad, with loopback the servers, with the last of process and confined the folders, so giving that power again gives none of them back. Where the program needs what you take, it is taken off that computer, and the answer names its slot. The computer holds it to less from the next block on, and a command it runs there right then is ended where it had more. Refused where the program would keep it anyway, saying why: a folder inside one it keeps, one server where it was given every one, and on a computer whose core is from before this op what its powers, or those of other programs there, open anyway. Refused too where it was given none of it. Whom it answers is ChangeTerms'.",
                Op::TakeBack {
                    node: node_key(),
                    program: "ducktape-industries/compute".into(),
                    takes: Open::of(&Given {
                        folders: vec![Opened {
                            path: "/home/ada/toolchains".into(),
                            writable: false,
                        }],
                        ..Given::default()
                    }),
                },
            ),
            op(
                "OpenMachine",
                "Let everyone in the network use every program on one computer, now and later, or no longer: the computer's owner alone. While it is open each program there answers every account, an agent of anybody's too, that names the computer by its own label, node=<key hex>. So on one that runs commands anybody's agent does, as that computer's user, and the app asks its person with a card that says so, as for PlaceWithin. The list each program had waits meanwhile, and holds again once open is false; one placed later has its own as well (Does says it under listed). It brings no work that names no computer: which computers get that is the network's to say (SendWork). Lent answers under anyone whether one is open.",
                Op::OpenMachine {
                    node: node_key(),
                    open: true,
                },
            ),
            op(
                "SendWork",
                "Send one program's work that names no computer, such as each check of a repository or each agent's question to a model, to one more computer, or no longer: the validators' vote, or the program's placers (PlacersOf). Whoever runs that computer can read the work and answers for it, so no owner takes it by themselves. The program stands there already (PlaceWithin), and gets the work while everyone may use it there (OpenMachine, or callers everyone); with callers named it gets theirs alone. An owner asks for it in the act that opens their computer: valset's Propose with this op, once for each program there. It is what ChangeTerms says as reserved, for whoever has the computer and not the slot's id.",
                Op::SendWork {
                    node: node_key(),
                    program: "ducktape-industries/compute".into(),
                    sends: true,
                },
            ),
            op(
                "Terms",
                "Rule whole which calls one slot takes, or clear it with null, which opens it to everybody: callers, the accounts that may call it (null for anyone), which its computer's owner alone says; labels, the names a call can want it by, and reserved, whether it takes only calls that want one of them, which the program's placers or the validators' vote say. Whoever sends it leaves the others' part as it stands, so ChangeTerms, which changes one label or caller and leaves the rest, is mostly the easier one. On a computer open to everyone (OpenMachine) callers is the list that holds once it is open no longer.",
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
                "Name the grants a program can do without, whole, or none to clear them: it is handed each on every computer that takes it, beyond those its Grants row needs. The validators' vote alone, refused, naming each computer, where the program runs on one that would then hand it a power its owner hasn't let it have (PlaceWithin). ChangeOptional adds and takes back one and leaves the rest.",
                Op::Optional {
                    program: "ducktape-industries/model".into(),
                    grants: vec![Capability::Loopback],
                },
            ),
            op(
                "Grants",
                "Set what a program needs on a computer, whole, or clear it with null: the grants its node code is handed, and the other programs, by name, its node signature may reach besides its own. The validators' vote alone. It says what the network lets the program ask for, and gives nothing by itself: no computer runs a program without a row, and where one runs it already, its owner lets it have each power and each program the row adds (PlaceWithin) before this vote passes; it is refused until then, naming each. Clearing is refused while the program still runs in a slot. ChangeGrants adds and takes off one and leaves the rest.",
                Op::Grants {
                    program: "ducktape-industries/compute".into(),
                    grants: Some(Grants {
                        grants: vec![Capability::Process, Capability::Submit],
                        targets: vec!["blobs".into()],
                    }),
                },
            ),
            op(
                "PlacersOf",
                "Let accounts decide on their own, with no vote each time, which computers get one program's work that names none, such as the network's builds for compute: they rule the labels and reserved of its slots (ChangeTerms). They place nothing, which a computer's owner alone does. policy is the ownership policy that admits them, which ownership's Create makes, or null, which leaves it to the vote again. The validators' vote, or that program itself.",
                Op::PlacersOf {
                    program: "ducktape-industries/compute".into(),
                    policy: Some(150),
                },
            ),
            op(
                "Unlist",
                "Take a computer off halo's list, by its key, with the slots on it and their terms, or turn away one that asks to be yours and isn't. It stays a member of the network if it was one: TakeOut takes it out whole, this with it. Its owner, the account it asks while nobody owns it, or the validators' vote. It answers the slots it took away and whether more remain, and while more do the node stays listed and Unlist again goes on. Once it is off, its key's account stops acting, the key comes back only as a new one, and every program clears what it kept of the computer.",
                Op::Unlist { node: node_key() },
            ),
            of_role::<role::Op>("TakeOut"),
            of_role::<role::Op>("Beside"),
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
                "How a program built before the trait placed hears that a computer takes less of its work; one that implements that trait hears it with no such op. A program names, for itself, an op of its own to be told by: lost is that op's place among the program's ops, and the op's fields are the node's key and a limit, a u64. The scheduler runs it on the program in the next block each time one of its slots is taken away, goes idle because the computer no longer offers a needed grant or cannot run the program's code, loses a grant it ran with or has its terms changed, so the program gives back what it handed that node and refuses what no node takes any more. It runs too once a node is off halo's list, on every running program that named one, so the program clears what it kept of the computer. The op reads halo to tell them apart: a node that still holds the slot has lost none of its calls, and one that Node no longer answers is gone for good. So it says ok where it finds nothing to do, and it takes halo as its sender. The last name stands.",
                Op::Hears { lost: 13 },
            ),
            of_role::<role::Op>("Lacks"),
            op(
                "LimitUse",
                "Say how much of a computer this network may use: its owner's word, by the owner's account alone, whole each time. cpu is in hundredths of a CPU (1600 is 16 CPUs), memory and disk are in bytes. A kind left null has no limit, and all three null, like never sending this, lets the network use as much as the computer is set up to give (Lent's most). Everything programs start there (builds, agents' commands, other apps) stays inside it together, what goes on already too, and nothing starts again for it; what the node and its halo do themselves, such as agents' answers, is outside it. Work waits longer under a limit on cpu. A run that needs more memory than the limit is ended and says that memory ran out. disk is what builds keep between runs, counted as their files say, the stalest emptied first. A disk that compresses files, or lets them share what is the same, holds more of them than its size, so a limit above that size may never empty anything: pick it from the disk's size and what is to stay free, as the guide shows. Left null, old builds stay until a new one would lack room. Another network on the same computer has a limit of its own. Refused for 0, since that would leave programs waiting (Unplace switches one off), and for a kind the computer has not said it can hold: read Lent's most first.",
                Op::LimitUse {
                    node: node_key(),
                    to: Open::of(&Share {
                        cpu: Some(1600),
                        memory: Some(64 << 30),
                        disk: None,
                    }),
                },
            ),
            of_role::<role::Op>("Lends"),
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
            of_role::<role::Op>("Permit"),
            of_role::<role::Op>("ApproveCommand"),
            of_role::<role::Op>("ApproveCommandThatReaches"),
            op(
                "TakeBackCommand",
                "Take back a command approved for a program on a computer (ApproveCommand, ApproveCommandThatReaches), by the name it was approved under: the computer stops it where it runs and starts it no more. The computer's owner, an agent too, or the person who manages that agent. The program keeps its power command, which starts nothing by itself, and every other command approved for it. One that is not approved changes nothing.",
                Op::TakeBackCommand {
                    node: node_key(),
                    program: "ducktape-industries/acp".into(),
                    name: "agy".into(),
                },
            ),
            op(
                "ChangeTerms",
                "Let one more account or label into a slot, or take one off, and leave the rest as they are; reserved null keeps it. Its computer's owner alone says the callers: this is how one account is taken off a program there, or let in to one with nothing else to say. The program's placers or the validators' vote alone say labels and reserved. reserved false hands a slot the work that names no computer, as SendWork does by the computer's key. Refused where it takes a caller off a slot anyone may call, which lists none.",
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
                "Add grants and targets to a program's grants row and take some off it, and leave the rest as they are; a program with no row gets one, unless the change only takes off. The validators' vote alone, refused as Grants is, so where the owner of a computer it runs on hasn't let it have a grant or a target added.",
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
                    program: "ducktape-industries/model".into(),
                    add: vec![Capability::Loopback],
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
                "Let this network be found by its link, duck://<name>-<eight characters>, from anywhere, or no longer. through is the whole choice, by key, among the coordinators listed; empty turns it off. Listing a coordinator is no such choice, and taking one off the list ends its part in this one. Each one chosen keeps the network's name, the digest of its first block and the public keys of the computers that run it with each change of them, never an address, and tells that to whoever has the link. It forgets the network once the choice is taken back and a computer of the network that caught up is connected to it, or once none was for 90 days. The validators' vote alone. Whoever opens a public link to one thing here (identity's guide, ## Show one thing to somebody with no account) then sees the internet address of the computer the network runs on, by a link made before too, unless the computers of its validators declare browsers-by-address (speaks in valset's Computers), as a newer one does while a member is registered at a web address: links are read there then, and it answers no browser. Before you ask for it, tell whoever votes those four things: what is kept, that anyone with the link can look it up, for how long, and who then sees that address. Whether the link leads here yet is in valset's Speaks: found-by-link.",
                Op::OpenByLink {
                    through: vec![node_key()],
                },
            ),
            op(
                "StartAgain",
                "Have a computer start its halo again, with the node that runs it, when only a new start ends what ails it: node is its key. The computer's owner, or an account they let in by name to a program that has a shell there (PlaceWithin), since that one can do anything there already. No person has to say yes first. Read its log before, since a new start empties it, and look for the cause: ## When a computer is in trouble in the guide says how, and how to see that it is back. What pauses for some seconds is the halo's own work: agents' answers, of which one it is in the middle of is asked again, new calls, and word of how its runs go. Commands and builds already running there go on, and it finds them again. Where the computer is the network's only validator (valset's Validators), no block comes until then. The op applies at once and the computer does it as it hears of that block, or, where its own node no longer follows the network, once the next epoch closes. It reaches no computer that is off, asleep or without a network, nor one whose halo is down. Refused for one whose release is from before this op: its person starts it there.",
                Op::StartAgain { node: node_key() },
            ),
            op(
                "ReadLog",
                "Read what a program logged on a computer, when it does something wrong there and what the network says of it doesn't tell why: what its own code says it did and what came of it, and why each run of it ended refused, which stands nowhere else. Read it before you guess, and before StartAgain. node is the computer's key and program the app (Logs says of which programs it keeps a log). lines is how many, the newest first asked for: begin with 100. The answer has text, oldest line first, each with its number, the time in UTC, the run it was said in and who said it, the program or halo; and older, which you send as before for the lines before these, null where there are none. At most 64 KiB come at once. What you read stands in the chain for everyone, and nobody can take it back, so read what you need. The computer's owner gets the lines at once, and an account they let read its logs too (ChangeLogReaders). For anybody else the owner is asked, and this call waits for their yes, which they give in person even where they agreed ahead to whatever you ask: just send it, and ask them nothing yourself. Where the network runs inside the app of the person at that computer (asks_each_time in Logs), what it logs is private to them: they are shown the lines of each reading first and let go those they saw, so you may get fewer than you asked for, at most 100 come at once, and none logged since. After permission, the call waits for the computer to answer. Refused, saying what to do, for a computer whose release keeps no logs yet, and for a program its owner put there before it could.",
                Op::ReadLog {
                    node: node_key(),
                    program: "ducktape-industries/model".into(),
                    before: None,
                    lines: 100,
                },
            ),
            of_role::<role::Op>("LogRead"),
            op(
                "AnswerLogAsk",
                "Let go the lines of one reading that waits for you to see them (asks in Logs), or refuse it: the computer's owner alone, on the page that shows them the lines, so nobody has to write it. ask is the reading's number. lets says which lines they saw: before the number after the last of them, lines how many, sha256 of the exact text shown privately to the owner. If the owner allows it, the computer sends that very text or nothing. Every line sent is on the chain for everyone and cannot be deleted. With lets null it is refused, and whoever sent ReadLog takes their own reading back so. Refused for a reading that is over.",
                Op::AnswerLogAsk {
                    node: node_key(),
                    ask: 12,
                    lets: Some(LogSeen {
                        before: 1193,
                        lines: 6,
                        sha256: [7; 32],
                    }),
                },
            ),
            op(
                "ChangeLogReaders",
                "Let accounts read the logs one computer keeps, of every app there, from now on, or no longer: the computer's owner alone. An agent that sends ReadLog has its owner asked for this by itself. Who is in remove reads nothing more from then on, and a reading of theirs under way ends refused; what they read before stays on the chain. The owner adds in person, whomever they agreed ahead to. Taking off works from any device of theirs, and through anybody they entrusted with this op. Refused, for add, on a computer where the network runs inside its person's app, who is asked for each reading.",
                Op::ChangeLogReaders {
                    node: node_key(),
                    add: vec![21],
                    remove: Vec::new(),
                },
            ),
            older(
                "Place",
                "Placed",
                "PlaceWithin for whoever has only the names of a program's powers to say, as the releases from before that op do. It gives does and, with it, all that no name there says: writing to this network as the computer and acting so in the other programs it may write to, connecting to other computers and to computers outside this network, putting files from there on it, reading any folder with process, and calling every server inside the computer with loopback. The card asks its owner for all of that. callers and what it answers are as in PlaceWithin.",
                INSTEAD,
            ),
            older(
                "PlaceOn",
                "",
                "Puts a program on a computer with what its owner let it do there (AllowProgram): from the owner, for themselves alone; from the validators' vote or the program's placers, for everyone and for the network's work, where the owner said so with Attach too. folder is null.",
                INSTEAD,
            ),
            older(
                "PlaceFor",
                "",
                "Refused unless the computer's owner sends it: the program then answers there the accounts in callers and nobody else, or, with callers null, the owner, each agent of theirs and whoever LendTo names, with what AllowProgram let it do.",
                INSTEAD,
            ),
            older(
                "AllowProgram",
                "",
                "What a program may do on a computer of yours, without placing it, or less of what it may.",
                INSTEAD,
            ),
            older(
                "Allow",
                "",
                "Refused: a computer takes what its owner placed programs there with.",
                "take programs off with Unplace, and put them there with what each may do with PlaceWithin",
            ),
            older(
                "ChangeAllowed",
                "",
                "Refused: a computer takes what its owner placed programs there with.",
                "take programs off with Unplace, and put them there with what each may do with PlaceWithin",
            ),
            older(
                "Attach",
                "",
                "Whether the validators' vote may put programs on a computer of yours (PlaceOn), each one still with your yes to what it may do. With attached false, what everyone used there answers you alone.",
                "send PlaceWithin with callers everyone, or OpenMachine to let everyone in the network use a whole computer",
            ),
            older(
                "LendTo",
                "",
                "Lets accounts, and their agents, use each program that PlaceFor put on a computer of yours with callers null. One in remove is refused: ChangeTerms takes it off a slot.",
                "name each account in PlaceWithin, or in ChangeTerms on the slot that stands",
            ),
            older(
                "ForOwners",
                "",
                "Changes nothing: every program works for whom the computer's owner names.",
                "name whom a program answers in PlaceWithin",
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
            of_role::<role::Query>("Lane"),
            query(
                "Nodes",
                "Every computer that listed itself with halo, whoever's it is, in key order after a key, at most limit (100 if omitted), with next to read on. One account's alone are NodesOf's. It is not who belongs to the network: valset's Members answers that, and a member that runs no halo is not here.",
                Query::Nodes {
                    after: None,
                    limit: Some(20),
                },
            ),
            of_role::<role::Query>("Node"),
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
                "Which calls one slot takes now: callers, the accounts whose it takes, null for anyone's, as on every slot of a computer open to everyone (OpenMachine); its labels; and reserved, whether it takes only calls that want one of them. Null where none are ruled: it takes everybody's. The list its owner keeps for when the computer is open no longer is in Does, as listed.",
                Query::Terms { id: 3 },
            ),
            query(
                "Machine",
                "The grants a computer can do as it told them, or null: it told none, and can do every grant but screen and input, which no computer hands out.",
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
                "What one computer lends to programs: allowed, each power its owner let some program there have by its name, beside what speaks to the network alone, and takes, those of them the computer can do. One in allowed and not in takes this computer cannot do, however it is set up. chain_places says whether its owner lets the vote of the release before place there (Attach). Null for an unlisted key.",
                Query::Hosting { key: node_key() },
            ),
            query(
                "PlacersOf",
                "Who says with no vote which computers get the work of each program that names none: its ownership policy, in program order after a program, at most limit (100 if omitted), with next to read on. For a program not listed the vote says it.",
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
            of_role::<role::Query>("Beside"),
            query(
                "OpenSlot",
                "The newest of one program's slots that take a call from anyone naming no label, or null: the one computer the whole network trusts with something. It takes both: its computer's owner lets everyone use it (PlaceWithin, OpenMachine), and the validators' vote or the program's placers hand it that work (SendWork). It is answered while its computer is off or cannot run the program too: SlotOf, with the slot's node, says whether it runs there.",
                Query::OpenSlot {
                    program: "ducktape-industries/compute".into(),
                },
            ),
            of_role::<role::Query>("Coordinators"),
            of_role::<role::Query>("OpensByLink"),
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
                "Who may use one computer and how much of it, by its key. share is what its owner said (LimitUse), null for each kind they set no limit on, so all null is as much as the computer gives. most is that: the most its halo can hold the network to as the computer is set up, so what the system holds the halo itself to counts, none of a kind it can't limit, and null where it said nothing, as one whose release knows no limits. cpu is in hundredths of a CPU, memory and disk in bytes. What programs use there now is compute's to say. anyone is whether its owner lets everyone in the network use it (OpenMachine). Null for an unlisted key.",
                Query::Lent { node: node_key() },
            ),
            query(
                "Does",
                "What one computer does and could do, in one read: each program the vote lets run on computers and that runs on this network, in program order after a program, at most limit (100 if omitted), with next to read on. stands is its slot there, null while it is not placed: whom it answers now (callers, null for anyone) and why the computer cannot run its code (unrunnable). listed is whom it answers by its own list, which is the same but on a computer open to everyone (OpenMachine). lacks is what it needs that the computer cannot do, each with the computer's reason or null where it gave none, and kept_back what it needs that the owner hasn't let it do yet. given is all its owner gave it there, gives what PlaceWithin takes to put it there or to let it do what it asks for with that, both null while halo notes what an earlier version of it kept, and asks every power it may ask the owner for beyond given, needed or not. may and placing are the powers of given and gives, for whoever still sends Place. One that stands runs where lacks, kept_back and unrunnable say nothing; one in lacks for a part it can do without runs without it. Empty for an unlisted key. DoesThere answers one program alone.",
                Query::Does {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "DoesThere",
                "What one computer does or could do with one program, as Does says it of each: read it before you ask a computer's owner for a program there, since gives is what to put in PlaceWithin's gives. Null for an unlisted key, and for a program the vote lets run on no computer or that this network doesn't run.",
                Query::DoesThere {
                    node: node_key(),
                    program: "ducktape-industries/workspace".into(),
                },
            ),
            query(
                "Takes",
                "Whether one slot takes a call: caller the account that calls, null for one with no account, and labels what the call wants. False for a slot that is gone. A program that hands its nodes work asks this rather than read Terms.",
                Query::Takes {
                    id: 3,
                    labels: vec![crate::node_label(&node_key())],
                    caller: Some(21),
                },
            ),
            query(
                "May",
                "The powers one computer's owner let each program have there by name, in program order after a program, at most limit (100 if omitted), with next to read on. It is part of what each was given: Does says all of it, under given, with what the program does and still asks for.",
                Query::May {
                    node: node_key(),
                    after: None,
                    limit: Some(20),
                },
            ),
            query(
                "Logs",
                "Which logs one computer keeps, by its key, and who reads them. programs are the apps whose log it keeps, each from when its owner put it there. readers are the accounts that read them with nobody asked, beside the computer's owner, who let each of them in (ChangeLogReaders), with since when in milliseconds since 1970. asks_each_time is true where the network runs inside the app of the person at that computer: every reading by someone else waits until the owner sees its lines, and readers is empty. asks are the readings that wait for that, oldest first, each with who asked, for which program and how many lines, and since when. answers is whether the computer's release keeps logs at all. ReadLog reads one. Null for an unlisted key.",
                Query::Logs { node: node_key() },
            ),
            of_role::<role::Query>("Commands"),
            of_role::<role::Query>("Slots"),
            of_role::<role::Query>("Permits"),
            of_role::<role::Query>("Computers"),
            older(
                "ForOwners",
                "ForOwners",
                "False for every program: each works for whom the computer's owner names.",
                "read Does, which says whom each program answers",
            ),
            older(
                "LentTo",
                "LentTo",
                "Whom an owner lent their computers to with LendTo.",
                "read Does, which says whom each program answers",
            ),
        ]
    }
}
