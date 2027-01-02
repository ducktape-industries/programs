//! The view against a fake host: what a person presses, what goes out, and what is drawn of it.
mod screens;

use tally_contract::{Contract, NAME_AT_MOST, Op, PageResponse, Query as Asks, Reply};
use view::methods::HostRoute;
use view::testing::{TestAppContext, applied};

use super::*;

const HANEUL: u64 = 7;

fn a_thing(id: u64, name: &str, note: &str, count: u64) -> Thing {
    Thing {
        id,
        name: name.into(),
        note: note.into(),
        count,
        by: HANEUL,
    }
}

fn things() -> Vec<Thing> {
    vec![
        a_thing(1, "Cups of coffee", "The office machine only.", 1_204),
        a_thing(2, "Books read", "Finished, not started.", 31),
        a_thing(3, "Days without a broken build", "", 8),
    ]
}

fn answers(cx: &TestAppContext, things: Vec<Thing>) {
    cx.host().handle::<Query<Contract>>(move |asked| {
        Ok(match asked {
            Asks::Things { .. } => Reply::Things(PageResponse {
                height: 1,
                items: things.clone(),
                next: None,
            }),
            Asks::Thing { id } => Reply::Thing(things.iter().find(|thing| thing.id == id).cloned()),
        })
    });
}

fn opens(cx: &mut TestAppContext) {
    cx.host().handle::<Query<identity_role::Contract>>(|asked| {
        let people = identity_role::mock::people(|_| "Haneul".into(), &asked);
        Ok(people.unwrap_or_else(|| panic!("the view asks who is who: {asked:?}")))
    });
    cx.open::<Tally>();
    cx.simulate_resize(1100., 680.);
    cx.run_until_parked();
}

fn holding(things: Vec<Thing>) -> TestAppContext {
    let mut cx = TestAppContext::new();
    answers(&cx, things);
    opens(&mut cx);
    cx
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn moves(cx: &mut TestAppContext, things: Vec<Thing>) {
    answers(cx, things);
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Contract>>()
}

#[test]
fn counting_sends_one_and_the_count_that_moved_is_drawn() {
    let mut cx = holding(things());
    assert!(cx.has_text("1,204"), "{:?}", cx.texts());
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(applied(Vec::new())));
    press(&mut cx, "thing-add-one");
    assert_eq!(sent(&cx), [Op::Count { id: 1, by: 1 }]);
    let mut counted = things();
    counted[0].count = 1_205;
    moves(&mut cx, counted);
    assert!(cx.has_text("1,205"), "{:?}", cx.texts());
}

#[test]
fn a_refused_count_says_what_was_not_counted_and_why() {
    let mut cx = holding(things());
    cx.host()
        .refuse::<Submit<Contract>>("invalid_input", "that is over what can be counted");
    press(&mut cx, "thing-add-one");
    let said = "Cups of coffee wasn’t counted: that is over what can be counted";
    assert!(cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn a_thing_that_was_added_is_opened() {
    let mut cx = holding(Vec::new());
    press(&mut cx, "tally-add");
    cx.simulate_input("form-name", "Cups of coffee");
    cx.simulate_input("form-note", "The office machine only.");
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(applied(view::methods::encode(&1u64))));
    answers(&cx, things());
    press(&mut cx, "form-send");
    let (name, note) = ("Cups of coffee".into(), "The office machine only.".into());
    assert_eq!(sent(&cx), [Op::Add { name, note }]);
    assert!(cx.find("form-send").is_none());
    assert!(cx.find("thing-add-one").is_some(), "{:?}", cx.texts());
}

#[test]
fn another_press_on_add_keeps_what_is_typed() {
    let mut cx = holding(things());
    cx.host().never::<Submit<Contract>>();
    press(&mut cx, "tally-add");
    cx.simulate_input("form-name", "Cups of tea");
    press(&mut cx, "tally-add");
    cx.simulate_submit("form-name");
    cx.run_until_parked();
    let (name, note) = ("Cups of tea".into(), String::new());
    assert_eq!(sent(&cx), [Op::Add { name, note }]);
}

#[test]
fn a_name_over_its_length_is_said_at_its_field_and_not_sent() {
    let mut cx = holding(Vec::new());
    press(&mut cx, "tally-add");
    cx.simulate_input("form-name", &"a".repeat(NAME_AT_MOST + 1));
    assert!(cx.has_text("At most 80 characters"), "{:?}", cx.texts());
    cx.simulate_submit("form-name");
    cx.run_until_parked();
    assert_eq!(sent(&cx), []);
}

#[test]
fn removing_is_asked_once_more() {
    let mut cx = holding(things());
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(applied(Vec::new())));
    press(&mut cx, "thing-2");
    press(&mut cx, "thing-remove");
    press(&mut cx, "thing-keep");
    assert_eq!(sent(&cx), []);
    press(&mut cx, "thing-remove");
    press(&mut cx, "thing-remove-surely");
    assert_eq!(sent(&cx), [Op::Remove { id: 2 }]);
}

#[test]
fn back_on_a_phone_closes_the_form_and_then_the_thing() {
    let mut cx = holding(things());
    cx.simulate_touch(true);
    cx.run_until_parked();
    press(&mut cx, "thing-2");
    press(&mut cx, "thing-change");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("form-send").is_none());
    assert!(cx.has_text("Finished, not started."), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.has_text("Cups of coffee"), "{:?}", cx.texts());
}

#[test]
fn a_refused_read_offers_a_retry_that_reads_again() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<Query<Contract>>("unavailable", "The node is away.");
    opens(&mut cx);
    let said = "The list didn’t load: The node is away";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    answers(&cx, things());
    press(&mut cx, "tally-things-retry");
    assert!(cx.has_text("Books read"), "{:?}", cx.texts());
}

#[test]
fn an_open_thing_that_was_not_read_is_read_again() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<Query<Contract>>("unavailable", "The node is away.");
    opens(&mut cx);
    cx.host().stream::<HostRoute>().send("2".into());
    cx.run_until_parked();
    let said = "This didn’t load: The node is away";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    answers(&cx, things());
    press(&mut cx, "tally-thing-retry");
    assert!(cx.has_text("Finished, not started."), "{:?}", cx.texts());
}

#[test]
fn it_speaks_the_language_of_whoever_opens_it() {
    let mut cx = TestAppContext::new();
    cx.simulate_locale(&["ko-KR"]);
    answers(&cx, Vec::new());
    opens(&mut cx);
    assert!(cx.has_text("항목 추가"), "{:?}", cx.texts());
}
