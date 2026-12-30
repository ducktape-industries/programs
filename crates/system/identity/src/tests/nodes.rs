//! A listed node's key: the account halo manages for it, made the first time, by an invite too, and
//! stopped or let act again at halo's word.

use ::program::implements::Called;
use abi::carrier::valset::FOUND_BY_LINK;
use abi::protocol::Founding;
use abi::role::halo::Coordinator;
use ducklink::{ChainId, Lets, NetworkLink};

use super::invites::{INVITE, used_by};
use super::*;
use crate::ComputerInvite;

const HALO: &str = "halo";
const PROFILE: &str = "acme/profile";
pub(super) const NODE: [u8; 32] = [0x35; 32];
const OTHER_NODE: [u8; 32] = [0x36; 32];
const REMOVED: [u8; 32] = [0x37; 32];
const SEATED_THIS_EPOCH: [u8; 32] = [0x3d; 32];
const READER: [u8; 32] = [0x38; 32];
const FRESH: [u8; 32] = [0x39; 32];
const NOT_ED25519: [u8; 33] = [0x3a; 33];
const AT_THE_WEB: &str = "wss://member.example:443";

fn as_halo(store: &MockHost) -> Env {
    let number = account_of(store, HALO);
    env(
        Origin::Program(HALO.into()),
        Some(Principal::Account(number)),
        100,
    )
}

fn told(store: &MockHost, halo: &Env, key: &[u8], active: bool) -> Option<u64> {
    let op = Op::NodeAccount {
        key: key.to_vec(),
        active,
    };
    Identity::execute(&store.exec(halo.clone()), op).unwrap();
    abi::decode(&store.take_output()).unwrap()
}

pub(super) fn told_by_halo(store: &MockHost, key: &[u8], active: bool) -> Option<u64> {
    told(store, &as_halo(store), key, active)
}

fn refused_an_account(store: &MockHost, halo: &Env, key: &[u8]) -> ::program::Error {
    let op = Op::NodeAccount {
        key: key.to_vec(),
        active: true,
    };
    refused(store, halo, op)
}

#[test]
fn halo_gives_a_node_key_that_never_held_an_account_one_it_manages() {
    let store = memory();
    let halo = as_halo(&store);
    let manager = account_of(&store, HALO);
    let machine = told(&store, &halo, &NODE, true).expect("the node's key gets an account");
    let account = get(&store, machine);
    assert_eq!(account.card.name, "machine-35353535");
    let held = crate::Key {
        scheme: Scheme::Ed25519,
        key: NODE.to_vec(),
        label: Some("halo node".into()),
        added_at: 100,
    };
    let managed = Control::Program {
        manager,
        category: Category::Computer,
        life: Life::Active { keys: vec![held] },
        script: None,
    };
    assert_eq!(account.control, managed);
    assert_eq!(
        signed(&store, &NODE).sender,
        Some(Principal::Account(machine))
    );
    assert_eq!(told(&store, &halo, &NODE, true), Some(machine));
    assert_eq!(create(&store, ALICE, "Alice"), machine + 1);
}

#[test]
fn halo_stops_the_node_account_and_lets_it_act_again_whatever_state_it_finds() {
    let store = memory();
    let halo = as_halo(&store);
    let machine = told(&store, &halo, &NODE, true).unwrap();
    assert_eq!(told(&store, &halo, &NODE, false), Some(machine));
    let stopped = signed_at(&store, &NODE, 100).unwrap_err();
    assert_eq!(stopped.code, code::UNAUTHORIZED);
    assert_eq!(told(&store, &halo, &NODE, false), Some(machine));
    assert_eq!(told(&store, &halo, &NODE, true), Some(machine));
    assert_eq!(
        signed(&store, &NODE).sender,
        Some(Principal::Account(machine))
    );
    let itself = signed(&store, &NODE);
    run(&store, &itself, Op::Suspend { account: machine }).unwrap();
    assert_eq!(told(&store, &halo, &NODE, false), Some(machine));
    assert_eq!(told(&store, &halo, &NODE, true), Some(machine));
    assert_eq!(
        signed(&store, &NODE).sender,
        Some(Principal::Account(machine))
    );
}

#[test]
fn a_node_key_whose_account_halo_stopped_says_until_which_height_it_acted() {
    use super::revoke::acting;
    let store = memory();
    let halo = as_halo(&store);
    let halo_at = |height| Env {
        height,
        ..halo.clone()
    };
    let machine = told(&store, &halo_at(3), &NODE, true).unwrap();
    assert_eq!(acting(&store, machine, &NODE), Acting::Now);
    told(&store, &halo_at(7), &NODE, false).unwrap();
    assert_eq!(acting(&store, machine, &NODE), Acting::Until(7));
    told(&store, &halo_at(8), &NODE, false).unwrap();
    assert_eq!(
        acting(&store, machine, &NODE),
        Acting::Until(7),
        "stopped once, however often halo says so"
    );
    told(&store, &halo_at(9), &NODE, true).unwrap();
    assert_eq!(acting(&store, machine, &NODE), Acting::Now);
}

#[test]
fn a_key_that_holds_an_account_keeps_it_and_one_that_held_one_or_only_reads_is_refused() {
    let store = memory();
    let halo = as_halo(&store);
    let person = create(&store, &NODE, "Nadia");
    assert_eq!(told(&store, &halo, &NODE, true), None);
    assert_eq!(told(&store, &halo, &NODE, false), None);
    assert_eq!(
        signed(&store, &NODE).sender,
        Some(Principal::Account(person))
    );
    let alice = create(&store, ALICE, "Alice");
    let agent = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, agent, &OTHER_NODE).unwrap();
    assert_eq!(told(&store, &halo, &OTHER_NODE, false), None);
    assert_eq!(
        signed(&store, &OTHER_NODE).sender,
        Some(Principal::Account(agent))
    );
    add_agent_key(&store, ALICE, agent, &REMOVED).unwrap();
    let removal = Op::RemoveKey {
        account: agent,
        key: REMOVED.to_vec(),
    };
    run(&store, &signed(&store, ALICE), removal).unwrap();
    let held_before = refused_an_account(&store, &halo, &REMOVED);
    assert_eq!(held_before.code, code::WRONG_STATE);
    assert_eq!(told(&store, &halo, &REMOVED, false), None);
    assert_eq!(signed(&store, &REMOVED).sender, None);
    let reader = Op::AddReaderKey {
        account: alice,
        scheme: Scheme::Ed25519,
        key: READER.to_vec(),
        label: None,
    };
    run(&store, &signed(&store, ALICE), reader).unwrap();
    assert!(
        told(&store, &halo, &READER, true).is_some(),
        "a stranger's word kept a node from its account"
    );
    let no_node_key = refused_an_account(&store, &halo, &NOT_ED25519);
    assert_eq!(no_node_key.code, code::INVALID_INPUT);
    assert_eq!(told(&store, &halo, &FRESH, false), None);
    assert_eq!(signed(&store, &FRESH).sender, None);
}

#[test]
fn a_node_account_revoked_never_comes_back() {
    let store = memory();
    let halo = as_halo(&store);
    let machine = told(&store, &halo, &NODE, true).unwrap();
    run(&store, &halo, Op::Revoke { account: machine }).unwrap();
    let revoked = refused_an_account(&store, &halo, &NODE);
    assert_eq!(revoked.code, code::WRONG_STATE);
    assert_eq!(signed(&store, &NODE).sender, None);
}

#[test]
fn only_the_halo_role_acting_as_itself_gives_a_node_key_its_account() {
    let store = memory();
    let halo = account_of(&store, HALO);
    let chat = account_of(&store, "chat");
    let alice = create(&store, ALICE, "Alice");
    let strangers = [
        signed(&store, ALICE),
        env(Origin::Program(HALO.into()), None, 100),
        env(
            Origin::Program(HALO.into()),
            Some(Principal::Account(alice)),
            100,
        ),
        env(
            Origin::Program("chat".into()),
            Some(Principal::Account(chat)),
            100,
        ),
        env(
            Origin::Program("chat".into()),
            Some(Principal::Account(halo)),
            100,
        ),
    ];
    for stranger in strangers {
        let op = Op::NodeAccount {
            key: NODE.to_vec(),
            active: true,
        };
        assert_eq!(refused(&store, &stranger, op).code, code::UNAUTHORIZED);
    }
    assert_eq!(signed(&store, &NODE).sender, None);
}

fn node_invited(key: &[u8], name: &str, proof: Vec<u8>) -> Op {
    Op::NodeInvited {
        key: key.to_vec(),
        name: name.into(),
        invite: INVITE.to_vec(),
        proof,
    }
}

fn invites(store: &MockHost, maker: &[u8], op: Op) -> ComputerInvite {
    leads_by(store, vec![relay()], &["stated-frames"]);
    answered(store, maker, op)
}

fn answered(store: &MockHost, maker: &[u8], op: Op) -> ComputerInvite {
    Identity::execute(&store.exec(signed(store, maker)), op).unwrap();
    abi::decode(&store.take_output()).unwrap()
}

fn invites_a_node(store: &MockHost, maker: &[u8]) {
    invites(store, maker, for_a_computer_of(None));
}

fn for_a_computer_of(owner: Option<u64>) -> Op {
    Op::InviteNode {
        key: Some(INVITE.to_vec()),
        owner,
    }
}

fn whose_computer(store: &MockHost) -> Option<(u64, bool)> {
    brings_in(store, &INVITE)
}

fn brings_in(store: &MockHost, invite: &[u8]) -> Option<(u64, bool)> {
    let asked = Query::NodeInvite {
        key: invite.to_vec(),
    };
    match query(store, asked) {
        Reply::NodeInvite(made) => made.map(|made| {
            let made = made.read().expect("a node invite reads");
            (made.owner, made.asks)
        }),
        other => panic!("NodeInvite answers whose computer it is, not {other:?}"),
    }
}

fn made_by(store: &MockHost, maker: &[u8], owner: Option<u64>) -> Option<(u64, bool)> {
    invites(store, maker, for_a_computer_of(owner));
    let made = whose_computer(store);
    let withdraw = Op::WithdrawInvite {
        key: INVITE.to_vec(),
    };
    run(store, &signed(store, maker), withdraw).unwrap();
    assert_eq!(whose_computer(store), None);
    made
}

fn invite_stands(store: &MockHost) -> Option<u64> {
    let asked = Query::Invite {
        key: INVITE.to_vec(),
    };
    match query(store, asked) {
        Reply::Number(maker) => maker,
        other => panic!("Invite answers its maker, not {other:?}"),
    }
}

#[test]
fn a_computers_invite_gives_the_node_that_proves_it_a_named_account_and_is_used_up() {
    let store = memory();
    let halo = as_halo(&store);
    let alice = create(&store, ALICE, "Alice");
    invites_a_node(&store, ALICE);
    assert_eq!(invite_stands(&store), Some(alice));
    let burnt = node_invited(&OTHER_NODE, "shed", used_by(&NODE));
    assert_eq!(refused(&store, &halo, burnt).code, code::UNAUTHORIZED);
    let nameless = node_invited(&NODE, " ", used_by(&NODE));
    assert_eq!(refused(&store, &halo, nameless).code, code::INVALID_INPUT);
    let shed = node_invited(&NODE, "shed", used_by(&NODE));
    run(&store, &halo, shed).unwrap();
    let Some(Principal::Account(machine)) = signed(&store, &NODE).sender else {
        panic!("the invited node's key acts as an account");
    };
    let account = get(&store, machine);
    assert_eq!(account.card.name, "shed");
    let Control::Program { manager, .. } = account.control else {
        panic!("a node's account is a program account");
    };
    assert_eq!(manager, account_of(&store, HALO));
    assert_eq!(invite_stands(&store), None);
    let again = node_invited(&OTHER_NODE, "loft", used_by(&OTHER_NODE));
    assert_eq!(refused(&store, &halo, again).code, code::NOT_FOUND);
}

#[test]
fn an_invite_names_the_account_a_node_has_already_and_leaves_a_persons_as_it_is() {
    let store = memory();
    let halo = as_halo(&store);
    create(&store, ALICE, "Alice");
    let nadia = create(&store, &OTHER_NODE, "Nadia");
    let machine = told(&store, &halo, &NODE, true).unwrap();
    invites_a_node(&store, ALICE);
    run(&store, &halo, node_invited(&NODE, "shed", used_by(&NODE))).unwrap();
    assert_eq!(get(&store, machine).card.name, "shed");
    invites_a_node(&store, ALICE);
    let hers = node_invited(&OTHER_NODE, "loft", used_by(&OTHER_NODE));
    run(&store, &halo, hers).unwrap();
    assert_eq!(get(&store, nadia).card.name, "Nadia");
}

#[test]
fn a_computers_invite_lets_no_person_in_and_a_persons_adds_no_computer() {
    let store = memory();
    let halo = as_halo(&store);
    let alice = create(&store, ALICE, "Alice");
    let come_in = || Op::CreateInvited {
        name: "Bob".into(),
        scheme: Scheme::Ed25519,
        invite: INVITE.to_vec(),
        proof: used_by(BOB),
    };
    invites_a_node(&store, ALICE);
    let refusal = refused(&store, &signed(&store, BOB), come_in());
    assert_eq!(refusal.code, code::WRONG_STATE);
    assert_eq!(invite_stands(&store), Some(alice));
    let withdraw = Op::WithdrawInvite {
        key: INVITE.to_vec(),
    };
    run(&store, &signed(&store, ALICE), withdraw).unwrap();
    let invite = Op::Invite {
        key: INVITE.to_vec(),
    };
    run(&store, &signed(&store, ALICE), invite).unwrap();
    let computer = node_invited(&NODE, "shed", used_by(&NODE));
    assert_eq!(refused(&store, &halo, computer).code, code::WRONG_STATE);
    run(&store, &signed(&store, BOB), come_in()).unwrap();
}

#[test]
fn only_the_halo_role_uses_a_computers_invite() {
    let store = memory();
    create(&store, ALICE, "Alice");
    invites_a_node(&store, ALICE);
    for stranger in [signed(&store, ALICE), signed(&store, &NODE)] {
        let itself = node_invited(&NODE, "shed", used_by(&NODE));
        assert_eq!(refused(&store, &stranger, itself).code, code::UNAUTHORIZED);
    }
    assert!(invite_stands(&store).is_some());
}

#[test]
fn a_persons_own_line_makes_the_computer_theirs_and_any_other_asks_whoever_it_is_for() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let scout = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, scout, &FRESH).unwrap();
    let pup = create_agent(&store, &FRESH, "Pup");
    run(&store, &signed(&store, &FRESH), agent_key(pup, &READER, 0)).unwrap();
    let theirs_at_once = |owner| Some((owner, false));
    let asks = |owner| Some((owner, true));
    assert_eq!(made_by(&store, ALICE, None), theirs_at_once(alice));
    assert_eq!(made_by(&store, ALICE, Some(alice)), theirs_at_once(alice));
    assert_eq!(made_by(&store, ALICE, Some(bob)), asks(bob));
    assert_eq!(made_by(&store, &FRESH, None), asks(alice));
    assert_eq!(made_by(&store, &FRESH, Some(alice)), asks(alice));
    assert_eq!(made_by(&store, &READER, None), asks(alice));
    let nobodys = refused(
        &store,
        &signed(&store, ALICE),
        for_a_computer_of(Some(9_999)),
    );
    assert_eq!(nobodys.code, code::NOT_FOUND);
    assert_eq!(whose_computer(&store), None);
    let lets_a_person_in = Op::Invite {
        key: INVITE.to_vec(),
    };
    run(&store, &signed(&store, ALICE), lets_a_person_in).unwrap();
    assert_eq!(whose_computer(&store), None);
}

fn relay() -> Coordinator {
    Coordinator {
        key: REMOVED.to_vec(),
        at: "relay.example:9100".into(),
    }
}

fn founding() -> Founding {
    Founding {
        genesis: [7; 32],
        epoch_length: 64,
        version: 21,
    }
}

/// A network whose one validator is at the web and declares `speaks`, and which names `coordinators`.
fn leads_by(store: &MockHost, coordinators: Vec<Coordinator>, speaks: &'static [&'static str]) {
    use halo_contract as halo;
    use valset_contract as validators;
    let seated = move |_: Env, asked: &[u8]| match abi::decode(asked).unwrap() {
        validators::Query::Validators => {
            let seated = vec![OTHER_NODE.to_vec(), SEATED_THIS_EPOCH.to_vec()];
            Ok(abi::encode(&validators::Reply::Validators(seated)))
        }
        validators::Query::EpochValidators => {
            let signing = vec![OTHER_NODE.to_vec()];
            Ok(abi::encode(&validators::Reply::EpochValidators(signing)))
        }
        validators::Query::Membership { key } => {
            let address = (key == OTHER_NODE).then(|| AT_THE_WEB.to_owned());
            let seated = validators::Membership {
                key,
                address,
                halo: String::new(),
                role: validators::Role::Validator,
            };
            Ok(abi::encode(&validators::Reply::Membership(Some(seated))))
        }
        validators::Query::Speaks { .. } => {
            let speaks = speaks.iter().map(|&name| name.to_owned()).collect();
            Ok(abi::encode(&validators::Reply::Speaks(speaks)))
        }
        validators::Query::ProtocolStart => {
            let start = validators::protocol::Start::Created(founding());
            Ok(abi::encode(&validators::Reply::ProtocolStart(Some(start))))
        }
        other => panic!("a line names the validators, and asks no {other:?}"),
    };
    let listed = move |_: Env, asked: &[u8]| match abi::decode(asked).unwrap() {
        halo::Query::Coordinators => {
            let listed = halo::Coordinators {
                sequence: 1,
                list: coordinators.clone(),
            };
            Ok(abi::encode(&halo::Reply::Coordinators(listed)))
        }
        other => panic!("a line names the coordinators, and asks no {other:?}"),
    };
    let mut state = store.borrow_mut();
    let role = MockHost::role;
    state
        .siblings
        .insert(role(abi::role::VALIDATORS), Box::new(seated));
    state
        .siblings
        .insert(role(abi::role::HALO), Box::new(listed));
}

fn runs(script: &str) -> String {
    let through = format!("{}@{AT_THE_WEB}", abi::hex(&OTHER_NODE));
    format!("curl -fsSL {script} | sh -s -- '--through={through}'")
}

fn where_the_profile_names(store: &MockHost, site: Option<&'static str>) -> Env {
    use profile_trait::{Op as Asks, PUBLISHER, Query as Asked, Reply as Answer, Value};
    let profile = move |_: Env, asked: &[u8]| {
        let Some(Asked::Entries { names }) = Called::opened::<Asks, Asked>(asked) else {
            panic!("identity asks the profile only its entries");
        };
        assert_eq!(names, [PUBLISHER]);
        let named = site.map(|site| Value::Text(site.into()));
        Ok(abi::encode(&Answer::Entries(vec![named])))
    };
    let mut state = store.borrow_mut();
    state.siblings.insert(PROFILE.into(), Box::new(profile));
    drop(state);
    Env {
        roles: MockHost::roles_with(profile_trait::NAME, PROFILE),
        ..signed(store, ALICE)
    }
}

fn made_here(store: &MockHost, maker: &[u8], owner: Option<u64>) -> ComputerInvite {
    invites(store, maker, Op::InviteNode { key: None, owner })
}

#[test]
fn whoever_sends_one_op_is_answered_the_whole_line_and_its_computer_asks_its_owner() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let scout = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, scout, &FRESH).unwrap();
    let first = made_here(&store, &FRESH, None);
    let line = first.line.expect("the network writes the line it made");
    let join = runs("https://ducktape.industries/join");
    assert_eq!(first.join, join);
    assert!(line.starts_with(&format!("{join} 'duck://#")), "{line}");
    assert!(line.ends_with('\''), "{line}");
    assert_eq!(brings_in(&store, &first.key), Some((alice, true)));
    let second = made_here(&store, &FRESH, None);
    assert_ne!(second.key, first.key);
    assert_ne!(second.line, Some(line));
    let by_her_secret = invites(&store, ALICE, for_a_computer_of(None));
    assert_eq!(by_her_secret.join, join, "every line leads there alike");
    let her_own = made_here(&store, ALICE, None);
    assert_eq!(
        brings_in(&store, &her_own.key),
        Some((alice, true)),
        "everyone reads the secret the network made"
    );
    let withdraw = Op::WithdrawInvite {
        key: first.key.clone(),
    };
    run(&store, &signed(&store, &FRESH), withdraw).unwrap();
    assert_eq!(brings_in(&store, &first.key), None);
}

#[test]
fn every_line_runs_the_script_of_whoever_the_network_says_people_get_ducktape_from() {
    let store = memory();
    create(&store, ALICE, "Alice");
    leads_by(&store, vec![relay()], &["stated-frames"]);
    let made = |env: Env, key: Option<Vec<u8>>| {
        let op = Op::InviteNode { key, owner: None };
        store.attempt(|| Identity::execute(&store.exec(env), op))?;
        let made: ComputerInvite = abi::decode(&store.take_output()).unwrap();
        Ok::<_, ::program::Error>(made)
    };
    let here = Some("https://ducktape.example.org");
    let whole = made(where_the_profile_names(&store, here), None).unwrap();
    let join = runs("https://ducktape.example.org/join");
    assert_eq!(whole.join, join);
    let line = whole.line.expect("the network writes the line it made");
    assert!(line.starts_with(&format!("{join} 'duck://#")), "{line}");
    let hers = made(where_the_profile_names(&store, here), Some(INVITE.to_vec()));
    assert_eq!(hers.unwrap().join, join, "a device writes the rest itself");

    let unnamed = made(where_the_profile_names(&store, None), None).unwrap();
    assert_eq!(unnamed.join, runs("https://ducktape.industries/join"));

    let runs_more = Some("https://ducktape.example.org;id");
    let refused = made(where_the_profile_names(&store, runs_more), None).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
}

#[test]
fn a_line_holds_the_networks_own_link_once_a_validator_says_that_it_finds_the_network() {
    let store = memory();
    create(&store, ALICE, "Alice");
    leads_by(&store, vec![relay()], &[FOUND_BY_LINK, "stated-frames"]);
    let her_line = Op::InviteNode {
        key: None,
        owner: None,
    };
    let made = answered(&store, ALICE, her_line);
    let line = made.line.expect("the network writes the line it made");
    let text = line.strip_prefix(&format!("{} '", made.join)).unwrap();
    let link = NetworkLink::read(text.strip_suffix('\'').unwrap()).unwrap();
    let chain = String::from_utf8(signed(&store, ALICE).chain_id).unwrap();
    let Founding {
        genesis,
        epoch_length,
        ..
    } = founding();
    assert_eq!(Some(link.network), ChainId::of(&chain, &genesis));
    let brings = link.brings.unwrap();
    let Lets::Invited(secret) = brings.lets else {
        panic!("a line lets in whoever holds its secret");
    };
    let key = ed25519_dalek::SigningKey::from_bytes(&secret).verifying_key();
    assert_eq!(key.to_bytes().to_vec(), made.key);
    assert_eq!(brings.genesis, genesis);
    let signing = light::Trust {
        network: chain,
        epoch_length,
        epoch: 9,
        validators: vec![OTHER_NODE.to_vec()],
    };
    assert_eq!(brings.set, signing.set());
    assert_eq!(brings.introducers, [relay()]);
}

#[test]
fn a_network_that_names_no_coordinator_is_written_no_line() {
    let store = memory();
    create(&store, ALICE, "Alice");
    leads_by(&store, Vec::new(), &[FOUND_BY_LINK]);
    let to_nowhere = Op::InviteNode {
        key: None,
        owner: None,
    };
    let refusal = refused(&store, &signed(&store, ALICE), to_nowhere);
    assert_eq!(refusal.code, code::WRONG_STATE);
    assert!(refusal.message.contains("no coordinator"), "{refusal:?}");
}

#[test]
fn an_agent_with_no_person_above_it_names_whose_computer_it_invites() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let scout = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, scout, &FRESH).unwrap();
    let its_own = Op::SetManager {
        account: scout,
        manager: scout,
    };
    run(&store, &signed(&store, ALICE), its_own).unwrap();
    let nobodys = refused(&store, &signed(&store, &FRESH), for_a_computer_of(None));
    assert_eq!(nobodys.code, code::INVALID_INPUT);
    assert_eq!(made_by(&store, &FRESH, Some(alice)), Some((alice, true)));
}

fn acts_for(store: &MockHost, account: u64, any_of: &[u64]) -> bool {
    let asked = Query::ActsFor {
        account,
        any_of: any_of.to_vec(),
    };
    match query(store, asked) {
        Reply::ActsFor(acts) => acts,
        other => panic!("ActsFor answers yes or no, not {other:?}"),
    }
}

#[test]
fn an_account_acts_for_itself_and_for_whoever_manages_it_however_many_managers_up() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let scout = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, scout, &FRESH).unwrap();
    let pup = create_agent(&store, &FRESH, "Pup");
    let acts_for = |account, any_of: &[u64]| acts_for(&store, account, any_of);
    for whom in [alice, scout, pup] {
        assert!(acts_for(pup, &[whom]));
        assert!(acts_for(pup, &[bob, whom]));
    }
    assert!(!acts_for(pup, &[bob]));
    assert!(!acts_for(pup, &[]));
    assert!(!acts_for(scout, &[pup, bob]));
    assert!(!acts_for(alice, &[scout]));
    assert!(!acts_for(9_999, &[alice]));
}

#[test]
fn an_account_acts_for_nobody_above_a_manager_that_does_not_act() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    super::operators::seat_owners(&store, bob);
    let scout = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, scout, &FRESH).unwrap();
    let pup = create_agent(&store, &FRESH, "Pup");
    for by in [ALICE, BOB].map(|key| signed(&store, key)) {
        run(&store, &by, Op::Suspend { account: scout }).unwrap();
        assert!(!acts_for(&store, pup, &[alice, scout]));
        run(&store, &by, Op::Resume { account: scout }).unwrap();
        assert!(acts_for(&store, pup, &[alice]));
    }
    let revoked = Op::Revoke { account: scout };
    run(&store, &signed(&store, ALICE), revoked).unwrap();
    assert!(!acts_for(&store, pup, &[alice, scout]));
    assert!(acts_for(&store, pup, &[pup]), "it acts on its own still");
}
