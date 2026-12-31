//! A person at the task view: a task written down for themselves or an agent found by name, from the
//! head or the app's own New menu, a refusal kept, and what they change of the opened one.
use ::task::Op;
use view::methods::{
    AnswerCreated, CreateAnswer, CreateAsk, Submit, Submitted, WatchCreateAsks, encode,
};
use view::testing::applied;

use super::unseen::holds_the_keys;
use super::*;

type Sends = Submit<::task::Task>;

const READER: u64 = 15;
const BUILDER: u64 = 30;

fn faces() -> Vec<identity_role::Known> {
    let user = |(number, name): (u64, &str)| {
        identity_role::Known::from(identity_role::Profile {
            number,
            name: name.into(),
            kind: identity_role::Kind::User,
        })
    };
    let builder = agent(BUILDER, "builder");
    PEOPLE.map(user).into_iter().chain([builder]).collect()
}

pub(super) fn seated(empty: bool) -> TestAppContext {
    let mut cx = hosted(empty);
    cx.host().handle::<Asked<identity_role::Contract>>(|query| {
        let found = identity_role::mock::found(&faces(), &query);
        Ok(found.unwrap_or(identity_role::Reply::Account(None)))
    });
    cx.open::<Tasks>();
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
        account: Some(READER),
        ..Session::default()
    });
    head_at(&mut cx, NOW);
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    cx
}

fn type_in(cx: &mut TestAppContext, id: &str, text: &str) {
    cx.simulate_input(id, text);
    cx.run_until_parked();
}

pub(super) fn open_the_people(cx: &mut TestAppContext, control: &str) {
    press(cx, control);
    cx.simulate_bounds(&format!("{control}-anchor"), (24., 120.), (420., 28.));
    cx.run_until_parked();
}

pub(super) fn takes_as(cx: &TestAppContext, task: u32) {
    cx.host()
        .handle::<Sends>(move |_| Ok(applied(encode(&task))));
}

pub(super) fn refuses(cx: &TestAppContext, why: &'static str) {
    cx.host().handle::<Sends>(move |_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("invalid", why),
        })
    });
}

fn says(cx: &TestAppContext, why: &str) -> bool {
    let texts = cx.texts();
    texts.iter().any(|text| text.to_lowercase().contains(why))
}

fn drafts(cx: &TestAppContext) -> bool {
    cx.find("task-new-page").is_some()
}

fn asked_to_make(cx: &mut TestAppContext, ask: u64, label: &str) {
    let label = label.to_owned();
    let asks = cx.host().stream::<WatchCreateAsks>();
    asks.send(CreateAsk { ask, label });
    cx.run_until_parked();
}

fn made(cx: &TestAppContext) -> Vec<CreateAnswer> {
    cx.host().requests::<AnswerCreated>()
}

#[test]
fn a_link_that_names_no_task_says_so_over_the_list_until_the_reader_goes_on() {
    for width in [1600., 390.] {
        for goes_on in ["task-1111", "tasks-new"] {
            let mut cx = seated(false);
            cx.simulate_resize(width, 900.);
            route(&mut cx, "1188");
            cx.simulate_link_to_nothing("nowhere");
            assert!(!shows_task(&cx), "not the task open before");
            press(&mut cx, goes_on);
            let is_said = cx.find(design::OPENS_NOTHING).is_some();
            assert!(!is_said, "{width} {goes_on}: {:?}", cx.texts());
        }
    }
}

#[test]
fn a_link_that_names_no_task_leaves_what_is_typed_of_a_new_one() {
    for width in [1600., 390.] {
        let mut cx = seated(false);
        cx.simulate_resize(width, 900.);
        takes_as(&cx, 1111);
        press(&mut cx, "tasks-new");
        type_in(&mut cx, "task-new-title", "Book the ferry");
        cx.simulate_link_to_nothing("nowhere");
        press(&mut cx, "task-new-create");
        let sent = cx.host().requests::<Sends>();
        let is_whole = |op: &Op| matches!(op, Op::Open { title, .. } if title == "Book the ferry");
        assert!(sent.iter().any(is_whole), "{width}: {sent:?}");
    }
}

#[test]
fn a_person_writes_a_task_down_for_an_agent_found_by_name_and_it_opens() {
    for empty in [false, true] {
        let mut cx = seated(empty);
        takes_as(&cx, 1111);
        press(&mut cx, "tasks-new");
        assert!(drafts(&cx), "{:?}", cx.texts());
        has(&cx, &["orthory"]);
        type_in(&mut cx, "task-new-title", " Book the ferry ");
        open_the_people(&mut cx, "task-new-owner");
        type_in(&mut cx, "task-new-owner-search", "buil");
        press(&mut cx, "task-new-owner-30");
        has(&cx, &["builder starts on it as soon as it is made."]);
        press(&mut cx, "task-new-create");
        let sent = cx.host().requests::<Sends>();
        let expected = Op::Open {
            title: "Book the ferry".into(),
            owner: Some(BUILDER),
            requester: Some(READER),
            now: String::new(),
            links: Vec::new(),
            brief: String::new(),
        };
        assert_eq!(sent, [expected]);
        assert!(!drafts(&cx));
        assert!(shows_task(&cx), "the task made opens in its place");
    }
}

#[test]
fn the_title_typed_stands_while_the_task_made_is_read() {
    let mut cx = seated(false);
    takes_as(&cx, 1111);
    press(&mut cx, "tasks-new");
    type_in(&mut cx, "task-new-title", " Book the ferry ");
    cx.host()
        .handle_or_hold::<Asked<::task::Task>>(|query| match query {
            Query::Task { .. } => None,
            query => Some(answer(query, false)),
        });
    press(&mut cx, "task-new-create");
    assert!(!drafts(&cx) & shows_task(&cx), "{:?}", cx.texts());
    has(&cx, &["Book the ferry"]);
}

const OWNER: &str = "task-new-owner";
const SEARCH: &str = "task-new-owner-search";

/// Identity knows Theo Duarte and the harbormaster too, and `is_cut` says that it found more than it
/// lists.
fn finds_by_name(cx: &TestAppContext, is_cut: bool) {
    cx.host()
        .handle::<Asked<identity_role::Contract>>(move |query| {
            let theo = identity_role::Known::from(identity_role::Profile {
                number: 40,
                name: "Theo Duarte".into(),
                kind: identity_role::Kind::User,
            });
            let met = [theo, agent(41, "the harbormaster")];
            let people: Vec<identity_role::Known> = faces().into_iter().chain(met).collect();
            let mut found = identity_role::mock::found(&people, &query);
            if let Some(identity_role::Reply::Listed(listed)) = &mut found {
                listed.accounts.next = is_cut.then(|| vec![1]);
            }
            Ok(found.unwrap_or(identity_role::Reply::Account(None)))
        });
}

fn picking(is_cut: bool) -> TestAppContext {
    let mut cx = seated(false);
    finds_by_name(&cx, is_cut);
    press(&mut cx, "tasks-new");
    open_the_people(&mut cx, OWNER);
    type_in(&mut cx, SEARCH, "the");
    has(&cx, &["Theo Duarte", "the harbormaster"]);
    cx.host().never::<Asked<identity_role::Contract>>();
    cx
}

fn answers_the_name(cx: &mut TestAppContext) {
    finds_by_name(cx, false);
    cx.host().answer_held::<Asked<identity_role::Contract>>();
    cx.run_until_parked();
}

#[test]
fn an_enter_picks_whom_the_letters_typed_find_and_never_whom_the_ones_before_did() {
    for is_cut in [false, true] {
        let mut cx = picking(is_cut);
        cx.simulate_input(SEARCH, "the h");
        cx.simulate_submit(SEARCH);
        cx.run_until_parked();
        lacks(&cx, &["Theo Duarte"]);
        let waits = cx.find(SEARCH).is_some();
        assert_eq!(waits, is_cut, "it waits where more may be found");
        answers_the_name(&mut cx);
        assert!(cx.find(SEARCH).is_none(), "{:?}", cx.texts());
        let given = "the harbormaster starts on it as soon as it is made.";
        has(&cx, &[given]);
    }
}

#[test]
fn a_letter_after_an_enter_takes_the_enter_back() {
    let mut cx = picking(true);
    cx.simulate_input(SEARCH, "the h");
    cx.simulate_submit(SEARCH);
    type_in(&mut cx, SEARCH, "the ha");
    answers_the_name(&mut cx);
    assert!(cx.find(SEARCH).is_some(), "{:?}", cx.texts());
    has(&cx, &["the harbormaster"]);
}

#[test]
fn a_refused_search_says_why_and_an_enter_picks_nobody_by_it() {
    let mut cx = picking(true);
    cx.simulate_input(SEARCH, "no");
    cx.simulate_submit(SEARCH);
    cx.host()
        .refuse::<Asked<identity_role::Contract>>("unavailable", "No node answers.");
    cx.host().answer_held::<Asked<identity_role::Contract>>();
    cx.run_until_parked();
    has(&cx, &["No node answers.", "No one yet"]);
    cx.simulate_submit(SEARCH);
    cx.run_until_parked();
    assert!(cx.find(SEARCH).is_some(), "{:?}", cx.texts());
    type_in(&mut cx, SEARCH, "the h");
    lacks(&cx, &["Nothing matches"]);
    finds_by_name(&cx, false);
    press(&mut cx, "task-new-owner-retry");
    lacks(&cx, &["No node answers."]);
    has(&cx, &["the harbormaster"]);
    assert!(
        cx.find(SEARCH).is_some(),
        "the Enter before it picks nobody"
    );
}

#[test]
fn a_name_no_one_has_is_said_once_it_is_known_and_stays_said() {
    let none = "Nothing matches";
    let mut cx = picking(true);
    type_in(&mut cx, SEARCH, "thez");
    lacks(&cx, &[none]);
    answers_the_name(&mut cx);
    has(&cx, &[none]);
    cx.host().never::<Asked<identity_role::Contract>>();
    type_in(&mut cx, SEARCH, "thezz");
    has(&cx, &[none]);
}

#[test]
fn a_press_on_the_title_while_the_people_are_open_puts_the_keys_in_it_and_leaves_them() {
    for is_touch in [false, true] {
        let mut cx = seated(false);
        cx.simulate_touch(is_touch);
        press(&mut cx, "tasks-new");
        open_the_people(&mut cx, OWNER);
        type_in(&mut cx, SEARCH, "the harbor is quiet tonight");
        cx.simulate_press("task-new-title");
        cx.run_until_parked();
        assert!(cx.find(SEARCH).is_none(), "{:?}", cx.texts());
        let keys = cx.focused().and_then(Node::key);
        assert_eq!(keys, Some("task-new-title"), "under a finger: {is_touch}");
    }
}

#[test]
fn a_task_with_no_title_is_not_sent() {
    let mut cx = seated(false);
    takes_as(&cx, 1111);
    press(&mut cx, "tasks-new");
    type_in(&mut cx, "task-new-title", "  ");
    cx.simulate_submit("task-new-title");
    cx.run_until_parked();
    assert!(cx.host().requests::<Sends>().is_empty());
    assert!(drafts(&cx));
}

#[test]
fn cancelling_a_new_task_uncovers_the_same_conversation() {
    let mut cx = seated(false);
    route(&mut cx, "1111");
    let seat = talk_seat(&cx, false);
    press(&mut cx, "tasks-new");
    assert!(drafts(&cx));
    assert_eq!(talk_seat(&cx, true), seat);
    press(&mut cx, "task-new-cancel");
    assert_eq!(talk_seat(&cx, false), seat);
    cx.simulate_resize(390., 844.);
    asked_to_make(&mut cx, 7, "Task");
    assert_eq!(talk_seat(&cx, true), seat);
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(talk_seat(&cx, false), seat);
}

#[test]
fn the_apps_new_menu_is_answered_with_the_task_made_or_as_let_go() {
    let mut cx = seated(false);
    takes_as(&cx, 1111);
    asked_to_make(&mut cx, 6, "Page");
    assert!(!drafts(&cx), "it makes tasks alone");
    asked_to_make(&mut cx, 7, "Task");
    assert!(drafts(&cx));
    press(&mut cx, "task-new-cancel");
    assert!(!drafts(&cx));
    asked_to_make(&mut cx, 8, "Task");
    type_in(&mut cx, "task-new-title", "Book the ferry");
    press(&mut cx, "task-new-create");
    let one = Some("1111".to_owned());
    let expected = [(6, None), (7, None), (8, one)].map(|(ask, item)| CreateAnswer { ask, item });
    assert_eq!(made(&cx), expected);
}

#[test]
fn a_refused_task_comes_back_with_its_title_wherever_the_reader_went() {
    let mut cx = seated(false);
    cx.host().handle_or_hold::<Sends>(|_| None);
    press(&mut cx, "tasks-new");
    type_in(&mut cx, "task-new-title", "Book the ferry");
    press(&mut cx, "task-new-create");
    press(&mut cx, "task-1111");
    assert!(shows_task(&cx) && !drafts(&cx));
    refuses(&cx, "no room for another");
    cx.host().answer_held::<Sends>();
    cx.run_until_parked();
    assert!(drafts(&cx));
    assert!(says(&cx, "no room for another"), "{:?}", cx.texts());
    takes_as(&cx, 1111);
    press(&mut cx, "task-new-create");
    let sent = cx.host().requests::<Sends>();
    let titles = sent.iter().map(|op| match op {
        Op::Open { title, .. } => title.as_str(),
        other => panic!("a task is made: {other:?}"),
    });
    let titles: Vec<&str> = titles.collect();
    assert_eq!(titles, ["Book the ferry", "Book the ferry"]);
}

#[test]
fn a_task_sent_by_enter_keeps_its_keys_until_it_lands_and_a_refused_one_has_them_again() {
    let mut cx = seated(false);
    cx.host().handle_or_hold::<Sends>(|_| None);
    press(&mut cx, "tasks-new");
    type_in(&mut cx, "task-new-title", "Book the ferry");
    cx.simulate_submit("task-new-title");
    cx.run_until_parked();
    assert_eq!(holds_the_keys(&cx), Some("task-new-title"));
    refuses(&cx, "no room for another");
    cx.host().answer_held::<Sends>();
    cx.run_until_parked();
    assert_eq!(holds_the_keys(&cx), Some("task-new-title"));
}

#[test]
fn a_task_that_lands_after_its_page_was_left_leaves_the_reader_where_they_are() {
    let mut cx = seated(false);
    cx.host().handle_or_hold::<Sends>(|_| None);
    press(&mut cx, "tasks-new");
    type_in(&mut cx, "task-new-title", "Book the ferry");
    press(&mut cx, "task-new-create");
    press(&mut cx, "task-1111");
    takes_as(&cx, 1112);
    cx.host().answer_held::<Sends>();
    cx.run_until_parked();
    assert!(shows_task(&cx) && !drafts(&cx));
    let showing = cx.host().requests::<HostShowing>();
    assert_eq!(showing.last().map(String::as_str), Some("1111"));
}

#[test]
fn on_a_phone_the_new_task_takes_the_page_and_back_lets_it_go() {
    let mut cx = seated(false);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    press(&mut cx, "tasks-new");
    assert!(drafts(&cx));
    lacks(&cx, &["halo light proof"]);
    cx.simulate_back();
    cx.run_until_parked();
    assert!(!drafts(&cx));
    has(&cx, &["halo light proof"]);
}

pub(super) fn opened_in(status: Status) -> TestAppContext {
    let mut cx = seated(false);
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::Task { task: 1111 } => {
                let opened = row(1111, "Op cards", status, "", 90 * DAY);
                Ok(Reply::Task(Some(opened)))
            }
            Query::Waits { .. } => Ok(Reply::Waits(page(Vec::new()))),
            query => answer(query, false),
        });
    cx.host().stream::<HostRoute>().send("1111".into());
    cx.run_until_parked();
    details(&mut cx);
    cx
}

#[test]
fn a_person_starts_finishes_cancels_and_reopens_a_task_as_its_status_leaves() {
    let every = ["task-start", "task-done", "task-cancel", "task-reopen"];
    let leaves: [(Status, &[(&str, Status)]); 3] = [
        (
            Status::Todo,
            &[
                ("task-start", Status::Active),
                ("task-done", Status::Done),
                ("task-cancel", Status::Cancelled),
            ],
        ),
        (
            Status::Active,
            &[
                ("task-done", Status::Done),
                ("task-cancel", Status::Cancelled),
            ],
        ),
        (Status::Done, &[("task-reopen", Status::Todo)]),
    ];
    for (stands, steps) in leaves {
        let mut cx = opened_in(stands);
        takes_as(&cx, 0);
        for id in every {
            let offered = steps.iter().any(|(step, _)| *step == id);
            assert_eq!(cx.find(id).is_some(), offered, "{id} in {stands:?}");
        }
        for (id, _) in steps {
            press(&mut cx, id);
        }
        let expected = steps.iter().map(|(_, status)| Op::SetStatus {
            task: 1111,
            status: *status,
        });
        assert_eq!(cx.host().requests::<Sends>(), expected.collect::<Vec<_>>());
    }
}

#[test]
fn a_second_press_where_start_was_neither_ends_the_task_nor_opens_it_again() {
    let acts = |status| -> Vec<String> {
        let all = ["Start", "Mark done", "Open again", "Rename", "Cancel task"];
        let texts = opened_in(status).texts().into_iter();
        texts.filter(|said| all.contains(&said.as_str())).collect()
    };
    let begun = acts(Status::Active);
    for before in [Status::Todo, Status::Waiting] {
        let hand = acts(before).iter().position(|act| act == "Start");
        assert_eq!(begun[hand.expect("it can be begun")], "Rename");
    }
}

#[test]
fn a_refused_change_says_why_under_that_task_until_its_next_one() {
    let mut cx = opened_in(Status::Active);
    refuses(&cx, "only its workspace changes it");
    press(&mut cx, "task-done");
    assert!(
        says(&cx, "only its workspace changes it"),
        "{:?}",
        cx.texts()
    );
    route(&mut cx, "1188");
    assert!(cx.find("task-refused").is_none(), "it is the other task's");
    route(&mut cx, "1111");
    assert!(cx.find("task-refused").is_some());
    takes_as(&cx, 0);
    press(&mut cx, "task-done");
    assert!(cx.find("task-refused").is_none());
}

#[test]
fn a_finished_task_that_may_not_open_again_says_why_under_the_button_pressed() {
    let mut cx = opened_in(Status::Done);
    press(&mut cx, "task-details-shut");
    refuses(&cx, "only its workspace changes it");
    press(&mut cx, "task-open-again");
    assert!(cx.find("task-refused").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_opened_task_is_given_to_another_or_to_no_one_and_enter_at_once_changes_nothing() {
    let mut cx = opened_in(Status::Active);
    takes_as(&cx, 0);
    open_the_people(&mut cx, "task-give");
    cx.simulate_submit("task-give-search");
    cx.run_until_parked();
    assert!(cx.find("task-give-search").is_none());
    assert!(cx.host().requests::<Sends>().is_empty());
    open_the_people(&mut cx, "task-give");
    has(&cx, &["You", "Agent"]);
    press(&mut cx, "task-give-30");
    open_the_people(&mut cx, "task-give");
    press(&mut cx, "task-give-no-one");
    let expected = [Some(BUILDER), None].map(|owner| Op::Assign { task: 1111, owner });
    assert_eq!(cx.host().requests::<Sends>(), expected);
}

#[test]
fn a_brief_is_written_over_the_one_it_was_opened_on_or_cleared_and_a_link_is_added() {
    let mut cx = opened_in(Status::Active);
    takes_as(&cx, 0);
    press(&mut cx, "task-brief-open");
    let opened_on = cx.field_text("task-brief");
    assert_eq!(opened_on.as_deref(), Some("Ops read as cards"));
    type_in(&mut cx, "task-brief", "Ops read as cards, everywhere");
    press(&mut cx, "task-brief-save");
    press(&mut cx, "task-brief-open");
    type_in(&mut cx, "task-brief", "");
    press(&mut cx, "task-brief-save");
    press(&mut cx, "task-link-open");
    type_in(&mut cx, "task-link", PAGE_LINK);
    press(&mut cx, "task-link-save");
    let expected = [
        Op::WriteBrief {
            task: 1111,
            brief: "Ops read as cards, everywhere".into(),
            over: Some(at(15, 90 * DAY).height),
        },
        Op::WriteBrief {
            task: 1111,
            brief: String::new(),
            over: Some(at(15, 90 * DAY).height),
        },
        Op::Link {
            task: 1111,
            link: PAGE_LINK.into(),
        },
    ];
    assert_eq!(cx.host().requests::<Sends>(), expected);
    for field in ["task-brief", "task-link"] {
        assert!(cx.find(field).is_none(), "{field} closes once it landed");
    }
}

/// No computer of the network goes to look at an address somebody typed: their own app does, once.
#[test]
fn an_address_is_linked_as_it_is_typed_and_its_page_is_read_once_the_task_has_it() {
    use view::methods::{LinkPage, LinkedPage};
    type ToOutside = Submit<outside_trait::Asked>;
    const SITE: &str = "https://example.org/bread";

    let mut cx = opened_in(Status::Active);
    takes_as(&cx, 0);
    let host = cx.host();
    host.fills(outside_trait::NAME, Some("shelf"));
    host.handle::<Asked<outside_trait::Asked>>(|asked| {
        let waits = |address: &str| {
            Some(outside_trait::Thing {
                wants_page: true,
                ..outside_trait::mock::thing(address)
            })
        };
        Ok(outside_trait::mock::answered(&asked, waits))
    });
    host.handle::<LinkPage>(|_| {
        Ok(Some(LinkedPage {
            title: "A loaf for Friday".into(),
            description: None,
            picture: None,
        }))
    });
    host.handle::<ToOutside>(|_| Ok(applied(Vec::new())));
    press(&mut cx, "task-link-open");
    type_in(&mut cx, "task-link", &format!(" {SITE} "));
    assert!(host.requests::<LinkPage>().is_empty());
    press(&mut cx, "task-link-save");
    let link = Op::Link {
        task: 1111,
        link: SITE.into(),
    };
    assert_eq!(host.requests::<Sends>(), [link]);
    assert_eq!(host.requests::<LinkPage>(), [SITE]);
    let shown = host.requests::<ToOutside>();
    let [outside_trait::Op::Shows { address, .. }] = shown.as_slice() else {
        panic!("the page is shown at the address alone: {shown:?}");
    };
    assert_eq!(address, SITE);
}

#[test]
fn a_reader_with_no_account_is_offered_nothing_to_change() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    details(&mut cx);
    let changes = [
        "tasks-new",
        "task-give",
        "task-done",
        "task-cancel",
        "task-rename-open",
        "task-brief-open",
        "task-link-open",
    ];
    for id in changes {
        assert!(cx.find(id).is_none(), "{id}");
    }
    assert!(cx.find("participants").is_some());
    takes_as(&cx, 1111);
    asked_to_make(&mut cx, 9, "Task");
    has(
        &cx,
        &["You need an account on this network to make a task."],
    );
    type_in(&mut cx, "task-new-title", "Book the ferry");
    cx.simulate_submit("task-new-title");
    cx.run_until_parked();
    assert!(cx.host().requests::<Sends>().is_empty());
    assert!(made(&cx).is_empty(), "the ask waits on its page");
    press(&mut cx, "task-new-cancel");
    assert_eq!(made(&cx), [CreateAnswer { ask: 9, item: None }]);
}

#[test]
fn an_ask_that_comes_before_the_app_tells_who_reads_is_made_by_them() {
    let mut cx = hosted(false);
    takes_as(&cx, 1111);
    cx.open::<Tasks>();
    asked_to_make(&mut cx, 5, "Task");
    lacks(
        &cx,
        &["You need an account on this network to make a task."],
    );
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
        account: Some(READER),
        ..Session::default()
    });
    head_at(&mut cx, NOW);
    type_in(&mut cx, "task-new-title", "Book the ferry");
    press(&mut cx, "task-new-create");
    let sent = cx.host().requests::<Sends>();
    let theirs = |op: &Op| {
        matches!(
            op,
            Op::Open {
                owner: Some(READER),
                requester: Some(READER),
                ..
            }
        )
    };
    assert!(matches!(sent.as_slice(), [op] if theirs(op)), "{sent:?}");
}

#[test]
fn the_list_offers_a_new_task_from_its_first_picture_so_the_search_stands_still() {
    let mut cx = hosted(false);
    cx.open::<Tasks>();
    cx.run_until_parked();
    let offered = |cx: &TestAppContext| ["tasks-find", "tasks-new"].map(|id| cx.find(id).is_some());
    assert_eq!(offered(&cx), [true; 2], "before the app told who reads");
    seat_as(&mut cx, READER);
    assert_eq!(offered(&cx), [true; 2]);
}
