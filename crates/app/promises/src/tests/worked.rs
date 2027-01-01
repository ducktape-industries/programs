//! The work a broken promise opens: one task for the first who acts, which nobody finishes before the
//! promise is back, which goes on to the next where its holder stops, and which a promise that
//! stands in its place takes over.
use super::*;

/// Di, an agent of the owner's that no promise names.
fn di(world: &World) -> AccountNumber {
    let create = identity::Op::CreateAgent { name: "Di".into() };
    let chain = &world.chain;
    made(chain.submit(signed(OWNER), identity::PROGRAM, &create))
}

fn broken() -> (World, PromiseId) {
    let world = world();
    let promise = world.agreed(sent_within(20));
    world.orders(1..3, false);
    (world, promise)
}

#[test]
fn a_broken_promise_opens_one_task_that_stays_until_it_is_back() {
    let (world, promise) = broken();
    assert_eq!(world.stands(promise), Stands::Broken);
    let task = world.works(promise);
    assert_eq!(task.owner, Some(world.ada));
    assert_eq!(task.requester, None);
    assert_eq!(task.title, "A paid order is sent within 20 minutes");
    let broke = world.card(promise).broken.unwrap();
    assert_eq!((broke.n, broke.task), (1, Some(task.id)));
    assert_eq!(world.stands_as(&["1", "break", "1"]), Some(Stage::UnderWay));

    let early = world.finishes(task.id, Status::Done).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE);
    world.orders(3..4, false);
    world.orders(4..5, true);
    assert_eq!(world.works(promise).id, task.id, "one break, one task");
    assert_eq!(world.stands(promise), Stands::Broken, "one of two");
    world.orders(5..6, true);
    assert_eq!(world.stands(promise), Stands::Kept);
    let back = world.ends_with(&["1", "break", "1"]);
    assert!(matches!(back, Some(WaitEnd::Came { .. })), "{back:?}");
    let still = world.task(task.id);
    assert!(!still.status.is_finished(), "its holder finishes it");
    world.finishes(task.id, Status::Done).unwrap();
    assert_eq!(world.promise(promise).task, None);
}

#[test]
fn one_that_breaks_again_before_its_task_is_finished_goes_on_in_it() {
    let (world, promise) = broken();
    let task = world.works(promise).id;
    world.orders(3..5, true);
    assert_eq!(world.stands(promise), Stands::Kept);
    world.orders(5..7, false);
    assert_eq!(world.stands(promise), Stands::Broken);
    let broke = world.card(promise).broken.unwrap();
    assert_eq!((broke.n, broke.task), (2, Some(task)));
    let early = world.finishes(task, Status::Cancelled).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE, "the second break holds it");
    world.passes(14);
    assert_eq!(world.task(task).owner, Some(world.ada));
    world.passes(1);
    assert_eq!(world.task(task).owner, Some(world.bo));
}

const FROM_THE_THIRD_ON: &str = "From the third time on, ask first what the breaks have in common.";

fn brief(world: &World, task: TaskId) -> String {
    let asked = task_contract::Query::Brief { task };
    let Ok(task_contract::Reply::Brief(Some(brief))) =
        world.chain.query(task_contract::PROGRAM, &asked)
    else {
        panic!("a task for a break has a brief");
    };
    brief.text
}

#[test]
fn a_new_task_links_the_earlier_work_and_asks_about_a_shared_cause_from_the_third_break() {
    let (world, promise) = broken();
    let first = world.works(promise).id;
    let text = brief(&world, first);
    assert!(text.contains("It broke."));
    assert!(!text.contains("Earlier work"));
    assert!(!text.contains("in common?"));
    assert!(text.contains(FROM_THE_THIRD_ON));
    world.orders(3..5, true);
    world.finishes(first, Status::Done).unwrap();
    world.orders(5..7, false);
    let second = world.works(promise).id;
    let text = brief(&world, second);
    let first_link = format!("/@{}/{first})", task_contract::PROGRAM);
    assert!(text.contains("for the 2nd time"));
    assert!(text.contains(&first_link));
    assert!(!text.contains("in common?"));
    world.orders(7..9, true);
    world.finishes(second, Status::Done).unwrap();
    world.orders(9..11, false);
    let text = brief(&world, world.works(promise).id);
    let second_link = format!("/@{}/{second})", task_contract::PROGRAM);
    let (_, older) = text.split_once(&second_link).unwrap();
    assert!(older.contains(&first_link));
    assert!(text.contains("for the 3rd time"));
    assert!(text.contains("What do these breaks have in common?"));
    assert!(text.contains("open a separate task"));
    assert!(text.contains("Ask this again each time it breaks while this task is open."));
}

/// A promise kept one time in one that broke 55 times: 33 in a task that is done, 22 in the open one.
fn broke_55_times(world: &World) -> (PromiseId, TaskId, TaskId) {
    use crate::state::{BREAKS, TASK_AT};

    let mut terms = world.terms(sent_within(20));
    terms.share = Share { kept: 1, of: 1 };
    let promise = world.proposes(terms, None);
    world.agrees(promise);
    world.orders(1..2, false);
    let first = world.works(promise).id;
    world.orders(2..3, true);
    world.finishes(first, Status::Done).unwrap();
    world.orders(3..4, false);
    let second = world.works(promise).id;
    world.orders(4..5, true);
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    for n in (2..=55).rev() {
        let key = (promise, if n <= 33 { 1 } else { 2 });
        let mut broke = BREAKS.get(&ctx, &key).unwrap().unwrap();
        let task = TASK_AT.get(&ctx, &key).unwrap().unwrap();
        broke.n = n;
        BREAKS.put(&ctx, &(promise, n), &broke);
        TASK_AT.put(&ctx, &(promise, n), &task);
    }
    let mut row = PROMISES.get(&ctx, &promise).unwrap().unwrap();
    row.breaks = 55;
    PROMISES.put(&ctx, &promise, &row);
    drop(ctx);
    (promise, first, second)
}

fn board(world: &mut World) -> &'static str {
    let board = "acme/board";
    world.chain.seat::<other_messaging::Board>(board);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: board.into(),
    };
    world
        .chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    world.chain.give_role(messaging_trait::NAME, board);
    board
}

#[test]
fn a_break_in_an_open_task_tells_its_holder_once_and_everyone_plainly_which_time_it_is() {
    let mut world = world();
    let (promise, first, second) = broke_55_times(&world);
    let board = board(&mut world);
    world.orders(5..6, false);
    assert_eq!(world.works(promise).id, second);
    let posts = other_messaging::posts(&world.chain, board);
    let mut told = posts.iter().filter_map(|post| {
        let messaging_trait::Said::Notice {
            notice,
            text: Some(text),
            ..
        } = &post.said
        else {
            return None;
        };
        let here = &post.at.resource;
        let is_the_holders = here.program == task_contract::PROGRAM
            && here.id == second.to_string()
            && text.starts_with(&format!("<@{}> ", world.ada));
        is_the_holders.then_some((&notice.detail, text))
    });
    let (public, text) = told.next().expect("the holder hears it in the task");
    assert_eq!(told.next(), None, "one break wakes them once");
    assert_eq!(
        public,
        "A paid order is sent within 20 minutes: broken for the 56th time, only 0 of the last 1 were kept, and 1 of 1 have to be"
    );
    assert!(text.contains(public.as_str()));
    assert!(text.contains("/break/56"));
    let asked = brief(&world, second);
    assert!(asked.contains(&format!("/@{}/{first})", task_contract::PROGRAM)));
    assert!(asked.contains(FROM_THE_THIRD_ON));
}

#[test]
fn a_new_task_after_many_breaks_in_each_of_two_tasks_links_each_once() {
    let world = world();
    let (promise, first, second) = broke_55_times(&world);
    world.finishes(second, Status::Done).unwrap();
    world.orders(5..6, false);
    let text = brief(&world, world.works(promise).id);
    assert!(text.contains("for the 56th time"));
    assert!(text.contains("[break 55](duck://"));
    assert!(text.contains("[break 33](duck://"));
    for task in [first, second] {
        let link = format!("/@{}/{task})", task_contract::PROGRAM);
        assert_eq!(text.matches(&link).count(), 1, "{text}");
    }
}

#[test]
fn it_goes_to_the_next_who_acts_as_its_holder_stops_or_their_manager_does() {
    let (world, promise) = broken();
    let maker = 2;
    let holder = || world.works(promise).owner;
    world.identity(MAKER, &identity::Op::Suspend { account: world.ada });
    assert_eq!(holder(), Some(world.bo));
    world.identity(MAKER, &identity::Op::Resume { account: world.ada });
    assert_eq!(holder(), Some(world.bo), "it stays with who has it");
    world.the_network_suspends(maker);
    assert_eq!(holder(), Some(world.cy), "Bo stopped with who managed them");
}

#[test]
fn somebody_not_named_who_took_it_is_heard_of_as_they_stop() {
    let (world, promise) = broken();
    let di = di(&world);
    let task = world.works(promise).id;
    let owner = Some(di);
    world
        .acts_on_a_task(&Tasks::Assign { task, owner })
        .unwrap();
    world.identity(OWNER, &identity::Op::Revoke { account: di });
    assert_eq!(world.works(promise).owner, Some(world.ada));
}

#[test]
fn a_taker_who_came_to_another_manager_is_heard_of_as_that_one_stops() {
    let (world, promise) = broken();
    let di = di(&world);
    let task = world.works(promise).id;
    let hand_over = identity::Op::SetManager {
        account: world.ada,
        manager: di,
    };
    world.identity(MAKER, &hand_over);
    assert_eq!(world.works(promise).owner, Some(world.ada));
    world.the_network_suspends(di);
    assert_eq!(world.works(promise).owner, Some(world.bo));
    assert_eq!(world.works(promise).id, task);
}

#[test]
fn one_that_somebody_puts_down_stays_open_without_a_holder_and_is_done_once_it_is_back() {
    let (world, promise) = broken();
    let task = world.works(promise).id;
    let owner = None;
    world
        .acts_on_a_task(&Tasks::Assign { task, owner })
        .unwrap();
    assert_eq!(world.works(promise).owner, None);
    world.orders(3..5, true);
    assert_eq!(world.task(task).status, Status::Done);
    assert_eq!(world.promise(promise).task, None);
}

#[test]
fn one_agreed_to_in_place_of_a_broken_one_ends_it_and_goes_on_with_its_task_where_it_broke_too() {
    let (world, before) = broken();
    let task = world.works(before).id;
    let within_ten = world.terms(sent_within(10));
    let after = world.proposes(within_ten, Some(before));
    world.orders(3..5, false);
    world.agrees(after);
    let ended = world.promise(before).ended.unwrap();
    assert_eq!(ended.replaced_by, Some(after));
    assert_eq!(world.stands(after), Stands::Broken);
    assert_eq!(world.works(after).id, task);
    let early = world.finishes(task, Status::Done).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE);
}

#[test]
fn one_agreed_to_in_place_of_a_broken_one_lets_its_task_go_where_it_holds() {
    let (world, before) = broken();
    let task = world.works(before).id;
    let within_forty = world.terms(sent_within(40));
    let after = world.proposes(within_forty, Some(before));
    world.agrees(after);
    assert_eq!(world.stands(after), Stands::Kept);
    assert_eq!(world.promise(after).task, None);
    world.finishes(task, Status::Done).unwrap();
}

#[test]
fn one_whose_task_was_just_finished_opens_another() {
    let (world, before) = broken();
    let task = world.works(before).id;
    let within_ten = world.terms(sent_within(10));
    let after = world.proposes(within_ten, Some(before));
    for n in ["3", "4"] {
        world.order(n, "paid");
    }
    world.passes(15);
    for n in ["3", "4"] {
        world.order(n, "sent");
    }
    assert_eq!(world.stands(before), Stands::Kept);
    let done = Tasks::SetStatus {
        task,
        status: Status::Done,
    };
    let finished = world
        .chain
        .submit(signed(MAKER), task_contract::PROGRAM, &done);
    finished.unwrap();
    world.agrees(after);
    assert_eq!(world.stands(after), Stands::Broken);
    let another = world.works(after);
    assert_ne!(another.id, task);
    assert!(!another.status.is_finished());
}

#[test]
fn a_case_that_is_only_timed_or_only_proposed_is_nobodys_work_whoever_asks() {
    let world = world();
    let timed = world.agreed(sent_within(20));
    let proposed = world.proposes(world.terms(sent_within(20)), None);
    let answered = Measure::Done {
        at: format!("@{SHOP}/order/*"),
        begins: words(&["paid"]),
        seconds: 60 * 60,
    };
    let to_be_done = world.proposes(world.terms(answered.clone()), None);
    world.order("1", "paid");
    for promise in [timed, proposed, to_be_done] {
        let case = ducklink::path(SHOP, &["order", "1"]);
        world.submit(MAKER, &Op::Tend { promise, case }).unwrap();
        world.passes(0);
        let waiting = world.waiting(promise);
        assert!(waiting.iter().all(|case| case.task.is_none()), "{promise}");
    }
    assert_eq!(world.waiting(timed).len(), 1);
    for (measure, promise) in [(sent_within(20), proposed), (answered, to_be_done)] {
        let is_counted = !world.waiting(promise).is_empty();
        assert_eq!(is_counted, measure.counts_while_proposed(), "{promise}");
    }
    world.passes(21);
    assert_eq!(world.kept(timed), [false], "it was never sent");
}

#[test]
fn news_somebody_has_to_answer_becomes_a_task_that_has_to_be_done_in_time() {
    let world = world();
    let promise = world.agreed(Measure::Done {
        at: format!("@{SHOP}/question/*"),
        begins: words(&["asked"]),
        seconds: 60 * 60,
    });
    let task_of = |n: &str| {
        let mut cases = world.waiting(promise).into_iter();
        let case = cases.find(|case| case.address.ends_with(n));
        case.unwrap().task.expect("its task")
    };
    for (n, status) in [("1", Status::Done), ("2", Status::Cancelled)] {
        world.says(&["question", n], "asked");
        let task = task_of(n);
        assert_eq!(world.task(task).owner, Some(world.ada));
        world.finishes(task, status).unwrap();
    }
    assert_eq!(
        world.kept(promise),
        [true],
        "what was dropped is not counted"
    );
    world.says(&["question", "3"], "asked");
    world.passes(61);
    assert_eq!(world.kept(promise), [true, false]);
    world.finishes(task_of("3"), Status::Done).unwrap();
    let (_, kept, came) = world.counted(promise).pop().unwrap();
    assert!(!kept && matches!(came, Came::At(_)), "{came:?}");
}

#[test]
fn a_break_task_no_one_answers_goes_on_even_without_another_order() {
    let (world, promise) = broken();
    let task = world.works(promise).id;
    assert!(brief(&world, task).contains("Reply in this task"));
    world.passes(14);
    assert_eq!(world.task(task).owner, Some(world.ada));
    world.passes(1);
    assert_eq!(world.task(task).owner, Some(world.bo));
    world.passes(15);
    assert_eq!(world.task(task).owner, Some(world.cy));
    world.passes(60);
    assert_eq!(world.task(task).owner, Some(world.cy));
    assert_eq!(world.works(promise).id, task);
}

#[test]
fn a_task_reply_by_the_person_asked_keeps_the_work() {
    let mut world = world();
    let board = board(&mut world);
    let terms = Terms {
        takers: vec![world.owner, world.ada],
        ..world.terms(sent_within(20))
    };
    let promise = world.proposes(terms, None);
    world.agrees(promise);
    world.orders(1..3, false);
    let task = world.works(promise).id;
    let resource =
        messaging_trait::Resource::new(task_contract::PROGRAM, "task", &task.to_string());
    let post = messaging_trait::Post {
        at: messaging_trait::Address::of(resource),
        message_id: "looking".into(),
        said: messaging_trait::Said::typed("I am checking."),
        author: None,
    };
    let op = ::program::within::Sealed::of::<messaging_trait::Op>(&messaging_trait::Op::Post(post));
    world.chain.submit(signed(OWNER), board, &op).unwrap();
    world.passes(30);
    assert_eq!(world.task(task).owner, Some(world.owner));
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    assert!(!crate::state::ASKED.has(&ctx, &promise));
}

#[test]
fn a_manual_assignment_is_not_a_new_turn_even_for_a_named_taker() {
    let (world, promise) = broken();
    let task = world.works(promise).id;
    let owner = Some(world.bo);
    world
        .acts_on_a_task(&Tasks::Assign { task, owner })
        .unwrap();
    world.passes(30);
    assert_eq!(world.task(task).owner, owner);
}

#[test]
fn an_old_booking_gives_the_new_holder_a_whole_turn_and_stops_once_back() {
    let (world, promise) = broken();
    world.passes(14);
    world.identity(MAKER, &identity::Op::Suspend { account: world.ada });
    world.passes(1);
    assert_eq!(world.works(promise).owner, Some(world.bo));
    world.orders(3..5, true);
    world.passes(30);
    assert_eq!(world.stands(promise), Stands::Kept);
    assert_eq!(world.works(promise).owner, Some(world.bo));
}
