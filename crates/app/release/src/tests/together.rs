//! What a channel brings asked for as one vote: the publisher's word that it goes together, what the
//! follower waits for, what it asks, and what it leaves out.
use ::program::LeftOut;
use ::program::Work;
use abi::version::Version;
use halo_role::{Capability, Permitted};
use release_protocol::Bundled;
use validators_role::protocol::Upgrade;
use validators_role::{Begin, Part, Request, WebUpdate};

use super::*;

mod along;

const LIVE_OLDER: BlobId = BlobId::Sha256([19; 32]);
const CALLS_THIS_CHAT: BlobId = BlobId::Sha256([20; 32]);
const CALLS_OUT: BlobId = BlobId::Sha256([21; 32]);
const OF_NEWER_RULES: BlobId = BlobId::Sha256([22; 32]);
const CALLS_THIS_BOARD: BlobId = BlobId::Sha256([23; 32]);
const OF_LATER_RULES: BlobId = BlobId::Sha256([25; 32]);
const TAKES_A_SEAT: BlobId = BlobId::Sha256([26; 32]);
const ASKS_THAT_SEAT: BlobId = BlobId::Sha256([27; 32]);
const TAKES_A_SEAT_AND_CALLS_THIS_BOARD: BlobId = BlobId::Sha256([28; 32]);
const TAKES_A_SEAT_AND_ASKS_THIS_BOARD: BlobId = BlobId::Sha256([29; 32]);
const TAKES_A_SEAT_IT_NEEDS_AND_CALLS: BlobId = BlobId::Sha256([41; 32]);
const LETS_NOTHING_DO_MORE: BlobId = BlobId::Sha256([35; 32]);
/// Nobody fills it here. The code TAKES_A_SEAT answers its trait, and FILLS_A_NEW_ROLE none.
const SEAT: &str = "gone";

thread_local! {
    static HAS_A_ROW: Cell<bool> = const { Cell::new(false) };
}

fn asks_halo(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use halo_role::{Query, Reply};
    let reply = match decoded::<Query>(request)? {
        Query::Permits { programs, .. } => {
            let row = HAS_A_ROW.get().then(|| Open::of(&Permitted::default()));
            Reply::Permits(programs.iter().map(|_| row.clone()).collect())
        }
        other => return Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
    };
    Ok(abi::encode(&reply))
}

/// chat and board run, each as an older code of the publisher's stable channel.
fn follows() -> MockHost {
    let host = host();
    let ours = ::program::schema::interface::<Release>();
    let calls_this = |callee: &str| vec![(Callee::Program(callee.into()), &ours)];
    let older = before_its_last_query(&ours);
    let on_nodes = requires::Stated {
        halo: Some(requires::StatedHalo {
            grants: vec![Capability::Http],
            targets: Vec::new(),
            optional: Vec::new(),
        }),
        ..requires::Stated::default()
    };
    let needs_rules = |version: u64| {
        let mut code = module_declaring(&ours, Some(Vec::new()), None);
        custom(&mut code, ::program::since::SECTION, &abi::encode(&version));
        code
    };
    let asks_by_a_trait = |role: &str| {
        vec![::program::implements::Asks {
            of: role.to_owned(),
            versions: vec![[1; 32]],
        }]
    };
    let takes_a_seat = |calls, stated: requires::Stated| {
        let fills = requires::Stated {
            fills: vec![SEAT.to_owned()],
            ..stated
        };
        let mut code = module_declaring(&ours, Some(calls), Some(fills));
        custom(&mut code, answers::SECTION, answers::routes::<Release>());
        let speaks: ::program::crosspond::Spoken = vec![(SEAT.to_owned(), vec![[1; 32]])];
        let speaks = abi::encode(&speaks);
        custom(&mut code, ::program::crosspond::SECTION, &speaks);
        code
    };
    let asks_it = vec![(Callee::Role(SEAT.into()), &ours)];
    let needs_it = requires::Stated {
        asks: asks_by_a_trait(SEAT),
        ..needs(&[], &[SEAT]).unwrap()
    };
    let asks_this_board = requires::Stated {
        asks: asks_by_a_trait(BOARD_ROLE),
        ..requires::Stated::default()
    };
    let asks_that_seat = module_declaring(&ours, Some(asks_it.clone()), Some(needs_it));
    let bodies = [
        (
            TAKES_A_SEAT,
            takes_a_seat(Vec::new(), requires::Stated::default()),
        ),
        (
            TAKES_A_SEAT_AND_CALLS_THIS_BOARD,
            takes_a_seat(calls_this(BOARD), requires::Stated::default()),
        ),
        (
            TAKES_A_SEAT_AND_ASKS_THIS_BOARD,
            takes_a_seat(calls_this(BOARD), asks_this_board),
        ),
        (
            TAKES_A_SEAT_IT_NEEDS_AND_CALLS,
            takes_a_seat(asks_it.clone(), needs(&[], &[SEAT]).unwrap()),
        ),
        (ASKS_THAT_SEAT, asks_that_seat),
        (LIVE_OLDER, module_declaring(&older, Some(Vec::new()), None)),
        (
            CALLS_THIS_CHAT,
            module_declaring(&ours, Some(calls_this(CHAT)), None),
        ),
        (
            CALLS_THIS_BOARD,
            module_declaring(&ours, Some(calls_this(BOARD)), None),
        ),
        (
            CALLS_OUT,
            module_declaring(&ours, Some(Vec::new()), Some(on_nodes)),
        ),
        (OF_NEWER_RULES, needs_rules(IN_FORCE + 1)),
        (OF_LATER_RULES, needs_rules(IN_FORCE + 2)),
    ];
    for (blob, body) in bodies {
        let kind = programs::CODE_KIND.to_owned();
        host.borrow_mut()
            .blobs
            .insert(blob, abi::Blob { kind, body });
    }
    host.borrow_mut()
        .siblings
        .insert("halo".into(), Box::new(asks_halo));
    follow(&host, STABLE, false);
    was_released(&host.exec(base()), LINK, STABLE, LIVE_OLDER);
    LIVE_CODE.set(LIVE_OLDER);
    BOARD_CODE.set(Some(LIVE));
    RULES.set(IN_FORCE);
    HAS_A_ROW.set(false);
    HALO_CODE.set(None);
    host
}

pub(super) fn arrives(host: &MockHost, n: u64, what: What, blob: BlobId) {
    let release = Released {
        n,
        ..released(STABLE, what)
    };
    assert_eq!(arrive(host, &peer(THEIRS), release), Ok(Taken::Announced));
    fetched_at(host, n, blob);
}

fn hears_the_word(host: &MockHost, note: &str) {
    let bundled = Bundled {
        channel: STABLE.into(),
        note: note.into(),
    };
    let from = peer(THEIRS);
    host.attempt(|| {
        <Release as release_protocol::Release>::bundled(&host.exec(delivered()), &from, bundled)
    })
    .unwrap();
}

pub(super) fn hears_they_go_together(host: &MockHost, note: &str) {
    host.take_emitted();
    hears_the_word(host, note);
    for (_, payload) in booked(host) {
        run(host, own_run(), decoded(&payload).unwrap()).unwrap();
    }
}

pub(super) fn asked_of_the_validators(host: &MockHost) -> Vec<validators_role::Op> {
    let asked = sent_to(&host.take_emitted(), "valset").into_iter();
    asked.map(|(_, op)| decoded(&op).unwrap()).collect()
}

const BEGINS_THE_OFFER: &str = "This request is for these versions alone.";

fn the_one_ask(host: &MockHost) -> (Motion, String) {
    let (motion, note) = the_one_request(host);
    let brings = note
        .lines()
        .filter(|line| !line.starts_with(BEGINS_THE_OFFER));
    let brings: Vec<&str> = brings.collect();
    (motion, brings.join("\n"))
}

fn the_one_request(host: &MockHost) -> (Motion, String) {
    match asked_of_the_validators(host).as_slice() {
        [validators_role::Op::Propose { motion, note, .. }] => (motion.clone(), note.clone()),
        other => panic!("one ask: {other:?}"),
    }
}

fn steps(role: &str, op: &[u8]) -> Vec<programs::Step> {
    assert_eq!(role, abi::role::PROGRAMS);
    match decoded(op).unwrap() {
        programs::Op::Schedule { blocks, changes } => {
            assert_eq!(blocks, programs::NOTICE);
            changes
        }
        other => panic!("{other:?}"),
    }
}

fn step(program: &str, code: BlobId, over: BlobId, after: &[&str]) -> programs::Step {
    programs::Step {
        change: sets(program, code),
        expected: Some(over),
        after: after.iter().map(|name| (*name).to_owned()).collect(),
    }
}

/// `code` for chat, and the seat it takes with it.
fn seated(code: BlobId, after: &[&str]) -> programs::Step {
    let Change::Set(entry) = sets(CHAT, code) else {
        unreachable!("a Set of chat's code");
    };
    programs::Step {
        change: Change::Publish {
            entry,
            roles: vec![SEAT.to_owned()],
        },
        ..step(CHAT, code, LIVE_OLDER, after)
    }
}

fn a_seat_and_who_asks_there(host: &MockHost) {
    arrives(host, 1, board(ASKS_THAT_SEAT), ASKS_THAT_SEAT);
    let takes = chat(TAKES_A_SEAT, Params::Kept);
    arrives(host, 2, takes, TAKES_A_SEAT);
}

fn both_are_asked_for(host: &MockHost) {
    let (motion, _) = the_one_ask(host);
    let asks = step(BOARD, ASKS_THAT_SEAT, LIVE, &[CHAT]);
    assert_eq!(
        programs_asked_for(&motion),
        [asks, seated(TAKES_A_SEAT, &[])]
    );
}

fn programs_asked_for(motion: &Motion) -> Vec<programs::Step> {
    match motion {
        Motion::Role { role, op } => steps(role, op),
        other => panic!("an op to programs alone: {other:?}"),
    }
}

/// Whom release tells of what came, where it asks the validators for nothing.
pub(super) fn told_and_not_asked(host: &MockHost) -> Vec<(AccountNumber, Option<Strength>)> {
    let emitted = host.take_emitted();
    assert_eq!(sent_to(&emitted, "valset"), []);
    told(&sent_to(&emitted, ATTRIBUTION))
}

/// The publisher never released `code`, so nobody knows whether what comes is newer.
fn came_by_hand(host: &MockHost, code: BlobId) {
    let runs = (LINK, abi::encode(&code));
    crate::state::ORIGINS.put(&host.exec(base()), &runs, &Origin::Never);
}

fn new_code_of_release_lands(host: &MockHost) {
    Release::upgraded(::program::Upgrade::new(host.exec(base()), LIVE)).unwrap();
    for (_, payload) in booked(host) {
        run(host, own_run(), decoded(&payload).unwrap()).unwrap();
    }
}

fn coming(host: &MockHost) -> crate::Coming {
    let asked = Query::Coming {
        page: Default::default(),
    };
    match Release::query(&host.query(base()), asked).unwrap() {
        Reply::Coming(page) => page.items.into_iter().next().unwrap(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn all_a_channel_brought_is_one_vote_with_each_program_after_the_one_it_needs() {
    let host = follows();
    arrives(&host, 1, board(CALLS_THIS_CHAT), CALLS_THIS_CHAT);
    arrives(&host, 2, chat(NEW, Params::Kept), NEW);
    arrives(&host, 3, web(WEB_APP), WEB_APP);
    assert_eq!(asked_of_the_validators(&host), []);
    hears_they_go_together(&host, "Rooms open faster.");
    let (motion, note) = the_one_ask(&host);
    assert_eq!(note, "Rooms open faster.");
    let Motion::Together(parts) = motion else {
        panic!("several things are one motion: {motion:?}");
    };
    let [Part::Web(served), Part::Role { role, op, .. }] = parts.as_slice() else {
        panic!("the web app and the programs: {parts:?}");
    };
    let web = WebUpdate {
        previous: Some(SERVED),
        archive: WEB_APP,
    };
    assert_eq!(*served, web);
    let both = [
        step(BOARD, CALLS_THIS_CHAT, LIVE, &[CHAT]),
        step(CHAT, NEW, LIVE_OLDER, &[]),
    ];
    assert_eq!(steps(role, op), both);
}

#[test]
fn a_program_that_calls_its_own_newer_interface_lands_after_nothing() {
    let host = follows();
    arrives(
        &host,
        1,
        chat(CALLS_THIS_CHAT, Params::Kept),
        CALLS_THIS_CHAT,
    );
    hears_they_go_together(&host, "Rooms open faster.");
    let (motion, _) = the_one_ask(&host);
    let alone = [step(CHAT, CALLS_THIS_CHAT, LIVE_OLDER, &[])];
    assert_eq!(programs_asked_for(&motion), alone);
}

#[test]
fn a_program_that_needs_the_seat_it_takes_lands_after_nothing() {
    let host = follows();
    let takes = TAKES_A_SEAT_IT_NEEDS_AND_CALLS;
    arrives(&host, 1, chat(takes, Params::Kept), takes);
    hears_they_go_together(&host, "Rooms open faster.");
    let (motion, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&motion), [seated(takes, &[])]);
}

#[test]
fn a_seat_nobody_fills_is_given_by_the_same_vote_and_who_asks_there_lands_after_it() {
    let host = follows();
    a_seat_and_who_asks_there(&host);
    hears_they_go_together(&host, "Rooms open faster.");
    both_are_asked_for(&host);
}

#[test]
fn an_office_nobody_fills_waits_for_a_person_who_is_told_and_who_asks_there_waits_with_it() {
    for host in [follows, automatic] {
        let host = host();
        arrives(&host, 1, board(ASKS_THAT_SEAT), ASKS_THAT_SEAT);
        let takes = chat(FILLS_A_NEW_ROLE, Params::Kept);
        arrives(&host, 2, takes, FILLS_A_NEW_ROLE);
        hears_they_go_together(&host, "Rooms open faster.");
        assert_eq!(told_and_not_asked(&host), [(RING, Some(Strength::Alert))]);
        let State::Review { why, .. } = stands(&host, 2) else {
            panic!("{:?}", stands(&host, 2));
        };
        assert!(why.contains(SEAT), "{why}");
        new_code_of_release_lands(&host);
        assert_eq!(told_and_not_asked(&host), []);
    }
}

#[test]
fn what_only_a_person_can_choose_is_told_once_and_asked_of_nobody() {
    for (undone, code, says) in [
        (Some(NEW), NEW, "It was undone here"),
        (None, BREAKS, "! "),
        (None, CALLS_GONE, GONE),
    ] {
        let host = follows();
        UNDONE.set(undone);
        arrives(&host, 1, chat(code, Params::Kept), code);
        hears_they_go_together(&host, "Rooms open faster.");
        assert_eq!(told_and_not_asked(&host), [(RING, Some(Strength::Alert))]);
        let State::Review { why, .. } = stands(&host, 1) else {
            panic!("{:?}", stands(&host, 1));
        };
        assert!(why.contains(says), "{why}");
        assert!(worded(&host, 1).unwrap().body.contains(&why), "{why}");

        new_code_of_release_lands(&host);
        assert_eq!(told_and_not_asked(&host), []);
        hears_they_go_together(&host, "Said again.");
        assert_eq!(told_and_not_asked(&host), []);

        let refused = run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        let hands_over = format!("Set of {CHAT} to code {}", abi::hex(code.digest()));
        assert!(refused.message.contains(&hands_over), "{refused}");
    }
}

#[test]
fn a_release_held_back_goes_into_the_vote_once_nothing_holds_it() {
    let host = follows();
    UNDONE.set(Some(NEW));
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(told_and_not_asked(&host), [(RING, Some(Strength::Alert))]);
    assert_eq!(coming(&host).waiting, [1].into());
    UNDONE.set(None);
    chat_is_scheduled(&host, LIVE, HOLDER);
    let (motion, _) = the_one_ask(&host);
    let only = [step(CHAT, NEW, LIVE, &[])];
    assert_eq!(programs_asked_for(&motion), only);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
}

#[test]
fn a_release_that_takes_an_office_goes_into_the_vote_once_another_program_fills_it() {
    let host = follows();
    let takes = chat(FILLS_A_NEW_ROLE, Params::Kept);
    arrives(&host, 1, takes, FILLS_A_NEW_ROLE);
    hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(told_and_not_asked(&host), [(RING, Some(Strength::Alert))]);
    let filled = Env {
        roles: MockHost::roles_and(roles(), SEAT, BOARD),
        ..base().from_program(SUBSCRIPTIONS, None)
    };
    let ended = programs::ChangeEnded {
        height: 1,
        program: BOARD.into(),
        unlanded: None,
    };
    let ended = programs_says(BOARD, ENDED_KIND, abi::encode(&ended));
    run(&host, filled, ended).unwrap();
    let (motion, _) = the_one_ask(&host);
    let only = [step(CHAT, FILLS_A_NEW_ROLE, LIVE_OLDER, &[])];
    assert_eq!(programs_asked_for(&motion), only);
}

#[test]
fn who_needs_the_new_code_of_an_app_is_told_of_only_where_no_release_here_brings_it() {
    let needs_the_new_chat = |host: &MockHost, n: u64| {
        arrives(host, n, board(CALLS_NEWER_CHAT), CALLS_NEWER_CHAT);
        hears_they_go_together(host, "Boards keep their order.");
    };
    let host = follows();
    needs_the_new_chat(&host, 1);
    assert_eq!(told_and_not_asked(&host), [(RING, Some(Strength::Alert))]);

    let host = follows();
    arrives(&host, 1, chat(BREAKS, Params::Changed), BREAKS);
    needs_the_new_chat(&host, 2);
    assert_eq!(told_and_not_asked(&host), []);
    assert_eq!(stands(&host, 2), State::ReadyToSet);
}

/// board's release needs chat's, which may be older than what runs, and the web app's comes with them.
/// Answers what valset is asked, each with the number release knows its answer by.
fn asks_for_what_may_be_older(host: &MockHost) -> Vec<(u64, validators_role::Op)> {
    came_by_hand(host, LIVE_OLDER);
    arrives(host, 1, board(CALLS_THIS_CHAT), CALLS_THIS_CHAT);
    arrives(host, 2, chat(NEW, Params::Kept), NEW);
    arrives(host, 3, web(WEB_APP), WEB_APP);
    hears_they_go_together(host, "Rooms open faster.");
    let sent = sent_to(&host.take_emitted(), "valset").into_iter();
    sent.map(|(seq, op)| (seq, decoded(&op).unwrap())).collect()
}

fn motion_and_note(asked: &validators_role::Op) -> (&Motion, &str) {
    match asked {
        validators_role::Op::Propose { motion, note, .. } => (motion, note),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_may_be_older_is_asked_for_in_a_vote_of_its_own_with_what_needs_it() {
    let host = follows();
    let asked = asks_for_what_may_be_older(&host);
    let [(_, newer), (_, maybe_older)] = asked.as_slice() else {
        panic!("two asks: {asked:?}");
    };
    let (motion, note) = motion_and_note(newer);
    assert!(!matches!(motion, Motion::Role { .. }), "{motion:?}");
    assert_eq!(note, "Rooms open faster.");
    let (motion, note) = motion_and_note(maybe_older);
    let both = [
        step(BOARD, CALLS_THIS_CHAT, LIVE, &[CHAT]),
        step(CHAT, NEW, LIVE_OLDER, &[]),
    ];
    assert_eq!(programs_asked_for(motion), both);
    let lines: Vec<&str> = note.lines().collect();
    let [warns, why, says] = lines.as_slice() else {
        panic!("{note}");
    };
    assert!(warns.contains("may be older"), "{warns}");
    let of_chat = format!("{CHAT}: The workspace it came from never released what runs here");
    assert!(why.starts_with(&of_chat), "{why}");
    assert_eq!(*says, "Rooms open faster.");

    assert_eq!(coming(&host).asked, [1, 2, 3].into());
    hears_they_go_together(&host, "Said again.");
    new_code_of_release_lands(&host);
    assert_eq!(told_and_not_asked(&host), []);
}

#[test]
fn a_vote_the_validators_program_refused_is_asked_for_again_and_the_other_stands() {
    let host = follows();
    let asked = asks_for_what_may_be_older(&host);
    let [_, (seq, maybe_older)] = asked.as_slice() else {
        panic!("two asks: {asked:?}");
    };
    let nobody = Error::new(code::UNSUPPORTED, "nothing fills the approvals role");
    replied(&host, *seq, Outcome::Rejected(nobody));
    assert_eq!(coming(&host).asked, [3].into());
    assert!(coming(&host).refused.is_some());
    the_validators_program_changes(&host);
    let again = asked_of_the_validators(&host);
    assert_eq!(again.as_slice(), std::slice::from_ref(maybe_older));
    assert_eq!(coming(&host).refused, None);
}

#[test]
fn what_may_be_older_is_asked_for_too_where_an_automatic_channel_may_not_set_it() {
    let host = automatic();
    MAY_UPDATE.set(false);
    LIVE_CODE.set(LIVE);
    came_by_hand(&host, LIVE_OLDER);
    arrives(&host, 1, board(CALLS_THIS_CHAT), CALLS_THIS_CHAT);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    hears_they_go_together(&host, "Boards keep their order.");
    let (motion, note) = the_one_ask(&host);
    let only = [step(BOARD, CALLS_THIS_CHAT, LIVE_OLDER, &[])];
    assert_eq!(programs_asked_for(&motion), only);
    assert!(note.contains("may be older"), "{note}");
}

#[test]
fn what_may_be_older_and_needs_newer_rules_is_asked_for_as_those_begin() {
    let host = follows();
    came_by_hand(&host, LIVE_OLDER);
    arrives(&host, 1, chat(OF_NEWER_RULES, Params::Kept), OF_NEWER_RULES);
    hears_they_go_together(&host, "");
    assert_eq!(asked_to_begin(&host), [newer_rules()]);
    newer_rules_begin(&host);
    let (motion, note) = the_one_ask(&host);
    let only = [step(CHAT, OF_NEWER_RULES, LIVE_OLDER, &[])];
    assert_eq!(programs_asked_for(&motion), only);
    assert!(note.contains("may be older"), "{note}");
}

#[test]
fn new_code_of_release_asks_for_what_the_code_before_it_left_out() {
    let host = follows();
    UNDONE.set(Some(TAKES_A_SEAT));
    a_seat_and_who_asks_there(&host);
    hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(asked_of_the_validators(&host), []);
    let rows = host.exec(base());
    for held in crate::state::HELD_FOR.all(&rows).unwrap() {
        crate::state::HELD_FOR.remove(&rows, &held);
    }

    UNDONE.set(None);
    for asks_anew in [true, false] {
        new_code_of_release_lands(&host);
        match asks_anew {
            true => both_are_asked_for(&host),
            false => assert_eq!(asked_of_the_validators(&host), []),
        }
    }
}

const AS_ONE: u64 = Version::AsOne as u64;

/// chat and board run older code, and their channel is automatic.
fn automatic() -> MockHost {
    let host = follows();
    RULES.set(AS_ONE);
    MAY_UPDATE.set(true);
    BOARD_CODE.set(Some(LIVE_OLDER));
    run(&host, by_the_vote(), settings(true, RING)).unwrap();
    host
}

/// As [`automatic`], and board's release has come and needs chat's.
fn installs_by_itself() -> MockHost {
    let host = automatic();
    arrives(&host, 1, board(CALLS_THIS_CHAT), CALLS_THIS_CHAT);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    host.take_emitted();
    host
}

fn set_by_release(sent: &[Emitted]) -> Vec<Change> {
    let ops = sent_to(sent, "programs").into_iter();
    let scheduled = ops.filter_map(|(_, op)| match decoded(&op).unwrap() {
        programs::Op::Schedule { changes, .. } => Some(changes),
        _ => None,
    });
    scheduled.flatten().map(|step| step.change).collect()
}

#[test]
fn what_waits_for_the_vote_goes_in_by_itself_as_its_channel_turns_automatic() {
    let follows_it = Op::Follow {
        link: LINK,
        channel: STABLE.into(),
        auto: true,
        ring: Some(RING),
    };
    for turns_it_on in [settings(true, RING), follows_it] {
        let host = follows();
        arrives(&host, 1, chat(NEW, Params::Kept), NEW);
        arrives(&host, 2, web(WEB_APP), WEB_APP);
        hears_they_go_together(&host, "Rooms open faster.");
        assert!(matches!(the_one_ask(&host).0, Motion::Together(_)));
        MAY_UPDATE.set(true);
        run(&host, by_the_vote(), turns_it_on).unwrap();
        let sent = host.take_emitted();
        assert_eq!(set_by_release(&sent), [sets(CHAT, NEW)]);
        assert_eq!(
            sent_to(&sent, "valset"),
            [],
            "the web app is asked for already"
        );
        assert_eq!(stands(&host, 2), State::ReadyToSet);
    }
}

#[test]
fn what_waits_stays_with_the_vote_on_an_automatic_channel_until_release_may_set_it() {
    let host = follows();
    arrives(&host, 1, board(NEW), NEW);
    hears_they_go_together(&host, "Rooms open faster.");
    the_one_ask(&host);
    run(&host, by_the_vote(), settings(true, RING)).unwrap();
    let sent = host.take_emitted();
    assert_eq!(set_by_release(&sent), []);
    assert_eq!(told(&sent_to(&sent, ATTRIBUTION)), []);
    let asks_to_be_let = sent_to(&sent, "valset");
    assert_eq!(asks_to_be_let.len(), 1, "board is asked for already");
    assert_eq!(stands(&host, 1), State::ReadyToSet);

    MAY_UPDATE.set(true);
    let its_right = [(HOLDER, vec![]), (OWN, vec![sets(BOARD, NEW)])];
    for (account, goes_in) in its_right {
        let lets = announced(
            programs::PROGRAM.to_owned(),
            LET_UPDATE_KIND,
            abi::encode(&account),
        );
        release_hears(&host, lets);
        let sent = host.take_emitted();
        assert_eq!(set_by_release(&sent), goes_in, "account {account}");
        assert_eq!(sent_to(&sent, "valset"), []);
    }
}

#[test]
fn what_an_automatic_channel_left_to_the_vote_goes_in_as_new_code_of_release_lands() {
    let each = [(false, vec![]), (true, vec![sets(CHAT, NEW)])];
    for (is_automatic, goes_in) in each {
        let host = follows();
        MAY_UPDATE.set(true);
        arrives(&host, 1, chat(NEW, Params::Kept), NEW);
        hears_they_go_together(&host, "Rooms open faster.");
        the_one_ask(&host);
        if is_automatic {
            crate::state::AUTO.insert(&host.exec(base()), &(LINK, STABLE.to_owned()));
        }
        new_code_of_release_lands(&host);
        let sent = host.take_emitted();
        assert_eq!(set_by_release(&sent), goes_in);
        assert_eq!(sent_to(&sent, "valset"), []);
    }
}

#[test]
fn what_may_be_older_stays_with_its_vote_as_its_channel_turns_automatic() {
    let host = follows();
    asks_for_what_may_be_older(&host);
    MAY_UPDATE.set(true);
    run(&host, by_the_vote(), settings(true, RING)).unwrap();
    let sent = host.take_emitted();
    assert_eq!(set_by_release(&sent), []);
    assert_eq!(told(&sent_to(&sent, ATTRIBUTION)), []);
    assert_eq!(sent_to(&sent, "valset"), []);
    assert_eq!(stands(&host, 2), State::ReadyToSet);
    chat_is_scheduled(&host, NEW, HOLDER);
    let needs_chats = set_by_release(&host.take_emitted());
    assert_eq!(needs_chats, [sets(BOARD, CALLS_THIS_CHAT)]);
}

#[test]
fn what_a_person_was_told_of_is_told_once_though_its_channel_turns_automatic() {
    let host = follows();
    UNDONE.set(Some(NEW));
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "");
    assert_eq!(told_and_not_asked(&host), [(RING, Some(Strength::Alert))]);
    MAY_UPDATE.set(true);
    run(&host, by_the_vote(), settings(true, RING)).unwrap();
    assert_eq!(told_and_not_asked(&host), []);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    assert!(coming(&host).waiting.is_empty());
}

#[test]
fn a_release_that_waits_for_one_nobody_could_be_asked_for_is_told_of() {
    let host = automatic();
    a_seat_and_who_asks_there(&host);
    hears_they_go_together(&host, "Rooms open faster.");
    let sent = host.take_emitted();
    assert_eq!(alerts(&sent), 0);
    let asked = sent_to(&sent, "valset");
    let nobody = Error::new(code::UNSUPPORTED, "nothing fills the approvals role");
    replied(&host, asked[0].0, Outcome::Rejected(nobody));
    for (_, payload) in booked(&host) {
        run(&host, own_run(), decoded(&payload).unwrap()).unwrap();
    }
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    assert_eq!(alerts(&host.take_emitted()), 1);
    assert!(coming(&host).refused.is_some());
    arrives(&host, 3, board(CALLS_GONE), CALLS_GONE);
    assert_eq!(
        coming(&host).refused,
        None,
        "what is asked for next holds more"
    );
}

#[test]
fn a_release_held_only_for_what_an_update_ends_is_told_to_nobody() {
    let host = automatic();
    RULES.set(IN_FORCE);
    for (n, needs) in [(1, CALLS_THIS_CHAT), (2, OF_NEWER_RULES)] {
        arrives(&host, n, board(needs), needs);
        assert!(matches!(stands(&host, n), State::Review { .. }));
        assert_eq!(told(&sent_to(&host.take_emitted(), ATTRIBUTION)), []);
    }
}

#[test]
fn releases_that_need_each_other_install_all_or_none_where_the_channel_is_automatic() {
    let host = installs_by_itself();
    arrives(
        &host,
        2,
        chat(CALLS_THIS_BOARD, Params::Kept),
        CALLS_THIS_BOARD,
    );
    let sent = host.take_emitted().into_iter();
    let sent = sent.filter(|sent| sent.message.target == "programs");
    let sent = sent.map(|sent| {
        let its_refusal_undoes_the_others = !sent.message.reply;
        assert!(its_refusal_undoes_the_others);
        decoded::<programs::Op>(&sent.message.payload).unwrap()
    });
    let at = base().height + programs::NOTICE;
    let set = |step: programs::Step| programs::Op::Schedule {
        blocks: programs::NOTICE,
        changes: vec![step],
    };
    let both = [
        set(step(BOARD, CALLS_THIS_CHAT, LIVE_OLDER, &[CHAT])),
        set(step(CHAT, CALLS_THIS_BOARD, LIVE_OLDER, &[BOARD])),
    ];
    assert_eq!(sent.collect::<Vec<_>>(), both);
    assert_eq!(stands(&host, 1), State::Scheduled { at });
    assert_eq!(stands(&host, 2), State::Scheduled { at });

    chat_ends(&host, (at, CALLS_THIS_BOARD), Some(trapped()));
    let why = "its init trapped".to_owned();
    assert_eq!(stands(&host, 2), State::NotLanded { why });
}

#[test]
fn who_asks_at_a_seat_installs_by_itself_once_the_vote_gave_it() {
    let host = automatic();
    a_seat_and_who_asks_there(&host);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    assert_eq!(stands(&host, 2), State::ReadyToSet);
    hears_they_go_together(&host, "Rooms open faster.");
    let (motion, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&motion), [seated(TAKES_A_SEAT, &[])]);

    let filled = Env {
        roles: MockHost::roles_and(roles(), SEAT, CHAT),
        ..base().from_program(SUBSCRIPTIONS, None)
    };
    run(&host, filled, chat_ended((1, TAKES_A_SEAT), None)).unwrap();
    let Some(programs::Op::Schedule { changes, .. }) = set_sent(&host) else {
        panic!("who asks there is put in");
    };
    assert_eq!(changes[0].change, sets(BOARD, ASKS_THAT_SEAT));
}

#[test]
fn an_update_that_installs_by_itself_asks_nobody_to_let_its_code_do_more_on_computers() {
    let host = automatic();
    arrives(&host, 1, chat(CALLS_OUT, Params::Kept), CALLS_OUT);
    let sent = host.take_emitted();
    let mut to_halo = sent_to(&sent, "halo");
    let (seq, set) = sent_to(&sent, "programs").remove(0);
    let at = took(&host, seq, &set);
    assert_eq!(stands(&host, 1), State::Scheduled { at });
    hears_they_go_together(&host, "Links show a picture.");
    assert_eq!(asked_of_the_validators(&host), []);
    chat_ends(&host, (at, CALLS_OUT), None);
    assert_eq!(stands(&host, 1), State::Landed);
    to_halo.extend(sent_to(&host.take_emitted(), "halo"));
    assert!(to_halo.is_empty(), "{to_halo:?}");
}

#[test]
fn releases_that_need_each_other_go_in_by_themselves_once_the_vote_brought_what_they_need() {
    let host = automatic();
    let ours = ::program::schema::interface::<Release>();
    let [one, other] = [1, 2].map(|n| format!("{BOARD}-{n}"));
    let calls_both = vec![
        (Callee::Program(other.clone()), &ours),
        (Callee::Role(SEAT.into()), &ours),
    ];
    let calls_back = vec![(Callee::Program(one.clone()), &ours)];
    let seat = needs(&[], &[SEAT]);
    let modules = [
        (one, module_declaring(&ours, Some(calls_both), seat)),
        (other, module_declaring(&ours, Some(calls_back), None)),
    ];
    let mut came = Vec::new();
    for (n, (name, body)) in (1..).zip(modules) {
        let blob = BlobId::Sha256([100 + n; 32]);
        let kind = programs::CODE_KIND.to_owned();
        let code = abi::Blob { kind, body };
        host.borrow_mut().blobs.insert(blob, code);
        came.push((name, blob));
    }
    let takes = chat(TAKES_A_SEAT, Params::Kept);
    arrives(&host, 1, takes, TAKES_A_SEAT);
    for (n, (name, blob)) in (2..).zip(&came) {
        let what = What::Program {
            name: name.clone(),
            code: Code {
                blob: *blob,
                len: LEN,
            },
            params: Params::Kept,
        };
        arrives(&host, n, what, *blob);
    }
    assert_eq!(set_sent(&host), None);
    assert_eq!(coming(&host).waiting, [1].into());
    for n in [2, 3] {
        assert!(matches!(stands(&host, n), State::Review { .. }));
    }

    let filled = Env {
        roles: MockHost::roles_and(roles(), SEAT, CHAT),
        ..base().from_program(SUBSCRIPTIONS, None)
    };
    run(&host, filled, chat_ended((1, TAKES_A_SEAT), None)).unwrap();
    let at = base().height + programs::NOTICE;
    for n in [2, 3] {
        assert_eq!(stands(&host, n), State::Scheduled { at });
    }
}

#[test]
fn releases_two_channels_brought_that_only_one_vote_could_bring_are_told_of() {
    const PREVIEW: &str = "preview";
    let host = installs_by_itself();
    RULES.set(AS_ONE - 1);
    follow(&host, PREVIEW, true);
    let issued = [STABLE, PREVIEW].map(|channel| release_of(channel, 0));
    let runs = (LINK, abi::encode(&LIVE_OLDER));
    crate::state::ORIGINS.put(
        &host.exec(base()),
        &runs,
        &Origin::Released(issued.to_vec()),
    );
    host.take_emitted();
    let release = released(PREVIEW, chat(CALLS_THIS_BOARD, Params::Kept));
    arrive(&host, &peer(THEIRS), release).unwrap();
    fetched_at(&host, 2, CALLS_THIS_BOARD);
    let relations = told(&sent_to(&host.take_emitted(), ATTRIBUTION));
    assert!(
        relations
            .iter()
            .any(|(whom, strength)| *whom == RING && strength.is_some())
    );
    let State::Review { why, .. } = stands(&host, 2) else {
        panic!("it stays held: {:?}", stands(&host, 2));
    };
    let says = format!("together with {BOARD}, which another channel brings");
    assert!(why.contains(&says), "{why}");
}

/// chat fills the seat already, by code that does not implement its trait yet, and board's release asks
/// there by it. `chats` is chat's release, which needs board's.
fn who_asks_by_a_trait_and_who_implements_it(chats: BlobId) -> MockHost {
    let host = automatic();
    arrives(&host, 1, board(ASKS_THAT_SEAT), ASKS_THAT_SEAT);
    let release = Released {
        n: 2,
        ..released(STABLE, chat(chats, Params::Kept))
    };
    arrive(&host, &peer(THEIRS), release).unwrap();
    let carried = last_blob(&host, 2, chats);
    let filled = Env {
        roles: MockHost::roles_and(roles(), SEAT, CHAT),
        ..from_crosspond()
    };
    run(&host, filled, carried).unwrap();
    host
}

#[test]
fn who_implements_a_trait_is_set_before_who_asks_by_it() {
    let host = who_asks_by_a_trait_and_who_implements_it(TAKES_A_SEAT_AND_CALLS_THIS_BOARD);
    let sent = sent_to(&host.take_emitted(), "programs").into_iter();
    let set = sent.map(|(_, op)| match decoded(&op).unwrap() {
        programs::Op::Schedule { changes, .. } => changes[0].change.program().to_owned(),
        other => panic!("{other:?}"),
    });
    assert_eq!(set.collect::<Vec<_>>(), [CHAT, BOARD]);
}

#[test]
fn releases_that_ask_each_other_by_traits_both_only_now_implement_go_by_the_vote() {
    let host = who_asks_by_a_trait_and_who_implements_it(TAKES_A_SEAT_AND_ASKS_THIS_BOARD);
    assert_eq!(set_sent(&host), None);
    assert_eq!(coming(&host).waiting, [1, 2].into());
}

const LARGE_PIECES: u64 = 2;

// A real code's own instructions lie before what it says of itself: in the first of its pieces that a
// walk of it reads, and in the last.
fn large(module: &[u8]) -> Vec<u8> {
    const INSTRUCTIONS: u8 = 10;
    let instructions = vec![0; 2 << 20];
    let (begins, says) = module.split_at(MODULE.len());
    let size = leb(instructions.len());
    [begins, &[INSTRUCTIONS], &size, &instructions, says].concat()
}

const APPS: u64 = 24;

fn app(n: u64) -> (String, BlobId) {
    (format!("{BOARD}-{n}"), BlobId::Sha256([100 + n as u8; 32]))
}

/// Each app here runs older code, and the release of each needs the next one's, the last one's the first.
fn each_app_needs_the_next(host: &MockHost) {
    BOARD_CODE.set(Some(LIVE_OLDER));
    let hold = |code: BlobId, module: &[u8]| {
        let kind = programs::CODE_KIND.to_owned();
        let body = large(module);
        let mut mock = host.borrow_mut();
        mock.blobs.insert(code, abi::Blob { kind, body });
    };
    let ours = ::program::schema::interface::<Release>();
    let older = module_declaring(&before_its_last_query(&ours), Some(Vec::new()), None);
    hold(LIVE_OLDER, &older);
    MOST_PIECES.set(0);
    for n in 1..=APPS {
        let (next, _) = app(n % APPS + 1);
        let calls = vec![(Callee::Program(next), &ours)];
        let (name, blob) = app(n);
        hold(blob, &module_declaring(&ours, Some(calls), None));
        let what = What::Program {
            name,
            code: Code { blob, len: LEN },
            params: Params::Kept,
        };
        arrives(host, n, what, blob);
    }
}

#[test]
fn a_vote_for_more_than_one_run_can_judge_is_asked_for_by_runs_that_each_find_some() {
    let one_run_judges_all = 100_000_000_000;
    let most_read = [one_run_judges_all, 1_000_000_000, 500_000_000, 2].map(|fuel| {
        a_vote_is_asked_for_all_the_apps(fuel);
        MOST_PIECES.get()
    });
    let goes_by_the_limit = most_read.is_sorted_by(|more, less| more > less);
    assert!(goes_by_the_limit, "{most_read:?} pieces");
}

fn a_vote_is_asked_for_all_the_apps(fuel: u64) {
    let host = follows();
    FUEL.set(Some(fuel));
    each_app_needs_the_next(&host);
    hears_they_go_together(&host, "Rooms open faster.");
    let (motion, _) = the_one_ask(&host);
    let steps = (1..=APPS).map(|n| {
        let ((name, code), (next, _)) = (app(n), app(n % APPS + 1));
        (name.clone(), step(&name, code, LIVE_OLDER, &[&next]))
    });
    let steps: std::collections::BTreeMap<_, _> = steps.collect();
    let steps: Vec<_> = steps.into_values().collect();
    assert_eq!(programs_asked_for(&motion), steps);
    host.borrow_mut().work = Work::default();
    hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(asked_of_the_validators(&host), []);
    assert_eq!(host.borrow().work.blob_pieces, 0, "all of it was known");
}

#[test]
fn more_releases_that_need_each_other_than_one_run_can_judge_install_by_themselves() {
    let host = automatic();
    each_app_needs_the_next(&host);
    let at = base().height + programs::NOTICE;
    for n in 1..=APPS {
        assert_eq!(stands(&host, n), State::Scheduled { at });
    }
    let most = MOST_PIECES.get();
    assert!(most < APPS * LARGE_PIECES, "{most} pieces");
}

fn knows(host: &MockHost, code: BlobId) -> bool {
    use crate::state::{BREAKS, MEETS, SAYS};
    let rows = host.exec(base());
    let code = abi::encode(&code);
    let breaks = BREAKS.scan(&rows, BREAKS.prefix_of(&code)).unwrap();
    let meets = MEETS.scan(&rows, MEETS.prefix_of(&code)).unwrap();
    SAYS.has(&rows, &code) || !breaks.is_empty() || !meets.is_empty()
}

#[test]
fn what_is_known_of_a_code_is_kept_until_it_neither_runs_nor_waits() {
    let host = follows();
    arrives(&host, 1, board(CALLS_THIS_CHAT), CALLS_THIS_CHAT);
    arrives(&host, 2, chat(CALLS_OUT, Params::Kept), CALLS_OUT);
    hears_they_go_together(&host, "Rooms open faster.");
    for code in [CALLS_THIS_CHAT, CALLS_OUT, LIVE_OLDER] {
        assert!(knows(&host, code), "{code:?}");
    }
    arrives(&host, 3, board(NEW), NEW);
    assert!(!knows(&host, CALLS_THIS_CHAT), "a newer release came");
    REPLACED.set(Some(LIVE_OLDER));
    release_hears(&host, chat_ended((1, CALLS_OUT), None));
    assert!(!knows(&host, LIVE_OLDER), "another code runs in its place");
    assert!(knows(&host, CALLS_OUT));
}

/// Both releases came, release put in neither, and one vote is asked for them.
fn both_go_by_one_vote(host: &MockHost, both: [programs::Step; 2]) {
    assert_eq!(set_sent(host), None);
    hears_they_go_together(host, "Rooms open faster.");
    let (motion, note) = the_one_ask(host);
    assert_eq!(programs_asked_for(&motion), both);
    assert!(note.contains("Rooms open faster."), "{note}");
    for n in [1, 2] {
        assert_eq!(stands(host, n), State::ReadyToSet);
    }
}

#[test]
fn releases_that_need_each_other_go_by_one_vote_where_programs_does_not_land_them_as_one() {
    let host = installs_by_itself();
    RULES.set(AS_ONE - 1);
    arrives(
        &host,
        2,
        chat(CALLS_THIS_BOARD, Params::Kept),
        CALLS_THIS_BOARD,
    );
    let both = [
        step(BOARD, CALLS_THIS_CHAT, LIVE_OLDER, &[CHAT]),
        step(CHAT, CALLS_THIS_BOARD, LIVE_OLDER, &[BOARD]),
    ];
    both_go_by_one_vote(&host, both);
}

#[test]
fn releases_that_need_each_other_go_by_one_vote_where_only_the_vote_may_set_one_of_them() {
    let takes = TAKES_A_SEAT_AND_CALLS_THIS_BOARD;
    for (needs_it, chat_comes_first) in [
        (CALLS_THIS_CHAT, false),
        (CALLS_THIS_CHAT, true),
        (ASKS_THAT_SEAT, false),
        (ASKS_THAT_SEAT, true),
    ] {
        let host = automatic();
        let mut came = vec![
            (board(needs_it), needs_it),
            (chat(takes, Params::Kept), takes),
        ];
        if chat_comes_first {
            came.reverse();
        }
        for (n, (what, blob)) in (1..).zip(came) {
            arrives(&host, n, what, blob);
        }
        let both = [
            step(BOARD, needs_it, LIVE_OLDER, &[CHAT]),
            seated(takes, &[BOARD]),
        ];
        both_go_by_one_vote(&host, both);
    }
}

#[test]
fn a_release_held_here_is_judged_again_by_new_code_of_release() {
    let host = installs_by_itself();
    let lands = host.exec(base());
    moves::begin_again(&lands, crate::upgrade::MOVES, crate::upgrade::WHAT_WAITS);
    crate::upgrade::carry_on(&lands).unwrap();
    assert_eq!(booked(&host), [judges(1)]);
}

#[test]
fn a_release_held_for_one_that_does_not_fit_beside_it_either_goes_on_waiting() {
    let host = installs_by_itself();
    UNDONE.set(Some(CALLS_THIS_BOARD));
    arrives(
        &host,
        2,
        chat(CALLS_THIS_BOARD, Params::Kept),
        CALLS_THIS_BOARD,
    );
    assert_eq!(set_sent(&host), None);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    assert!(matches!(stands(&host, 2), State::Review { .. }));
}

#[test]
fn the_word_that_comes_before_the_bytes_is_kept_until_the_last_of_them_is_here() {
    let host = follows();
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    let last = released(STABLE, board(NEW));
    arrive(&host, &peer(THEIRS), last).unwrap();
    hears_the_word(&host, "Rooms open faster.");
    assert_eq!(coming(&host).on_the_way, [2].into());
    fetched_at(&host, 2, NEW);
    let (motion, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&motion).len(), 2);
}

#[test]
fn a_release_after_the_word_waits_for_the_next_word_and_the_same_vote_is_not_asked_twice() {
    let host = follows();
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "");
    let (first, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&first).len(), 1);
    hears_they_go_together(&host, "Said again.");
    assert_eq!(asked_of_the_validators(&host), []);
    arrives(&host, 2, board(NEW), NEW);
    assert_eq!(asked_of_the_validators(&host), []);
    assert_eq!(coming(&host).says, None);
    hears_they_go_together(&host, "");
    let (second, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&second).len(), 2);
}

fn both_wait_for_the_vote() -> MockHost {
    let host = follows();
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    arrives(&host, 2, board(NEW), NEW);
    host
}

fn both_over(chats: BlobId) -> [programs::Step; 2] {
    [step(BOARD, NEW, LIVE, &[]), step(CHAT, NEW, chats, &[])]
}

#[test]
fn as_other_code_lands_under_an_open_vote_its_update_is_asked_for_over_that_code() {
    let host = both_wait_for_the_vote();
    hears_they_go_together(&host, "");
    let (motion, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&motion), both_over(LIVE_OLDER));
    let at = chat_is_scheduled(&host, LIVE, HOLDER);
    assert_eq!(asked_of_the_validators(&host), []);
    chat_ends(&host, (at, LIVE), None);
    let (motion, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&motion), both_over(LIVE));
    chat_ends(&host, (at, LIVE), None);
    assert_eq!(asked_of_the_validators(&host), []);
}

#[test]
fn a_vote_over_code_that_was_still_to_land_is_not_asked_for_again_as_it_does() {
    let host = both_wait_for_the_vote();
    let at = chat_is_scheduled(&host, LIVE, HOLDER);
    hears_they_go_together(&host, "");
    let (motion, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&motion), both_over(LIVE));
    chat_ends(&host, (at, LIVE), None);
    assert_eq!(asked_of_the_validators(&host), []);
}

#[test]
fn a_release_that_lands_under_an_open_vote_leaves_that_vote_to_bring_the_rest() {
    let host = both_wait_for_the_vote();
    hears_they_go_together(&host, "");
    the_one_ask(&host);
    let at = chat_is_scheduled(&host, NEW, HOLDER);
    chat_ends(&host, (at, NEW), None);
    assert_eq!(asked_of_the_validators(&host), []);
    assert_eq!(stands(&host, 1), State::Landed);
    assert_eq!(stands(&host, 2), State::ReadyToSet);
}

#[test]
fn a_release_whose_change_waits_is_asked_of_nobody_before_that_was_heard_either() {
    let host = both_wait_for_the_vote();
    let at = base().height + programs::NOTICE;
    WAITING.set(Some((at, NEW, HOLDER)));
    hears_they_go_together(&host, "");
    let (motion, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&motion), [step(BOARD, NEW, LIVE, &[])]);
    assert_eq!(stands(&host, 1), State::Scheduled { at });
}

#[test]
fn a_web_app_is_asked_for_anew_over_the_one_put_in_its_place_meanwhile() {
    let host = follows();
    arrives(&host, 1, web(WEB_APP), WEB_APP);
    hears_they_go_together(&host, "");
    let over = |served: BlobId| {
        let previous = Some(served);
        Motion::WebUpdate(WebUpdate {
            previous,
            archive: WEB_APP,
        })
    };
    assert_eq!(the_one_ask(&host).0, over(SERVED));
    SERVES.set(PUBLISHED);
    let served = Adopted::Web(Web {
        archive: PUBLISHED,
        before: None,
    });
    hears_adopted(&host, &served);
    assert_eq!(the_one_ask(&host).0, over(PUBLISHED));
    hears_adopted(&host, &served);
    assert_eq!(asked_of_the_validators(&host), []);
}

#[test]
fn a_core_is_asked_for_anew_after_another_one_chosen_meanwhile() {
    let host = follows();
    a_core_comes(&host, IN_FORCE + 1);
    hears_they_go_together(&host, "");
    let after = |previous: u64| {
        Motion::CoreUpdate(Open::of(&CoreUpdate {
            previous,
            platforms: voted(NEW, LIVE).platforms,
            source: Later(None),
        }))
    };
    assert_eq!(the_one_ask(&host).0, after(DECISIONS));
    DECIDED.set(DECISIONS + 1);
    hears_adopted(&host, &Adopted::Core(voted(NEW, OTHER)));
    assert_eq!(the_one_ask(&host).0, after(DECISIONS + 1));
}

#[test]
fn what_an_earlier_build_asked_for_is_asked_once_more_as_new_code_of_release_lands() {
    let host = both_wait_for_the_vote();
    hears_they_go_together(&host, "");
    the_one_ask(&host);
    for n in [1, 2] {
        crate::state::ASKED_OVER.remove(&host.exec(base()), &n);
    }
    new_code_of_release_lands(&host);
    let (motion, _) = the_one_ask(&host);
    assert_eq!(programs_asked_for(&motion), both_over(LIVE_OLDER));
    new_code_of_release_lands(&host);
    assert_eq!(asked_of_the_validators(&host), []);
}

#[test]
fn a_vote_says_every_word_of_what_it_holds_and_none_of_what_landed() {
    let host = follows();
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(the_one_ask(&host).1, "Rooms open faster.");
    arrives(&host, 2, web(WEB_APP), WEB_APP);
    hears_they_go_together(&host, "Pages load at once.");
    let both = "Pages load at once.\nRooms open faster.";
    assert_eq!(the_one_ask(&host).1, both);
    let at = chat_is_scheduled(&host, NEW, HOLDER);
    chat_ends(&host, (at, NEW), None);
    host.take_emitted();
    arrives(&host, 3, board(NEW), NEW);
    hears_they_go_together(&host, "Boards keep their order.");
    let left = "Boards keep their order.\nPages load at once.";
    assert_eq!(the_one_ask(&host).1, left);
}

#[test]
fn a_word_said_again_before_anything_newer_came_is_the_one_the_vote_says() {
    let host = follows();
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(the_one_ask(&host).1, "Rooms open faster.");
    let last = Released {
        n: 2,
        ..released(STABLE, board(NEW))
    };
    arrive(&host, &peer(THEIRS), last).unwrap();
    hears_the_word(&host, "Boards open faster.");
    hears_the_word(&host, "Boards keep their order.");
    fetched_at(&host, 2, NEW);
    let both = "Boards keep their order.\nRooms open faster.";
    assert_eq!(the_one_ask(&host).1, both);
}

#[test]
fn a_release_whose_set_was_taken_back_waits_with_its_own_word() {
    let host = follows();
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "Rooms open faster.");
    let at = chat_is_scheduled(&host, NEW, HOLDER);
    let taken_back = Why::Cancelled { by: Some(HOLDER) };
    chat_ends(&host, (at, NEW), Some(taken_back));
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    arrives(&host, 2, board(NEW), NEW);
    hears_they_go_together(&host, "Boards keep their order.");
    let both = "Boards keep their order.\nRooms open faster.";
    assert_eq!(the_one_ask(&host).1, both);
}

#[test]
fn a_core_nothing_was_said_of_is_asked_for_by_its_own_note_and_not_by_what_was_left_out() {
    let host = follows();
    a_core_comes(&host, IN_FORCE + 1);
    hears_the_word(&host, "");
    arrives(&host, 2, chat(OF_NEWER_RULES, Params::Kept), OF_NEWER_RULES);
    hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(coming(&host).asked, [1].into());
    let core_note = released(STABLE, core(IN_FORCE + 1, NEW, LIVE)).note;
    let [rules, core] = asked_of_the_validators(&host).try_into().unwrap();
    assert!(matches!(
        rules,
        validators_role::Op::Propose {
            motion: Motion::Begin(_),
            ..
        }
    ));
    let validators_role::Op::Propose { note, .. } = core else {
        panic!("{core:?}");
    };
    assert_eq!(note, core_note);
}

#[test]
fn a_publisher_from_before_that_word_has_its_releases_asked_for_as_they_come() {
    let host = follows();
    let by_hand = Op::Follow {
        link: OLDER_LINK,
        channel: STABLE.into(),
        auto: false,
        ring: Some(RING),
    };
    run(&host, signed(HOLDER), by_hand).unwrap();
    let older = Origin::Released(vec![release_of(STABLE, 0)]);
    let live = (OLDER_LINK, abi::encode(&LIVE_OLDER));
    crate::state::ORIGINS.put(&host.exec(base()), &live, &older);
    host.take_emitted();
    let release = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &over(OLDER_LINK), release).unwrap();
    fetched(&host);
    let (motion, _) = the_one_ask(&host);
    let only = [step(CHAT, NEW, LIVE_OLDER, &[])];
    assert_eq!(programs_asked_for(&motion), only);
}

#[test]
fn a_release_kept_out_takes_the_ones_that_need_it_with_it_until_that_program_changes() {
    let host = follows();
    UNDONE.set(Some(NEW));
    arrives(&host, 1, board(CALLS_THIS_CHAT), CALLS_THIS_CHAT);
    arrives(&host, 2, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "");
    assert_eq!(told_and_not_asked(&host), [(RING, Some(Strength::Alert))]);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    assert!(matches!(stands(&host, 2), State::Review { .. }));
    assert_eq!(coming(&host).waiting, [1, 2].into());
    chat_is_scheduled(&host, LIVE, HOLDER);
    let (motion, _) = the_one_ask(&host);
    let asked = programs_asked_for(&motion);
    let names: Vec<&str> = asked.iter().map(|step| step.change.program()).collect();
    assert_eq!(names, [BOARD]);
}

fn newer_rules_begin(host: &MockHost) {
    RULES.set(IN_FORCE + 1);
    let begun = Activation {
        version: IN_FORCE + 1,
        from: 1,
    };
    hears_adopted(host, &Adopted::Rules(begun));
}

#[test]
fn code_that_needs_newer_rules_is_asked_for_as_those_begin() {
    let host = follows();
    arrives(&host, 1, chat(OF_NEWER_RULES, Params::Kept), OF_NEWER_RULES);
    hears_they_go_together(&host, "");
    assert_eq!(asked_to_begin(&host), [newer_rules()]);
    newer_rules_begin(&host);
    let (motion, _) = the_one_ask(&host);
    let only = [step(CHAT, OF_NEWER_RULES, LIVE_OLDER, &[])];
    assert_eq!(programs_asked_for(&motion), only);
}

fn newer_rules() -> Begin {
    Begin {
        previous: Activation {
            version: IN_FORCE,
            from: 1,
        },
        version: IN_FORCE + 1,
    }
}

fn later_rules() -> Begin {
    Begin {
        version: IN_FORCE + 2,
        ..newer_rules()
    }
}

fn people_are_asked_for(motion: &Motion, by: AccountNumber) {
    let asked = Request {
        by,
        note: String::new(),
        waits_on: Vec::new(),
        declined: Vec::new(),
    };
    RULES_ASKED.set(Some(VoteStands {
        id: Vec::new(),
        motion: Some(Open::of(motion)),
        voters: Vec::new(),
        from: None,
        asked: Some(asked),
        passed: None,
    }));
}

/// The rules release has people asked for, which valset keeps from then on.
fn asked_to_begin(host: &MockHost) -> Vec<Begin> {
    let asked = asked_of_the_validators(host).into_iter();
    let begins = asked.map(|asked| match asked {
        validators_role::Op::Propose {
            motion: Motion::Begin(begin),
            ..
        } => {
            people_are_asked_for(&Motion::Begin(begin), OWN);
            begin
        }
        other => panic!("{other:?}"),
    });
    begins.collect()
}

#[test]
fn the_rules_that_releases_wait_for_are_asked_of_the_validators_once() {
    let host = automatic();
    RULES.set(IN_FORCE);
    arrives(&host, 1, chat(OF_NEWER_RULES, Params::Kept), OF_NEWER_RULES);
    assert_eq!(asked_to_begin(&host), [newer_rules()]);
    arrives(&host, 2, board(OF_NEWER_RULES), OF_NEWER_RULES);
    assert!(matches!(stands(&host, 2), State::Review { .. }));
    assert_eq!(asked_to_begin(&host), []);
}

#[test]
fn releases_that_wait_for_the_vote_have_the_newest_rules_among_them_asked_for() {
    let host = follows();
    arrives(&host, 1, chat(OF_LATER_RULES, Params::Kept), OF_LATER_RULES);
    arrives(&host, 2, board(OF_NEWER_RULES), OF_NEWER_RULES);
    hears_they_go_together(&host, "");
    assert_eq!(asked_to_begin(&host), [later_rules()]);
}

#[test]
fn older_rules_are_asked_for_only_once_nothing_here_waits_for_the_newer_ones() {
    let host = automatic();
    RULES.set(IN_FORCE);
    arrives(&host, 1, chat(OF_LATER_RULES, Params::Kept), OF_LATER_RULES);
    assert_eq!(asked_to_begin(&host), [later_rules()]);
    arrives(&host, 2, board(OF_LATER_RULES), OF_LATER_RULES);
    arrives(&host, 3, chat(OF_NEWER_RULES, Params::Kept), OF_NEWER_RULES);
    assert_eq!(stands(&host, 1), State::Superseded);
    assert_eq!(asked_to_begin(&host), []);
    arrives(&host, 4, board(OF_NEWER_RULES), OF_NEWER_RULES);
    assert_eq!(stands(&host, 2), State::Superseded);
    assert_eq!(asked_to_begin(&host), [newer_rules()]);
}

#[test]
fn rules_somebody_else_had_people_asked_for_are_left_to_them_unless_they_are_too_old() {
    let upgrade = Motion::Upgrade(Upgrade {
        previous: newer_rules().previous,
        next: Activation {
            version: newer_rules().version,
            from: 5,
        },
    });
    let newer = Motion::Begin(newer_rules());
    let later = Motion::Begin(later_rules());
    for (theirs, needs, asks) in [
        (&newer, OF_NEWER_RULES, None),
        (&later, OF_NEWER_RULES, None),
        (&upgrade, OF_NEWER_RULES, None),
        (&newer, OF_LATER_RULES, Some(later_rules())),
        (&upgrade, OF_LATER_RULES, Some(later_rules())),
    ] {
        let host = automatic();
        RULES.set(IN_FORCE);
        people_are_asked_for(theirs, HOLDER);
        arrives(&host, 1, chat(needs, Params::Kept), needs);
        assert_eq!(asked_to_begin(&host), Vec::from_iter(asks), "{theirs:?}");
    }
}

#[test]
fn rules_nobody_is_asked_for_any_more_are_asked_for_with_the_next_release_that_waits_for_them() {
    let host = automatic();
    RULES.set(IN_FORCE);
    arrives(&host, 1, chat(OF_NEWER_RULES, Params::Kept), OF_NEWER_RULES);
    assert_eq!(asked_to_begin(&host), [newer_rules()]);
    RULES_ASKED.set(None);
    arrives(&host, 2, board(OF_NEWER_RULES), OF_NEWER_RULES);
    assert_eq!(asked_to_begin(&host), [newer_rules()]);
}

#[test]
fn no_rules_are_asked_for_a_program_somebody_took_back_or_once_they_are_decided() {
    for (undone, decided) in [(Some(OF_NEWER_RULES), None), (None, Some(IN_FORCE + 1))] {
        for goes_in_by_itself in [true, false] {
            let host = match goes_in_by_itself {
                true => automatic(),
                false => follows(),
            };
            RULES.set(IN_FORCE);
            UNDONE.set(undone);
            RULES_DECIDED.set(decided);
            arrives(&host, 1, chat(OF_NEWER_RULES, Params::Kept), OF_NEWER_RULES);
            if !goes_in_by_itself {
                hears_they_go_together(&host, "");
            }
            assert_eq!(asked_to_begin(&host), [], "{undone:?} {decided:?}");
        }
    }
}

#[test]
fn an_automatic_release_that_needs_newer_rules_waits_and_goes_in_by_itself_as_those_begin() {
    let host = automatic();
    RULES.set(IN_FORCE);
    arrives(&host, 1, chat(OF_NEWER_RULES, Params::Kept), OF_NEWER_RULES);
    assert_eq!(set_sent(&host), None);
    let State::Review { why, .. } = stands(&host, 1) else {
        panic!("{:?}", stands(&host, 1));
    };
    let refused = run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap_err();
    assert!(refused.message.contains(&why), "{}", refused.message);
    assert_eq!(set_sent(&host), None);
    newer_rules_begin(&host);
    assert!(set_sent(&host).is_some());
}

/// board's release on an automatic channel needs newer rules, and `may` says whether release may Set
/// board itself.
fn waits_for_newer_rules(may: bool) -> MockHost {
    let host = automatic();
    RULES.set(IN_FORCE);
    MAY_UPDATE.set(may);
    arrives(&host, 1, board(OF_NEWER_RULES), OF_NEWER_RULES);
    let mut asked = asked_to_begin(&host);
    hears_they_go_together(&host, "");
    asked.extend(asked_to_begin(&host));
    assert_eq!(asked, [newer_rules()]);
    host
}

fn is_asked_for_as_newer_rules_begin(host: &MockHost) {
    newer_rules_begin(host);
    let (motion, _) = the_one_ask(host);
    let only = [step(BOARD, OF_NEWER_RULES, LIVE_OLDER, &[])];
    assert_eq!(programs_asked_for(&motion), only);
    assert_eq!(stands(host, 1), State::ReadyToSet);
}

#[test]
fn what_release_may_not_set_is_asked_for_as_newer_rules_begin_on_an_automatic_channel_too() {
    let host = waits_for_newer_rules(false);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    is_asked_for_as_newer_rules_begin(&host);
}

#[test]
fn a_release_held_as_its_set_became_the_votes_is_asked_for_once_it_fits() {
    let host = waits_for_newer_rules(true);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    MAY_UPDATE.set(false);
    is_asked_for_as_newer_rules_begin(&host);
}

#[test]
fn a_release_held_for_newer_rules_as_its_channel_went_by_hand_is_asked_for_as_those_begin() {
    let host = waits_for_newer_rules(true);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    run(&host, by_the_vote(), settings(false, RING)).unwrap();
    assert_eq!(told_and_not_asked(&host), []);
    is_asked_for_as_newer_rules_begin(&host);
}

#[test]
fn a_release_held_as_its_channel_was_unfollowed_is_the_votes_once_it_is_followed_anew_by_hand() {
    let host = waits_for_newer_rules(true);
    let unfollow = Op::Unfollow {
        link: LINK,
        channel: STABLE.into(),
    };
    run(&host, signed(HOLDER), unfollow).unwrap();
    follow(&host, STABLE, false);
    hears_they_go_together(&host, "");
    assert_eq!(told_and_not_asked(&host), []);
    is_asked_for_as_newer_rules_begin(&host);
}

#[test]
fn a_release_held_as_its_channel_went_by_hand_is_the_votes_and_nobody_is_told_of_it_again() {
    for (undone, is_asked_for) in [(None, true), (Some(CALLS_OUT), false)] {
        let host = automatic();
        UNDONE.set(undone);
        came_by_hand(&host, LIVE_OLDER);
        arrives(&host, 1, chat(CALLS_OUT, Params::Kept), CALLS_OUT);
        assert_eq!(told_and_not_asked(&host), [(RING, Some(Strength::Alert))]);
        assert!(matches!(stands(&host, 1), State::Review { .. }));
        hears_they_go_together(&host, "Links show a picture.");
        assert_eq!(told_and_not_asked(&host), []);
        run(&host, by_the_vote(), settings(false, RING)).unwrap();
        let emitted = host.take_emitted();
        assert_eq!(told(&sent_to(&emitted, ATTRIBUTION)), []);
        assert_eq!(sent_to(&emitted, "valset").len(), usize::from(is_asked_for));
        assert_eq!(stands(&host, 1) == State::ReadyToSet, is_asked_for);
    }
}

#[test]
fn what_release_may_not_set_is_asked_for_as_its_callee_changes_on_an_automatic_channel_too() {
    let host = automatic();
    MAY_UPDATE.set(false);
    arrives(&host, 1, board(CALLS_THIS_CHAT), CALLS_THIS_CHAT);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    hears_they_go_together(&host, "");
    assert_eq!(asked_of_the_validators(&host), []);
    chat_is_scheduled(&host, LIVE, HOLDER);
    let (motion, _) = the_one_ask(&host);
    let only = [step(BOARD, CALLS_THIS_CHAT, LIVE_OLDER, &[CHAT])];
    assert_eq!(programs_asked_for(&motion), only);
}

#[test]
fn as_newer_rules_begin_each_release_held_is_judged_however_many_programs_others_wait_for() {
    let host = automatic();
    RULES.set(IN_FORCE);
    arrives(&host, 1, board(CALLS_THIS_CHAT), CALLS_THIS_CHAT);
    let rows = host.exec(base());
    for n in 0..=crate::rules::PAGE {
        crate::state::HELD_FOR.insert(&rows, &(format!("a{n}"), 1));
    }
    arrives(&host, 2, chat(OF_NEWER_RULES, Params::Kept), OF_NEWER_RULES);
    host.take_emitted();
    newer_rules_begin(&host);
    assert!(booked(&host).contains(&judges(2)));
}

#[test]
fn an_update_that_holds_nothing_new_is_not_asked_for_again_as_newer_rules_begin() {
    let host = follows();
    a_core_comes(&host, IN_FORCE + 1);
    arrives(&host, 2, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "");
    assert!(matches!(the_one_ask(&host).0, Motion::Together(_)));
    assert_eq!(coming(&host).asked, [1, 2].into());
    DECIDED.set(DECISIONS + 1);
    newer_rules_begin(&host);
    assert_eq!(asked_of_the_validators(&host), []);
}

#[test]
fn what_new_code_may_do_on_nodes_goes_with_it_and_the_request_says_it() {
    let host = follows();
    arrives(&host, 1, chat(CALLS_OUT, Params::Kept), CALLS_OUT);
    hears_they_go_together(&host, "Links show a picture.");
    let (motion, note) = the_one_ask(&host);
    let says = format!("Let {CHAT} run on computers and there call out to the web.");
    assert_eq!(note, format!("Links show a picture.\n{says}"));
    let Motion::Together(parts) = motion else {
        panic!("the program and what it may do: {motion:?}");
    };
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[1].goes_with(), [CHAT]);
}

#[test]
fn an_update_leaves_a_new_power_to_the_owner_of_each_computer_that_may_run_it_already() {
    let host = follows();
    HAS_A_ROW.set(true);
    arrives(&host, 1, chat(CALLS_OUT, Params::Kept), CALLS_OUT);
    hears_they_go_together(&host, "Links show a picture.");
    let (motion, note) = the_one_ask(&host);
    assert_eq!(note, "Links show a picture.");
    assert!(matches!(motion, Motion::Role { .. }), "{motion:?}");
}

/// Fills the role `halo`, and has nobody let a program do more on computers.
struct LetsNothingDoMore;

impl Program for LetsNothingDoMore {
    const NAME: &'static str = HALO;
    type Op = ();
    type Query = ();
    type Reply = ();
    const TABLES: &'static [::program::schema::Table] = &[];
    const LEAVES_OUT: &'static [LeftOut] = &[LeftOut::of::<halo_role::Contract>("permitting")];

    fn query(_: &::program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

#[test]
fn an_update_asks_for_no_power_where_nobody_can_vote_on_one() {
    let host = follows();
    let fills_halo = ::program::schema::interface::<LetsNothingDoMore>();
    let blob = abi::Blob {
        kind: programs::CODE_KIND.to_owned(),
        body: module_declaring(&fills_halo, Some(Vec::new()), None),
    };
    host.borrow_mut().blobs.insert(LETS_NOTHING_DO_MORE, blob);
    HALO_CODE.set(Some(LETS_NOTHING_DO_MORE));
    arrives(&host, 1, chat(CALLS_OUT, Params::Kept), CALLS_OUT);
    hears_they_go_together(&host, "Links show a picture.");
    let (motion, note) = the_one_ask(&host);
    assert_eq!(note, "Links show a picture.");
    let only = [step(CHAT, CALLS_OUT, LIVE_OLDER, &[])];
    assert_eq!(programs_asked_for(&motion), only);
}

#[test]
fn an_ask_that_was_refused_says_why_and_is_made_again_with_the_next_word() {
    let host = follows();
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "");
    let sent = sent_to(&host.take_emitted(), "valset");
    let nobody = Error::new(code::UNSUPPORTED, "nothing fills the approvals role");
    replied(&host, sent[0].0, Outcome::Rejected(nobody));
    let refused = coming(&host);
    assert_eq!(refused.asked, [].into());
    let why = refused.refused.unwrap();
    assert!(why.contains("approvals"), "{why}");
    hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(the_one_ask(&host).1, "Rooms open faster.");
    assert_eq!(coming(&host).refused, None);
}

#[test]
fn a_vote_for_apps_of_a_channel_by_hand_ends_with_how_to_be_asked_no_more() {
    let host = follows();
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    arrives(&host, 2, web(WEB_APP), WEB_APP);
    hears_they_go_together(&host, "Rooms open faster.");
    let (_, note) = the_one_request(&host);
    let lines: Vec<&str> = note.lines().collect();
    let [says, offers] = lines.as_slice() else {
        panic!("{note}");
    };
    assert_eq!(*says, "Rooms open faster.");
    assert!(offers.starts_with(BEGINS_THE_OFFER), "{offers}");
    let from = format!("apps from upstream-{LINK} can go in by themselves");
    assert!(offers.contains(&from), "{offers}");
    assert!(offers.contains("These then go in too."), "{offers}");
}

#[test]
fn a_vote_that_an_automatic_channel_asks_for_too_offers_no_way_out_of_it() {
    let takes_a_seat = || (follows(), chat(TAKES_A_SEAT, Params::Kept), TAKES_A_SEAT);
    let the_web_app = || (follows(), web(WEB_APP), WEB_APP);
    let not_let_yet = || {
        let host = automatic();
        MAY_UPDATE.set(false);
        (host, board(NEW), NEW)
    };
    let each: [&dyn Fn() -> (MockHost, What, BlobId); 3] =
        [&takes_a_seat, &the_web_app, &not_let_yet];
    for comes in each {
        let (host, what, blob) = comes();
        arrives(&host, 1, what, blob);
        hears_they_go_together(&host, "Rooms open faster.");
        assert_eq!(the_one_request(&host).1, "Rooms open faster.");
    }
}

#[test]
fn the_program_only_the_vote_may_change_is_no_reason_to_offer_it() {
    for (program, offers) in [(CHAT, true), (CROSSPOND, false)] {
        let mut asks = crate::composing::Asks::default();
        let one = step(program, NEW, LIVE_OLDER, &[]);
        asks.update.programs.insert(program.to_owned(), one);
        assert_eq!(asks.holds_what_automatic_puts_in(&roles()), offers);
    }
}

fn the_validators_program_changes(host: &MockHost) {
    let ended = programs::ChangeEnded {
        height: 1,
        program: "valset".into(),
        unlanded: None,
    };
    let ended = abi::encode(&ended);
    release_hears(host, programs_says("valset", ENDED_KIND, ended));
}

#[test]
fn what_the_validators_program_refused_to_ask_is_asked_again_as_that_program_changes() {
    let host = follows();
    arrives(&host, 1, chat(NEW, Params::Kept), NEW);
    hears_they_go_together(&host, "Rooms open faster.");
    let sent = sent_to(&host.take_emitted(), "valset");
    let reads_no_such_vote = Error::new(code::INVALID_INPUT, "Unexpected variant tag: 15");
    replied(&host, sent[0].0, Outcome::Rejected(reads_no_such_vote));
    chat_ends(&host, (1, LIVE_OLDER), None);
    assert_eq!(asked_of_the_validators(&host), []);
    the_validators_program_changes(&host);
    let again: validators_role::Op = decoded(&sent[0].1).unwrap();
    assert_eq!(asked_of_the_validators(&host), [again]);
    assert_eq!(coming(&host).refused, None);
    the_validators_program_changes(&host);
    assert_eq!(asked_of_the_validators(&host), []);
}

#[test]
fn nothing_is_asked_for_a_channel_followed_no_more() {
    let host = follows();
    let last = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), last).unwrap();
    hears_the_word(&host, "");
    let unfollow = Op::Unfollow {
        link: LINK,
        channel: STABLE.into(),
    };
    run(&host, signed(HOLDER), unfollow).unwrap();
    fetched(&host);
    assert_eq!(stands(&host, 1), State::ReadyToSet);
    assert_eq!(asked_of_the_validators(&host), []);
}

fn words_told(host: &MockHost) -> usize {
    words_in(&host.take_emitted())
}

fn words_in(emitted: &[Emitted]) -> usize {
    let sent = sent_to(emitted, CROSSPOND).into_iter();
    let sent = sent.map(|(_, payload)| mock::told(&payload).unwrap());
    let word = |op: &Crosses| match op {
        Crosses::Send(Packet { op, .. }) => {
            let envelope: protocol::Envelope = decoded(op).unwrap();
            let told: release_protocol::Op = decoded(&envelope.op).unwrap();
            matches!(told, release_protocol::Op::Bundled(_))
        }
        _ => false,
    };
    sent.filter(word).count()
}

fn bundle(note: &str) -> Op {
    Op::Bundle {
        channel: STABLE.into(),
        note: note.into(),
    }
}

#[test]
fn whoever_published_last_says_once_that_the_channel_goes_together_and_each_follower_hears_it() {
    let host = host();
    followed(&host, &peer(THEIRS)).unwrap();
    let nothing_yet = run(&host, signed(HOLDER), bundle("Faster.")).unwrap_err();
    assert_eq!(nothing_yet.code, code::NOT_FOUND);
    publish(&host, HOLDER, PUBLISHED).unwrap();
    let published = host.take_emitted();
    assert_eq!(words_in(&published), 0);
    each_answers(&host, &published);
    let stranger = run(&host, signed(STRANGER), bundle("Faster.")).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    run(&host, signed(HOLDER), bundle("Faster.")).unwrap();
    assert_eq!(words_told(&host), 1);
    run(&host, signed(HOLDER), bundle("Faster.")).unwrap();
    assert_eq!(words_told(&host), 0);
}

#[test]
fn a_network_that_follows_later_hears_the_word_last_unless_more_was_published_since() {
    let host = host();
    publish(&host, HOLDER, PUBLISHED).unwrap();
    run(&host, signed(HOLDER), bundle("Faster.")).unwrap();
    host.take_emitted();
    followed(&host, &peer(THEIRS)).unwrap();
    assert_eq!(words_told(&host), 1);
    publish(&host, HOLDER, NEW).unwrap();
    host.take_emitted();
    followed(&host, &over(RELINKED)).unwrap();
    assert_eq!(words_told(&host), 0);
}
