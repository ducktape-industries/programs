use super::gists::{back, came_back, kept, part, turn, uses};
use super::*;
use crate::moments::{MOMENTS, NOTED, STEPS};
use crate::{GistPart, GistTold, Moment, MomentKind, StepsBy, WhenNoted};

const PAGE: &str = "duck://t-00000000/pages/1";

struct Asks<'a> {
    kinds: &'a [MomentKind],
    page: PageRequest,
}

const EVERYTHING: Asks = Asks {
    kinds: &[],
    page: PageRequest::every(),
};

fn moments(chain: &MockChain, thread: u64, asks: Asks) -> (Vec<Moment>, Option<Vec<u8>>) {
    let asked = Query::Moments {
        thread,
        kinds: asks.kinds.to_vec(),
        page: asks.page,
    };
    let Reply::Moments(WhenNoted::Noted(rows)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Moments answers the moments of a conversation that is noted")
    };
    let read = |moment: &abi::open::Open<Moment>| moment.read().expect("a moment");
    (rows.items.iter().map(read).collect(), rows.next)
}

fn told(moment: &Moment) -> Vec<GistTold> {
    let read = moment.told.iter().map(|told| told.read());
    read.map(|told| told.expect("a kind this build knows"))
        .collect()
}

fn whys(moment: &Moment) -> Vec<(GistPart, String, String)> {
    let refused = moment.refused.iter().cloned();
    refused
        .map(|call| (call.part, call.tool, call.why))
        .collect()
}

fn came_to(chain: &MockChain, thread: u64, times: &[u64]) -> Vec<StepsBy> {
    let asked = Query::StepsAt {
        thread,
        times: times.to_vec(),
    };
    let Reply::StepsAt(WhenNoted::Noted(steps)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("StepsAt answers the steps of a conversation that is noted")
    };
    let read = steps.iter().map(|by| by.read());
    read.map(|by| by.expect("how far it had come")).collect()
}

fn steps_at(chain: &MockChain, thread: u64, times: &[u64]) -> Vec<u64> {
    let came = came_to(chain, thread, times).into_iter();
    came.map(|by| by.steps).collect()
}

fn posts(id: &str, text: &str) -> Said {
    uses(
        id,
        "post",
        json!({ "at": room_at("general"), "text": text }),
    )
}

fn writes(id: &str) -> Said {
    uses(id, "blob_put", json!({ "kind": "part", "content": "a" }))
}

fn refusal(call: &str) -> Body {
    back(call, "post", json!("refused"), true)
}

fn worked() -> (World, u64) {
    let world = world();
    let thread = world.opened("m1", "write it down", Some(WINDOW));
    let chain = &world.chain;
    chain.at(10, 10_000);
    let topic = uses("topic", "thread_topic", json!({ "topic": "writing" }));
    let made = back("wrote", "blob_put", json!({ "page": PAGE }), false);
    let bad = back("bad", "blob_put", json!("refused"), true);
    let first = turn(vec![writes("wrote"), topic, writes("bad")]);
    let named = back("topic", "thread_topic", json!("ok"), false);
    kept(chain, thread, vec![first, made, named, bad]);
    chain.at(20, 20_000);
    let second = turn(vec![
        posts("lost", "It is written."),
        posts("said", "Done."),
    ]);
    let stands = back("said", "post", json!("sent"), false);
    kept(chain, thread, vec![second, refusal("lost"), stands]);
    chain.at(30, 30_000);
    kept(chain, thread, vec![turn(vec![Said::Text("Over.".into())])]);
    (world, thread)
}

#[test]
fn a_moment_is_what_a_person_follows_newest_first() {
    let (world, thread) = worked();
    let (all, next) = moments(&world.chain, thread, EVERYTHING);
    assert_eq!(next, None);
    let times: Vec<u64> = all.iter().map(|each| each.time).collect();
    let asked = all.last().expect("the ask").time;
    assert_eq!(times, [30_000, 20_000, 20_000, 10_000, 10_000, asked]);
    assert_eq!(
        steps_at(&world.chain, thread, &times),
        [4, 4, 4, 2, 2, 0],
        "its own topic is no step, and a refused call is one"
    );
    let text = Some("Over.".to_owned());
    assert_eq!(
        told(&all[0]),
        [GistTold::Ended {
            text,
            sources: Default::default()
        }]
    );
    let refused = |call: &str| GistTold::Refused {
        call: call.into(),
        parts: Vec::new(),
    };
    assert_eq!(told(&all[1]), [refused("lost")]);
    let said = told(&all[2]);
    assert!(
        matches!(&said[..], [GistTold::Posted { part: one, .. }] if *one == part("said", 0)),
        "a refused post is not told as said: {said:?}"
    );
    assert_eq!(told(&all[3]), [refused("bad")]);
    assert!(all[2].refused.is_empty());
    let why = json!("refused").to_string();
    let of_bad = [(part("bad", 0), "blob_put".to_owned(), why)];
    assert_eq!(whys(&all[3]), of_bad);
    assert_eq!(told(&all[4]), [came_back("wrote", &[PAGE])]);
    assert!(
        matches!(&told(&all[5])[..], [GistTold::Asked(asked)] if asked.text.contains("write it down"))
    );
}

#[test]
fn only_the_refused_calls_of_a_gather_say_why() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let calls = json!([
        { "tool": "files_read", "input": { "path": "/shared/a.md" } },
        { "tool": "blob_put", "input": { "kind": "part", "content": "b" } },
    ]);
    let answers = json!({ "results": [
        { "tool": "files_read", "failed": false, "text": "a" },
        { "tool": "blob_put", "failed": true, "text": "no space" },
    ] });
    let made = turn(vec![uses("many", "gather", json!({ "calls": calls }))]);
    kept(
        chain,
        thread,
        vec![made, back("many", "gather", answers, false)],
    );
    let refused = [MomentKind::Refused];
    let newest = Asks {
        kinds: &refused,
        page: PageRequest::first(1),
    };
    let (rows, _) = moments(chain, thread, newest);
    let of_the_write = (part("many", 1), "blob_put".into(), "no space".into());
    assert_eq!(whys(&rows[0]), [of_the_write]);
    let posted = [MomentKind::Posted];
    let (rows, _) = moments(
        chain,
        thread,
        Asks {
            kinds: &posted,
            page: PageRequest::every(),
        },
    );
    assert!(rows.iter().all(|row| row.refused.is_empty()));
}

#[test]
fn moments_answers_the_kinds_asked_for_and_a_page_at_a_time() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let words = [MomentKind::Asked, MomentKind::Posted];
    let of_words = Asks {
        kinds: &words,
        page: PageRequest::every(),
    };
    let (every, _) = moments(chain, thread, of_words);
    let times: Vec<u64> = every.iter().map(|each| each.time).collect();
    assert_eq!((times.len(), times[0]), (2, 20_000));

    let mut paged = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest::resume(after.clone(), 1);
        let (rows, next) = moments(chain, thread, Asks { page, ..EVERYTHING });
        paged.extend(rows);
        after = next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(paged, moments(chain, thread, EVERYTHING).0);
}

#[test]
fn a_page_whose_posts_were_all_refused_still_leads_to_the_moments_before_it() {
    let (world, thread) = worked();
    let chain = &world.chain;
    kept(
        chain,
        thread,
        vec![turn(vec![posts("late", "Late.")]), refusal("late")],
    );
    let posted = [MomentKind::Posted];
    let of_posts = |page| Asks {
        kinds: &posted,
        page,
    };
    let (rows, next) = moments(chain, thread, of_posts(PageRequest::first(1)));
    assert!(rows.is_empty());
    let (rows, _) = moments(chain, thread, of_posts(PageRequest::resume(next, 1)));
    assert_eq!(rows[0].time, 20_000);
}

#[test]
fn steps_at_counts_each_call_of_a_gather_up_to_each_time_asked() {
    let (world, thread) = worked();
    let chain = &world.chain;
    chain.at(40, 40_000);
    let write = json!({ "tool": "blob_put", "input": { "kind": "part", "content": "a" } });
    let topic = json!({ "tool": "thread_topic", "input": { "topic": "more" } });
    let gathered = json!({ "calls": [write, topic, write] });
    kept(
        chain,
        thread,
        vec![turn(vec![uses("g", "gather", gathered)])],
    );
    let times = [40_000, 0, 10_000, 19_999, 20_000, 39_999, u64::MAX];
    assert_eq!(steps_at(chain, thread, &times), [6, 0, 2, 2, 4, 4, 6]);
    assert_eq!(steps_at(chain, thread + 100, &times), [0; 7]);
}

#[test]
fn the_steps_between_two_times_are_the_ones_of_the_frames_between_their_two() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let [before, after] = came_to(chain, thread, &[19_999, 20_000])[..] else {
        panic!("one for each time")
    };
    let told = super::gists::told(chain, thread, before.frame + 1);
    let between = &told[..(after.frame - before.frame) as usize];
    let is_a_step =
        |told: &&GistTold| matches!(told, GistTold::Called { .. } | GistTold::Posted { .. });
    let taken = between.iter().flatten().filter(is_a_step).count() as u64;
    assert_eq!(taken, after.steps - before.steps);
}

fn end_of(chain: &MockChain, thread: u64, call: &str) -> Option<crate::Frame> {
    let asked = Query::CallEnd {
        thread,
        call: call.into(),
    };
    let Reply::CallEnd(WhenNoted::Noted(end)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("CallEnd answers the end of a call of a conversation that is noted")
    };
    end
}

#[test]
fn a_call_s_end_is_found_however_many_frames_later_it_is_said() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let streams = |id| turn(vec![writes(id)]);
    chain.at(40, 40_000);
    kept(chain, thread, vec![streams("slow"), streams("quick")]);
    let quick = back("quick", "blob_put", json!("ok"), false);
    kept(chain, thread, vec![quick]);
    assert_eq!(end_of(chain, thread, "slow"), None);
    chain.at(50, 50_000);
    let slow = back("slow", "blob_put", json!("late"), false);
    kept(chain, thread, vec![slow.clone()]);
    let end = end_of(chain, thread, "slow").expect("its end");
    assert_eq!((end.time, end.body), (50_000, slow));
}

fn says_it_ended(call: &str, said: Value) -> Body {
    let notice = HarnessNotice::Call {
        tool: "bash".into(),
        call: call.into(),
        about: "cargo test".into(),
        said: crate::CallSaid::Ended {
            said: said.to_string(),
        },
    };
    Body::Harness { notice }
}

#[test]
fn a_command_that_ended_badly_says_why_and_its_end_is_not_the_answer_that_it_began() {
    let (world, thread) = worked();
    let chain = &world.chain;
    chain.at(40, 40_000);
    let runs = |id: &str| uses(id, "bash", json!({ "command": "cargo test" }));
    let began = |id: &str| back(id, "bash", json!({ "streaming": true, "watch": 4 }), false);
    let made = turn(vec![runs("bad"), runs("good"), runs("cut")]);
    kept(
        chain,
        thread,
        vec![made, began("bad"), began("good"), began("cut")],
    );
    chain.at(50, 50_000);
    let bad = says_it_ended(
        "bad",
        json!({ "id": 7, "node": "builder", "exit_code": 101, "stderr": "2 tests failed\n", "stdout": "running 9" }),
    );
    let good = says_it_ended(
        "good",
        json!({ "id": 7, "node": "builder", "exit_code": 0, "stdout": "ok" }),
    );
    let long = "a".repeat(3_000) + "the end";
    let cut = says_it_ended(
        "cut",
        json!({ "id": 7, "node": "builder", "exit_code": 1, "stderr": "", "stdout": long }),
    );
    kept(chain, thread, vec![bad.clone(), good, cut]);

    let end = end_of(chain, thread, "bad").expect("its end");
    assert_eq!((end.time, end.body), (50_000, bad));
    let failed = Asks {
        kinds: &[MomentKind::Refused],
        page: PageRequest::first(2),
    };
    let (found, _) = moments(chain, thread, failed);
    let [cut, bad] = &found[..] else {
        panic!("the good end is no moment: {found:?}")
    };
    let why = ("bash".to_owned(), "2 tests failed".to_owned());
    assert_eq!(whys(bad), [(part("bad", 0), why.0, why.1)]);
    let [(_, _, why)] = &whys(cut)[..] else {
        panic!("one call: {cut:?}")
    };
    assert_eq!(why.len(), 1_000);
    assert!(why.ends_with("the end"));
}

fn answers_whole(chain: &MockChain, thread: u64) -> bool {
    let asked = [
        Query::Moments {
            thread,
            kinds: Vec::new(),
            page: PageRequest::every(),
        },
        Query::StepsAt {
            thread,
            times: vec![40_000],
        },
        Query::CallEnd {
            thread,
            call: "nobody made it".into(),
        },
    ];
    let answers = asked.map(|asked| match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Moments(moments) => moments != WhenNoted::NotYet,
        Reply::StepsAt(steps) => steps != WhenNoted::NotYet,
        Reply::CallEnd(end) => end != WhenNoted::NotYet,
        _ => panic!("each answers itself"),
    });
    assert!(
        answers == [true; 3] || answers == [false; 3],
        "one answer says it is whole and another that it is not: {answers:?}"
    );
    answers[0]
}

pub(super) fn unnoted(chain: &MockChain, thread: u64) {
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for row in MOMENTS.scan(&exec, MOMENTS.prefix_of(&thread)).unwrap() {
        MOMENTS.remove(&exec, &row);
    }
    for (row, _) in STEPS.scan(&exec, STEPS.prefix_of(&thread)).unwrap() {
        STEPS.remove(&exec, &row);
    }
    let ends = crate::state::CALL_ENDS;
    for (row, _) in ends.scan(&exec, ends.prefix_of(&thread)).unwrap() {
        ends.remove(&exec, &row);
    }
    NOTED.remove(&exec, &thread);
    store::REACHED.remove(&exec, &crate::moments::WALK.to_owned());
}

#[test]
fn the_walk_notes_what_was_kept_before_and_a_frame_kept_meanwhile_waits_for_it() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let (live, _) = moments(chain, thread, EVERYTHING);
    unnoted(chain, thread);
    chain.at(40, 40_000);
    kept(chain, thread, vec![turn(vec![posts("later", "And more.")])]);
    let count = || {
        super::by_trait::steps(
            chain,
            vec![agents_trait::Stretch {
                conversation: thread,
                since: agents_trait::Since::Time(0),
                to: None,
            }],
        )
    };
    assert_eq!(count(), [None]);
    assert!(!answers_whole(chain, thread), "no answer leaves any out");

    upgraded(chain);
    let (walked, _) = moments(chain, thread, EVERYTHING);
    assert_eq!(walked[1..], live);
    assert_eq!(walked[0].time, 40_000);
    assert_eq!(steps_at(chain, thread, &[40_000]), [5]);
    assert_eq!(count(), [Some(5)]);

    chain.at(50, 50_000);
    kept(chain, thread, vec![turn(vec![writes("after")])]);
    assert_eq!(steps_at(chain, thread, &[50_000]), [6]);
}

fn forked_from(world: &World) -> u64 {
    let chain = &world.chain;
    chain.at(40, 40_000);
    let fork = Op::ForkThread { agent: world.agent };
    let output = chain.submit(signed(ADA), PROGRAM, &fork).unwrap();
    abi::decode(&output).unwrap()
}

#[test]
fn the_walk_notes_the_conversation_opened_last_first_and_then_the_ones_before_it() {
    let (world, older) = worked();
    let chain = &world.chain;
    let newer = forked_from(&world);
    unnoted(chain, older);
    unnoted(chain, newer);
    let page = |after| {
        let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        crate::moments::note_page(&exec, after, 4).unwrap()
    };
    let answered = || -> Vec<u64> {
        let each = [older, newer].into_iter();
        each.filter(|thread| answers_whole(chain, *thread))
            .collect()
    };

    let mut after = page(None);
    assert!(answered().is_empty(), "a conversation half noted says so");
    let mut whole = Vec::new();
    while after.is_some() {
        after = page(after);
        whole.push(answered());
    }
    whole.retain(|threads| !threads.is_empty());
    whole.dedup();
    assert_eq!(whole, [vec![newer], vec![older, newer]]);
    let ends = |thread| steps_at(chain, thread, &[30_000]);
    assert_eq!((ends(newer), ends(older)), (vec![4], vec![4]));
}

#[test]
fn a_conversation_forked_from_another_has_its_moments_steps_and_refusals() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let forked = forked_from(&world);
    assert!(answers_whole(chain, forked));
    let posts = |id| {
        let kinds = &[MomentKind::Posted][..];
        moments(
            chain,
            id,
            Asks {
                kinds,
                ..EVERYTHING
            },
        )
        .0
        .len()
    };
    assert_eq!((posts(thread), posts(forked)), (1, 1));
    let times = [10_000, 20_000];
    assert_eq!(
        steps_at(chain, forked, &times),
        steps_at(chain, thread, &times)
    );
}
