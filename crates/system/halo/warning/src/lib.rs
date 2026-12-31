//! The `halo` program's `ducktape.warning` module: what an op lets a program do on a person's computer and
//! whom it lets use it, in the words the app asks them with before their key signs it. That card is the one
//! place where a computer's owner is asked, whichever app or agent wants it, so it names the program, each
//! power and each person let in, and of a command the program may start there all that limits it. And which
//! of its ops count, and so take the guard of an account that has one.
#[macro_use(say)]
extern crate sentence as _;

#[cfg(test)]
mod tests;

use describe::{DRAWN, Description, Value, around};
use halo_contract::{Callers, Capability, Command, Given, Op, Open, Servers, named_by_place};

use crate::sentences::PACK;

describe::export!(Op, warning, counts = halo_contract::counts);

pub fn warning(op: &Op) -> Description {
    match op {
        Op::PlaceWithin {
            node,
            program,
            gives,
            callers,
        } => {
            let gives = Gives::This(gives);
            placed(node, program, gives, callers, Log::Kept)
        }
        Op::Place {
            node,
            program,
            does,
            callers,
        } => placed(node, program, Gives::AllBeside(does), callers, Log::Kept),
        Op::PlaceOn { node, program, .. } => placed(
            node,
            program,
            Gives::AllBeside(&[]),
            &Callers::Named(Vec::new()),
            Log::NotKept,
        ),
        Op::PlaceFor {
            node,
            program,
            callers: Some(callers),
        } => placed(
            node,
            program,
            Gives::AllBeside(&[]),
            &Callers::Named(callers.clone()),
            Log::NotKept,
        ),
        Op::PlaceFor {
            node,
            program,
            callers: None,
        } => placed_for_its_owner(node, program),
        Op::OpenMachine { node, open: true } => opened(node),
        Op::Attach {
            node,
            attached: true,
        } => attached(node),
        Op::LendTo { add, .. } if !add.is_empty() => lent(add),
        Op::ChangeTerms {
            id, add_callers, ..
        } if !add_callers.is_empty() => let_in(*id, &Callers::Named(add_callers.clone())),
        Op::Terms { id, terms } => {
            let callers = terms.as_ref().and_then(|terms| terms.callers.clone());
            match callers {
                None => let_in(*id, &Callers::Everyone),
                Some(named) if named.is_empty() => Description::default(),
                Some(named) => let_in(*id, &Callers::Named(named)),
            }
        }
        Op::AllowProgram {
            node, program, add, ..
        } => asked(node, program, add),
        Op::ApproveCommand {
            node,
            program,
            command,
            ..
        } => starts(node, program, command, None),
        Op::ApproveCommandThatReaches {
            node,
            program,
            command,
            reaches,
            ..
        } => starts(node, program, command, Some(reaches)),
        Op::ChangeLogReaders { node, add, .. } if !add.is_empty() => read_from_now_on(node, add),
        Op::Open { .. }
        | Op::Set { .. }
        | Op::Close { .. }
        | Op::Register { .. }
        | Op::RegisterInvited { .. }
        | Op::Leave
        | Op::Unplace { .. }
        | Op::Claim { .. }
        | Op::TakeBack { .. }
        | Op::OpenMachine { .. }
        | Op::SendWork { .. }
        | Op::ChangeTerms { .. }
        | Op::Optional { .. }
        | Op::ChangeOptional { .. }
        | Op::Grants { .. }
        | Op::ChangeGrants { .. }
        | Op::Permit { .. }
        | Op::Allow { .. }
        | Op::ChangeAllowed { .. }
        | Op::Attach { .. }
        | Op::PlacersOf { .. }
        | Op::ForOwners { .. }
        | Op::LendTo { .. }
        | Op::TakeBackCommand { .. }
        | Op::Unlist { .. }
        | Op::TakeOut { .. }
        | Op::Beside { .. }
        | Op::Coordinators { .. }
        | Op::ChangeCoordinators { .. }
        | Op::OpenByLink { .. }
        | Op::Hears { .. }
        | Op::Lacks { .. }
        | Op::LimitUse { .. }
        | Op::Lends { .. }
        | Op::CarryOn
        | Op::Follow { .. }
        | Op::StartAgain { .. }
        | Op::ReadLog { .. }
        | Op::LogRead { .. }
        | Op::AnswerLogAsk { .. }
        | Op::ChangeLogReaders { .. } => Description::default(),
    }
}

/// Where a program stands in a sentence that has people at [`DRAWN`].
const THE_PROGRAM: &str = "\u{e000}";

/// The line `sentence` is, with `people` where it has [`DRAWN`] and `program` where it has [`THE_PROGRAM`].
fn both(sentence: &str, people: &[Value], program: &str) -> Vec<Value> {
    let parts = sentence.split(THE_PROGRAM);
    let parts: Vec<Vec<Value>> = parts.map(|part| around(part.to_owned(), people)).collect();
    parts.join(&[Value::Program(program.to_owned())][..])
}

fn listed(accounts: &[u64]) -> Vec<Value> {
    let each = accounts
        .iter()
        .map(|account| vec![Value::Account(*account)]);
    each.collect::<Vec<_>>().join(&[Value::text(", ")][..])
}

/// Whether the computer keeps what the program logs there from the op on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Log {
    Kept,
    NotKept,
}

/// What an op lets a program do there: exactly what it says, or, from an op that has no more than the
/// powers' names, those and all that no name says (`named_by_place`).
#[derive(Clone, Copy)]
enum Gives<'a> {
    This(&'a Open<Given>),
    AllBeside(&'a [Capability]),
}

impl Gives<'_> {
    fn said(self) -> Vec<Vec<Value>> {
        match self {
            Gives::This(given) => each_part(given),
            Gives::AllBeside(does) => {
                let named = does.iter().filter(|power| named_by_place(**power));
                let mut each: Vec<Vec<Value>> = named.map(|power| line(can(*power))).collect();
                each.extend(seen_by_what_it_runs(does));
                each.push(line(say!(it_can_do_all_in_its_name)));
                each
            }
        }
    }

    /// What it writes, it writes in the computer's name, which the card names last.
    fn names_the_computer(self, computer: &[Value]) -> Vec<Value> {
        let writes = match self {
            Gives::This(given) => given
                .read()
                .is_some_and(|given| given.has(Capability::Submit)),
            Gives::AllBeside(_) => false,
        };
        let sentence = match writes {
            true => say!(what_it_writes_carries_its_name, computer = DRAWN),
            false => say!(that_computer_is, computer = DRAWN),
        };
        around(sentence, computer)
    }
}

fn line(said: impl Into<String>) -> Vec<Value> {
    vec![Value::text(said.into())]
}

/// The powers of a card, those that open most of the computer first, whichever way the op has them. Submit is
/// its last line.
const IN_ORDER: [Capability; 14] = [
    Capability::Shell,
    Capability::Process,
    Capability::Confined,
    Capability::Command,
    Capability::Screen,
    Capability::Input,
    Capability::Loopback,
    Capability::Counts,
    Capability::Http,
    Capability::Secrets,
    Capability::Workdir,
    Capability::Upload,
    Capability::Lane,
    Capability::Abroad,
];

/// What a sandbox on a Mac leaves open to the commands that `powers` let a program run there. Shell's own line
/// says as much.
fn seen_by_what_it_runs(powers: &[Capability]) -> Option<Vec<Value>> {
    let has = |power| powers.contains(&power);
    let shut_in = has(Capability::Process) || has(Capability::Confined);
    let sees = shut_in && !has(Capability::Shell);
    sees.then(|| line(say!(it_can_see_how_others_started_on_mac)))
}

/// A line for each part of `given`. A folder, a server and a program it acts in stand there whether or not
/// the power that opens them does, since another op may bring that one.
fn each_part(given: &Open<Given>) -> Vec<Vec<Value>> {
    let known = given.read().unwrap_or_default();
    let reads_all = (known.folders.iter()).any(|folder| folder.path == "/");
    let servers = known.servers.read();
    let is_worded = |power: &Capability| *power == Capability::Submit || IN_ORDER.contains(power);
    let has_no_words =
        Open::of(&known) != *given || servers.is_none() || !known.powers.iter().all(is_worded);

    let powers = IN_ORDER.into_iter().filter(|power| known.has(*power));
    let powers = powers.filter(|power| *power != Capability::Loopback);
    let mut each: Vec<Vec<Value>> = powers
        .map(|power| match power {
            Capability::Process if !reads_all => line(say!(it_can_run_commands_shut_in)),
            power => line(can(power)),
        })
        .collect();
    each.extend(seen_by_what_it_runs(&known.powers));
    each.extend((known.folders.iter()).filter_map(|folder| {
        let path = folder.path.as_str();
        let said_with_process = path == "/" && known.has(Capability::Process);
        match folder.writable {
            true => Some(line(say!(its_commands_can_change_folder, folder = path))),
            false if said_with_process => None,
            false => Some(line(say!(its_commands_can_read_folder, folder = path))),
        }
    }));
    match servers {
        Some(Servers::These(named)) if !named.is_empty() => {
            let servers = named.join(", ");
            each.push(line(say!(it_can_talk_to_servers_there, servers = &servers)));
        }
        Some(Servers::These(_)) if !known.has(Capability::Loopback) => {}
        _ => each.push(line(can(Capability::Loopback))),
    }
    each.extend(known.targets.iter().map(|target| match target.as_str() {
        "blobs" => line(say!(it_can_act_in_blobs)),
        target => around(
            say!(it_can_act_in_program, program = DRAWN),
            &[Value::Program(target.to_owned())],
        ),
    }));
    if has_no_words {
        each.push(line(say!(it_can_do_what_has_no_words)));
    }
    each
}

fn placed(node: &[u8], program: &str, gives: Gives, callers: &Callers, log: Log) -> Description {
    let computer = [Value::Key(node.to_vec())];
    let named = [Value::Program(program.to_owned())];
    Description::warning(PACK.in_each(|| {
        let ask = match callers {
            Callers::Everyone => around(say!(let_everyone_use_program, program = DRAWN), &named),
            Callers::Named(people) if people.is_empty() => {
                around(say!(put_program_there, program = DRAWN), &named)
            }
            Callers::Named(people) => {
                let ask = say!(
                    let_people_use_program,
                    people = DRAWN,
                    program = THE_PROGRAM
                );
                both(&ask, &listed(people), program)
            }
        };
        let keeps = (log == Log::Kept).then(|| line(say!(computer_keeps_its_log)));
        let told = [ask].into_iter().chain(gives.said()).chain(keeps);
        told.chain([gives.names_the_computer(&computer)]).collect()
    }))
}

fn read_from_now_on(node: &[u8], people: &[u64]) -> Description {
    let computer = [Value::Key(node.to_vec())];
    Description::warning(PACK.in_each(|| {
        vec![
            around(
                say!(let_people_read_logs_there, people = DRAWN),
                &listed(people),
            ),
            vec![Value::text(say!(every_log_until_taken_back))],
            vec![Value::text(say!(everyone_sees_what_was_read))],
            around(say!(that_computer_is, computer = DRAWN), &computer),
        ]
    }))
}

fn placed_for_its_owner(node: &[u8], program: &str) -> Description {
    let program = [Value::Program(program.to_owned())];
    let computer = [Value::Key(node.to_vec())];
    Description::warning(PACK.in_each(|| {
        vec![
            around(say!(let_your_agents_use_program, program = DRAWN), &program),
            line(say!(it_can_do_all_in_its_name)),
            around(say!(that_computer_is, computer = DRAWN), &computer),
        ]
    }))
}

fn opened(node: &[u8]) -> Description {
    let computer = [Value::Key(node.to_vec())];
    Description::warning(PACK.in_each(|| {
        vec![
            vec![Value::text(say!(let_everyone_use_computer))],
            vec![Value::text(say!(it_goes_for_every_program))],
            vec![Value::text(say!(who_may_run_commands_can))],
            around(say!(that_computer_is, computer = DRAWN), &computer),
        ]
    }))
}

fn attached(node: &[u8]) -> Description {
    let computer = [Value::Key(node.to_vec())];
    Description::warning(PACK.in_each(|| {
        vec![
            vec![Value::text(say!(let_the_network_put_programs))],
            around(say!(that_computer_is, computer = DRAWN), &computer),
        ]
    }))
}

fn lent(people: &[u64]) -> Description {
    Description::warning(PACK.in_each(|| {
        vec![around(
            say!(let_people_use_your_computers, people = DRAWN),
            &listed(people),
        )]
    }))
}

fn let_in(slot: u64, callers: &Callers) -> Description {
    Description::warning(PACK.in_each(|| {
        let ask = match callers {
            Callers::Everyone => vec![Value::text(say!(let_everyone_use_a_program, slot = slot))],
            Callers::Named(people) => around(
                say!(let_people_use_a_program, people = DRAWN, slot = slot),
                &listed(people),
            ),
        };
        vec![ask]
    }))
}

fn asked(node: &[u8], program: &str, add: &[Capability]) -> Description {
    if add.is_empty() {
        return Description::default();
    }
    let program = [Value::Program(program.to_owned())];
    let computer = [Value::Key(node.to_vec())];
    Description::warning(PACK.in_each(|| {
        let ask = around(say!(let_program_do_this, program = DRAWN), &program);
        let ends = around(say!(that_computer_is, computer = DRAWN), &computer);
        let told = [ask].into_iter().chain(Gives::AllBeside(add).said());
        told.chain([ends]).collect()
    }))
}

/// The card shows each part of the approval: `line` the file and its words, the rest here. A part added
/// later doesn't compile until it has its place too.
fn starts(node: &[u8], program: &str, command: &Command, reaches: Option<&String>) -> Description {
    let program = [Value::Program(program.to_owned())];
    let computer = [Value::Key(node.to_vec())];
    let Command {
        file: _,
        words: _,
        parts,
        sha256,
        folder,
        connect,
    } = command;
    let ports = command.ports();
    Description::warning(PACK.in_each(|| {
        let internet = match connect.is_empty() {
            true => say!(it_cannot_use_internet).to_owned(),
            false => say!(it_can_use_internet_at_ports, ports = &ports),
        };
        let version = match sha256 {
            Some(_) => say!(only_this_version_starts),
            None => say!(nothing_starts_yet),
        };
        let reads = parts
            .as_ref()
            .map(|parts| say!(it_can_read_all_in_folder, folder = parts));
        let told = [
            command.line(),
            say!(it_can_write_only_in_folder, folder = folder),
        ];
        let place = reaches.map(|place| say!(it_can_reach_one_place, place = place));
        let on_a_mac = say!(it_can_see_how_others_started_on_mac).to_owned();
        let told = told.into_iter().chain(reads).chain([on_a_mac, internet]);
        let told = told.chain(place);
        let told = told.map(|told| vec![Value::text(told)]);
        let decides = around(say!(program_decides_for_you, program = DRAWN), &program);
        let ends = around(say!(that_computer_is, computer = DRAWN), &computer);
        [around(
            say!(let_program_start_this, program = DRAWN),
            &program,
        )]
        .into_iter()
        .chain(told)
        .chain([decides, vec![Value::text(version)], ends])
        .collect()
    }))
}

fn can(power: Capability) -> &'static str {
    match power {
        Capability::Http => say!(it_can_use_internet),
        Capability::Secrets => say!(it_can_keep_keys_there),
        Capability::Process => say!(it_can_run_commands_in_sandbox),
        Capability::Workdir => say!(it_can_keep_files_in_folder),
        Capability::Shell => say!(it_can_run_any_command),
        Capability::Screen => say!(it_can_see_your_screen),
        Capability::Input => say!(it_can_move_mouse_and_type),
        Capability::Loopback => say!(it_can_talk_to_apps_there),
        Capability::Command => say!(it_can_start_what_you_approve),
        Capability::Counts => say!(it_can_see_what_other_apps_ask),
        Capability::Confined => say!(it_can_run_commands_in_its_folder),
        Capability::Upload => say!(it_can_put_files_on_network),
        Capability::Lane => say!(it_can_connect_to_computers),
        Capability::Abroad => say!(it_can_connect_outside),
        Capability::Submit | Capability::Other(_) => say!(it_can_do_what_has_no_words),
    }
}

sentence::sentences!();
