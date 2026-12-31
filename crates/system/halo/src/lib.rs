//! The `halo` program: the lanes halo carries, the nodes that list themselves, and the programs each one's
//! owner placed there, each running its live code and answering whom that owner lets in.
mod changed;
mod commands;
mod coordinators;
mod counts;
mod does;
mod folders;
mod gave;
mod kept;
mod logs;
mod may;
mod older;
mod open_slots;
mod place;
mod placements;
mod program;
mod read;
mod rules;
mod share;
mod surplus;
mod tables;
#[cfg(test)]
mod tests;
mod tools;
mod upgrade;
mod waiting;

use abi::role::halo::REMEMBERED_DAYS;
pub use halo_contract::*;
pub use program::Halo;
pub(crate) use tables::{HEARS, NODES, PLACED_FOR, TERMS};

fn policy_text(policy: &Option<u64>) -> describe::Value {
    describe::Value::text(match policy {
        Some(policy) => policy.to_string(),
        None => "none".to_owned(),
    })
}

fn does(grants: &[Capability]) -> describe::Value {
    let each = grants.iter().map(|grant| asks_to(*grant).to_lowercase());
    describe::Value::text(each.collect::<Vec<_>>().join("; "))
}

const UNNAMED_BY_PLACE: &str = "whatever it asks for that no name here says: writing to this network as that computer, connecting to other computers, putting files from it here where everyone reads them, and every folder and server its powers can open";

const KEPT_FOR_ITS_LINK: &str = "this network's name, a fingerprint of its founding, and the public keys of the computers that run it with each change of them. None of their addresses";

const WHO_SEES_ITS_ADDRESS: &str = "whoever opens a public link to a page or a file here, also one made before; nobody by such a link while the computers of its validators declare browsers-by-address, as newer ones do where the network has a web address";

const FORGOTTEN: &str = "forgets this network once one of its computers is connected to it again";

fn named(label: &'static str, items: Vec<String>) -> Option<describe::Field> {
    let said = (!items.is_empty()).then(|| items.join(", "));
    said.map(|said| describe::field(label, describe::Value::text(said)))
}

fn accounts(callers: &[u64]) -> Vec<String> {
    callers.iter().map(u64::to_string).collect()
}

fn does_if_any(label: &'static str, grants: &[Capability]) -> Option<describe::Field> {
    (!grants.is_empty()).then(|| describe::field(label, does(grants)))
}

/// Each part of what a program is given on a computer, or of what is taken back, under its own label.
fn parts(of: &Open<Given>, labels: [&'static str; 5]) -> Vec<describe::Field> {
    let [does, acts_in, reads, writes_in, calls] = labels;
    let Some(of) = of.read() else {
        let unread = "something this version has no words for";
        return vec![describe::field(does, describe::Value::text(unread))];
    };
    let folders = |writable: bool| -> Vec<String> {
        let folders = of
            .folders
            .iter()
            .filter(|folder| folder.writable == writable);
        folders.map(|folder| folder.path.clone()).collect()
    };
    let servers = match of.servers.read() {
        Some(Servers::Every) => vec!["every server inside that computer".to_owned()],
        Some(Servers::These(servers)) => servers,
        None => vec!["servers in words this version does not read".to_owned()],
    };
    [
        does_if_any(does, &of.powers),
        named(acts_in, of.targets.clone()),
        named(reads, folders(false)),
        named(writes_in, folders(true)),
        named(calls, servers),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn lets_use_it(callers: &Callers) -> Option<describe::Field> {
    use describe::{Value, field};
    match callers {
        Callers::Everyone => Some(field(
            "lets use it",
            Value::text("everyone in this network"),
        )),
        Callers::Named(people) if people.is_empty() => None,
        Callers::Named(people) => {
            let people = people.iter().copied().map(Value::Account).collect();
            Some(field("lets use it", Value::List(people)))
        }
    }
}

const NO_LIMIT: &str = "no limit";

fn hundredths(cpu: u32) -> String {
    let whole = cpu / 100;
    match cpu % 100 {
        0 => whole.to_string(),
        rest => format!("{whole}.{rest:02}")
            .trim_end_matches('0')
            .to_owned(),
    }
}

fn gigabytes(bytes: u64) -> String {
    let tenths = u128::from(bytes) * 10 / (1 << 30);
    match tenths % 10 {
        0 => format!("{} GB", tenths / 10),
        rest => format!("{}.{rest} GB", tenths / 10),
    }
}

fn limits(node: &[u8], to: &Open<Share>) -> (String, Vec<describe::Field>) {
    use describe::{Value, field};
    let computer = field("computer", Value::text(abi::hex(node)));
    let Some(share) = to.read() else {
        let unread = "in words this version does not read".to_owned();
        return (
            "Limit how much of a computer this network uses".to_owned(),
            vec![computer, field("limit", Value::text(unread))],
        );
    };
    if share == Share::default() {
        return (
            "Let this network use a computer without a limit".to_owned(),
            vec![computer],
        );
    }
    let or_none = |limit: Option<String>| Value::text(limit.unwrap_or_else(|| NO_LIMIT.to_owned()));
    (
        "Limit how much of a computer this network uses".to_owned(),
        vec![
            computer,
            field("CPUs", or_none(share.cpu.map(hundredths))),
            field("memory", or_none(share.memory.map(gigabytes))),
            field("disk", or_none(share.disk.map(gigabytes))),
        ],
    )
}

fn starts(node: &[u8], command: &Command, place: Option<&String>) -> Vec<describe::Field> {
    use describe::{Value, field};
    let version = match command.sha256 {
        Some(sum) => Value::Hash(sum.to_vec()),
        None => Value::text("not known yet, so nothing starts before the next approval names it"),
    };
    let internet = match command.connect.is_empty() {
        true => None,
        false => Some(format!("the internet at port {}", command.ports())),
    };
    let reaches: Vec<String> = internet.into_iter().chain(place.cloned()).collect();
    let reaches = match reaches.is_empty() {
        true => "nothing".to_owned(),
        false => reaches.join(" and "),
    };
    let parts = (command.parts.as_ref()).map(|parts| field("with", Value::text(parts.clone())));
    let first = [
        field("computer", Value::text(abi::hex(node))),
        field("starts", Value::text(command.line())),
    ];
    let limits = [
        field("checksum", version),
        field("writes only in", Value::text(command.folder.clone())),
        field("reaches", Value::text(reaches)),
    ];
    first.into_iter().chain(parts).chain(limits).collect()
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let cap = |cap: &Class| field("cap", Value::text(format!("{cap:?}")));
    let (title, fields) = match op {
        Op::Open { name, cap: capped } => (format!("Open lane · {name}"), vec![cap(capped)]),
        Op::Set {
            name,
            cap: capped,
            enabled,
        } => (
            format!("Set lane · {name}"),
            vec![
                cap(capped),
                field("served", Value::text(if *enabled { "yes" } else { "no" })),
            ],
        ),
        Op::Close { name } => (format!("Close lane · {name}"), vec![]),
        Op::Register { owner } => (
            "Register node".to_owned(),
            vec![field("asks", Value::text(owner.to_string()))],
        ),
        Op::RegisterInvited { name, invite, .. } => (
            format!("Register node by invite · {name}"),
            vec![field("invite", Value::text(abi::hex(invite)))],
        ),
        Op::Claim { node } => (
            "Make a computer yours".to_owned(),
            vec![field("key", Value::text(abi::hex(node)))],
        ),
        Op::Leave => ("Leave as a node".to_owned(), vec![]),
        Op::PlaceOn { program, node, .. } => (
            format!("Place · {program}"),
            vec![field("node", Value::text(abi::hex(node)))],
        ),
        Op::PlaceFor {
            program,
            node,
            callers,
        } => (
            format!("Place · {program}"),
            [
                Some(field("node", Value::text(abi::hex(node)))),
                named(
                    "lets call",
                    callers.as_deref().map(accounts).unwrap_or_default(),
                ),
                (callers.is_none()).then(|| {
                    let owner = "the computer's owner, every agent of theirs and whoever they lend their computers to";
                    field("lets call", Value::text(owner))
                }),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::Place {
            node,
            program,
            does: powers,
            callers,
        } => (
            format!("Put {program} on a computer of mine"),
            [
                Some(field("computer", Value::text(abi::hex(node)))),
                does_if_any("lets it", powers),
                Some(field("lets it besides", Value::text(UNNAMED_BY_PLACE))),
                lets_use_it(callers),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::PlaceWithin {
            node,
            program,
            gives,
            callers,
        } => {
            let labels = [
                "lets it",
                "acts as that computer in",
                "reads",
                "writes in",
                "calls",
            ];
            let computer = field("computer", Value::text(abi::hex(node)));
            (
                format!("Put {program} on a computer of mine"),
                [computer]
                    .into_iter()
                    .chain(parts(gives, labels))
                    .chain(lets_use_it(callers))
                    .collect(),
            )
        }
        Op::TakeBack {
            node,
            program,
            takes,
        } => {
            let labels = [
                "no longer",
                "acts as that computer no longer in",
                "opens no longer",
                "writes no longer in",
                "calls no longer",
            ];
            let computer = field("computer", Value::text(abi::hex(node)));
            (
                format!("Let {program} do less on a computer of mine"),
                [computer].into_iter().chain(parts(takes, labels)).collect(),
            )
        }
        Op::OpenMachine { node, open: true } => (
            "Let everyone in this network use a computer of mine".to_owned(),
            vec![
                field("computer", Value::text(abi::hex(node))),
                field(
                    "lets use",
                    Value::text("every program on it, one put there later too"),
                ),
            ],
        ),
        Op::OpenMachine { node, open: false } => (
            "Let only those named use a computer of mine".to_owned(),
            vec![field("computer", Value::text(abi::hex(node)))],
        ),
        Op::SendWork {
            node,
            program,
            sends,
        } => {
            let title = match sends {
                true => format!("Let a computer take any work of {program}, not only what names it"),
                false => format!("Let a computer take only the work of {program} that names it"),
            };
            (title, vec![field("computer", Value::text(abi::hex(node)))])
        }
        Op::ForOwners { .. }
        | Op::Allow { .. }
        | Op::ChangeAllowed { .. } => (
            "An older op that changes nothing any more".to_owned(),
            vec![],
        ),
        Op::LendTo { add, remove } => (
            "Lend my computers".to_owned(),
            [
                named("to", accounts(add)),
                named("no longer to", accounts(remove)),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::Attach { node, attached } => (
            match attached {
                true => "Let the network place on a node".to_owned(),
                false => "Stop the network placing on a node".to_owned(),
            },
            vec![field("node", Value::text(abi::hex(node)))],
        ),
        Op::Unplace { id } => (format!("Unplace · {id}"), vec![]),
        Op::Terms { id, terms } => (
            format!("Terms · placement {id}"),
            vec![field(
                "labels",
                Value::text(match terms {
                    Some(terms) => terms.labels.join(", "),
                    None => "cleared".to_owned(),
                }),
            )],
        ),
        Op::Optional { program, grants } if grants.is_empty() => {
            (format!("Take away {program}'s optional grants"), vec![])
        }
        Op::Optional { program, grants } => (
            format!("Let {program} do more on nodes"),
            vec![
                field("lets it", does(grants)),
                field("only where", Value::text("the node's owner also allows it")),
            ],
        ),
        Op::Grants {
            program,
            grants: None,
        } => (format!("Take away {program}'s grants"), vec![]),
        Op::Grants {
            program,
            grants: Some(row),
        } => {
            let lets = (!row.grants.is_empty()).then(|| field("lets it", does(&row.grants)));
            let targets = (!row.targets.is_empty())
                .then(|| field("writes to", Value::text(row.targets.join(", "))));
            (
                format!("Let {program} run on nodes"),
                lets.into_iter().chain(targets).collect(),
            )
        }
        Op::PlacersOf { program, policy } => (
            format!("Who says which work lands on {program}'s slots"),
            vec![field("policy", policy_text(policy))],
        ),
        Op::Unlist { node } => (
            "Take a node off the list".to_owned(),
            vec![field("node", Value::text(abi::hex(node)))],
        ),
        Op::TakeOut { node } => (
            "Take a computer out of the network".to_owned(),
            vec![field("computer", Value::text(abi::hex(node)))],
        ),
        Op::Beside { key } => (
            "Say which other key this computer has".to_owned(),
            vec![field("key", Value::text(abi::hex(key)))],
        ),
        Op::Coordinators { list } => (
            "Name the network's coordinators".to_owned(),
            vec![field(
                "coordinators",
                Value::text(match list.is_empty() {
                    true => "none".to_owned(),
                    false => list
                        .iter()
                        .map(|coordinator| {
                            format!("{} at {}", abi::hex(&coordinator.key), coordinator.at)
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                }),
            )],
        ),
        Op::Hears { lost } => (
            "Name the op that tells a program a node stopped running it".to_owned(),
            vec![field("op", Value::count(u64::from(*lost)))],
        ),
        Op::Lacks { grants } => (
            "Say why this computer cannot take a grant".to_owned(),
            grants
                .iter()
                .map(|(grant, why)| field(grant.as_str(), Value::text(why.clone())))
                .collect(),
        ),
        Op::LimitUse { node, to } => limits(node, to),
        Op::Lends { .. } => (
            "Say how much of itself this computer can hold the network to".to_owned(),
            Vec::new(),
        ),
        Op::CarryOn => ("Move halo's older rows on by a page".to_owned(), Vec::new()),
        Op::Follow { program } => (
            "Move a renamed program's slots to its id now".to_owned(),
            vec![field("program", Value::Program(program.clone()))],
        ),
        Op::AllowProgram {
            node,
            program,
            add,
            remove,
        } => (
            match add.is_empty() {
                true => format!("Let {program} do less on a computer of mine"),
                false => format!("Let {program} do more on a computer of mine"),
            },
            [field("computer", Value::text(abi::hex(node)))]
                .into_iter()
                .chain(does_if_any("lets it", add))
                .chain(does_if_any("no longer", remove))
                .collect(),
        ),
        Op::ApproveCommand {
            node,
            program,
            name,
            command,
        } => (
            format!("Let {program} start a command on a computer · {name}"),
            starts(node, command, None),
        ),
        Op::ApproveCommandThatReaches {
            node,
            program,
            name,
            command,
            reaches,
        } => (
            format!("Let {program} start a command on a computer · {name}"),
            starts(node, command, Some(reaches)),
        ),
        Op::TakeBackCommand {
            node,
            program,
            name,
        } => (
            format!("Let {program} start a command no longer · {name}"),
            vec![field("computer", Value::text(abi::hex(node)))],
        ),
        Op::ChangeTerms {
            id,
            add_labels,
            remove_labels,
            reserved,
            add_callers,
            remove_callers,
        } => {
            let reserves = reserved.map(|reserved| if reserved { "yes" } else { "no" });
            let fields = [
                named("adds labels", add_labels.clone()),
                named("removes labels", remove_labels.clone()),
                reserves.map(|reserves| field("reserved", Value::text(reserves))),
                named("lets call", accounts(add_callers)),
                named("lets call no more", accounts(remove_callers)),
            ];
            (
                format!("Change terms · placement {id}"),
                fields.into_iter().flatten().collect(),
            )
        }
        Op::Permit {
            program,
            add,
            optional,
        } => {
            let fields = [
                does_if_any("lets it", &add.grants),
                named("writes to", add.targets.clone()),
                does_if_any("lets it, where a node's owner also allows it", optional),
            ];
            (
                format!("Let {program} do more on nodes"),
                fields.into_iter().flatten().collect(),
            )
        }
        Op::ChangeGrants {
            program,
            add,
            remove,
        } => {
            let fields = [
                does_if_any("lets it", &add.grants),
                does_if_any("no longer", &remove.grants),
                named("writes to", add.targets.clone()),
                named("writes no more to", remove.targets.clone()),
            ];
            (
                format!("Change what {program} may do on nodes"),
                fields.into_iter().flatten().collect(),
            )
        }
        Op::ChangeOptional {
            program,
            add,
            remove,
        } => {
            let only_where = field("only where", Value::text("the node's owner also allows it"));
            let fields = [
                does_if_any("lets it", add),
                does_if_any("no longer", remove),
                Some(only_where),
            ];
            (
                format!("Change what more {program} may do on nodes"),
                fields.into_iter().flatten().collect(),
            )
        }
        Op::StartAgain { node } => (
            "Start a computer's node again".to_owned(),
            vec![
                field("node", Value::text(abi::hex(node))),
                field(
                    "meanwhile",
                    Value::text(
                        "agents' answers and new calls there wait some seconds, and so does the network if that computer alone runs it; commands and builds under way go on",
                    ),
                ),
            ],
        ),
        Op::ReadLog {
            node,
            program,
            before,
            lines,
        } => (
            format!("Read what {program} logged on a computer"),
            [
                Some(field("computer", Value::text(abi::hex(node)))),
                Some(field("lines", Value::count(u64::from(*lines)))),
                before.map(|before| field("before line", Value::count(before))),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        Op::LogRead { ask, read } => (
            format!("What a program logged on this computer · reading {ask}"),
            match read {
                Ok(_) => Vec::new(),
                Err(why) => vec![field("not read", Value::text(why.clone()))],
            },
        ),
        Op::AnswerLogAsk { node, ask, lets } => {
            let seen = lets.iter().flat_map(|seen| {
                [
                    field("lines", Value::count(u64::from(seen.lines))),
                    field("before line", Value::count(seen.before)),
                    field("sha256 of them", Value::text(abi::hex(&seen.sha256))),
                ]
            });
            (
                match lets {
                    Some(_) => format!("Let lines of a log on a computer of mine be read · reading {ask}"),
                    None => format!("Let nothing of a log be read · reading {ask}"),
                },
                [field("computer", Value::text(abi::hex(node)))]
                    .into_iter()
                    .chain(seen)
                    .collect(),
            )
        }
        Op::ChangeLogReaders { node, add, remove } => {
            let people = |label, people: &[u64]| {
                let each = people.iter().copied().map(Value::Account).collect();
                (!people.is_empty()).then(|| field(label, Value::List(each)))
            };
            (
                match add.is_empty() {
                    true => "Let the logs of a computer of mine be read by fewer".to_owned(),
                    false => "Let the logs of a computer of mine be read".to_owned(),
                },
                [
                    Some(field("computer", Value::text(abi::hex(node)))),
                    people("by", add),
                    people("no longer by", remove),
                ]
                .into_iter()
                .flatten()
                .collect(),
            )
        }
        Op::ChangeCoordinators { add, remove } => {
            let at = |coordinator: &Coordinator| {
                format!("{} at {}", abi::hex(&coordinator.key), coordinator.at)
            };
            let fields = [
                named("lists", add.iter().map(at).collect()),
                named(
                    "takes off",
                    remove.iter().map(|key| abi::hex(key)).collect(),
                ),
            ];
            (
                "Change the network's coordinators".to_owned(),
                fields.into_iter().flatten().collect(),
            )
        }
        Op::OpenByLink { through } => match through.is_empty() {
            true => (
                "Let this network be found by its link no longer".to_owned(),
                vec![field("each server that kept it", Value::text(FORGOTTEN))],
            ),
            false => (
                "Let this network be found by its link".to_owned(),
                vec![
                    field(
                        "through",
                        Value::text(
                            (through.iter().map(|key| abi::hex(key)))
                                .collect::<Vec<_>>()
                                .join(", "),
                        ),
                    ),
                    field("that server keeps", Value::text(KEPT_FOR_ITS_LINK)),
                    field(
                        "who can look it up",
                        Value::text("anyone who has this network's link"),
                    ),
                    field(
                        "who can see the internet address of its computer",
                        Value::text(WHO_SEES_ITS_ADDRESS),
                    ),
                    field(
                        "until",
                        Value::text(format!(
                            "this network votes it off, or none of its computers was connected for {REMEMBERED_DAYS} days"
                        )),
                    ),
                ],
            ),
        },
    };
    describe::Description { title, fields }
}
