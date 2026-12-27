use ::program::Work;
use abi::open::Open;
use programs::Programs;

use super::kept::{codes, done};
use super::network::served;
use super::*;
use crate::schema::tests::listed;
use crate::state::{CURRENT, EVERY_THREAD_SWEPT, OPEN_BY_AGENT, THREADS, TOPICS, newest_first};
use crate::threads::{ASKING_KEPT, MOVED};

pub(super) fn bind(world: &World, channel: &str) -> u64 {
    let room = chat::Op::CreateChannel {
        channel_id: channel.into(),
        name: channel.into(),
        post_policy: chat::PostPolicy::Open,
    };
    world
        .chain
        .submit(signed(ADA), chat::PROGRAM, &room)
        .unwrap();
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel {
            channel: channel.into(),
        },
    };
    abi::decode(&world.chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap()
}

fn close(world: &World, thread: u64) {
    let close = Op::Close { thread };
    world.chain.submit(signed(ADA), PROGRAM, &close).unwrap();
}

fn asked(world: &World, status: Option<SessionStatus>, request: PageRequest) -> Query {
    Query::Sessions {
        agent: world.agent,
        status,
        page: request,
    }
}

fn page(
    world: &World,
    status: Option<SessionStatus>,
    request: PageRequest,
) -> PageResponse<Session> {
    let asked = asked(world, status, request);
    let Reply::Sessions(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("sessions answer as a page")
    };
    page
}

fn pages(world: &World, status: Option<SessionStatus>, limit: Option<u64>) -> Vec<Vec<u64>> {
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let read = page(world, status, PageRequest { after, limit });
        pages.push(read.items.iter().map(|session| session.row.id).collect());
        match read.next {
            Some(next) => after = Some(next),
            None => return pages,
        }
    }
}

fn row(world: &World, thread: u64) -> ThreadRow {
    let Reply::Thread(row) = world
        .chain
        .query(PROGRAM, &Query::Thread { thread })
        .unwrap()
    else {
        panic!("a thread answers as one")
    };
    row.expect("the thread is there")
}

fn from_before_the_index(chain: &MockChain, agent: AccountNumber, threads: &[u64]) {
    let host = chain.host(PROGRAM);
    let mut host = host.borrow_mut();
    for thread in threads {
        host.state
            .remove(&OPEN_BY_AGENT.pairs().key(&(agent, newest_first(*thread))));
    }
    host.state.retain(|key, _| !key.starts_with(b"open-count/"));
    host.state.remove(&EVERY_THREAD_SWEPT.key());
    host.state.remove(&ASKING_KEPT.key());
}

fn miscounted(chain: &MockChain, thread: u64, open_calls: u32) {
    let host = chain.host(PROGRAM);
    let mut host = host.borrow_mut();
    let key = THREADS.key(&thread);
    let mut row: ThreadRow = abi::decode(&host.state[&key]).unwrap();
    row.open_calls = open_calls;
    host.state.insert(key, abi::encode(&row));
}

#[test]
fn a_page_holds_only_conversations_of_its_status_however_many_newer_ones_it_passes() {
    let world = world();
    let running = world.opened("m1", "hello", Some(WINDOW));
    new_thread_retiring_the_current_one(&world);
    let canonical = world.threads()[0].id;
    assert_ne!(
        canonical, running,
        "a new conversation took the canonical place"
    );
    assert_ne!(
        row(&world, running).asking,
        Asking::Idle,
        "the one it superseded still asks"
    );
    assert!(!row(&world, running).closed);
    let open = bind(&world, "a");
    let closed: Vec<u64> = ["b", "c", "d"]
        .into_iter()
        .map(|room| bind(&world, room))
        .collect();
    for thread in &closed {
        close(&world, *thread);
    }
    let newest = bind(&world, "e");
    let [b, c, d] = closed[..] else {
        panic!("three closed conversations")
    };
    let live = Some(SessionStatus::Live);
    assert_eq!(
        pages(&world, live, Some(2)),
        [vec![newest, open], vec![canonical, running]]
    );
    assert_eq!(
        pages(&world, None, None),
        [vec![newest, open, canonical, running]],
        "live unless asked otherwise, in one page of at most twenty"
    );
    let closed = Some(SessionStatus::Closed);
    assert_eq!(pages(&world, closed, Some(2)), [vec![d, c], vec![b]]);
    assert_eq!(
        pages(&world, Some(SessionStatus::All), Some(3)),
        [vec![newest, d, c], vec![b, open, canonical], vec![running]]
    );
    assert_eq!(
        pages(&world, Some(SessionStatus::Running), Some(1)),
        [vec![running]]
    );
    assert_eq!(
        pages(&world, Some(SessionStatus::Idle), Some(2)),
        [vec![newest, open], vec![canonical]]
    );
    assert_eq!(
        pages(&world, Some(SessionStatus::Stuck), Some(1)),
        [Vec::<u64>::new()]
    );
    let first = page(&world, live, PageRequest::first(1));
    let crossed = asked(&world, closed, PageRequest::resume(first.next, 1));
    let refused: Result<Reply, _> = world.chain.query(PROGRAM, &crossed);
    assert!(
        refused.is_err(),
        "a live page's cursor reads no closed list"
    );
    let running_page = page(&world, Some(SessionStatus::Running), PageRequest::first(1));
    let [session] = &running_page.items[..] else {
        panic!("{running_page:?}")
    };
    let model = session.kept.as_ref().map(|kept| kept.model.as_str());
    assert_eq!(
        model,
        Some(MODEL),
        "each session carries the model it keeps"
    );
}

#[test]
fn conversations_open_before_the_index_are_listed_once_new_harness_code_first_runs() {
    let mut world = world();
    world.chain.seat::<Programs>(programs::PROGRAM);
    listed(&world.chain, &codes(b"1"));
    served(&world.chain);
    let world = world;
    let chain = &world.chain;
    let canonical = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    done(chain);
    let side = bind(&world, "side");
    from_before_the_index(chain, world.agent, &[canonical, side]);
    assert_eq!(pages(&world, None, None), [Vec::<u64>::new()]);
    chain.at(4, 0);
    listed(chain, &codes(b"2"));
    world.mention("m2", "still there?");
    assert_eq!(pages(&world, None, None), [vec![side, canonical]]);
}

#[test]
fn new_harness_code_reads_every_conversation_once_and_then_only_the_open_ones() {
    let mut world = world();
    world.chain.seat::<Programs>(programs::PROGRAM);
    listed(&world.chain, &codes(b"1"));
    served(&world.chain);
    let world = world;
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    done(chain);
    let side = bind(&world, "side");
    close(&world, side);
    miscounted(chain, side, 2);
    chain.at(4, 0);
    listed(chain, &codes(b"2"));
    world.mention("m2", "still there?");
    assert_eq!(
        row(&world, side).open_calls,
        2,
        "once every conversation was read, new code reads no closed one"
    );
    chain.at(5, 0);
    done(chain);
    from_before_the_index(chain, world.agent, &[]);
    listed(chain, &codes(b"3"));
    world.mention("m3", "and now?");
    assert_eq!(
        row(&world, side).open_calls,
        0,
        "new code on a network not yet read whole reads every conversation"
    );
}

#[test]
fn what_an_update_cut_off_is_woken_a_page_a_block_until_none_is_left() {
    let mut world = world();
    world.chain.seat::<Programs>(programs::PROGRAM);
    listed(&world.chain, &codes(b"1"));
    served(&world.chain);
    let world = world;
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    done(chain);
    let mut threads = Vec::new();
    for n in 0..store::LISTED + 5 {
        let room = format!("r{n}");
        threads.push(bind(&world, &room));
        let text = format!("<@{}> go", world.agent);
        world.post(ADA, &room, &format!("in-{room}"), &text);
    }
    let made = |thread: u64| {
        let host = chain.host(PROGRAM);
        let ctx = host.exec(chain.env(PROGRAM));
        let asked = crate::resume::asked_at(&ctx, thread).unwrap();
        asked.map(|(made, _)| made)
    };
    assert!(threads.iter().all(|thread| made(*thread) == Some(3)));
    let picking_up = || {
        let host = chain.host(PROGRAM);
        let key = crate::cut_off::PICKING_UP.key();
        host.borrow().state.contains_key(&key)
    };
    chain.at(4, 0);
    listed(chain, &codes(b"2"));
    world.mention("m2", "still there?");
    assert!(picking_up(), "more were under way than one page holds");
    for height in 5..10 {
        chain.at(height, 0);
    }
    let again: Vec<Option<u64>> = threads.iter().map(|thread| made(*thread)).collect();
    assert!(again.iter().all(|made| *made > Some(4)), "{again:?}");
    assert!(!picking_up(), "and it ends once every one is");
}

fn rows(world: &World, of: SessionsOf, request: PageRequest) -> PageResponse<SessionRow> {
    let asked = Query::SessionRows { of, page: request };
    let Reply::SessionRows(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("session rows answer as a page")
    };
    page
}

#[test]
fn session_rows_answer_a_list_as_sessions_do_with_what_is_bound_and_failing() {
    let world = world();
    let unbound = world.opened("m1", "hello", Some(WINDOW));
    let (failing, closed) = (bind(&world, "a"), bind(&world, "b"));
    close(&world, closed);
    let error = FinalError {
        thread: failing,
        text: "overloaded".into(),
        frame: 1,
        height: 2,
        time: 0,
        since: 1,
        count: 2,
    };
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    crate::state::FINAL_ERRORS.put(&ctx, &(world.agent, failing), &error);
    let live = SessionsOf::Listed {
        agent: world.agent,
        status: SessionStatus::Live,
    };
    let first = rows(&world, live.clone(), PageRequest::first(1));
    let sessions = page(&world, Some(SessionStatus::Live), PageRequest::every()).items;
    let expected = |session: &Session| SessionRow {
        session: session.clone(),
        bound: session.row.id != unbound,
        error: (session.row.id == failing).then(|| error.clone()),
    };
    assert_eq!(first.items, [expected(&sessions[0])]);
    let rest = rows(&world, live, PageRequest::resume(first.next, 5));
    assert_eq!(rest.items, [expected(&sessions[1])]);

    let named = SessionsOf::Named {
        conversations: vec![closed, 9_999, unbound],
    };
    let named = rows(&world, named, PageRequest::every()).items;
    let read: Vec<(u64, bool)> = (named.iter())
        .map(|named| (named.session.row.id, named.bound))
        .collect();
    assert_eq!(
        read,
        [(closed, false), (unbound, false)],
        "in the order named, a closed one bound nowhere, one that is not there left out"
    );
}

fn numbers(world: &World, status: SessionStatus, request: PageRequest) -> PageRows<u64> {
    let asked = Query::SessionNumbers {
        agent: world.agent,
        status,
        page: request,
    };
    let Reply::SessionNumbers(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("session numbers answer as a page")
    };
    page
}

fn conversing(world: &World) -> Conversing {
    let asked = Query::Conversing { agent: world.agent };
    let Reply::Conversing(now) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("what an agent's conversations are doing answers as one")
    };
    now
}

fn conversations_opened(world: &World) -> u64 {
    let asked = Query::ConversationsOpened { agent: world.agent };
    let Reply::ConversationsOpened(opened) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("conversations opened answer as a count")
    };
    opened
}

#[test]
fn the_numbers_of_a_status_are_the_sessions_it_pages_and_what_they_do_is_counted_apart() {
    let world = world();
    let nothing = Conversing {
        open: 0,
        asking: Vec::new(),
        newest: None,
        last_time: None,
    };
    assert_eq!(conversing(&world), nothing);
    assert_eq!(conversations_opened(&world), 0);
    let asking = world.opened("m1", "hello", Some(WINDOW));
    let (idle, closed) = (bind(&world, "a"), bind(&world, "b"));
    close(&world, closed);
    let all = [
        SessionStatus::Live,
        SessionStatus::Running,
        SessionStatus::Stuck,
        SessionStatus::Idle,
        SessionStatus::Closed,
        SessionStatus::All,
    ];
    for status in all {
        let mut after = None;
        loop {
            let request = PageRequest::resume(after, 2);
            let sessions = page(&world, Some(status), request.clone());
            let listed: Vec<u64> = sessions.items.iter().map(|each| each.row.id).collect();
            let read = numbers(&world, status, request);
            assert_eq!((read.items, &read.next), (listed, &sessions.next));
            after = sessions.next;
            if after.is_none() {
                break;
            }
        }
    }
    let now = conversing(&world);
    let last_time = [asking, idle, closed]
        .into_iter()
        .map(|thread| row(&world, thread).last_time);
    assert_eq!(
        now,
        Conversing {
            open: 2,
            asking: vec![asking],
            newest: Some(closed),
            last_time: last_time.max().and_then(crate::moved_at),
        }
    );
    assert_eq!(conversations_opened(&world), 3);
    let host = world.chain.host(PROGRAM);
    let kept = crate::state::OPENED.key(&world.agent);
    host.borrow_mut().state.remove(&kept);
    assert_eq!(
        conversations_opened(&world),
        3,
        "those opened before the count was kept"
    );
    bind(&world, "c");
    assert_eq!(conversations_opened(&world), 4, "and one opened after them");
    let before = conversing(&world);
    let written_as_it_moved = [&b"asking-kept"[..], b"moved-by-agent/", b"open-count/"];
    host.borrow_mut()
        .state
        .retain(|key, _| !written_as_it_moved.iter().any(|at| key.starts_with(at)));
    assert_eq!(
        conversing(&world),
        before,
        "an agent's conversations from before any of it was kept answer the same"
    );
}

fn now(world: &World) -> AgentNow {
    let asked = Query::AgentNow { agent: world.agent };
    let Reply::AgentNow(now) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("what an agent does now answers as one")
    };
    now.read()
        .expect("it reads by the contract it is written by")
}

fn setups(world: &World) -> Vec<ListedSetup> {
    let asked = Query::Setups {
        page: PageRequest::every(),
    };
    let Reply::Setups(setups) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("every agent's setup answers as a page")
    };
    setups.items.iter().filter_map(Open::read).collect()
}

fn rows_the_setups_read(world: &World) -> u64 {
    let host = world.chain.host(PROGRAM);
    host.borrow_mut().work = Work::default();
    setups(world);
    host.borrow().work.gets
}

fn card(world: &World) -> Option<AgentSetup> {
    let asked = Query::Card { agent: world.agent };
    let Reply::Agent(card) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("an agent's setup answers as one")
    };
    card
}

#[test]
fn a_turn_moves_what_its_agent_does_now_in_one_answer_and_no_agents_setup() {
    let world = world();
    let at_first = now(&world);
    let nothing = AgentNow {
        last_time: None,
        newest: None,
        asking: Vec::new(),
        under_way: at_first.under_way.clone(),
    };
    assert_eq!((&at_first, at_first.under_way.count), (&nothing, 0));

    let asking = world.opened("m1", "hello", Some(WINDOW));
    let closed = bind(&world, "a");
    close(&world, closed);
    let newest = bind(&world, "b");
    let topic = "Answering in b".to_owned();
    let run = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    TOPICS.put(&run, &newest, &topic);
    drop(run);
    let spoken = |thread: u64, topic: Option<String>| Spoken {
        thread: row(&world, thread),
        topic,
    };
    let doing = AgentNow {
        last_time: conversing(&world).last_time,
        newest: Some(spoken(newest, Some(topic))),
        asking: vec![spoken(asking, None)],
        ..nothing
    };
    assert_eq!(now(&world), doing);

    let standing = setups(&world);
    let listed = card(&world).map(ListedSetup::from);
    assert_eq!(standing, listed.into_iter().collect::<Vec<_>>());
    world.chain.at(9, 9);
    let said = json!([{ "type": "text", "text": "Hi." }]);
    model_says(&world.chain, said, "end_turn");
    let after = now(&world);
    assert!(after.asking.is_empty(), "{after:?}");
    assert!(after.last_time > doing.last_time, "{after:?}");
    assert_eq!(setups(&world), standing);

    let before = card(&world).and_then(|card| card.current);
    let fresh = Op::NewThread { agent: world.agent };
    world.chain.submit(signed(ADA), PROGRAM, &fresh).unwrap();
    let current = card(&world).and_then(|card| card.current);
    assert!(current.is_some());
    assert_ne!(current, before);
    assert_eq!(setups(&world), standing);
    let read = rows_the_setups_read(&world);
    let run = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    CURRENT.remove(&run, &world.agent);
    drop(run);
    assert_eq!(rows_the_setups_read(&world), read);
}

#[test]
fn an_agent_nobody_has_written_to_last_moved_at_no_time() {
    let world = world();
    let chain = &world.chain;
    let unsaid = bind(&world, "a");
    assert_eq!(row(&world, unsaid).last_time, 0);
    let moved = || (conversing(&world).last_time, now(&world).last_time);
    assert_eq!(moved(), (None, None));
    MOVED.put(
        &chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        &world.agent,
        &0,
    );
    assert_eq!(moved(), (None, None));
}

#[test]
fn an_upgrade_reads_once_when_each_agent_last_moved() {
    let world = world();
    let chain = &world.chain;
    let older = world.opened("m1", "hello", Some(WINDOW));
    let newest = bind(&world, "a");
    chain.at(9, 9);
    let said = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, said, "end_turn");
    let moved = row(&world, older).last_time;
    assert!(row(&world, newest).last_time < moved);
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    MOVED.remove(&run(), &world.agent);
    upgraded(chain);
    assert_eq!(conversing(&world).last_time, Some(moved));
}

pub(super) fn at_work(chain: &MockChain, page: PageRequest) -> PageRows<Open<WorkNow>> {
    let Reply::AtWork(page) = chain.query(PROGRAM, &Query::AtWork { page }).unwrap() else {
        panic!("who works now answers as a page")
    };
    page
}

pub(super) fn works(chain: &MockChain) -> Vec<WorkNow> {
    let rows = at_work(chain, PageRequest::every()).items;
    rows.iter().filter_map(Open::read).collect()
}

fn glance(chain: &MockChain) -> Option<store::glance::Glance> {
    let asked = Query::LinkGlances(store::glance::LinkGlances {
        paths: vec![Vec::new()],
        page: PageRequest::every(),
    });
    let Reply::LinkGlances(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("a glance is asked by its own query")
    };
    page.items[0].1.as_ref()?.read()
}

#[test]
fn who_works_now_is_each_open_conversation_whose_model_is_asked_with_what_names_its_work() {
    let world = world();
    let chain = &world.chain;
    let (_resting, bound) = (bind(&world, "a"), bind(&world, "b"));
    assert!(works(chain).is_empty(), "nobody was asked anything");
    assert_eq!(glance(chain), None);
    let unbound = world.opened("m1", "hello", Some(WINDOW));
    let ask = format!("<@{}> and here", world.agent);
    world.post_owing(ADA, "b", "m2", &ask);
    let topic = "Answering in b".to_owned();
    let run = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    TOPICS.put(&run, &bound, &topic);
    drop(run);
    let first_in = |room: &str| AskedIn {
        by: Principal::Account(world.ada),
        at: ::conversations::Address::of(chat::room(room)),
        seq: 1,
        thread: None,
    };
    let work = |conversation, place: Option<Place>, topic: Option<String>, room| WorkNow {
        conversation,
        agent: world.agent,
        place,
        topic,
        asked: Some(first_in(room)),
    };
    let in_b = Place::Channel {
        channel: "b".into(),
    };
    let both = [
        work(unbound, None, None, "general"),
        work(bound, Some(in_b), Some(topic), "b"),
    ];
    assert_eq!(works(chain), both, "newest first");
    let one_in_two_conversations = store::glance::Glance {
        words: "1 at work".into(),
        mark: store::glance::GlanceMark::Works,
        who: vec![world.agent],
    };
    assert_eq!(glance(chain), Some(one_in_two_conversations));

    let first = at_work(chain, PageRequest::first(1));
    let rest = at_work(chain, PageRequest::resume(first.next.clone(), 1));
    let read = [first.items, rest.items].concat();
    let read: Vec<WorkNow> = read.iter().filter_map(Open::read).collect();
    assert_eq!((read.as_slice(), rest.next), (&both[..], None));

    let host = chain.host(PROGRAM);
    let kept = ASKING_KEPT.key();
    host.borrow_mut().state.remove(&kept);
    assert_eq!(works(chain), both, "before which ask was kept as they move");

    close(&world, bound);
    assert_eq!(works(chain), both[..1]);
}

fn work_of(chain: &MockChain, conversations: &[u64], page: PageRequest) -> PageRows<Open<WorkNow>> {
    let asked = Query::WorkOf {
        conversations: conversations.to_vec(),
        page,
    };
    let Reply::WorkOf(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("what named conversations work on answers as a page")
    };
    page
}

fn topics(rows: &PageRows<Open<WorkNow>>) -> Vec<(u64, Option<String>)> {
    let rows = rows.items.iter().filter_map(Open::<WorkNow>::read);
    rows.map(|row| (row.conversation, row.topic)).collect()
}

#[test]
fn what_named_conversations_work_on_is_told_as_who_works_now_tells_it_and_moves_by_them_alone() {
    let world = world();
    let chain = &world.chain;
    let (resting, bound) = (bind(&world, "a"), bind(&world, "b"));
    let ask = format!("<@{}> and here", world.agent);
    world.post_owing(ADA, "b", "m1", &ask);
    let every = |named: &[u64]| work_of(chain, named, PageRequest::every());
    let told = every(&[bound]);
    assert_eq!(told, at_work(chain, PageRequest::every()));
    assert_eq!(
        works(chain)[0].asked.as_ref().map(|asked| asked.seq),
        Some(1)
    );

    let named = [bound, resting, u64::MAX];
    let both = [(bound, None), (resting, None)];
    assert_eq!(
        topics(&every(&named)),
        both,
        "in the order named, at rest too"
    );
    let first = work_of(chain, &named, PageRequest::first(1));
    let rest = work_of(chain, &named, PageRequest::resume(first.next.clone(), 2));
    let read = [topics(&first), topics(&rest)].concat();
    assert_eq!((read.as_slice(), rest.next), (&both[..], None));

    let ask = format!("<@{}> and this", world.agent);
    world.post_owing(ADA, "a", "m2", &ask);
    assert_eq!(works(chain).len(), 2);
    assert_eq!(
        every(&[bound]),
        told,
        "work begun elsewhere moves none of it"
    );

    close(&world, bound);
    assert_eq!(topics(&every(&named)), both[1..]);
}
