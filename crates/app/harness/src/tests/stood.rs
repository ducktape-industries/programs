//! What Moments says a conversation did between two frames a person follows it by, what reached it that
//! nobody said, and that both wait for the walk over the frames kept before.
use super::gists::{back, kept, part, turn, uses};
use super::sight::{alone, asked_as};
use super::*;
use crate::state::FRAMES;
use crate::stood::{STANDS, STOOD, WALK};
use crate::{GistTold, Moment, MomentKind, WhenNoted, Work};

const TALK: [MomentKind; 4] = [
    MomentKind::Asked,
    MomentKind::Posted,
    MomentKind::Ended,
    MomentKind::News,
];

fn asks(thread: u64, kinds: &[MomentKind], page: PageRequest) -> Query {
    Query::Moments {
        thread,
        kinds: kinds.to_vec(),
        page,
    }
}

fn read(reply: Reply) -> (Vec<Moment>, Option<Vec<u8>>) {
    let Reply::Moments(WhenNoted::Noted(rows)) = reply else {
        panic!("Moments answers the moments of a conversation that is noted")
    };
    let read = |moment: &abi::open::Open<Moment>| moment.read().expect("a moment");
    (rows.items.iter().map(read).collect(), rows.next)
}

fn moments(chain: &MockChain, thread: u64, kinds: &[MomentKind]) -> Vec<Moment> {
    let asked = asks(thread, kinds, PageRequest::every());
    read(chain.query(PROGRAM, &asked).unwrap()).0
}

fn told(moment: &Moment) -> Vec<GistTold> {
    let read = moment.told.iter().map(|told| told.read());
    read.map(|told| told.expect("a kind this build knows"))
        .collect()
}

fn work(moment: &Moment) -> Work {
    moment
        .work
        .0
        .as_ref()
        .and_then(abi::open::Open::read)
        .expect("noted work")
}

fn thinks(text: &str) -> Said {
    Said::Thinking {
        text: text.into(),
        signature: String::new(),
    }
}

fn posts(id: &str) -> Said {
    let input = json!({ "at": room_at("general"), "text": "Done." });
    uses(id, "post", input)
}

fn puts(id: &str) -> Said {
    uses(id, "blob_put", json!({ "kind": "part", "content": "a" }))
}

fn finds(id: &str) -> Said {
    uses(id, "thread_search", json!({ "pattern": "heron" }))
}

fn asked(text: &str) -> Body {
    Body::Post {
        author: Principal::Account(7),
        text: text.into(),
    }
}

fn call_ended(call: &str, exit_code: i64) -> Body {
    let said = json!({ "id": 7, "node": "builder", "exit_code": exit_code }).to_string();
    let notice = HarnessNotice::Call {
        tool: "bash".into(),
        call: call.into(),
        about: "ls".into(),
        said: CallSaid::Ended { said },
    };
    Body::Harness { notice }
}

fn resting() -> HarnessNotice {
    HarnessNotice::Resting {
        given: vec!["the harbour".into()],
    }
}

fn worked() -> (World, u64) {
    let world = world();
    let thread = world.opened("m1", "write it down", Some(WINDOW));
    let chain = &world.chain;
    chain.at(10, 10_000);
    let first = turn(vec![
        thinks("Look first."),
        thinks(" "),
        Said::Text("It should be in here.".into()),
        finds("a"),
        puts("b"),
    ]);
    let refused = back("b", "blob_put", json!("no space"), true);
    kept(chain, thread, vec![first, refused]);
    chain.at(20, 20_000);
    kept(chain, thread, vec![call_ended("c", 1), call_ended("d", 0)]);
    chain.at(30, 30_000);
    let speaks = turn(vec![thinks("Say it."), posts("said"), puts("e")]);
    kept(chain, thread, vec![speaks]);
    chain.at(40, 40_000);
    let made = back("e", "blob_put", json!("ok"), false);
    kept(
        chain,
        thread,
        vec![made, turn(vec![Said::Text("Over.".into())])],
    );
    (world, thread)
}

#[test]
fn a_moment_says_what_was_done_from_it_to_the_next_one() {
    let (world, thread) = worked();
    let all = moments(&world.chain, thread, &TALK);
    let each: Vec<Work> = all.iter().map(work).collect();
    let after_the_post = Work {
        writes: 1,
        until: 40_000,
        ..Work::default()
    };
    let after_the_ask = Work {
        looks: 1,
        writes: 1,
        thoughts: 3,
        refused: 1,
        failed: 1,
        until: 30_000,
        ..Work::default()
    };
    assert_eq!(
        each,
        [Work::default(), after_the_post, after_the_ask],
        "a thought that led to a post comes before it, one without words is none, and words beside a call are one"
    );
}

#[test]
fn what_was_done_lies_between_the_moments_asked_for_on_whichever_page_they_are() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let of_the_ask = work(&moments(chain, thread, &[MomentKind::Asked])[0]);
    assert_eq!((of_the_ask.writes, of_the_ask.until), (2, 40_000));

    assert_pages_agree(chain, thread);
}

fn assert_pages_agree(chain: &MockChain, thread: u64) {
    let mut paged = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest::resume(after, 1);
        let (rows, next) = read(chain.query(PROGRAM, &asks(thread, &TALK, page)).unwrap());
        paged.extend(rows);
        after = next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(paged, moments(chain, thread, &TALK));
}

#[test]
fn a_post_that_was_refused_leaves_the_work_around_it_whole() {
    let (world, thread) = worked();
    let chain = &world.chain;
    chain.at(50, 50_000);
    kept(
        chain,
        thread,
        vec![asked("and then?"), turn(vec![puts("f"), posts("lost")])],
    );
    kept(chain, thread, vec![back("lost", "post", json!("no"), true)]);
    chain.at(60, 60_000);
    kept(chain, thread, vec![turn(vec![puts("g")])]);
    let asked = &moments(chain, thread, &TALK)[0];
    let done = work(asked);
    let steps = super::gists::told(chain, thread, asked.seq + 1);
    let attempted = super::gists::called("lost", 0, "posting", Some(crate::ToolKind::Writes));
    assert_eq!(steps[0][1], attempted);
    assert_eq!((done.writes, done.refused, done.until), (2, 1, 60_000));
    assert_pages_agree(chain, thread);
    kept(chain, thread, vec![turn(vec![Said::Text("Over.".into())])]);
    assert_pages_agree(chain, thread);
}

#[test]
fn the_first_attempt_still_divides_the_work_when_only_the_second_post_arrived() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let said = vec![
        finds("before"),
        posts("lost"),
        puts("between"),
        posts("sent"),
    ];
    kept(chain, thread, vec![asked("Which one?"), turn(said)]);
    kept(chain, thread, vec![back("lost", "post", json!("no"), true)]);
    let all = moments(chain, thread, &TALK);
    let [post, ask, ..] = &all[..] else {
        panic!("the answer and the ask")
    };
    assert!(
        matches!(&told(post)[..], [GistTold::Posted {part: posted, ..}] if *posted == part("sent", 0))
    );
    let (before, after) = (work(ask), work(post));
    assert_eq!((before.looks, before.writes, before.refused), (1, 0, 0));
    assert_eq!((after.looks, after.writes, after.refused), (0, 1, 1));
    let steps = super::gists::told(chain, thread, post.seq);
    assert_eq!(
        steps[0][2],
        GistTold::Unsent {
            part: part("lost", 0)
        }
    );
    assert_pages_agree(chain, thread);
}

#[test]
fn a_message_says_whether_it_came_while_a_turn_went_on() {
    let (world, thread) = worked();
    let chain = &world.chain;
    kept(chain, thread, vec![asked("at rest")]);
    kept(chain, thread, vec![turn(vec![puts("f")]), asked("at work")]);
    let asked = moments(chain, thread, &[MomentKind::Asked]);
    let came: Vec<bool> = asked.iter().map(|asked| asked.came_at_work.0).collect();
    assert_eq!(came, [true, false, false]);
}

#[test]
fn what_reached_it_that_nobody_said_is_news_and_its_rules_are_work() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let since = moments(chain, thread, &[MomentKind::News]).len();
    let refused = Body::Refused {
        call: "x".into(),
        tool: "blob_put".into(),
        problem: "no field size".into(),
    };
    let lost = HarnessNotice::Call {
        tool: "bash".into(),
        call: "y".into(),
        about: "ls".into(),
        said: CallSaid::Replaced,
    };
    let heard = vec![
        Body::Harness { notice: resting() },
        Body::Notice {
            text: "Too late.".into(),
        },
        Body::Harness { notice: lost },
        Body::Harness {
            notice: HarnessNotice::SystemRestored,
        },
        refused,
    ];
    kept(chain, thread, heard);
    let news = moments(chain, thread, &[MomentKind::News]);
    let news = &news[..news.len() - since];
    let each: Vec<GistTold> = news.iter().flat_map(told).collect();
    let never_made = GistTold::Refused {
        call: "x".into(),
        parts: Vec::new(),
    };
    let text = "Too late.".into();
    let expected = [
        never_made,
        GistTold::Noted { text },
        GistTold::Noticed { notice: resting() },
    ];
    assert_eq!(each, expected);
    assert_eq!(news[0].refused[0].why, "no field size");
    let guided: Vec<u64> = news.iter().map(|news| work(news).guided).collect();
    assert_eq!(guided, [0, 1, 0]);
    assert!(news.iter().all(|news| work(news).refused == 0));
}

#[test]
fn a_reaction_is_the_file_tools_write_not_its_name() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let file = include_str!("../../../chat/tools/chat_react.toml").replace("chat_react", "wave");
    commit(chain, ADA, "/home/Scout/tools/wave.toml", &file);
    let thread = world.opened("m1", "Did you see it?", Some(WINDOW));
    let input = json!({"channel":"general","seq":1,"emoji":"👀"});
    kept(chain, thread, vec![turn(vec![uses("hi", "wave", input)])]);
    let moment = &moments(chain, thread, &[MomentKind::Posted])[0];
    assert_eq!(
        told(moment),
        [GistTold::Nodded {
            part: part("hi", 0),
            emoji: Some("👀".into())
        }]
    );
}

#[test]
fn reacting_and_marking_answered_are_distinct_moments_and_no_work() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let reacts = |on: bool| {
        let at = json!({"program":chat::PROGRAM,"kind":"room","id":"general"});
        let react = json!({ "resource": at, "seq": 1, "emoji": "👀", "on": on });
        json!({ "program": ::conversations::PROGRAM, "op": { "react": react } })
    };
    let marks = json!({ "program": PROGRAM, "op": { "answered": { "at": {}, "seq": 1 } } });
    kept(chain, thread, vec![asked("seen?")]);
    let said = vec![
        uses("eyes", "network_call", reacts(true)),
        uses("back", "network_call", reacts(false)),
        uses("done", "network_call", marks),
    ];
    kept(chain, thread, vec![turn(said)]);
    let all = moments(chain, thread, &TALK);
    let [nods, asked, ..] = &all[..] else {
        panic!("the ask and what answered it")
    };
    let nod = |call: &str, emoji: Option<&str>| GistTold::Nodded {
        part: part(call, 0),
        emoji: emoji.map(str::to_owned),
    };
    assert_eq!(told(nods), [nod("eyes", Some("👀")), nod("done", None)]);
    assert!(work(asked).is_none());
    assert_eq!(work(nods).writes, 1, "a reaction taken back is a call");

    let refused = vec![back("eyes", "network_call", json!("no"), true)];
    kept(chain, thread, refused);
    let nods = &moments(chain, thread, &TALK)[0];
    assert_eq!(told(nods), [nod("done", None)]);
    let through = super::gists::told(chain, thread, nods.seq);
    assert!(through[0].contains(&GistTold::Unsent {
        part: part("eyes", 0)
    }));
    assert_eq!((work(nods).writes, work(nods).refused), (1, 1));
    assert_pages_agree(chain, thread);
    let nods_from_frame = through[0]
        .iter()
        .filter(|one| matches!(one, GistTold::Nodded { .. }));
    assert_eq!(nods_from_frame.cloned().collect::<Vec<_>>(), told(nods));
}

#[test]
fn an_emoji_not_addressed_to_a_message_is_not_an_answer() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let before = moments(chain, thread, &[MomentKind::Posted]);
    let at = json!({"program":chat::PROGRAM,"kind":"room","id":"general"});
    let react = json!({"resource":at,"seq":7,"on":true,"emoji":"👀"});
    let input = json!({ "program": "x/poll", "op": { "react": react } });
    kept(
        chain,
        thread,
        vec![turn(vec![
            uses("vote", "network_call", input),
            uses("vote2", "poll_react", react),
        ])],
    );
    let after = moments(chain, thread, &[MomentKind::Posted]);
    assert_eq!(before.len(), after.len());
}

#[test]
fn a_run_that_ended_badly_in_private_is_counted_for_its_people_alone() {
    let world = world();
    let private = alone(&world);
    world.post(ADA, &private, "ask", "Do I earn too little?");
    let thread = world.threads()[0].id;
    let chain = &world.chain;
    chain.at(10, 10_000);
    kept(
        chain,
        thread,
        vec![turn(vec![puts("a")]), call_ended("b", 1)],
    );
    let asked = asks(thread, &[MomentKind::Asked], PageRequest::every());
    let read_by = |reader| work(&read(asked_as(&world, reader, &asked)).0[0]);
    let (hers, his) = (read_by(ADA), read_by(BO));
    assert_eq!((hers.writes, hers.failed), (1, 1));
    assert_eq!((his.writes, his.failed), (1, 0));
    let failed = asks(thread, &[MomentKind::Refused], PageRequest::every());
    let failed_for = |reader| read(asked_as(&world, reader, &failed)).0.len();
    assert_eq!((failed_for(ADA), failed_for(BO)), (1, 0));
}

pub(super) fn one_failure(chain: &MockChain, thread: u64, call: &str, nth: u32, why: &str) {
    let all = super::gists::told(chain, thread, 1).concat();
    let reasons: Vec<_> = all
        .iter()
        .filter_map(|one| match one {
            GistTold::CameBack {
                call: id,
                ended_badly,
                ..
            } if id == call => Some(ended_badly.0.as_slice()),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect();
    assert_eq!(reasons, [(nth, why.to_owned())]);
    let failed = moments(chain, thread, &[MomentKind::Refused]);
    let each: Vec<_> = failed.iter().flat_map(|moment| &moment.refused).collect();
    assert_eq!(each.len(), 1, "{failed:?}");
    assert_eq!(each[0].part, part(call, nth));
    assert_eq!(each[0].why, why);
    let asked = moments(chain, thread, &[MomentKind::Asked]);
    let since = work(&asked[0]);
    assert_eq!(since.failed + since.refused, 1, "{since:?}");
}

pub(super) fn unnoted(chain: &MockChain, thread: u64) {
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for (row, _) in STOOD.scan(&exec, STOOD.prefix_of(&thread)).unwrap() {
        STOOD.remove(&exec, &row);
    }
    STANDS.remove(&exec, &thread);
    store::REACHED.remove(&exec, &WALK.to_owned());
}

#[test]
fn walking_over_a_streams_start_does_not_move_its_end_back_to_the_start() {
    let (world, thread) = worked();
    let chain = &world.chain;
    chain.at(50, 50_000);
    let began = back("later", "bash", json!({"streaming":true}), false);
    kept(chain, thread, vec![began, call_ended("later", 1)]);
    unnoted(chain, thread);
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let row = crate::state::THREADS.get(&exec, &thread).unwrap().unwrap();
    let before = row.frames - 1;
    let first = FRAMES.after(&exec, thread, 0, before).unwrap();
    crate::moments::walked(&exec, &row, &first, None, Some(Default::default())).unwrap();
    assert_eq!(STANDS.get(&exec, &thread).unwrap().unwrap().through, before);
    let at = (thread, "later".to_owned());
    assert_eq!(
        crate::state::CALL_ENDS.get(&exec, &at).unwrap(),
        Some(row.frames)
    );
}

#[test]
fn news_and_work_kept_before_wait_for_the_walk_and_the_rest_is_told_meanwhile() {
    let (world, thread) = worked();
    let chain = &world.chain;
    let live = moments(chain, thread, &TALK);
    unnoted(chain, thread);
    chain.at(50, 50_000);
    kept(chain, thread, vec![asked("and then?")]);
    let news = asks(thread, &TALK, PageRequest::every());
    let not_yet: Reply = chain.query(PROGRAM, &news).unwrap();
    assert_eq!(not_yet, Reply::Moments(WhenNoted::NotYet));
    let asked = moments(chain, thread, &[MomentKind::Asked]);
    assert_eq!(asked.len(), 2);
    assert!(asked.iter().all(|asked| asked.work.0.is_none()));

    upgraded(chain);
    assert_eq!(moments(chain, thread, &TALK)[1..], live);
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let frames = FRAMES.after(&exec, thread, 0, 100).unwrap().len() as u64;
    assert_eq!(STANDS.get(&exec, &thread).unwrap().unwrap().through, frames);
}
