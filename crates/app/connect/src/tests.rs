//! connect on a MockChain with identity, access and awaits, a fake halo that places connect on one
//! node, a fake approvals that numbers each ask and marks each one settled, a probe that records who
//! acted on it, and a desk that answers when it likes (`calls`).
use ::program::{
    Error, ExecCtx, MockChain, MockHost, Origin, Program, ProgramId, QueryCtx, Scheme, code,
    invalid,
};
use abi::open::Open;
use approvals_trait::{Choice, Settled, ToSign};
use borsh::BorshDeserialize;
use halo_role::{Computer, Later, Lent, Placement, Share, Terms, Which, Working};
use identity::Control;
use programs_role::mock::Rostered;
use store::Item;

use crate::*;

mod calls;
mod two_writers;
mod whose;

const NODE: [u8; 32] = [7; 32];
const STRANGER: [u8; 32] = [8; 32];
const OTHER_DOOR: [u8; 32] = [9; 32];
const EDDY: &[u8] = b"eddy-key";
const ORTHORY: &[u8] = b"orthory-key";
const EDDYS_FACE: &[u8] = b"eddy-face-key";
const OWNERS: [([u8; 32], &[u8]); 2] = [(NODE, EDDY), (OTHER_DOOR, ORTHORY)];
const PROBE: &str = "probe";
const DESK: &str = "desk";
const REDIRECT: &str = "https://claude.ai/api/mcp/auth_callback";
const RESOURCE: &str = "https://pond.example.org/v1/lane/ducktape-industries/connect/mcp/http/mcp";
const CHALLENGE: &str = "DcCmVyM9vkjrwLt2pmcVWdlPtRh-zqDTyVJ8CIy_kBA";
const VERIFIER: &str = "dBjftJeZ4CVP-mJ0kVZ3E1HBSSCl6QRNz6PLzmIb8qE";
const CLIENT: &str =
    "dcr.BgAAAENsYXVkZQEAAAAnAAAAaHR0cHM6Ly9jbGF1ZGUuYWkvYXBpL21jcC9hdXRoX2NhbGxiYWNr";
const SECOND: (&str, &str) = (
    "Hk3Tz8vQe2LmNa0bYc5WdRj7XpUs1GfKo9IqE4tAyZw",
    "sbIq9Ba8AVgtcWhDXOYE5hC4sAm1V4D43ja_GpE03LM",
);
const THIRD: (&str, &str) = (
    "Rm2sVb8Qx4Lc7NzT0aWdKe5HfYu1PjGo3IiE9tByCqZ",
    "XH8YEPl_fqdxw-S9nJ4ahgK5iaEAma4rB_YI1KYjx24",
);
const CONFIRM: &str = "428913";

const WHYS: Item<Vec<String>> = Item::new("whys");
const SENDERS: Item<Vec<AccountNumber>> = Item::new("senders");

struct FakeHalo;

impl Program for FakeHalo {
    const NAME: &'static str = abi::role::HALO;
    type Op = halo_role::Op;
    type Query = halo_role::Query;
    type Reply = halo_role::Reply;

    fn execute(_: &ExecCtx, _: halo_role::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: halo_role::Query) -> Result<halo_role::Reply, Error> {
        use halo_role::{Query as Q, Reply as R};
        match query {
            Q::Lane { .. } => Ok(R::Lane(None)),
            Q::Slots {
                program,
                node: Some(node),
                ..
            } => {
                let placed = [NODE, OTHER_DOOR].iter().any(|door| node == door.to_vec());
                let slot = placed.then(|| slot(program, node));
                Ok(R::Slots {
                    slots: slot.into_iter().collect(),
                    next: None,
                })
            }
            Q::Computers {
                which: Which::Keys(keys),
                ..
            } => {
                let computers = keys.into_iter().map(|key| computer(ctx, key));
                Ok(R::Computers {
                    computers: computers.collect::<Result<_, _>>()?,
                    next: None,
                })
            }
            other => Err(invalid(format!("{other:?}"))),
        }
    }
}

fn computer(ctx: &QueryCtx, key: Vec<u8>) -> Result<Open<Computer>, Error> {
    let owner = OWNERS
        .iter()
        .find(|(door, _)| key == door.to_vec())
        .map(|(_, user)| owner_number(ctx, user))
        .transpose()?;
    let lent = Lent {
        share: Open::of(&Share::default()),
        most: None,
        anyone: Later(false),
    };
    Ok(Open::of(&Computer {
        key,
        owner,
        since: 0,
        beside: None,
        runs: None,
        lent: Open::of(&lent),
    }))
}

fn owner_number(ctx: &QueryCtx, key: &[u8]) -> Result<AccountNumber, Error> {
    let asked = identity::Query::OfKey { key: key.to_vec() };
    match ctx.query(identity::PROGRAM.to_owned(), &asked)? {
        identity::Reply::Number(Some(number)) => Ok(number),
        _ => Err(invalid("an owner's key holds an account")),
    }
}

fn slot(program: String, node: Vec<u8>) -> Open<Working> {
    let placement = Placement {
        id: 1,
        node,
        program,
        code: abi::BlobId::Sha256([0; 32]),
        grants: Vec::new(),
        folder: None,
        by: 0,
        since: 0,
    };
    let terms = Terms::default();
    Open::of(&Working { placement, terms })
}

struct FakeApprovals;

impl Program for FakeApprovals {
    const NAME: &'static str = approvals::PROGRAM;
    type Op = ();
    type Query = ();
    type Reply = Vec<String>;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(FakeApprovals: approvals_trait));

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<String>, Error> {
        Ok(WHYS.get(ctx)?.unwrap_or_default())
    }
}

impl approvals_trait::Approvals for FakeApprovals {
    fn ask(ctx: &ExecCtx, choice: Choice) -> Result<u64, Error> {
        let mut whys = WHYS.get(ctx)?.unwrap_or_default();
        whys.push(choice.why);
        WHYS.put(ctx, &whys);
        Ok(whys.len() as u64)
    }

    fn open(_: &QueryCtx, _: ProgramId, _: String) -> Result<Option<u64>, Error> {
        Ok(None)
    }

    fn settle(ctx: &ExecCtx, _: String, settled: Settled) -> Result<(), Error> {
        let mut whys = WHYS.get(ctx)?.unwrap_or_default();
        if let Some(last) = whys.last_mut() {
            let approved = matches!(settled, Settled::Approved { .. });
            *last = format!("settled {approved}");
        }
        WHYS.put(ctx, &whys);
        Ok(())
    }

    fn ask_to_sign(_: &ExecCtx, _: ToSign) -> Result<u64, Error> {
        Err(::program::invalid(
            "connect has nobody sign another program's op",
        ))
    }
}

struct Probe;

impl Program for Probe {
    const NAME: &'static str = PROBE;
    type Op = ();
    type Query = ();
    type Reply = Vec<AccountNumber>;

    fn execute(ctx: &ExecCtx, (): ()) -> Result<(), Error> {
        let mut senders = SENDERS.get(ctx)?.unwrap_or_default();
        senders.push(ctx.sender_account()?);
        SENDERS.put(ctx, &senders);
        ctx.set_return_data(b"probed".to_vec());
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<AccountNumber>, Error> {
        Ok(SENDERS.get(ctx)?.unwrap_or_default())
    }
}

fn chain() -> MockChain {
    let roles = MockHost::roles_with(abi::role::APPROVALS, approvals::PROGRAM);
    let mut chain = MockChain::founded(roles);
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<FakeHalo>(abi::role::HALO);
    chain.seat::<FakeApprovals>(approvals::PROGRAM);
    chain.seat::<Probe>(PROBE);
    chain.seat::<Rostered>(abi::role::PROGRAMS);
    calls::desk(&mut chain);
    chain.seat_awaiting::<Connect>(PROGRAM);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: PROGRAM.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    for (key, name) in [(EDDY, "Eddy"), (ORTHORY, "Orthory")] {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        chain
            .submit(Origin::Signed(key.to_vec()), identity::PROGRAM, &create)
            .unwrap();
    }
    chain.init(PROGRAM, &()).unwrap();
    chain
}

fn account_of(chain: &MockChain, key: &[u8]) -> AccountNumber {
    let asked = identity::Query::OfKey { key: key.to_vec() };
    let identity::Reply::Number(Some(number)) = chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!("the key holds an account")
    };
    number
}

fn hash(byte: u8) -> Vec<u8> {
    vec![byte; 32]
}

fn sent<T: BorshDeserialize>(chain: &MockChain, key: &[u8], op: &Op) -> Result<T, Error> {
    let output = chain.submit(Origin::Signed(key.to_vec()), PROGRAM, op)?;
    Ok(abi::decode(&output).unwrap())
}

fn done(chain: &MockChain, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, op)
}

fn asking(user: AccountNumber, agent: Agent, code: u8) -> Asking {
    Asking {
        client: Client::Registered { id: CLIENT.into() },
        redirect_uri: REDIRECT.into(),
        user,
        agent,
        challenge: CHALLENGE.into(),
        code: hash(code),
        confirm: CONFIRM.into(),
        resource: RESOURCE.into(),
    }
}

fn duet() -> Agent {
    Agent::New {
        name: "Duet".into(),
        bio: Some("Eddy's assistant from Claude".into()),
    }
}

fn signed_in(mut asking: Asking, (_, challenge): (&str, &str)) -> Asking {
    asking.challenge = challenge.into();
    asking
}

fn verified_by(mut issuing: Issuing, (verifier, _): (&str, &str)) -> Issuing {
    issuing.verifier = verifier.into();
    issuing
}

fn request(chain: &MockChain, asking: Asking) -> Result<u64, Error> {
    sent(chain, &NODE, &Op::Request(asking))
}

fn approve(chain: &MockChain, key: &[u8], id: u64) -> Result<AccountNumber, Error> {
    sent(chain, key, &Op::Approve { id })
}

fn decline(chain: &MockChain, key: &[u8], id: u64) -> Result<Vec<u8>, Error> {
    done(chain, key, &Op::Decline { id })
}

fn shown(chain: &MockChain, by: AccountNumber) -> Vec<Connection> {
    let page = PageRequest::default();
    match chain.query(PROGRAM, &Query::Connected { by, page }) {
        Ok(Reply::Connected(page)) => page.items.iter().filter_map(Open::read).collect(),
        _ => panic!("connect answers Connected with connections"),
    }
}

fn hand(chain: &MockChain, account: AccountNumber, manager: AccountNumber) {
    let hand = identity::Op::SetManager { account, manager };
    let eddy = Origin::Signed(EDDY.to_vec());
    chain.submit(eddy, identity::PROGRAM, &hand).unwrap();
}

fn issuing(request: u64, code: u8, access: u8, refresh: u8) -> Issuing {
    Issuing {
        request,
        code: hash(code),
        client: CLIENT.into(),
        redirect_uri: REDIRECT.into(),
        verifier: VERIFIER.into(),
        access: hash(access),
        refresh: hash(refresh),
    }
}

fn issue(chain: &MockChain, issuing: Issuing) -> Result<Vec<u8>, Error> {
    done(chain, &NODE, &Op::Issue(issuing))
}

fn send(chain: &MockChain, by: &[u8], token: u8) -> Result<Vec<u8>, Error> {
    let op = Op::Send {
        token: hash(token),
        resource: RESOURCE.into(),
        target: PROBE.into(),
        payload: abi::encode(&()),
        call: 1,
    };
    done(chain, by, &op)
}

fn reader(chain: &MockChain, by: &[u8], token: u8, key: &[u8]) -> Result<Vec<u8>, Error> {
    let op = Op::Reader {
        token: hash(token),
        resource: RESOURCE.into(),
        key: key.to_vec(),
    };
    done(chain, by, &op)
}

fn token_at(chain: &MockChain, by: &[u8], token: u8) -> Option<TokenView> {
    let asked = Query::Token { hash: hash(token) };
    let origin = Origin::Signed(by.to_vec());
    match chain.query_as(origin, PROGRAM, &asked).unwrap() {
        Reply::Token(view) => view,
        _ => panic!("connect answers Token with a token"),
    }
}

fn reads_as(chain: &MockChain, key: &[u8]) -> Option<AccountNumber> {
    let asked = identity::Query::ReadsAs { key: key.to_vec() };
    match chain.query(identity::PROGRAM, &asked).unwrap() {
        identity::Reply::Number(number) => number,
        _ => panic!("identity answers ReadsAs with a number"),
    }
}

fn connected(chain: &MockChain) -> (AccountNumber, AccountNumber) {
    let eddy = account_of(chain, EDDY);
    let id = request(chain, asking(eddy, duet(), 1)).unwrap();
    let agent = approve(chain, EDDY, id).unwrap();
    issue(chain, issuing(id, 1, 2, 3)).unwrap();
    (eddy, agent)
}

fn rows(chain: &MockChain) -> usize {
    let kept: [&[u8]; 8] = [b"c/", b"r/", b"b/", b"t/", b"i/", b"u/", b"s/", b"o/"];
    let ours = |key: &&Vec<u8>| kept.iter().any(|table| key.starts_with(table));
    let state = chain.host(PROGRAM).borrow();
    state.state.keys().filter(ours).count()
}

fn refused<T>(outcome: Result<T, Error>) -> String {
    match outcome {
        Ok(_) => panic!("it was refused"),
        Err(error) => error.code.to_string(),
    }
}

#[test]
fn an_approved_connection_acts_as_its_own_agent_account() {
    let chain = chain();
    let (eddy, agent) = connected(&chain);
    assert_eq!(send(&chain, &NODE, 2).unwrap(), b"probed");
    let senders: Vec<AccountNumber> = chain.query(PROBE, &()).unwrap();
    assert_eq!(senders, vec![agent]);
    let asked = identity::Query::Get { number: agent };
    let identity::Reply::Account(Some(found)) = chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!("the agent account exists")
    };
    let Control::Program {
        manager,
        script: Some(script),
        ..
    } = found.control
    else {
        panic!("the agent is a program account with a script")
    };
    assert_eq!((manager, script.calls.as_str()), (eddy, PROGRAM));
    let view = token_at(&chain, &NODE, 2).expect("the access token is live");
    assert_eq!(view.account, agent);
    assert_eq!(token_at(&chain, &OTHER_DOOR, 2), None);
    assert_eq!(token_at(&chain, &[], 2), None);
    assert_eq!(token_at(&chain, &NODE, 3), None);
}

#[test]
fn the_card_names_the_verified_host_and_the_confirm_code() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    request(&chain, asking(eddy, duet(), 1)).unwrap();
    let whys: Vec<String> = chain.query(approvals::PROGRAM, &()).unwrap();
    assert!(whys[0].contains("Claude at claude.ai"));
    assert!(whys[0].contains("428913"));
    let Reply::Request(Some(row)) = chain.query(PROGRAM, &Query::Request { id: 1 }).unwrap() else {
        panic!("the request is kept")
    };
    assert_eq!((row.host.as_str(), row.approval), ("claude.ai", 1));
    assert_eq!(row.door, NODE.to_vec());
}

fn cards(chain: &MockChain) -> Vec<String> {
    chain.query(approvals::PROGRAM, &()).unwrap()
}

#[test]
fn a_page_opened_again_and_approved_again_connects_one_account() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let first = request(&chain, asking(eddy, duet(), 1)).unwrap();
    let agent = approve(&chain, EDDY, first).unwrap();
    let second = request(&chain, asking(eddy, duet(), 6)).unwrap();
    assert_ne!(first, second);
    assert!(cards(&chain)[1].contains("or the one of that name you have by then"));
    assert_eq!(approve(&chain, EDDY, second).unwrap(), agent);
}

fn waits_at(chain: &MockChain, door: &[u8]) -> Option<u64> {
    let door = door.to_vec();
    match chain.query(PROGRAM, &Query::Waits { door }).unwrap() {
        Reply::Waits(id) => id,
        other => panic!("connect answers Waits with a request, not {other:?}"),
    }
}

#[test]
fn a_door_anyone_can_ask_at_keeps_one_request_and_one_card_until_its_person_answers() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    assert_eq!(waits_at(&chain, &NODE), None);
    let first = request(&chain, asking(eddy, duet(), 1)).unwrap();
    assert_eq!(waits_at(&chain, &NODE), Some(first));
    let kept = (rows(&chain), cards(&chain));
    for code in 2..40 {
        let another = request(&chain, asking(eddy, duet(), code));
        assert_eq!(refused(another), code::WRONG_STATE);
    }
    assert_eq!((rows(&chain), cards(&chain)), kept);
    assert_eq!(waits_at(&chain, &OTHER_DOOR), None);
    let orthory = account_of(&chain, ORTHORY);
    let elsewhere = Op::Request(asking(orthory, duet(), 50));
    let elsewhere: u64 = sent(&chain, &OTHER_DOOR, &elsewhere).unwrap();
    assert_eq!(waits_at(&chain, &OTHER_DOOR), Some(elsewhere));

    decline(&chain, EDDY, first).unwrap();
    assert_eq!(waits_at(&chain, &NODE), None);
    let second = request(&chain, asking(eddy, duet(), 2)).unwrap();
    approve(&chain, EDDY, second).unwrap();
    assert_eq!(waits_at(&chain, &NODE), None);
    request(&chain, asking(eddy, duet(), 3)).unwrap();
}

fn held_at(chain: &MockChain, by: &[u8], token: u8) -> bool {
    let asked = Query::Holds { token: hash(token) };
    let origin = Origin::Signed(by.to_vec());
    match chain.query_as(origin, PROGRAM, &asked).unwrap() {
        Reply::Holds(held) => held,
        other => panic!("connect answers Holds with yes or no, not {other:?}"),
    }
}

#[test]
fn a_door_knows_each_token_it_gave_and_no_other_door_learns_of_it() {
    let chain = chain();
    connected(&chain);
    assert_eq!(
        [2, 3, 4].map(|token| held_at(&chain, &NODE, token)),
        [true, true, false]
    );
    assert_eq!(
        [2, 3].map(|token| held_at(&chain, &OTHER_DOOR, token)),
        [false; 2]
    );
    done(&chain, &NODE, &Op::Revoke { token: hash(3) }).unwrap();
    assert_eq!(
        [2, 3].map(|token| held_at(&chain, &NODE, token)),
        [false; 2]
    );
}

fn made(chain: &MockChain, by: &[u8], name: &str) -> AccountNumber {
    let send = |op: &identity::Op| {
        let origin = Origin::Signed(by.to_vec());
        (chain.submit(origin, identity::PROGRAM, op)).unwrap()
    };
    let create = identity::Op::CreateAgent { name: name.into() };
    let account = abi::decode(&send(&create)).unwrap();
    send(&identity::Op::SetScript {
        account,
        script: Some(identity::Script {
            calls: PROGRAM.into(),
            config: String::new(),
        }),
    });
    account
}

#[test]
fn a_name_several_accounts_share_names_none_until_the_person_chose_one() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let accounts = [made(&chain, EDDY, "Duet"), made(&chain, EDDY, "Duet")];
    let unchosen = request(&chain, asking(eddy, duet(), 1)).unwrap();
    assert_eq!(refused(approve(&chain, EDDY, unchosen)), code::WRONG_STATE);
    decline(&chain, EDDY, unchosen).unwrap();
    let account = accounts[1];
    let chosen = asking(eddy, Agent::Existing { account }, 6);
    let chosen = request(&chain, chosen).unwrap();
    assert!(cards(&chain)[1].contains(&format!("your agent account Duet #{account} again")));
    assert_eq!(approve(&chain, EDDY, chosen).unwrap(), account);
}

#[test]
fn a_redirect_uri_the_client_did_not_register_is_refused() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let mut astray = asking(eddy, duet(), 1);
    astray.redirect_uri = "https://claude.ai.example.net/callback".into();
    assert_eq!(refused(request(&chain, astray)), code::INVALID_INPUT);
}

#[test]
fn only_a_node_that_places_connect_asks_or_acts() {
    let chain = chain();
    let op = Op::Request(asking(account_of(&chain, EDDY), duet(), 1));
    assert_eq!(refused(done(&chain, &STRANGER, &op)), code::UNAUTHORIZED);
    connected(&chain);
    assert_eq!(refused(send(&chain, &STRANGER, 2)), code::UNAUTHORIZED);
    assert_eq!(refused(send(&chain, EDDY, 2)), code::UNAUTHORIZED);
}

#[test]
fn only_the_requests_user_approves_it() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let id = request(&chain, asking(eddy, duet(), 1)).unwrap();
    assert_eq!(refused(approve(&chain, ORTHORY, id)), code::UNAUTHORIZED);
    approve(&chain, EDDY, id).unwrap();
}

#[test]
fn a_declined_request_goes_and_its_sign_in_may_ask_again() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let before = rows(&chain);
    let id = request(&chain, asking(eddy, duet(), 1)).unwrap();
    assert_eq!(refused(decline(&chain, ORTHORY, id)), code::UNAUTHORIZED);
    decline(&chain, EDDY, id).unwrap();
    let whys: Vec<String> = chain.query(approvals::PROGRAM, &()).unwrap();
    assert_eq!(whys, ["settled false"]);
    assert_eq!(rows(&chain), before);
    assert_eq!(refused(approve(&chain, EDDY, id)), code::NOT_FOUND);
    assert!(request(&chain, asking(eddy, duet(), 1)).unwrap() > id);
}

#[test]
fn a_connection_ended_leaves_no_row_of_its_requests_or_tokens() {
    let chain = chain();
    let before = rows(&chain);
    let (eddy, agent) = connected(&chain);
    let refresh = Op::Refresh {
        refresh: hash(3),
        client: CLIENT.into(),
        access: hash(4),
        new_refresh: hash(5),
    };
    done(&chain, &NODE, &refresh).unwrap();
    let again = asking(eddy, Agent::Existing { account: agent }, 6);
    let untraded = request(&chain, signed_in(again, SECOND)).unwrap();
    approve(&chain, EDDY, untraded).unwrap();
    done(&chain, EDDY, &Op::Disconnect { account: agent }).unwrap();
    assert_eq!(rows(&chain), before);
}

#[test]
fn a_page_sent_twice_answers_the_request_it_made_until_that_is_approved() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let resent = || request(&chain, asking(eddy, duet(), 1));
    let id = resent().unwrap();
    assert_eq!(resent().unwrap(), id);
    let whys: Vec<String> = chain.query(approvals::PROGRAM, &()).unwrap();
    assert_eq!(whys.len(), 1);
    let agent = approve(&chain, EDDY, id).unwrap();
    assert_eq!(refused(resent()), code::WRONG_STATE);
    issue(&chain, issuing(id, 1, 2, 3)).unwrap();
    assert!(resent().unwrap() > id);
    assert_eq!(send(&chain, &NODE, 2).unwrap(), b"probed");
    let senders: Vec<AccountNumber> = chain.query(PROBE, &()).unwrap();
    assert_eq!(senders, vec![agent]);
}

#[test]
fn a_code_held_by_a_waiting_request_carries_no_other_asking() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let id = request(&chain, asking(eddy, duet(), 1)).unwrap();
    let mut changed = asking(eddy, duet(), 1);
    changed.confirm = "268875".into();
    assert_eq!(refused(request(&chain, changed)), code::ALREADY_EXISTS);
    approve(&chain, EDDY, id).unwrap();
}

#[test]
fn a_stranger_who_repeats_a_sign_in_changes_nothing_of_the_request_that_waits() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let id = request(&chain, asking(eddy, duet(), 1)).unwrap();
    let row = |id: u64| match chain.query(PROGRAM, &Query::Request { id }).unwrap() {
        Reply::Request(Some(row)) => row,
        other => panic!("the request is kept, not {other:?}"),
    };
    let waiting = row(id);
    let taking = Agent::New {
        name: "Duet".into(),
        bio: Some("someone else's".into()),
    };
    let mut theirs = asking(eddy, taking, 6);
    theirs.confirm = "268875".into();
    assert_eq!(refused(request(&chain, theirs)), code::WRONG_STATE);
    assert_eq!(row(id), waiting);
    let whys = cards(&chain);
    assert_eq!(whys.len(), 1);
    assert!(whys[0].contains("428913"));
    approve(&chain, EDDY, id).unwrap();
    assert_eq!(
        refused(issue(&chain, issuing(id, 6, 2, 3))),
        code::UNAUTHORIZED
    );
    issue(&chain, issuing(id, 1, 2, 3)).unwrap();
}

#[test]
fn a_loopback_redirect_matches_on_any_port_and_no_other_address_does() {
    let registered: Vec<String> = [
        "http://127.0.0.1/callback",
        "http://localhost:3118/callback",
        "https://claude.ai/callback",
    ]
    .map(str::to_owned)
    .to_vec();
    for taken in [
        "http://127.0.0.1/callback",
        "http://127.0.0.1:53682/callback",
        "http://localhost:49152/callback",
        "https://claude.ai/callback",
    ] {
        assert!(redirects(&registered, taken), "{taken}");
    }
    for astray in [
        "http://127.0.0.1:53682/elsewhere",
        "http://127.0.0.1:53682@example.net/callback",
        "http://127.0.0.1@example.net/callback",
        "http://127.0.0.1.example.net/callback",
        "http://localhost.example.net:3118/callback",
        "http://[::1]:53682/callback",
        "https://127.0.0.1:53682/callback",
        "https://claude.ai:8443/callback",
    ] {
        assert!(!redirects(&registered, astray), "{astray}");
    }
}

#[test]
fn a_person_reads_what_acts_for_them_now_and_nothing_that_no_longer_does() {
    let chain = chain();
    let (eddy, agent) = connected(&chain);
    let claude = Product {
        name: "Claude".into(),
        host: "claude.ai".into(),
    };
    let duet = vec![Connection {
        account: agent,
        name: "Duet".into(),
        products: vec![Open::from(claude)],
    }];
    assert_eq!(shown(&chain, eddy), duet);
    let again = asking(eddy, Agent::Existing { account: agent }, 6);
    let id = request(&chain, signed_in(again, SECOND)).unwrap();
    assert_eq!(shown(&chain, eddy), duet);
    approve(&chain, EDDY, id).unwrap();
    issue(&chain, verified_by(issuing(id, 6, 7, 8), SECOND)).unwrap();
    assert_eq!(shown(&chain, eddy), duet);
    let renew = Op::Refresh {
        refresh: hash(3),
        client: CLIENT.into(),
        access: hash(4),
        new_refresh: hash(5),
    };
    done(&chain, &NODE, &renew).unwrap();
    done(&chain, &NODE, &Op::Revoke { token: hash(8) }).unwrap();
    assert_eq!(shown(&chain, eddy), duet);
    done(&chain, &NODE, &Op::Revoke { token: hash(4) }).unwrap();
    assert_eq!(shown(&chain, eddy), []);
}

#[test]
fn a_page_holds_as_many_connections_as_asked_for_whatever_accounts_without_one_lie_between() {
    let chain = chain();
    let (eddy, duet) = connected(&chain);
    made(&chain, EDDY, "Alone");
    made(&chain, EDDY, "Apart");
    let solo = Agent::New {
        name: "Solo".into(),
        bio: None,
    };
    let id = request(&chain, signed_in(asking(eddy, solo, 6), SECOND)).unwrap();
    let solo = approve(&chain, EDDY, id).unwrap();
    issue(&chain, verified_by(issuing(id, 6, 7, 8), SECOND)).unwrap();
    let page = |by, after, limit| {
        let page = PageRequest::resume(after, limit);
        let Ok(Reply::Connected(page)) = chain.query(PROGRAM, &Query::Connected { by, page })
        else {
            panic!("connect answers Connected with connections")
        };
        let shown: Vec<Connection> = page.items.iter().filter_map(Open::read).collect();
        let accounts: Vec<AccountNumber> = shown.iter().map(|shown| shown.account).collect();
        (accounts, page.next)
    };
    assert_eq!(page(eddy, None, 2).0, [duet, solo]);
    let (first, more) = page(eddy, None, 1);
    assert_eq!(first, [duet]);
    assert_eq!(page(eddy, more, 1).0, [solo]);
    let nobody = account_of(&chain, ORTHORY);
    assert_eq!(page(nobody, None, 1), (Vec::new(), None));
}

#[test]
fn a_connection_shows_no_more_once_disconnected_or_handed_to_someone_else() {
    let chain = chain();
    let (eddy, agent) = connected(&chain);
    done(&chain, EDDY, &Op::Disconnect { account: agent }).unwrap();
    assert_eq!(shown(&chain, eddy), []);
    let again = asking(eddy, Agent::Existing { account: agent }, 6);
    let id = request(&chain, signed_in(again, SECOND)).unwrap();
    approve(&chain, EDDY, id).unwrap();
    issue(&chain, verified_by(issuing(id, 6, 7, 8), SECOND)).unwrap();
    assert_eq!(shown(&chain, eddy).len(), 1);
    let orthory = account_of(&chain, ORTHORY);
    hand(&chain, agent, orthory);
    assert_eq!(shown(&chain, eddy), []);
    assert_eq!(shown(&chain, orthory), []);
}

#[test]
fn whoever_has_a_guard_lets_a_product_in_by_it_alone_and_turns_one_away_by_any_key() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let mut identity = chain.host(identity::PROGRAM).borrow_mut();
    identity.verifier = Some(Box::new(|_, _, _, _, _| true));
    drop(identity);
    let consent = identity::Consent {
        key: EDDYS_FACE.to_vec(),
        account: eddy,
        expires_at: chain.env(identity::PROGRAM).time + 100,
        proof: vec![1],
    };
    let guard = identity::Op::AddGuard {
        scheme: Scheme::Ed25519,
        label: None,
        consent,
        beside: Vec::new(),
    };
    let signed = Origin::Signed(EDDY.to_vec());
    chain.submit(signed, identity::PROGRAM, &guard).unwrap();

    let id = request(&chain, asking(eddy, duet(), 1)).unwrap();
    assert_eq!(refused(approve(&chain, EDDY, id)), code::UNAUTHORIZED);
    assert_eq!(shown(&chain, eddy), []);
    let agent = approve(&chain, EDDYS_FACE, id).unwrap();
    issue(&chain, issuing(id, 1, 2, 3)).unwrap();
    assert_eq!(shown(&chain, eddy).len(), 1);
    done(&chain, EDDY, &Op::Disconnect { account: agent }).unwrap();

    let again = request(&chain, signed_in(asking(eddy, duet(), 2), SECOND)).unwrap();
    decline(&chain, EDDY, again).unwrap();
}

#[test]
fn a_code_is_used_once_and_only_with_its_verifier() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let id = request(&chain, asking(eddy, duet(), 1)).unwrap();
    approve(&chain, EDDY, id).unwrap();
    let mut guessed = issuing(id, 1, 2, 3);
    guessed.verifier = "another verifier".into();
    assert_eq!(refused(issue(&chain, guessed)), code::UNAUTHORIZED);
    let mut public = issuing(id, 1, 2, 3);
    public.verifier = CHALLENGE.into();
    assert_eq!(refused(issue(&chain, public)), code::UNAUTHORIZED);
    assert_eq!(
        refused(issue(&chain, issuing(id, 9, 2, 3))),
        code::UNAUTHORIZED
    );
    issue(&chain, issuing(id, 1, 2, 3)).unwrap();
    assert_eq!(
        refused(issue(&chain, issuing(id, 1, 4, 5))),
        code::NOT_FOUND
    );
}

#[test]
fn disconnect_voids_every_token_and_unused_code_and_reconnecting_reuses_the_account() {
    let chain = chain();
    let (_, agent) = connected(&chain);
    let again = asking(
        account_of(&chain, EDDY),
        Agent::Existing { account: agent },
        6,
    );
    let unissued = request(&chain, signed_in(again.clone(), SECOND)).unwrap();
    assert_eq!(approve(&chain, EDDY, unissued).unwrap(), agent);
    let disconnect = Op::Disconnect { account: agent };
    assert_eq!(
        refused(done(&chain, ORTHORY, &disconnect)),
        code::UNAUTHORIZED
    );
    done(&chain, EDDY, &disconnect).unwrap();
    assert_eq!(refused(send(&chain, &NODE, 2)), code::UNAUTHORIZED);
    assert_eq!(token_at(&chain, &NODE, 2), None);
    let late = verified_by(issuing(unissued, 6, 4, 5), SECOND);
    assert_eq!(refused(issue(&chain, late)), code::NOT_FOUND);
    let reconnect = request(&chain, signed_in(again, THIRD)).unwrap();
    assert_eq!(approve(&chain, EDDY, reconnect).unwrap(), agent);
    let fresh = verified_by(issuing(reconnect, 6, 7, 8), THIRD);
    issue(&chain, fresh).unwrap();
    assert_eq!(send(&chain, &NODE, 7).unwrap(), b"probed");
}

#[test]
fn reconnecting_names_only_an_account_its_user_manages() {
    let chain = chain();
    let (_, agent) = connected(&chain);
    let orthory = account_of(&chain, ORTHORY);
    let again = asking(orthory, Agent::Existing { account: agent }, 6);
    let at_their_own_door = Op::Request(signed_in(again, SECOND));
    let id: u64 = sent(&chain, &OTHER_DOOR, &at_their_own_door).unwrap();
    assert_eq!(refused(approve(&chain, ORTHORY, id)), code::UNAUTHORIZED);
}

#[test]
fn a_node_takes_a_request_only_from_a_person_who_owns_it() {
    let chain = chain();
    let eddy = account_of(&chain, EDDY);
    let elsewhere = Op::Request(asking(eddy, duet(), 1));
    assert_eq!(
        refused(sent::<u64>(&chain, &OTHER_DOOR, &elsewhere)),
        code::UNAUTHORIZED
    );
    let whys: Vec<String> = chain.query(approvals::PROGRAM, &()).unwrap();
    assert!(whys.is_empty());
    request(&chain, asking(eddy, duet(), 1)).unwrap();
}

#[test]
fn a_door_reads_as_its_connection_by_a_reader_key_and_disconnect_takes_it_away() {
    let chain = chain();
    let (_, agent) = connected(&chain);
    let door_key = [5; 32];
    assert_eq!(
        refused(reader(&chain, &OTHER_DOOR, 2, &door_key)),
        code::UNAUTHORIZED
    );
    assert_eq!(
        refused(reader(&chain, &NODE, 3, &door_key)),
        code::UNAUTHORIZED
    );
    reader(&chain, &NODE, 2, &door_key).unwrap();
    assert_eq!(reads_as(&chain, &door_key), Some(agent));
    reader(&chain, &NODE, 2, &door_key).unwrap();
    assert_eq!(reads_as(&chain, &door_key), Some(agent));
    assert_eq!(
        refused(reader(&chain, &NODE, 2, EDDY)),
        code::ALREADY_EXISTS
    );
    done(&chain, EDDY, &Op::Disconnect { account: agent }).unwrap();
    assert_eq!(reads_as(&chain, &door_key), None);
    assert_eq!(
        refused(reader(&chain, &NODE, 2, &door_key)),
        code::UNAUTHORIZED
    );
}

#[test]
fn disconnect_takes_away_a_reader_key_the_product_added_itself() {
    let chain = chain();
    let (_, agent) = connected(&chain);
    let own_key = [6; 32];
    let add = identity::Op::AddReaderKey {
        account: agent,
        scheme: Scheme::Ed25519,
        key: own_key.to_vec(),
        label: None,
    };
    let op = Op::Send {
        token: hash(2),
        resource: RESOURCE.into(),
        target: identity::PROGRAM.into(),
        payload: abi::encode(&add),
        call: 1,
    };
    done(&chain, &NODE, &op).unwrap();
    assert_eq!(reads_as(&chain, &own_key), Some(agent));
    done(&chain, EDDY, &Op::Disconnect { account: agent }).unwrap();
    assert_eq!(reads_as(&chain, &own_key), None);
}

#[test]
fn an_upgrade_takes_over_the_reader_keys_earlier_builds_did_not_keep() {
    let chain = chain();
    let (_, agent) = connected(&chain);
    let door_key = [5; 32];
    reader(&chain, &NODE, 2, &door_key).unwrap();
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let kept = (agent, door_key.to_vec());
    crate::state::READERS.remove(&run(), &kept);
    moves::walked(run, crate::upgrade::MOVES);
    assert!(crate::state::READERS.has(&run(), &kept));
    done(&chain, EDDY, &Op::Disconnect { account: agent }).unwrap();
    assert_eq!(reads_as(&chain, &door_key), None);
}

#[test]
fn an_account_handed_to_another_manager_is_read_by_no_key_its_old_door_made() {
    let chain = chain();
    let (_, agent) = connected(&chain);
    let door_key = [5; 32];
    reader(&chain, &NODE, 2, &door_key).unwrap();
    let hand = identity::Op::SetManager {
        account: agent,
        manager: account_of(&chain, ORTHORY),
    };
    let eddy = Origin::Signed(EDDY.to_vec());
    chain.submit(eddy, identity::PROGRAM, &hand).unwrap();
    assert_eq!(reads_as(&chain, &door_key), None);
}

#[test]
fn a_token_stops_once_its_nodes_owner_no_longer_manages_the_account() {
    let chain = chain();
    let (_, agent) = connected(&chain);
    hand(&chain, agent, account_of(&chain, ORTHORY));
    assert_eq!(refused(send(&chain, &NODE, 2)), code::UNAUTHORIZED);
    assert_eq!(
        refused(reader(&chain, &NODE, 2, &[5; 32])),
        code::UNAUTHORIZED
    );
    assert_eq!(token_at(&chain, &NODE, 2), None);
}

#[test]
fn refresh_swaps_the_pair_and_revoke_drops_both() {
    let chain = chain();
    connected(&chain);
    let refresh = |refresh: u8, client: &str| Op::Refresh {
        refresh: hash(refresh),
        client: client.into(),
        access: hash(4),
        new_refresh: hash(5),
    };
    assert_eq!(
        refused(done(&chain, &NODE, &refresh(3, "dcr-9"))),
        code::UNAUTHORIZED
    );
    assert_eq!(
        refused(done(&chain, &NODE, &refresh(2, CLIENT))),
        code::UNAUTHORIZED
    );
    done(&chain, &NODE, &refresh(3, CLIENT)).unwrap();
    assert_eq!(refused(send(&chain, &NODE, 2)), code::UNAUTHORIZED);
    assert_eq!(send(&chain, &NODE, 4).unwrap(), b"probed");
    done(&chain, &NODE, &Op::Revoke { token: hash(5) }).unwrap();
    assert_eq!(refused(send(&chain, &NODE, 4)), code::UNAUTHORIZED);
    assert_eq!(
        refused(done(&chain, &NODE, &refresh(5, CLIENT))),
        code::UNAUTHORIZED
    );
}

#[test]
fn only_the_node_that_took_a_request_uses_its_code_and_tokens() {
    let chain = chain();
    let (eddy, agent) = connected(&chain);
    let again = asking(eddy, Agent::Existing { account: agent }, 6);
    let unissued = request(&chain, signed_in(again, SECOND)).unwrap();
    approve(&chain, EDDY, unissued).unwrap();
    let stolen = Op::Issue(verified_by(issuing(unissued, 6, 4, 5), SECOND));
    assert_eq!(
        refused(done(&chain, &OTHER_DOOR, &stolen)),
        code::UNAUTHORIZED
    );
    assert_eq!(refused(send(&chain, &OTHER_DOOR, 2)), code::UNAUTHORIZED);
    let refresh = Op::Refresh {
        refresh: hash(3),
        client: CLIENT.into(),
        access: hash(4),
        new_refresh: hash(5),
    };
    assert_eq!(
        refused(done(&chain, &OTHER_DOOR, &refresh)),
        code::UNAUTHORIZED
    );
    let revoke = Op::Revoke { token: hash(2) };
    assert_eq!(
        refused(done(&chain, &OTHER_DOOR, &revoke)),
        code::UNAUTHORIZED
    );
    assert_eq!(send(&chain, &NODE, 2).unwrap(), b"probed");
    issue(&chain, verified_by(issuing(unissued, 6, 4, 5), SECOND)).unwrap();
}

#[test]
fn a_tag_once_used_is_never_another_op() {
    #[allow(deprecated)]
    let act = Op::Act {
        token: hash(2),
        resource: RESOURCE.into(),
        target: PROBE.into(),
        payload: Vec::new(),
    };
    let ops = [
        crate::examples::request(),
        crate::examples::approve(),
        crate::examples::issue(),
        crate::examples::refresh(),
        crate::examples::disconnect(),
        crate::examples::revoke(),
        crate::examples::reader(),
        crate::examples::open_lanes(),
        crate::examples::decline(),
        crate::examples::send(),
        crate::examples::handed(),
        crate::examples::brought(),
        crate::examples::beside(),
        act,
    ];
    let tags: Vec<u8> = ops.iter().map(|op| abi::encode(op)[0]).collect();
    assert_eq!(tags, [1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 5]);
    let queries = [
        crate::examples::client(),
        crate::examples::request_of(),
        crate::examples::token(),
        crate::examples::connected(),
        crate::examples::called(),
        crate::examples::calls(),
        crate::examples::waits(),
        crate::examples::holds(),
    ];
    let tags: Vec<u8> = queries.iter().map(|query| abi::encode(query)[0]).collect();
    assert_eq!(tags, [0, 1, 2, 3, 4, 5, 6, 7]);
    let nothing = PageRows {
        items: Vec::new(),
        next: None,
    };
    let no_calls = PageRows {
        items: Vec::new(),
        next: None,
    };
    let replies = [
        Reply::Client(None),
        Reply::Request(None),
        Reply::Token(None),
        Reply::Connected(nothing),
        Reply::Called(None),
        Reply::Calls(no_calls),
        Reply::Waits(None),
        Reply::Holds(false),
    ];
    let tags: Vec<u8> = replies.iter().map(|reply| abi::encode(reply)[0]).collect();
    assert_eq!(tags, [0, 1, 2, 3, 4, 5, 6, 7]);
}
