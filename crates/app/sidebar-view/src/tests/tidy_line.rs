//! Tidy's line once an ask is over: each way it ends is told until the person went on from it, on a
//! phone and under a pointer, and what the line leaves behind it to undo.
use files_sealed::settings::Values;
use notifications_trait::Strength;
use notifier_trait::{Kind, Object, Source};
use view::methods::{HostVisible, Submit, Submitted};
use view::wire;

use super::phone::tap;
use super::*;

const LINE: &str = "desk-tidy-status";
const CHAT: &str = "desk-tidy-chat";
const AWAY: &str = "desk-tidy-heard";
const TIDY: &str = "desk-tidy";
const STOPPED: &str = "You stopped chief's tidy";
const WRITTEN: &str = "desk-tidy-line";
const KEPT: &str = "desk-tidy-undo-kept";
const KEPT_VALUES: &str = "files-settings/values";
const PHONE: (f32, f32) = (390., 844.);

struct Desk {
    cx: TestAppContext,
    quickchat: Quickchat,
    openings: Openings,
}

struct Ends {
    words: &'static str,
    block: Option<&'static str>,
    says: &'static str,
}

const ENDS: [Ends; 3] = [
    Ends {
        words: "Roster is finished.",
        block: Some(r#"{"remove": [1]}"#),
        says: "Tidied by chief",
    },
    Ends {
        words: "Here it is.",
        block: Some(r#"{"remove": "Roster"}"#),
        says: "chief's tidy did not read",
    },
    Ends {
        words: "Which of these are finished?",
        block: None,
        says: "chief did not tidy: Which of these are finished?",
    },
];

fn row(item: &str) -> String {
    format!("row-{}", open_key("programs", item))
}

impl Desk {
    fn of_two(phone: bool) -> Self {
        let quickchat = Quickchat::default();
        (quickchat.borrow_mut()).push(posted(1, READER, "Tidy my Desk.", Vec::new()));
        let mut desk = Self::on(TestAppContext::new(), quickchat, phone);
        desk.opens("a", "Roster");
        desk.opens("b", "Plans");
        desk
    }

    fn on(mut cx: TestAppContext, quickchat: Quickchat, phone: bool) -> Self {
        tidy_host(&cx, &quickchat);
        cx.simulate_touch(phone);
        let openings = seated(&mut cx);
        if phone {
            cx.simulate_resize(PHONE.0, PHONE.1);
        }
        let mut desk = Desk {
            cx,
            quickchat,
            openings,
        };
        desk.on_screen(true);
        desk
    }

    fn another_device(&self, phone: bool) -> Self {
        let kept = self.cx.host().kept::<Values>(KEPT_VALUES);
        let other = TestAppContext::new();
        (other.host()).keep(KEPT_VALUES, &kept.expect("the shared settings are kept"));
        Self::on(other, self.quickchat.clone(), phone)
    }

    fn told_of_a_page(&mut self) {
        assert!(self.told_in("pages", "page", "p1"), "{:?}", self.texts());
    }

    /// Tells the person of something new there: whether Desk holds a row of it then.
    fn told_in(&mut self, program: &str, kind: &str, id: &str) -> bool {
        let mut told = notice(1, Strength::Alert, Kind::Added);
        told.change.source = Source {
            program: program.into(),
            object: Object::new(kind, id).unwrap(),
        };
        let host = self.cx.host();
        host.handle::<Asked<notifications_trait::Asked>>(move |query| {
            Ok(devices::answer(std::slice::from_ref(&told), query))
        });
        host.stand::<notifications_trait::Asked>().moved();
        self.cx.run_until_parked();
        let row = format!("row-{}", open_key(program, id));
        self.cx.find(&row).is_some()
    }

    fn stopped_with_its_chat_to_press(&mut self) {
        assert!(self.told(STOPPED), "{:?}", self.texts());
        let chat = self.cx.interactivity(CHAT);
        assert!(chat.on_click.is_some() & chat.aria.disabled.is_none());
        self.answered(&ENDS[0]);
        assert!(self.told(STOPPED), "{:?}", self.texts());
        assert!(self.holds("a") & self.holds("b"));
        let raised = self.told_in(QUICKCHAT, "quickchat", "7");
        assert!(!raised, "{:?}", self.texts());
    }

    fn opens(&mut self, item: &str, title: &str) {
        self.openings.send(opened(0, "programs", item, title));
        self.cx.run_until_parked();
    }

    fn on_screen(&mut self, on_screen: bool) {
        self.cx.host().stream::<HostVisible>().send(on_screen);
        self.cx.run_until_parked();
    }

    fn pointed_at(&mut self, pointed_at: bool) {
        self.cx.simulate_hover("sidebar", pointed_at);
        self.cx.run_until_parked();
    }

    fn press(&mut self, name: &str) {
        self.cx.simulate_click(name);
        self.cx.run_until_parked();
    }

    fn answered(&mut self, ends: &Ends) {
        self.answers(ends.words, ends.block);
    }

    fn answers(&mut self, words: &str, block: Option<&str>) {
        let talk = self.cx.host().stand::<messaging_trait::Asked>();
        let block = block.map(tidies);
        let answer = posted(2, TIDIER, words, block.into_iter().collect());
        self.quickchat.borrow_mut().push(answer);
        talk.moved();
        self.cx.run_until_parked();
    }

    fn tidied(&mut self, ends: &Ends) {
        tidy_with_chief(&mut self.cx);
        assert!(self.cx.has_text("chief is tidying"), "{:?}", self.texts());
        assert!(self.cx.find(AWAY).is_none(), "the ask is not over yet");
        self.answered(ends);
    }

    fn told(&self, says: &str) -> bool {
        let words = self.texts().iter().any(|text| text.starts_with(says));
        assert_eq!(words, self.cx.find(LINE).is_some(), "{:?}", self.texts());
        words
    }

    fn texts(&self) -> Vec<String> {
        self.cx.texts()
    }

    fn holds(&self, item: &str) -> bool {
        on_desk(&self.cx, item)
    }
}

#[test]
fn each_way_an_ask_ends_is_told_on_a_phone_until_the_person_leaves_the_screen_it_is_on() {
    for ends in &ENDS {
        let mut desk = Desk::of_two(true);
        desk.tidied(ends);
        assert!(desk.told(ends.says), "{:?}", desk.texts());
        tap(&mut desk.cx, &row("b"));
        assert!(desk.told(ends.says), "a tap moves nothing under the finger");
        desk.on_screen(false);
        desk.on_screen(true);
        assert!(!desk.told(ends.says), "{:?}", desk.texts());

        tap(&mut desk.cx, TIDY);
        assert!(desk.cx.find(WRITTEN).is_some(), "{:?}", desk.texts());
        let undoes = desk.cx.has_text("Undo chief's tidy · 1 removed");
        assert_eq!(undoes, !desk.holds("a"), "{:?}", desk.texts());
        if undoes {
            tap(&mut desk.cx, KEPT);
            assert!(desk.holds("a") & desk.holds("b"));
            assert!(desk.cx.find(WRITTEN).is_none(), "{:?}", desk.texts());
        }
    }
}

#[test]
fn see_chat_stands_from_the_first_drawing_of_the_line_and_is_pressed_once_there_is_a_chat() {
    for phone in [false, true] {
        let mut desk = Desk::of_two(phone);
        desk.cx.host().never::<Submit<questions_trait::Asked>>();
        tidy_with_chief(&mut desk.cx);
        assert!(desk.told("Asked chief"), "{:?}", desk.texts());
        let chat = desk.cx.interactivity(CHAT);
        assert!(chat.on_click.is_none() & (chat.aria.disabled == Some(true)));

        let host = desk.cx.host();
        host.handle::<Submit<questions_trait::Asked>>(|_| Ok(asked_and_opened()));
        host.answer_held::<Submit<questions_trait::Asked>>();
        desk.cx.run_until_parked();
        let chat = desk.cx.interactivity(CHAT);
        assert!(chat.on_click.is_some() & chat.aria.disabled.is_none());
    }
}

/// The film: an agent no AI account answered was said to tidy for good, while Agents said of it that
/// nothing could.
#[test]
fn the_line_says_that_the_agent_tidies_only_while_it_does() {
    use agents_trait::ActivityState as At;
    let at = TidiersTurn::of;
    let stands = [
        (TidiersTurn::default(), "Asked chief"),
        (at(At::Held), "Asked chief"),
        (
            TidiersTurn {
                is_on_its_way: true,
                ..at(At::Preparing)
            },
            "chief is reaching its computer",
        ),
        (
            TidiersTurn {
                is_on_its_way: true,
                computer: Some("Ada's laptop"),
                ..at(At::Preparing)
            },
            "chief is waiting for its computer, Ada's laptop",
        ),
        (
            TidiersTurn {
                is_unanswered: true,
                ..at(At::Retrying)
            },
            "chief is waiting for an AI account",
        ),
        (at(At::Stopped), "chief stopped on an error"),
        (at(At::Tools), "chief is tidying"),
    ];
    for phone in [false, true] {
        let mut desk = Desk::of_two(phone);
        tidy_with_chief(&mut desk.cx);
        for (turn, says) in &stands {
            turn.clone().stands(&desk.cx);
            desk.cx.host().stand::<agents_trait::Asked>().moved();
            desk.cx.run_until_parked();
            assert!(desk.told(says), "{says}: {:?}", desk.texts());
            assert!(desk.cx.has_text("Stop"), "{says}: {:?}", desk.texts());
            assert!(desk.cx.interactivity(CHAT).on_click.is_some(), "{says}");
        }
        desk.answered(&ENDS[0]);
        assert!(desk.told(ENDS[0].says), "{:?}", desk.texts());
        let asks = desk.cx.host().stand::<agents_trait::Asked>();
        assert_eq!(asks.standing(), 0, "nothing is asked once it is over");
    }
}

#[test]
fn a_window_behind_says_how_an_ask_stands_and_leaves_its_end_to_the_one_in_front() {
    use view::methods::WatchSlotWindows;
    let panes = [(1, "programs", "a"), (2, "programs", "b")];
    let mut desk = Desk::of_two(false);
    let front = |desk: &mut Desk, window| {
        let slot_windows = desk.cx.host().stream::<WatchSlotWindows>();
        slot_windows.send(windows(1, window, &panes));
        desk.cx.run_until_parked();
    };
    tidy_with_chief(&mut desk.cx);
    front(&mut desk, 2);
    TidiersTurn::of(agents_trait::ActivityState::Stopped).stands(&desk.cx);
    desk.cx.host().stand::<agents_trait::Asked>().moved();
    desk.cx.run_until_parked();
    let stopped = "chief stopped on an error";
    assert!(desk.told(stopped), "{:?}", desk.texts());
    desk.answered(&ENDS[0]);
    assert!(desk.told(stopped), "{:?}", desk.texts());
    front(&mut desk, 1);
    assert!(desk.told(ENDS[0].says), "{:?}", desk.texts());
}

#[test]
fn an_ask_the_person_stopped_says_so_beside_its_chat_and_what_the_agent_answers_changes_nothing() {
    for phone in [false, true] {
        let mut desk = Desk::of_two(phone);
        tidy_with_chief(&mut desk.cx);
        assert!(desk.cx.has_text("Stop"), "{:?}", desk.texts());
        desk.press(TIDY);
        assert!(desk.told(STOPPED), "{:?}", desk.texts());
        assert!(desk.cx.has_text("Tidy"), "{:?}", desk.texts());
        let chat = desk.cx.interactivity(CHAT).on_click;
        assert!(chat.is_some(), "the agent goes on in its chat");
        desk.answered(&ENDS[0]);
        assert!(desk.told(STOPPED), "{:?}", desk.texts());
        assert!(desk.holds("a") & desk.holds("b"));

        let another = desk.another_device(phone);
        assert!(another.told(STOPPED), "{:?}", another.texts());
        desk.press(AWAY);
        assert!(!desk.told(STOPPED), "{:?}", desk.texts());
    }
}

#[test]
fn a_tidy_leaves_the_row_of_what_a_window_shows_and_closes_nothing() {
    use view::methods::{CloseSlotItem, WatchSlotWindows};
    let mut desk = Desk::of_two(false);
    let shown = desk.cx.host().stream::<WatchSlotWindows>();
    shown.send(windows(1, 1, &[(1, "programs", "a")]));
    desk.cx.run_until_parked();
    tidy_with_chief(&mut desk.cx);
    desk.answered(&ENDS[0]);
    assert!(desk.told(ENDS[0].says), "{:?}", desk.texts());
    assert!(desk.holds("a") & desk.holds("b"), "{:?}", desk.texts());
    assert!(desk.cx.host().requests::<CloseSlotItem>().is_empty());
}

#[test]
fn another_devices_tidy_leaves_the_row_of_what_was_open_where_it_was_asked() {
    use view::methods::WatchSlotWindows;
    let mut desk = Desk::of_two(false);
    let shown = desk.cx.host().stream::<WatchSlotWindows>();
    shown.send(windows(1, 1, &[(1, "programs", "a")]));
    desk.cx.run_until_parked();
    tidy_with_chief(&mut desk.cx);
    let mut another = desk.another_device(false);
    another.answered(&ENDS[0]);
    assert!(another.told(ENDS[0].says), "{:?}", another.texts());
    assert!(
        another.holds("a") & another.holds("b"),
        "{:?}",
        another.texts()
    );
}

#[test]
fn clearing_desk_stops_a_tidy_of_it_and_leaves_no_line() {
    for phone in [false, true] {
        let mut desk = Desk::of_two(phone);
        tidy_with_chief(&mut desk.cx);
        assert!(desk.cx.find(LINE).is_some(), "{:?}", desk.texts());
        desk.press("desk-clear");
        assert!(!desk.holds("a") & !desk.holds("b"));
        assert!(desk.cx.find(LINE).is_none(), "{:?}", desk.texts());
        assert!(!desk.cx.has_text("Stop"), "{:?}", desk.texts());

        desk.answered(&ENDS[0]);
        assert!(desk.cx.find(LINE).is_none(), "{:?}", desk.texts());
        let raised = desk.told_in(QUICKCHAT, "quickchat", "7");
        assert!(!raised, "{:?}", desk.texts());
        let another = desk.another_device(phone);
        assert!(another.cx.find(LINE).is_none(), "{:?}", another.texts());
    }
}

#[test]
fn what_tidy_says_comes_and_goes_in_a_height_the_rows_go_along_with() {
    for phone in [false, true] {
        let mut desk = Desk::of_two(phone);
        let holds_a_line = |desk: &Desk| {
            let held = desk.cx.interactivity("desk-tidy-held");
            let motion = held.motion.as_ref().expect("its height moves");
            assert!(motion.height.is_some());
            !desk.cx.node("desk-tidy-held").children().is_empty()
        };
        assert!(!holds_a_line(&desk));
        tidy_with_chief(&mut desk.cx);
        assert!(holds_a_line(&desk));
    }
}

#[test]
fn an_ask_stopped_while_it_is_on_its_way_takes_in_its_chat_once_it_landed() {
    for phone in [false, true] {
        let mut desk = Desk::of_two(phone);
        desk.cx.host().never::<Submit<questions_trait::Asked>>();
        tidy_with_chief(&mut desk.cx);
        desk.press(TIDY);
        assert!(desk.told(STOPPED), "{:?}", desk.texts());
        let chat = desk.cx.interactivity(CHAT);
        assert!(chat.on_click.is_none() & (chat.aria.disabled == Some(true)));

        let host = desk.cx.host();
        host.handle::<Submit<questions_trait::Asked>>(|_| Ok(asked_and_opened()));
        host.answer_held::<Submit<questions_trait::Asked>>();
        desk.cx.run_until_parked();
        desk.stopped_with_its_chat_to_press();
    }
}

#[test]
fn an_ask_stopped_in_doubt_takes_in_its_chat_on_any_device_once_its_message_is_found() {
    let mut desk = Desk::of_two(false);
    desk.cx
        .host()
        .handle::<Submit<questions_trait::Asked>>(|_| {
            Ok(Submitted::InDoubt {
                frame: [7; 32],
                until: 5,
            })
        });
    tidy_with_chief(&mut desk.cx);
    assert!(
        desk.told("chief: not yet known whether"),
        "{:?}",
        desk.texts()
    );
    desk.press(TIDY);
    assert!(desk.told(STOPPED), "{:?}", desk.texts());
    assert!(desk.cx.find(CHAT).is_none(), "{:?}", desk.texts());

    let mut another = desk.another_device(true);
    assert!(another.told(STOPPED), "{:?}", another.texts());
    assert!(another.cx.find(CHAT).is_none(), "{:?}", another.texts());
    {
        let mut rows = desk.quickchat.borrow_mut();
        rows[0].message_id = format!("tidy-{}", "01".repeat(16));
    }
    for device in [&mut desk, &mut another] {
        (device.cx.host().stand::<messaging_trait::Asked>()).moved();
        device.cx.run_until_parked();
    }
    desk.stopped_with_its_chat_to_press();
    let chat = another.cx.interactivity(CHAT);
    assert!(chat.on_click.is_some() & chat.aria.disabled.is_none());
}

#[test]
fn an_ask_refused_after_it_was_stopped_stays_stopped() {
    let mut desk = Desk::of_two(true);
    desk.cx.host().never::<Submit<questions_trait::Asked>>();
    tidy_with_chief(&mut desk.cx);
    desk.press(TIDY);
    let host = desk.cx.host();
    host.handle::<Submit<questions_trait::Asked>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 1,
            refusal: view::host::Error::new(error::code::UNKNOWN_PROGRAM, QUICKCHAT),
        })
    });
    host.answer_held::<Submit<questions_trait::Asked>>();
    desk.cx.run_until_parked();
    assert!(desk.told(STOPPED), "{:?}", desk.texts());
    assert!(desk.cx.find(CHAT).is_none(), "{:?}", desk.texts());
}

#[test]
fn the_line_names_no_agent_by_a_number_while_its_name_is_read() {
    let mut desk = Desk::of_two(false);
    desk.cx.host().never::<Asked<identity_role::Contract>>();
    tidy_with_chief(&mut desk.cx);
    let words = &desk.cx.node(LINE).children()[0].children()[0];
    let style = &desk.cx.styles()[words.style().expect("the words have a look")];
    assert_eq!(style.opacity, Some(0.), "{:?}", desk.texts());
}

#[test]
fn new_code_says_how_the_tidy_ended_before_it_is_told_anything() {
    let mut desk = Desk::of_two(false);
    desk.tidied(&ENDS[0]);
    let stood = desk.texts();
    taken_over(&mut desk.cx);
    assert_eq!(desk.texts(), stood);
}

#[test]
fn another_place_the_phone_turns_to_leaves_the_line_too() {
    let mut desk = Desk::of_two(true);
    desk.tidied(&ENDS[0]);
    for route in ["workspace", "desk"] {
        let turns = desk.cx.host().stream::<view::methods::HostRoute>();
        turns.send(route.to_owned());
        desk.cx.run_until_parked();
    }
    assert!(!desk.told(ENDS[0].says), "{:?}", desk.texts());
}

#[test]
fn an_ask_that_was_refused_is_told_until_the_person_leaves_it_or_puts_it_away() {
    for by_its_cross in [true, false] {
        let mut desk = Desk::of_two(true);
        desk.cx
            .host()
            .handle::<Submit<questions_trait::Asked>>(|_| {
                Ok(Submitted::Refused {
                    frame: [0; 32],
                    until: 1,
                    refusal: view::host::Error::new(error::code::UNKNOWN_PROGRAM, QUICKCHAT),
                })
            });
        tidy_with_chief(&mut desk.cx);
        assert!(desk.told("chief was not asked"), "{:?}", desk.texts());
        match by_its_cross {
            true => tap(&mut desk.cx, AWAY),
            false => desk.on_screen(false),
        }
        desk.on_screen(true);
        assert!(!desk.told("chief was not asked"), "{:?}", desk.texts());
    }
}

#[test]
fn a_tidy_that_ended_while_the_person_was_away_is_told_once_they_are_back() {
    let says = ENDS[0].says;
    let mut desk = Desk::of_two(true);
    tidy_with_chief(&mut desk.cx);
    desk.on_screen(false);
    desk.answered(&ENDS[0]);
    desk.opens("c", "Budget");
    desk.on_screen(true);
    assert!(desk.told(says), "{:?}", desk.texts());
    assert!(
        desk.cx.find("desk-tidy-undo").is_none(),
        "Desk moved on, so nothing can be put back"
    );
    desk.on_screen(false);
    desk.on_screen(true);
    assert!(!desk.told(says), "{:?}", desk.texts());
}

#[test]
fn an_end_heard_on_one_device_is_not_told_on_another_which_can_still_undo_it() {
    let mut desk = Desk::of_two(true);
    desk.tidied(&ENDS[0]);
    tap(&mut desk.cx, AWAY);
    assert!(!desk.told(ENDS[0].says), "{:?}", desk.texts());

    let mut other = desk.another_device(false);
    assert!(!other.told(ENDS[0].says), "{:?}", other.texts());
    other.press(TIDY);
    other.press(KEPT);
    assert!(other.holds("a") & other.holds("b"));
}

#[test]
fn under_a_pointer_the_line_goes_once_something_was_opened_and_the_pointer_is_off_the_sidebar() {
    for ends in &ENDS {
        let mut desk = Desk::of_two(false);
        desk.pointed_at(true);
        desk.tidied(ends);
        desk.pointed_at(false);
        assert!(desk.told(ends.says), "nothing was opened yet");
        desk.pointed_at(true);
        desk.press("desk-tidy-chat");
        desk.pointed_at(false);
        assert!(desk.told(ends.says), "See chat is a part of the line");
        desk.pointed_at(true);
        desk.press(&row("b"));
        assert!(desk.told(ends.says), "no row moves under a second press");
        desk.pointed_at(false);
        assert!(!desk.told(ends.says), "{:?}", desk.texts());
    }
}

#[test]
fn opened_with_no_pointer_over_the_sidebar_the_line_goes_at_once() {
    let mut desk = Desk::of_two(false);
    desk.tidied(&ENDS[0]);
    desk.press(&row("b"));
    assert!(!desk.told(ENDS[0].says), "{:?}", desk.texts());
}

#[test]
fn folding_desk_hears_the_line_and_a_tidy_that_ends_in_a_folded_desk_waits_for_it_to_unfold() {
    let says = ENDS[0].says;
    let mut desk = Desk::of_two(false);
    desk.tidied(&ENDS[0]);
    for _ in 0..2 {
        desk.press("desk-name");
    }
    assert!(!desk.told(says), "{:?}", desk.texts());

    let mut desk = Desk::of_two(false);
    tidy_with_chief(&mut desk.cx);
    desk.press("desk-name");
    desk.answered(&ENDS[0]);
    assert!(!desk.told(says), "{:?}", desk.texts());
    desk.press("desk-name");
    assert!(desk.told(says), "{:?}", desk.texts());
}

#[test]
fn an_end_is_told_also_once_the_network_takes_questions_no_more() {
    let mut desk = Desk::of_two(false);
    desk.tidied(&ENDS[2]);
    questions_are_taken(&mut desk.cx, None);
    assert!(desk.told(ENDS[2].says), "{:?}", desk.texts());
    assert!(desk.cx.find("desk-tidy-chat").is_none());
    desk.press(AWAY);
    assert!(!desk.told(ENDS[2].says), "{:?}", desk.texts());
}

#[test]
fn a_notice_that_ends_undo_on_a_computer_nobody_is_at_leaves_the_end_for_the_phone_to_tell() {
    let says = ENDS[0].says;
    let mut desk = Desk::of_two(false);
    desk.tidied(&ENDS[0]);
    assert!(desk.cx.find("desk-tidy-undo").is_some());
    desk.told_of_a_page();
    assert!(desk.told(says), "{:?}", desk.texts());
    assert!(desk.cx.find("desk-tidy-undo").is_none());

    let mut phone = desk.another_device(true);
    assert!(phone.told(says), "{:?}", phone.texts());
    phone.on_screen(false);
    phone.on_screen(true);
    assert!(!phone.told(says), "{:?}", phone.texts());

    desk.press(&row("b"));
    assert!(!desk.told(says), "{:?}", desk.texts());
}

#[test]
fn a_desk_a_tidy_emptied_is_told_and_put_back_where_tidy_stands() {
    let all = Ends {
        words: "Both are finished.",
        block: Some(r#"{"remove": [1, 2]}"#),
        says: "Tidied by chief",
    };
    let mut desk = Desk::of_two(false);
    desk.tidied(&all);
    assert!(desk.told(all.says), "{:?}", desk.texts());
    desk.press(AWAY);
    assert!(!desk.told(all.says), "{:?}", desk.texts());
    desk.press(TIDY);
    assert!(desk.cx.find(WRITTEN).is_none(), "there is no row to ask of");
    assert_eq!(desk.cx.focused().and_then(wire::Node::key), Some(KEPT));
    desk.press(KEPT);
    assert!(desk.holds("a") & desk.holds("b"));

    let mut desk = Desk::of_two(false);
    desk.tidied(&all);
    desk.press("desk-tidy-undo");
    assert!(desk.holds("a") & desk.holds("b"));
    assert!(!desk.told(all.says), "{:?}", desk.texts());
}

pub(super) fn drawn(state: &str) -> TestAppContext {
    const DONE: usize = 21;
    const STAY: [&str; 3] = ["폰의 첫 화면", "12월 네트워크 비용", "사이드바"];
    let mut desk = Desk::of_two(!state.starts_with("column"));
    for at in 2..DONE {
        desk.opens(&format!("done-{at}"), "끝난 일");
    }
    for title in STAY {
        desk.opens(title, title);
    }
    desk.press(TIDY);
    desk.cx.simulate_input(WRITTEN, "끝난거 쳐내");
    desk.cx.simulate_submit(WRITTEN);
    desk.cx.run_until_parked();
    desk.press(&format!("desk-tidier-{TIDIER}"));
    let numbers: Vec<String> = (1..=DONE).map(|at| at.to_string()).collect();
    let block = format!("{{\"remove\": [{}]}}", numbers.join(", "));
    desk.answers("다 끝난 일입니다.", Some(&block));
    assert!(is_tidied(&desk.cx, DONE), "{:?}", desk.texts());
    if state.ends_with("undo") {
        desk.press(AWAY);
        desk.press(TIDY);
        assert!(desk.cx.find(KEPT).is_some(), "{:?}", desk.texts());
    }
    desk.cx
}
