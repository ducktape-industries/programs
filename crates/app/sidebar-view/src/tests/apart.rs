//! What one thing the sidebar waits for leaves alone: a page of the last reader's notices, one act's
//! refusal, one place's label; and what a program's upgrade or a taller window asks again.
use super::*;
use notifications_trait::Strength;
use notifier_trait::Kind;
use view::methods::{
    Choice, Choices, HostSession, Session, StoreList, Submit, Submitted, TakeChoices,
    WatchSlotChoices, WatchSlotWindows,
};
use view::prelude::Error;

const NEXT: u64 = 8;

fn on_desk_row(cx: &TestAppContext, program: &str, item: &str) -> bool {
    cx.find(&format!("row-{}", open_key(program, item)))
        .is_some()
}

fn reader_of(account: u64) -> Session {
    Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(account),
        connected: true,
        ..Session::default()
    }
}

/// One notice waits for `READER` and none for anyone else.
fn one_notice(asked: notifications_trait::Query) -> Result<notifications_trait::Reply, Error> {
    Ok(match asked {
        notifications_trait::Query::Told {
            account,
            after: Some(after),
            ..
        } => {
            let waits = (account == READER).then(|| notice(4, Strength::Alert, Kind::Added));
            told_since(waits.as_slice(), after, |notice| in_words(notice, true))
        }
        notifications_trait::Query::Asks { .. } => notifications_trait::Reply::Asks(Vec::new()),
        other => panic!("Desk asked of the notices {other:?}"),
    })
}

/// Answers what is out now and holds what is asked from here on.
pub(super) fn answers_what_is_out(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Asked<notifications_trait::Asked>>(one_notice);
    cx.host().answer_held::<Asked<notifications_trait::Asked>>();
    cx.host().never::<Asked<notifications_trait::Asked>>();
    cx.run_until_parked();
}

fn a_page_of_notices_out() -> (TestAppContext, view::testing::StreamSender<HostSession>) {
    a_page_of_notices_out_over(Tree::default())
}

pub(super) fn a_page_of_notices_out_over(
    tree: Tree,
) -> (TestAppContext, view::testing::StreamSender<HostSession>) {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(tree));
    network_running(&cx, &[]);
    cx.host().never::<Asked<notifications_trait::Asked>>();
    cx.host().keep("noticed", &3u64);
    let session = cx.host().stream::<HostSession>();
    let slot_windows = cx.host().stream::<WatchSlotWindows>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(reader_of(READER));
    slot_windows.send(filer_here());
    cx.run_until_parked();
    assert!(asked_a_page_after(&cx, 3));
    (cx, session)
}

fn asked_a_page_after(cx: &TestAppContext, point: u64) -> bool {
    let asked = cx.host().requests::<Asked<notifications_trait::Asked>>();
    asked.iter().any(|asked| {
        matches!(asked, notifications_trait::Query::Told { account: READER, after: Some(after), .. } if *after == point)
    })
}

#[test]
fn a_page_still_out_as_another_account_is_seated_is_not_filed_on_its_desk() {
    let (mut cx, session) = a_page_of_notices_out();
    session.send(reader_of(NEXT));
    cx.run_until_parked();
    for _ in 0..4 {
        answers_what_is_out(&mut cx);
    }
    assert!(!on_desk_row(&cx, "pages", "p4"));
    assert_eq!(
        cx.host().kept::<u64>("noticed"),
        Some(3),
        "the next reader's Desk reads on from its own place"
    );
}

#[test]
fn a_refused_page_of_notices_files_the_page_before_it_no_second_time() {
    let (mut cx, _session) = a_page_of_notices_out();
    for _ in 0..3 {
        answers_what_is_out(&mut cx);
    }
    assert!(on_desk_row(&cx, "pages", "p4"));
    assert!(asked_a_page_after(&cx, 4));
    cx.simulate_click(&format!("remove-{}", open_key("pages", "p4")));
    cx.run_until_parked();
    assert!(!on_desk_row(&cx, "pages", "p4"));
    cx.host()
        .handle::<Asked<notifications_trait::Asked>>(|asked| match asked {
            notifications_trait::Query::Told { after: Some(_), .. } => {
                Err(Error::new("invalid_input", "no page starts there"))
            }
            asked => one_notice(asked),
        });
    cx.host().answer_held::<Asked<notifications_trait::Asked>>();
    cx.run_until_parked();
    assert!(
        !on_desk_row(&cx, "pages", "p4"),
        "the row the person removed stays removed"
    );
}

/// Whether a room opened while `reader`'s Desk was still being read is on the Desk of the key
/// seated next.
fn next_key_finds_what_opened_before(reader: &str) -> bool {
    let keyed = |signer: &str| Session {
        chain_id: "testnet#0a1b2c3d".into(),
        signer: signer.into(),
        ..Session::default()
    };
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    cx.host().never::<StoreList>();
    let session = cx.host().stream::<HostSession>();
    let openings = openings(&cx);
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(keyed(reader));
    openings.send(opened(0, "chat", "general", "#general"));
    cx.run_until_parked();
    session.send(keyed("bb02"));
    cx.run_until_parked();
    cx.host().handle::<StoreList>(|_| Ok(Vec::new()));
    cx.host().answer_held::<StoreList>();
    cx.run_until_parked();
    on_desk_row(&cx, "chat", "general")
}

#[test]
fn what_opened_before_any_key_was_seated_is_on_the_first_keys_desk_and_never_on_another_readers() {
    assert!(next_key_finds_what_opened_before(""));
    assert!(!next_key_finds_what_opened_before("aa01"));
}

#[test]
fn what_desk_says_of_one_readers_devices_is_not_said_to_the_next() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    cx.host().never::<Asked<notifications_trait::Asked>>();
    cx.host().keep("files-settings/started-again", &true);
    let session = cx.host().stream::<HostSession>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    let says_so = |cx: &TestAppContext| cx.find("desk-started-again").is_some();
    session.send(reader_of(READER));
    cx.run_until_parked();
    assert!(says_so(&cx), "{:?}", cx.texts());
    cx.host().never::<StoreList>();
    session.send(reader_of(NEXT));
    cx.run_until_parked();
    assert!(!says_so(&cx), "the next reader's Desk is not read yet");
}

#[test]
fn what_one_reader_chose_about_the_app_is_not_handed_over_while_the_nexts_desk_is_unread() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    cx.host().never::<Asked<notifications_trait::Asked>>();
    cx.host().handle::<TakeChoices>(|_| Ok(()));
    let session = cx.host().stream::<HostSession>();
    let app = cx.host().stream::<WatchSlotChoices>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    let korean = Choice {
        name: "language".into(),
        number: 0,
        value: "ko".into(),
    };
    session.send(reader_of(READER));
    app.send(Choices {
        choices: vec![korean.clone()],
    });
    cx.run_until_parked();
    app.send(Choices::default());
    cx.run_until_parked();
    let handed = cx.host().requests::<TakeChoices>();
    let last = handed.last().map(|taken| taken.choices.clone());
    assert_eq!(last, Some(vec![korean]), "the account's settings keep it");
    cx.host().never::<StoreList>();
    session.send(reader_of(NEXT));
    cx.run_until_parked();
    app.send(Choices::default());
    cx.run_until_parked();
    let since = cx.host().requests::<TakeChoices>().len();
    assert_eq!(since, handed.len(), "it is the last reader's");
}

/// Two lines let go into a folder, both filings out.
fn two_filings_out() -> TestAppContext {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, filed("chat/notes"));
    tree.put(Parent::Top, filed("chat/plans"));
    shared(&cx, &tree);
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 80.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/plans", (0., 120.), (200., 40.));
    let_go(&mut cx, ("filed-chat/notes", 100.), ("folder-1", 45.));
    let_go(&mut cx, ("filed-chat/plans", 140.), ("folder-1", 45.));
    assert_eq!(cx.host().requests::<Submit<Hierarchy>>().len(), 2);
    cx
}

fn refused_for(which: &str) -> Submitted {
    Submitted::Refused {
        frame: [0; 32],
        until: 9,
        refusal: Error::new("invalid_input", format!("only an owner moves {which}")),
    }
}

fn refusal_shown(cx: &TestAppContext) -> Option<String> {
    (cx.find("workspace-refused")).map(|line| format!("{line:?}"))
}

#[test]
fn an_act_that_applies_leaves_the_refusal_of_the_one_before_it() {
    let mut cx = two_filings_out();
    cx.host().handle::<Submit<Hierarchy>>(|op| {
        Ok(match format!("{op:?}").contains("chat/notes") {
            true => refused_for("notes"),
            false => view::testing::applied(Vec::new()),
        })
    });
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    let shown = refusal_shown(&cx).unwrap_or_default();
    assert!(shown.contains("moves notes"), "{shown}");
}

#[test]
fn two_refusals_are_told_one_after_the_other() {
    let mut cx = two_filings_out();
    cx.host().handle::<Submit<Hierarchy>>(|op| {
        let which = match format!("{op:?}").contains("chat/notes") {
            true => "notes",
            false => "plans",
        };
        Ok(refused_for(which))
    });
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    for which in ["moves notes", "moves plans"] {
        let shown = refusal_shown(&cx).unwrap_or_default();
        assert!(shown.contains(which), "{shown}");
        cx.simulate_click("workspace-refused");
        cx.run_until_parked();
    }
    assert_eq!(refusal_shown(&cx), None);
}

#[test]
fn a_refusal_waits_for_its_account_and_is_never_told_to_another() {
    let mut cx = two_filings_out();
    let session = cx.host().stream::<HostSession>();
    session.send(reader_of(READER));
    cx.run_until_parked();
    cx.host()
        .handle::<Submit<Hierarchy>>(|_| Ok(refused_for("notes")));
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    session.send(Session {
        account: None,
        ..reader_of(READER)
    });
    cx.run_until_parked();
    assert!(refusal_shown(&cx).is_some(), "{:?}", cx.texts());
    session.send(reader_of(NEXT));
    cx.run_until_parked();
    assert_eq!(refusal_shown(&cx), None);
}

#[test]
fn a_place_whose_label_is_refused_leaves_the_others_lit() {
    use messaging_trait::{Address, Places, Query};
    use resource_trait::{Described, Label, Resource, What};
    use view::methods::{ReadPlace, ReadPlaces, WatchReadPlaces};
    let mut cx = TestAppContext::new();
    desk_dots::without_origins(&cx);
    shared(&cx, &Rc::new(Tree::default()));
    cx.host()
        .handle::<Asked<messaging_trait::Asked>>(|query| match query {
            Query::Heads {
                of: Places::Unread(read),
                ..
            } => Ok(are_at(read.into_iter().map(|(at, _)| at))),
            other => panic!("the sidebar asked of what is said {other:?}"),
        });
    cx.host()
        .handle::<Asked<resource_trait::Asked>>(|query| match query {
            resource_trait::Query::Describe {
                what: What::Object { id, .. },
            } if id == "room-1" => Err(Error::new("forbidden", "not a room of yours")),
            resource_trait::Query::Describe {
                what: What::Object { kind, id, .. },
            } => Ok(resource_trait::Reply::Described(Some(Described {
                at: Address::of(Resource::new("chat", &kind, &id)),
                seq: None,
                label: Some(Label {
                    title: id.clone(),
                    path: vec![id],
                }),
            }))),
            other => panic!("the sidebar asked a room's program {other:?}"),
        });
    let openings = openings(&cx);
    let rail = cx.host().stream::<WatchSlotRail>();
    let places = cx.host().stream::<WatchReadPlaces>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    for room in ["room-0", "room-1", "room-2"] {
        openings.send(opened(0, "chat", room, room));
    }
    cx.run_until_parked();
    let read = |at: usize| {
        let room = Address {
            resource: Resource {
                program: "chat".into(),
                kind: "room".into(),
                id: format!("room-{at}"),
            },
            anchor: Vec::new(),
        };
        ReadPlace {
            conversation: messaging_trait::link::path(&room, None).join("/"),
            read_to: 1,
            since: 1,
            ..ReadPlace::default()
        }
    };
    places.send(ReadPlaces {
        places: (0..3).map(read).collect(),
    });
    cx.run_until_parked();
    let lit = |room: &str| view.read(|sidebar| sidebar.desk.rows.is_unread("chat", room));
    assert_eq!(["room-0", "room-1", "room-2"].map(lit), [true, false, true]);
}

#[test]
fn an_upgraded_program_shows_the_icon_its_new_view_names() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let rail = cx.host().stream::<WatchSlotRail>();
    let openings = openings(&cx);
    let built = Rc::new(std::cell::Cell::new(1u8));
    let running = built.clone();
    cx.host().handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs_role::Query::Roster => programs_role::Reply::Roster {
                height: 10,
                programs: vec![programs_role::Entry {
                    program: "chat".into(),
                    code: BlobId::Sha256([running.get(); 32]),
                    params: Vec::new(),
                }],
                views: Vec::new(),
            },
            programs_role::Query::Program(_) => programs_role::Reply::Program {
                height: 10,
                entry: None,
            },
            programs_role::Query::Renames(10) => programs_role::Reply::Renames(Vec::new()),
            programs_role::Query::Names { names, .. } => programs_role::mock::held(names, None),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    let network = cx.host().stand::<Programs>();
    cx.host().handle::<BlobManifest>(|view| {
        let icon = match view.contains(&"02".repeat(32)) {
            true => "icons/hash.svg",
            false => "icons/messages-square.svg",
        };
        Ok(Some(manifest_naming(icon)))
    });
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "chat", "general", "#general"));
    rail.send(chat_on_the_rail());
    cx.run_until_parked();
    let row = |cx: &TestAppContext| {
        let row = format!("row-{}", open_key("chat", "general"));
        format!("{:?}", cx.node(&row))
    };
    assert!(row(&cx).contains("icons/messages-square.svg"));
    built.set(2);
    network.moved();
    cx.run_until_parked();
    assert!(row(&cx).contains("icons/hash.svg"), "{}", row(&cx));
}

#[test]
fn a_taller_window_asks_a_list_that_goes_on_for_as_many_rows_as_fit() {
    let LongFolder { mut cx, fits, .. } = long_folder(false);
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    let asked = |cx: &TestAppContext| asks_of_the_folder(cx).pop().flatten();
    assert_eq!(asked(&cx), Some(u64::from(fits)));
    let (width, height) = cx.viewport();
    cx.simulate_resize(width, 2. * height);
    cx.run_until_parked();
    assert!(asked(&cx) > Some(u64::from(fits)), "{:?}", asked(&cx));
}
