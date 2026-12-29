//! The promises view against a fake host: each promise says how it stands and who is on it, an owner
//! agrees and anyone else reads whose it is, one nobody holds is taken, and a sentence goes to an
//! agent with what it needs to propose it.
use std::cell::RefCell;
use std::rc::Rc;

use harness_contract::AskableAgent;
use promises_contract::{
    Break, Came, Card, Contract, Counted, Ended, Measure, Op, Over, PageResponse, Promise,
    Query as Asks, Reply, Share, Stamp, Tally, TaskAt, Terms,
};
use task_contract::{Status, TaskRow};
use view::methods::{
    ChainHeads, Head, HostNavigate, HostRandom, HostRoute, HostSession, LinkPlace, LinkVisit,
    Navigation, Session, Visit,
};
use view::prelude::{Query as Asked, Submit};
use view::testing::{TestAppContext, applied};

use super::*;

type Tasks = task_contract::Contract;
type Quickchat = quickchat_contract::Contract;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
/// Friday 25 December 2026, 12:00.
const NOW: u64 = 1_798_200_000_000;
const ME: u64 = 18;
const ADA: u64 = 21;
const BO: u64 = 17;

struct World {
    promises: Vec<Card>,
    counted: Vec<Counted>,
    breaks: Vec<Break>,
    tasks: Vec<TaskRow>,
    owners: Vec<u64>,
    fills_the_tasks_role: Option<&'static str>,
    task_41_was_opened_at: &'static str,
}

type Shared = Rc<RefCell<World>>;

fn stamp(by: u64, time: u64) -> Stamp {
    Stamp {
        by,
        height: 1,
        time,
    }
}

fn proposed(id: u64, words: &str) -> Card {
    let promise = Promise {
        id,
        terms: Terms {
            words: words.into(),
            why: "It took two hours in May.".into(),
            measure: Measure::InTime {
                at: "@acme/shop/order/*".into(),
                begins: vec!["paid".into()],
                kept: vec!["sent".into()],
                broken: vec!["lost".into()],
                off: Vec::new(),
                seconds: 20 * 60,
            },
            share: Share { kept: 2, of: 4 },
            takers: vec![ADA, BO],
        },
        over: None,
        proposed: stamp(ADA, NOW - 5 * HOUR),
        agreed: None,
        ended: None,
        tally: Tally {
            counted: 3,
            from: 1,
            kept: 3,
            broken: 0,
        },
        passed_over: None,
        breaks: 0,
        broken: None,
        task: None,
    };
    Card {
        promise,
        broken: None,
    }
}

fn agreed(id: u64, words: &str) -> Card {
    let mut card = proposed(id, words);
    card.promise.agreed = Some(stamp(ME, NOW - 4 * HOUR));
    card
}

fn broke(over: Option<Over>) -> Break {
    Break {
        n: 1,
        since: NOW - 3 * HOUR,
        stood: Tally::default(),
        over,
        task: Some(41),
    }
}

fn broken(id: u64, words: &str) -> Card {
    let mut card = agreed(id, words);
    card.promise.tally = Tally {
        counted: 7,
        from: 6,
        kept: 1,
        broken: 1,
    };
    (card.promise.breaks, card.promise.broken) = (1, Some(1));
    card.promise.task = Some(41);
    card.broken = Some(broke(None));
    card
}

fn one(n: u64, kept: bool, came: Came) -> Counted {
    Counted {
        n,
        address: format!("@acme/shop/order/{n}"),
        said: format!("Order {n} was paid"),
        since: NOW - 2 * HOUR,
        kept,
        came,
        task: None,
    }
}

fn the_last_four() -> Vec<Counted> {
    vec![
        one(7, false, Came::NotYet),
        one(6, true, Came::At(NOW - 110 * MINUTE)),
        one(5, false, Came::At(NOW - 10 * MINUTE)),
        one(4, false, Came::Failed(NOW - HOUR)),
    ]
}

fn a_task(owner: Option<u64>) -> TaskRow {
    let at = task_contract::Stamp {
        by: ADA,
        height: 1,
        time: 1,
    };
    TaskRow {
        id: 41,
        title: "A paid order is sent within 20 minutes".into(),
        status: Status::Active,
        owner,
        requester: None,
        now: String::new(),
        created: at,
        updated: at,
        finished: None,
        steps: 0,
    }
}

fn a_world(promises: Vec<Card>) -> World {
    World {
        promises,
        counted: the_last_four(),
        breaks: vec![broke(None)],
        tasks: vec![a_task(Some(ADA))],
        owners: vec![ME],
        fills_the_tasks_role: Some(task_contract::PROGRAM),
        task_41_was_opened_at: task_contract::PROGRAM,
    }
}

fn called(account: u64) -> String {
    let name = match account {
        ME => "eve",
        ADA => "ada",
        BO => "bo",
        other => panic!("nobody here is account {other}"),
    };
    name.into()
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn answer(world: &World, asked: Asks) -> Reply {
    let promises = world.promises.clone();
    match asked {
        Asks::Promises { .. } => Reply::Promises(page(promises).map(From::from)),
        Asks::Promise { promise } => {
            let mut promises = promises.into_iter();
            Reply::Promise(
                promises
                    .find(|card| card.promise.id == promise)
                    .map(From::from),
            )
        }
        Asks::Counted { .. } => Reply::Counted(page(world.counted.clone()).map(From::from)),
        Asks::Breaks { .. } => Reply::Breaks(page(world.breaks.clone()).map(From::from)),
        Asks::Tasks { breaks, .. } => {
            let tasks = breaks.into_iter().map(|of| TaskAt {
                of,
                address: format!("@{}/41", world.task_41_was_opened_at),
            });
            Reply::Tasks(page(tasks.collect()).map(From::from))
        }
        other => panic!("the view asks promises {other:?}"),
    }
}

fn owned(world: &World, asked: ownership_contract::Query) -> ownership_contract::Reply {
    use ownership_contract::{Query, Reply};
    match asked {
        Query::Owners => Reply::Owners(Some(1)),
        Query::Members { .. } => Reply::Members(page(world.owners.clone())),
        Query::InGroup { account, .. } => Reply::InGroup(world.owners.contains(&account)),
        other => panic!("the view asks ownership {other:?}"),
    }
}

fn on_the_network(
    keeps_work: Option<&str>,
    asked: programs_contract::Query,
) -> programs_contract::Reply {
    use programs_contract::{Entry, Filled, Query, Reply};
    let filled = keeps_work.map(|program| Filled {
        role: tasks_trait::NAME.into(),
        program: program.into(),
        office: false,
    });
    match asked {
        Query::Filled => Reply::Filled(filled.into_iter().collect()),
        Query::Program(program) => Reply::Program {
            height: 1,
            entry: (program == quickchat_contract::PROGRAM).then(|| Entry {
                program,
                code: abi::BlobId::Sha256([1; 32]),
                params: Vec::new(),
            }),
        },
        Query::Views { .. } => view::testing::no_view_alone(),
        other => panic!("the view asks programs {other:?}"),
    }
}

fn opened_by(account: Option<u64>, world: World, route: &str) -> (TestAppContext, Shared) {
    let (mut cx, world) = seated(account, world);
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    (cx, world)
}

fn seated(account: Option<u64>, world: World) -> (TestAppContext, Shared) {
    let mut cx = TestAppContext::new();
    let world = Rc::new(RefCell::new(world));
    let host = cx.host();
    let of = world.clone();
    host.handle::<Asked<Contract>>(move |asked| Ok(answer(&of.borrow(), asked)));
    let of = world.clone();
    host.handle::<Asked<ownership_contract::Contract>>(move |asked| Ok(owned(&of.borrow(), asked)));
    host.handle::<Asked<identity_contract::Contract>>(|asked| {
        let answer = identity_contract::mock::people(called, &asked);
        Ok(answer.unwrap_or_else(|| panic!("the view asks identity {asked:?}")))
    });
    let of = world.clone();
    host.handle::<Asked<Tasks>>(move |asked| match asked {
        task_contract::Query::Numbered { tasks, .. } => {
            assert_eq!(tasks, [41]);
            Ok(task_contract::Reply::Tasks(page(of.borrow().tasks.clone())))
        }
        other => panic!("the view asks task {other:?}"),
    });
    host.handle::<Asked<harness_contract::Contract>>(|_| {
        let agent = |agent: u64, name: &str| AskableAgent {
            agent,
            name: name.into(),
        };
        let agents = vec![agent(BO, "bo"), agent(ADA, "ada")];
        Ok(harness_contract::Reply::Askable(page(agents)))
    });
    host.handle::<Submit<Contract>>(|_| Ok(applied(Vec::new())));
    host.handle::<Submit<Tasks>>(|_| Ok(applied(Vec::new())));
    host.handle::<Submit<Quickchat>>(|_| Ok(applied(abi::encode(&9u64))));
    host.handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    let of = world.clone();
    host.handle::<Asked<programs_contract::Contract>>(move |asked| {
        Ok(on_the_network(of.borrow().fills_the_tasks_role, asked))
    });
    cx.open::<Promises>();
    cx.host().stream::<HostSession>().send(Session {
        account,
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    (cx, world)
}

fn opened(world: World, route: &str) -> TestAppContext {
    opened_by(Some(ME), world, route).0
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Contract>>()
}

#[track_caller]
fn says(cx: &TestAppContext, text: &str) {
    assert!(cx.has_text(text), "{text:?} is not among {:?}", cx.texts());
}

#[test]
fn a_route_names_the_page_it_opens() {
    for route in [
        Route::List,
        Route::New,
        Route::Promise(7),
        Route::Change(7),
        Route::Talk(7),
    ] {
        assert_eq!(route_of(&route.path()), Some(route));
    }
    assert_eq!(route_of("7/break/2"), Some(Route::Promise(7)));
    assert_eq!(route_of("07"), None);
}

#[test]
fn the_list_says_how_each_stands_and_who_is_on_a_broken_one() {
    let mut quiet = agreed(5, "The nightly backup is made every day");
    quiet.promise.tally = Tally::default();
    let cx = opened(
        a_world(vec![
            proposed(8, "A question is answered within a day"),
            broken(7, "A paid order is sent within 20 minutes"),
            agreed(6, "The shelves are full every morning"),
            quiet,
        ]),
        "",
    );
    says(&cx, "Proposed by ada");
    says(&cx, "Broken since 9:00 AM, ada is on it");
    says(&cx, say!(kept));
    says(&cx, say!(nothing_counted_yet));
}

#[test]
fn a_link_that_names_no_promise_says_so_until_one_is_opened() {
    for touch in [false, true] {
        let promises = vec![agreed(6, "The shelves are full every morning")];
        let (mut cx, _) = seated(Some(ME), a_world(promises));
        cx.simulate_touch(touch);
        cx.simulate_link_to_nothing("nowhere");
        press(&mut cx, "6");
        assert!(cx.find(design::OPENS_NOTHING).is_none(), "touch {touch}");
    }
}

#[test]
fn a_promise_picked_on_the_list_the_view_opened_on_is_a_visit_over_it() {
    let promises = vec![agreed(6, "The shelves are full every morning")];
    let (mut cx, _) = seated(Some(ME), a_world(promises));
    press(&mut cx, "6");
    let steps = cx.host().requests::<HostNavigate>();
    assert_eq!(steps, [Navigation::Visit(b"6".to_vec())]);
}

#[test]
fn back_on_a_phone_returns_to_the_list_the_promise_was_picked_on() {
    let promises = vec![agreed(6, "The shelves are full every morning")];
    let (mut cx, _) = seated(Some(ME), a_world(promises));
    cx.simulate_touch(true);
    cx.run_until_parked();
    press(&mut cx, "6");
    cx.simulate_back();
    cx.run_until_parked();
    let steps = cx.host().requests::<HostNavigate>();
    assert_eq!(steps.last(), Some(&Navigation::Replace(Vec::new())));
}

#[test]
fn a_broken_promise_shows_the_last_few_what_it_takes_and_whom_it_is_with() {
    let promises = vec![broken(7, "A paid order is sent within 20 minutes")];
    let cx = opened(a_world(promises), "7");
    says(&cx, "Broken since 9:00 AM");
    says(&cx, "1 in time, 3 late or failed");
    says(
        &cx,
        "Kept again once 2 of the last 4 that came since are in time. So far 1.",
    );
    says(&cx, "ada");
    says(&cx, "Task 41");
    says(&cx, "Order 7 was paid");
    says(&cx, "Late, still waiting");
    says(&cx, "Late by 1 hour");
    says(&cx, "Failed");
    assert!(cx.find("promise-take").is_none(), "somebody is on it");
}

#[test]
fn a_task_nobody_holds_is_taken_from_the_promise() {
    let mut world = a_world(vec![broken(7, "A paid order is sent within 20 minutes")]);
    world.tasks = vec![a_task(None)];
    let mut cx = opened(world, "7");
    says(&cx, say!(nobody_is_on_it));
    press(&mut cx, "promise-take");
    assert_eq!(
        cx.host().requests::<Submit<Tasks>>(),
        [task_contract::Op::Assign {
            task: 41,
            owner: Some(ME),
        }]
    );
}

const ERRANDS: &str = "acme/errands";

fn links_visited_by_pressing(cx: &mut TestAppContext, pressed: &str) -> Vec<Visit> {
    press(cx, pressed);
    cx.host().requests::<LinkVisit>()
}

#[test]
fn work_opened_elsewhere_before_tasks_had_the_role_is_no_task_of_tasks_with_its_number() {
    for owner in [Some(ADA), None] {
        let mut world = a_world(vec![broken(7, "A paid order is sent within 20 minutes")]);
        (world.task_41_was_opened_at, world.tasks) = (ERRANDS, vec![a_task(owner)]);
        let mut cx = opened(world, "7");
        says(&cx, "Broken since 9:00 AM");
        assert!(!cx.has_text("ada"), "{:?}", cx.texts());
        assert!(!cx.has_text(say!(nobody_is_on_it)), "{:?}", cx.texts());
        assert!(cx.find("promise-take").is_none(), "nobody said who has it");
        let there = Visit::to("duck://example-0a1b2c3d/@acme/errands/41", LinkPlace::Here);
        assert_eq!(links_visited_by_pressing(&mut cx, "promise-task"), [there]);
    }
}

#[test]
fn work_opened_at_tasks_stays_there_once_another_program_has_the_role_or_none() {
    let there = "duck://example-0a1b2c3d/@ducktape-industries/task/41";
    let there = Visit::to(there, LinkPlace::Here);
    for keeps_work in [Some(ERRANDS), None] {
        let mut world = a_world(vec![broken(7, "A paid order is sent within 20 minutes")]);
        world.fills_the_tasks_role = keeps_work;
        let mut cx = opened(world, "7");
        says(&cx, "ada");
        assert_eq!(
            links_visited_by_pressing(&mut cx, "promise-task"),
            std::slice::from_ref(&there)
        );

        let mut world = a_world(vec![agreed(7, "A paid order is sent within 20 minutes")]);
        world.breaks = vec![broke(Some(Over::Back { time: NOW - HOUR }))];
        world.fills_the_tasks_role = keeps_work;
        let mut cx = opened(world, "7");
        assert_eq!(
            links_visited_by_pressing(&mut cx, "break-1"),
            std::slice::from_ref(&there)
        );
    }
}

#[test]
fn a_network_where_no_program_keeps_tasks_says_that_nobody_is_told() {
    let mut card = broken(7, "A paid order is sent within 20 minutes");
    card.promise.task = None;
    let mut world = a_world(vec![card]);
    (world.breaks, world.fills_the_tasks_role) = (Vec::new(), None);
    let cx = opened(world, "7");
    says(&cx, say!(no_program_keeps_tasks_here));
}

#[test]
fn one_that_is_back_says_since_when_and_when_it_broke() {
    let mut card = agreed(7, "A paid order is sent within 20 minutes");
    card.promise.breaks = 1;
    let mut world = a_world(vec![card]);
    world.breaks = vec![broke(Some(Over::Back { time: NOW - HOUR }))];
    let cx = opened(world, "7");
    says(&cx, "Kept again since 11:00 AM");
    says(&cx, "It broke once");
    says(&cx, "9:00 AM to 11:00 AM");
    says(&cx, "ada takes it, then bo");
}

#[test]
fn an_owner_agrees_and_ending_is_asked_twice() {
    let promises = vec![proposed(8, "A question is answered within a day")];
    let mut cx = opened(a_world(promises), "8");
    says(&cx, "Counted since 7:00 AM");
    says(&cx, say!(opens_work_once_agreed));
    press(&mut cx, "promise-agree");
    press(&mut cx, "promise-end");
    assert_eq!(sent(&cx), [Op::Agree { promise: 8 }]);
    press(&mut cx, "promise-end-yes");
    assert_eq!(sent(&cx)[1..], [Op::End { promise: 8 }]);
}

#[test]
fn agree_stays_pressed_until_the_promise_stands_agreed() {
    let words = "A question is answered within a day";
    let (mut cx, world) = opened_by(Some(ME), a_world(vec![proposed(8, words)]), "8");
    cx.host().never::<Asked<Contract>>();
    press(&mut cx, "promise-agree");
    assert_eq!(sent(&cx), [Op::Agree { promise: 8 }]);
    assert!(cx.interactivity("promise-agree").aria.busy);
    *world.borrow_mut() = a_world(vec![agreed(8, words)]);
    cx.host()
        .handle::<Asked<Contract>>(move |asked| Ok(answer(&world.borrow(), asked)));
    cx.host().answer_held::<Asked<Contract>>();
    cx.run_until_parked();
    assert!(cx.find("promise-agree").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_proposal_whose_cases_are_work_says_that_nothing_is_counted_before_it_is_agreed_to() {
    let mut answered = proposed(8, "A question is answered within a day");
    answered.promise.terms.measure = Measure::Done {
        at: "@acme/shop/question/*".into(),
        begins: vec!["asked".into()],
        seconds: 24 * 60 * 60,
    };
    let cx = opened(a_world(vec![answered]), "8");
    says(&cx, say!(counted_once_agreed));
    assert!(!cx.has_text("Counted since 7:00 AM"));
}

#[test]
fn whoever_may_not_agree_reads_whose_it_is() {
    let promises = vec![proposed(8, "A question is answered within a day")];
    let world = World {
        owners: vec![BO, ADA],
        ..a_world(promises)
    };
    let cx = opened(world, "8");
    says(
        &cx,
        "An owner of this network agrees for everyone: bo or ada.",
    );
    assert!(cx.find("promise-agree").is_none());
    assert!(cx.find("promise-end").is_none(), "it is not theirs");
}

#[test]
fn a_promise_that_ended_leads_to_the_one_in_its_place() {
    let mut old = agreed(6, "A paid order is sent within 20 minutes");
    old.promise.ended = Some(Ended {
        at: stamp(ME, NOW - HOUR),
        replaced_by: Some(7),
    });
    let new = agreed(7, "A paid order is sent within 40 minutes");
    let mut cx = opened(a_world(vec![new, old]), "6");
    says(&cx, "Kept until 11:00 AM");
    assert!(cx.find("promise-change").is_none(), "it is over");
    press(&mut cx, "promise-other");
    says(&cx, "A paid order is sent within 40 minutes");
    assert!(cx.find("promise-change").is_some());
}

#[test]
fn a_sentence_goes_to_an_agent_with_what_it_needs() {
    let promises = vec![proposed(8, "A question is answered within a day")];
    let mut cx = opened(a_world(promises), "new");
    assert!(cx.interactivity("promises-ask").on_click.is_none());
    cx.simulate_input("promises-sentence", " The shelves are full every morning ");
    cx.run_until_parked();
    says(&cx, "Ask ada");
    press(&mut cx, "promises-ask");
    let asked = cx.host().requests::<Submit<Quickchat>>();
    let [quickchat_contract::Op::Ask { agent, blocks, .. }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!(*agent, ADA, "who proposed the last one is asked");
    let said = format!("{blocks:?}");
    assert!(
        said.contains("keeps: The shelves are full every morning"),
        "{said}"
    );
    says(&cx, "ada is working on it");
    says(&cx, say!(open_conversation));
}

#[test]
fn whoever_was_asked_is_called_by_name_before_their_account_is_read() {
    let mut cx = opened(a_world(Vec::new()), "new");
    cx.host().never::<Asked<identity_contract::Contract>>();
    cx.simulate_input("promises-sentence", "The shelves are full every morning");
    cx.run_until_parked();
    press(&mut cx, "promises-ask");
    says(&cx, "bo is working on it");
}

#[test]
fn a_change_names_the_promise_it_is_of() {
    let promises = vec![agreed(7, "A paid order is sent within 20 minutes")];
    let mut cx = opened(a_world(promises), "7");
    press(&mut cx, "promise-change");
    cx.simulate_input("promises-sentence", "Within 40 minutes");
    cx.run_until_parked();
    press(&mut cx, "promises-ask");
    let asked = format!("{:?}", cx.host().requests::<Submit<Quickchat>>());
    assert!(asked.contains("Send Propose with over 7"), "{asked}");
    let link = "duck://example-0a1b2c3d/@ducktape-industries/promises/7";
    assert!(asked.contains(link), "{asked}");
}

#[test]
fn a_promise_is_discussed_in_its_own_conversation() {
    let promises = vec![agreed(7, "A paid order is sent within 20 minutes")];
    let mut cx = opened(a_world(promises), "7");
    press(&mut cx, "promise-talk-about");
    let view::wire::Node::Embed { link, .. } = cx.node("promise-talk") else {
        panic!("the conversation is no embed");
    };
    assert!(
        link.contains("ducktape-industries/conversations/"),
        "{link}"
    );
    assert!(link.ends_with("/promise/7"), "{link}");
}

#[test]
fn a_promise_is_discussed_under_the_name_promises_runs_by_on_the_network() {
    let promises = vec![agreed(7, "A paid order is sent within 20 minutes")];
    let mut cx = opened(a_world(promises), "7");
    cx.host().stream::<HostSession>().send(Session {
        account: Some(ME),
        chain_id: "example#0a1b2c3d".into(),
        runs_as: vec![(promises_contract::PROGRAM.into(), "acme/vows".into())],
        ..Session::default()
    });
    cx.run_until_parked();
    press(&mut cx, "promise-talk-about");
    let view::wire::Node::Embed { link, .. } = cx.node("promise-talk") else {
        panic!("the conversation is no embed");
    };
    let there = promises_contract::resource("acme/vows", 7);
    let there = conversations_contract::Address::of(there);
    let path = conversations_contract::link::path(&there, None);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let there = ducklink::mint("example#0a1b2c3d", conversations_contract::PROGRAM, &path);
    assert_eq!(Some(link), there.as_ref());
}
