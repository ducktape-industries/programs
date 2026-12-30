//! The reader's own computers: the line that adds one, the one that comes, what each may do and for
//! whom, why it cannot, what the reader allows there, what else runs on computers, one that asks to be
//! theirs, and taking one out.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::{Later, Open};
use crosspond_contract::{Contract as Crosspond, Reply as Linked};
use ducklink::{Brings, Lets, NetworkLink};
use halo_contract as contract;
use halo_contract::{Asking, Capability, Contract as Halo, Coordinator, Op, Share};
use program::requires::{self, Stated, StatedHalo, StatedOnAComputer};
use programs::{Entry, Programs};
use view::methods::{
    BlobSection, ChainDoor, DeviceInvite, HaloAt, HaloDoor, HostNavigate, HostRoute, HostSession,
    InviteCreate, InviteDevice, LinkPlace, OpBulk, OpOut, ProgramDescribe, Sectioned, Session,
    Submit, Submitted, refusal,
};

use super::*;

mod limits;
mod others;

const READER: u64 = 1;
const SHELL: &str = "example/shell";
const TESTS: &str = compute_contract::PROGRAM;
const SILENT: &str = "example/silent";
const LETTERS: &str = "example/letters";
const GONE: &str = "example/gone";
const SHED: [u8; 32] = [0x47; 32];
const STUDIO: [u8; 32] = [0x7b; 32];
const TEXT: &str = "duck://#ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const JOIN: &str = "curl -fsSL https://install.example/join | sh -s --";
const LINE: &str =
    "curl -fsSL https://install.example/join | sh -s -- 'duck://#ABCDEFGHJKMNPQRSTUVWXYZ23456789'";

#[derive(Clone, Debug)]
struct Slot {
    id: u64,
    program: String,
    callers: Option<Vec<u64>>,
    for_its_owner: bool,
    by: u64,
}

fn slot(id: u64, program: &str, callers: Option<Vec<u64>>) -> Slot {
    Slot {
        id,
        program: program.into(),
        callers,
        for_its_owner: false,
        by: READER,
    }
}

fn the_networks(slot: Slot) -> Slot {
    Slot { by: 2, ..slot }
}

fn its_owners(id: u64) -> Slot {
    Slot {
        for_its_owner: true,
        ..slot(id, SHELL, Some(Vec::new()))
    }
}

#[derive(Clone)]
struct Machine {
    key: Vec<u8>,
    owner: Option<u64>,
    asks: Option<u64>,
    says_name: Option<&'static str>,
    /// What its owner lets each program do there.
    may: Vec<(&'static str, Vec<Capability>)>,
    lacks: Vec<(Capability, String)>,
    /// It does what it lacks but for the part its reason names.
    lacks_a_part: bool,
    says_why: bool,
    slots: Vec<Slot>,
    fails: Option<String>,
    chain_places: bool,
    has_no_account: Option<&'static str>,
    node: Option<Vec<u8>>,
    limit: Share,
    /// The most it says it can be held to, none before its release knows limits.
    most: Option<Share>,
}

#[derive(Clone, Default)]
struct World {
    validators: Vec<Vec<u8>>,
    residents: Vec<Vec<u8>>,
    machines: Vec<Machine>,
    refuses: Option<String>,
    pages: usize,
    here: Option<Vec<u8>>,
    works_for_owners: bool,
    /// The tests' code states a switch too, and runs no command outside a sandbox.
    tests_have_a_switch: bool,
    /// The vote has the tests work for owners too, as it has the shell.
    tests_work_for_owners: bool,
    lent: Vec<u64>,
    servers: Vec<Coordinator>,
    /// What the network newly lets a program ask for beside what it needs.
    asks_more: Option<(&'static str, Capability)>,
    /// What a program's code needs more since its update landed.
    needs_more: Option<(&'static str, Capability)>,
    /// Whether the network lets it ask for that yet.
    lets_that: bool,
    /// How many votes pass a motion.
    needed: u64,
    /// From before halo kept its owner's yes for each program.
    halo_is_older: bool,
    /// Why halo did not take what the vote that passed last carries.
    left_out: Option<&'static str>,
}

type Shared = Rc<RefCell<World>>;

impl Machine {
    fn may(&self, program: &str) -> Vec<Capability> {
        let mut said = self.may.iter().filter(|(said, _)| *said == program);
        said.next().map(|(_, may)| may.clone()).unwrap_or_default()
    }

    fn says(&mut self, program: &str, add: &[Capability], remove: &[Capability]) {
        let mut may = self.may(program);
        may.retain(|power| !remove.contains(power));
        may.extend(add);
        self.may.retain(|(said, _)| *said != program);
        let program = PROGRAMS.into_iter().find(|each| *each == program);
        self.may.push((program.unwrap(), may));
    }

    fn lets(&mut self, program: &str) {
        self.says(program, &needs(program), &[]);
    }

    fn can(&self, need: &Capability) -> bool {
        self.lacks_a_part || !self.lacks.iter().any(|(lacked, _)| lacked == need)
    }

    fn runs(&self, slot: &Slot) -> bool {
        let may = self.may(&slot.program);
        let has = |need: &Capability| may.contains(need) && self.can(need);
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
        may: vec![(TESTS, vec![Capability::Process])],
        lacks: Vec::new(),
        lacks_a_part: false,
        says_why: true,
        slots: Vec::new(),
        fails: None,
        chain_places: false,
        has_no_account: None,
        node: None,
        limit: Share::default(),
        most: Some(Share::default()),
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

fn says(world: &World, program: &str) -> Option<StatedOnAComputer> {
    let (title, says) = match program {
        SHELL => ("Commands", "Agents run commands on it."),
        TESTS => ("Tests", "Projects are tested here."),
        LETTERS => ("Letters", "Carries letters between networks."),
        _ => return None,
    };
    Some(StatedOnAComputer {
        title: title.into(),
        says: says.into(),
        has_switch: program == SHELL || (program == TESTS && world.tests_have_a_switch),
    })
}

const PROGRAMS: [&str; 5] = [SHELL, TESTS, SILENT, LETTERS, GONE];

impl World {
    fn code(&self, program: &str) -> abi::BlobId {
        let at = PROGRAMS.iter().position(|each| *each == program).unwrap();
        let updates = self.since_its_update(program).count();
        abi::BlobId::Sha256([(at + updates * PROGRAMS.len()) as u8; 32])
    }

    fn since_its_update(&self, program: &str) -> impl Iterator<Item = Capability> {
        let more = self.needs_more.filter(|(needs, _)| *needs == program);
        more.map(|(_, power)| power).into_iter()
    }

    fn lets(&self, program: &str) -> Vec<Capability> {
        let more = self.since_its_update(program).filter(|_| self.lets_that);
        needs(program).into_iter().chain(more).collect()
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

fn network_lets(world: &World, program: &str) -> contract::Grants {
    contract::Grants {
        grants: world.lets(program),
        targets: Vec::new(),
    }
}

fn does(world: &World, machine: &Machine, program: &str) -> contract::Does {
    let needs = world.lets(program);
    let slot = machine.slots.iter().find(|slot| slot.program == program);
    let lacked = machine.lacks.iter();
    let lacked = lacked.filter(|(lacked, _)| needs.contains(lacked));
    let may = machine.may(program);
    let unsaid = |powers: Vec<Capability>| -> Vec<Capability> {
        let unsaid = powers.into_iter().filter(|power| !may.contains(power));
        unsaid.collect()
    };
    let its_owner_placed_it = slot.is_none_or(|slot| slot.by == READER);
    let more = world.asks_more.filter(|(asks, power)| {
        *asks == program && (its_owner_placed_it || !power.is_its_owners_alone())
    });
    let more = more.map(|(_, power)| power);
    let for_owners = program == SHELL || (program == TESTS && world.tests_work_for_owners);
    contract::Does {
        program: program.into(),
        for_owners: for_owners && world.works_for_owners,
        stands: slot.map(|slot| contract::Stands {
            id: slot.id,
            callers: slot.callers.clone(),
            for_its_owner: slot.for_its_owner,
            unrunnable: machine.fails.clone(),
        }),
        lacks: lacked
            .map(|(grant, why)| (*grant, machine.says_why.then(|| why.clone())))
            .collect(),
        asks: Later(unsaid(needs.iter().copied().chain(more).collect())),
        kept_back: unsaid(needs),
        may: Later(may),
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
        by: slot.by,
        since: 4150,
    };
    match query {
        Query::NodesOf { owner, .. } => Reply::Nodes {
            height: 4200,
            nodes: (world.machines.iter())
                .filter(|machine| machine.owner == Some(owner))
                .map(listed)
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
                    grants: network_lets(world, program),
                })
                .collect(),
            next: None,
        },
        Query::Grants { program } => Reply::Grants(Some(network_lets(world, &program))),
        Query::Optional { .. } => Reply::Optional(Vec::new()),
        Query::May { node, .. } => Reply::May {
            height: 4200,
            programs: (machine(&node).into_iter())
                .flat_map(|machine| machine.may)
                .map(|(program, may)| contract::ProgramMay {
                    program: program.into(),
                    may,
                })
                .collect(),
            next: None,
        },
        Query::Hosting { key } => Reply::Hosting(machine(&key).map(|machine| {
            contract::Hosting {
                node: listed(&machine),
                chain_places: machine.chain_places,
                allowed: machine
                    .may
                    .iter()
                    .flat_map(|(_, may)| may.clone())
                    .collect(),
                takes: Vec::new(),
            }
        })),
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
        Query::Lent { node } => Reply::Lent(machine(&node).map(|machine| {
            Open::of(&contract::Lent {
                share: Open::of(&machine.limit),
                most: machine.most.as_ref().map(Open::of),
            })
        })),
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
        Query::PlacedSlot { program, node } => {
            Reply::PlacedSlot(machine(&node).and_then(|there| {
                let slot = there.slots.iter().find(|slot| slot.program == program)?;
                Some(contract::Slot {
                    id: slot.id,
                    node,
                    program,
                    folder: None,
                    by: slot.by,
                    since: 4150,
                })
            }))
        }
        Query::Beside { key } => {
            let mut machines = world.machines.iter();
            let halo = machines.find(|machine| machine.node.as_ref() == Some(&key));
            let node = machine(&key).and_then(|machine| machine.node);
            Reply::Beside(node.or(halo.map(|halo| halo.key.clone())))
        }
        Query::ForOwners { program } => {
            Reply::ForOwners((program == SHELL && world.works_for_owners).then_some(false))
        }
        Query::LentTo { .. } => Reply::LentTo {
            height: 4200,
            accounts: world.lent.clone(),
            next: None,
        },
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
        machines,
        pages,
        lent,
        ..
    } = world;
    match op {
        Op::PlaceFor {
            node,
            program,
            callers,
        } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            let machine = machine.unwrap();
            let stands = machine.slots.iter().find(|slot| slot.program == program);
            let id = stands.map_or(9, |slot| slot.id);
            let may = machine.may(&program);
            assert!(needs(&program).iter().all(|need| may.contains(need)));
            machine.slots.retain(|slot| slot.program != program);
            machine.slots.push(Slot {
                id,
                program,
                for_its_owner: callers.is_none(),
                callers: Some(callers.unwrap_or_default()),
                by: READER,
            });
        }
        Op::LendTo { add, remove } => {
            lent.retain(|account| !remove.contains(account));
            lent.extend(add);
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
        Op::AllowProgram {
            node,
            program,
            add,
            remove,
        } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            let machine = machine.unwrap();
            machine.says(&program, &add, &remove);
            let may = machine.may(&program);
            let has_all = needs(&program).iter().all(|need| may.contains(need));
            let slots = &mut machine.slots;
            slots.retain(|slot| slot.program != program || has_all);
        }
        Op::LimitUse { node, to } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            machine.unwrap().limit = to.read().unwrap();
        }
        Op::Attach { node, attached } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            let machine = machine.unwrap();
            machine.chain_places = attached;
            let slots = machine.slots.iter_mut().filter(|_| !attached);
            for slot in slots {
                slot.callers = Some(match slot.for_its_owner {
                    true => Vec::new(),
                    false => vec![READER],
                });
            }
        }
        other => panic!("not an op of the page: {other:?}"),
    }
    applied(Vec::new())
}

fn applied(output: Vec<u8>) -> Submitted {
    view::testing::applied(output)
}

fn valset_answers(world: &World, query: valset::Query) -> valset::Reply {
    match query {
        valset::Query::Validators => valset::Reply::Validators(world.validators.clone()),
        valset::Query::Memberships { .. } => {
            let member = |role| move |key: &Vec<u8>| membership(key, "10.0.0.1:4000", role);
            let validators = world.validators.iter().map(member(valset::Role::Validator));
            let residents = world.residents.iter().map(member(valset::Role::Resident));
            valset::Reply::Memberships(page(validators.chain(residents).collect()))
        }
        valset::Query::Voices { key } => valset::Reply::Voices(match key == THIS {
            true => vec![THIS.to_vec()],
            false => Vec::new(),
        }),
        valset::Query::Waiting { .. } => valset::Reply::Waiting {
            needed: world.needed,
            page: page(Vec::new()),
        },
        valset::Query::Asked { .. } => valset::Reply::Asked(page(Vec::new())),
        valset::Query::Seating { .. } => valset::Reply::Seating(None),
        valset::Query::Candidates => {
            let has_enough = valset::Candidates {
                enough: 1,
                validators: world.validators.len() as u64,
                caught_up: 0,
                refused: None,
            };
            valset::Reply::Candidates(Open::of(&has_enough))
        }
        valset::Query::Decision { .. } => valset::Reply::Decision(Some(valset::Decision {
            height: 4200,
            outcome: match world.left_out {
                Some(why) => valset::Outcome::Refused {
                    code: "wrong_state".into(),
                    why: why.into(),
                },
                None => valset::Outcome::Applied,
            },
        })),
        other => panic!("unexpected query: {other:?}"),
    }
}

pub(super) fn agent(number: u64, name: &str, manager: u64, acts: bool) -> identity::Profile {
    identity::Profile {
        number,
        name: name.into(),
        kind: identity::Kind::Program {
            manager,
            category: identity::Category::Agent,
            standing: identity::Standing::Active,
            script: acts.then(|| identity::Script {
                calls: "example/agents".into(),
                config: format!("/{name}"),
            }),
        },
    }
}

fn opens(signer: &[u8], machines: Vec<Machine>) -> (TestAppContext, Shared) {
    let agents = vec![
        agent(20, "scout", READER, true),
        agent(21, "builder", READER, true),
    ];
    opens_with(agents, signer, machines)
}

fn opens_with(
    agents: Vec<identity::Profile>,
    signer: &[u8],
    machines: Vec<Machine>,
) -> (TestAppContext, Shared) {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let world = Rc::new(RefCell::new(World {
        machines,
        validators: vec![THIS.to_vec(), OTHER.to_vec()],
        works_for_owners: true,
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
    cx.host().handle::<Query<Halo>>(move |query| {
        let world = halos.borrow();
        match (&query, world.halo_is_older) {
            (contract::Query::May { .. }, true) => Err(Error::new(
                abi::reason::INVALID_INPUT,
                "halo: Query did not decode",
            )),
            _ => Ok(halo_answers(&world, query)),
        }
    });
    cx.host()
        .handle::<Query<Valset>>(move |query| Ok(valset_answers(&votes.borrow(), query)));
    let halos = world.clone();
    cx.host()
        .handle::<Submit<Halo>>(move |op| Ok(halo_applies(&mut halos.borrow_mut(), op)));
    cx.host().handle::<ProgramDescribe>(|(program, op)| {
        Ok(Some(match program == contract::PROGRAM {
            true => halo::describe(&abi::decode(&op).unwrap()),
            false => valset::describe(&abi::decode(&op).unwrap()),
        }))
    });
    let codes = world.clone();
    cx.host().handle::<Query<Programs>>(move |query| {
        let programs::Query::Roster = query else {
            panic!("unexpected query: {query:?}");
        };
        let world = codes.borrow();
        let runs = PROGRAMS.map(|program| Entry {
            program: program.into(),
            code: world.code(program),
            params: Vec::new(),
        });
        Ok(programs::Reply::Roster {
            height: 4200,
            programs: runs.to_vec(),
            views: Vec::new(),
        })
    });
    let here = world.clone();
    cx.host().handle::<ChainDoor>(move |at| {
        assert_eq!(at, HaloAt::Computer);
        let halo = here.borrow().here.clone();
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
        let program = PROGRAMS.into_iter().find(is_its_code).unwrap();
        let more = world.since_its_update(program);
        let stated = Stated {
            on_a_computer: says(&world, program),
            halo: (program != GONE).then(|| StatedHalo {
                grants: needs(program).into_iter().chain(more).collect(),
                targets: Vec::new(),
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
    cx.host().handle::<Submit<identity::Identity>>(|op| {
        let identity::Op::InviteNode { key: Some(key), .. } = op else {
            panic!("not an op of the page: {op:?}");
        };
        let made = identity::ComputerInvite {
            key,
            join: JOIN.into(),
            line: None,
        };
        Ok(applied(abi::encode(&made)))
    });
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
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
    (cx, world)
}

fn row(key: [u8; 32]) -> String {
    format!("nodes-computer-{}", abi::hex(&key))
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Halo>>()
}

fn says_yes(program: &str, add: &[Capability]) -> Op {
    Op::AllowProgram {
        node: SHED.to_vec(),
        program: program.into(),
        add: add.to_vec(),
        remove: Vec::new(),
    }
}

fn takes_back(program: &str, remove: &[Capability]) -> Op {
    Op::AllowProgram {
        node: SHED.to_vec(),
        program: program.into(),
        add: Vec::new(),
        remove: remove.to_vec(),
    }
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
        slot(4, SILENT, None),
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
fn the_line_is_made_once_copied_whole_and_shown_with_its_secret_cut() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    click(&mut cx, "nodes-add-computer");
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
    let invites = cx.host().requests::<Submit<identity::Identity>>();
    let mine = identity::Op::InviteNode {
        key: Some(vec![5; 32]),
        owner: None,
    };
    assert_eq!(invites, [mine]);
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
        assert_eq!(asked.ttl_days, 7);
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
    cx.host().handle::<Submit<identity::Identity>>(|op| {
        let whole = identity::Op::InviteNode {
            key: None,
            owner: None,
        };
        assert_eq!(op, whole);
        let made = identity::ComputerInvite {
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
        words::works_once(false, false),
        words::works_once(false, true),
        words::works_once(true, false),
        words::works_once(true, true),
    ];
    !of_a_line.iter().any(|words| shows(cx, words))
}

#[test]
fn until_the_line_is_there_nothing_says_to_paste_it_or_whose_its_computer_becomes() {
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
    assert!(shows(&cx, say!(open_terminal_on_computer_you)));
    assert!(shows(&cx, say!(line_works_once_first_computer)));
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
    assert!(cx.find("nodes-line-copy").is_some());
}

#[test]
fn where_the_app_can_make_no_invite_the_network_makes_the_line_and_its_computer_asks_here() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    the_network_makes_the_line(&cx);
    click(&mut cx, "nodes-add-computer");
    assert!(!shows(&cx, BROWSER), "{:?}", cx.texts());
    assert!(shows(&cx, say!(line_works_once_and_asks)));
    assert!(!shows(&cx, say!(line_works_once_first_computer)));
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
    "It can be a full node once Workshop names a server that leads new devices to it.";

fn opens_with_no_server() -> (TestAppContext, Shared) {
    let (cx, world) = opens(&THIS, Vec::new());
    world.borrow_mut().servers.clear();
    cx.host().handle::<Query<Crosspond>>(|_| {
        Ok(Linked::Links {
            links: Vec::new(),
            next: None,
        })
    });
    (cx, world)
}

fn names_a_server(cx: &mut TestAppContext, world: &Shared) {
    world.borrow_mut().servers.push(relay());
    cx.host().landed();
    cx.run_until_parked();
}

#[test]
fn where_no_server_leads_a_computer_here_the_line_says_where_it_has_to_run() {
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
    let (mut cx, world) = opens_with_no_server();
    cx.host().handle::<InviteDevice>(move |()| {
        Ok(DeviceInvite {
            key: vec![5; 32],
            text: link.to_string(),
        })
    });
    click(&mut cx, "nodes-add-computer");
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
    assert!(cx.find("nodes-line-copy").is_none());
    let kept = cx.host().requests::<Submit<identity::Identity>>();
    assert!(kept.is_empty(), "{kept:?}");
    names_a_server(&mut cx, &world);
    click(&mut cx, "nodes-line-retry");
    assert!(cx.find("nodes-line-copy").is_some(), "{:?}", cx.texts());
    assert!(!shows(&cx, NEARBY));
}

#[test]
fn where_no_server_leads_a_computer_here_a_browser_makes_the_line_once_one_does() {
    let (mut cx, world) = opens_with_no_server();
    the_network_makes_the_line(&cx);
    click(&mut cx, "nodes-add-computer");
    let in_the_app = "Workshop names no server yet, so a browser can't make this line. Make it in the Ducktape app.";
    assert!(shows(&cx, in_the_app), "{:?}", cx.texts());
    assert!(shows(&cx, ELSEWHERE));
    let sent = cx.host().requests::<Submit<identity::Identity>>();
    assert!(sent.is_empty(), "{sent:?}");
    names_a_server(&mut cx, &world);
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
        "A full node keeps a copy of everything in Workshop"
    ));
    assert!(shows(&cx, say!(paste_this_line_on_computer_that)));
    assert!(shows(&cx, say!(line_works_once_in_next)));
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
    assert!(shows(&cx, say!(line_works_once_in_next_and_asks)));
    assert!(!shows(&cx, say!(line_works_once_in_next)));
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx), Some(format!("{LINE} 'NODE-INVITE'")));
}

#[test]
fn a_full_node_whose_line_this_app_cannot_make_says_where_to_add_it_and_not_to_paste_or_try_again()
{
    let (mut cx, _) = opens(&THIS, Vec::new());
    let here = "Only the machine running this node can mint its invites.";
    cx.host().refuse::<InviteCreate>("invite_unsupported", here);
    click(&mut cx, "nodes-add-computer");
    let kept = cx.host().requests::<Submit<identity::Identity>>().len();
    assert!(shows(&cx, &words::full_node_keeps("Workshop")));
    click(&mut cx, "nodes-full");
    assert!(shows(&cx, say!(this_app_cant_make_its_line)));
    assert!(shows(&cx, here), "{:?}", cx.texts());
    assert!(says_nothing_of_a_line(&cx), "{:?}", cx.texts());
    assert!(cx.find("nodes-line-retry").is_none(), "it can't succeed");
    let after = cx.host().requests::<Submit<identity::Identity>>().len();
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
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx), Some(format!("{LINE} 'NODE-INVITE'")));
}

#[test]
fn the_computer_that_runs_the_line_opens_by_itself_and_nothing_runs_on_it() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, "nodes-add-computer");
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
    let mut works = shed();
    works.lets(SHELL);
    works.slots = vec![its_owners(3)];
    world.borrow_mut().machines.push(works);
    halo.moved();
    cx.run_until_parked();
    let came = "shed is yours, and what is on below works already.";
    assert!(cx.has_text(came), "{:?}", cx.texts());
    assert!(is_on(&cx, "nodes-may-0"));
    assert!(cx.has_text("For all your agents, new ones too"));
}

#[test]
fn a_computer_that_comes_unable_to_do_it_is_not_said_to_do_it() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, "nodes-add-computer");
    let mut unable = shed();
    unable.lets(SHELL);
    unable.lacks = vec![(Capability::Shell, "bubblewrap is not installed".into())];
    unable.slots = vec![its_owners(3)];
    world.borrow_mut().machines.push(unable);
    halo.moved();
    cx.run_until_parked();
    let came = "shed is yours. What it still lacks stands below.";
    assert!(cx.has_text(came), "{:?}", cx.texts());
}

#[test]
fn commands_are_switched_on_for_all_the_readers_agents_by_one_press() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-0");
    let place = Op::PlaceFor {
        node: SHED.to_vec(),
        program: SHELL.into(),
        callers: None,
    };
    let yes = says_yes(SHELL, &[Capability::Shell]);
    assert_eq!(sent(&cx), [yes, place], "their yes to it by name, then it");
    assert_eq!(
        cx.host().requests::<OpBulk>().len(),
        1,
        "one press, one act"
    );
    assert!(
        cx.has_text("It can run any command as you."),
        "{:?}",
        cx.texts()
    );
    assert!(is_on(&cx, "nodes-may-0"));
    let said = "For all your agents, new ones too";
    assert!(cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn somebody_elses_agents_are_let_in_on_every_computer_by_name() {
    let mut works = shed();
    works.lets(SHELL);
    works.slots = vec![its_owners(3)];
    let (mut cx, _) = opens(&THIS, vec![works]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-0-change");
    assert!(is_on(&cx, "nodes-who-mine"));
    assert!(cx.find("nodes-who-20").is_none(), "all of them, not each");
    click(&mut cx, "nodes-lend");
    cx.simulate_bounds("nodes-lend-anchor", (24., 120.), (420., 28.));
    cx.simulate_input("nodes-lend-search", "gu");
    cx.run_until_parked();
    click(&mut cx, "nodes-lend-30");
    assert!(is_on(&cx, "nodes-lent-30"));
    assert!(sent(&cx).is_empty(), "nothing before it is saved");
    click(&mut cx, "nodes-who-save");
    let lend = Op::LendTo {
        add: vec![30],
        remove: Vec::new(),
    };
    assert_eq!(sent(&cx), [lend]);
    let said = "For all your agents, new ones too, and for guest";
    assert!(cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn all_the_readers_agents_give_way_to_the_ones_chosen_and_come_back() {
    let mut works = shed();
    works.lets(SHELL);
    works.slots = vec![its_owners(3)];
    let (mut cx, _) = opens(&THIS, vec![works]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-0-change");
    click(&mut cx, "nodes-who-mine");
    assert!(is_on(&cx, "nodes-who-20") && is_on(&cx, "nodes-who-21"));
    click(&mut cx, "nodes-who-21");
    click(&mut cx, "nodes-who-save");
    let answers = |callers| Op::PlaceFor {
        node: SHED.to_vec(),
        program: SHELL.into(),
        callers,
    };
    assert_eq!(sent(&cx), [answers(Some(vec![READER, 20]))]);
    assert!(cx.has_text("For scout"), "{:?}", cx.texts());
    click(&mut cx, "nodes-may-0-change");
    click(&mut cx, "nodes-who-mine");
    click(&mut cx, "nodes-who-save");
    assert_eq!(sent(&cx)[1..], [answers(None)]);
}

#[test]
fn whoever_the_reader_lends_to_is_among_the_ones_to_choose_from() {
    let mut works = shed();
    works.lets(SHELL);
    works.slots = vec![its_owners(3)];
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    world.borrow_mut().lent = vec![30];
    world.borrow_mut().machines.push(works);
    halo.moved();
    cx.run_until_parked();
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-0-change");
    click(&mut cx, "nodes-who-mine");
    click(&mut cx, "nodes-who-20");
    click(&mut cx, "nodes-who-21");
    assert!(is_on(&cx, "nodes-who-30"), "{:?}", cx.texts());
    click(&mut cx, "nodes-who-save");
    let guest_alone = Op::PlaceFor {
        node: SHED.to_vec(),
        program: SHELL.into(),
        callers: Some(vec![READER, 30]),
    };
    assert_eq!(sent(&cx), [guest_alone]);
}

#[test]
fn where_the_vote_has_nothing_work_for_owners_the_readers_agents_are_named_one_by_one() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    world.borrow_mut().works_for_owners = false;
    world.borrow_mut().machines.push(shed());
    halo.moved();
    cx.run_until_parked();
    click(&mut cx, &row(SHED));
    assert!(cx.has_text("Agents run commands on it."));
    click(&mut cx, "nodes-may-0");
    let place = Op::PlaceFor {
        node: SHED.to_vec(),
        program: SHELL.into(),
        callers: Some(vec![READER, 20, 21]),
    };
    assert_eq!(sent(&cx), [says_yes(SHELL, &[Capability::Shell]), place]);
    assert!(is_on(&cx, "nodes-may-0"));
    assert!(cx.has_text("For scout and builder"), "{:?}", cx.texts());
}

#[test]
fn whom_it_answers_is_chosen_by_name_and_only_what_changed_is_sent() {
    let mut works = shed();
    works.lets(SHELL);
    works.slots = vec![slot(3, SHELL, Some(vec![READER, 20, 30]))];
    let (mut cx, _) = opens(&THIS, vec![works]);
    click(&mut cx, &row(SHED));
    assert!(cx.has_text("For scout and guest"), "{:?}", cx.texts());
    click(&mut cx, "nodes-may-0-change");
    assert!(cx.has_text("Who may use commands on shed"));
    for (account, on) in [(20, true), (21, false), (30, true)] {
        assert_eq!(is_on(&cx, &format!("nodes-who-{account}")), on, "{account}");
    }
    assert!(cx.find("nodes-who-22").is_none(), "it runs nothing");
    click(&mut cx, "nodes-who-21");
    click(&mut cx, "nodes-who-30");
    click(&mut cx, "nodes-who-save");
    let [
        Op::ChangeTerms {
            id: 3,
            add_callers,
            remove_callers,
            ..
        },
    ] = &sent(&cx)[..]
    else {
        panic!("{:?}", sent(&cx));
    };
    assert_eq!(
        (&add_callers[..], &remove_callers[..]),
        (&[21][..], &[30][..])
    );
    assert!(cx.has_text("For scout and builder"), "{:?}", cx.texts());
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
    let told = texts_of(&cx, "nodes-may-0-why");
    assert_eq!(told, ["shed cannot do this yet, and has not said why."]);
    assert_eq!(cx.interactivity("nodes-may-0").aria.disabled, Some(true));
}

#[test]
fn whoever_has_no_agent_is_told_so_and_may_let_in_somebody_elses() {
    let (mut cx, _) = opens_with(Vec::new(), &THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-0");
    let told =
        "For all your agents. You have none here yet: press Change to let in someone else's.";
    assert!(cx.has_text(told), "{:?}", cx.texts());
    click(&mut cx, "nodes-may-0-change");
    assert!(cx.find("nodes-lend").is_some());

    let (mut cx, world) = opens_with(Vec::new(), &THIS, vec![studio()]);
    let halo = cx.host().stand::<Halo>();
    world.borrow_mut().works_for_owners = false;
    world.borrow_mut().machines.push(shed());
    halo.moved();
    cx.run_until_parked();
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-0");
    assert!(is_on(&cx, "nodes-may-0"));
    let told = "For no agent yet. Once you have one in Workshop, choose it here.";
    assert!(cx.has_text(told), "{:?}", cx.texts());
    assert!(cx.find("nodes-may-0-change").is_none());
}

#[test]
fn a_team_that_manages_itself_and_may_use_the_readers_computers_is_no_missing_agent() {
    let alone = slot(3, SHELL, Some(vec![READER]));
    let for_all = "For all your agents, new ones too, and for guest";
    for (stands, told) in [
        (alone, "For you alone, none of your agents yet"),
        (its_owners(3), for_all),
    ] {
        let mut works = shed();
        works.lets(SHELL);
        works.slots = vec![stands];
        let (mut cx, world) = opens_with(Vec::new(), &THIS, Vec::new());
        world.borrow_mut().lent = vec![30];
        world.borrow_mut().machines.push(works);
        cx.host().stand::<Halo>().moved();
        cx.run_until_parked();
        click(&mut cx, &row(SHED));
        assert!(cx.has_text(told), "{:?}", cx.texts());
    }
}

#[test]
fn what_is_on_and_does_not_run_says_so_and_goes_off_at_a_press() {
    let mut fails = shed();
    fails.slots = vec![slot(3, SHELL, Some(vec![READER]))];
    fails.fails = Some("the code asks for lanes".into());
    let (mut cx, _) = opens(&THIS, vec![fails]);
    click(&mut cx, &row(SHED));
    assert!(cx.has_text("It is on, but does not run: the code asks for lanes."));
    assert!(cx.has_text("For you alone, none of your agents yet"));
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
    let on = || vec![slot(3, SHELL, Some(vec![READER]))];
    let mut lacks = shed();
    lacks.lets(SHELL);
    lacks.slots = on();
    lacks.lacks = vec![(Capability::Shell, "its kernel confines nothing".into())];
    let mut barred = studio();
    barred.owner = Some(READER);
    barred.slots = on();
    let (mut cx, _) = opens(&THIS, vec![lacks, barred]);
    let why = |cx: &TestAppContext| texts_of(cx, "nodes-may-0-why");
    click(&mut cx, &row(SHED));
    assert!(is_on(&cx, "nodes-may-0"));
    let missing = "shed cannot do this yet: its kernel confines nothing.";
    assert!(why(&cx)[0].starts_with(missing), "{:?}", why(&cx));
    click(&mut cx, &row(STUDIO));
    assert!(is_on(&cx, "nodes-may-0"));
    let off = "It is on, but does not run: you do not allow it to run any command as you.";
    assert_eq!(why(&cx), [off]);
    click(&mut cx, &format!("nodes-more-{SHELL}"));
    let is_said = cx.find("nodes-may-0-why").is_some();
    assert!(!is_said, "one press allows it: {:?}", cx.texts());
    assert!(is_on(&cx, "nodes-may-0"));
}

#[test]
fn what_else_runs_on_computers_is_said_in_place_and_opens_in_software() {
    let mut works = shed();
    works.lets(LETTERS);
    works.slots = vec![slot(4, LETTERS, None)];
    let (mut cx, _) = opens(&THIS, vec![works]);
    let app = |program: &str| format!("nodes-app-{program}");
    click(&mut cx, &row(SHED));
    assert_eq!(
        texts_of(&cx, "nodes-more-apps"),
        ["3 more apps use computers"]
    );
    assert!(cx.find(&app(LETTERS)).is_none(), "folded until it is asked");
    assert!(
        cx.find("nodes-may-1").is_none(),
        "what works for the whole network has no switch of its own"
    );
    click(&mut cx, "nodes-more-apps");
    assert_eq!(
        texts_of(&cx, &app(LETTERS)),
        ["Letters", "1 computer", "Carries letters between networks."]
    );
    assert_eq!(
        texts_of(&cx, &app(SILENT)),
        [SILENT, "No computer"],
        "older code says nothing of itself"
    );
    assert!(cx.find(&app(GONE)).is_none(), "its code runs on none now");
    click(&mut cx, &app(LETTERS));
    let opened = cx.host().visited(LinkPlace::Here);
    let software = "duck://workshop-0a1b2c3d/@ducktape-industries/updates/example/letters";
    assert_eq!(opened, [software]);
    click(&mut cx, "nodes-more-apps");
    assert!(cx.find(&app(LETTERS)).is_none());
}

#[test]
fn a_refused_press_says_why_and_the_switch_goes_back() {
    let (mut cx, world) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    world.borrow_mut().refuses = Some("the node is being taken off the list".into());
    click(&mut cx, "nodes-may-0");
    assert!(shows(&cx, "being taken off the list"), "{:?}", cx.texts());
    assert!(!is_on(&cx, "nodes-may-0"));
}

#[test]
fn a_switch_moves_once_its_reader_has_approved_it() {
    for agrees in [true, false] {
        let (mut cx, _) = opens(&THIS, vec![lends_all()]);
        click(&mut cx, &row(SHED));
        cx.host().never::<Submit<Halo>>();
        cx.host().never::<OpOut>();
        click(&mut cx, "nodes-allow-network");
        assert!(is_disabled(&cx, "nodes-allow-network"), "it took the press");
        assert!(is_on(&cx, "nodes-allow-network"), "they are asked still");
        cx.host().handle::<OpOut>(move |_| Ok(agrees));
        cx.host().answer_held::<OpOut>();
        cx.run_until_parked();
        assert_eq!(is_on(&cx, "nodes-allow-network"), !agrees);
    }
}

#[test]
fn a_switch_its_reader_declines_takes_a_press_again_where_it_stood() {
    let (mut cx, _) = opens(&THIS, vec![lends_all()]);
    click(&mut cx, &row(SHED));
    cx.host().handle::<OpOut>(|_| Ok(false));
    cx.host()
        .refuse::<Submit<Halo>>(refusal::CONSENT_REFUSED, "the person did not confirm");
    click(&mut cx, "nodes-allow-network");
    assert!(is_on(&cx, "nodes-allow-network"));
    assert!(!is_disabled(&cx, "nodes-allow-network"));
    assert!(!shows(&cx, "Nothing was done"), "{:?}", cx.texts());
}

#[test]
fn nothing_there_takes_a_press_until_what_the_last_one_changed_is_read() {
    let (mut cx, world) = opens(&THIS, vec![lends_all()]);
    click(&mut cx, &row(SHED));
    cx.host().never::<Query<Halo>>();
    click(&mut cx, "nodes-may-0");
    assert_eq!(sent(&cx), [Op::Unplace { id: 3 }]);
    assert!(!is_on(&cx, "nodes-may-0"), "it reads as it was pressed");
    for press in ["nodes-may-0", "nodes-may-0-change", "nodes-allow-network"] {
        assert!(is_disabled(&cx, press), "{press}");
    }
    cx.host()
        .handle::<Query<Halo>>(move |query| Ok(halo_answers(&world.borrow(), query)));
    cx.host().answer_held::<Query<Halo>>();
    cx.run_until_parked();
    assert!(cx.find("nodes-may-0-change").is_none(), "{:?}", cx.texts());
    assert!(!is_on(&cx, "nodes-may-0"));
    for press in ["nodes-may-0", "nodes-allow-network"] {
        assert!(!is_disabled(&cx, press), "{press}");
    }
}

fn lends_all() -> Machine {
    Machine {
        may: [SHELL, TESTS, LETTERS]
            .map(|program| (program, needs(program)))
            .into(),
        slots: vec![its_owners(3), slot(4, TESTS, None), slot(5, LETTERS, None)],
        chain_places: true,
        ..shed()
    }
}

#[test]
fn whether_the_network_runs_apps_there_is_the_readers_to_switch() {
    let (mut cx, _) = opens(&THIS, vec![lends_all()]);
    click(&mut cx, &row(SHED));
    assert!(
        cx.has_text("Let Workshop run apps on shed"),
        "{:?}",
        cx.texts()
    );
    assert!(is_on(&cx, "nodes-allow-network"));
    let attach = |attached| Op::Attach {
        node: SHED.to_vec(),
        attached,
    };
    click(&mut cx, "nodes-allow-network");
    assert_eq!(sent(&cx), [attach(false)]);
    assert!(!is_on(&cx, "nodes-allow-network"));
    assert!(shows(&cx, "Only you run apps there."), "{:?}", cx.texts());
    assert!(
        cx.has_text("For all your agents, new ones too"),
        "what answers every agent of the reader's still does"
    );
    click(&mut cx, "nodes-allow-network");
    assert_eq!(sent(&cx), [attach(false), attach(true)]);
    assert!(is_on(&cx, "nodes-allow-network"));
}

#[test]
fn what_answered_everyone_answers_the_reader_alone_once_the_network_runs_none_there() {
    let everyones = Machine {
        slots: vec![slot(3, SHELL, None)],
        ..lends_all()
    };
    let (mut cx, _) = opens(&THIS, vec![everyones]);
    click(&mut cx, &row(SHED));
    assert!(is_on(&cx, "nodes-may-0"));
    assert!(cx.has_text("For everyone in Workshop"), "{:?}", cx.texts());
    click(&mut cx, "nodes-allow-network");
    assert!(!cx.has_text("For everyone in Workshop"));
    assert!(is_on(&cx, "nodes-may-0"), "it stays the reader's");
}

fn allow(program: &str) -> String {
    format!("nodes-allow-{program}")
}

#[test]
fn an_app_does_on_a_computer_only_what_the_reader_lets_that_app_do() {
    let (mut cx, _) = opens(&THIS, vec![lends_all()]);
    click(&mut cx, &row(SHED));
    let says = |cx: &TestAppContext, program: &str| {
        texts_of(cx, &format!("{}-row", allow(program)))[1].clone()
    };
    assert!(is_on(&cx, &allow(LETTERS)) && is_on(&cx, &allow(TESTS)));
    let can = "It can run any command as you and use the internet.";
    assert_eq!(says(&cx, LETTERS), can);
    assert_eq!(says(&cx, TESTS), "It can run commands in a sandbox.");
    assert!(cx.find(&allow(SHELL)).is_none(), "its own switch says it");
    click(&mut cx, &allow(LETTERS));
    let powers = [Capability::Shell, Capability::Http];
    assert_eq!(sent(&cx), [takes_back(LETTERS, &powers)]);
    assert!(
        is_on(&cx, "nodes-may-0"),
        "another app that runs commands stays"
    );
    assert!(is_on(&cx, &allow(TESTS)));
    assert!(!is_on(&cx, &allow(LETTERS)));
    let asks = "It asks to run any command as you and use the internet.";
    assert_eq!(says(&cx, LETTERS), asks);
    click(&mut cx, &allow(LETTERS));
    assert_eq!(sent(&cx)[1..], [says_yes(LETTERS, &powers)]);
    assert!(is_on(&cx, &allow(LETTERS)));
    let then = "Once it runs here, it can run any command as you and use the internet.";
    assert_eq!(says(&cx, LETTERS), then, "a yes starts nothing");
}

#[test]
fn a_row_stays_where_it_was_pressed_until_its_page_is_left() {
    let asks = |cx: &TestAppContext| texts_of(cx, "nodes-more-ask");
    let (mut cx, _) = opens(&THIS, vec![lends_all()]);
    click(&mut cx, &row(SHED));
    let one = ["1 more app asks to do something here"];
    assert_eq!(asks(&cx), one);
    click(&mut cx, &allow(LETTERS));
    assert!(!is_on(&cx, &allow(LETTERS)), "off, and still in sight");
    assert_eq!(asks(&cx), one, "it went under no fold");
    click(&mut cx, "nodes-more-ask");
    click(&mut cx, &allow(SILENT));
    assert!(is_on(&cx, &allow(SILENT)));
    assert_eq!(asks(&cx), one, "nor did what was let leave it");
    click(&mut cx, "nodes-more-ask");
    assert!(is_on(&cx, &allow(SILENT)), "what is let is never folded");
    click(&mut cx, "nodes-network");
    click(&mut cx, &row(SHED));
    assert!(cx.find(&allow(LETTERS)).is_none());
    assert!(is_on(&cx, &allow(SILENT)));
    assert_eq!(asks(&cx), one);
}

#[test]
fn apps_with_no_yes_yet_are_folded_until_they_are_asked_for() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    assert!(is_on(&cx, &allow(TESTS)));
    assert_eq!(
        texts_of(&cx, "nodes-more-ask"),
        ["2 more apps ask to do something here"],
        "{:?}",
        cx.texts()
    );
    assert!(cx.find(&allow(LETTERS)).is_none());
    click(&mut cx, "nodes-more-ask");
    assert!(cx.find(&allow(LETTERS)).is_some() && cx.find(&allow(SILENT)).is_some());
    click(&mut cx, "nodes-more-ask");
    assert!(cx.find(&allow(LETTERS)).is_none());
}

#[test]
fn an_app_whose_update_asks_for_more_keeps_what_it_has_until_the_reader_allows_the_rest() {
    let (mut cx, world) = opens(&THIS, vec![lends_all()]);
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, &row(SHED));
    for (program, switch) in [(TESTS, allow(TESTS)), (SHELL, "nodes-may-0".to_owned())] {
        assert!(cx.find(&format!("nodes-more-{program}")).is_none());
        world.borrow_mut().asks_more = Some((program, Capability::Screen));
        halo.moved();
        cx.run_until_parked();
        assert!(is_on(&cx, &switch), "it goes on with what it has");
        let asks = "It now asks to see your screen too.";
        assert!(cx.has_text(asks), "{:?}", cx.texts());
        click(&mut cx, &format!("nodes-more-{program}"));
        let yes = says_yes(program, &[Capability::Screen]);
        assert_eq!(sent(&cx).last(), Some(&yes));
        assert!(!cx.has_text(asks));
    }
}

/// An update whose code needs the reader's keys lands: the vote that lets it ask is not taken yet, so
/// halo tells of nothing the owner could say yes to.
fn updated(cx: &mut TestAppContext, world: &Shared, program: &'static str) {
    world.borrow_mut().needs_more = Some((program, Capability::Secrets));
    cx.host().stand::<Programs>().moved();
    cx.run_until_parked();
}

fn passed(world: &mut World, op: Op) {
    match op {
        Op::ChangeGrants { program, add, .. } => {
            let runs =
                |machine: &&Machine| machine.slots.iter().any(|slot| slot.program == program);
            let is_let = |machine: &Machine| {
                let may = machine.may(&program);
                add.grants.iter().all(|power| may.contains(power))
            };
            match world.machines.iter().filter(runs).all(is_let) {
                true => world.lets_that = true,
                false => world.left_out = Some(NOBODY_SAID),
            }
        }
        Op::PlaceOn { node, program, .. } => {
            let mut machines = world.machines.iter_mut();
            let machine = machines.find(|machine| machine.key == node).unwrap();
            machine.slots.push(the_networks(slot(9, &program, None)));
        }
        other => panic!("not what the page votes for: {other:?}"),
    }
}

fn votes_on(cx: &TestAppContext, world: &Shared) {
    let halos = world.clone();
    cx.host().handle::<Submit<Valset>>(move |op| {
        let valset::Op::Vote(motion) = op else {
            panic!("not a vote of the page: {op:?}");
        };
        let motions = match motion {
            valset::Motion::Together(parts) => parts.iter().map(valset::Part::motion).collect(),
            one => vec![one],
        };
        for motion in motions {
            let valset::Motion::Role { op, .. } = motion else {
                panic!("not a vote of the page: {motion:?}");
            };
            passed(&mut halos.borrow_mut(), abi::decode(&op).unwrap());
        }
        Ok(applied(abi::encode(&valset::Voted::Enacted)))
    });
    cx.host().handle::<ChainTx>(|_| {
        let took = |program: &str, output, nested| Receipt {
            program: program.into(),
            outcome: Outcome::Applied { output },
            events: Vec::new(),
            nested,
        };
        let vote = took(
            valset::PROGRAM,
            abi::encode(&valset::Voted::Enacted),
            Vec::new(),
        );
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
    cx.host().stand::<Valset>().moved();
    cx.run_until_parked();
}

fn lets_ask_for_keys(program: &str) -> valset::Op {
    valset::Op::Vote(hosting_view::motion(&Op::ChangeGrants {
        program: program.into(),
        add: contract::Grants {
            grants: vec![Capability::Secrets],
            targets: Vec::new(),
        },
        remove: contract::Grants::default(),
    }))
}

const ASKS_FOR_KEYS: &str = "It now asks to keep keys and sign-ins there sealed too.";
const NOBODY_SAID: &str = "that computer's owner has not said yes to it";
const KEYS_LATER: &str =
    "Once the network allows it too, it can keep keys and sign-ins there sealed.";

#[test]
fn one_press_lets_an_updated_app_do_more_where_the_reader_is_the_whole_vote() {
    for (program, switch) in [(TESTS, allow(TESTS)), (SHELL, "nodes-may-0".to_owned())] {
        let (mut cx, world) = opens(&THIS, vec![lends_all()]);
        the_readers_vote_passes_alone(&mut cx, &world);
        click(&mut cx, &row(SHED));
        assert!(!cx.has_text(ASKS_FOR_KEYS));
        updated(&mut cx, &world, program);
        assert!(is_on(&cx, &switch), "it goes on with what it has");
        assert!(cx.has_text(ASKS_FOR_KEYS), "{:?}", cx.texts());
        click(&mut cx, &format!("nodes-more-{program}"));
        assert_eq!(sent(&cx), [says_yes(program, &[Capability::Secrets])]);
        let voted = cx.host().requests::<Submit<Valset>>();
        assert_eq!(voted, [lets_ask_for_keys(program)]);
        assert_eq!(cx.host().requests::<OpBulk>().len(), 1, "one act");
        assert!(!cx.has_text(ASKS_FOR_KEYS) && !shows(&cx, KEYS_LATER));
    }
}

/// The page of one computer the network may run apps on, the tests' switch among its own.
fn the_tests_page(change: impl FnOnce(&mut World, &mut Machine)) -> TestAppContext {
    let (mut cx, world) = opens(&THIS, Vec::new());
    votes_on(&cx, &world);
    let halo = cx.host().stand::<Halo>();
    let mut shares = Machine {
        chain_places: true,
        ..shed()
    };
    let mut held = world.borrow_mut();
    held.needed = 1;
    held.tests_have_a_switch = true;
    change(&mut held, &mut shares);
    held.machines.push(shares);
    drop(held);
    halo.moved();
    cx.host().stand::<Valset>().moved();
    cx.run_until_parked();
    click(&mut cx, &row(SHED));
    cx
}

fn tests_switched_on(change: impl FnOnce(&mut World, &mut Machine)) -> TestAppContext {
    let mut cx = the_tests_page(change);
    click(&mut cx, "nodes-may-1");
    cx.host().stand::<Halo>().moved();
    cx.run_until_parked();
    assert!(is_on(&cx, "nodes-may-1"), "{:?}", cx.texts());
    cx
}

fn placed_for(program: &str, callers: Option<Vec<u64>>) -> Op {
    Op::PlaceFor {
        node: SHED.to_vec(),
        program: program.into(),
        callers,
    }
}

fn runs_the_tests() -> Op {
    Op::PlaceOn {
        node: SHED.to_vec(),
        program: TESTS.into(),
        folder: None,
    }
}

#[test]
fn what_the_network_may_run_there_is_switched_on_for_everyone_where_the_reader_is_the_whole_vote() {
    let mut cx = tests_switched_on(|_, _| {});
    let voted = valset::Op::Vote(hosting_view::motion(&runs_the_tests()));
    assert_eq!(cx.host().requests::<Submit<Valset>>(), [voted]);
    assert!(sent(&cx).is_empty());
    assert!(cx.has_text("For everyone in Workshop"), "{:?}", cx.texts());
    click(&mut cx, "nodes-may-0");
    let yes = says_yes(SHELL, &[Capability::Shell]);
    let for_its_owner = [yes, placed_for(SHELL, None)];
    assert_eq!(sent(&cx), for_its_owner, "any command is its owner's alone");
    assert_eq!(cx.host().requests::<Submit<Valset>>().len(), 1);

    let cx = tests_switched_on(|world, _| world.needed = 2);
    let its_owners = placed_for(TESTS, Some(vec![READER, 20, 21]));
    assert_eq!(sent(&cx), [its_owners]);
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

fn asks_to_reach_the_servers_there(world: &mut World, _: &mut Machine) {
    world.asks_more = Some((TESTS, Capability::Loopback));
    world.tests_work_for_owners = true;
}

#[test]
fn a_switch_that_is_off_says_whom_its_press_lets_in() {
    let for_the_readers = "Once on, for all your agents, new ones too";
    let cx = the_tests_page(|_, _| {});
    for words in ["Once on, for everyone in Workshop", for_the_readers] {
        assert!(cx.has_text(words), "{:?}", cx.texts());
    }
    let cx = the_tests_page(|world, _| world.needed = 2);
    let named = "Once on, for scout and builder";
    assert!(cx.has_text(named), "{:?}", cx.texts());
    let cx = the_tests_page(|world, _| world.lent = vec![30]);
    let and_whom_they_lend_to = format!("{for_the_readers}, and for guest");
    assert!(cx.has_text(&and_whom_they_lend_to), "{:?}", cx.texts());
    let cx = the_tests_page(asks_to_reach_the_servers_there);
    let without = "Once on, for everyone in Workshop. To let it talk to apps that run there, \
                   press Change then and choose only your own agents.";
    assert!(cx.has_text(without), "{:?}", cx.texts());
}

#[test]
fn what_answers_everyone_is_let_reach_the_servers_there_once_only_the_readers_agents_have_it() {
    let asks = "It now asks to talk to apps that run there too.";
    let mut cx = tests_switched_on(asks_to_reach_the_servers_there);
    assert!(!cx.has_text(asks), "a yes to it would end what stands");
    click(&mut cx, "nodes-may-1-change");
    click(&mut cx, "nodes-who-save");
    assert!(cx.has_text(asks), "{:?}", cx.texts());
    click(&mut cx, &format!("nodes-more-{TESTS}"));
    let yes = says_yes(TESTS, &[Capability::Loopback]);
    assert_eq!(sent(&cx), [placed_for(TESTS, None), yes]);
    assert!(is_on(&cx, "nodes-may-1"));

    let only_the_reader = || slot(3, TESTS, Some(vec![READER]));
    for (stands, is_asked) in [
        (the_networks(slot(3, TESTS, None)), false),
        (the_networks(only_the_reader()), false),
        (only_the_reader(), true),
    ] {
        let cx = the_tests_page(|world, machine| {
            world.needs_more = Some((TESTS, Capability::Loopback));
            machine.slots = vec![stands.clone()];
        });
        assert!(is_on(&cx, "nodes-may-1"));
        assert_eq!(
            cx.has_text(asks),
            is_asked,
            "an update needs it: {stands:?}"
        );
    }
}

#[test]
fn a_press_on_a_switch_sends_what_the_page_has_read_and_reads_nothing_first() {
    for needed in [1, 2] {
        let mut cx = the_tests_page(|world, _| {
            world.needed = needed;
            world.needs_more = Some((TESTS, Capability::Secrets));
        });
        cx.host().never::<Query<Halo>>();
        cx.host().never::<Query<Valset>>();
        cx.host().never::<ProgramDescribe>();
        click(&mut cx, "nodes-may-1");
        assert_eq!(cx.host().requests::<OpBulk>().len(), 1, "{needed} votes");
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
fn what_only_the_owners_own_placement_has_there_is_never_put_to_the_vote() {
    let offered = Some((TESTS, Capability::Loopback));
    let its_owners = placed_for(TESTS, Some(vec![READER, 20, 21]));
    let cx = tests_switched_on(|world, machine| {
        world.asks_more = offered;
        machine.says(TESTS, &[Capability::Loopback], &[]);
    });
    assert_eq!(
        sent(&cx),
        [its_owners],
        "they let it reach the servers there"
    );
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());

    let cx = tests_switched_on(|world, _| world.asks_more = offered);
    assert!(sent(&cx).is_empty(), "nor is it asked for on the way");
    assert_eq!(cx.host().requests::<Submit<Valset>>().len(), 1);

    let cx = tests_switched_on(|world, _| world.needs_more = Some((TESTS, Capability::Loopback)));
    let yes = says_yes(TESTS, &[Capability::Loopback]);
    assert_eq!(
        sent(&cx),
        [yes, placed_for(TESTS, Some(vec![READER, 20, 21]))]
    );
}

#[test]
fn one_vote_runs_an_app_for_everyone_and_lets_it_ask_for_what_its_code_newly_needs() {
    let cx = tests_switched_on(|world, _| world.needs_more = Some((TESTS, Capability::Secrets)));
    assert_eq!(sent(&cx), [says_yes(TESTS, &[Capability::Secrets])]);
    let lets = Op::ChangeGrants {
        program: TESTS.into(),
        add: contract::Grants {
            grants: vec![Capability::Secrets],
            targets: Vec::new(),
        },
        remove: contract::Grants::default(),
    };
    let part = |op: &Op| valset::Part::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(op),
        with: Vec::new(),
    };
    let both = [lets, runs_the_tests()].iter().map(part).collect();
    let voted = valset::Op::Vote(valset::Motion::Together(both));
    assert_eq!(cx.host().requests::<Submit<Valset>>(), [voted]);
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1, "one act");
}

#[test]
fn what_answers_everyone_is_narrowed_to_the_readers_agents_where_it_works_for_owners() {
    let mut everyones = lends_all();
    everyones.slots = vec![slot(3, SHELL, None)];
    let (mut cx, _) = opens(&THIS, vec![everyones]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-0-change");
    let narrows = "It answers everyone in Workshop now. Once you save, it answers only the ones you choose here.";
    assert!(cx.has_text(narrows), "{:?}", cx.texts());
    assert!(is_on(&cx, "nodes-who-mine"));
    click(&mut cx, "nodes-who-save");
    assert_eq!(sent(&cx), [placed_for(SHELL, None)]);
    let said = "For all your agents, new ones too";
    assert!(cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn a_yes_the_network_has_yet_to_follow_says_what_it_waits_for() {
    let (mut cx, world) = opens(&THIS, vec![lends_all()]);
    click(&mut cx, &row(SHED));
    updated(&mut cx, &world, TESTS);
    click(&mut cx, &format!("nodes-more-{TESTS}"));
    assert_eq!(sent(&cx), [says_yes(TESTS, &[Capability::Secrets])]);
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    assert!(!cx.has_text(ASKS_FOR_KEYS), "{:?}", cx.texts());
    assert!(shows(&cx, KEYS_LATER), "{:?}", cx.texts());
    assert!(shows(&cx, "It can run commands in a sandbox."));
    click(&mut cx, &allow(TESTS));
    let all = [Capability::Process, Capability::Secrets];
    assert_eq!(sent(&cx).last(), Some(&takes_back(TESTS, &all)));
}

#[test]
fn the_last_of_the_readers_computers_to_be_allowed_brings_the_vote() {
    let desk = Machine {
        key: STUDIO.to_vec(),
        ..lends_all()
    };
    let (mut cx, world) = opens(&THIS, vec![lends_all(), desk]);
    the_readers_vote_passes_alone(&mut cx, &world);
    click(&mut cx, &row(SHED));
    updated(&mut cx, &world, TESTS);
    click(&mut cx, &format!("nodes-more-{TESTS}"));
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    assert!(shows(&cx, KEYS_LATER), "{:?}", cx.texts());
    click(&mut cx, &row(STUDIO));
    click(&mut cx, &format!("nodes-more-{TESTS}"));
    let voted = cx.host().requests::<Submit<Valset>>();
    assert_eq!(voted, [lets_ask_for_keys(TESTS)]);
}

#[test]
fn a_vote_halo_did_not_take_says_why_and_the_yes_beside_it_stands() {
    let idle = Machine {
        key: STUDIO.to_vec(),
        fails: Some("its kernel is too old".into()),
        ..lends_all()
    };
    let (mut cx, world) = opens(&THIS, vec![lends_all(), idle]);
    the_readers_vote_passes_alone(&mut cx, &world);
    click(&mut cx, &row(SHED));
    updated(&mut cx, &world, TESTS);
    click(&mut cx, &format!("nodes-more-{TESTS}"));
    assert!(shows(&cx, NOBODY_SAID), "{:?}", cx.texts());
    assert!(shows(&cx, KEYS_LATER) && !cx.has_text(ASKS_FOR_KEYS));
}

#[test]
fn a_halo_that_keeps_one_list_for_every_app_is_not_asked_for_a_yes_it_cannot_keep() {
    let (mut cx, world) = opens(&THIS, vec![lends_all()]);
    world.borrow_mut().halo_is_older = true;
    click(&mut cx, &row(SHED));
    updated(&mut cx, &world, TESTS);
    assert!(is_on(&cx, &allow(TESTS)));
    assert!(!cx.has_text(ASKS_FOR_KEYS), "{:?}", cx.texts());
}

#[test]
fn a_refused_yes_says_why_and_its_switch_goes_back() {
    let (mut cx, world) = opens(&THIS, vec![lends_all()]);
    click(&mut cx, &row(SHED));
    world.borrow_mut().refuses = Some("account 1 owns no such node".into());
    click(&mut cx, &allow(TESTS));
    assert!(shows(&cx, "owns no such node"), "{:?}", cx.texts());
    assert!(is_on(&cx, &allow(TESTS)));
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
    let ends = "It votes for Workshop, and that ends too: 1 validator is left.";
    for (node, votes) in [(OTHER, true), (RESIDENT, false)] {
        let keeps = Machine {
            node: Some(node.to_vec()),
            ..shed()
        };
        let (mut cx, world) = opens(&THIS, vec![keeps]);
        world.borrow_mut().residents = vec![RESIDENT.to_vec()];
        cx.host().stand::<Valset>().moved();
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
    cx.host().stand::<Valset>().moved();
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
