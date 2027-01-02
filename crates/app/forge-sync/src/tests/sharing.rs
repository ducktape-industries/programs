//! What another network may copy: nothing until somebody picks, what it hears of the rest, and how
//! whoever holds this network's links is asked about more.
use abi::Refusal;
use approvals_trait::{Choice, Op as Asks, Settled, Target};
use awaits_role::{AwaitedCall, BringTo, CallBrought, CallCame, WorkEnd};
use crosspond_contract::lets::{LET_KIND, Let, network_at};
use crosspond_trait::Answered;
use forge_sync_protocol::ForgeSync as Serves;
use forge_sync_protocol::Op as Wire;
use subscriber_trait::{Announcement, Subscriber};

use super::*;
use crate::state::{NEXT_PACK, NUMBERED_BEFORE};
use crate::upgrade::MOVES;
use crate::{Sharing, Wish};

const REQUEST: u64 = 12;

fn these(repos: &[&str]) -> Shared {
    Shared::These(repos.iter().map(|repo| (*repo).to_owned()).collect())
}

fn shares(repos: Shared) -> Op {
    Op::Share {
        network: THEM,
        repos,
        asked: None,
    }
}

pub(super) fn share(host: &MockHost, repos: &[&str]) {
    run(host, signed(HOLDER), shares(these(repos))).unwrap();
}

fn sharing(host: &MockHost) -> Sharing {
    let asked = Query::Sharing { network: THEM };
    match ForgeSync::query(&host.query(base()), asked).unwrap() {
        Reply::Sharing(sharing) => sharing,
        other => panic!("{other:?}"),
    }
}

pub(super) fn asks_for(host: &MockHost, repo: &str) -> Result<(), Error> {
    comes_over_the_link(host, BY_ITS_ROLE, &Wire::Repo { repo: repo.into() })
}

/// The refusal a packet was answered with by a word of its own.
fn refused_by_a_word(sent: &Sent) -> Refusal {
    let answers = sent.crosspond.iter().filter_map(|(_, op)| match op {
        Crosses::Answer { message, answered } => {
            assert_eq!(*message, BY_ITS_ROLE);
            Some(answered.clone())
        }
        _ => None,
    });
    match answers.collect::<Vec<_>>().as_slice() {
        [Answered::Later, Answered::Now(Err(refusal))] => refusal.clone(),
        other => panic!("{other:?}"),
    }
}

pub(super) fn refs_of(host: &MockHost, repo: &str) -> Result<(), Error> {
    host.attempt(|| {
        let ctx = host.exec(delivered());
        ForgeSync::refs(&ctx, &peer(), repo.into(), None, 1).map(drop)
    })
}

pub(super) fn pack_of(host: &MockHost, repo: &str, refs: &[&str]) -> Result<u64, Error> {
    let refs: Vec<String> = refs.iter().map(|name| (*name).to_owned()).collect();
    host.attempt(|| {
        let ctx = host.exec(delivered());
        ForgeSync::pack_refs(&ctx, &peer(), repo.into(), refs, Vec::new(), 5).map(|pack| pack.n)
    })
}

fn by_itself() -> Env {
    base().from_program(PROGRAM, None)
}

/// Runs what forge-sync booked for itself, up to where approvals answers with a number.
fn put_before_them(host: &MockHost, asked: u64) -> Asks {
    let op = Op::AskOwners {
        network: THEM,
        asked,
    };
    let env = by_itself();
    let started = awaiting::start::<ForgeSync>(host.exec(env.clone()), &abi::encode(&op));
    let Step::Parked(parked) = started else {
        panic!("a wish is put before somebody");
    };
    let [call] = host.take_calls().try_into().unwrap();
    assert_eq!(call.target, APPROVALS);
    let number = Ok(abi::encode(&REQUEST));
    let step = awaiting::resume(parked, env, call.ticket, number);
    assert!(matches!(step, Step::Done(Ok(()))));
    Called::opened::<Asks, Asks>(&call.payload).unwrap()
}

fn asked_of_a_person(host: &MockHost, asked: u64) -> Choice {
    match put_before_them(host, asked) {
        Asks::Ask(choice) => choice,
        other => panic!("{other:?}"),
    }
}

fn pressed(host: &MockHost, op: &[u8]) -> Result<(), Error> {
    run(host, signed(HOLDER), decoded(op).unwrap())
}

pub(super) fn told(host: &MockHost, role: &str, by: Option<OpenedBy>) {
    let event = abi::encode(&Let {
        network: THEM,
        role: role.into(),
        by,
    });
    let address = network_at(&CROSSPOND.into(), &THEM).unwrap();
    let activity = Announcement {
        n: 1,
        addresses: vec![address],
        kind: LET_KIND.into(),
        by: None,
        height: 1,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    };
    let env = base().from_program(SUBSCRIPTIONS, None);
    host.attempt(|| <ForgeSync as Subscriber>::heard(&host.exec(env), activity))
        .unwrap();
}

#[test]
fn a_network_copies_nothing_until_somebody_picks_and_hears_the_same_of_a_repository_not_here() {
    let (host, _) = sharing_nothing();
    let nothing = Sharing {
        repos: these(&[]),
        wish: None,
        declined: false,
    };
    assert_eq!(sharing(&host), nothing);
    let not_here = asks_for(&host, "nowhere").unwrap_err();
    assert_eq!(sharing(&host), nothing, "a name not here asks nobody");
    let as_not_here = |code: &str, said: &str| {
        assert_eq!(code, not_here.code);
        assert_eq!(said, not_here.message.replace("nowhere", REPO));
    };
    for refused in [
        refs_of(&host, REPO).unwrap_err(),
        pack_of(&host, REPO, &[MAIN]).unwrap_err(),
        ask_pack(&host, REPO, 5).unwrap_err(),
    ] {
        as_not_here(&refused.code, &refused.message);
    }
    asks_for(&host, REPO).unwrap();
    let refused = refused_by_a_word(&sent(&host));
    as_not_here(&refused.reason, &refused.sentence);
}

#[test]
fn a_shared_repository_is_packed_by_the_names_of_its_refs_and_never_by_the_ids_of_objects() {
    let (host, _) = sharing_nothing();
    share(&host, &[REPO]);
    asks_for(&host, REPO).unwrap();
    refs_of(&host, REPO).unwrap();
    let n = pack_of(&host, REPO, &[MAIN, "refs/heads/gone"]).unwrap();
    assert_eq!(pack_row(&host, n).unwrap().wants, [oid('a')]);
    let gone = pack_of(&host, REPO, &["refs/heads/gone"]).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    let by_id = ask_pack(&host, REPO, 6).unwrap_err();
    assert_eq!(by_id.code, code::UNSUPPORTED);
    assert!(by_id.message.contains("newest version"));
    run(&host, signed(HOLDER), shares(Shared::All)).unwrap();
    ask_pack(&host, REPO, 7).unwrap();
}

#[test]
fn whoever_holds_the_links_picks_and_no_name_this_forge_lacks() {
    let (host, world) = sharing_nothing();
    let by_no_holder = run(&host, signed(STRANGER), shares(Shared::All)).unwrap_err();
    assert_eq!(by_no_holder.code, code::UNAUTHORIZED);
    let unheld = run(&host, signed(HOLDER), shares(these(&["nowhere"]))).unwrap_err();
    assert_eq!(unheld.code, code::NOT_FOUND);
    world.borrow_mut().links_held_by = crosspond_trait::Holder::Vote;
    let no_longer = run(&host, signed(HOLDER), shares(Shared::All)).unwrap_err();
    assert_eq!(no_longer.code, code::UNAUTHORIZED);
    let voted = base().from_program(MockHost::role(abi::role::VALIDATORS), None);
    run(&host, voted, shares(these(&[REPO, OTHER_REPO, REPO]))).unwrap();
    assert_eq!(sharing(&host).repos, these(&[OTHER_REPO, REPO]));
}

#[test]
fn a_wish_is_put_before_the_links_holder_once_and_a_yes_shares_it_beside_the_rest() {
    let (host, _) = sharing_nothing();
    share(&host, &[OTHER_REPO]);
    sent(&host);
    asks_for(&host, REPO).unwrap();
    assert_eq!(sent(&host).booked, 1);
    let wish = |approval| Wish {
        asked: 1,
        repo: REPO.into(),
        since: base().time,
        approval,
    };
    assert_eq!(sharing(&host).wish, Some(wish(None)));
    let choice = asked_of_a_person(&host, 1);
    assert_eq!(sharing(&host).wish, Some(wish(Some(REQUEST))));
    assert_eq!(choice.signers, [HOLDER]);
    assert!(
        choice
            .why
            .starts_with("Let sealpond copy the repository programs\n")
    );
    let its_page = format!("/{CROSSPOND}/network/{}", "09".repeat(32));
    assert!(choice.from.unwrap().ends_with(&its_page));
    let again = Op::AskOwners {
        network: THEM,
        asked: 1,
    };
    run(&host, by_itself(), again).unwrap();
    asks_for(&host, REPO).unwrap_err();
    let quiet = sent(&host);
    assert_eq!((quiet.booked, quiet.crosspond.len()), (0, 0));
    pressed(&host, &choice.approve).unwrap();
    let shared = Sharing {
        repos: these(&[OTHER_REPO, REPO]),
        wish: None,
        declined: false,
    };
    assert_eq!(sharing(&host), shared);
    let settled = Asks::Settle {
        key: choice.key,
        settled: Settled::Approved { by: HOLDER },
    };
    assert_eq!(sent(&host).settled, [settled]);
    asks_for(&host, REPO).unwrap();
    for late in [&choice.approve, &choice.decline] {
        assert_eq!(pressed(&host, late).unwrap_err().code, code::WRONG_STATE);
    }
}

#[test]
fn after_a_no_nothing_more_a_network_asks_for_reaches_anybody_until_somebody_picks_again() {
    let (host, _) = sharing_nothing();
    asks_for(&host, REPO).unwrap();
    let choice = asked_of_a_person(&host, 1);
    sent(&host);
    pressed(&host, &choice.decline).unwrap();
    let settled = Asks::Settle {
        key: choice.key,
        settled: Settled::Declined { by: HOLDER },
    };
    assert_eq!(sent(&host).settled, [settled]);
    let declined = Sharing {
        repos: these(&[]),
        wish: None,
        declined: true,
    };
    assert_eq!(sharing(&host), declined);
    for repo in [REPO, OTHER_REPO] {
        asks_for(&host, repo).unwrap_err();
    }
    assert_eq!(sharing(&host), declined);
    assert_eq!(sent(&host).booked, 0);
    share(&host, &[]);
    asks_for(&host, OTHER_REPO).unwrap();
    assert_eq!(sharing(&host).wish.unwrap().asked, 2);
}

#[test]
fn a_network_the_door_let_in_rings_no_phone_with_what_it_asks_for() {
    let (host, world) = sharing_nothing();
    world.borrow_mut().opened_by = OpenedBy::Door;
    asks_for(&host, REPO).unwrap();
    let wish = sharing(&host).wish.unwrap();
    assert_eq!((sent(&host).booked, wish.repo.as_str()), (0, REPO));
    let rings = Op::AskOwners {
        network: THEM,
        asked: wish.asked,
    };
    let refused = run(&host, signed(STRANGER), rings).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(sharing(&host).wish.unwrap().approval, None);
}

/// A validators program where the holder votes, and whose vote on a wish ran its op or did not.
fn voted_here(host: &MockHost, passed: bool) {
    let answer = move |_: Env, request: &[u8]| {
        use validators_role::{Decision, Outcome, Query, Reply, Voter};
        Ok(abi::encode(&match decoded(request)? {
            Query::Voters => Reply::Voters(vec![Open::of(&Voter {
                key: NODE.to_vec(),
                computer: None,
                votes: Some(HOLDER),
            })]),
            Query::Decision { .. } => Reply::Decision(passed.then(|| Decision {
                height: 1,
                outcome: Outcome::Refused {
                    code: code::WRONG_STATE.into(),
                    why: "the op was refused".into(),
                },
            })),
            other => return Err(unsupported(other)),
        }))
    };
    let validators = MockHost::role(abi::role::VALIDATORS);
    host.borrow_mut()
        .siblings
        .insert(validators, Box::new(answer));
}

fn vote_over(passed: bool, end: WorkEnd) -> (MockHost, Sharing) {
    let (host, world) = sharing_nothing();
    world.borrow_mut().links_held_by = crosspond_trait::Holder::Vote;
    voted_here(&host, passed);
    asks_for(&host, REPO).unwrap();
    sent(&host);
    let Asks::AskToSign(to_sign) = put_before_them(&host, 1) else {
        panic!("the validators vote on it");
    };
    let yes = Op::Share {
        network: THEM,
        repos: these(&[REPO]),
        asked: Some(1),
    };
    let target = Target::Vote {
        role: Wire::ROLE.into(),
        op: abi::encode(&yes),
    };
    assert_eq!((to_sign.target, to_sign.signers), (target, vec![HOLDER]));
    let [held] = host.take_emitted().try_into().unwrap();
    let awaits_role::Op::Hold { call, to } = decoded(&held.message.payload).unwrap() else {
        panic!("the vote's end is waited for");
    };
    let BringTo::Me(start) = to else {
        panic!("{to:?}");
    };
    let AwaitedCall { program, .. } = &call;
    assert_eq!(program, APPROVALS);
    let brought = CallBrought {
        call,
        came: CallCame::End(end),
    };
    let op: Op = decoded(&[start, abi::encode(&brought)].concat()).unwrap();
    let by_no_vote = run(&host, signed(HOLDER), op.clone()).unwrap_err();
    assert_eq!(by_no_vote.code, code::UNAUTHORIZED);
    run(&host, base().from_program(AWAITS, None), op).unwrap();
    let sharing = sharing(&host);
    (host, sharing)
}

#[test]
fn a_vote_that_says_no_counts_as_a_no_and_one_that_passed_and_was_refused_does_not() {
    let (host, declined) = vote_over(false, WorkEnd::failed("declined by 21"));
    assert!(declined.declined);
    assert_eq!(sent(&host).withdrawn, [REQUEST]);
    let (_, still_asked) = vote_over(true, WorkEnd::failed("it was refused"));
    assert!(!still_asked.declined);
    assert!(still_asked.wish.is_some());
}

#[test]
fn a_repository_shared_no_longer_is_packed_no_further_and_its_parts_go() {
    let (host, _) = sharing_nothing();
    share(&host, &[REPO, OTHER_REPO]);
    let dropped = pack_of(&host, REPO, &[MAIN]).unwrap();
    let kept = pack_of(&host, OTHER_REPO, &[MAIN]).unwrap();
    build(&host, dropped, &[FIRST]);
    build(&host, kept, &[SECOND]);
    sent(&host);
    share(&host, &[OTHER_REPO]);
    let after = sent(&host);
    assert_eq!(withdrawn(&after), [FIRST]);
    let is_told = after.crosspond.iter().any(|(_, op)| {
        let Crosses::Send(_) = op else {
            return false;
        };
        matches!(said(op), Wire::Unpackable { ask: 5, why } if why.contains("is not shared with your network"))
    });
    assert!(is_told, "{:?}", after.crosspond);
    assert_eq!(pack_row(&host, dropped), None);
    assert!(pack_row(&host, kept).is_some());
}

#[test]
fn the_role_shut_to_a_network_forgets_what_it_may_copy_what_it_asked_and_what_was_packed() {
    let (host, _) = sharing_nothing();
    share(&host, &[OTHER_REPO]);
    let hears = network_at(&CROSSPOND.into(), &THEM).unwrap();
    assert_eq!(sent(&host).subscribed, [hears.as_str()]);
    let n = pack_of(&host, OTHER_REPO, &[MAIN]).unwrap();
    asks_for(&host, REPO).unwrap();
    asked_of_a_person(&host, 1);
    sent(&host);
    let before = sharing(&host);
    told(&host, "crosspond/messaging", None);
    told(&host, Wire::ROLE, Some(OpenedBy::Door));
    assert_eq!(sharing(&host), before);
    assert!(pack_row(&host, n).is_some());
    told(&host, Wire::ROLE, None);
    let nothing = Sharing {
        repos: these(&[]),
        wish: None,
        declined: false,
    };
    assert_eq!(sharing(&host), nothing);
    assert_eq!(pack_row(&host, n), None);
    let after = sent(&host);
    assert_eq!(after.unsubscribed, [hears.as_str()]);
    let taken_back = Asks::Settle {
        key: "repository-1".into(),
        settled: Settled::TakenBack,
    };
    assert_eq!(after.settled, [taken_back]);
}

fn upgraded_with(opened_by: OpenedBy) -> MockHost {
    let (host, world) = sharing_nothing();
    world.borrow_mut().opened_by = opened_by;
    NUMBERED_BEFORE.put(&host.exec(base()), &7);
    moves::walked(|| host.exec(base()), MOVES);
    host
}

#[test]
fn an_upgrade_keeps_everything_shared_with_a_network_somebody_named_and_with_no_other() {
    let named = upgraded_with(OpenedBy::Name);
    assert_eq!(sharing(&named).repos, Shared::All);
    assert_eq!(NEXT_PACK.get(&named.query(base())).unwrap(), Some(7));
    let by_the_door = upgraded_with(OpenedBy::Door);
    assert_eq!(sharing(&by_the_door).repos, these(&[]));
}

#[test]
fn a_build_that_knows_nothing_of_sharing_makes_no_pack_once_it_is_put_back() {
    let founded = MockHost::default();
    ForgeSync::init(&founded.exec(base()), &[]).unwrap();
    for host in [founded, upgraded_with(OpenedBy::Name)] {
        let numbered = NUMBERED_BEFORE.get(&host.query(base())).unwrap();
        assert_eq!(numbered.unwrap().checked_add(1), None);
    }
}
