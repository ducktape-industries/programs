//! The reader's own computers: the line that adds one, the one that comes, what each runs and whom that
//! answers, why it cannot, the switch that opens one to everyone, what an update asks for, what else runs
//! on computers, one that asks to be theirs, and taking one out.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::{Later, Open};
use ducklink::{Brings, Lets, NetworkLink};
use halo_contract as contract;
use halo_contract::{
    Asking, Callers, Capability, Contract as Halo, Coordinator, Given, Grants, Logs, Op, Share,
    Which, given,
};
use program::requires::{self, Stated, StatedHalo, StatedOnAComputer};
use programs_role::{Contract as Programs, Entry, UnderName};
use validators_role::{
    Decision, Motion, Outcome as Went, PassedVote, VoteStands, Voted, Voter, WhichVotes,
};
use view::methods::{
    BlobSection, ChainDoor, DeviceInvite, GuardHere, HaloAt, HaloDoor, HostNavigate, HostRoute,
    HostSession, InviteCreate, InviteDevice, LinkPlace, OpBulk, OpOut, PersonCheck,
    ProgramDescribe, Sectioned, Session, Submit, Submitted, WatchGuard, refusal,
};
use view::testing::laid::laid;

use super::*;
use crate::hosting::WorksFor;

mod limits;
mod logs;
mod others;
mod preview;
mod runs;

const READER: u64 = 1;
const SHELL: &str = "example/shell";
const TESTS: &str = "example/tests";
const SILENT: &str = "example/silent";
const LETTERS: &str = "example/letters";
const GONE: &str = "example/gone";
/// Nothing of it runs on a computer.
const LEDGER: &str = "example/ledger";
const SHED: [u8; 32] = [0x47; 32];
const STUDIO: [u8; 32] = [0x7b; 32];
const TEXT: &str = "duck://#ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const LABEL: &str = "node=47474747";
const JOIN: &str = "curl -fsSL https://install.example/join | sh -s --";
const LINE: &str =
    "curl -fsSL https://install.example/join | sh -s -- 'duck://#ABCDEFGHJKMNPQRSTUVWXYZ23456789'";

#[derive(Clone, Debug)]
struct Slot {
    id: u64,
    program: String,
    /// Whom its owner lets ask it, none for everyone.
    callers: Option<Vec<u64>>,
    /// The network sends it no work that names no computer.
    reserved: bool,
}

fn slot(id: u64, program: &str, callers: Option<Vec<u64>>) -> Slot {
    Slot {
        id,
        program: program.into(),
        callers,
        reserved: true,
    }
}

fn sent_its_work(slot: Slot) -> Slot {
    Slot {
        reserved: false,
        ..slot
    }
}

#[derive(Clone)]
struct Machine {
    key: Vec<u8>,
    owner: Option<u64>,
    asks: Option<u64>,
    says_name: Option<&'static str>,
    /// What its owner lets each program do there.
    may: Vec<(&'static str, Given)>,
    /// Its core opens to each program what its owner gave that one, and no more.
    holds_each_to_its_own: bool,
    lacks: Vec<(Capability, String)>,
    /// It does what it lacks but for the part its reason names.
    lacks_a_part: bool,
    says_why: bool,
    slots: Vec<Slot>,
    fails: Option<String>,
    /// Everyone may use every program there.
    is_open: bool,
    has_no_account: Option<&'static str>,
    node: Option<Vec<u8>>,
    limit: Share,
    /// The most it says it can be held to, none before its release knows limits.
    most: Option<Share>,
    logs: Option<Logs>,
}

#[derive(Clone, Default)]
struct World {
    validators: Vec<Vec<u8>>,
    residents: Vec<Vec<u8>>,
    machines: Vec<Machine>,
    refuses: Option<String>,
    pages: usize,
    here: Option<Vec<u8>>,
    servers: Vec<Coordinator>,
    /// What the network newly lets a program ask for beside what it needs.
    asks_more: Option<(&'static str, Capability)>,
    /// What a program's code needs more since its update landed.
    needs_more: Option<(&'static str, Grants)>,
    /// Whether the network lets it ask for that yet.
    lets_that: bool,
    /// How many votes pass a motion.
    needed: u64,
    /// The votes that are open.
    open: Vec<VoteStands>,
    /// Which person votes for a validator, where one does.
    people: Vec<(Vec<u8>, u64)>,
    /// A program the network has yet to let on a computer.
    yet_to_let: Option<&'static str>,
    /// Why halo did not take what the vote that passed last carries.
    left_out: Option<&'static str>,
}

type Shared = Rc<RefCell<World>>;

impl Machine {
    fn may(&self, program: &str) -> Given {
        let mut said = self.may.iter().filter(|(said, _)| *said == program);
        said.next().map(|(_, may)| may.clone()).unwrap_or_default()
    }

    fn says(&mut self, program: &str, gives: &Given) {
        let may = given::with(self.may(program), gives);
        self.may.retain(|(said, _)| *said != program);
        let program = PROGRAMS.into_iter().find(|each| *each == program);
        self.may.push((program.unwrap(), may));
    }

    fn lets(&mut self, program: &str) {
        self.says(program, &given::powers(&needs(program)));
    }

    /// All that opens there with `given`.
    fn opened(&self, given: Given) -> Given {
        match self.holds_each_to_its_own {
            true => given,
            false => given::with_all_that_opens(given),
        }
    }

    fn can(&self, need: &Capability) -> bool {
        self.lacks_a_part || !self.lacks.iter().any(|(lacked, _)| lacked == need)
    }

    fn runs(&self, slot: &Slot) -> bool {
        let may = self.may(&slot.program);
        let has = |need: &Capability| may.has(*need) && self.can(need);
        self.fails.is_none() & needs(&slot.program).iter().all(has)
    }
}

fn relay() -> Coordinator {
    Coordinator {
        key: vec![0x74; 32],
        at: "relay.example.org:9100".into(),
    }
}

fn shed() -> Machine {
    Machine {
        key: SHED.to_vec(),
        owner: Some(READER),
        asks: Some(READER),
        says_name: None,
        may: Vec::new(),
        holds_each_to_its_own: true,
        lacks: Vec::new(),
        lacks_a_part: false,
        says_why: true,
        slots: Vec::new(),
        fails: None,
        is_open: false,
        has_no_account: None,
        node: None,
        limit: Share::default(),
        most: Some(Share::default()),
        logs: None,
    }
}

fn studio() -> Machine {
    Machine {
        key: STUDIO.to_vec(),
        owner: None,
        says_name: Some("studio"),
        ..shed()
    }
}

fn needs(program: &str) -> Vec<Capability> {
    match program {
        SHELL => vec![Capability::Shell],
        TESTS => vec![Capability::Process],
        _ => vec![Capability::Shell, Capability::Http],
    }
}

fn says(program: &str) -> Option<StatedOnAComputer> {
    use WorksFor::{Named, Network};
    let (title, says, works_for) = match program {
        SHELL => ("Commands", "Agents run commands on it.", Named),
        TESTS => ("Tests", "Projects are tested here.", Named),
        LETTERS => ("Letters", "Carries letters between networks.", Network),
        _ => return None,
    };
    Some(StatedOnAComputer {
        title: title.into(),
        says: says.into(),
        works_for,
    })
}

const PROGRAMS: [&str; 5] = [SHELL, TESTS, SILENT, LETTERS, GONE];

impl World {
    fn code(&self, program: &str) -> abi::BlobId {
        let at = PROGRAMS.iter().position(|each| *each == program);
        let at = at.unwrap_or(0x99);
        let updates = usize::from(self.since_its_update(program) != Grants::default());
        abi::BlobId::Sha256([(at + updates * PROGRAMS.len()) as u8; 32])
    }

    fn since_its_update(&self, program: &str) -> Grants {
        let more = self.needs_more.as_ref();
        let more = more.filter(|(needs, _)| *needs == program);
        more.map(|(_, more)| more.clone()).unwrap_or_default()
    }

    /// What its code says that it needs.
    fn states(&self, program: &str) -> Grants {
        let more = self.since_its_update(program);
        Grants {
            grants: [needs(program), more.grants].concat(),
            targets: more.targets,
        }
    }

    fn lets(&self, program: &str) -> Grants {
        match self.lets_that {
            true => self.states(program),
            false => Grants {
                grants: needs(program),
                targets: Vec::new(),
            },
        }
    }
}

fn listed(machine: &Machine) -> contract::Node {
    contract::Node {
        key: machine.key.clone(),
        owner: machine.owner,
        asks: machine.asks,
        since: 4100,
    }
}

fn beside(world: &World, key: &[u8]) -> Option<Vec<u8>> {
    let mut machines = world.machines.iter();
    let itself = machines.clone().find(|machine| machine.key == key);
    let halo = machines.find(|machine| machine.node.as_deref() == Some(key));
    let node = itself.and_then(|machine| machine.node.clone());
    node.or(halo.map(|halo| halo.key.clone()))
}

fn computer(world: &World, machine: &Machine) -> contract::Computer {
    let runs = contract::Runs {
        commit: None,
        core: None,
        protocol: 1,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(false),
        caught_up: Later(None),
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(machine.holds_each_to_its_own),
    };
    contract::Computer {
        key: machine.key.clone(),
        owner: machine.owner,
        since: 4100,
        beside: beside(world, &machine.key),
        runs: Some(Open::of(&runs)),
        lent: Open::of(&contract::Lent {
            share: Open::of(&machine.limit),
            most: machine.most.as_ref().map(Open::of),
            anyone: Later(machine.is_open),
        }),
    }
}

/// What it does on `machine` once its owner lets it, beside what they gave it.
fn gives(world: &World, machine: &Machine, program: &str) -> Given {
    let Grants { grants, targets } = world.lets(program);
    let more = world.asks_more.filter(|(asks, _)| *asks == program);
    let more: Vec<Capability> = more.map(|(_, power)| power).into_iter().collect();
    let may = machine.may(program);
    let takes = Given {
        powers: contract::placed_with(&grants, &more, &may.powers),
        targets,
        ..Given::default()
    };
    given::with(may, &machine.opened(takes))
}

/// What the network lets a program do on computers, and what an `Op::Place` on `machine` would name of it.
fn permitted(
    world: &World,
    machine: Option<&Machine>,
    program: &str,
) -> Option<Open<contract::Permitted>> {
    let is_let = PROGRAMS.contains(&program) & (world.yet_to_let != Some(program));
    let given = machine.map(|machine| gives(world, machine, program));
    let does = given.as_ref().map(|given| given.powers.clone());
    let runs = |machine: &Machine| machine.slots.iter().any(|slot| slot.program == program);
    is_let.then(|| {
        Open::of(&contract::Permitted {
            grants: world.lets(program),
            optional: Vec::new(),
            does: does.unwrap_or_default(),
            placed: machine.is_some_and(runs),
            given: Later(given.as_ref().map(Open::of)),
        })
    })
}

fn does(world: &World, machine: &Machine, program: &str) -> contract::Does {
    let needs = world.lets(program);
    let given = machine.may(program);
    let gives = gives(world, machine, program);
    let slot = machine.slots.iter().find(|slot| slot.program == program);
    let lacked = machine.lacks.iter();
    let lacked = lacked.filter(|(lacked, _)| needs.grants.contains(lacked));
    let named = |given: Given| {
        let powers = given.powers.into_iter();
        powers
            .filter(|power| contract::named_by_place(*power))
            .collect::<Vec<_>>()
    };
    let more = world.asks_more.filter(|(asks, _)| *asks == program);
    let more = more.map(|(_, power)| power);
    let asked = [needs.grants.clone(), Vec::from_iter(more)].concat();
    let needs = Given {
        powers: needs.grants.clone(),
        targets: needs.targets,
        ..Given::default()
    };
    let unsaid = given::beyond(&given, &needs);
    contract::Does {
        program: program.into(),
        for_owners: true,
        listed: Later(slot.and_then(|slot| slot.callers.clone())),
        stands: slot.map(|slot| contract::Stands {
            id: slot.id,
            callers: slot.callers.clone().filter(|_| !machine.is_open),
            for_its_owner: false,
            unrunnable: machine.fails.clone(),
        }),
        lacks: lacked
            .map(|(grant, why)| (*grant, machine.says_why.then(|| why.clone())))
            .collect(),
        asks: Later(named(given::beyond(&given, &given::powers(&asked)))),
        is_kept_back: Later(!given::is_nothing(&unsaid)),
        kept_back: named(unsaid),
        gives: Later(Some(Open::of(&gives))),
        placing: Later(named(gives)),
        given: Later(Some(Open::of(&given))),
        may: Later(named(given)),
    }
}

fn halo_answers(world: &World, query: contract::Query) -> contract::Reply {
    use contract::{Query, Reply};
    let machine = |key: &[u8]| {
        let mut machines = world.machines.iter();
        machines.find(|machine| machine.key == key).cloned()
    };
    let every = |after: Option<Vec<u8>>, limit: Option<u32>| {
        let mut nodes: Vec<_> = world.machines.iter().map(listed).collect();
        nodes.sort_by(|one, other| one.key.cmp(&other.key));
        nodes.retain(|node| after.as_ref().is_none_or(|after| node.key > *after));
        let more = limit.is_some_and(|limit| nodes.len() > limit as usize);
        nodes.truncate(limit.unwrap_or(100) as usize);
        let next = nodes.last().filter(|_| more).map(|node| node.key.clone());
        (nodes, next)
    };
    let placed = |machine: &Machine, slot: &Slot| contract::Placement {
        id: slot.id,
        node: machine.key.clone(),
        program: slot.program.clone(),
        code: world.code(&slot.program),
        grants: Vec::new(),
        folder: None,
        by: READER,
        since: 4150,
    };
    match query {
        Query::Computers {
            which: Which::Of(owner),
            ..
        } => Reply::Computers {
            computers: (world.machines.iter())
                .filter(|machine| machine.owner == Some(owner))
                .map(|machine| Open::of(&computer(world, machine)))
                .collect(),
            next: None,
        },
        Query::Nodes { after, limit } => {
            let (nodes, next) = every(after, limit);
            Reply::Nodes {
                height: 4200,
                nodes,
                next,
            }
        }
        Query::Node { key } => Reply::Node(machine(&key).as_ref().map(listed)),
        Query::Asking { account, .. } => Reply::Asking {
            height: 4200,
            nodes: (world.machines.iter())
                .filter(|machine| machine.owner.is_none() & (machine.asks == Some(account)))
                .map(|machine| Asking {
                    key: machine.key.clone(),
                    since: 4100,
                    name: machine.says_name.map(str::to_owned),
                    starts: false,
                })
                .map(|asking| Open::of(&asking))
                .collect(),
            next: None,
        },
        Query::GrantsOf { .. } => Reply::GrantsOf {
            height: 4200,
            grants: PROGRAMS
                .iter()
                .map(|program| contract::ProgramGrants {
                    program: (*program).into(),
                    grants: world.lets(program),
                })
                .collect(),
            next: None,
        },
        Query::Grants { program } => Reply::Grants(Some(world.lets(&program))),
        Query::Optional { .. } => Reply::Optional(Vec::new()),
        Query::Permits { programs, node } => {
            let on = node.as_deref().and_then(machine);
            let programs = programs.iter();
            Reply::Permits(
                programs
                    .map(|program| permitted(world, on.as_ref(), program))
                    .collect(),
            )
        }
        Query::Machine { key } => Reply::Machine(machine(&key).map(|machine| {
            let all = [
                Capability::Submit,
                Capability::Http,
                Capability::Secrets,
                Capability::Process,
                Capability::Shell,
            ];
            all.into_iter().filter(|power| machine.can(power)).collect()
        })),
        Query::Logs { node } => {
            let logs = machine(&node).and_then(|machine| machine.logs);
            Reply::Logs(logs.as_ref().map(Open::of))
        }
        Query::Writes { key } => Reply::Writes(machine(&key).map(|machine| contract::Writes {
            account: machine.has_no_account.is_none().then_some(40),
            why: machine.has_no_account.map(str::to_owned),
        })),
        Query::Does { node, .. } => Reply::Does {
            height: 4200,
            programs: (machine(&node).iter())
                .flat_map(|machine| PROGRAMS.map(|program| does(world, machine, program)))
                .map(|does| Open::of(&does))
                .collect(),
            next: None,
        },
        Query::DoesThere { node, program } => Reply::DoesThere(
            machine(&node).map(|machine| Open::of(&does(world, &machine, &program))),
        ),
        Query::Terms { id } => Reply::Terms((world.machines.iter()).find_map(|machine| {
            let slot = machine.slots.iter().find(|slot| slot.id == id)?;
            Some(contract::Terms {
                labels: vec![LABEL.into()],
                reserved: slot.reserved,
                callers: slot.callers.clone().filter(|_| !machine.is_open),
            })
        })),
        Query::SlotsOf { program, .. } => Reply::SlotsOf {
            height: 4200,
            placements: (world.machines.iter())
                .flat_map(|machine| {
                    let running = machine.slots.iter().filter(|slot| machine.runs(slot));
                    let of_it = running.filter(|slot| slot.program == program);
                    of_it.map(|slot| placed(machine, slot)).collect::<Vec<_>>()
                })
                .collect(),
            next: None,
        },
        Query::Beside { key } => Reply::Beside(beside(world, &key)),
        Query::Coordinators => Reply::Coordinators(contract::Coordinators {
            sequence: 1,
            list: world.servers.clone(),
        }),
        other => panic!("unexpected query: {other:?}"),
    }
}

fn halo_applies(world: &mut World, op: Op) -> Submitted {
    if let Some(why) = world.refuses.take() {
        return Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: Error::new("wrong_state", why),
        };
    }
    let World {
        machines, pages, ..
    } = world;
    match op {
        Op::PlaceWithin {
            node,
            program,
            gives,
            callers,
        } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            let machine = machine.unwrap();
            let gives = gives.read().unwrap();
            let all = machine.opened(given::with(machine.may(&program), &gives));
            assert_eq!(gives, all, "a placement names all it does there");
            machine.says(&program, &gives);
            if let Some(logs) = &mut machine.logs {
                logs.programs.push(program.clone());
            }
            let may = machine.may(&program);
            assert!(needs(&program).iter().all(|need| may.has(*need)));
            let named = match callers {
                Callers::Everyone => None,
                Callers::Named(named) => Some(named),
            };
            let id = 9 + machine.slots.len() as u64;
            let mut slots = machine.slots.iter_mut();
            match (slots.find(|slot| slot.program == program), named) {
                (Some(slot), None) => slot.callers = None,
                (Some(slot), Some(named)) => {
                    slot.callers.iter_mut().for_each(|now| now.extend(&named));
                }
                (None, named) => {
                    let callers = named.map(|named| [vec![READER], named].concat());
                    machine.slots.push(slot(id, &program, callers));
                }
            }
        }
        Op::OpenMachine { node, open } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            machine.unwrap().is_open = open;
        }
        Op::Terms { id, terms } => {
            let mut slots = machines.iter_mut().flat_map(|machine| &mut machine.slots);
            let slot = slots.find(|slot| slot.id == id).unwrap();
            slot.callers = terms.unwrap().callers;
        }
        Op::ChangeTerms {
            id,
            add_callers,
            remove_callers,
            ..
        } => {
            let mut slots = machines.iter_mut().flat_map(|machine| &mut machine.slots);
            let slot = slots.find(|slot| slot.id == id).unwrap();
            let callers = slot.callers.as_mut().unwrap();
            callers.retain(|caller| !remove_callers.contains(caller));
            callers.extend(add_callers);
        }
        Op::Unplace { id } => {
            for machine in machines {
                machine.slots.retain(|slot| slot.id != id);
            }
        }
        Op::Claim { node } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            machine.unwrap().owner = Some(READER);
        }
        Op::Unlist { node } => {
            let more = *pages > 0;
            match more {
                true => *pages -= 1,
                false => machines.retain(|machine| machine.key != node),
            }
            return applied(abi::encode(&contract::Removed {
                slots: Vec::new(),
                more,
            }));
        }
        Op::TakeOut { node } => {
            machines.retain(|machine| machine.key != node);
            return applied(abi::encode(&contract::Removed::default()));
        }
        Op::LimitUse { node, to } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            machine.unwrap().limit = to.read().unwrap();
        }
        Op::AnswerLogAsk { node, ask, .. } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            let logs = machine.unwrap().logs.as_mut().unwrap();
            logs.asks.retain(|pending| pending.ask != ask);
        }
        Op::ChangeLogReaders { node, add, remove } => {
            assert!(add.is_empty(), "the page lets nobody in");
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            let logs = machine.unwrap().logs.as_mut().unwrap();
            logs.readers
                .retain(|reader| !remove.contains(&reader.account));
        }
        other => panic!("not an op of the page: {other:?}"),
    }
    applied(Vec::new())
}

fn applied(output: Vec<u8>) -> Submitted {
    view::testing::applied(output)
}

fn validators_answer(world: &World, query: validators_role::Query) -> validators_role::Reply {
    use validators_role::{Query, Reply};
    match query {
        Query::Computers { .. } => {
            let validators = world.validators.iter().map(|key| (key, Role::Validator));
            let residents = world.residents.iter().map(|key| (key, Role::Resident));
            let members = validators.chain(residents);
            let members =
                members.map(|(key, role)| super::computer(key, Some("10.0.0.1:4000"), role));
            computers_of(&members.collect::<Vec<_>>())
        }
        Query::Voters => {
            let voters = world.validators.iter().map(|key| {
                let person = world.people.iter().find(|(validator, _)| validator == key);
                let person = person.map(|(_, person)| *person);
                Open::of(&Voter {
                    key: key.clone(),
                    computer: person,
                    votes: person,
                })
            });
            Reply::Voters(voters.collect())
        }
        Query::Votes { of, .. } => {
            let votes = match of {
                WhichVotes::Open => world.open.iter().map(Open::of).collect(),
                WhichVotes::These(ids) => ids.into_iter().map(|id| came(world, id)).collect(),
                WhichVotes::Passed => panic!("the page asks for no vote it doesn't name"),
            };
            Reply::Votes {
                needed: world.needed,
                page: page(votes),
            }
        }
        other => panic!("unexpected query: {other:?}"),
    }
}

/// A vote that passed, and what halo made of what it carries.
fn came(world: &World, id: Vec<u8>) -> Open<VoteStands> {
    let outcome = match world.left_out {
        Some(why) => Went::Refused {
            code: "wrong_state".into(),
            why: why.into(),
        },
        None => Went::Applied,
    };
    Open::of(&VoteStands {
        id,
        motion: None,
        voters: Vec::new(),
        from: None,
        asked: None,
        passed: Some(PassedVote {
            asked_by: None,
            at: None,
            decision: Decision {
                height: 4200,
                outcome,
            },
            answered: 4200,
            left_out: Vec::new(),
        }),
    })
}

pub(super) fn agent(number: u64, name: &str, manager: u64, acts: bool) -> identity_role::Profile {
    identity_role::Profile {
        number,
        name: name.into(),
        kind: identity_role::Kind::Program {
            manager,
            category: identity_role::Category::Agent,
            standing: identity_role::Standing::Active,
            script: acts.then(|| identity_role::Script {
                calls: "example/agents".into(),
                config: format!("/{name}"),
            }),
        },
    }
}

fn the_readers_agents() -> Vec<identity_role::Profile> {
    vec![
        agent(20, "scout", READER, true),
        agent(21, "builder", READER, true),
    ]
}

fn opens(signer: &[u8], machines: Vec<Machine>) -> (TestAppContext, Shared) {
    opens_with(the_readers_agents(), signer, machines)
}

fn opens_with(
    agents: Vec<identity_role::Profile>,
    signer: &[u8],
    machines: Vec<Machine>,
) -> (TestAppContext, Shared) {
    let (mut cx, world) = a_network(agents, machines);
    is_opened_by(&mut cx, signer);
    (cx, world)
}

fn a_network(
    agents: Vec<identity_role::Profile>,
    machines: Vec<Machine>,
) -> (TestAppContext, Shared) {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let world = Rc::new(RefCell::new(World {
        machines,
        validators: vec![THIS.to_vec(), OTHER.to_vec()],
        servers: vec![relay()],
        needed: 2,
        ..World::default()
    }));
    let others = [
        agent(22, "validator vps", READER, false),
        agent(30, "guest", 7, true),
        agent(40, "shed", 3, false),
        agent(41, "studio", 3, false),
    ];
    let mut profiles = agents;
    for other in others {
        if profiles.iter().all(|one| one.number != other.number) {
            profiles.push(other);
        }
    }
    let keys = vec![(SHED.to_vec(), 40), (STUDIO.to_vec(), 41)];
    serve_identity(&cx, keys, profiles);
    let (halos, votes) = (world.clone(), world.clone());
    cx.host()
        .handle::<Query<Halo>>(move |query| Ok(halo_answers(&halos.borrow(), query)));
    cx.host()
        .handle::<Query<Validators>>(move |query| Ok(validators_answer(&votes.borrow(), query)));
    let halos = world.clone();
    cx.host()
        .handle::<Submit<Halo>>(move |op| Ok(halo_applies(&mut halos.borrow_mut(), op)));
    cx.host().handle::<ProgramDescribe>(|(program, op)| {
        Ok(Some(match program == contract::PROGRAM {
            true => halo::describe(&abi::decode(&op).unwrap()),
            false => valset::describe(&abi::decode(&op).unwrap()),
        }))
    });
    says_what_runs(&cx, &world);
    let here = world.clone();
    cx.host().handle::<ChainDoor>(move |at| {
        let halo = match at {
            HaloAt::Computer => here.borrow().here.clone(),
            HaloAt::Node => None,
        };
        Ok(halo.map(|key| HaloDoor {
            address: None,
            halo: Some(key),
            ends_with_app: Some(false),
        }))
    });
    let codes = world.clone();
    cx.host().handle::<BlobSection>(move |ask| {
        let world = codes.borrow();
        let is_its_code = |program: &&str| schedule_view::code_id(&world.code(program)) == ask.id;
        let Some(program) = PROGRAMS.into_iter().find(is_its_code) else {
            let section = Some(requires::write(&Stated::default()));
            return Ok(Some(Sectioned { section }));
        };
        let Grants { grants, targets } = world.states(program);
        let stated = Stated {
            on_a_computer: says(program),
            halo: (program != GONE).then(|| StatedHalo {
                grants,
                targets,
                optional: Vec::new(),
            }),
            ..Stated::default()
        };
        Ok(Some(Sectioned {
            section: Some(requires::write(&stated)),
        }))
    });
    cx.host().handle::<InviteDevice>(|()| {
        Ok(DeviceInvite {
            key: vec![5; 32],
            text: TEXT.into(),
        })
    });
    cx.host().handle::<Submit<identity_role::Contract>>(|op| {
        let identity_role::Op::InviteNode { key: Some(key), .. } = op else {
            panic!("not an op of the page: {op:?}");
        };
        let made = identity_role::ComputerInvite {
            key,
            join: JOIN.into(),
            line: None,
        };
        Ok(applied(abi::encode(&made)))
    });
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    (cx, world)
}

fn says_what_runs(cx: &TestAppContext, world: &Shared) {
    use programs_role::{Query as Asked, Reply};
    let codes = world.clone();
    cx.host().handle::<Query<Programs>>(move |query| {
        let world = codes.borrow();
        let runs = |program: &str| Entry {
            program: program.into(),
            code: world.code(program),
            params: Vec::new(),
        };
        Ok(match query {
            Asked::Roster => Reply::Roster {
                height: 4200,
                programs: PROGRAMS.map(runs).to_vec(),
                views: Vec::new(),
            },
            Asked::Names { names, .. } => {
                let names = names.into_iter().map(|name| {
                    let is_run = PROGRAMS.contains(&name.as_str()) | (name == LEDGER);
                    let program = is_run.then(|| runs(&name));
                    Open::of(&UnderName {
                        program,
                        ..UnderName::unheld(name)
                    })
                });
                Reply::Names(names.collect())
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn is_opened_by(cx: &mut TestAppContext, signer: &[u8]) {
    let session = cx.host().stream::<HostSession>();
    cx.open::<Nodes>();
    session.send(Session {
        connected: true,
        chain_id: "workshop#0a1b2c3d".into(),
        signer: abi::hex(signer),
        account: Some(READER),
        endpoint: String::new(),
        ..Default::default()
    });
    cx.run_until_parked();
}

fn row(key: [u8; 32]) -> String {
    format!("nodes-computer-{}", abi::hex(&key))
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Halo>>()
}

fn placed(program: &str, does: &[Capability], callers: Callers) -> Op {
    placed_within(program, &given::powers(does), callers)
}

fn placed_within(program: &str, gives: &Given, callers: Callers) -> Op {
    Op::PlaceWithin {
        node: SHED.to_vec(),
        program: program.into(),
        gives: Open::of(&given::with(Given::default(), gives)),
        callers,
    }
}

fn named(accounts: &[u64]) -> Callers {
    Callers::Named(accounts.to_vec())
}

fn is_on(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.toggled == Some(view::Toggled::True)
}

#[test]
fn the_list_shows_each_computer_with_what_runs_on_it_and_the_ones_that_ask() {
    let mut works = shed();
    works.lets(SHELL);
    works.lets(SILENT);
    works.slots = vec![
        slot(3, SHELL, Some(vec![READER, 20])),
        slot(4, SILENT, Some(vec![READER])),
    ];
    let (cx, _) = opens(&THIS, vec![works, studio()]);
    assert_eq!(
        texts_of(&cx, "nodes-computers"),
        ["Your computers", "2"],
        "{:?}",
        cx.texts()
    );
    assert_eq!(
        texts_of(&cx, &row(SHED)),
        ["shed", "2 on", "Commands, 1 more app"]
    );
    let asks = texts_of(&cx, &row(STUDIO));
    assert_eq!(asks[..2], ["studio", "Asks to be yours"]);
    assert_eq!(texts_of(&cx, "nodes-add-computer"), ["Add a computer"]);
}

#[test]
fn the_members_come_once_the_readers_own_computers_above_them_are_read() {
    for touch in [false, true] {
        let (mut cx, world) = a_network(the_readers_agents(), vec![works(), studio()]);
        cx.host().never::<Query<Programs>>();
        is_opened_by(&mut cx, &THIS);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.find("nodes-network").is_some(), "{:?}", cx.texts());
        assert!(cx.is_reading(say!(reading_your_computers)));
        assert!(cx.is_reading(say!(reading_members)));
        assert!(cx.find("nodes-validators").is_none(), "{:?}", cx.texts());
        says_what_runs(&cx, &world);
        cx.host().answer_held::<Query<Programs>>();
        cx.run_until_parked();
        for shown in [row(SHED), row(STUDIO), "nodes-validators".to_owned()] {
            assert!(cx.find(&shown).is_some(), "{shown}: {:?}", cx.texts());
        }
        assert!(!cx.is_reading(say!(reading_members)));
    }
}

#[test]
fn the_place_it_names_opens_this_computers_page_once_it_is_the_readers() {
    let place = <Nodes as View>::PLACES[0].route;
    let (mut cx, world) = opens(&THIS, vec![studio()]);
    world.borrow_mut().here = Some(SHED.to_vec());
    let halo = cx.host().stand::<Halo>();
    let routes = cx.host().stream::<HostRoute>();
    routes.send(place.into());
    cx.run_until_parked();
    assert!(
        cx.find("nodes-computer-remove").is_none(),
        "not the reader's yet"
    );
    world.borrow_mut().machines.push(shed());
    halo.moved();
    cx.run_until_parked();
    assert!(
        cx.find("nodes-computer-remove").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(shows(&cx, "this computer"));
    click(&mut cx, &row(STUDIO));
    halo.moved();
    cx.run_until_parked();
    assert!(
        cx.find("nodes-take").is_some(),
        "what was opened by hand stays"
    );
}

#[test]
fn a_reader_with_no_computer_is_offered_to_add_one_and_no_program_is_read_for_it() {
    let (cx, _) = opens(&THIS, Vec::new());
    assert_eq!(texts_of(&cx, "nodes-computers"), ["Your computers"]);
    assert!(cx.find("nodes-add-computer").is_some());
    assert!(cx.host().requests::<BlobSection>().is_empty());
}

#[test]
fn kept_on_adding_a_computer_nodes_comes_back_on_its_list_and_says_no_other_place() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    click(&mut cx, "nodes-add-computer");
    assert!(cx.find("nodes-adding").is_some(), "{:?}", cx.texts());
    let restored = comes_back(&cx.snapshot().unwrap());
    assert!(restored.find("nodes-adding").is_none());
    assert!(restored.host().requests::<HostNavigate>().is_empty());
}

#[test]
fn on_a_phone_the_title_of_adding_a_computer_stands_level_with_back() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    click(&mut cx, "nodes-add-computer");
    assert!(cx.find("nodes-picked-caption").is_none());
    let off = title_off_back(&cx);
    assert!(off < 2., "{off}");
}

fn make_line(cx: &mut TestAppContext) {
    assert!(
        cx.host()
            .requests::<Submit<identity_role::Contract>>()
            .is_empty()
    );
    click(cx, "nodes-line-make");
}

#[test]
fn declining_the_validators_invite_never_asks_for_a_computer_invite() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    let host = cx.host();
    host.refuse::<InviteCreate>(refusal::CONSENT_REFUSED, "Declined");
    click(&mut cx, "nodes-add-computer");
    assert!(host.requests::<InviteCreate>().is_empty());
    click(&mut cx, "nodes-full");
    assert_eq!(host.requests::<InviteCreate>().len(), 1);
    assert!(
        host.requests::<Submit<identity_role::Contract>>()
            .is_empty()
    );
    assert!(cx.find("nodes-full").is_some());
    assert!(cx.find("nodes-line-copy").is_none());
    assert!(!shows(&cx, "Declined"));
}

#[test]
fn declining_the_second_invite_never_repeats_the_first() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    let host = cx.host();
    invites_a_node(&cx);
    the_network_makes_the_line(&cx);
    click(&mut cx, "nodes-add-computer");
    click(&mut cx, "nodes-full");
    host.refuse::<Submit<identity_role::Contract>>(refusal::CONSENT_REFUSED, "Declined");
    make_line(&mut cx);
    assert!(cx.find("nodes-line-copy").is_none());
    assert_eq!(host.requests::<InviteCreate>().len(), 1);
    the_network_makes_the_line(&cx);
    click(&mut cx, "nodes-line-make");
    assert_eq!(host.requests::<InviteCreate>().len(), 1);
    assert_eq!(host.requests::<Submit<identity_role::Contract>>().len(), 2);
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx), Some(format!("{LINE} 'NODE-INVITE'")));
}

const GUARD: [u8; 32] = [9; 32];

#[test]
fn a_device_that_cannot_sign_the_invite_says_where_to_make_it_and_offers_no_press() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    let host = cx.host();
    host.handle::<Query<identity_role::Contract>>(|query| match query {
        identity_role::Query::Guards { account, .. } => {
            assert_eq!(account, READER);
            let guard = identity_role::Key {
                scheme: abi::Scheme::Ed25519,
                key: GUARD.to_vec(),
                label: Some("iPhone (Face ID)".into()),
                added_at: 0,
            };
            Ok(identity_role::Reply::Guards(identity_role::PageResponse {
                height: 0,
                items: vec![guard],
                next: None,
            }))
        }
        query => Ok(identity_role::mock::held(&[], &query).expect("nobody is there")),
    });
    host.stand::<identity_role::Contract>().moved();
    cx.run_until_parked();
    click(&mut cx, "nodes-add-computer");
    let there = say!(make_it_where_you_approve);
    assert!(shows(&cx, there), "{:?}", cx.texts());
    assert!(cx.find("nodes-line-make").is_none());
    assert!(cx.find("nodes-full").is_none());
    host.stream::<WatchGuard>().hold(GuardHere {
        check: Some(PersonCheck::Finger),
        key: Some(GUARD.to_vec()),
    });
    cx.run_until_parked();
    assert!(!shows(&cx, there), "{:?}", cx.texts());
    make_line(&mut cx);
    assert_eq!(
        host.requests::<Submit<identity_role::Contract>>().len(),
        1,
        "the device that signs makes it"
    );
}

#[test]
fn a_link_and_a_declined_card_make_no_usable_line() {
    for touch in [false, true] {
        let (mut cx, _) = opens(&THIS, Vec::new());
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        let host = cx.host();
        host.stream::<HostRoute>().send(halo_role::link::ADD.into());
        cx.run_until_parked();
        assert!(host.requests::<InviteCreate>().is_empty());
        assert!(
            host.requests::<Submit<identity_role::Contract>>()
                .is_empty()
        );
        host.refuse::<Submit<identity_role::Contract>>(refusal::CONSENT_REFUSED, "Declined");
        click(&mut cx, "nodes-line-make");
        assert_eq!(host.requests::<Submit<identity_role::Contract>>().len(), 1);
        assert!(cx.find("nodes-line-make").is_some());
        assert!(cx.find("nodes-line-copy").is_none());
        assert!(!shows(&cx, "Declined"));
    }
}

#[test]
fn the_line_is_made_once_copied_whole_and_shown_with_its_secret_cut() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    click(&mut cx, "nodes-add-computer");
    make_line(&mut cx);
    assert_eq!(
        texts_of(&cx, "nodes-line"),
        ["curl -fsSL https://install.example/join | sh -s -- 'duck://#ABCDEFGHJK…6789'"],
        "the network says what the line begins with"
    );
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx).as_deref(), Some(LINE));
    click(&mut cx, "nodes-network");
    click(&mut cx, "nodes-add-computer");
    assert_eq!(
        cx.host().requests::<InviteDevice>().len(),
        1,
        "a line nobody used stands"
    );
    let invites = cx.host().requests::<Submit<identity_role::Contract>>();
    let mine = identity_role::Op::InviteNode {
        key: Some(vec![5; 32]),
        owner: None,
    };
    assert_eq!(invites, [mine]);
}

#[test]
fn a_nas_gets_the_same_line_as_its_container_app_takes_it() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    click(&mut cx, "nodes-add-computer");
    assert!(cx.find("nodes-line-copy-nas").is_none(), "no line yet");
    make_line(&mut cx);
    click(&mut cx, "nodes-line-copy-nas");
    let file = halo_contract::in_a_container(LINE);
    assert_eq!(copied(&cx), Some(file));
}

#[test]
fn a_line_that_brings_nothing_in_any_more_needs_another_press() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    click(&mut cx, "nodes-add-computer");
    make_line(&mut cx);
    cx.host()
        .handle::<Query<identity_role::Contract>>(|query| match query {
            identity_role::Query::NodeInvite { key } => {
                assert_eq!(key, vec![5; 32]);
                Ok(identity_role::Reply::NodeInvite(None))
            }
            query => Ok(identity_role::mock::held(&[], &query).expect("nobody is there")),
        });
    click(&mut cx, "nodes-network");
    click(&mut cx, "nodes-add-computer");
    assert_eq!(cx.host().requests::<InviteDevice>().len(), 2);
    assert!(cx.find("nodes-line-copy").is_none());
    assert_eq!(
        cx.host()
            .requests::<Submit<identity_role::Contract>>()
            .len(),
        1
    );
    click(&mut cx, "nodes-line-make");
    assert!(cx.find("nodes-line-copy").is_some(), "{:?}", cx.texts());
}

fn invites_a_device(cx: &TestAppContext) {
    cx.host().handle::<InviteDevice>(|()| {
        Ok(DeviceInvite {
            key: vec![5; 32],
            text: TEXT.into(),
        })
    });
}

fn invites_a_node(cx: &TestAppContext) {
    cx.host().handle::<InviteCreate>(|asked| {
        assert_eq!(asked.ttl_days, 3);
        Ok(view::methods::Invite {
            invite: "NODE-INVITE".into(),
            notes: Vec::new(),
        })
    });
}

const BROWSER: &str = "A browser can't make an invite.";

/// The app makes no device's invite, as in a browser, so the network makes the whole line.
fn the_network_makes_the_line(cx: &TestAppContext) {
    cx.host()
        .refuse::<InviteDevice>(view::methods::refusal::INVITE_UNSUPPORTED, BROWSER);
    cx.host().handle::<Submit<identity_role::Contract>>(|op| {
        let whole = identity_role::Op::InviteNode {
            key: None,
            owner: None,
        };
        assert_eq!(op, whole);
        let made = identity_role::ComputerInvite {
            key: vec![6; 32],
            join: JOIN.into(),
            line: Some(LINE.into()),
        };
        Ok(applied(abi::encode(&made)))
    });
}

/// That nothing says to paste a line, how often one works or whose the computer that runs it becomes.
fn says_nothing_of_a_line(cx: &TestAppContext) -> bool {
    let of_a_line = [
        say!(open_terminal_on_computer_you),
        say!(paste_this_line_on_computer_that),
        say!(nothing_runs_on_that_computer),
        say!(line_works_once_for_3_days),
        words::whose_it_becomes(false),
        words::whose_it_becomes(true),
    ];
    !of_a_line.iter().any(|words| shows(cx, words))
}

#[test]
fn the_choice_says_whose_the_computer_becomes_before_the_line_can_be_made() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    cx.host().never::<InviteDevice>();
    click(&mut cx, "nodes-add-computer");
    assert!(cx.find("nodes-line-making").is_some());
    assert!(says_nothing_of_a_line(&cx), "{:?}", cx.texts());
    assert!(
        cx.find("nodes-full").is_none(),
        "the line would push it down"
    );
    invites_a_device(&cx);
    cx.host().answer_held::<InviteDevice>();
    cx.run_until_parked();
    assert!(shows(&cx, words::whose_it_becomes(false)));
    assert!(!shows(&cx, say!(open_terminal_on_computer_you)));
    cx.host().never::<InviteDevice>();
    cx.host().never::<Query<Programs>>();
    make_line(&mut cx);
    let texts = cx.texts();
    let at = |words: &str| texts.iter().position(|text| text == words);
    assert!(at(say!(open_terminal_on_computer_you)).is_some());
    assert!(
        at(say!(line_works_once_for_3_days)) < at(say!(copy_line)),
        "{texts:?}"
    );
    assert!(at(say!(copy_line)) < at(say!(first_computer_that_runs_it)));
    assert!(cx.find("nodes-full").is_some());
}

#[test]
fn a_line_that_cannot_be_made_says_why_and_is_made_on_a_retry() {
    const REFUSED: &str = "Only the app on a computer makes a line.";
    let (mut cx, _) = opens(&THIS, Vec::new());
    cx.host().refuse::<InviteDevice>("unauthorized", REFUSED);
    click(&mut cx, "nodes-add-computer");
    assert!(shows(&cx, REFUSED));
    assert!(says_nothing_of_a_line(&cx), "{:?}", cx.texts());
    assert!(shows(&cx, say!(computer_with_the_app_needs_none)));
    cx.host().never::<InviteDevice>();
    click(&mut cx, "nodes-line-retry");
    assert!(shows(&cx, REFUSED), "it stands until the answer lands");
    assert!(cx.find("nodes-line-making").is_none());
    invites_a_device(&cx);
    cx.host().answer_held::<InviteDevice>();
    cx.run_until_parked();
    assert!(!shows(&cx, REFUSED));
    make_line(&mut cx);
    assert!(cx.find("nodes-line-copy").is_some());
}

#[test]
fn where_the_app_can_make_no_invite_the_network_makes_the_line_and_its_computer_asks_here() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    the_network_makes_the_line(&cx);
    click(&mut cx, "nodes-add-computer");
    assert!(!shows(&cx, BROWSER), "{:?}", cx.texts());
    assert!(shows(&cx, say!(computer_that_runs_it_asks)));
    assert!(!shows(&cx, say!(first_computer_that_runs_it)));
    make_line(&mut cx);
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx).as_deref(), Some(LINE));
    world.borrow_mut().machines.push(studio());
    halo.moved();
    cx.run_until_parked();
    assert!(cx.find("nodes-asks-key").is_some(), "{:?}", cx.texts());
    assert!(cx.find("nodes-take").is_some());
}

const ELSEWHERE: &str = "From anywhere else";
const NEARBY: &str = "It has to be on the same Wi-Fi as Workshop's computer, or on a private network with it, such as Tailscale.";
const FULL_NEEDS_A_SERVER: &str =
    "It can keep a full copy once Workshop names a server that helps new devices connect.";

fn opens_with_no_server() -> (TestAppContext, Shared) {
    let (cx, world) = opens(&THIS, Vec::new());
    world.borrow_mut().servers.clear();
    (cx, world)
}

fn names_a_server(cx: &mut TestAppContext, world: &Shared) {
    world.borrow_mut().servers.push(relay());
    cx.host().landed();
    cx.run_until_parked();
}

fn names_a_nearby_computer(cx: &TestAppContext) {
    let link = NetworkLink {
        network: "workshop-0a1b2c3d".parse().unwrap(),
        brings: Some(Brings {
            lets: Lets::Invited([3; 32]),
            genesis: [0; 32],
            set: [0; 16],
            introducers: Vec::new(),
            computers: vec![ducklink::Computer {
                key: vec![8; 32],
                at: vec!["192.168.0.7:9100".into()],
            }],
        }),
    };
    cx.host().handle::<InviteDevice>(move |()| {
        Ok(DeviceInvite {
            key: vec![5; 32],
            text: link.to_string(),
        })
    });
}

#[test]
fn naming_a_server_replaces_a_nearby_line_before_it_is_signed() {
    for touch in [false, true] {
        let (mut cx, world) = opens_with_no_server();
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        names_a_nearby_computer(&cx);
        click(&mut cx, "nodes-add-computer");
        invites_a_device(&cx);
        names_a_server(&mut cx, &world);
        make_line(&mut cx);
        click(&mut cx, "nodes-line-copy");
        assert_eq!(copied(&cx), Some(LINE.into()));
        assert!(!shows(&cx, NEARBY));
    }
}

#[test]
fn a_new_server_replaces_only_the_device_part_of_a_full_nodes_line() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    invites_a_node(&cx);
    click(&mut cx, "nodes-add-computer");
    click(&mut cx, "nodes-full");
    let host = cx.host();
    host.handle::<InviteDevice>(|()| {
        Ok(DeviceInvite {
            key: vec![7; 32],
            text: "duck://#AFTER".into(),
        })
    });
    world.borrow_mut().servers[0].at = "next.example.org:9100".into();
    host.landed();
    cx.run_until_parked();
    make_line(&mut cx);
    assert_eq!(host.requests::<InviteCreate>().len(), 1);
    let kept = identity_role::Op::InviteNode {
        key: Some(vec![7; 32]),
        owner: None,
    };
    assert_eq!(host.requests::<Submit<identity_role::Contract>>(), [kept]);
    click(&mut cx, "nodes-line-copy");
    assert_eq!(
        copied(&cx),
        Some(format!("{JOIN} 'duck://#AFTER' 'NODE-INVITE'"))
    );
}

#[test]
fn losing_the_last_server_during_preparation_keeps_the_validators_signature() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    invites_a_node(&cx);
    click(&mut cx, "nodes-add-computer");
    let host = cx.host();
    host.never::<InviteDevice>();
    click(&mut cx, "nodes-full");
    world.borrow_mut().servers.clear();
    host.landed();
    cx.run_until_parked();
    assert!(shows(&cx, FULL_NEEDS_A_SERVER));
    assert!(cx.find("nodes-line-make").is_none());
    host.refuse::<InviteDevice>(refusal::NODE_FAILED, "The address is unavailable.");
    names_a_server(&mut cx, &world);
    assert!(shows(&cx, "The address is unavailable."));
    invites_a_device(&cx);
    click(&mut cx, "nodes-line-retry");
    make_line(&mut cx);
    assert_eq!(host.requests::<InviteCreate>().len(), 1);
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx), Some(format!("{LINE} 'NODE-INVITE'")));
}

#[test]
fn where_no_server_leads_a_computer_here_the_line_says_where_it_has_to_run() {
    let (mut cx, world) = opens_with_no_server();
    names_a_nearby_computer(&cx);
    click(&mut cx, "nodes-add-computer");
    make_line(&mut cx);
    for said in [NEARBY, ELSEWHERE, FULL_NEEDS_A_SERVER] {
        assert!(shows(&cx, said), "{said}: {:?}", cx.texts());
    }
    assert!(cx.find("nodes-line-copy").is_some());
    assert!(cx.find("nodes-full").is_none());
    names_a_server(&mut cx, &world);
    for gone in [ELSEWHERE, FULL_NEEDS_A_SERVER] {
        assert!(!shows(&cx, gone), "{gone}: {:?}", cx.texts());
    }
    assert!(cx.find("nodes-full").is_some());
    assert!(shows(&cx, NEARBY), "the line that stands was made before");
    assert_eq!(cx.host().requests::<InviteDevice>().len(), 1);
}

#[test]
fn where_no_server_leads_a_computer_here_a_line_that_says_nowhere_is_not_shown() {
    let (mut cx, world) = opens_with_no_server();
    click(&mut cx, "nodes-add-computer");
    let update = "Update Ducktape here and on that computer, then make another one.";
    assert!(shows(&cx, update), "{:?}", cx.texts());
    assert!(shows(&cx, ELSEWHERE));
    click(&mut cx, "meeting/name");
    let meets = "duck://workshop-0a1b2c3d/halo/meet";
    assert_eq!(cx.host().visited(LinkPlace::Here), [meets]);
    assert!(cx.find("nodes-line-copy").is_none());
    let kept = cx.host().requests::<Submit<identity_role::Contract>>();
    assert!(kept.is_empty(), "{kept:?}");
    names_a_server(&mut cx, &world);
    click(&mut cx, "nodes-line-retry");
    make_line(&mut cx);
    assert!(cx.find("nodes-line-copy").is_some(), "{:?}", cx.texts());
    assert!(!shows(&cx, NEARBY));
}

#[test]
fn where_no_server_leads_a_computer_here_a_browser_offers_to_make_the_line_once_one_does() {
    let (mut cx, world) = opens_with_no_server();
    the_network_makes_the_line(&cx);
    click(&mut cx, "nodes-add-computer");
    let in_the_app = "Workshop hasn't named a server to help new devices connect, so a browser can't make this line. Make it in the Ducktape app.";
    assert!(shows(&cx, in_the_app), "{:?}", cx.texts());
    assert!(shows(&cx, ELSEWHERE));
    let sent = cx.host().requests::<Submit<identity_role::Contract>>();
    assert!(sent.is_empty(), "{sent:?}");
    names_a_server(&mut cx, &world);
    make_line(&mut cx);
    assert!(cx.find("nodes-line-copy").is_some(), "{:?}", cx.texts());
    assert!(!shows(&cx, in_the_app));
}

#[test]
fn a_full_nodes_line_brings_both_invites_and_its_computer_is_the_readers_too() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    invites_a_node(&cx);
    click(&mut cx, "nodes-add-computer");
    click(&mut cx, "nodes-full");
    assert!(
        super::heard::has_the_keys(&cx, "nodes-add-computer"),
        "the row that was pressed is gone"
    );
    assert!(shows(
        &cx,
        "This computer keeps a full copy of Workshop and can help run the workspace."
    ));
    assert_eq!(cx.host().requests::<InviteCreate>().len(), 1);
    make_line(&mut cx);
    assert_eq!(cx.host().requests::<InviteCreate>().len(), 1);
    assert!(shows(&cx, say!(paste_this_line_on_computer_that)));
    assert!(shows(&cx, say!(first_computer_that_runs_it)));
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx), Some(format!("{LINE} 'NODE-INVITE'")));
    world.borrow_mut().machines.push(shed());
    halo.moved();
    cx.run_until_parked();
    assert!(cx.has_text("shed is yours. Switch on what it may do."));
}

#[test]
fn a_full_nodes_line_the_network_makes_says_that_its_computer_asks() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    the_network_makes_the_line(&cx);
    invites_a_node(&cx);
    click(&mut cx, "nodes-add-computer");
    click(&mut cx, "nodes-full");
    make_line(&mut cx);
    assert!(shows(&cx, say!(computer_that_runs_it_asks)));
    assert!(!shows(&cx, say!(first_computer_that_runs_it)));
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx), Some(format!("{LINE} 'NODE-INVITE'")));
}

#[test]
fn a_full_node_whose_line_this_app_cannot_make_says_where_to_add_it_and_not_to_paste_or_try_again()
{
    let (mut cx, _) = opens(&THIS, Vec::new());
    let here = "Only the computer running this copy can make its invites.";
    cx.host().refuse::<InviteCreate>("invite_unsupported", here);
    click(&mut cx, "nodes-add-computer");
    let kept = cx
        .host()
        .requests::<Submit<identity_role::Contract>>()
        .len();
    assert!(shows(&cx, &words::full_node_keeps("Workshop")));
    click(&mut cx, "nodes-full");
    assert!(shows(&cx, say!(full_node_is_added_beside_a_validator)));
    assert!(!shows(&cx, here), "{:?}", cx.texts());
    assert!(says_nothing_of_a_line(&cx), "{:?}", cx.texts());
    assert!(cx.find("nodes-line-retry").is_none(), "it can't succeed");
    let after = cx
        .host()
        .requests::<Submit<identity_role::Contract>>()
        .len();
    assert_eq!(after, kept, "an invite nobody will use is not made");
}

#[test]
fn a_full_nodes_line_refused_for_what_may_pass_is_tried_again() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    let busy = "The node could not be asked.";
    cx.host()
        .refuse::<InviteCreate>(view::methods::refusal::NODE_FAILED, busy);
    click(&mut cx, "nodes-add-computer");
    click(&mut cx, "nodes-full");
    assert!(shows(&cx, busy), "{:?}", cx.texts());
    assert!(says_nothing_of_a_line(&cx), "{:?}", cx.texts());
    invites_a_node(&cx);
    click(&mut cx, "nodes-line-retry");
    make_line(&mut cx);
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx), Some(format!("{LINE} 'NODE-INVITE'")));
}

#[test]
fn the_computer_that_runs_the_line_opens_by_itself_and_nothing_runs_on_it() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, "nodes-add-computer");
    make_line(&mut cx);
    assert!(
        shows(&cx, say!(nothing_runs_on_that_computer)),
        "{:?}",
        cx.texts()
    );
    world.borrow_mut().machines.push(shed());
    halo.moved();
    cx.run_until_parked();
    assert!(
        cx.has_text("shed is yours. Switch on what it may do."),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Nothing on yet"));
    assert!(!is_on(&cx, "nodes-may-0"));
    assert!(sent(&cx).is_empty());
    click(&mut cx, "nodes-add-computer");
    let made = cx.host().requests::<InviteDevice>().len();
    assert_eq!(made, 2, "a line that was used is never shown again");
}

#[test]
fn a_computer_that_comes_with_something_on_is_said_to_do_it_already() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, "nodes-add-computer");
    make_line(&mut cx);
    let mut works = shed();
    works.lets(SHELL);
    works.slots = vec![slot(3, SHELL, Some(vec![READER, 20]))];
    world.borrow_mut().machines.push(works);
    halo.moved();
    cx.run_until_parked();
    let came = "shed is yours, and what is on below works already.";
    assert!(cx.has_text(came), "{:?}", cx.texts());
    assert!(is_on(&cx, "nodes-may-0"));
    assert!(cx.has_text("Answers you and scout"), "{:?}", cx.texts());
}

#[test]
fn a_computer_that_comes_unable_to_do_it_is_not_said_to_do_it() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, "nodes-add-computer");
    make_line(&mut cx);
    let mut unable = shed();
    unable.lets(SHELL);
    unable.lacks = vec![(Capability::Shell, "bubblewrap is not installed".into())];
    unable.slots = vec![slot(3, SHELL, Some(vec![READER]))];
    world.borrow_mut().machines.push(unable);
    halo.moved();
    cx.run_until_parked();
    let came = "shed is yours. What it still lacks stands below.";
    assert!(cx.has_text(came), "{:?}", cx.texts());
}

#[test]
fn one_press_puts_a_program_there_for_its_owner_alone() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    assert!(cx.has_text("Agents run commands on it."));
    click(&mut cx, "nodes-may-0");
    let puts = placed(SHELL, &[Capability::Shell], named(&[]));
    assert_eq!(sent(&cx), [puts], "no yes beside it");
    assert!(cx.host().requests::<Submit<Validators>>().is_empty());
    assert!(is_on(&cx, "nodes-may-0"));
    let can = "It can run any command as you.";
    let alone = "Answers only you so far. An agent that needs it asks you once.";
    for said in [can, alone] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
}

/// A computer where commands are on for its owner and one agent of theirs.
fn works() -> Machine {
    let mut works = shed();
    works.lets(SHELL);
    works.slots = vec![slot(3, SHELL, Some(vec![READER, 20]))];
    works
}

#[test]
fn whom_it_answers_is_chosen_by_name_and_only_what_changed_is_sent() {
    let mut machine = works();
    machine.slots = vec![slot(3, SHELL, Some(vec![READER, 20, 30]))];
    let (mut cx, _) = opens(&THIS, vec![machine]);
    click(&mut cx, &row(SHED));
    let now = "Answers you, scout and guest";
    assert!(cx.has_text(now), "{:?}", cx.texts());
    click(&mut cx, "nodes-may-0-change");
    assert!(cx.has_text("Who may use Commands on shed"));
    assert!(cx.has_text("For each of them it can run any command as you."));
    assert!(!is_on(&cx, "nodes-who-everyone"));
    for (account, on) in [(20, true), (21, false), (30, true)] {
        assert_eq!(is_on(&cx, &format!("nodes-who-{account}")), on, "{account}");
    }
    assert!(cx.find("nodes-who-22").is_none(), "it runs nothing");
    click(&mut cx, "nodes-who-21");
    click(&mut cx, "nodes-who-30");
    assert!(sent(&cx).is_empty(), "nothing before it is saved");
    click(&mut cx, "nodes-who-save");
    let lets_in = placed(SHELL, &[Capability::Shell], named(&[21]));
    let takes_off = Op::ChangeTerms {
        id: 3,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: None,
        add_callers: Vec::new(),
        remove_callers: vec![30],
    };
    assert_eq!(sent(&cx), [lets_in, takes_off]);
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1, "one act");
    let then = "Answers you, scout and builder";
    assert!(cx.has_text(then), "{:?}", cx.texts());
}

#[test]
fn anybody_is_let_in_by_name_whoever_manages_them() {
    let mut machine = works();
    machine.slots = vec![slot(3, SHELL, Some(vec![READER]))];
    let (mut cx, _) = opens_with(Vec::new(), &THIS, vec![machine]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-0-change");
    assert!(cx.find("nodes-who-30").is_none());
    click(&mut cx, "nodes-let-in");
    cx.simulate_bounds("nodes-let-in-anchor", (24., 120.), (420., 28.));
    cx.simulate_input("nodes-let-in-search", "gu");
    cx.run_until_parked();
    click(&mut cx, "nodes-let-in-30");
    assert!(is_on(&cx, "nodes-who-30"));
    click(&mut cx, "nodes-who-save");
    let lets_in = placed(SHELL, &[Capability::Shell], named(&[30]));
    assert_eq!(sent(&cx), [lets_in]);
    assert!(cx.has_text("Answers you and guest"), "{:?}", cx.texts());
}

#[test]
fn one_program_answers_everyone_and_the_named_again() {
    let (mut cx, _) = opens(&THIS, vec![works()]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-0-change");
    click(&mut cx, "nodes-who-everyone");
    assert!(cx.find("nodes-who-20").is_none(), "everyone, not each");
    assert!(cx.find("nodes-let-in").is_none());
    click(&mut cx, "nodes-who-everyone");
    assert!(is_on(&cx, "nodes-who-20"), "the names stood meanwhile");
    click(&mut cx, "nodes-who-everyone");
    click(&mut cx, "nodes-who-save");
    let opens = placed(SHELL, &[Capability::Shell], Callers::Everyone);
    assert_eq!(sent(&cx), [opens]);
    assert!(cx.has_text("Answers everyone in Workshop"));
    assert!(!is_on(&cx, "nodes-everyone"), "that one alone");
    let waits = "Work for Commands that names no computer comes here once Workshop agrees.";
    assert_eq!(texts_of(&cx, "nodes-work-waits"), [waits]);
    click(&mut cx, "nodes-may-0-change");
    assert!(is_on(&cx, "nodes-who-everyone"));
    click(&mut cx, "nodes-who-everyone");
    click(&mut cx, "nodes-who-20");
    click(&mut cx, "nodes-who-save");
    let narrows = Op::Terms {
        id: 3,
        terms: Some(contract::Terms {
            labels: vec![LABEL.into()],
            reserved: true,
            callers: Some(vec![READER, 20]),
        }),
    };
    assert_eq!(sent(&cx)[1..], [narrows]);
    assert!(cx.has_text("Answers you and scout"), "{:?}", cx.texts());
}

fn sends_work(program: &str) -> Motion {
    crate::hosting::motion(&Op::SendWork {
        node: SHED.to_vec(),
        program: program.into(),
        sends: true,
    })
}

/// What the reader voted for, each part of a vote by itself.
fn voted_for(cx: &TestAppContext) -> Vec<Motion> {
    let votes = cx.host().requests::<Submit<Validators>>().into_iter();
    let motions = votes.flat_map(|op| {
        let validators_role::Op::Vote(motion) = op else {
            panic!("not a vote: {op:?}");
        };
        vote_view::open::motions(&motion)
    });
    motions.collect()
}

fn opens_it(open: bool) -> Op {
    Op::OpenMachine {
        node: SHED.to_vec(),
        open,
    }
}

#[test]
fn one_switch_has_everything_there_answer_everyone_and_brings_the_network_work() {
    let (mut cx, world) = opens(&THIS, vec![works()]);
    the_readers_vote_passes_alone(&mut cx, &world);
    click(&mut cx, &row(SHED));
    assert!(cx.has_text("Anyone in Workshop can use it"));
    assert!(cx.has_text("While it is off, each program answers only the ones you name."));
    click(&mut cx, "nodes-everyone");
    assert_eq!(sent(&cx), [opens_it(true)]);
    assert_eq!(voted_for(&cx), [sends_work(SHELL)]);
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1, "one act");
    assert!(is_on(&cx, "nodes-everyone"));
    let every =
        "Every program that is on here answers everyone, and so does each one you switch on later.";
    for said in [every, "Answers everyone in Workshop"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    assert!(cx.find("nodes-may-0-change").is_none(), "nobody to choose");
    assert!(cx.find("nodes-work-waits").is_none(), "{:?}", cx.texts());
    click(&mut cx, "nodes-may-1");
    let puts = placed(TESTS, &[Capability::Process], named(&[]));
    assert_eq!(sent(&cx).last(), Some(&puts));
    assert_eq!(voted_for(&cx), [sends_work(SHELL), sends_work(TESTS)]);
    click(&mut cx, "nodes-everyone");
    assert_eq!(sent(&cx).last(), Some(&opens_it(false)));
    let named = "Answers you and scout";
    let alone = "Answers only you so far. An agent that needs it asks you once.";
    for said in [named, alone] {
        assert!(cx.has_text(said), "the lists hold again: {:?}", cx.texts());
    }
}

const COMES_LATER: &str = "Work that names no computer, such as an agent's AI calls, comes here \
                           once Workshop agrees.";

#[test]
fn work_that_names_no_computer_waits_until_the_network_agrees() {
    let mut open = works();
    open.is_open = true;
    let (mut cx, world) = opens(&THIS, vec![open]);
    click(&mut cx, &row(SHED));
    assert_eq!(texts_of(&cx, "nodes-work-waits"), [COMES_LATER]);
    assert!(cx.find("nodes-work-ask").is_none(), "nobody can be asked");
    let vote = voting::open_vote(Open::of(&sends_work(SHELL)), &[OTHER]);
    world.borrow_mut().open = vec![vote];
    cx.host().stand::<Validators>().moved();
    cx.run_until_parked();
    let so_far = format!("{COMES_LATER} 1 of 2 approved");
    assert_eq!(texts_of(&cx, "nodes-work-waits"), [so_far]);
    let mut machines = world.borrow_mut();
    machines.machines[0].slots[0].reserved = false;
    drop(machines);
    cx.host().stand::<Halo>().moved();
    cx.run_until_parked();
    assert!(cx.find("nodes-work-waits").is_none(), "{:?}", cx.texts());
}

#[test]
fn whoever_votes_here_is_asked_for_that_work_by_a_press() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    cx.host().fills("approvals", Some("example/approvals"));
    let guest = agent(30, "guest", 7, true);
    serve_identity(&cx, vec![(OTHER.to_vec(), 30)], vec![guest]);
    world.borrow_mut().people = vec![(OTHER.to_vec(), 30)];
    world.borrow_mut().machines.push(open_to_everyone());
    cx.host().stand::<Halo>().moved();
    cx.run_until_parked();
    cx.host()
        .handle::<Submit<Validators>>(|_| Ok(applied(Vec::new())));
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-work-ask");
    let asked = cx.host().requests::<Submit<Validators>>();
    let [validators_role::Op::Propose { motion, note, .. }] = &asked[..] else {
        panic!("one question: {asked:?}");
    };
    assert_eq!(vote_view::open::motions(motion), [sends_work(SHELL)]);
    assert!(!note.is_empty());
    assert!(sent(&cx).is_empty(), "nothing of the computer's changes");
}

#[test]
fn a_computer_that_cannot_do_it_says_what_is_missing_and_is_not_switched_on() {
    let mut lacks = shed();
    lacks.lacks = vec![(Capability::Shell, "its kernel confines nothing".into())];
    let (mut cx, _) = opens(&THIS, vec![lacks]);
    click(&mut cx, &row(SHED));
    assert!(
        shows(&cx, "shed cannot do this yet: its kernel confines nothing."),
        "{:?}",
        cx.texts()
    );
    assert!(shows(&cx, "run the line there again"));
    assert_eq!(cx.interactivity("nodes-may-0").aria.disabled, Some(true));
}

#[test]
fn a_computer_that_has_not_said_why_it_cannot_is_given_no_reason() {
    let mut silent = shed();
    silent.lacks = vec![(Capability::Shell, "its kernel confines nothing".into())];
    silent.says_why = false;
    let (mut cx, _) = opens(&THIS, vec![silent]);
    click(&mut cx, &row(SHED));
    let told = texts_of(&cx, "nodes-may-0-why").join("");
    assert!(
        told.starts_with("shed cannot do this yet, and has not said why. "),
        "{told}"
    );
    let its_file = format!("add {} to it", Capability::Shell.as_str());
    assert!(told.contains(&its_file), "{told}");
    assert_eq!(cx.interactivity("nodes-may-0").aria.disabled, Some(true));
}

#[test]
fn what_is_on_and_does_not_run_says_so_and_goes_off_at_a_press() {
    let fails = Machine {
        fails: Some("the code asks for lanes".into()),
        ..works()
    };
    let (mut cx, _) = opens(&THIS, vec![fails]);
    click(&mut cx, &row(SHED));
    assert!(cx.has_text("It is on, but does not run: the code asks for lanes."));
    click(&mut cx, "nodes-may-0");
    assert_eq!(sent(&cx), [Op::Unplace { id: 3 }]);
    assert!(!is_on(&cx, "nodes-may-0"));
}

#[test]
fn what_a_computer_does_in_part_is_switched_on_and_counts_as_on() {
    let mut partly = shed();
    partly.lacks = vec![(Capability::Shell, "its kernel confines nothing".into())];
    partly.lacks_a_part = true;
    let (mut cx, _) = opens(&THIS, vec![partly]);
    click(&mut cx, &row(SHED));
    let part = "shed can do this, but not all of it: its kernel confines nothing.";
    assert_eq!(texts_of(&cx, "nodes-may-0-why"), [part]);
    click(&mut cx, "nodes-may-0");
    assert!(is_on(&cx, "nodes-may-0"));
    assert_eq!(texts_of(&cx, "nodes-may-0-why"), [part]);
    assert!(shows(&cx, "1 on"), "{:?}", cx.texts());
}

#[test]
fn what_is_on_and_lost_what_it_needs_stays_on_and_names_what_is_missing() {
    let mut lacks = works();
    lacks.lacks = vec![(Capability::Shell, "its kernel confines nothing".into())];
    let (mut cx, _) = opens(&THIS, vec![lacks]);
    click(&mut cx, &row(SHED));
    assert!(is_on(&cx, "nodes-may-0"));
    let missing = "shed cannot do this yet: its kernel confines nothing.";
    let why = texts_of(&cx, "nodes-may-0-why");
    assert!(why[0].starts_with(missing), "{why:?}");
}

#[test]
fn what_has_a_page_of_its_own_is_said_in_a_fold_and_has_a_switch_once_it_stands_there() {
    let mut works = shed();
    works.lets(LETTERS);
    works.slots = vec![sent_its_work(slot(4, LETTERS, None))];
    let (mut cx, _) = opens(&THIS, vec![works]);
    let app = |program: &str| format!("nodes-app-{program}");
    let fold = |cx: &TestAppContext| texts_of(cx, "nodes-more-apps");
    click(&mut cx, &row(SHED));
    assert!(is_on(&cx, "nodes-may-2"));
    let told = texts_of(&cx, "nodes-may-2-row");
    assert_eq!(told, ["Letters", "Carries letters between networks."]);
    assert!(cx.has_text("Answers everyone in Workshop"));
    assert!(
        cx.find("nodes-may-2-change").is_none(),
        "that is the network's"
    );
    assert_eq!(fold(&cx), ["1 more app uses computers"]);
    assert!(cx.find(&app(SILENT)).is_none(), "folded until it is asked");
    click(&mut cx, "nodes-more-apps");
    assert_eq!(
        texts_of(&cx, &app(SILENT)),
        [SILENT, "No computer"],
        "older code says nothing of itself"
    );
    assert!(cx.find(&app(GONE)).is_none(), "its code runs on none now");
    click(&mut cx, "nodes-may-2");
    assert_eq!(sent(&cx), [Op::Unplace { id: 4 }]);
    assert!(!is_on(&cx, "nodes-may-2"));
    assert_eq!(fold(&cx), ["1 more app uses computers"]);
    click(&mut cx, &row(SHED));
    assert!(cx.find("nodes-may-2").is_none(), "its page is opened anew");
    assert_eq!(fold(&cx), ["2 more apps use computers"]);
    assert_eq!(
        texts_of(&cx, &app(LETTERS)),
        [
            "Letters",
            "No computer",
            "Carries letters between networks."
        ]
    );
    click(&mut cx, &app(LETTERS));
    let opened = cx.host().visited(LinkPlace::Here);
    let where_it_runs = "duck://workshop-0a1b2c3d/halo/run/example/letters";
    assert_eq!(opened, [where_it_runs]);
    click(&mut cx, "nodes-more-apps");
    assert!(cx.find(&app(LETTERS)).is_none());
}

#[test]
fn a_row_stays_where_it_was_pressed_until_its_page_is_left() {
    let mut machine = works();
    machine.lets(SILENT);
    machine.lets(LETTERS);
    machine.slots.extend([
        slot(4, SILENT, Some(vec![READER])),
        sent_its_work(slot(5, LETTERS, None)),
    ]);
    let (mut cx, _) = opens(&THIS, vec![machine]);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    click(&mut cx, &row(SHED));
    let title = |cx: &TestAppContext, at: usize| {
        let row = format!("nodes-may-{at}-row");
        cx.find(&row).map(|_| texts_of(cx, &row)[0].clone())
    };
    let titles = |cx: &TestAppContext| [2, 3].map(|at| title(cx, at));
    let both = [Some(SILENT.to_owned()), Some("Letters".to_owned())];
    assert_eq!(titles(&cx), both);
    for on in [false, true, false] {
        click(&mut cx, "nodes-may-2");
        assert_eq!(is_on(&cx, "nodes-may-2"), on);
        assert!(is_on(&cx, "nodes-may-3"), "the next one is not pressed");
        assert_eq!(titles(&cx), both);
        assert!(cx.find("nodes-more-apps").is_none(), "{:?}", cx.texts());
    }
    assert_eq!(sent(&cx).len(), 3);
    cx.simulate_back();
    cx.run_until_parked();
    click(&mut cx, &row(SHED));
    assert_eq!(titles(&cx), [Some("Letters".to_owned()), None]);
    assert_eq!(
        texts_of(&cx, "nodes-more-apps"),
        ["1 more app uses computers"]
    );
}

#[test]
fn a_refusal_stands_under_the_switch_that_was_pressed() {
    let (mut cx, world) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    for (switch, next) in [
        ("nodes-everyone", "nodes-may-0"),
        ("nodes-may-0", "nodes-may-1"),
        ("nodes-may-1", "nodes-more-apps"),
    ] {
        world.borrow_mut().refuses = Some("the node is being taken off the list".into());
        click(&mut cx, switch);
        let page = laid(cx.node("nodes-computer"), cx.styles(), 900.);
        let top = |key: &str| page.place(key).unwrap_or_else(|| panic!("{key}")).top;
        let refused = top("nodes-computer-refused");
        assert!(top(switch) < refused, "{switch}");
        assert!(refused < top(next), "{switch}");
    }
}

#[test]
fn a_refused_press_says_why_and_the_switch_goes_back() {
    let (mut cx, world) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    for switch in ["nodes-may-0", "nodes-everyone"] {
        world.borrow_mut().refuses = Some("the node is being taken off the list".into());
        click(&mut cx, switch);
        assert!(shows(&cx, "being taken off the list"), "{:?}", cx.texts());
        assert!(!is_on(&cx, switch));
    }
}

fn open_to_everyone() -> Machine {
    Machine {
        is_open: true,
        ..works()
    }
}

#[test]
fn a_switch_moves_once_its_reader_has_approved_it() {
    for agrees in [true, false] {
        let (mut cx, _) = opens(&THIS, vec![open_to_everyone()]);
        click(&mut cx, &row(SHED));
        cx.host().never::<Submit<Halo>>();
        cx.host().never::<OpOut>();
        click(&mut cx, "nodes-everyone");
        assert!(is_disabled(&cx, "nodes-everyone"), "it took the press");
        assert!(is_on(&cx, "nodes-everyone"), "they are asked still");
        cx.host().handle::<OpOut>(move |_| Ok(agrees));
        cx.host().answer_held::<OpOut>();
        cx.run_until_parked();
        assert_eq!(is_on(&cx, "nodes-everyone"), !agrees);
    }
}

#[test]
fn a_switch_its_reader_declines_takes_a_press_again_where_it_stood() {
    let (mut cx, _) = opens(&THIS, vec![open_to_everyone()]);
    click(&mut cx, &row(SHED));
    cx.host().handle::<OpOut>(|_| Ok(false));
    cx.host()
        .refuse::<Submit<Halo>>(refusal::CONSENT_REFUSED, "the person did not confirm");
    click(&mut cx, "nodes-everyone");
    assert!(is_on(&cx, "nodes-everyone"));
    assert!(!is_disabled(&cx, "nodes-everyone"));
    assert!(!shows(&cx, "Nothing was done"), "{:?}", cx.texts());
}

#[test]
fn nothing_there_takes_a_press_until_what_the_last_one_changed_is_read() {
    let (mut cx, world) = opens(&THIS, vec![works()]);
    click(&mut cx, &row(SHED));
    cx.host().never::<Query<Halo>>();
    click(&mut cx, "nodes-may-0");
    assert_eq!(sent(&cx), [Op::Unplace { id: 3 }]);
    assert!(!is_on(&cx, "nodes-may-0"), "it reads as it was pressed");
    for press in ["nodes-may-0", "nodes-may-0-change", "nodes-everyone"] {
        assert!(is_disabled(&cx, press), "{press}");
    }
    cx.host()
        .handle::<Query<Halo>>(move |query| Ok(halo_answers(&world.borrow(), query)));
    cx.host().answer_held::<Query<Halo>>();
    cx.run_until_parked();
    assert!(cx.find("nodes-may-0-change").is_none(), "{:?}", cx.texts());
    assert!(!is_on(&cx, "nodes-may-0"));
    for press in ["nodes-may-0", "nodes-everyone"] {
        assert!(!is_disabled(&cx, press), "{press}");
    }
}

#[test]
fn a_press_on_a_switch_sends_what_the_page_has_read_and_reads_nothing_first() {
    for needed in [1, 2] {
        let (mut cx, world) = opens(&THIS, vec![open_to_everyone()]);
        votes_on(&cx, &world);
        world.borrow_mut().needed = needed;
        cx.host().stand::<Validators>().moved();
        updated(&mut cx, &world, TESTS);
        click(&mut cx, &row(SHED));
        cx.host().never::<Query<Halo>>();
        cx.host().never::<Query<Validators>>();
        cx.host().never::<ProgramDescribe>();
        click(&mut cx, "nodes-may-1");
        assert_eq!(sent(&cx).len(), 1, "{needed} votes");
    }
}

#[test]
fn a_press_that_was_spent_before_its_op_left_asks_for_another() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    cx.host().spends_the_press();
    click(&mut cx, "nodes-may-0");
    let again = "Not sent: it took too long to get ready. Press once more.";
    assert!(shows(&cx, again), "{:?}", cx.texts());
    assert!(!is_on(&cx, "nodes-may-0"));
    click(&mut cx, "nodes-may-0");
    assert!(is_on(&cx, "nodes-may-0"));
}

#[test]
fn a_program_the_network_lets_ask_for_more_goes_on_without_it_until_its_owner_says_so() {
    let (mut cx, world) = opens(&THIS, vec![works()]);
    let halo = cx.host().stand::<Halo>();
    let more = format!("nodes-more-{SHELL}");
    click(&mut cx, &row(SHED));
    assert!(cx.find(&more).is_none());
    world.borrow_mut().asks_more = Some((SHELL, Capability::Screen));
    halo.moved();
    cx.run_until_parked();
    let is_asked = cx.find(&more).is_some();
    assert!(!is_asked, "what needs their screen asks for it");
    world.borrow_mut().asks_more = Some((SHELL, Capability::Http));
    halo.moved();
    cx.run_until_parked();
    assert!(is_on(&cx, "nodes-may-0"), "it goes on with what it has");
    let asks = "It also asks to use the internet. It runs without that until you let it.";
    assert!(cx.has_text(asks), "{:?}", cx.texts());
    click(&mut cx, &more);
    let all = [Capability::Shell, Capability::Http];
    assert_eq!(sent(&cx), [placed(SHELL, &all, named(&[]))]);
    assert!(!cx.has_text(asks));
    assert!(cx.has_text("Answers you and scout"), "no more is let in");
}

#[test]
fn a_program_that_stands_still_without_what_its_new_code_needs_says_so() {
    let (mut cx, world) = opens(&THIS, vec![works()]);
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, &row(SHED));
    updated(&mut cx, &world, SHELL);
    world.borrow_mut().lets_that = true;
    halo.moved();
    cx.run_until_parked();
    let needs =
        "It needs to keep keys and sign-ins there sealed and does not run until you let it.";
    assert!(cx.has_text(needs), "{:?}", cx.texts());
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    assert!(!cx.has_text(needs), "{:?}", cx.texts());
}

/// An update whose code needs the reader's keys lands: the vote that lets it ask is not taken yet, so
/// halo tells of nothing the owner could say yes to.
fn updated(cx: &mut TestAppContext, world: &Shared, program: &'static str) {
    updated_to_need(cx, world, program, &[Capability::Secrets], &[]);
}

fn updated_to_need(
    cx: &mut TestAppContext,
    world: &Shared,
    program: &'static str,
    powers: &[Capability],
    targets: &[&str],
) {
    let more = Grants {
        grants: powers.to_vec(),
        targets: targets.iter().map(|target| (*target).to_owned()).collect(),
    };
    world.borrow_mut().needs_more = Some((program, more));
    cx.host().stand::<Programs>().moved();
    cx.run_until_parked();
}

fn passed(world: &mut World, op: Op) {
    match op {
        Op::Permit { program, add, .. } => {
            let runs =
                |machine: &&Machine| machine.slots.iter().any(|slot| slot.program == program);
            let is_let = |machine: &Machine| {
                let may = machine.may(&program);
                let may_do = add.grants.iter().all(|power| may.has(*power));
                may_do
                    && add
                        .targets
                        .iter()
                        .all(|target| may.targets.contains(target))
            };
            match world.machines.iter().filter(runs).all(is_let) {
                true => world.lets_that = true,
                false => world.left_out = Some(NOBODY_SAID),
            }
        }
        Op::SendWork {
            node,
            program,
            sends,
        } => {
            let mut machines = world.machines.iter_mut();
            let machine = machines.find(|machine| machine.key == node).unwrap();
            let mut slots = machine.slots.iter_mut();
            let slot = slots.find(|slot| slot.program == program).unwrap();
            slot.reserved = !sends;
        }
        other => panic!("not what the page votes for: {other:?}"),
    }
}

#[test]
fn an_update_that_acts_as_the_computer_waits_for_its_owner_who_reads_each_part_of_that() {
    let (mut cx, world) = opens(&THIS, vec![works()]);
    the_readers_vote_passes_alone(&mut cx, &world);
    click(&mut cx, &row(SHED));
    let as_it = [Capability::Submit, Capability::Lane];
    updated_to_need(&mut cx, &world, SHELL, &as_it, &["blobs"]);
    let asks = "It also asks to write to the workspace as that computer, connect with other computers and act in blobs as that computer. It runs without that until you let it.";
    assert!(cx.has_text(asks), "{:?}", cx.texts());
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    let all = Given {
        powers: [&[Capability::Shell], &as_it[..]].concat(),
        targets: vec!["blobs".into()],
        ..Given::default()
    };
    assert_eq!(sent(&cx), [placed_within(SHELL, &all, named(&[]))]);
    let lets_it = Op::Permit {
        program: SHELL.into(),
        add: Grants {
            grants: as_it.to_vec(),
            targets: vec!["blobs".into()],
        },
        optional: Vec::new(),
    };
    assert_eq!(voted_for(&cx), [crate::hosting::motion(&lets_it)]);
    assert!(!cx.has_text(asks), "{:?}", cx.texts());
}

#[test]
fn a_computer_from_before_the_rows_says_all_that_opens_there_with_a_power() {
    let older = Machine {
        holds_each_to_its_own: false,
        ..works()
    };
    let (mut cx, world) = opens(&THIS, vec![older]);
    click(&mut cx, &row(SHED));
    updated_to_need(&mut cx, &world, SHELL, &[Capability::Lane], &[]);
    let asks = "It also asks to connect with other computers and connect to computers outside this workspace and show them its internet address. It runs without that until you let it.";
    assert!(cx.has_text(asks), "{:?}", cx.texts());
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    let all = [Capability::Shell, Capability::Lane, Capability::Abroad];
    assert_eq!(sent(&cx), [placed(SHELL, &all, named(&[]))]);
}

fn votes_on(cx: &TestAppContext, world: &Shared) {
    let halos = world.clone();
    cx.host().handle::<Submit<Validators>>(move |op| {
        let validators_role::Op::Vote(motion) = op else {
            panic!("not a vote of the page: {op:?}");
        };
        for motion in vote_view::open::motions(&motion) {
            let Motion::Role { op, .. } = motion else {
                panic!("not a vote of the page: {motion:?}");
            };
            passed(&mut halos.borrow_mut(), abi::decode(&op).unwrap());
        }
        Ok(applied(abi::encode(&Voted::Enacted)))
    });
    cx.host().handle::<ChainTx>(|_| {
        let took = |program: &str, output, nested| Receipt {
            program: program.into(),
            outcome: Outcome::Applied { output },
            events: Vec::new(),
            nested,
        };
        let vote = took(VALSET, abi::encode(&Voted::Enacted), Vec::new());
        let act = took(abi::bulk::PROGRAM, Vec::new(), vec![vote]);
        Ok(Some(Located {
            tx: Tx {
                target: act.program.clone(),
                receipt: Some(act),
                ..Tx::default()
            },
            ..Located::default()
        }))
    });
}

fn the_readers_vote_passes_alone(cx: &mut TestAppContext, world: &Shared) {
    world.borrow_mut().needed = 1;
    votes_on(cx, world);
    cx.host().stand::<Validators>().moved();
    cx.run_until_parked();
}

fn lets_ask_for_keys() -> Motion {
    crate::hosting::motion(&Op::Permit {
        program: SHELL.into(),
        add: contract::Grants {
            grants: vec![Capability::Secrets],
            targets: Vec::new(),
        },
        optional: Vec::new(),
    })
}

fn lets_keep_keys() -> Op {
    let all = [Capability::Shell, Capability::Secrets];
    placed(SHELL, &all, named(&[]))
}

const ASKS_FOR_KEYS: &str =
    "It also asks to keep keys and sign-ins there sealed. It runs without that until you let it.";
const NOBODY_SAID: &str = "that computer's owner has not said yes to it";
const KEYS_LATER: &str =
    "Once the workspace allows it too, it can keep keys and sign-ins there sealed.";

#[test]
fn one_press_lets_an_updated_app_do_more_where_the_reader_is_the_whole_vote() {
    let (mut cx, world) = opens(&THIS, vec![works()]);
    the_readers_vote_passes_alone(&mut cx, &world);
    click(&mut cx, &row(SHED));
    assert!(!cx.has_text(ASKS_FOR_KEYS));
    updated(&mut cx, &world, SHELL);
    assert!(is_on(&cx, "nodes-may-0"), "it goes on with what it has");
    assert!(cx.has_text(ASKS_FOR_KEYS), "{:?}", cx.texts());
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    assert_eq!(sent(&cx), [lets_keep_keys()]);
    assert_eq!(voted_for(&cx), [lets_ask_for_keys()]);
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1, "one act");
    assert!(!cx.has_text(ASKS_FOR_KEYS) && !shows(&cx, KEYS_LATER));
}

#[test]
fn a_yes_the_network_has_yet_to_follow_says_what_it_waits_for() {
    let (mut cx, world) = opens(&THIS, vec![works()]);
    click(&mut cx, &row(SHED));
    updated(&mut cx, &world, SHELL);
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    assert_eq!(sent(&cx), [lets_keep_keys()]);
    assert!(cx.host().requests::<Submit<Validators>>().is_empty());
    assert!(!cx.has_text(ASKS_FOR_KEYS), "{:?}", cx.texts());
    assert!(shows(&cx, KEYS_LATER), "{:?}", cx.texts());
    assert!(shows(&cx, "It can run any command as you."));
}

#[test]
fn the_last_of_the_readers_computers_to_be_let_brings_the_vote() {
    let desk = Machine {
        key: STUDIO.to_vec(),
        slots: vec![slot(5, SHELL, Some(vec![READER]))],
        ..works()
    };
    let (mut cx, world) = opens(&THIS, vec![works(), desk]);
    the_readers_vote_passes_alone(&mut cx, &world);
    click(&mut cx, &row(SHED));
    updated(&mut cx, &world, SHELL);
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    assert!(cx.host().requests::<Submit<Validators>>().is_empty());
    assert!(shows(&cx, KEYS_LATER), "{:?}", cx.texts());
    click(&mut cx, &row(STUDIO));
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    assert_eq!(voted_for(&cx), [lets_ask_for_keys()]);
}

#[test]
fn a_vote_halo_did_not_take_says_why_and_the_yes_beside_it_stands() {
    let idle = Machine {
        key: STUDIO.to_vec(),
        fails: Some("its kernel is too old".into()),
        slots: vec![slot(5, SHELL, Some(vec![READER]))],
        ..works()
    };
    let (mut cx, world) = opens(&THIS, vec![works(), idle]);
    the_readers_vote_passes_alone(&mut cx, &world);
    click(&mut cx, &row(SHED));
    updated(&mut cx, &world, SHELL);
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    assert!(shows(&cx, NOBODY_SAID), "{:?}", cx.texts());
    assert!(shows(&cx, KEYS_LATER) && !cx.has_text(ASKS_FOR_KEYS));
}

#[test]
fn a_refused_yes_says_why_and_is_asked_for_still() {
    let (mut cx, world) = opens(&THIS, vec![works()]);
    click(&mut cx, &row(SHED));
    updated(&mut cx, &world, SHELL);
    world.borrow_mut().refuses = Some("account 1 owns no such node".into());
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    assert!(shows(&cx, "owns no such node"), "{:?}", cx.texts());
    assert!(cx.has_text(ASKS_FOR_KEYS));
    assert!(is_on(&cx, "nodes-may-0"));
}

#[test]
fn a_computer_the_network_gave_no_account_says_that_it_cannot_write_and_why() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    assert!(cx.find("nodes-computer-unheard").is_none());
    let mut unheard = shed();
    unheard.has_no_account = Some("its key was taken off an account.");
    let (mut cx, _) = opens(&THIS, vec![unheard]);
    click(&mut cx, &row(SHED));
    let told = "shed cannot write to Workshop yet: its key was taken off an account.";
    assert_eq!(texts_of(&cx, "nodes-computer-unheard"), [told]);
}

#[test]
fn a_computer_is_removed_whole_after_a_yes() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-computer-remove");
    assert!(cx.has_text("Remove shed from Workshop?"));
    assert!(cx.has_text(&words::REMOVE_THEN));
    assert!(!shows(&cx, "Its copy"), "{:?}", cx.texts());
    click(&mut cx, "nodes-remove-no");
    assert!(sent(&cx).is_empty() && cx.find("nodes-computer-remove").is_some());
    click(&mut cx, "nodes-computer-remove");
    click(&mut cx, "nodes-remove-yes");
    let out = Op::TakeOut {
        node: SHED.to_vec(),
    };
    assert_eq!(sent(&cx), [out]);
    assert!(cx.find(&row(SHED)).is_none());
    assert!(
        cx.find("nodes-health").is_some(),
        "its page is gone with it"
    );
}

#[test]
fn removing_one_that_keeps_the_network_says_what_goes_and_what_stays() {
    let ends = "This computer also stops being a server for Workshop. That leaves 1 server.";
    for (node, votes) in [(OTHER, true), (RESIDENT, false)] {
        let keeps = Machine {
            node: Some(node.to_vec()),
            ..shed()
        };
        let (mut cx, world) = opens(&THIS, vec![keeps]);
        world.borrow_mut().residents = vec![RESIDENT.to_vec()];
        cx.host().stand::<Validators>().moved();
        click(&mut cx, &row(SHED));
        click(&mut cx, "nodes-computer-remove");
        assert_eq!(cx.has_text(ends), votes, "{:?}", cx.texts());
        assert!(shows(&cx, "Its copy of Workshop stays on it"));
        assert!(!cx.has_text(&words::REMOVE_THEN));
        click(&mut cx, "nodes-remove-yes");
        let out = Op::TakeOut {
            node: SHED.to_vec(),
        };
        assert_eq!(sent(&cx), [out], "its halo's key takes its node too");
    }
}

#[test]
fn the_only_validator_says_why_it_stays_in_place_of_the_press() {
    let keeps = Machine {
        node: Some(OTHER.to_vec()),
        ..shed()
    };
    let (mut cx, world) = opens(&THIS, vec![keeps]);
    click(&mut cx, &row(SHED));
    assert!(cx.find("nodes-computer-remove").is_some());
    world.borrow_mut().validators = vec![OTHER.to_vec()];
    cx.host().stand::<Validators>().moved();
    cx.run_until_parked();
    assert!(cx.find("nodes-computer-remove").is_none());
    assert!(cx.has_text(&words::STAYS), "{:?}", cx.texts());
}

#[test]
fn a_computer_an_agents_line_brought_asks_under_the_name_it_calls_itself() {
    let mut asks = studio();
    asks.key = vec![0x99; 32];
    asks.says_name = Some("workbench");
    let (cx, _) = opens(&THIS, vec![asks]);
    let shown = texts_of(&cx, &row([0x99; 32]));
    assert_eq!(shown[..2], ["workbench", "Asks to be yours"]);
}

#[test]
fn two_computers_that_ask_under_one_name_are_told_apart_by_their_keys() {
    let called = |key: u8| Machine {
        key: vec![key; 32],
        ..studio()
    };
    let (mut cx, _) = opens(&THIS, vec![called(0x98), called(0x99)]);
    for (key, short) in [(0x98, "Key 98989898…9898"), (0x99, "Key 99999999…9999")] {
        let shown = texts_of(&cx, &row([key; 32]));
        assert_eq!(shown[0], "studio");
        assert!(shown[2].starts_with(short), "{shown:?}");
        click(&mut cx, &row([key; 32]));
        assert_eq!(texts_of(&cx, "nodes-asks-key"), [short]);
    }
    assert!(shows(&cx, "Any computer can call itself what it likes"));
}

#[test]
fn a_readers_computer_shows_its_key_on_its_page_and_beside_another_of_its_name() {
    let called_shed = Machine {
        key: vec![0x99; 32],
        says_name: Some("shed"),
        ..studio()
    };
    let key = "Key 47474747…4747";
    for (beside, tells) in [(studio(), false), (called_shed, true)] {
        let (mut cx, _) = opens(&THIS, vec![shed(), beside]);
        let shown = texts_of(&cx, &row(SHED));
        assert_eq!(shown[0], "shed");
        assert_eq!(shown[2].starts_with(key), tells, "{shown:?}");
        click(&mut cx, &row(SHED));
        assert!(shows(&cx, key), "{:?}", cx.texts());
    }
}

/// The app asks for the reader's yes on "The computer is 9A12 CC00".
#[test]
fn a_readers_computer_shows_the_fingerprint_the_app_names_it_by() {
    let (mut cx, _) = opens(&THIS, vec![shed(), studio()]);
    for key in [SHED, STUDIO] {
        let print = design::fingerprint(&key);
        click(&mut cx, &row(key));
        let shown = texts_of(&cx, "nodes-computer-key").concat();
        assert!(shown.contains(&format!("Fingerprint {print}")), "{shown}");
        let heard = cx.interactivity("nodes-computer-key").aria.label.clone();
        let heard = heard.unwrap_or_default();
        assert!(heard.contains(&design::spelled(&print)), "{heard}");
    }
}

#[test]
fn the_computer_in_use_asks_with_no_key_to_compare() {
    let the_apps_own = Machine {
        says_name: None,
        ..studio()
    };
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    world.borrow_mut().here = Some(STUDIO.to_vec());
    world.borrow_mut().machines.push(the_apps_own);
    halo.moved();
    cx.run_until_parked();
    let shown = texts_of(&cx, &row(STUDIO));
    assert_eq!(shown[1], "Asks to be yours");
    assert!(shown[2].starts_with("this computer"), "{shown:?}");
    assert!(!shown[2].contains("Key"), "{shown:?}");
    click(&mut cx, &row(STUDIO));
    assert!(cx.find("nodes-asks-key").is_none());
    assert!(shows(&cx, "the computer you are using now"));
    assert!(shows(&cx, say!(once_it_is_yours_you)));
    assert!(cx.find("nodes-take").is_some());
}

#[test]
fn a_computer_that_asks_is_taken_or_turned_away() {
    let (mut cx, _) = opens(&THIS, vec![studio()]);
    click(&mut cx, &row(STUDIO));
    assert!(shows(&cx, say!(once_it_is_yours_you)));
    assert!(shows(&cx, "named you as its owner"));
    click(&mut cx, "nodes-take");
    let node = STUDIO.to_vec();
    assert_eq!(sent(&cx), [Op::Claim { node: node.clone() }]);
    assert!(cx.find("nodes-may-0").is_some(), "{:?}", cx.texts());

    let (mut cx, world) = opens(&THIS, vec![studio()]);
    world.borrow_mut().pages = 1;
    click(&mut cx, &row(STUDIO));
    click(&mut cx, "nodes-turn-away");
    let unlist = Op::Unlist { node };
    assert_eq!(sent(&cx), [unlist.clone(), unlist], "until no slot is left");
    assert!(cx.find(&row(STUDIO)).is_none());
}

#[test]
fn on_a_phone_a_question_is_a_page_over_the_computers() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    click(&mut cx, &row(SHED));
    assert_eq!(cx.interactivity("nodes-picked").page, Some(1));
    let print = design::fingerprint(&SHED);
    assert!(
        shows(&cx, &format!("Your computer · {print}")),
        "over the page however far it is scrolled: {:?}",
        cx.texts()
    );
    click(&mut cx, "nodes-more-apps");
    assert!(cx.find(&format!("nodes-app-{LETTERS}")).is_some());
    click(&mut cx, "nodes-computer-remove");
    assert_eq!(cx.interactivity("nodes-asked").page, Some(2));
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(cx.interactivity("nodes-picked").page, Some(1));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("nodes-page").is_some(), "{:?}", cx.texts());
}
