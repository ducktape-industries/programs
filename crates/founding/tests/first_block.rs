//! A network founded from the pack stands from its first block with no op sent by hand: the default
//! set, and each program the catalog offers beside only what its code says it needs.

use std::collections::{BTreeMap, BTreeSet};

use abi::BlobId;
use abi::kernel::identity::Ask::RegisterProgram;
use abi::kernel::validators::BLOCK_TIME_MS;
use abi::kernel::{Ask, programs::Entry};
use abi::protocol::{Beginning, Founding};
use abi::version::Version;
use borsh::BorshSerialize;
use crosspond::offered::{CHANNEL, MESSAGES, Offered, TURN_OFF, TURN_ON, by};
use program::preview::LinkAction;
use program::schema::WALKED;
use program::{Ask as Question, HashKind, Interface, MockChain, MockHost, Origin, Roles, Rows};

#[path = "no_account/mod.rs"]
mod no_account;

include!(concat!(env!("OUT_DIR"), "/seats.rs"));

const ALWAYS: [&str; 6] = ["programs", "valset", "identity", "blobs", "awaits", "halo"];
const NODE: [u8; 32] = [7; 32];
const FOUNDER: &[u8] = b"the founder's key";

struct Offer {
    id: String,
    /// The crate whose code it runs.
    built: String,
    params: String,
    roles: Vec<String>,
    needs: Vec<String>,
    founded: bool,
}

impl Offer {
    fn built(&self) -> &str {
        &self.built
    }
}

fn words(entry: &toml::Table, key: &str) -> Vec<String> {
    let listed = entry[key].as_array().unwrap().iter();
    listed.map(|word| word.as_str().unwrap().into()).collect()
}

fn offers() -> Vec<Offer> {
    let founding: toml::Table = founding::FOUNDING.parse().unwrap();
    let founded: BTreeSet<&str> = (founding["programs"].as_array().unwrap().iter())
        .map(|program| program["id"].as_str().unwrap())
        .collect();
    let catalog: toml::Table = founding::offered().unwrap().parse().unwrap();
    let programs = catalog["programs"].as_array().unwrap().iter();
    programs
        .map(|entry| entry.as_table().unwrap())
        .filter(|entry| !entry.contains_key("view"))
        .map(|entry| {
            let id = entry["id"].as_str().unwrap();
            Offer {
                id: id.into(),
                built: (entry["code"].as_str().unwrap())
                    .strip_suffix(".wasm")
                    .unwrap()
                    .into(),
                params: entry
                    .get("params")
                    .map(|file| file.as_str().unwrap().into())
                    .unwrap_or_default(),
                roles: words(entry, "roles"),
                needs: words(entry, "needs"),
                founded: founded.contains(id),
            }
        })
        .collect()
}

struct Raw(Vec<u8>);

impl BorshSerialize for Raw {
    fn serialize<W: borsh::io::Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        writer.write_all(&self.0)
    }
}

fn roles(picked: &[&Offer]) -> Roles {
    let fills = |offer: &&Offer| {
        let id = offer.id.clone();
        let filled = offer.roles.clone().into_iter();
        filled.map(move |role| (role, id.clone()))
    };
    picked.iter().flat_map(fills).collect()
}

fn code_named(program: &str) -> BlobId {
    program::blob_id(HashKind::Sha256, "program", program.as_bytes()).unwrap()
}

fn seated(rules: Version) -> (valset::Genesis, Founding, BTreeMap<String, Vec<u8>>) {
    let genesis = valset::Genesis {
        validators: vec![valset::Member {
            key: NODE.to_vec(),
            address: None,
            halo: "node.example.org:9100".into(),
        }],
        member_cap: 8,
        queries: valset::QueryPolicy::Signed,
    };
    let began = Beginning {
        version: rules as u64,
        epoch_length: 64,
        validators: vec![NODE.to_vec()],
    };
    let network = MockHost::env(valset::PROGRAM).chain_id;
    let founding = Founding {
        genesis: light::genesis(&light::Local, &network, 0, Some(&began)),
        epoch_length: began.epoch_length,
        version: began.version,
    };
    let pace = (BLOCK_TIME_MS.to_owned(), abi::encode(&1_000_u64));
    (genesis, founding, BTreeMap::from([pace]))
}

fn genesis(picked: &[&Offer], code: impl Fn(&Offer) -> BlobId) -> programs::Genesis {
    programs::Genesis {
        programs: (picked.iter())
            .map(|offer| Entry {
                program: offer.id.clone(),
                code: code(offer),
                params: Vec::new(),
            })
            .collect(),
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: roles(picked),
        founder: None,
        params: abi::encode(&founding::programs_founding()),
    }
}

fn params(offer: &Offer, picked: &[&Offer]) -> Raw {
    let bytes = match offer.params.as_str() {
        "halo.params" => {
            let stated = founding::stated().unwrap();
            let founds = |id: &str| picked.iter().any(|offer| offer.id == id);
            abi::encode(&pack::granted(founding::halo_lanes(), &stated, founds).unwrap())
        }
        "programs.params" => abi::encode(&genesis(picked, |offer| code_named(&offer.id))),
        "forge.params" => abi::encode(&founding::forge_bounds()),
        "files.params" => abi::encode(&founding::files_roots()),
        "chat.params" | "conversations.params" => abi::encode(&founding::reader_proxies()),
        "crosspond.params" => {
            abi::encode(&founding::anchors::founding(founding::FOUNDING, "").unwrap())
        }
        "" => match offer.built() {
            "valset" => abi::encode(&seated(Version::NEWEST)),
            "crashes" => abi::encode(&crashes::Params {
                repos: vec!["app".into()],
            }),
            _ => Vec::new(),
        },
        other => panic!(
            "{} asks for {other}, which this test does not make",
            offer.id
        ),
    };
    Raw(bytes)
}

fn start(chain: &mut MockChain, offer: &Offer, picked: &[&Offer]) {
    seat(chain, offer.built(), &offer.id);
    chain
        .init(&offer.id, &params(offer, picked))
        .unwrap_or_else(|refusal| panic!("{} refuses to start: {refusal:?}", offer.id));
}

fn register(chain: &MockChain, offer: &Offer) {
    let program = offer.id.clone();
    chain
        .kernel(
            identity::PROGRAM,
            Ask::Identity(RegisterProgram { program }),
        )
        .unwrap();
}

fn founded(picked: &[&Offer]) -> MockChain {
    founded_with(picked, start)
}

fn founded_with(
    picked: &[&Offer],
    start: impl FnMut(&mut MockChain, &Offer, &[&Offer]),
) -> MockChain {
    let chain = at_genesis(picked, start);
    chain.at(1, 1000);
    chain
}

fn at_genesis(
    picked: &[&Offer],
    mut start: impl FnMut(&mut MockChain, &Offer, &[&Offer]),
) -> MockChain {
    let mut chain = MockChain::founded(roles(picked));
    chain.at(0, 0);
    let first =
        |offer: &&&Offer| ["programs", "valset", "identity", "blobs"].contains(&offer.built());
    for offer in picked.iter().filter(first) {
        start(&mut chain, offer, picked);
    }
    for offer in picked.iter().filter(first) {
        register(&chain, offer);
    }
    for offer in picked.iter().filter(|offer| !first(offer)) {
        register(&chain, offer);
        start(&mut chain, offer, picked);
    }
    chain
}

/// Chat's code, in which the workspace finds how to ask after a room as it is told of one.
fn holds_the_code_of_rooms(chain: &MockChain) {
    let code = program::Blob {
        kind: "program".into(),
        body: program::interface_code::<chat::Chat>(),
    };
    let mut rooms = chain.host(chat::PROGRAM).borrow_mut();
    rooms.blobs.insert(code_named(chat::PROGRAM), code);
}

fn beside<'a>(offers: &'a [Offer], picked: &str) -> Vec<&'a Offer> {
    let mut wanted: BTreeSet<&str> = ALWAYS.into_iter().chain([picked]).collect();
    loop {
        let needed: Vec<&str> = (offers.iter())
            .filter(|offer| wanted.contains(offer.id.as_str()))
            .flat_map(|offer| offer.needs.iter().map(String::as_str))
            .collect();
        let before = wanted.len();
        wanted.extend(needed);
        if wanted.len() == before {
            break;
        }
    }
    (offers.iter())
        .filter(|offer| wanted.contains(offer.id.as_str()))
        .collect()
}

fn lanes(chain: &MockChain) -> Vec<String> {
    let halo::Reply::Lanes(lanes) = chain.query(halo::PROGRAM, &halo::Query::Lanes).unwrap() else {
        panic!("Lanes answers lanes")
    };
    lanes.into_iter().map(|lane| lane.name).collect()
}

fn answered_on(program: &str) -> Vec<String> {
    match program {
        files::PROGRAM => vec![files::SEARCH_LANE.into()],
        model::PROGRAM => model::lanes(program).to_vec(),
        connect::PROGRAM => vec![connect::LANE.into()],
        email::PROGRAM => vec![email::LANE.into()],
        crosspond::PROGRAM => vec![crosspond::RELAY_LANE.into()],
        _ => Vec::new(),
    }
}

fn stands(chain: &MockChain, picked: &[&Offer]) {
    let open = lanes(chain);
    for offer in picked {
        for lane in answered_on(&offer.id) {
            assert!(
                open.contains(&lane),
                "{} answers on {lane}: {open:?}",
                offer.id
            );
        }
        let asked = founding::requires(offer.built()).and_then(|stated| stated.halo);
        let granted = halo::Query::Grants {
            program: offer.id.clone(),
        };
        let halo::Reply::Grants(granted) = chain.query(halo::PROGRAM, &granted).unwrap() else {
            panic!("Grants answers grants")
        };
        let asked = asked.map(|mut halo| {
            halo.grants.sort();
            halo.targets.sort();
            halo::Grants {
                grants: halo.grants,
                targets: halo.targets,
            }
        });
        assert_eq!(
            granted, asked,
            "{}'s node code runs with what it states",
            offer.id
        );
    }
}

#[test]
fn the_default_set_stands_from_its_first_block() {
    let offers = offers();
    let picked: Vec<&Offer> = offers.iter().filter(|offer| offer.founded).collect();
    let chain = founded(&picked);
    stands(&chain, &picked);
    let hearing = subscriptions::ask::Subscribers {
        address: programs_role::own_address(programs::PROGRAM).unwrap(),
        page: subscriptions::PageRequest::default(),
    };
    let subscribed = asked(&chain, hearing).items;
    assert!(subscribed.iter().any(|id| id == halo::PROGRAM));
}

#[test]
fn each_program_stands_beside_only_what_its_code_says_it_needs() {
    let offers = offers();
    for offer in &offers {
        let picked = beside(&offers, &offer.id);
        stands(&founded(&picked), &picked);
    }
}

#[test]
fn what_an_older_network_sent_by_hand_changes_nothing_on_a_new_one() {
    let offers = offers();
    let every: Vec<&Offer> = offers.iter().collect();
    let chain = founded(&every);
    account(&chain);
    let kept = |program: &str| chain.host(program).borrow().state.clone();
    let watched = [
        conversations::PROGRAM,
        hierarchy::PROGRAM,
        attribution::PROGRAM,
        forge::PROGRAM,
        halo::PROGRAM,
    ];
    let before = watched.map(kept);
    let again = |program: &str, op: Vec<u8>| {
        chain
            .submit_raw(Origin::Signed(FOUNDER.to_vec()), program, op)
            .unwrap_or_else(|refusal| panic!("{program}: {refusal:?}"));
    };
    again(files::PROGRAM, abi::encode(&files::Op::OpenLanes));
    again(connect::PROGRAM, abi::encode(&connect::Op::OpenLanes));
    again(model::PROGRAM, abi::encode(&model::Op::OpenLanes));
    for (program, (before, after)) in watched.iter().zip(before.iter().zip(watched.map(kept))) {
        assert_eq!(*before, after, "{program} held it all from the first block");
    }
}

const SAID_ONCE_BY_A_FOUNDING: [(&str, &str); 4] = [
    (scheduler::PROGRAM, ""),
    (conversations::PROGRAM, "switches/"),
    (hierarchy::PROGRAM, "s/"),
    (hierarchy::PROGRAM, "t/"),
];

fn rows_of(chain: &MockChain, programs: &[String]) -> BTreeMap<String, Rows> {
    let kept = |program: &String| (program.clone(), chain.host(program).borrow().state.clone());
    programs.iter().map(kept).collect()
}

fn puts_back(chain: &MockChain, rows: &BTreeMap<String, Rows>) {
    for (program, rows) in rows {
        chain.host(program).borrow_mut().state = rows.clone();
    }
}

fn written(chain: &MockChain, before: &BTreeMap<String, Rows>) -> Vec<(String, Vec<u8>, Vec<u8>)> {
    let mut written = Vec::new();
    for (other, before) in before {
        let after = chain.host(other).borrow();
        for (key, row) in &after.state {
            let is_said_once = SAID_ONCE_BY_A_FOUNDING
                .iter()
                .any(|(program, rows)| other == program && key.starts_with(rows.as_bytes()));
            let is_kept = before.get(key) == Some(row);
            let is_told_again = !is_kept && !is_said_once;
            if is_told_again {
                written.push((other.clone(), key.clone(), row.clone()));
            }
        }
    }
    written
}

#[test]
fn an_upgrade_tells_the_other_programs_all_that_its_founding_told_them() {
    let offers = offers();
    let every: Vec<&Offer> = offers.iter().collect();
    let older = program::blob_id(HashKind::Sha256, "program", b"an older build").unwrap();
    let mut programs = Vec::new();
    let mut cases = Vec::new();
    let chain = at_genesis(&every, |chain, offer, picked| {
        let mut before = rows_of(chain, &programs);
        start(chain, offer, picked);
        before.retain(|other, rows| *rows != chain.host(other).borrow().state);
        let told = written(chain, &before);
        if !told.is_empty() {
            let own = chain.host(&offer.id).borrow().state.clone();
            before.insert(offer.id.clone(), own);
            cases.push((offer.id.clone(), before, told));
        }
        programs.push(offer.id.clone());
    });

    // An upgrade can call programs later in the catalog than its init. Replay each
    // with those programs founded, but without what this init told its peers.
    let founded = rows_of(&chain, &programs);
    let mut upgraded = BTreeSet::new();
    let mut left_out = Vec::new();
    for (program, before, told) in cases {
        puts_back(&chain, &before);
        chain
            .upgrade(&program, older)
            .unwrap_or_else(|refusal| panic!("{program} refuses to upgrade: {refusal:?}"));
        for (other, key, row) in &told {
            let is_told = chain.host(other).borrow().state.get(key) == Some(row);
            if !is_told {
                let key = String::from_utf8_lossy(key);
                left_out.push(format!("{program} at {other}: {key}"));
            }
        }
        puts_back(&chain, &founded);
        upgraded.insert(program);
    }
    assert!(upgraded.contains(halo::PROGRAM), "{upgraded:?}");
    assert!(upgraded.contains(harness::PROGRAM), "{upgraded:?}");
    assert!(
        left_out.is_empty(),
        "told as the program is founded, and not as it is upgraded: {left_out:#?}"
    );
}

/// The walks whose one page moves in the block their code lands in, by any rules
/// (`Move::part_of_landing`): the new code can't answer a frame right before it.
const PART_OF_LANDING: [(&str, &str); 8] = [
    (acp::PROGRAM, "talks and open turns by command"),
    (compute::PROGRAM, "the block from which no offer is needed"),
    (
        compute::PROGRAM,
        "what the runs of a network that ran before read",
    ),
    (crosspond::PROGRAM, "what each network may use, by its id"),
    (
        forge_sync::PROGRAM,
        "packs numbered apart from those of earlier builds",
    ),
    (harness::PROGRAM, "calls shown before their input was whole"),
    (
        identity::PROGRAM,
        "keys gone counted from the departures before",
    ),
    (
        model::PROGRAM,
        "what each window says apart from how it became known",
    ),
];

fn part_of_landing(program: &str) -> Vec<&'static str> {
    let of_it = |(of, _): &&(&str, &str)| *of == program;
    let listed = PART_OF_LANDING.iter().filter(of_it);
    listed.map(|(_, walk)| *walk).collect()
}

fn walks_begun(chain: &MockChain, program: &str) -> Vec<String> {
    let host = chain.host(program).borrow();
    let mut begun = Vec::new();
    for key in host.state.keys() {
        if let Some(named) = key.strip_prefix(WALKED.as_bytes()) {
            let name = named.split(|byte| *byte == 0).next().unwrap();
            begun.push(String::from_utf8(name.to_vec()).unwrap());
        }
    }
    begun
}

#[test]
fn where_each_change_lands_by_itself_a_programs_walks_begin_after_its_landing() {
    let offers = offers();
    let every: Vec<&Offer> = offers.iter().collect();
    let older = program::blob_id(HashKind::Sha256, "program", b"an older build").unwrap();
    let chain = founded_with(&every, |chain, offer, picked| {
        if offer.id != valset::PROGRAM {
            return start(chain, offer, picked);
        }
        seat(chain, offer.built(), &offer.id);
        chain.init(&offer.id, &seated(Version::Rooted)).unwrap();
    });
    let walkers: Vec<&str> = (every.iter().map(|offer| offer.id.as_str()))
        .filter(|program| !walks_begun(&chain, program).is_empty())
        .collect();
    assert!(walkers.contains(&identity::PROGRAM), "{walkers:?}");
    for program in &walkers {
        let mut host = chain.host(program).borrow_mut();
        (host.state).retain(|key, _| !key.starts_with(WALKED.as_bytes()));
        drop(host);
        chain
            .upgrade(program, older)
            .unwrap_or_else(|refusal| panic!("{program} refuses to upgrade: {refusal:?}"));
        assert_eq!(
            walks_begun(&chain, program),
            part_of_landing(program),
            "{program} walks beside programs that may still run their older code: its `upgraded` hands that to moves::land"
        );
    }
    let mut height = 3;
    chain.at(height, height * 1000);
    while !asked(&chain, scheduler::ask::Line).is_empty() {
        height += 1;
        chain.at(height, height * 1000);
    }
    for program in &walkers {
        assert!(
            walks_begun(&chain, program).len() > part_of_landing(program).len(),
            "{program} never walks: the op its `upgraded` books for later does not go on with its walks"
        );
    }
}

fn account(chain: &MockChain) -> u64 {
    let create = identity::Op::Create {
        name: "Mina".into(),
        scheme: program::Scheme::Ed25519,
    };
    let made = chain
        .submit(Origin::Signed(FOUNDER.to_vec()), identity::PROGRAM, &create)
        .unwrap();
    abi::decode(&made).unwrap()
}

fn by_its_owner(chain: &MockChain, op: &halo::Op) {
    chain
        .submit(Origin::Signed(FOUNDER.to_vec()), halo::PROGRAM, op)
        .unwrap();
}

fn by_the_vote(chain: &MockChain, role: &str, op: &impl BorshSerialize) {
    let motion = valset::Motion::Role {
        role: role.into(),
        op: abi::encode(op),
    };
    let voted = valset::Op::Vote(motion.clone());
    chain
        .submit(Origin::Signed(NODE.to_vec()), valset::PROGRAM, &voted)
        .unwrap();
    let decided = asked(chain, valset::ask::Decision { motion });
    let outcome = decided.map(|decided| decided.outcome);
    assert_eq!(outcome, Some(valset::Outcome::Applied), "{role}");
}

fn owns_the_node(chain: &MockChain, founder: u64) {
    owns(chain, NODE, founder);
}

fn owns(chain: &MockChain, node: [u8; 32], founder: u64) {
    let register = halo::Op::Register { owner: founder };
    chain
        .submit(Origin::Signed(node.to_vec()), halo::PROGRAM, &register)
        .unwrap();
    let node = node.to_vec();
    by_its_owner(chain, &halo::Op::Claim { node });
}

/// `program` stands on the founder's computer by what placing it there takes, for everyone, and the network sends
/// it the work that names no computer.
fn hosting(chain: &MockChain, program: &str) {
    let there = halo::ask::DoesThere {
        node: NODE.to_vec(),
        program: program.into(),
    };
    let there = asked(chain, there).and_then(|there| there.read());
    let place = halo::Op::Place {
        node: NODE.to_vec(),
        program: program.into(),
        does: there.expect("it runs").placing.0,
        callers: halo::Callers::Everyone,
    };
    by_its_owner(chain, &place);
    let sent = halo::Op::SendWork {
        node: NODE.to_vec(),
        program: program.into(),
        sends: true,
    };
    by_the_vote(chain, abi::role::HALO, &sent);
}

struct Asking<'a>(&'a MockChain);

impl starting_team::Reader for Asking<'_> {
    type Refused = String;

    async fn asked<A: Question + 'static>(&self, ask: A) -> Result<A::Reply, String> {
        let program = <A::Program as Interface>::NAME;
        let query: <A::Program as Interface>::Query = ask.into();
        let reply = self.0.query(program, &query);
        let reply = reply.map_err(|refusal| format!("{program}: {refusal:?}"))?;
        A::answer(reply).ok_or_else(|| format!("{program} answers {query:?} with something else"))
    }
}

fn asked<A: Question + 'static>(chain: &MockChain, ask: A) -> A::Reply {
    let asking = Asking(chain);
    let answer = starting_team::Reader::asked(&asking, ask);
    futures::executor::block_on(answer).unwrap()
}

type OnComputers = (
    Option<halo::Grants>,
    Vec<halo::Capability>,
    Vec<halo::ProgramMay>,
);

fn may_do_on_computers(chain: &MockChain, program: &str) -> OnComputers {
    let program = program.to_owned();
    let needed = halo::ask::Grants {
        program: program.clone(),
    };
    let optional = halo::ask::Optional {
        program: program.clone(),
    };
    let said = halo::ask::May {
        node: NODE.to_vec(),
        after: None,
        limit: None,
    };
    let (_, mut said, _) = asked(chain, said);
    said.retain(|said| said.program == program);
    (asked(chain, needed), asked(chain, optional), said)
}

#[test]
fn no_upgrade_lets_a_program_do_on_computers_what_the_vote_took_and_no_owner_let_it() {
    let offers = offers();
    let every: Vec<&Offer> = offers.iter().collect();
    let chain = founded(&every);
    let founder = account(&chain);
    owns_the_node(&chain, founder);
    let nothing = (Some(halo::Grants::default()), Vec::new(), Vec::new());
    for offer in &every {
        let program = || offer.id.clone();
        let taken = [
            halo::Op::Grants {
                program: program(),
                grants: nothing.0.clone(),
            },
            halo::Op::Optional {
                program: program(),
                grants: Vec::new(),
            },
        ];
        for op in &taken {
            by_the_vote(&chain, abi::role::HALO, op);
        }
    }
    let older = program::blob_id(HashKind::Sha256, "program", b"an older build").unwrap();
    let mut height = 1;
    for offer in &every {
        chain
            .upgrade(&offer.id, older)
            .unwrap_or_else(|refusal| panic!("{} refuses to upgrade: {refusal:?}", offer.id));
        while !asked(&chain, scheduler::ask::Line).is_empty() {
            height += 1;
            chain.at(height, height * 1000);
        }
        let hosting = asked(&chain, halo::ask::Hosting { key: NODE.to_vec() }).unwrap();
        let powers = hosting
            .allowed
            .into_iter()
            .filter(|grant| halo::named_by_place(*grant));
        assert_eq!(powers.count(), 0, "{} upgraded", offer.id);
        for other in &every {
            let may = may_do_on_computers(&chain, &other.id);
            assert_eq!(may, nothing, "{}, {} upgraded", other.id, offer.id);
        }
    }
}

#[test]
fn a_network_founded_without_a_team_takes_it_later_as_one_bulk() {
    let offers = offers();
    let wakes = [metrics::PROGRAM, triggers::PROGRAM];
    let runs = |offer: &&Offer| offer.founded || wakes.contains(&offer.id.as_str());
    let picked: Vec<&Offer> = offers.iter().filter(runs).collect();
    let chain = founded(&picked);
    let founder = account(&chain);
    let by_founder = Origin::Signed(FOUNDER.to_vec());
    holds_the_code_of_rooms(&chain);
    let page = model::PageRequest::default();
    let adapters = asked(&chain, model::ask::Adapters { page }).items;
    let mut adapters = adapters.iter().filter_map(abi::open::Open::read);
    let claude = adapters.find_map(|adapter: model::Adapter| match adapter.provider.as_str() {
        "anthropic" => adapter.program,
        _ => None,
    });
    let model = starting_team::Model {
        provider: claude.expect("a founding brings Claude's adapter"),
        id: "claude-opus-5-5".into(),
        thinking: None,
    };
    let reader = Asking(&chain);
    let ground = futures::executor::block_on(starting_team::ground(&reader)).unwrap();
    let plan = ground.plan(&model);
    let chunks = starting_team::chunks(&plan.files).into_iter();
    let chunks = chunks.map(|bytes| chain.put_blob(files::CHUNK, bytes).unwrap());
    let mut outputs = Vec::new();
    let pictures = starting_team::pictures().into_iter();
    let pictures = pictures.map(|bytes| chain.put_blob(starting_team::PICTURE, bytes).unwrap());
    let pictures: Vec<abi::BlobId> = pictures.collect();
    let words = starting_team::first_words(founder, None, true);
    let steps = plan.steps(chunks.collect(), pictures.clone(), &words);
    for step in steps.unwrap() {
        let payload = abi::bulk::payload(&step, &outputs).unwrap();
        let output = chain
            .submit_raw(by_founder.clone(), step.target.as_str(), payload)
            .unwrap_or_else(|refusal| panic!("{}: {refusal:?}", step.target));
        outputs.push(output);
    }
    let members = starting_team::ONBOARDING.members.iter().zip(&outputs);
    let made = members.map(|(member, output)| (member.name, abi::decode::<u64>(output).unwrap()));
    let made: Vec<(&str, u64)> = made.collect();
    for (name, agent) in &made {
        let setup = asked(&chain, harness::ask::Agent { agent: *agent });
        let setup = setup.unwrap_or_else(|| panic!("harness runs {name}"));
        let harness::Configured::Provided { provider, .. } = setup.configured else {
            panic!("{name}'s file reads: {:?}", setup.configured);
        };
        let answers = asked(&chain, harness::ask::AccountsOf { provider });
        assert_eq!(answers.as_deref(), Some("anthropic"), "{name}'s provider");
    }
    let accounts = made.iter().map(|(_, agent)| *agent).collect();
    let faces = asked(&chain, identity::ask::Faces { accounts });
    let worn = faces.iter().flat_map(|face| {
        let face = face.as_ref().and_then(|face| face.read()).unwrap();
        let looks = face.looks.0.into_iter();
        let looks = looks.map(|shown| shown.read().unwrap().picture);
        face.avatar.into_iter().chain(looks)
    });
    assert_eq!(worn.collect::<Vec<_>>(), pictures, "each in its own face");
    assert_eq!(
        in_the_teams_folder(&chain),
        starting_team::rooms().collect::<Vec<_>>()
    );
    let every = triggers::PageRequest::every();
    let watching = asked(&chain, triggers::ask::Triggers { page: every }).items;
    assert!(!watching.is_empty(), "somebody is woken from the first day");
    let tech = made[1].1;
    for card in &watching {
        let card = card.read().unwrap();
        assert_eq!(card.trigger.terms.wake, [tech]);
        assert_eq!(card.silent, None, "{}", card.trigger.terms.words);
    }
    let chief = made[0].1;
    let hears = || {
        let channel = starting_team::ONBOARDING.room.to_owned();
        let place = harness::Place::Channel { channel }.key();
        files_answer(&chain);
        let agent = chief;
        asked(&chain, harness::ask::ThreadAt { agent, place })
    };
    assert!(hears().is_none(), "chief's first words ask it nothing");
    let room = conversations::Resource::new(chat::PROGRAM, "room", starting_team::ONBOARDING.room);
    let asks = conversations::Op::Post {
        at: conversations::Address::of(room),
        message_id: "asks".into(),
        blocks: conversations::parse_message("A page for our bookings, please."),
        in_timeline: false,
    };
    chain
        .submit(by_founder, conversations::PROGRAM, &asks)
        .unwrap();
    assert!(
        hears().is_some(),
        "a message that tags nobody reaches chief"
    );
}

fn files_answer(chain: &MockChain) {
    let asked = || (chain.reads().iter()).any(|(_, open)| open.target == files::PROGRAM);
    while asked() {
        chain.answer_reads().unwrap();
    }
}

/// What the Workspace holds at the top is the team's folder alone, and this what is in it.
fn in_the_teams_folder(chain: &MockChain) -> Vec<String> {
    let level = |parent| {
        let page = hierarchy::PageRequest {
            after: None,
            limit: None,
        };
        asked(chain, hierarchy::ask::Level { parent, page }).items
    };
    let top = level(hierarchy::Parent::Top);
    let [hierarchy::Placed::Folder(folder)] = top.as_slice() else {
        panic!("a new network's Workspace holds its team's folder: {top:?}");
    };
    assert_eq!(folder.name, starting_team::ONBOARDING.folder);
    let rooms = format!("@{}/", chat::PROGRAM);
    let stands = level(hierarchy::Parent::Folder(folder.id)).into_iter();
    let stands = stands.map(|placed| {
        let hierarchy::Placed::Entry(entry) = placed else {
            panic!("the team's folder holds no folder: {placed:?}");
        };
        let room = entry.address.strip_prefix(&rooms);
        room.unwrap_or_else(|| panic!("{} is no room", entry.address))
            .to_owned()
    });
    stands.collect()
}

fn owned_by(chain: &MockChain, founder: u64) -> ownership::GroupId {
    let create = ownership::Op::CreateGroup {
        name: "Owners".into(),
        manager: ownership::Party::Account(founder),
        members: vec![founder],
    };
    let made = chain
        .submit(
            Origin::Signed(FOUNDER.to_vec()),
            ownership::PROGRAM,
            &create,
        )
        .unwrap();
    let group = abi::decode(&made).unwrap();
    let named = ownership::Op::NameOwners { group };
    by_the_vote(chain, abi::role::OWNERSHIP, &named);
    group
}

#[test]
fn who_owns_the_network_manages_each_program_that_has_owners_and_one_added_later() {
    let offers = offers();
    let picked: Vec<&Offer> = offers.iter().filter(|offer| offer.founded).collect();
    let mut chain = founded(&picked);
    let founder = account(&chain);
    let by_founder = Origin::Signed(FOUNDER.to_vec());
    let group = owned_by(&chain, founder);
    assert_eq!(asked(&chain, harness::ask::Owners), Some(group));
    assert_eq!(asked(&chain, model::ask::Owners), Some(group));
    assert_eq!(asked(&chain, profile::ask::Owners), Some(group));
    let later = offers.iter().find(|offer| offer.id == speech::PROGRAM);
    let later = later.expect("the catalog offers speech");
    register(&chain, later);
    start(&mut chain, later, &picked);
    let budget = speech::Op::SetBudget { cents: Some(500) };
    chain.submit(by_founder, speech::PROGRAM, &budget).unwrap();
}

const RECOMMENDED: &str = r#"
[[offered]]
network = "0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a"
name = "example"
epoch_length = 64
epoch = 3
validators = ["0505050505050505050505050505050505050505050505050505050505050505"]
ports = []
"#;

/// The block by which every program heard what was announced in the first.
const ALL_IS_HEARD: u64 = 10;

/// One press of the only button a switch on the tutorials offers, `label`: what its program has the founder
/// send, voted by their computer. Answers how many parts were done.
fn press(chain: &MockChain, offers: Vec<LinkAction>, label: &str) -> usize {
    let [offer] = offers.as_slice() else {
        panic!("it offers {offers:?}, not {label} alone");
    };
    let [sent] = offer.sends.as_slice() else {
        panic!("{label} sends {:?}", offer.sends);
    };
    assert_eq!(
        (offer.label.as_str(), sent.program.as_str()),
        (label, valset::PROGRAM)
    );
    let (valset::Op::Vote(motion) | valset::Op::Propose { motion, .. }) =
        abi::decode(&sent.op).unwrap()
    else {
        panic!("{label} asks for no vote");
    };
    decided(chain, motion)
}

fn decided(chain: &MockChain, motion: valset::Motion) -> usize {
    let voted = valset::Op::Vote(motion.clone());
    chain
        .submit(Origin::Signed(NODE.to_vec()), valset::PROGRAM, &voted)
        .unwrap();
    let decided = asked(chain, valset::ask::Decision { motion }).unwrap();
    let outcomes = match decided.outcome {
        valset::Outcome::Each(outcomes) => outcomes,
        alone => vec![alone],
    };
    let done = outcomes.iter();
    done.filter(|outcome| matches!(outcome, valset::Outcome::Applied))
        .count()
}

#[test]
fn a_founder_turns_updates_chat_and_code_on_and_off_and_ends_the_link_before_it_ever_opened() {
    let offers = offers();
    let picked: Vec<&Offer> = offers.iter().filter(|offer| offer.founded).collect();
    let chain = founded_with(&picked, |chain, offer, picked| {
        if offer.id != crosspond::PROGRAM {
            return start(chain, offer, picked);
        }
        seat(chain, offer.built(), &offer.id);
        let recommending = founding::anchors::founding(founding::FOUNDING, RECOMMENDED).unwrap();
        chain.init(&offer.id, &recommending).unwrap();
    });
    let founder = account(&chain);
    owns_the_node(&chain, founder);
    hosting(&chain, egress::PROGRAM);
    let network = [10; 32];
    let program = release::PROGRAM.to_owned();
    let installer = asked(&chain, identity::ask::OfProgram { program }).unwrap();
    let to_the_switch = |what: &str| -> Vec<String> {
        let origin = "https://node.example.org".to_owned();
        let path = Offered { network, origin }.path().unwrap();
        std::iter::once(what.to_owned()).chain(path).collect()
    };
    let updates = || {
        let path = to_the_switch(release::FROM);
        let reader = founder;
        asked(&chain, release::ask::LinkActions { path, reader })
    };
    let chat = || {
        let path = to_the_switch(CHANNEL);
        let reader = founder;
        asked(&chain, crosspond::ask::LinkActions { path, reader })
    };
    let stands = || {
        let role = MESSAGES.to_owned();
        let channel = release::STABLE.to_owned();
        let followed = asked(&chain, release::ask::Followed { network, channel });
        (
            asked(&chain, crosspond::ask::Reaching { network }).is_some(),
            followed.is_some_and(|followed| followed.auto),
            asked(&chain, programs::ask::MayUpdate { account: installer }) == Some(true),
            asked(&chain, crosspond::ask::RoleFrom { network, role }).decided,
        )
    };
    let nothing = (false, false, false, false);
    assert_eq!(stands(), nothing, "a founding leaves all of it off");
    for _ in 0..2 {
        assert_eq!(press(&chain, updates(), TURN_ON), 4);
        assert_eq!(stands(), (true, true, true, false));
        assert_eq!(press(&chain, updates(), TURN_OFF), 1);
        assert_eq!(stands(), (true, false, false, false));
    }
    press(&chain, updates(), TURN_ON);
    for _ in 0..2 {
        assert_eq!(press(&chain, chat(), TURN_ON), 2);
        assert_eq!(stands(), (true, true, true, true));
        assert_eq!(press(&chain, chat(), TURN_OFF), 1);
        assert_eq!(stands(), (true, true, true, false));
    }
    press(&chain, chat(), TURN_ON);
    let code = || {
        let mut path = to_the_switch(forge_sync::CODE);
        path.push("programs".to_owned());
        let reader = founder;
        asked(&chain, forge_sync::ask::LinkActions { path, reader })
    };
    let copied = || {
        let repo = "programs".to_owned();
        asked(&chain, forge_sync::ask::Copied { network, repo }).map(|copied| copied.stands)
    };
    for _ in 0..2 {
        assert_eq!(press(&chain, code(), TURN_ON), 3);
        assert_eq!(copied(), Some(forge_sync::Copying::Connecting));
        assert_eq!(press(&chain, code(), TURN_OFF), 1);
        assert_eq!(copied(), None);
    }
    assert_eq!(stands(), (true, true, true, true), "the rest stays on");
    let decision = crosspond::Decision::Part;
    let part = crosspond::Op::Decide { network, decision };
    assert_eq!(decided(&chain, by(abi::role::CROSSPOND, &part).motion()), 1);
    chain.at(ALL_IS_HEARD, ALL_IS_HEARD * 1000);
    assert_eq!(stands(), nothing);
    assert_eq!(press(&chain, chat(), TURN_ON), 2);
    assert_eq!(
        stands(),
        (true, false, false, true),
        "chat begins no updates"
    );
}

#[test]
fn the_public_web_is_on_from_the_first_block_where_a_node_runs_egress() {
    let offers = offers();
    let picked: Vec<&Offer> = offers.iter().filter(|offer| offer.founded).collect();
    let chain = founded(&picked);
    let founder = account(&chain);
    owns_the_node(&chain, founder);
    hosting(&chain, egress::PROGRAM);
    let serving = egress::ask::ServingPage {
        service: egress::HTTP.into(),
        page: egress::PageRequest::first(1),
    };
    assert_eq!(asked(&chain, serving).items, [NODE.to_vec()]);
}

#[test]
fn a_network_just_founded_takes_a_model_account_and_a_secret() {
    let offers = offers();
    let picked: Vec<&Offer> = offers.iter().filter(|offer| offer.founded).collect();
    let chain = founded(&picked);
    let founder = account(&chain);
    let by_founder = Origin::Signed(FOUNDER.to_vec());
    owns_the_node(&chain, founder);
    hosting(&chain, model::PROGRAM);
    let add = model::Op::Add {
        node: NODE.to_vec(),
        name: "work".into(),
        base: "https://api.anthropic.com".into(),
        kind: model::Kind::Key,
        sealed: b"sealed to the node".to_vec(),
    };
    chain
        .submit(by_founder.clone(), model::PROGRAM, &add)
        .unwrap();
    let page = model::PageRequest {
        after: None,
        limit: None,
    };
    let held = model::Query::Status { page };
    let model::Reply::Status(held) = chain.query(model::PROGRAM, &held).unwrap() else {
        panic!("Status answers accounts")
    };
    assert_eq!(held.items.len(), 1, "the network holds the model account");
    let create = secrets::Op::Create {
        name: "deploy".into(),
        kind: secrets::SecretKind::Value,
        label: "Deploy token".into(),
        access: secrets::Access::default(),
    };
    chain.submit(by_founder, secrets::PROGRAM, &create).unwrap();
    let accounts = vec![founder];
    let keys = asked(&chain, secrets::ask::Keys { accounts });
    assert_eq!(keys, [None], "until a device of theirs opens Secrets");
}

#[test]
fn a_person_whose_account_is_made_after_the_founding_is_in_the_room_its_founder_named() {
    let offers = offers();
    let picked: Vec<&Offer> = offers.iter().filter(|offer| offer.founded).collect();
    let chain = founded(&picked);
    let founder = account(&chain);
    owned_by(&chain, founder);
    holds_the_code_of_rooms(&chain);
    let by_founder = Origin::Signed(FOUNDER.to_vec());
    let room = starting_team::ONBOARDING.room.to_owned();
    let naming = chat::Op::SetNewcomersRoom {
        channel_id: Some(room.clone()),
    };
    for op in [starting_team::open(&room), naming] {
        chain
            .submit(by_founder.clone(), chat::PROGRAM, &op)
            .unwrap();
    }
    let create = identity::Op::Create {
        name: "Theo".into(),
        scheme: program::Scheme::Ed25519,
    };
    let newcomer = Origin::Signed(b"a newcomer's key".to_vec());
    let made = chain.submit(newcomer, identity::PROGRAM, &create).unwrap();
    let newcomer: u64 = abi::decode(&made).unwrap();
    chain.at(3, 3000);
    let members = chat::ask::Members {
        channel_id: room,
        page: chat::PageRequest::every(),
    };
    let seated = asked(&chain, members).items.into_iter();
    let seated: Vec<_> = seated.map(|member| member.principal).collect();
    let both = [founder, newcomer].map(chat::Principal::Account);
    assert_eq!(seated, both);
}

#[test]
fn each_figure_a_program_says_of_its_answers_reads_where_it_was_just_founded() {
    let offers = offers();
    let picked: Vec<&Offer> = offers.iter().filter(|offer| offer.founded).collect();
    let chain = founded_with(&picked, |chain, offer, picked| {
        if offer.id != programs::PROGRAM {
            return start(chain, offer, picked);
        }
        seat(chain, offer.built(), &offer.id);
        let genesis = genesis(picked, |offer| {
            let interface = founding::schema(offer.built()).unwrap();
            let code = program::code_with(&interface);
            chain.put_blob("program", code).unwrap()
        });
        chain.init(&offer.id, &genesis).unwrap();
    });
    account(&chain);
    let work = metrics::Work::Round;
    let round = metrics::Op::Work { work };
    let founder = Origin::Signed(FOUNDER.to_vec());
    chain.submit(founder, metrics::PROGRAM, &round).unwrap();
    let blocks = 2 * picked.len() as u64;
    for height in 0..2 * blocks {
        chain.at(2 + height, (1 + height / blocks) * metrics::EVERY);
    }
    let page = metrics::PageRequest::every();
    let asked = metrics::Query::Figures { page };
    let metrics::Reply::Figures(figures) = chain.query(metrics::PROGRAM, &asked).unwrap() else {
        panic!("Figures answers figures")
    };
    let mut said = BTreeSet::new();
    for figure in figures.items {
        let figure = figure.read().unwrap();
        if let metrics::From::Asked { program, .. } = figure.from {
            assert_eq!(figure.trouble, None, "{program} says {}", figure.title);
            said.insert(program);
        }
    }
    assert!(said.contains(subscriptions::PROGRAM), "{said:?}");
}
