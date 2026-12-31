//! What a Desk begins with: the rooms a newcomer was seated in stand on the first Desk they see, on a
//! phone and on the desktop, and a room whose first message calls them by name opens, while a Desk its
//! person emptied or uses already is left as it is.
use std::cell::RefCell;

use messaging_trait::{Address, Message, Places, Principal, Query, Reply, parse_message};
use view::host::Error;
use view::methods::{HostSession, Session, StoreChanges, WatchSlotWindows};

use super::network::{Network, thing};
use super::phone::tap;
use super::*;

const NOTHING: &str = "Nothing on Desk yet";
const CALLS_THEM: &str = "welcome-to-them";
const CALLS_ANOTHER: &str = "welcome-to-somebody-else";
const SOMEBODY_ELSE: u64 = READER + 1;

type Seats = Rc<RefCell<Vec<&'static str>>>;

fn network(cx: &TestAppContext, seats: &Seats) {
    network_over(cx, Tree::default(), seats);
}

fn network_over(cx: &TestAppContext, tree: Tree, seats: &Seats) {
    shared(cx, &Rc::new(tree));
    network_running(cx, &[]);
    cx.host().never::<Asked<notifications_trait::Asked>>();
    answers_seats(cx, seats);
}

fn answers_seats(cx: &TestAppContext, seats: &Seats) {
    let seats = seats.clone();
    cx.host()
        .handle::<Asked<messaging_trait::Asked>>(move |query| match query {
            Query::Heads {
                of: Places::HeardBy(READER),
                page,
            } => {
                let shows = page.limit.map_or(usize::MAX, |limit| limit as usize);
                let seats = seats.borrow();
                Ok(hears(&seats[..seats.len().min(shows)]))
            }
            Query::Messages {
                at,
                around: Some(0),
                ..
            } => Ok(Reply::Messages(page(vec![first_said(at)]))),
            other => panic!("the sidebar asked of what is said {other:?}"),
        });
    called(cx, |id| (id != "gone").then(|| format!("#{id}")));
}

/// Whom the first message of a room calls, by the room's name: nobody in one not named here.
fn first_said(at: Address) -> Message {
    let said = match at.resource.id.as_str() {
        CALLS_THEM => format!("Good morning <@{READER}>"),
        CALLS_ANOTHER => format!("Good morning <@{SOMEBODY_ELSE}>"),
        _ => "Good morning".to_owned(),
    };
    Message {
        at,
        seq: 1,
        blocks: parse_message(&said),
        ..Message::by(Principal::Account(SOMEBODY_ELSE))
    }
}

/// The app's welcome stands in the window, and no program.
fn welcome_alone() -> SlotWindows {
    let window = SlotWindow {
        window: 1,
        panes: Vec::new(),
        front_pane: 0,
    };
    SlotWindows {
        here: 1,
        front: Some(1),
        windows: vec![window],
    }
}

fn seated_in(rooms: &[&'static str]) -> Seats {
    Rc::new(RefCell::new(rooms.to_vec()))
}

struct Opened {
    cx: TestAppContext,
    openings: Openings,
}

impl Opened {
    fn on(cx: TestAppContext, touch: bool) -> Self {
        Self::in_window(cx, touch, filer_here())
    }

    fn in_window(mut cx: TestAppContext, touch: bool, windows: SlotWindows) -> Self {
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        let session = cx.host().stream::<HostSession>();
        let slot_windows = cx.host().stream::<WatchSlotWindows>();
        let openings = openings(&cx);
        cx.open::<Sidebar>();
        cx.run_until_parked();
        session.send(Session {
            chain_id: "testnet#0a1b2c3d".into(),
            account: Some(READER),
            connected: true,
            ..Session::default()
        });
        slot_windows.send(windows);
        cx.run_until_parked();
        Self { cx, openings }
    }

    fn again(&self, seats: &Seats, touch: bool) -> Self {
        let cx = TestAppContext::new();
        cx.host().share_store(&self.cx.host());
        network(&cx, seats);
        Self::on(cx, touch)
    }

    fn stands(&self, rooms: &[&str]) -> Vec<bool> {
        let row = |room: &&str| format!("row-{}", open_key("chat", room));
        (rooms.iter())
            .map(|room| self.cx.find(&row(room)).is_some())
            .collect()
    }

    fn landed_in(&self) -> Vec<String> {
        let visited = self.cx.host().visited(LinkPlace::Here).into_iter();
        let place = |link: String| link.rsplit_once('/').map(|(_, place)| place.to_owned());
        visited.filter_map(place).collect()
    }

    fn asked(&self) -> usize {
        let asked = self.cx.host().requests::<Asked<messaging_trait::Asked>>();
        let of_seats = |query: &&Query| {
            let Query::Heads { of, .. } = query else {
                return false;
            };
            matches!(of, Places::HeardBy(_))
        };
        asked.iter().filter(of_seats).count()
    }
}

/// A program named here opens unasked behind the app's welcome, a second page for someone new to make
/// sense of.
#[test]
fn someone_new_lands_on_the_apps_welcome_alone() {
    assert_eq!(<Sidebar as view::View>::STARTS, "");
}

#[test]
fn a_newcomers_first_desk_holds_the_rooms_they_were_seated_in_and_a_press_opens_one() {
    for touch in [true, false] {
        let cx = TestAppContext::new();
        network(&cx, &seated_in(&["founders", "gone", "welcome"]));
        let mut first = Opened::on(cx, touch);
        let stands = first.stands(&["founders", "gone", "welcome"]);
        assert_eq!(stands, [true, false, true], "{:?}", first.cx.texts());
        assert!(first.cx.has_text("#founders"), "{:?}", first.cx.texts());
        assert!(!first.cx.has_text(NOTHING));
        let row = format!("row-{}", open_key("chat", "founders"));
        match touch {
            true => tap(&mut first.cx, &row),
            false => first.cx.simulate_click(&row),
        }
        first.cx.run_until_parked();
        let opened = first.cx.host().visited(LinkPlace::Here);
        assert_eq!(opened.len(), 1, "{opened:?}");
        assert!(opened[0].ends_with("/chat/founders"), "{opened:?}");
        let after = first.stands(&["founders", "welcome"]);
        assert_eq!(after, [true, true], "the others stay as one opens");
    }
}

#[test]
fn whoever_a_first_message_calls_by_name_lands_there_once() {
    let rooms = ["general", CALLS_ANOTHER, CALLS_THEM];
    for touch in [true, false] {
        let seats = seated_in(&rooms);
        let cx = TestAppContext::new();
        network(&cx, &seats);
        let first = Opened::in_window(cx, touch, welcome_alone());
        assert_eq!(first.stands(&rooms), [true; 3]);
        assert_eq!(first.landed_in(), [CALLS_THEM]);

        let cx = TestAppContext::new();
        cx.host().share_store(&first.cx.host());
        network(&cx, &seats);
        let again = Opened::in_window(cx, touch, welcome_alone());
        assert!(again.landed_in().is_empty(), "{:?}", again.landed_in());
    }
}

#[test]
fn nobody_lands_in_a_room_whose_first_message_calls_somebody_else() {
    let rooms = ["general", CALLS_ANOTHER];
    for touch in [true, false] {
        let cx = TestAppContext::new();
        network(&cx, &seated_in(&rooms));
        let newcomer = Opened::in_window(cx, touch, welcome_alone());
        assert_eq!(newcomer.stands(&rooms), [true; 2]);
        let landed = newcomer.landed_in();
        assert!(landed.is_empty(), "{landed:?}");
    }
}

#[test]
fn a_program_the_person_opened_meanwhile_stays_in_front() {
    let cx = TestAppContext::new();
    network(&cx, &seated_in(&[CALLS_THEM]));
    let first = Opened::on(cx, false);
    assert_eq!(first.stands(&[CALLS_THEM]), [true]);
    assert!(first.landed_in().is_empty(), "{:?}", first.landed_in());
}

#[test]
fn a_room_whose_first_message_is_refused_stands_on_desk_all_the_same() {
    let cx = TestAppContext::new();
    network(&cx, &seated_in(&[]));
    cx.host()
        .handle::<Asked<messaging_trait::Asked>>(|query| match query {
            Query::Heads { .. } => Ok(hears(&[CALLS_THEM])),
            _ => Err(Error::new("forbidden", "not this reader's to read")),
        });
    let first = Opened::in_window(cx, false, welcome_alone());
    assert_eq!(first.stands(&[CALLS_THEM]), [true]);
    assert!(first.landed_in().is_empty(), "{:?}", first.landed_in());
}

/// Nothing opens the room for its person, so what Desk calls it as it begins is what they read.
#[test]
fn a_first_room_goes_by_the_title_its_program_told_before_desk_began() {
    let tree = Tree::default();
    tree.put(Parent::Top, filed("chat/founders"));
    let cx = TestAppContext::new();
    let seats = seated_in(&["founders"]);
    network_over(&cx, tree, &seats);
    cx.host().never::<Asked<messaging_trait::Asked>>();
    let chat = Network::of(&cx, &["chat"], &[]);
    chat.says("chat", vec![thing("founders", "#first-people")]);
    let mut first = Opened::on(cx, false);
    assert_eq!(first.stands(&["founders"]), [false]);
    for _ in 0..2 {
        answers_seats(&first.cx, &seats);
        first
            .cx
            .host()
            .answer_held::<Asked<messaging_trait::Asked>>();
        first.cx.run_until_parked();
    }
    let row = shared_row(&first.cx, &open_key("chat", "founders")).expect("its row on Desk");
    assert_eq!(row.title, "#first-people");
}

#[test]
fn a_phone_says_nothing_is_on_desk_only_once_it_knows_that_nothing_is_to_come() {
    let cx = TestAppContext::new();
    let seats = seated_in(&["founders"]);
    network(&cx, &seats);
    cx.host().never::<Asked<messaging_trait::Asked>>();
    let mut first = Opened::on(cx, true);
    assert!(!first.cx.has_text(NOTHING), "{:?}", first.cx.texts());
    for _ in 0..2 {
        answers_seats(&first.cx, &seats);
        first
            .cx
            .host()
            .answer_held::<Asked<messaging_trait::Asked>>();
        first.cx.run_until_parked();
        assert!(!first.cx.has_text(NOTHING), "{:?}", first.cx.texts());
    }
    assert_eq!(first.stands(&["founders"]), [true]);
}

#[test]
fn a_desk_whose_first_rooms_are_on_their_way_holds_their_room_until_they_come() {
    for touch in [true, false] {
        let cx = TestAppContext::new();
        let seats = seated_in(&["founders"]);
        network(&cx, &seats);
        cx.host().never::<Asked<messaging_trait::Asked>>();
        let mut first = Opened::on(cx, touch);
        let holds_room = |opened: &Opened| opened.cx.find("desk-reading").is_some();
        assert!(holds_room(&first), "{:?}", first.cx.texts());
        for _ in 0..2 {
            answers_seats(&first.cx, &seats);
            first
                .cx
                .host()
                .answer_held::<Asked<messaging_trait::Asked>>();
            first.cx.run_until_parked();
        }
        assert_eq!(first.stands(&["founders"]), [true]);
        assert!(!holds_room(&first));

        let nobody = TestAppContext::new();
        network(&nobody, &seated_in(&[]));
        assert!(!holds_room(&Opened::on(nobody, touch)));
    }
}

#[test]
fn a_window_that_does_not_begin_desk_leaves_its_room_for_the_one_that_does() {
    let seats = seated_in(&["founders"]);
    let cx = TestAppContext::new();
    network(&cx, &seats);
    let panes = [(1, "chat", "general"), (2, "programs", "a")];
    let beside = Opened::in_window(cx, false, windows(2, 1, &panes));
    assert_eq!(beside.stands(&["founders"]), [false]);

    let cx = TestAppContext::new();
    cx.host().share_store(&beside.cx.host());
    network(&cx, &seats);
    cx.host().never::<Asked<messaging_trait::Asked>>();
    let first = Opened::on(cx, false);
    let holds_room = first.cx.find("desk-reading").is_some();
    assert!(holds_room, "{:?}", first.cx.texts());
}

#[test]
fn what_a_desk_begins_with_shows_in_the_window_beside_as_the_device_keeps_it() {
    let seats = seated_in(&["founders"]);
    let cx = TestAppContext::new();
    network(&cx, &seats);
    let panes = [(1, "chat", "general"), (2, "programs", "a")];
    let mut beside = Opened::in_window(cx, false, windows(2, 1, &panes));
    let first = beside.again(&seats, false);
    assert_eq!(first.stands(&["founders"]), [true]);
    assert_eq!(beside.stands(&["founders"]), [false]);
    let told = beside.cx.host().stream::<StoreChanges>();
    told.send("files-settings/values".to_owned());
    beside.cx.run_until_parked();
    assert_eq!(beside.stands(&["founders"]), [true]);
}

#[test]
fn a_desk_nobody_seated_anyone_on_says_so_and_takes_the_first_room_its_person_is_seated_in() {
    let cx = TestAppContext::new();
    let seats = seated_in(&[]);
    network(&cx, &seats);
    let talk = cx.host().stand::<messaging_trait::Asked>();
    let mut first = Opened::on(cx, true);
    assert!(first.cx.has_text(NOTHING), "{:?}", first.cx.texts());
    seats.borrow_mut().push("founders");
    talk.moved();
    first.cx.run_until_parked();
    assert_eq!(first.stands(&["founders"]), [true]);
    seats.borrow_mut().push("welcome");
    talk.moved();
    first.cx.run_until_parked();
    let stands = first.stands(&["founders", "welcome"]);
    assert_eq!(stands, [true, false], "a Desk that holds a row began");
}

#[test]
fn a_desk_its_person_emptied_stays_empty_as_they_open_it_again() {
    let seats = seated_in(&["founders", "welcome"]);
    let cx = TestAppContext::new();
    network(&cx, &seats);
    let mut first = Opened::on(cx, true);
    tap(&mut first.cx, "desk-clear");
    assert_eq!(first.stands(&["founders", "welcome"]), [false, false]);
    assert!(first.cx.has_text(NOTHING), "{:?}", first.cx.texts());
    let again = first.again(&seats, true);
    assert_eq!(again.stands(&["founders", "welcome"]), [false, false]);
    assert!(again.cx.has_text(NOTHING), "{:?}", again.cx.texts());
    assert_eq!(again.asked(), 0);
}

#[test]
fn a_desk_in_use_gets_no_row_of_a_room_its_person_only_sits_in() {
    let seats = seated_in(&["founders"]);
    let cx = TestAppContext::new();
    network(&cx, &seated_in(&[]));
    let mut first = Opened::on(cx, false);
    first.openings.send(opened(0, "chat", "plan", "#plan"));
    first.cx.run_until_parked();
    let again = first.again(&seats, false);
    assert_eq!(again.stands(&["plan", "founders"]), [true, false]);
    assert_eq!(again.asked(), 0);
}

#[test]
fn a_desk_begins_with_no_more_than_its_window_shows() {
    let rooms = "abcdefghijklmnopqrstuvwxyz0123456789";
    let rooms: Vec<&str> = (0..rooms.len()).map(|at| &rooms[at..=at]).collect();
    let cx = TestAppContext::new();
    network(&cx, &seated_in(&rooms));
    let first = Opened::on(cx, true);
    let stands = first.stands(&rooms);
    let begun = stands.iter().filter(|stands| **stands).count();
    assert!((1..rooms.len()).contains(&begun), "{begun} rows");
}

#[test]
fn a_network_whose_conversations_is_older_leaves_desk_as_it_was() {
    let cx = TestAppContext::new();
    network(&cx, &seated_in(&["founders"]));
    cx.host().handle::<Asked<messaging_trait::Asked>>(|_| {
        let unknown = "conversations: Query did not decode: unexpected variant";
        Err(Error::new("invalid_input", unknown))
    });
    let mut first = Opened::on(cx, true);
    assert!(first.cx.has_text(NOTHING), "{:?}", first.cx.texts());
    first.openings.send(opened(0, "chat", "plan", "#plan"));
    first.cx.run_until_parked();
    assert_eq!(first.stands(&["plan"]), [true]);
}
