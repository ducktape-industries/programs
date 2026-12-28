//! An account's days: what a year of activity's hours adds up to on the reader's midnights, and
//! the one square that moves. Today is Monday 21 September 2026.
use super::*;

const DAY: u64 = 86_400_000;
const HOUR: u64 = 3_600_000;

fn acted(time: u64) -> Block {
    Block {
        height: time / 1_000,
        id: [0; 32],
        parent: [0; 32],
        time,
        epoch: 0,
        proposer: None,
        txs: vec![tx(1, ADA, "chat", Vec::new())],
    }
}

fn page(times: Vec<u64>) -> (TestAppContext, impl Fn(&mut TestAppContext, &[u64])) {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let blocks: Vec<Block> = times.into_iter().map(acted).collect();
    let blocks = Rc::new(RefCell::new(blocks));
    let held = blocks.clone();
    index(&cx, move || held.borrow().clone());
    let activity = cx.host().stand::<Activity>();
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send("account/3".into());
    cx.run_until_parked();
    let write = move |cx: &mut TestAppContext, times: &[u64]| {
        let landed = times.iter().copied().map(acted);
        blocks.borrow_mut().extend(landed);
        activity.moved();
        cx.run_until_parked();
    };
    (cx, write)
}

fn today(cx: &TestAppContext) -> Option<String> {
    let label = &cx.interactivity("explorer-today").aria.label;
    label.as_ref().map(ToString::to_string)
}

#[test]
fn todays_square_pops_when_its_depth_changes_and_at_no_other_frame() {
    let yesterday = (0..6).map(|n| T0 - DAY + n * 1_000);
    let (mut cx, write) = page(yesterday.collect());
    assert_eq!(today(&cx).as_deref(), Some("0"));
    assert!(cx.has_text("6 this year"), "{:?}", cx.texts());
    assert!(cx.find("today-1").is_none(), "nothing pops as it opens");
    write(&mut cx, &[T0]);
    assert_eq!(today(&cx).as_deref(), Some("1"));
    assert!(cx.has_text("transaction") && cx.has_text("7 this year"));
    for id in ["today-1", "today-ring-1"] {
        let motion = cx.interactivity(id).motion.as_ref().expect("it plays");
        assert!(motion.enter.is_some() && motion.repeat.is_none(), "{id}");
    }
    write(&mut cx, &[T0 + 1_000]);
    assert_eq!(today(&cx).as_deref(), Some("2"));
    assert!(cx.find("today-1").is_some() && cx.find("today-2").is_none());
    write(&mut cx, &[T0 + 2_000]);
    assert!(cx.find("today-2").is_some() && cx.find("today-1").is_none());
}

#[test]
fn a_day_begins_at_the_readers_midnight_and_last_years_are_not_this_years() {
    let midnight = T0 / DAY * DAY;
    let new_year = 1_767_225_600_000;
    let (mut cx, _) = page(vec![new_year - 1, new_year, midnight - HOUR, midnight]);
    assert_eq!(today(&cx).as_deref(), Some("1"));
    assert!(cx.has_text("3 this year"), "{:?}", cx.texts());
    cx.simulate_offset(120);
    cx.run_until_parked();
    assert_eq!(today(&cx).as_deref(), Some("2"));
    assert!(cx.has_text("4 this year"), "{:?}", cx.texts());
}

fn limits(cx: &TestAppContext) -> Vec<u64> {
    let asked = cx.host().requests::<Query<Activity>>().into_iter();
    let limits = asked.filter_map(|query| match query {
        activity::Query::Days { page, .. } => page.limit,
        _ => None,
    });
    limits.collect()
}

#[test]
fn an_accounts_page_reads_a_year_once_and_then_only_the_newest_days() {
    let (mut cx, write) = page(vec![T0 - DAY]);
    assert_eq!(limits(&cx), [372, 2]);
    write(&mut cx, &[T0]);
    assert_eq!(
        today(&cx).as_deref(),
        Some("1"),
        "the standing question heard it"
    );
    assert_eq!(limits(&cx), [372, 2], "the year is not read again");
}

#[test]
fn days_the_page_never_heard_of_are_read_with_the_year() {
    let (mut cx, write) = page(vec![T0 - 3 * DAY]);
    assert!(cx.has_text("1 this year"), "{:?}", cx.texts());
    write(&mut cx, &[T0 - 3 * DAY + HOUR, T0 - 2 * DAY, T0 - DAY, T0]);
    assert!(cx.has_text("5 this year"), "{:?}", cx.texts());
    assert_eq!(limits(&cx), [372, 2, 372]);
    write(&mut cx, &[T0 + 1_000]);
    assert!(cx.has_text("6 this year"), "{:?}", cx.texts());
    assert_eq!(limits(&cx), [372, 2, 372]);
}

#[test]
fn an_account_that_never_acted_draws_no_squares() {
    let (cx, _) = page(Vec::new());
    assert!(cx.find("explorer-days").is_none());
    assert!(cx.has_text("No activity recorded."), "{:?}", cx.texts());
}

#[test]
fn a_year_that_could_not_be_read_is_asked_again_with_the_rest_of_the_page() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    cx.host()
        .refuse::<Query<Activity>>("unavailable", "the node is starting");
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send("account/3".into());
    cx.run_until_parked();
    assert!(cx.find("explorer-days").is_none());
    index(&cx, || vec![acted(T0)]);
    cx.simulate_click("explorer-retry");
    cx.run_until_parked();
    assert_eq!(today(&cx).as_deref(), Some("1"));
}

#[test]
fn the_rows_wait_for_the_year_so_its_squares_push_nothing_down() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        node(&mut cx, Rc::new(RefCell::new(12)));
        let is_the_year = |query: &activity::Query| matches!(query, activity::Query::Days { page, .. } if page.limit() > 2);
        index_holding(&cx, || vec![acted(T0)], is_the_year);
        let routes = cx.host().stream::<HostRoute>();
        cx.open::<Explorer>();
        cx.run_until_parked();
        if touch {
            super::phone::phone(&mut cx);
        }
        routes.send("account/3".into());
        cx.run_until_parked();
        assert!(cx.find("explorer-activity-loading").is_some());
        index(&cx, || vec![acted(T0)]);
        cx.host().answer_held::<Query<Activity>>();
        cx.run_until_parked();
        assert_eq!(today(&cx).as_deref(), Some("1"), "touch {touch}");
        assert!(cx.find("explorer-activity-loading").is_none());
    }
}
