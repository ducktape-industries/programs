//! The reader's own computers: the line that adds one, the one that comes, what each may do and for
//! whom, why it cannot, what the reader allows there, what else runs on computers, one that asks to be
//! theirs, and taking one out.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Open;
use crosspond_contract::{Contract as Crosspond, Reply as Linked};
use halo_contract as contract;
use halo_contract::{Asking, Capability, Contract as Halo, Coordinator, Op};
use program::requires::{self, Serves, Stated, StatedHalo, StatedOnAComputer};
use programs::{Entry, Programs};
use valset::{Motion, Voted};
use view::methods::{
    BlobSection, ChainDoor, DeviceInvite, HaloAt, HaloDoor, HostRoute, HostSession, InviteCreate,
    InviteDevice, LinkPlace, ProgramDescribe, Sectioned, Session, Submit, Submitted,
};

use super::*;

const READER: u64 = 1;
const SHELL: &str = "example/shell";
const TESTS: &str = "example/tests";
const SILENT: &str = "example/silent";
const LETTERS: &str = "example/letters";
const GONE: &str = "example/gone";
const SHED: [u8; 32] = [0x47; 32];
const STUDIO: [u8; 32] = [0x7b; 32];
const TEXT: &str = "duck://#ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const JOIN: &str = "curl -fsSL https://install.example/join | sh -s --";
const LINE: &str =
    "curl -fsSL https://install.example/join | sh -s -- 'duck://#ABCDEFGHJKMNPQRSTUVWXYZ23456789'";

#[derive(Clone)]
struct Slot {
    id: u64,
    program: String,
    callers: Option<Vec<u64>>,
    for_its_owner: bool,
}

fn slot(id: u64, program: &str, callers: Option<Vec<u64>>) -> Slot {
    Slot {
        id,
        program: program.into(),
        callers,
        for_its_owner: false,
    }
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
    says_name: Option<&'static str>,
    allowed: Vec<Capability>,
    lacks: Vec<(Capability, String)>,
    says_why: bool,
    slots: Vec<Slot>,
    fails: Option<String>,
    chain_places: bool,
    has_no_account: Option<&'static str>,
    node: Option<Vec<u8>>,
}

#[derive(Clone, Default)]
struct World {
    validators: Vec<Vec<u8>>,
    residents: Vec<Vec<u8>>,
    machines: Vec<Machine>,
    waiting: Vec<(Motion, Vec<Vec<u8>>)>,
    asked: Vec<(Motion, String)>,
    refuses: Option<String>,
    pages: usize,
    here: Option<Vec<u8>>,
    starts: Option<bool>,
    lent: Vec<u64>,
    servers: Vec<Coordinator>,
}

type Shared = Rc<RefCell<World>>;

impl Machine {
    fn takes(&self) -> Vec<Capability> {
        let lacked = |grant: &Capability| self.lacks.iter().any(|(lacked, _)| lacked == grant);
        let mut takes = self.allowed.clone();
        takes.retain(|grant| !lacked(grant));
        takes
    }

    fn runs(&self, slot: &Slot) -> bool {
        let takes = self.takes();
        self.fails.is_none() & needs(&slot.program).iter().all(|need| takes.contains(need))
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
        says_name: None,
        allowed: vec![Capability::Process],
        lacks: Vec::new(),
        says_why: true,
        slots: Vec::new(),
        fails: None,
        chain_places: false,
        has_no_account: None,
        node: None,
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
    let (title, says, serves) = match program {
        SHELL => (
            "Commands",
            "Agents run commands on it.",
            Some(Serves::Chosen),
        ),
        TESTS => ("Tests", "Projects are tested here.", Some(Serves::Everyone)),
        LETTERS => ("Letters", "Carries letters between networks.", None),
        _ => return None,
    };
    Some(StatedOnAComputer {
        title: title.into(),
        says: says.into(),
        serves,
    })
}

const PROGRAMS: [&str; 5] = [SHELL, TESTS, SILENT, LETTERS, GONE];

fn code(program: &str) -> abi::BlobId {
    let at = PROGRAMS.iter().position(|each| *each == program).unwrap();
    abi::BlobId::Sha256([at as u8; 32])
}

fn listed(machine: &Machine) -> contract::Node {
    contract::Node {
        key: machine.key.clone(),
        owner: machine.owner,
        asks: machine.owner.is_none().then_some(READER),
        since: 4100,
    }
}

fn does(world: &World, machine: &Machine, program: &str) -> contract::Does {
    let needs = needs(program);
    let slot = machine.slots.iter().find(|slot| slot.program == program);
    let lacked = machine.lacks.iter();
    let lacked = lacked.filter(|(lacked, _)| needs.contains(lacked));
    contract::Does {
        program: program.into(),
        for_owners: program == SHELL && world.starts.is_some(),
        stands: slot.map(|slot| contract::Stands {
            id: slot.id,
            callers: slot.callers.clone(),
            for_its_owner: slot.for_its_owner,
            unrunnable: machine.fails.clone(),
        }),
        lacks: lacked
            .map(|(grant, why)| (*grant, machine.says_why.then(|| why.clone())))
            .collect(),
        kept_back: (needs.into_iter())
            .filter(|grant| !machine.allowed.contains(grant))
            .collect(),
    }
}

fn halo_answers(world: &World, query: contract::Query) -> contract::Reply {
    use contract::{Query, Reply};
    let machine = |key: &[u8]| {
        let mut machines = world.machines.iter();
        machines.find(|machine| machine.key == key).cloned()
    };
    let nodes = |owned: bool| Reply::Nodes {
        height: 4200,
        nodes: (world.machines.iter())
            .filter(|machine| machine.owner.is_some() == owned)
            .map(listed)
            .collect(),
        next: None,
    };
    let placed = |machine: &Machine, slot: &Slot| contract::Placement {
        id: slot.id,
        node: machine.key.clone(),
        program: slot.program.clone(),
        code: code(&slot.program),
        grants: Vec::new(),
        folder: None,
        by: READER,
        since: 4150,
    };
    match query {
        Query::NodesOf { .. } => nodes(true),
        Query::Asking { .. } => Reply::Asking {
            height: 4200,
            nodes: (world.machines.iter())
                .filter(|machine| machine.owner.is_none())
                .map(|machine| Asking {
                    key: machine.key.clone(),
                    since: 4100,
                    name: machine.says_name.map(str::to_owned),
                    starts: machine.says_name.is_some(),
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
                    grants: contract::Grants {
                        grants: needs(program),
                        targets: Vec::new(),
                    },
                })
                .collect(),
            next: None,
        },
        Query::Hosting { key } => Reply::Hosting(machine(&key).map(|machine| contract::Hosting {
            node: listed(&machine),
            chain_places: machine.chain_places,
            allowed: machine.allowed.clone(),
            takes: machine.takes(),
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
        Query::Beside { key } => Reply::Beside(machine(&key).and_then(|machine| machine.node)),
        Query::ForOwners { program } => {
            Reply::ForOwners((program == SHELL).then_some(world.starts).flatten())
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
            machine.slots.retain(|slot| slot.program != program);
            machine.allowed.extend(needs(&program));
            machine.slots.push(Slot {
                id,
                program,
                for_its_owner: callers.is_none(),
                callers: Some(callers.unwrap_or_default()),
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
        Op::ChangeAllowed { node, add, remove } => {
            let machine = machines.iter_mut().find(|machine| machine.key == node);
            let machine = machine.unwrap();
            machine.allowed.extend(add);
            machine.allowed.retain(|grant| !remove.contains(grant));
            let allowed = &machine.allowed;
            let runs = |slot: &Slot| {
                needs(&slot.program)
                    .iter()
                    .all(|need| allowed.contains(need))
            };
            machine.slots.retain(runs);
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
            needed: 2,
            page: page(
                (world.waiting.iter())
                    .map(|(motion, voters)| {
                        abi::open::Open::of(&valset::Waiting {
                            motion: abi::open::Open::of(motion),
                            voters: voters.clone(),
                        })
                    })
                    .collect(),
            ),
        },
        valset::Query::Asked { .. } => valset::Reply::Asked(page(Vec::new())),
        other => panic!("unexpected query: {other:?}"),
    }
}

fn agent(number: u64, name: &str, manager: u64, acts: bool) -> identity::Profile {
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
        starts: Some(true),
        servers: vec![relay()],
        ..World::default()
    }));
    let others = [
        agent(22, "validator vps", READER, false),
        agent(30, "guest", 7, true),
        agent(40, "shed", 3, false),
        agent(41, "studio", 3, false),
    ];
    serve_identity(
        &cx,
        vec![(SHED.to_vec(), 40), (STUDIO.to_vec(), 41)],
        agents.into_iter().chain(others).collect(),
    );
    let (halos, votes) = (world.clone(), world.clone());
    cx.host()
        .handle::<Query<Halo>>(move |query| Ok(halo_answers(&halos.borrow(), query)));
    cx.host()
        .handle::<Query<Valset>>(move |query| Ok(valset_answers(&votes.borrow(), query)));
    let (halos, votes) = (world.clone(), world.clone());
    cx.host()
        .handle::<Submit<Halo>>(move |op| Ok(halo_applies(&mut halos.borrow_mut(), op)));
    cx.host().handle::<Submit<Valset>>(move |op| {
        let mut world = votes.borrow_mut();
        match op {
            valset::Op::Vote(motion) => world.waiting.push((motion, vec![THIS.to_vec()])),
            valset::Op::Ask { motion, note } => world.asked.push((motion, note)),
            other => panic!("not a vote of the page: {other:?}"),
        }
        let counted = Voted::Counted {
            votes: 1,
            needed: 2,
        };
        Ok(applied(abi::encode(&counted)))
    });
    cx.host().handle::<ChainTx>(|_| {
        let vote = Receipt {
            program: valset::PROGRAM.into(),
            outcome: Outcome::Applied {
                output: abi::encode(&Voted::Counted {
                    votes: 1,
                    needed: 2,
                }),
            },
            events: vec![],
            nested: vec![],
        };
        Ok(Some(Located {
            tx: Tx {
                target: valset::PROGRAM.into(),
                receipt: Some(vote),
                ..Tx::default()
            },
            ..Located::default()
        }))
    });
    cx.host().handle::<ProgramDescribe>(|(program, op)| {
        Ok(Some(match program == contract::PROGRAM {
            true => halo::describe(&abi::decode(&op).unwrap()),
            false => valset::describe(&abi::decode(&op).unwrap()),
        }))
    });
    cx.host().handle::<Query<Programs>>(|query| {
        let programs::Query::Roster = query else {
            panic!("unexpected query: {query:?}");
        };
        let runs = PROGRAMS.map(|program| Entry {
            program: program.into(),
            code: code(program),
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
        }))
    });
    cx.host().handle::<BlobSection>(|ask| {
        let runs = PROGRAMS.iter();
        let mut runs = runs.filter(|program| schedule_view::code_id(&code(program)) == ask.id);
        let program = runs.next().unwrap();
        let stated = Stated {
            on_a_computer: says(program),
            halo: (*program != GONE).then(|| StatedHalo {
                grants: needs(program),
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

fn is_on(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.toggled == Some(view::Toggled::True)
}

#[test]
fn the_list_shows_each_computer_with_what_runs_on_it_and_the_ones_that_ask() {
    let mut works = shed();
    works.allowed.extend([Capability::Shell, Capability::Http]);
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
    assert!(shows(&cx, words::THIS_COMPUTER));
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

#[test]
fn a_line_that_cannot_be_made_says_why_and_is_made_on_a_retry() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    cx.host()
        .refuse::<InviteDevice>("unauthorized", "Only the app on a computer makes a line.");
    click(&mut cx, "nodes-add-computer");
    assert!(shows(&cx, "Only the app on a computer makes a line."));
    cx.host().handle::<InviteDevice>(|()| {
        Ok(DeviceInvite {
            key: vec![5; 32],
            text: TEXT.into(),
        })
    });
    click(&mut cx, "nodes-line-retry");
    assert!(cx.find("nodes-line-copy").is_some());
}

#[test]
fn where_the_app_can_make_no_invite_the_network_makes_the_line_and_its_computer_asks_here() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    let browser = "A browser can't make an invite.";
    cx.host()
        .refuse::<InviteDevice>(view::methods::refusal::INVITE_UNSUPPORTED, browser);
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
    click(&mut cx, "nodes-add-computer");
    assert!(!shows(&cx, browser), "{:?}", cx.texts());
    assert!(shows(&cx, words::WORKS_ONCE_AND_ASKS));
    assert!(!shows(&cx, words::WORKS_ONCE));
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx).as_deref(), Some(LINE));
    world.borrow_mut().machines.push(studio());
    halo.moved();
    cx.run_until_parked();
    assert!(cx.find("nodes-asks-key").is_some(), "{:?}", cx.texts());
    assert!(cx.find("nodes-take").is_some());
}

#[test]
fn where_no_server_leads_a_computer_here_no_line_is_made_until_the_vote_named_one() {
    const NOBODY: &str = "No phone or computer can come in with an invite yet";
    let (mut cx, world) = opens(&THIS, Vec::new());
    world.borrow_mut().servers.clear();
    cx.host().handle::<Query<Crosspond>>(|_| {
        Ok(Linked::Links {
            links: Vec::new(),
            next: None,
        })
    });
    click(&mut cx, "nodes-add-computer");
    assert!(shows(&cx, NOBODY));
    assert!(cx.find("nodes-line-making").is_none());
    assert!(cx.host().requests::<InviteDevice>().is_empty());
    world.borrow_mut().servers.push(relay());
    cx.host().landed();
    cx.run_until_parked();
    assert!(!shows(&cx, NOBODY));
    assert!(cx.find("nodes-line-copy").is_some());
    assert_eq!(cx.host().requests::<InviteDevice>().len(), 1);
}

#[test]
fn a_full_nodes_line_brings_both_invites_and_its_computer_is_the_readers_too() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    cx.host().handle::<InviteCreate>(|asked| {
        assert_eq!(asked.ttl_days, 7);
        Ok(view::methods::Invite {
            invite: "NODE-INVITE".into(),
            notes: Vec::new(),
        })
    });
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
    click(&mut cx, "nodes-line-copy");
    assert_eq!(copied(&cx), Some(format!("{LINE} 'NODE-INVITE'")));
    world.borrow_mut().machines.push(shed());
    halo.moved();
    cx.run_until_parked();
    assert!(cx.has_text("shed is yours. Switch on what it may do."));
}

#[test]
fn where_a_full_nodes_line_is_made_is_said_before_the_press_and_a_refusal_leaves_no_invite() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    let here = "Only the machine running this node can mint its invites.";
    cx.host().refuse::<InviteCreate>("invite_unsupported", here);
    click(&mut cx, "nodes-add-computer");
    let kept = cx.host().requests::<Submit<identity::Identity>>().len();
    assert!(shows(&cx, crate::words::FULL_NODE_MADE_AT));
    click(&mut cx, "nodes-full");
    assert!(shows(&cx, crate::words::FULL_NODE_MADE_AT));
    assert!(shows(&cx, here), "{:?}", cx.texts());
    let after = cx.host().requests::<Submit<identity::Identity>>().len();
    assert_eq!(after, kept, "an invite nobody will use is not made");
}

#[test]
fn the_computer_that_runs_the_line_opens_by_itself_and_nothing_runs_on_it() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    world.borrow_mut().starts = None;
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, "nodes-add-computer");
    assert!(shows(&cx, words::NOTHING_RUNS_YET), "{:?}", cx.texts());
    world.borrow_mut().machines.push(shed());
    halo.moved();
    cx.run_until_parked();
    assert!(
        cx.has_text("shed is yours. Switch on what it may do."),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Nothing on yet"));
    assert!(!is_on(&cx, "nodes-may-0") && !is_on(&cx, "nodes-may-1"));
    assert!(sent(&cx).is_empty());
    click(&mut cx, "nodes-add-computer");
    let made = cx.host().requests::<InviteDevice>().len();
    assert_eq!(made, 2, "a line that was used is never shown again");
}

#[test]
fn what_starts_by_itself_is_said_before_the_line_is_pasted_and_is_on_as_the_computer_comes() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, "nodes-add-computer");
    let said = "Commands is then on for all your agents: Agents run commands on it.";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    let mut works = shed();
    works.allowed.push(Capability::Shell);
    works.slots = vec![its_owners(3)];
    world.borrow_mut().machines.push(works);
    halo.moved();
    cx.run_until_parked();
    let came = "shed is yours, and what is on below works already.";
    assert!(cx.has_text(came), "{:?}", cx.texts());
    assert!(is_on(&cx, "nodes-may-0"));
    assert!(cx.has_text("For all your agents, new ones too"));
    assert!(sent(&cx).is_empty(), "nobody pressed a thing");
}

#[test]
fn whoever_the_reader_lends_to_is_named_before_the_first_computer_comes_and_as_one_asks() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    world.borrow_mut().lent = vec![30];
    halo.moved();
    cx.run_until_parked();
    click(&mut cx, "nodes-add-computer");
    let said = "Commands is then on for all your agents and for guest: Agents run commands on it.";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    world.borrow_mut().machines.push(studio());
    halo.moved();
    cx.run_until_parked();
    click(&mut cx, &row(STUDIO));
    assert!(cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn a_computer_that_comes_unable_to_do_it_is_not_said_to_do_it() {
    let (mut cx, world) = opens(&THIS, Vec::new());
    let halo = cx.host().stand::<Halo>();
    click(&mut cx, "nodes-add-computer");
    let mut unable = shed();
    unable.allowed.push(Capability::Shell);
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
    assert_eq!(sent(&cx), [place]);
    assert!(is_on(&cx, "nodes-may-0"));
    let said = "For all your agents, new ones too";
    assert!(cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn somebody_elses_agents_are_let_in_on_every_computer_by_name() {
    let mut works = shed();
    works.allowed.push(Capability::Shell);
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
    works.allowed.push(Capability::Shell);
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
    works.allowed.push(Capability::Shell);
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
    world.borrow_mut().starts = None;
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
    assert_eq!(sent(&cx), [place]);
    assert!(is_on(&cx, "nodes-may-0"));
    assert!(cx.has_text("For scout and builder"), "{:?}", cx.texts());
}

#[test]
fn whom_it_answers_is_chosen_by_name_and_only_what_changed_is_sent() {
    let mut works = shed();
    works.allowed.push(Capability::Shell);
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
fn what_everyone_would_use_is_voted_and_the_other_validators_are_asked() {
    let (mut cx, world) = opens(&THIS, vec![shed()]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-1");
    let attach = Op::Attach {
        node: SHED.to_vec(),
        attached: true,
    };
    assert_eq!(sent(&cx), [attach], "its owner places nothing for everyone");
    let place = Op::PlaceOn {
        node: SHED.to_vec(),
        program: TESTS.into(),
        folder: None,
    };
    let motion = hosting_view::motion(&place);
    assert_eq!(world.borrow().waiting[0].0, motion);
    let asked = (
        motion,
        "Tests for everyone, on the computer shed".to_owned(),
    );
    assert_eq!(world.borrow().asked, [asked]);
    assert!(
        shows(&cx, "Waiting for the validators: 1 of 2 agreed."),
        "{:?}",
        cx.texts()
    );
    assert!(!is_on(&cx, "nodes-may-1"));
}

#[test]
fn a_reader_with_no_vote_only_asks_the_validators() {
    let (mut cx, world) = opens(&[9; 32], vec![shed()]);
    click(&mut cx, &row(SHED));
    click(&mut cx, "nodes-may-1");
    assert!(world.borrow().waiting.is_empty());
    assert_eq!(world.borrow().asked.len(), 1);
}

#[test]
fn a_computer_that_cannot_do_it_says_what_is_missing_and_is_not_switched_on() {
    let mut lacks = shed();
    lacks.lacks = vec![(Capability::Process, "bubblewrap is not installed".into())];
    let (mut cx, _) = opens(&THIS, vec![lacks]);
    click(&mut cx, &row(SHED));
    assert!(
        shows(&cx, "shed cannot do this yet: bubblewrap is not installed."),
        "{:?}",
        cx.texts()
    );
    assert!(shows(&cx, "run the line there again"));
    assert_eq!(cx.interactivity("nodes-may-1").aria.disabled, Some(true));
    assert_ne!(cx.interactivity("nodes-may-0").aria.disabled, Some(true));

    let mut unconfining = shed();
    let why = |grant| (grant, "its kernel confines nothing".to_owned());
    unconfining.lacks = [Capability::Process, Capability::Shell].map(why).to_vec();
    let (mut cx, _) = opens(&THIS, vec![unconfining]);
    click(&mut cx, &row(SHED));
    for each in ["nodes-may-0", "nodes-may-1"] {
        assert_eq!(cx.interactivity(each).aria.disabled, Some(true));
        let why = texts_of(&cx, &format!("{each}-why"));
        assert!(why[0].contains("its kernel confines nothing"), "{why:?}");
    }
}

#[test]
fn a_computer_that_has_not_said_why_it_cannot_is_given_no_reason() {
    let mut silent = shed();
    silent.lacks = vec![(Capability::Process, "bubblewrap is not installed".into())];
    silent.says_why = false;
    let (mut cx, _) = opens(&THIS, vec![silent]);
    click(&mut cx, &row(SHED));
    let told = texts_of(&cx, "nodes-may-1-why");
    assert_eq!(told, ["shed cannot do this yet, and has not said why."]);
    assert_eq!(cx.interactivity("nodes-may-1").aria.disabled, Some(true));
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
    world.borrow_mut().starts = None;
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
fn what_is_on_and_does_not_run_says_so_and_goes_off_at_a_press() {
    let mut fails = shed();
    fails.slots = vec![slot(3, SHELL, Some(vec![READER]))];
    fails.fails = Some("the code asks for lanes".into());
    let (mut cx, _) = opens(&THIS, vec![fails]);
    click(&mut cx, &row(SHED));
    assert!(cx.has_text("It is on, but does not run: the code asks for lanes."));
    assert!(cx.has_text("For no agent yet"));
    click(&mut cx, "nodes-may-0");
    assert_eq!(sent(&cx), [Op::Unplace { id: 3 }]);
    assert!(!is_on(&cx, "nodes-may-0"));
}

#[test]
fn what_is_on_and_lost_what_it_needs_stays_on_and_names_what_is_missing() {
    let slot = |program: &str| slot(3, program, Some(vec![READER]));
    let mut lacks = shed();
    lacks.slots = vec![slot(TESTS)];
    lacks.lacks = vec![(Capability::Process, "bubblewrap is not installed".into())];
    let mut barred = studio();
    barred.owner = Some(READER);
    barred.slots = vec![slot(SHELL)];
    let (mut cx, _) = opens(&THIS, vec![lacks, barred]);
    let why = |cx: &TestAppContext, index: usize| texts_of(cx, &format!("nodes-may-{index}-why"));
    click(&mut cx, &row(SHED));
    assert!(is_on(&cx, "nodes-may-1"));
    let missing = "shed cannot do this yet: bubblewrap is not installed.";
    assert!(why(&cx, 1)[0].starts_with(missing), "{:?}", why(&cx, 1));
    click(&mut cx, &row(STUDIO));
    assert!(is_on(&cx, "nodes-may-0"));
    let off = "It is on, but does not run: you do not allow it to run any command as the person who opened the app there. Switch it off and on again to allow that.";
    assert_eq!(why(&cx, 0), [off]);
}

#[test]
fn what_else_runs_on_computers_is_said_in_place_and_opens_in_software() {
    let mut works = shed();
    works.allowed.extend([Capability::Shell, Capability::Http]);
    works.slots = vec![slot(4, LETTERS, None)];
    let (mut cx, _) = opens(&THIS, vec![works]);
    let app = |program: &str| format!("nodes-app-{program}");
    click(&mut cx, &row(SHED));
    assert_eq!(
        texts_of(&cx, "nodes-more-apps"),
        ["2 more apps use computers"]
    );
    assert!(cx.find(&app(LETTERS)).is_none(), "folded until it is asked");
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
    assert!(
        cx.find("nodes-may-2").is_none(),
        "none of them has a switch"
    );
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

fn lends_all() -> Machine {
    Machine {
        allowed: vec![Capability::Process, Capability::Shell, Capability::Http],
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
    assert!(cx.has_text("For everyone in Workshop"));
    let attach = |attached| Op::Attach {
        node: SHED.to_vec(),
        attached,
    };
    click(&mut cx, "nodes-allow-network");
    assert_eq!(sent(&cx), [attach(false)]);
    assert!(!is_on(&cx, "nodes-allow-network"));
    assert!(shows(&cx, "Only you run apps there."), "{:?}", cx.texts());
    assert!(!cx.has_text("For everyone in Workshop"));
    assert!(
        cx.has_text("For all your agents, new ones too"),
        "what answers every agent of the reader's still does"
    );
    click(&mut cx, "nodes-allow-network");
    assert_eq!(sent(&cx), [attach(false), attach(true)]);
    assert!(is_on(&cx, "nodes-allow-network"));
}

#[test]
fn an_app_runs_any_command_only_where_the_reader_allows_it() {
    let (mut cx, _) = opens(&THIS, vec![lends_all()]);
    click(&mut cx, &row(SHED));
    assert!(is_on(&cx, "nodes-allow-command"));
    let goes = "Turned off, Commands and Letters go off too.";
    assert!(shows(&cx, goes), "{:?}", cx.texts());
    click(&mut cx, "nodes-allow-command");
    let bars = Op::ChangeAllowed {
        node: SHED.to_vec(),
        add: Vec::new(),
        remove: vec![Capability::Shell],
    };
    assert_eq!(sent(&cx), [bars]);
    assert!(!is_on(&cx, "nodes-allow-command"));
    assert!(!is_on(&cx, "nodes-may-0"));
    assert!(is_on(&cx, "nodes-may-1"), "what needs no command stays");
    let needs = "Commands needs it, and turns it on by itself.";
    assert!(shows(&cx, needs), "{:?}", cx.texts());
    click(&mut cx, "nodes-may-0");
    assert!(is_on(&cx, "nodes-allow-command"), "as its words say");
    click(&mut cx, "nodes-may-0");
    let allows = texts_of(&cx, "nodes-allow-command-row");
    let alone = "As the person who started Ducktape there.";
    assert_eq!(allows, ["Let apps run any command", alone]);
}

#[test]
fn a_refused_rule_says_why_and_goes_back() {
    let (mut cx, world) = opens(&THIS, vec![lends_all()]);
    click(&mut cx, &row(SHED));
    world.borrow_mut().refuses = Some("account 1 owns no such node".into());
    click(&mut cx, "nodes-allow-command");
    assert!(shows(&cx, "owns no such node"), "{:?}", cx.texts());
    assert!(is_on(&cx, "nodes-allow-command"));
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
    assert!(cx.has_text(words::REMOVE_THEN));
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
        assert!(!cx.has_text(words::REMOVE_THEN));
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
    assert!(cx.has_text(words::STAYS), "{:?}", cx.texts());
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
    assert!(shown[2].starts_with(words::THIS_COMPUTER), "{shown:?}");
    assert!(!shown[2].contains("Key"), "{shown:?}");
    click(&mut cx, &row(STUDIO));
    assert!(cx.find("nodes-asks-key").is_none());
    assert!(shows(&cx, "the computer you are using now"));
    assert!(shows(&cx, words::THEN_YOU_SWITCH_ON));
    assert!(
        !shows(&cx, "is then on"),
        "nobody pasted a line for it, so nothing starts by itself"
    );
    assert!(cx.find("nodes-take").is_some());
}

#[test]
fn a_computer_that_asks_is_taken_or_turned_away() {
    let (mut cx, _) = opens(&THIS, vec![studio()]);
    click(&mut cx, &row(STUDIO));
    let said = "Commands is then on for all your agents: Agents run commands on it.";
    assert!(cx.has_text(said), "{:?}", cx.texts());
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
