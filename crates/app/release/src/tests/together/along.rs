//! What an update brings along and what it lands after, as its code states them: an app that its new code
//! split off and that does not run here, and an app whose newer code goes first.
use programs::Holder;

use super::*;

/// The code for chat that leaves to search what chat did itself, and a newer one that says so too.
const SPLITS: BlobId = BlobId::Sha256([30; 32]);
const SPLITS_STILL: BlobId = BlobId::Sha256([31; 32]);
/// Code for board that expects chat's newer code before it.
const AFTER_CHAT: BlobId = BlobId::Sha256([32; 32]);
const CALLS_NOBODY: BlobId = BlobId::Sha256([33; 32]);
const CALLS_NOBODY_EITHER: BlobId = BlobId::Sha256([34; 32]);
/// Code for search that takes on an office nobody fills here.
const FINDS_FOR_ALL: BlobId = BlobId::Sha256([35; 32]);
/// Code for search that takes on a role linked networks come by.
const FINDS_FOR_LINKS: BlobId = BlobId::Sha256([36; 32]);
const BY_LINKS: &str = "crosspond/search";

fn holds_the_codes(host: MockHost) -> MockHost {
    let ours = ::program::schema::interface::<Release>();
    let splits_off = requires::Stated {
        split_off: vec![SEARCH.to_owned()],
        ..requires::Stated::default()
    };
    let lands_after = requires::Stated {
        lands_after: vec![CHAT.to_owned()],
        ..requires::Stated::default()
    };
    let fills = |role: &str| requires::Stated {
        fills: vec![role.to_owned()],
        ..requires::Stated::default()
    };
    let codes = [
        (FINDS_FOR_ALL, fills(SEAT)),
        (FINDS_FOR_LINKS, fills(BY_LINKS)),
        (SPLITS, splits_off.clone()),
        (SPLITS_STILL, splits_off),
        (AFTER_CHAT, lands_after),
        (CALLS_NOBODY, requires::Stated::default()),
        (CALLS_NOBODY_EITHER, requires::Stated::default()),
    ];
    for (blob, stated) in codes {
        let kind = programs::CODE_KIND.to_owned();
        let body = module_declaring(&ours, Some(Vec::new()), Some(stated));
        host.borrow_mut()
            .blobs
            .insert(blob, abi::Blob { kind, body });
    }
    was_released(&host.exec(base()), LINK, STABLE, SPLITS);
    host
}

fn search(blob: BlobId, params: Params) -> What {
    What::Program {
        name: SEARCH.into(),
        code: Code { blob, len: LEN },
        params,
    }
}

fn is_told(host: &MockHost, n: u64, what: What) -> Taken {
    let release = Released {
        n,
        ..released(STABLE, what)
    };
    arrive(host, &peer(THEIRS), release).unwrap()
}

/// A release of search comes while nothing here runs or needs it.
fn search_is_turned_down(host: &MockHost, n: u64) {
    let release = search(CALLS_NOBODY, Params::Changed);
    assert_eq!(is_told(host, n, release), Taken::NotRunning);
}

/// chat's release that split search off comes, the first this network takes.
fn chat_splits_it_off(host: &MockHost, n: u64) {
    let release = chat(SPLITS, Params::Kept);
    assert_eq!(is_told(host, n, release), Taken::Announced);
    fetched_at(host, 1, SPLITS);
}

/// Both came, search first, and one vote is asked for.
fn asks_for_both(host: &MockHost) -> (Motion, String) {
    search_is_turned_down(host, 1);
    chat_splits_it_off(host, 2);
    hears_they_go_together(host, "Rooms open faster.");
    fetched_at(host, 2, CALLS_NOBODY);
    the_one_ask(host)
}

fn adds_search(code: BlobId) -> programs::Step {
    programs::Step {
        change: Change::Set(Entry {
            program: SEARCH.into(),
            code,
            params: Vec::new(),
        }),
        expected: None,
        after: Vec::new(),
    }
}

fn both(for_search: BlobId) -> Vec<programs::Step> {
    let chats = step(CHAT, SPLITS, LIVE_OLDER, &[SEARCH]);
    vec![chats, adds_search(for_search)]
}

/// The programs a motion puts in, and who holds the name of each one new here from then on.
fn put_in_and_handed_on(motion: &Motion) -> (Vec<programs::Step>, Vec<(String, Holder)>) {
    let Motion::Together(parts) = motion else {
        panic!("the programs and a name: {motion:?}");
    };
    let mut parts = parts.iter().map(|part| match part {
        Part::Role { role, op, with } => (role, op, with),
        other => panic!("{other:?}"),
    });
    let (role, op, _) = parts.next().unwrap();
    let handed_on = parts.map(|(role, op, with)| {
        assert_eq!(role, abi::role::PROGRAMS);
        let programs::Op::Own { program, holder } = decoded(op).unwrap() else {
            panic!("a name handed on");
        };
        assert_eq!(with.as_slice(), std::slice::from_ref(&program));
        (program, holder)
    });
    (steps(role, op), handed_on.collect())
}

fn as_chat_is_held() -> Vec<(String, Holder)> {
    vec![(SEARCH.to_owned(), Holder::Accounts(vec![HOLDER, OWN]))]
}

fn runs_what_it_booked(host: &MockHost) {
    for (_, payload) in booked(host) {
        run(host, own_run(), decoded(&payload).unwrap()).unwrap();
    }
}

/// The vote that adds search passed, and it lands in a while.
fn search_is_scheduled(host: &MockHost, code: BlobId) -> u64 {
    let height = base().height + programs::NOTICE;
    SEARCH_CODE.set(Some((height, code)));
    let pending = programs::Pending {
        height,
        change: adds_search(code).change,
        by: None,
    };
    let scheduled = programs_says(SEARCH, SCHEDULED_KIND, abi::encode(&pending));
    release_hears(host, scheduled);
    height
}

#[test]
fn an_app_split_off_comes_in_by_the_vote_for_the_code_that_needs_it_and_is_held_as_that_is() {
    let host = holds_the_codes(follows());
    let (motion, note) = asks_for_both(&host);
    let asked = put_in_and_handed_on(&motion);
    assert_eq!(asked, (both(CALLS_NOBODY), as_chat_is_held()));
    let says = format!(
        "Rooms open faster.\nNew here: {SEARCH}. The new {CHAT} needs this for what it did itself until now."
    );
    assert_eq!(note, says);
}

#[test]
fn an_app_split_off_comes_in_with_the_office_it_takes_on_and_whoever_votes_reads_which() {
    let host = holds_the_codes(follows());
    let release = search(FINDS_FOR_ALL, Params::Changed);
    assert_eq!(is_told(&host, 1, release), Taken::NotRunning);
    chat_splits_it_off(&host, 2);
    hears_they_go_together(&host, "Rooms open faster.");
    fetched_at(&host, 2, FINDS_FOR_ALL);
    let (motion, note) = the_one_ask(&host);
    let mut adds = adds_search(FINDS_FOR_ALL);
    let Change::Set(entry) = adds.change else {
        unreachable!("search is added by a Set")
    };
    let roles = vec![SEAT.to_owned()];
    adds.change = Change::Publish { entry, roles };
    let chats = step(CHAT, SPLITS, LIVE_OLDER, &[SEARCH]);
    let asked = put_in_and_handed_on(&motion);
    assert_eq!(asked, (vec![chats, adds], as_chat_is_held()));
    let says = format!("\n{SEARCH} takes on {SEAT} here, which no program does yet.");
    assert!(note.ends_with(&says), "{note}");
}

#[test]
fn an_app_split_off_that_linked_networks_would_reach_waits_for_a_person() {
    let host = holds_the_codes(follows());
    let release = search(FINDS_FOR_LINKS, Params::Changed);
    assert_eq!(is_told(&host, 1, release), Taken::NotRunning);
    chat_splits_it_off(&host, 2);
    hears_they_go_together(&host, "Rooms open faster.");
    fetched_at(&host, 2, FINDS_FOR_LINKS);
    assert!(!told_and_not_asked(&host).is_empty());
    let State::Review { why, .. } = stands(&host, 2) else {
        panic!("{:?}", stands(&host, 2));
    };
    assert!(why.contains(BY_LINKS), "{why}");
}

#[test]
fn a_name_the_vote_holds_already_is_handed_to_nobody() {
    let host = holds_the_codes(follows());
    HELD_BY_THE_VOTE.set(true);
    let (motion, _) = asks_for_both(&host);
    assert_eq!(programs_asked_for(&motion), both(CALLS_NOBODY));
}

#[test]
fn an_app_split_off_that_is_told_later_is_brought_as_it_comes_and_whoever_is_rung_knows_until_then()
{
    let host = holds_the_codes(follows());
    chat_splits_it_off(&host, 1);
    hears_they_go_together(&host, "Rooms open faster.");
    assert_eq!(told_and_not_asked(&host), [(RING, Some(Strength::Alert))]);
    let State::Review { why, .. } = stands(&host, 1) else {
        panic!("{:?}", stands(&host, 1));
    };
    assert!(why.contains(SEARCH), "{why}");

    search_is_turned_down(&host, 2);
    runs_what_it_booked(&host);
    fetched_at(&host, 2, CALLS_NOBODY);
    let (motion, _) = the_one_ask(&host);
    assert_eq!(put_in_and_handed_on(&motion).0, both(CALLS_NOBODY));
}

#[test]
fn a_newer_release_of_an_app_that_waits_to_come_along_takes_its_place_in_the_vote() {
    let host = holds_the_codes(follows());
    asks_for_both(&host);
    let newer = search(CALLS_NOBODY_EITHER, Params::Kept);
    assert_eq!(is_told(&host, 3, newer), Taken::Announced);
    fetched_at(&host, 3, CALLS_NOBODY_EITHER);
    hears_they_go_together(&host, "Search finds more.");
    let (motion, _) = the_one_ask(&host);
    assert_eq!(put_in_and_handed_on(&motion).0, both(CALLS_NOBODY_EITHER));
    assert_eq!(stands(&host, 2), State::Superseded);
}

#[test]
fn an_update_that_installs_by_itself_goes_in_after_the_vote_that_adds_what_it_split_off() {
    let host = holds_the_codes(automatic());
    search_is_turned_down(&host, 1);
    chat_splits_it_off(&host, 2);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    fetched_at(&host, 2, CALLS_NOBODY);
    assert_eq!(set_sent(&host), None);
    assert_eq!(stands(&host, 2), State::ReadyToSet);
    hears_they_go_together(&host, "Rooms open faster.");
    let (motion, _) = the_one_ask(&host);
    let search_alone = (vec![adds_search(CALLS_NOBODY)], as_chat_is_held());
    assert_eq!(put_in_and_handed_on(&motion), search_alone);

    search_is_scheduled(&host, CALLS_NOBODY);
    let set = step(CHAT, SPLITS, LIVE_OLDER, &[SEARCH]);
    assert_eq!(set_sent(&host), Some(schedules(set)));
}

#[test]
fn an_app_taken_off_here_since_it_was_split_off_is_not_brought_again() {
    let host = holds_the_codes(follows());
    LIVE_CODE.set(SPLITS);
    search_is_turned_down(&host, 1);
    let still = chat(SPLITS_STILL, Params::Kept);
    assert_eq!(is_told(&host, 2, still), Taken::Announced);
    fetched_at(&host, 1, SPLITS_STILL);
    hears_they_go_together(&host, "Rooms open faster.");
    let (motion, _) = the_one_ask(&host);
    let only = [step(CHAT, SPLITS_STILL, SPLITS, &[])];
    assert_eq!(programs_asked_for(&motion), only);
}

#[test]
fn a_release_that_waited_for_an_app_taken_off_here_adds_it_by_no_vote() {
    let host = holds_the_codes(follows());
    SEARCH_CODE.set(Some((0, LIVE)));
    let newer = search(CALLS_NOBODY, Params::Kept);
    arrives(&host, 1, newer, CALLS_NOBODY);
    SEARCH_CODE.set(None);
    hears_they_go_together(&host, "Search finds more.");
    assert_eq!(asked_of_the_validators(&host), []);
}

#[test]
fn what_a_channel_told_of_apps_not_here_goes_with_the_last_of_it() {
    let host = holds_the_codes(follows());
    search_is_turned_down(&host, 1);
    let kept = || crate::state::TURNED_DOWN.all(&host.exec(base())).unwrap();
    assert_eq!(kept().len(), 1);
    let unfollow = Op::Unfollow {
        link: LINK,
        channel: STABLE.into(),
    };
    run(&host, signed(HOLDER), unfollow).unwrap();
    assert!(kept().is_empty());
}

#[test]
fn a_go_adds_no_app_and_says_which_update_brings_it() {
    let host = holds_the_codes(follows());
    asks_for_both(&host);
    let refused = run(&host, signed(RING), Op::Go { arrival: 2 }).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let says = format!("the new version of {CHAT}");
    assert!(refused.message.contains(&says), "{refused}");
}

#[test]
fn newer_code_that_an_update_lands_after_goes_first_in_the_same_vote() {
    for chats_comes_too in [true, false] {
        let host = holds_the_codes(follows());
        arrives(&host, 1, board(AFTER_CHAT), AFTER_CHAT);
        let boards = |after| step(BOARD, AFTER_CHAT, LIVE, after);
        let steps = match chats_comes_too {
            true => {
                let chats = chat(CALLS_NOBODY, Params::Kept);
                arrives(&host, 2, chats, CALLS_NOBODY);
                let chats = step(CHAT, CALLS_NOBODY, LIVE_OLDER, &[]);
                vec![boards(&[CHAT]), chats]
            }
            false => vec![boards(&[])],
        };
        hears_they_go_together(&host, "Rooms open faster.");
        let (motion, _) = the_one_ask(&host);
        assert_eq!(programs_asked_for(&motion), steps);
    }
}

fn schedules(step: programs::Step) -> programs::Op {
    programs::Op::Schedule {
        blocks: programs::NOTICE,
        changes: vec![step],
    }
}

fn board_after_chat() -> programs::Op {
    schedules(step(BOARD, AFTER_CHAT, LIVE_OLDER, &[CHAT]))
}

/// board's release came to an automatic channel after chat's, which has not gone in.
fn waits_for_chats(host: &MockHost) {
    host.take_emitted();
    arrives(host, 2, board(AFTER_CHAT), AFTER_CHAT);
    let emitted = host.take_emitted();
    assert_eq!(sent_to(&emitted, "programs"), []);
    assert_eq!(told(&sent_to(&emitted, ATTRIBUTION)), []);
    assert!(matches!(stands(host, 2), State::Review { .. }));
}

#[test]
fn an_update_that_installs_by_itself_waits_for_the_newer_code_it_lands_after() {
    let host = holds_the_codes(automatic());
    let chats = chat(CALLS_NOBODY, Params::Kept);
    arrives(&host, 1, chats, CALLS_NOBODY);
    takes_the_set(&host);
    arrives(&host, 2, board(AFTER_CHAT), AFTER_CHAT);
    assert_eq!(set_sent(&host), Some(board_after_chat()));

    let host = holds_the_codes(automatic());
    WAITING.set(None);
    arrives(&host, 1, chat(BREAKS, Params::Kept), BREAKS);
    waits_for_chats(&host);
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    host.take_emitted();
    chat_is_scheduled(&host, BREAKS, OWN);
    assert_eq!(set_sent(&host), Some(board_after_chat()));
}

#[test]
fn nothing_waits_any_longer_for_newer_code_whose_fetch_was_taken_back() {
    for called_there in [CHAT, CHAT_BEFORE] {
        let host = holds_the_codes(automatic());
        let chats = What::Program {
            name: called_there.into(),
            code: Code {
                blob: CALLS_NOBODY,
                len: LEN,
            },
            params: Params::Kept,
        };
        assert_eq!(is_told(&host, 1, chats), Taken::Announced);
        waits_for_chats(&host);
        run(&host, signed(RING), Op::Withdraw { arrival: 1 }).unwrap();
        let set = set_sent(&host).expect("board's release goes in");
        let alone = schedules(step(BOARD, AFTER_CHAT, LIVE_OLDER, &[]));
        assert_eq!(set, alone, "{called_there}");
    }
}

#[test]
fn new_code_of_release_hears_again_what_each_channel_carries() {
    let host = holds_the_codes(follows());
    let lands = host.exec(base());
    moves::begin_again(&lands, crate::upgrade::MOVES, crate::upgrade::HEARD_AGAIN);
    crate::upgrade::carry_on(&lands).unwrap();
    let sent = sent_to(&host.take_emitted(), CROSSPOND).into_iter();
    let sent = sent.filter_map(|(_, payload)| match mock::told(&payload) {
        Some(Crosses::Send(Packet { to, op, .. })) => {
            Some((to, decoded::<protocol::Envelope>(&op).unwrap().op))
        }
        _ => None,
    });
    let follow = release_protocol::Op::Follow {
        channel: STABLE.into(),
    };
    let sent: Vec<_> = sent.collect();
    assert_eq!(sent, [(LINK, abi::encode(&follow))]);
}
