//! Several motions voted as one, and which motion takes the place of another.
use std::collections::BTreeSet;

use ::program::{ExecCtx, MockChain, QueryCtx};
use confirming_trait::{Said, Sending, Words};
use programs::{Entry, Step};
use store::standings::{LinkStandings, On, Stage};

use super::asked::{
    asks, asks_for, both_approve, core, files, its_upload_ends, motions, network, next_rules,
    outcome, passes, request, sends, valset_holds,
};
use super::*;
use crate::{CoreUpdate, Part, WebUpdate};

pub(super) const APP: &str = "acme/app";
pub(super) const MOVED: &str = "acme/moved";
const RUNS_NOW: abi::BlobId = abi::BlobId::Sha256([0; 32]);
const BY_ADA: u8 = 20;
const BY_BOB: u8 = 21;

/// Fills the programs role: runs whatever it is asked of, takes each change but those of `MOVED` and
/// those whose code nobody holds any more, and answers the ones it left out.
struct Shelf;

impl confirming_trait::Confirming for Shelf {
    fn words(_: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let when = match sending.once_approved {
            true => "once approved",
            false => "now",
        };
        let words = Words::of("Pages goes back").follows("It keeps what you wrote.");
        Ok(vec![Said {
            language: "en".into(),
            words: words.fact("Takes effect", when),
        }])
    }
}

impl Program for Shelf {
    const NAME: &'static str = "programs";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Shelf: confirming_trait));
    type Op = programs::Op;
    type Query = programs::Query;
    type Reply = programs::Reply;

    fn execute(ctx: &ExecCtx, op: programs::Op) -> Result<(), Error> {
        let is_left_out = |change: &&Change| {
            let mut code = change.code().into_iter();
            change.program() == MOVED || code.any(|code| ctx.blob_stat(code).is_none())
        };
        let left_out = op.changes().into_iter().filter(is_left_out);
        let left_out: Vec<String> = left_out.map(|change| change.program().to_owned()).collect();
        ctx.set_return_data(abi::encode(&left_out));
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: programs::Query) -> Result<programs::Reply, Error> {
        let programs::Query::Program(program) = asked else {
            panic!("unexpected query: {asked:?}");
        };
        let (code, params) = (RUNS_NOW, Vec::new());
        Ok(programs::Reply::Program {
            height: ctx.env().height,
            entry: Some(Entry {
                program,
                code,
                params,
            }),
        })
    }
}

const ASKS_FOR: &str = "asks for ";

/// Fills the halo role: takes every op, and has the voters asked for the one an op names behind
/// `ASKS_FOR`.
pub(super) struct Slots;

impl Program for Slots {
    const NAME: &'static str = "halo";
    type Op = String;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: String) -> Result<(), Error> {
        if let Some(what) = op.strip_prefix(ASKS_FOR) {
            let ask = asks_for(&grant(what, &[]).motion());
            ctx.emit(crate::PROGRAM, &ask, ::program::Reply::None);
        }
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

pub(super) fn beside_programs() -> MockChain {
    seats_programs(network())
}

pub(super) fn seats_programs(mut chain: MockChain) -> MockChain {
    chain.seat::<Shelf>("programs");
    chain.seat::<Slots>("halo");
    chain.register("halo", 910);
    chain
}

pub(super) fn sets(chain: &MockChain, names: &[&str]) -> Part {
    sets_to(chain, names, "")
}

fn sets_to(chain: &MockChain, names: &[&str], version: &str) -> Part {
    let code = |name: &str| {
        let body = [name, version].concat().into_bytes();
        chain.put_blob("program", body).unwrap()
    };
    let changes = names.iter().map(|name| Step {
        change: Change::Set(Entry {
            program: (*name).to_owned(),
            code: code(name),
            params: Vec::new(),
        }),
        expected: Some(RUNS_NOW),
        after: Vec::new(),
    });
    of_programs(&programs::Op::ScheduleTogether {
        blocks: 1,
        changes: changes.collect(),
    })
}

fn of_programs(op: &programs::Op) -> Part {
    Part::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(op),
        with: Vec::new(),
    }
}

pub(super) fn grant(what: &str, with: &[&str]) -> Part {
    Part::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(&what.to_owned()),
        with: with.iter().map(|name| (*name).to_owned()).collect(),
    }
}

fn core_part(chain: &MockChain, node: u8) -> Part {
    match core(chain, node) {
        Motion::CoreUpdate(update) => Part::Core(update),
        other => panic!("{other:?}"),
    }
}

fn web_update(chain: &MockChain, previous: Option<abi::BlobId>, n: u8) -> WebUpdate {
    let archive = chain.put_blob(crate::web::KIND, vec![n; 4]).unwrap();
    WebUpdate { previous, archive }
}

fn left_out(why: &str) -> Outcome {
    Outcome::Refused {
        code: code::WRONG_STATE.into(),
        why: why.into(),
    }
}

fn open_votes(chain: &MockChain) -> Vec<Motion> {
    let rows = motions(chain).into_iter();
    let motions = rows.map(|row| row.read().unwrap().motion.read().unwrap());
    motions.collect()
}

#[test]
fn one_request_asks_for_all_of_it_and_a_part_for_a_change_left_out_is_not_sent() {
    let chain = beside_programs();
    let all = Motion::Together(vec![
        core_part(&chain, 1),
        sets(&chain, &[APP, MOVED]),
        grant("one", &[APP]),
        grant("two", &[MOVED]),
    ]);
    asks(&chain, &all);
    let why = request(&chain, ADA).why;
    let headline = "account 10 asks for your approval to update the software its computers run and 2 programs, and change 2 settings of the halo program\n";
    assert!(why.starts_with(headline), "{why}");
    both_approve(&chain);
    let applied = || Outcome::Applied;
    let not_sent = left_out("it goes with the change of acme/moved, which was left out");
    assert_eq!(
        outcome(&chain, &all),
        Some(Outcome::Each(vec![
            applied(),
            applied(),
            applied(),
            not_sent
        ]))
    );
    assert!(open_votes(&chain).is_empty());
}

#[test]
fn a_request_tells_each_kind_of_change_apart_whatever_its_note_says() {
    let chain = beside_programs();
    let entry = |name: &str| Entry {
        program: name.to_owned(),
        code: chain.put_blob("program", name.as_bytes().to_vec()).unwrap(),
        params: Vec::new(),
    };
    let step = |change, runs: bool| Step {
        change,
        expected: runs.then_some(RUNS_NOW),
        after: Vec::new(),
    };
    let moves = Change::Rename {
        from: "acme/here".into(),
        to: "acme/there".into(),
    };
    let sees = Change::Publish {
        entry: entry("acme/eyes"),
        roles: vec!["eyes".into()],
    };
    let op = programs::Op::ScheduleTogether {
        blocks: 1,
        changes: vec![
            step(Change::Set(entry(APP)), true),
            step(Change::Set(entry("acme/new")), false),
            step(Change::Remove("acme/gone".into()), true),
            step(moves, true),
            step(sees, true),
        ],
    };
    asks(&chain, &Motion::Together(vec![of_programs(&op)]));
    let why = request(&chain, ADA).why;
    let does = "to update 2 programs, add the program acme/new, remove the program acme/gone, rename the program acme/here to acme/there, and let the program acme/eyes fill the role eyes";
    let headline = why.lines().next().unwrap();
    assert_eq!(
        headline,
        format!("account 10 asks for your approval {does}")
    );
}

#[test]
fn a_vote_on_one_op_of_a_role_says_in_its_first_line_what_the_op_does() {
    let chain = beside_programs();
    for (part, does) in [
        (sets(&chain, &[APP]), format!("update the program {APP}")),
        (
            sets(&chain, &[APP, "acme/other"]),
            "update 2 programs".to_owned(),
        ),
        (
            grant("one", &[]),
            "change a setting of the halo program".to_owned(),
        ),
    ] {
        let motion = part.motion();
        asks(&chain, &motion);
        let why = request(&chain, ADA).why;
        let headline = why.lines().next().unwrap();
        assert_eq!(
            headline,
            format!("account 10 asks for your approval to {does}")
        );
        both_approve(&chain);
        let (label, _) = super::passed::link(&chain, &motion);
        assert_eq!(label.map(|label| label.to_lowercase()), Some(does));
    }
}

#[test]
fn a_vote_that_passed_brings_its_code_however_soon_whoever_brought_it_let_go() {
    let chain = beside_programs();
    let code = chain.put_blob("program", APP.as_bytes().to_vec()).unwrap();
    let all = Motion::Together(vec![sets(&chain, &[APP]), grant("one", &[APP])]);
    asks(&chain, &all);
    let host = chain.host(crate::PROGRAM);
    host.borrow_mut().holders.insert(code, BTreeSet::new());
    both_approve(&chain);
    let done = Outcome::Each(vec![Outcome::Applied, Outcome::Applied]);
    assert_eq!(outcome(&chain, &all), Some(done));
    assert_eq!(valset_holds(&chain), [], "who took it holds it");
}

#[test]
fn a_part_the_network_decided_otherwise_since_is_left_out_and_the_rest_is_carried_out() {
    let chain = beside_programs();
    let web = web_update(&chain, None, 1);
    let all = Motion::Together(vec![core_part(&chain, 1), Part::Web(web)]);
    asks(&chain, &all);
    let other = Motion::WebUpdate(web_update(&chain, None, 2));
    for voter in [BY_ADA, BY_BOB] {
        sends(&chain, voter, &Op::Vote(other.clone())).unwrap();
    }
    both_approve(&chain);
    let Some(Outcome::Each(parts)) = outcome(&chain, &all) else {
        panic!("{:?}", outcome(&chain, &all));
    };
    assert_eq!(parts[0], Outcome::Applied);
    assert!(parts[1].is_refused(), "{parts:?}");
}

#[test]
fn a_motion_takes_the_place_of_each_that_changes_nothing_more_and_of_no_other() {
    let chain = beside_programs();
    let votes = |motion: &Motion| sends(&chain, BY_ADA, &Op::Vote(motion.clone())).unwrap();
    let web = |n| web_update(&chain, None, n);
    let (first, second) = (Motion::WebUpdate(web(1)), Motion::WebUpdate(web(2)));
    votes(&first);
    votes(&second);
    assert_eq!(open_votes(&chain), [second]);
    let both = Motion::Together(vec![Part::Web(web(3)), sets(&chain, &[APP])]);
    votes(&both);
    assert_eq!(open_votes(&chain), std::slice::from_ref(&both));
    let hotfix = Motion::WebUpdate(web(4));
    votes(&hotfix);
    assert_eq!(open_votes(&chain).len(), 2, "the app is still to come");
    sends(&chain, BY_BOB, &Op::Vote(both.clone())).unwrap();
    assert!(matches!(outcome(&chain, &both), Some(Outcome::Each(_))));
    assert!(open_votes(&chain).is_empty(), "the hotfix is over with it");
}

fn update(chain: &MockChain, names: &[&str], version: &str) -> Motion {
    Motion::Together(vec![sets_to(chain, names, version)])
}

#[test]
fn what_a_vote_left_out_is_still_asked_for() {
    let chain = beside_programs();
    let all = update(&chain, &[APP, MOVED], "1");
    let done_with_it = update(&chain, &[APP], "2");
    let over_what_runs_now = update(&chain, &[MOVED], "2");
    for motion in [&all, &done_with_it, &over_what_runs_now] {
        asks(&chain, motion);
    }
    for voter in [BY_ADA, BY_BOB] {
        sends(&chain, voter, &Op::Vote(all.clone())).unwrap();
    }
    let [still] = super::asked::asked(&chain).try_into().unwrap();
    assert_eq!(still.motion, Open::of(&over_what_runs_now));
    assert_eq!(still.waits_on, [ADA, BOB]);
}

/// Ada and Bob are asked for `all`, and then for `MOVED` alone over what runs now, which `all` leaves out.
fn both_asked(chain: &MockChain) -> (Motion, Motion) {
    let all = update(chain, &[APP, MOVED], "1");
    let alone = update(chain, &[MOVED], "2");
    asks(chain, &all);
    asks(chain, &alone);
    (all, alone)
}

/// Who is still to vote for a motion, and who said no to it.
fn waits_on(chain: &MockChain, motion: &Motion) -> [Vec<abi::AccountNumber>; 2] {
    let asked = super::asked::asked(chain).into_iter();
    let mut its = asked.filter(|asked| asked.motion == Open::of(motion));
    let its = its.next().unwrap();
    [its.waits_on, its.declined]
}

#[test]
fn who_approved_both_is_asked_again_for_what_the_large_one_left_out() {
    let chain = beside_programs();
    let (all, alone) = both_asked(&chain);
    let votes = |voter, motion: &Motion| sends(&chain, voter, &Op::Vote(motion.clone())).unwrap();
    votes(BY_ADA, &alone);
    votes(BY_ADA, &all);
    assert_eq!(waits_on(&chain, &alone), [vec![BOB], vec![]]);
    assert_eq!(open_votes(&chain), std::slice::from_ref(&all));
    votes(BY_BOB, &all);
    assert_eq!(waits_on(&chain, &alone), [vec![ADA, BOB], vec![]]);
    both_approve(&chain);
    assert!(outcome(&chain, &alone).is_some());
}

#[test]
fn who_takes_back_the_vote_that_moved_is_asked_for_the_one_it_came_from() {
    let chain = beside_programs();
    let (all, alone) = both_asked(&chain);
    for motion in [&alone, &all] {
        sends(&chain, BY_ADA, &Op::Vote(motion.clone())).unwrap();
    }
    sends(&chain, BY_ADA, &Op::Unvote(all.clone())).unwrap();
    assert_eq!(waits_on(&chain, &alone), [vec![ADA, BOB], vec![]]);
    assert_eq!(waits_on(&chain, &all), [vec![BOB], vec![ADA]]);
}

#[test]
fn a_no_of_ones_own_stays_whatever_the_large_one_left_out() {
    let chain = beside_programs();
    let (all, alone) = both_asked(&chain);
    for op in [Op::Vote(alone.clone()), Op::Unvote(alone.clone())] {
        sends(&chain, BY_ADA, &op).unwrap();
    }
    for voter in [BY_ADA, BY_BOB] {
        sends(&chain, voter, &Op::Vote(all.clone())).unwrap();
    }
    assert_eq!(waits_on(&chain, &alone), [vec![BOB], vec![ADA]]);
}

#[test]
fn a_part_that_was_refused_takes_the_place_of_nothing() {
    let chain = beside_programs();
    let first = Part::Web(web_update(&chain, None, 1));
    let all = Motion::Together(vec![first, sets(&chain, &[APP])]);
    asks(&chain, &all);
    let other = web_update(&chain, None, 2);
    let newest = Motion::WebUpdate(web_update(&chain, Some(other.archive), 3));
    let votes = |motion: Motion| {
        for voter in [BY_ADA, BY_BOB] {
            sends(&chain, voter, &Op::Vote(motion.clone())).unwrap();
        }
    };
    votes(Motion::WebUpdate(other));
    asks(&chain, &newest);
    votes(all);
    let [still] = super::asked::asked(&chain).try_into().unwrap();
    assert_eq!(still.motion, Open::of(&newest));
}

#[test]
fn a_newer_ask_takes_back_the_ones_it_covers_and_holds_the_code_it_brings() {
    let chain = beside_programs();
    let web = Motion::WebUpdate(web_update(&chain, None, 1));
    let program = Motion::Together(vec![sets(&chain, &[APP])]);
    asks(&chain, &web);
    asks(&chain, &program);
    assert_eq!(super::asked::asked(&chain).len(), 2);
    assert_eq!(valset_holds(&chain).len(), 2, "the web app and the code");
    let all = Motion::Together(vec![
        Part::Web(web_update(&chain, None, 2)),
        sets(&chain, &[APP, MOVED]),
    ]);
    asks(&chain, &all);
    let [now] = super::asked::asked(&chain).try_into().unwrap();
    assert_eq!(now.motion, Open::of(&all));
    assert_eq!(valset_holds(&chain).len(), 3);
}

#[test]
fn what_one_part_has_asked_for_is_asked_of_nobody_once_another_part_did_it() {
    let asks_for_two = || grant(&[ASKS_FOR, "two"].concat(), &[]);
    let passes_with = |parts: Vec<Part>| {
        let chain = beside_programs();
        asks(&chain, &Motion::Together(parts));
        both_approve(&chain);
        chain
    };
    let chain = passes_with(vec![asks_for_two()]);
    let [still] = super::asked::asked(&chain).try_into().unwrap();
    assert_eq!(still.motion, Open::of(&grant("two", &[]).motion()));
    let chain = passes_with(vec![asks_for_two(), grant("two", &[])]);
    assert_eq!(super::asked::asked(&chain), []);
    for user in [ADA, BOB] {
        assert_eq!(super::asked::requests(&chain, user), []);
    }
}

#[test]
fn a_newer_ask_finds_each_it_covers_whatever_was_asked_for_since() {
    let chain = beside_programs();
    asks(&chain, &update(&chain, &[APP, MOVED], "1"));
    asks(&chain, &update(&chain, &[APP], "2"));
    asks(&chain, &update(&chain, &[MOVED], "2"));
    assert_eq!(super::asked::asked(&chain).len(), 3);
    let newest = update(&chain, &[APP, MOVED], "3");
    asks(&chain, &newest);
    let [now] = super::asked::asked(&chain).try_into().unwrap();
    assert_eq!(now.motion, Open::of(&newest));
}

#[test]
fn a_newer_ask_takes_back_more_than_one_frame_looks_at() {
    let chain = beside_programs();
    let others: Vec<String> = (10..35).map(|n| format!("acme/app-{n}")).collect();
    for other in &others {
        asks(&chain, &Motion::Together(vec![sets(&chain, &[APP, other])]));
    }
    assert_eq!(super::asked::asked(&chain).len(), others.len());
    let names: Vec<&str> = others.iter().map(String::as_str).chain([APP]).collect();
    let all = Motion::Together(vec![sets(&chain, &names)]);
    asks(&chain, &all);
    let [now] = super::asked::asked(&chain).try_into().unwrap();
    assert_eq!(now.motion, Open::of(&all));
}

#[test]
fn a_newer_update_covers_an_older_one_whose_programs_came_with_other_grants() {
    let chain = beside_programs();
    let brings = |grants: Vec<Part>| {
        let programs = std::iter::once(sets(&chain, &[APP]));
        Motion::Together(programs.chain(grants).collect())
    };
    asks(&chain, &brings(vec![grant("one", &[APP])]));
    let newer = brings(vec![grant("two", &[APP])]);
    asks(&chain, &newer);
    let [now] = super::asked::asked(&chain).try_into().unwrap();
    assert_eq!(now.motion, Open::of(&newer));
    let bare = Motion::Together(vec![sets(&chain, &[MOVED]), grant("two", &[])]);
    asks(&chain, &bare);
    let both = super::asked::asked(&chain).len();
    assert_eq!(both, 2, "a setting by itself is covered by nothing else");
}

#[test]
fn parts_change_different_things_and_go_with_a_change_before_them() {
    let chain = beside_programs();
    let refused = |parts: Vec<Part>| {
        let vote = Op::Vote(Motion::Together(parts));
        sends(&chain, BY_ADA, &vote).unwrap_err().code
    };
    assert_eq!(refused(Vec::new()), code::INVALID_INPUT);
    let twice = vec![sets(&chain, &[APP]), sets(&chain, &[MOVED, APP])];
    assert_eq!(refused(twice), code::INVALID_INPUT);
    let too_early = vec![grant("one", &[APP]), sets(&chain, &[APP])];
    assert_eq!(refused(too_early), code::INVALID_INPUT);
}

#[test]
fn a_core_asked_for_with_other_parts_goes_on_under_rules_decided_since() {
    let chain = beside_programs();
    let core = core(&chain, 1);
    its_upload_ends(&chain, &core);
    let Motion::CoreUpdate(update) = &core else {
        panic!();
    };
    let web = Part::Web(web_update(&chain, None, 1));
    let all = Motion::Together(vec![Part::Core(update.clone()), web.clone()]);
    asks(&chain, &all);
    let rules = next_rules(&chain);
    for voter in [BY_ADA, BY_BOB] {
        sends(&chain, voter, &Op::Vote(rules.clone())).unwrap();
    }
    let before = update.read().unwrap();
    let core = Part::Core(Open::of(&CoreUpdate {
        previous: before.previous + 1,
        ..before
    }));
    let anew = Motion::Together(vec![core, web]);
    let [waits] = super::asked::asked(&chain).try_into().unwrap();
    assert_eq!((waits.motion, waits.waits_on), (Open::of(&anew), vec![]));
    passes(&chain, 12);
    both_approve(&chain);
    let done = Outcome::Each(vec![Outcome::Applied, Outcome::Applied]);
    assert_eq!(outcome(&chain, &anew), Some(done));
    let held = valset_holds(&chain);
    assert!(
        files(&Motion::CoreUpdate(update.clone()))
            .iter()
            .all(|file| held.contains(file))
    );
}

#[test]
fn every_core_asked_for_goes_on_under_rules_decided_since_and_not_the_newest_alone() {
    let chain = beside_programs();
    let web = Part::Web(web_update(&chain, None, 1));
    let update = Motion::Together(vec![core_part(&chain, 1), web]);
    let newer_core = core(&chain, 2);
    asks(&chain, &update);
    asks(&chain, &newer_core);
    let rules = next_rules(&chain);
    for voter in [BY_ADA, BY_BOB] {
        sends(&chain, voter, &Op::Vote(rules.clone())).unwrap();
    }
    let Ok(Reply::Decisions(now)) = chain.query(crate::PROGRAM, &Query::Decisions) else {
        panic!();
    };
    let core_of = |motion: Motion| match motion {
        Motion::CoreUpdate(update) => update,
        Motion::Together(parts) => match &parts[0] {
            Part::Core(update) => update.clone(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    let asked = super::asked::asked(&chain).into_iter();
    let on = asked.map(|asked| core_of(asked.motion.read().unwrap()).read().unwrap());
    let on: Vec<u64> = on.map(|update| update.previous).collect();
    assert_eq!(on, [now, now]);
}

#[test]
fn a_link_to_a_vote_says_how_many_agreed_and_what_became_of_it() {
    let chain = beside_programs();
    let web = Motion::WebUpdate(web_update(&chain, None, 1));
    let host = chain.host(crate::PROGRAM);
    let id = abi::hex(
        &host
            .query(chain.env(crate::PROGRAM))
            .sha256(abi::encode(&web)),
    );
    let path = vec![crate::OBJECT.to_owned(), id];
    let stage = || {
        let asked = Query::LinkStandings(LinkStandings {
            paths: vec![path.clone()],
            page: PageRequest::default(),
        });
        match chain.query(crate::PROGRAM, &asked).unwrap() {
            Reply::LinkStandings(mut page) => page.items.remove(0).1.map(|now| now.stage),
            other => panic!("{other:?}"),
        }
    };
    let agreed = |words: &str| {
        Some(Stage::Waiting {
            on: On::Words(words.to_owned()),
        })
    };
    assert_eq!(stage(), None);
    sends(&chain, BY_ADA, &asks_for(&web)).unwrap();
    assert_eq!(stage(), agreed("0 of 3 approved"));
    sends(&chain, BY_BOB, &Op::Vote(web.clone())).unwrap();
    assert_eq!(stage(), agreed("2 of 3 approved"));
    sends(&chain, BY_ADA, &Op::Vote(web.clone())).unwrap();
    assert!(matches!(stage(), Some(Stage::Over { word, .. }) if word == "Approved"));
}
