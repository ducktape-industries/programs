use ::program::{BlobId, HashKind};
use halo_role::Capability;

use super::*;
use crate::state::{HEARD, HEARING, Heard, SAID, SPOKEN, TAKEN, WRITTEN_AT};

pub(super) const PROTOCOL: &str = "crosspond/board";
const ELSEWHERE: &str = "crosspond/elsewhere";
const FIRST: Version = [1; 32];
const SECOND: Version = [2; 32];
const FETCHER: &[u8] = &[0x0f; 32];
const OTHER_HALO: &[u8] = &[0x0e; 32];
const THEIR_REQUEST: u64 = 7;

fn halo(key: &[u8]) -> Relay {
    Relay {
        key: key.to_vec(),
        at: String::new(),
    }
}

pub(super) fn unlinked() -> MockChain {
    let roles: Roles = (roles().iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(PROTOCOL.to_owned(), BOARD.to_owned())])
        .collect();
    chain_with(roles)
}

fn linked() -> MockChain {
    let chain = unlinked();
    open(&chain, &[1, 2, 3, 4]);
    for node in [FETCHER, OTHER_HALO] {
        rig::place(&chain, node);
    }
    let halos = Op::Halos {
        halos: vec![halo(FETCHER), halo(OTHER_HALO)],
    };
    vote(&chain, &halos).unwrap();
    chain
}

fn proving(rows: Vec<(Vec<u8>, Vec<u8>)>) -> Built {
    let epoch = Epoch {
        rows,
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    there(vec![epoch]).pop().expect("one epoch was built")
}

fn heard(
    chain: &MockChain,
    built: &Built,
    role: &str,
    versions: Vec<Version>,
) -> Result<Vec<u8>, Error> {
    let op = Op::Heard {
        link: LINK,
        role: role.into(),
        versions,
        height: built.height,
        header: Some(built.header.clone()),
        proof: built.rows[0].clone(),
    };
    submit(chain, STRANGER, &op)
}

fn heard_of(chain: &MockChain, role: &str) -> Option<Vec<Version>> {
    let asked = Query::Heard {
        link: LINK,
        role: role.into(),
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Spoken(heard) => Some(heard),
        _ => None,
    })
}

fn by_board(chain: &MockChain, op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Program(BOARD.into()), PROGRAM, op)
}

fn requesting(blob: BlobId, len: u64) -> Op {
    Op::Request {
        link: LINK,
        port: PROTOCOL.into(),
        blob,
        len,
        told: None,
    }
}

fn requested(chain: &MockChain, blob: BlobId, len: u64) -> u64 {
    abi::decode(&by_board(chain, &requesting(blob, len)).unwrap()).unwrap()
}

fn state_of(chain: &MockChain, request: u64) -> Option<Carrying> {
    ask(chain, &Query::Carriage { request }, |reply| match reply {
        Reply::Carriage(carriage) => Some(carriage.map(|carriage| carriage.state)),
        _ => None,
    })
}

fn numbers(chain: &MockChain, query: &Query) -> Vec<u64> {
    ask(chain, query, |reply| match reply {
        Reply::Carriages { carriages, .. } => {
            Some(carriages.into_iter().map(|(request, _)| request).collect())
        }
        _ => None,
    })
}

fn unclaimed(chain: &MockChain) -> Vec<u64> {
    let asked = Query::Open {
        after: None,
        limit: None,
    };
    numbers(chain, &asked)
}

fn claimed(chain: &MockChain, key: &[u8]) -> Vec<u64> {
    let asked = Query::Claimed {
        key: key.to_vec(),
        after: None,
        limit: None,
    };
    numbers(chain, &asked)
}

fn claim(chain: &MockChain, key: &[u8], request: u64) -> Result<Vec<u8>, Error> {
    submit(chain, key, &Op::Claim { request })
}

fn failing(request: u64) -> Op {
    Op::Failed {
        request,
        why: "the stream broke".into(),
    }
}

fn held(chain: &MockChain, body: &[u8]) -> BlobId {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    ctx.blob_put(HashKind::Sha256, "part", body.to_vec())
        .unwrap()
}

fn unheld() -> BlobId {
    BlobId::Sha256([9; 32])
}

fn theirs(blob: BlobId, len: u64, state: Carrying) -> Carriage {
    Carriage {
        link: THERE_LINK,
        port: PROTOCOL.into(),
        blob,
        len,
        program: BOARD.into(),
        told: None,
        state,
    }
}

fn claimed_there(blob: BlobId, len: u64) -> Carriage {
    let key = FETCHER.to_vec();
    theirs(blob, len, Carrying::Claimed { key })
}

fn asking(built: &Built, carriage: &Carriage) -> Rows {
    let row = Row {
        key: carriage_key(THEIR_REQUEST),
        value: abi::encode(carriage),
        proof: built.rows[0].clone(),
    };
    Rows {
        height: built.height,
        header: Some(built.header.clone()),
        rows: vec![row],
    }
}

fn proven_there(carriage: &Carriage) -> Rows {
    let row = (carriage_key(THEIR_REQUEST), abi::encode(carriage));
    asking(&proving(vec![row]), carriage)
}

fn asked(chain: &MockChain, fetcher: &[u8], asking: &Rows) -> Result<BlobId, String> {
    let relay = join::relay(chain);
    let ctx = relay.query(MockHost::env("relay"));
    crate::placed::offered(&ctx, PROGRAM, LINK, fetcher, THEIR_REQUEST, asking)
        .map_err(|refused| refused.code)
}

fn offering(blob: BlobId, len: u64) -> Op {
    Op::Offer {
        link: LINK,
        port: PROTOCOL.into(),
        blobs: vec![(blob, len)],
    }
}

fn offered(chain: &MockChain, body: &[u8]) -> (BlobId, u64) {
    let (blob, len) = (held(chain, body), body.len() as u64);
    open_port(chain, PROTOCOL, vec![LINK]);
    by_board(chain, &offering(blob, len)).unwrap();
    (blob, len)
}

#[test]
fn what_a_link_speaks_is_kept_only_for_a_protocol_role_ported_there_and_only_as_proven() {
    let chain = linked();
    let spoken = vec![FIRST, SECOND];
    let built = proving(vec![(spoken_key(PROTOCOL), abi::encode(&spoken))]);
    let unported = heard(&chain, &built, PROTOCOL, spoken.clone());
    assert_eq!(code_of(unported), code::WRONG_STATE);
    open_port(&chain, PROTOCOL, vec![LINK]);
    let unproven = heard(&chain, &built, PROTOCOL, vec![FIRST]);
    assert_eq!(code_of(unproven), code::INVALID_INPUT);
    let no_protocol = heard(&chain, &built, PORT, spoken.clone());
    assert_eq!(code_of(no_protocol), code::INVALID_INPUT);
    assert_eq!(heard_of(&chain, PROTOCOL), None);
    heard(&chain, &built, PROTOCOL, spoken.clone()).unwrap();
    assert_eq!(heard_of(&chain, PROTOCOL), Some(spoken));
}

fn hearing(chain: &MockChain) -> bool {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    HEARING.has(&ctx, &(LINK, PROTOCOL.to_owned()))
}

#[test]
fn a_proof_older_than_the_one_kept_never_rolls_what_a_link_speaks_back() {
    let chain = linked();
    open_port(&chain, PROTOCOL, vec![LINK]);
    let spoken = vec![FIRST, SECOND];
    let built = proving(vec![(spoken_key(PROTOCOL), abi::encode(&spoken))]);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let newer = Heard {
        height: built.height + 1,
        versions: vec![FIRST, SECOND, [3; 32]],
    };
    HEARD.put(&ctx, &(LINK, PROTOCOL.to_owned()), &newer);
    let older = heard(&chain, &built, PROTOCOL, spoken.clone());
    assert_eq!(code_of(older), code::STALE);
    assert_eq!(heard_of(&chain, PROTOCOL), Some(newer.versions));
    let same = Heard {
        height: built.height,
        versions: spoken.clone(),
    };
    HEARD.put(&ctx, &(LINK, PROTOCOL.to_owned()), &same);
    heard(&chain, &built, PROTOCOL, spoken.clone()).unwrap();
    assert_eq!(heard_of(&chain, PROTOCOL), Some(spoken));
}

#[test]
fn a_role_newly_ported_waits_to_be_heard_until_heard_or_answered_unspoken() {
    let chain = linked();
    assert!(!hearing(&chain));
    open_port(&chain, PROTOCOL, vec![LINK]);
    assert!(hearing(&chain));
    let spoken = vec![FIRST];
    let built = proving(vec![(spoken_key(PROTOCOL), abi::encode(&spoken))]);
    heard(&chain, &built, PROTOCOL, spoken).unwrap();
    assert!(!hearing(&chain));
    open_port(&chain, PROTOCOL, vec![]);
    open_port(&chain, PROTOCOL, vec![LINK]);
    assert!(hearing(&chain));
    let unspoken = Op::Unspoken {
        link: LINK,
        role: PROTOCOL.into(),
    };
    assert_eq!(
        code_of(submit(&chain, STRANGER, &unspoken)),
        code::UNAUTHORIZED
    );
    submit(&chain, FETCHER, &unspoken).unwrap();
    assert!(!hearing(&chain));
    assert_eq!(code_of(submit(&chain, FETCHER, &unspoken)), code::NOT_FOUND);
    open_port(&chain, PORT, vec![LINK]);
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert!(!HEARING.has(&ctx, &(LINK, PORT.to_owned())));
}

#[test]
fn what_was_written_to_a_link_is_no_proof_that_its_other_end_heard_it() {
    let chain = linked();
    let said = Op::Said {
        link: LINK,
        role: PROTOCOL.into(),
        versions: Vec::new(),
    };
    let written = Op::Written {
        link: LINK,
        reported: None,
    };
    for op in [said, written] {
        assert_eq!(code_of(submit(&chain, FETCHER, &op)), code::WRONG_STATE);
    }
}

#[test]
fn a_role_kept_with_no_height_is_dated_once_and_every_link_stands_anew_for_it() {
    let chain = linked();
    let kept: Vec<Version> = Vec::new();
    let role = ELSEWHERE.to_owned();
    let said = SAID.key(&(LINK, role.clone()));
    for key in [SPOKEN.key(&role), said.clone()] {
        let crosspond = chain.host(PROGRAM);
        crosspond.borrow_mut().state.insert(key, abi::encode(&kept));
    }
    let dated = |chain: &MockChain| {
        let row = raw(chain, &WRITTEN_AT.key(&SPOKEN.key(&role)))?;
        Some(abi::decode::<u64>(&row).unwrap())
    };
    let stands = |chain: &MockChain| {
        submit(chain, STRANGER, &Op::Stand { link: LINK }).unwrap();
        let row = raw(chain, &TAKEN.key(&LINK)).unwrap();
        abi::decode::<Taken>(&row).unwrap().at
    };
    stands(&chain);
    let spoken = Op::Spoken { role: role.clone() };
    let first = chain.env(PROGRAM).height + 1;
    chain.at(first, 0);
    submit(&chain, STRANGER, &spoken).unwrap();
    assert_eq!(dated(&chain), Some(first));
    assert_eq!(raw(&chain, &said), None);
    chain.at(first + 1, 0);
    assert_eq!(stands(&chain), first + 1);
    submit(&chain, STRANGER, &spoken).unwrap();
    assert_eq!(dated(&chain), Some(first));
    chain.at(first + 2, 0);
    assert_eq!(stands(&chain), first + 1);
}

#[test]
fn spoken_is_kept_for_protocol_roles_alone() {
    let chain = linked();
    let spoken = Op::Spoken { role: PORT.into() };
    assert_eq!(
        code_of(submit(&chain, STRANGER, &spoken)),
        code::INVALID_INPUT
    );
}

#[test]
fn a_request_is_claimed_by_one_halo_of_ours_and_ends_once() {
    let chain = linked();
    let blob = unheld();
    let by_a_person = chain.submit(Origin::Signed(USER.to_vec()), PROGRAM, &requesting(blob, 4));
    assert_eq!(code_of(by_a_person), code::UNAUTHORIZED);
    let by_sha1 = by_board(&chain, &requesting(BlobId::Sha1([9; 20]), 4));
    assert_eq!(code_of(by_sha1), code::INVALID_INPUT);
    let first = requested(&chain, blob, 4);
    assert_eq!(unclaimed(&chain), vec![first]);
    assert_eq!(code_of(claim(&chain, STRANGER, first)), code::UNAUTHORIZED);
    claim(&chain, FETCHER, first).unwrap();
    assert_eq!(code_of(claim(&chain, OTHER_HALO, first)), code::WRONG_STATE);
    assert_eq!(unclaimed(&chain), Vec::<u64>::new());
    assert_eq!(claimed(&chain, FETCHER), vec![first]);
    let by_another = submit(&chain, OTHER_HALO, &failing(first));
    assert_eq!(code_of(by_another), code::UNAUTHORIZED);
    let unreceived = submit(&chain, FETCHER, &Op::Received { request: first });
    assert_eq!(code_of(unreceived), code::NOT_YET);
    submit(&chain, FETCHER, &failing(first)).unwrap();
    let ended = state_of(&chain, first);
    assert!(matches!(ended, Some(Carrying::Failed { .. })), "{ended:?}");
    assert_eq!(claimed(&chain, FETCHER), Vec::<u64>::new());
    let again = submit(&chain, FETCHER, &failing(first));
    assert_eq!(code_of(again), code::UNAUTHORIZED);
}

#[test]
fn a_claimed_request_is_received_once_its_blob_is_held_here() {
    let chain = linked();
    let body = b"release bytes";
    let blob = held(&chain, body);
    let first = requested(&chain, blob, body.len() as u64);
    claim(&chain, FETCHER, first).unwrap();
    let by_another = submit(&chain, OTHER_HALO, &Op::Received { request: first });
    assert_eq!(code_of(by_another), code::UNAUTHORIZED);
    submit(&chain, FETCHER, &Op::Received { request: first }).unwrap();
    assert_eq!(state_of(&chain, first), Some(Carrying::Received));
}

fn told_as(note: &Note) -> Vec<u8> {
    abi::encode(note)[..1].to_vec()
}

fn received(chain: &MockChain, told: Vec<u8>) -> u64 {
    let body = b"release bytes";
    let blob = held(chain, body);
    let asked = Op::Request {
        link: LINK,
        port: PROTOCOL.into(),
        blob,
        len: body.len() as u64,
        told: Some(told),
    };
    let request: u64 = abi::decode(&by_board(chain, &asked).unwrap()).unwrap();
    claim(chain, FETCHER, request).unwrap();
    submit(chain, FETCHER, &Op::Received { request }).unwrap();
    request
}

fn telling(chain: &MockChain) -> usize {
    let state = chain.host(PROGRAM).borrow();
    let ours = |key: &&Vec<u8>| key.starts_with(b"telling/");
    state.state.keys().filter(ours).count()
}

#[test]
fn a_request_whose_asker_took_the_news_of_its_end_keeps_no_row() {
    let chain = linked();
    let takes = Note::Carried(Carried {
        request: crosspond_trait::mock::numbered(0),
        blob: unheld(),
        state: Carrying::Received,
    });
    let request = received(&chain, told_as(&takes));
    let news = format!("carried {request}");
    assert!(posts(&chain).iter().any(|(_, text)| *text == news));
    assert_eq!(state_of(&chain, request), None);
    assert_eq!(telling(&chain), 0);
}

#[test]
fn a_request_whose_asker_refused_the_news_says_how_it_ended_until_the_asker_cancels_it() {
    let chain = linked();
    let request = received(&chain, told_as(&Note::Refuse));
    assert_eq!(state_of(&chain, request), Some(Carrying::Received));
    assert_eq!(telling(&chain), 0);
    by_board(&chain, &Op::Cancel { request }).unwrap();
    assert_eq!(state_of(&chain, request), None);
}

#[test]
fn only_the_asker_cancels_and_a_halo_that_leaves_fails_what_it_claimed() {
    let chain = linked();
    let cancelled = requested(&chain, unheld(), 4);
    let cancel = Op::Cancel { request: cancelled };
    let by_another = chain.submit(Origin::Program(PARKER.into()), PROGRAM, &cancel);
    assert_eq!(code_of(by_another), code::UNAUTHORIZED);
    by_board(&chain, &cancel).unwrap();
    assert_eq!(state_of(&chain, cancelled), Some(Carrying::Cancelled));
    assert_eq!(
        code_of(claim(&chain, FETCHER, cancelled)),
        code::WRONG_STATE
    );
    by_board(&chain, &cancel).unwrap();
    assert_eq!(state_of(&chain, cancelled), None);
    assert_eq!(code_of(by_board(&chain, &cancel)), code::NOT_FOUND);
    let left = requested(&chain, unheld(), 4);
    claim(&chain, FETCHER, left).unwrap();
    let halos = Op::Halos {
        halos: vec![halo(OTHER_HALO)],
    };
    vote(&chain, &halos).unwrap();
    let ended = state_of(&chain, left);
    assert!(matches!(ended, Some(Carrying::Failed { .. })), "{ended:?}");
    assert_eq!(claimed(&chain, FETCHER), Vec::<u64>::new());
}

#[test]
fn a_request_an_earlier_build_took_ends_with_its_link() {
    let chain = linked();
    let claimed = requested(&chain, unheld(), 4);
    let unclaimed = requested(&chain, unheld(), 5);
    claim(&chain, FETCHER, claimed).unwrap();
    let crosspond = chain.host(PROGRAM);
    crosspond
        .borrow_mut()
        .state
        .retain(|key, _| !key.starts_with(b"asked/"));
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    for request in [claimed, unclaimed] {
        let state = state_of(&chain, request);
        assert!(matches!(state, Some(Carrying::Failed { .. })), "{state:?}");
    }
}

#[test]
fn a_blob_offered_to_a_link_goes_to_the_halo_that_claimed_it_as_often_as_it_asks() {
    let chain = linked();
    open_port(&chain, PROTOCOL, vec![LINK]);
    let body = b"release bytes";
    let blob = held(&chain, body);
    let len = body.len() as u64;
    let asking = proven_there(&claimed_there(blob, len));
    let unclaimed_by = asked(&chain, OTHER_HALO, &asking);
    assert_eq!(unclaimed_by.unwrap_err(), code::UNAUTHORIZED);
    let unoffered = asked(&chain, FETCHER, &asking);
    assert_eq!(unoffered.unwrap_err(), code::NOT_FOUND);
    let offer = offering(blob, len);
    assert_eq!(
        code_of(submit(&chain, STRANGER, &offer)),
        code::UNAUTHORIZED
    );
    assert_eq!(
        code_of(by_board(&chain, &offering(unheld(), len))),
        code::NOT_FOUND
    );
    by_board(&chain, &offer).unwrap();
    for _ in 0..2 {
        assert_eq!(asked(&chain, FETCHER, &asking), Ok(blob));
    }
    let withdraw = Op::Withdraw {
        link: LINK,
        port: PROTOCOL.into(),
        blobs: vec![blob],
    };
    by_board(&chain, &withdraw).unwrap();
    let withdrawn = asked(&chain, FETCHER, &asking);
    assert_eq!(withdrawn.unwrap_err(), code::NOT_FOUND);
}

#[test]
fn a_blob_offered_to_a_network_is_handed_over_only_while_that_network_may_use_the_role_it_is_for() {
    let chain = linked();
    let (blob, len) = offered(&chain, b"release bytes");
    let asking = proven_there(&claimed_there(blob, len));
    open_port(&chain, PROTOCOL, vec![]);
    let shut_out = asked(&chain, FETCHER, &asking);
    assert_eq!(shut_out.unwrap_err(), code::UNAUTHORIZED);
    open_port(&chain, PROTOCOL, vec![LINK]);
    assert_eq!(asked(&chain, FETCHER, &asking), Ok(blob));
}

#[test]
fn an_ask_for_a_blob_is_only_as_good_as_the_row_its_network_proves() {
    let chain = linked();
    let (blob, len) = offered(&chain, b"release bytes");
    let carriage = claimed_there(blob, len);
    let mut forged = proven_there(&Carriage {
        state: Carrying::Open,
        ..carriage.clone()
    });
    forged.rows[0].value = abi::encode(&carriage);
    assert_eq!(
        asked(&chain, FETCHER, &forged).unwrap_err(),
        code::INVALID_INPUT
    );
    let of_another_link = proven_there(&Carriage {
        link: THERE_LINK + 1,
        ..carriage
    });
    assert_eq!(
        asked(&chain, FETCHER, &of_another_link).unwrap_err(),
        code::INVALID_INPUT
    );
}

#[test]
fn an_ask_a_link_cannot_judge_yet_is_refused_for_a_reason_that_passes() {
    let chain = linked();
    let (blob, len) = offered(&chain, b"release bytes");
    let carriage = claimed_there(blob, len);
    let epoch = |validators: &[u64]| Epoch {
        rows: vec![(carriage_key(THEIR_REQUEST), abi::encode(&carriage))],
        ..Epoch::seated(validators, Vec::new())
    };
    let built = there(vec![epoch(&[1, 2, 3, 4]), epoch(&[1, 2, 3, 4])]);
    let (late, next) = (asking(&built[0], &carriage), asking(&built[1], &carriage));
    let moved_on = there(vec![epoch(&[5, 6, 7, 8])]);
    let ahead = asked(&chain, FETCHER, &asking(&moved_on[0], &carriage));
    assert_eq!(ahead.unwrap_err(), code::NOT_YET);
    header(&chain, &built[1]).unwrap();
    assert_eq!(asked(&chain, FETCHER, &late).unwrap_err(), code::STALE);
    assert_eq!(asked(&chain, FETCHER, &next), Ok(blob));
    let under_the_header_held = Rows {
        header: None,
        ..next
    };
    assert_eq!(asked(&chain, FETCHER, &under_the_header_held), Ok(blob));
}

#[test]
fn an_upgrade_lets_go_of_which_requests_were_served_and_nothing_notes_one_again() {
    let chain = linked();
    let (blob, len) = offered(&chain, b"release bytes");
    let asking = proven_there(&claimed_there(blob, len));
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let let_go = ["served/", "servings/"];
    for table in let_go {
        run().set(format!("{table}one").into_bytes(), Vec::new());
    }
    moves::walked(run, crate::upgrade::MOVES);
    for table in let_go {
        assert!(run().scan(::program::Range::prefix(table)).is_empty());
    }
    assert_eq!(asked(&chain, FETCHER, &asking), Ok(blob));
    let serve = Op::ServeRows {
        link: LINK,
        fetcher: FETCHER.to_vec(),
        rows: asking,
    };
    assert_eq!(
        code_of(submit(&chain, OTHER_HALO, &serve)),
        code::WRONG_STATE
    );
}

#[test]
fn a_protocol_role_is_handed_the_role_a_packet_came_through() {
    let op = vec![1, 2, 3];
    let via = Some(PROTOCOL.to_owned());
    let handed = crate::rules::handed(PROTOCOL, via.clone(), op.clone());
    let delivered = ::program::crosspond::Delivered::read(&handed).unwrap();
    assert_eq!((delivered.via, delivered.op), (via, op.clone()));
    assert_eq!(crate::rules::handed(PORT, None, op.clone()), op);
}

fn hashed(chain: &MockChain, record: &str) -> Version {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    ctx.sha256(record.as_bytes())
}

fn learning(role: &str) -> Op {
    Op::Learn {
        link: LINK,
        role: role.into(),
    }
}

fn recorded(version: Version, record: &str) -> Op {
    Op::Recorded {
        link: LINK,
        version,
        record: record.into(),
    }
}

fn unrecorded(version: Version) -> Op {
    Op::Unrecorded {
        link: LINK,
        version,
    }
}

fn record_of(chain: &MockChain, version: Version) -> Option<String> {
    let asked = Query::Record {
        role: ELSEWHERE.into(),
        version,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Record(record) => Some(record),
        _ => None,
    })
}

fn hears_page(
    chain: &MockChain,
    after: Option<String>,
    limit: Option<u32>,
) -> crate::queries::Hearings {
    let asked = Query::Hears {
        link: LINK,
        after,
        limit,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Hears { hears, next } => Some((hears, next)),
        _ => None,
    })
}

fn hears_of(chain: &MockChain) -> Vec<(String, crate::Hears)> {
    hears_page(chain, None, None).0
}

#[test]
fn a_role_not_ported_here_is_heard_as_asked_and_each_version_waits_for_its_record_by_its_hash() {
    let chain = linked();
    let first = "{\"first\": 1}\n".to_owned();
    let second = "{\"second\": 2}\n".to_owned();
    let spoken = vec![hashed(&chain, &first), hashed(&chain, &second)];
    let built = proving(vec![(spoken_key(ELSEWHERE), abi::encode(&spoken))]);
    let unasked = heard(&chain, &built, ELSEWHERE, spoken.clone());
    assert_eq!(code_of(unasked), code::WRONG_STATE);
    let unawaited = submit(&chain, STRANGER, &recorded(spoken[0], &first));
    assert_eq!(code_of(unawaited), code::NOT_FOUND);
    let no_protocol = submit(&chain, STRANGER, &learning(PORT));
    assert_eq!(code_of(no_protocol), code::INVALID_INPUT);
    submit(&chain, STRANGER, &learning(ELSEWHERE)).unwrap();
    let asked = crate::Hears {
        waiting: true,
        ..crate::Hears::default()
    };
    assert_eq!(hears_of(&chain), vec![(ELSEWHERE.to_owned(), asked)]);
    heard(&chain, &built, ELSEWHERE, spoken.clone()).unwrap();
    heard(&chain, &built, ELSEWHERE, spoken.clone()).unwrap();
    let awaited = crate::Hears {
        height: Some(built.height),
        versions: spoken.clone(),
        recording: spoken.clone(),
        ..crate::Hears::default()
    };
    assert_eq!(hears_of(&chain), vec![(ELSEWHERE.to_owned(), awaited)]);
    let forged = submit(&chain, STRANGER, &recorded(spoken[0], &second));
    assert_eq!(code_of(forged), code::INVALID_INPUT);
    assert_eq!(record_of(&chain, spoken[0]), None);
    submit(&chain, STRANGER, &recorded(spoken[0], &first)).unwrap();
    assert_eq!(record_of(&chain, spoken[0]), Some(first.clone()));
    let again = submit(&chain, STRANGER, &recorded(spoken[0], &first));
    assert_eq!(code_of(again), code::NOT_FOUND);
    let by_stranger = submit(&chain, STRANGER, &unrecorded(spoken[1]));
    assert_eq!(code_of(by_stranger), code::UNAUTHORIZED);
    submit(&chain, FETCHER, &unrecorded(spoken[1])).unwrap();
    let held_none = crate::Hears {
        height: Some(built.height),
        versions: spoken.clone(),
        unrecorded: vec![spoken[1]],
        ..crate::Hears::default()
    };
    assert_eq!(hears_of(&chain), vec![(ELSEWHERE.to_owned(), held_none)]);
    submit(&chain, STRANGER, &learning(ELSEWHERE)).unwrap();
    let asked_again = crate::Hears {
        waiting: true,
        height: Some(built.height),
        versions: spoken.clone(),
        recording: vec![spoken[1]],
        ..crate::Hears::default()
    };
    assert_eq!(hears_of(&chain), vec![(ELSEWHERE.to_owned(), asked_again)]);
    submit(&chain, STRANGER, &recorded(spoken[1], &second)).unwrap();
    assert_eq!(record_of(&chain, spoken[1]), Some(second));
}

#[test]
fn an_asked_role_the_link_keeps_no_spoken_row_of_reads_unspoken_until_asked_again() {
    let chain = linked();
    let unspoken = Op::Unspoken {
        link: LINK,
        role: ELSEWHERE.into(),
    };
    assert_eq!(code_of(submit(&chain, FETCHER, &unspoken)), code::NOT_FOUND);
    submit(&chain, STRANGER, &learning(ELSEWHERE)).unwrap();
    submit(&chain, STRANGER, &learning(PROTOCOL)).unwrap();
    submit(&chain, FETCHER, &unspoken).unwrap();
    let none = crate::Hears {
        unspoken: true,
        ..crate::Hears::default()
    };
    let waiting = crate::Hears {
        waiting: true,
        ..crate::Hears::default()
    };
    let (page, next) = hears_page(&chain, None, Some(1));
    assert_eq!(page, vec![(PROTOCOL.to_owned(), waiting.clone())]);
    let (rest, last) = hears_page(&chain, next, Some(1));
    assert_eq!(rest, vec![(ELSEWHERE.to_owned(), none)]);
    assert_eq!(last, None);
    submit(&chain, STRANGER, &learning(ELSEWHERE)).unwrap();
    let both = vec![
        (PROTOCOL.to_owned(), waiting.clone()),
        (ELSEWHERE.to_owned(), waiting),
    ];
    assert_eq!(hears_of(&chain), both);
}

#[test]
fn a_link_that_waits_for_a_file_names_the_computers_whose_owners_let_none_in() {
    let chain = linked();
    let why = || link_of(&chain, LINK).unwrap().refused;
    let told = |why: Option<&str>| {
        let op = Op::Stuck {
            link: LINK,
            way: Way::Reading,
            why: why.map(str::to_owned),
        };
        submit(&chain, FETCHER, &op).unwrap();
    };
    for node in [FETCHER, OTHER_HALO] {
        rig::keeps_from(&chain, node, &[Capability::Upload]);
    }
    assert_eq!(why(), None, "it waits for no file");
    requested(&chain, unheld(), 5);
    let halo = abi::kernel::identity::Ask::RegisterProgram {
        program: role::HALO.into(),
    };
    chain
        .kernel(::identity::PROGRAM, abi::kernel::Ask::Identity(halo))
        .unwrap();
    // An account that acts no more still says whose computer is meant.
    for active in [true, false] {
        let op = ::identity::Op::NodeAccount {
            key: OTHER_HALO.to_vec(),
            active,
        };
        let halo = Origin::Program(role::HALO.into());
        chain.submit(halo, ::identity::PROGRAM, &op).unwrap();
    }
    let unlet = why().unwrap();
    let nameless = format!("computer {}", "0f".repeat(32));
    for names in [
        "on machine-0e0e0e0e",
        &*nameless,
        "put no files here",
        "in Computers",
    ] {
        assert!(unlet.contains(names), "{names}: {unlet}");
    }
    told(Some("the placement grants no upload"));
    assert_eq!(why(), Some(unlet), "the computer's own word adds nothing");
    rig::keeps_from(&chain, OTHER_HALO, &[]);
    let of_the_letter = why().unwrap();
    assert!(of_the_letter.contains("not taken whole"), "{of_the_letter}");
    told(None);
    assert_eq!(why(), None, "one of them may");
}
