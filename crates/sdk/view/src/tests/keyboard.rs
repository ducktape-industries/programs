//! Without a pointer: a card hears the keyboard come to it and leave, Tab passes what only the
//! pointer shows and the rows the arrows are not on, and a field names the list its arrows walk.
use super::*;
use crate::design::composite;
use crate::wire;

#[derive(Default, Serialize, Deserialize)]
struct Board {
    is_shut: bool,
    heard: Vec<bool>,
    #[serde(skip)]
    name: crate::TextField,
}

impl View for Board {
    const NAME: &'static str = "Board";
}

fn press(id: &'static str) -> Stateful<Div> {
    let press = div().id(id).role(Role::Button).aria_label(id);
    press.focusable().tab_index(0).on_click(|_, _, _| {})
}

impl Render for Board {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let within = cx.listener(|board: &mut Self, within: &bool, _, cx| {
            board.heard.push(*within);
            cx.notify();
        });
        let card = div()
            .id("card")
            .on_focus_within(within)
            .child(press("open"))
            .child(press("share"));
        let hint = crate::design::announced(div().id("hint").child("Only a pointer shows this"));
        let strip = div()
            .id("strip")
            .invisible()
            .child(press("hovered"))
            .child(hint);
        let names = composite("names", Role::ListBox, "Names").active(0, 1);
        let ada = div().id("ada").aria_selected(false).child("Ada");
        let item = names.items().item(0, ada, Role::ListBoxOption);
        let field = Input::new("name", &self.name, "Name").walks("names");
        div()
            .id("board")
            .child(press("before"))
            .children((!self.is_shut).then_some(card))
            .child(strip)
            .child(press("after"))
            .child(field)
            .child(names.build().child(item))
    }
}

fn heard(cx: &mut TestAppContext, board: &Entity<Board>) -> Vec<bool> {
    cx.update(board, |board, _, cx| {
        cx.notify();
        std::mem::take(&mut board.heard)
    })
}

#[test]
fn a_card_hears_the_keyboard_come_to_it_and_leave_it_and_no_move_inside() {
    let mut cx = TestAppContext::new();
    let board = cx.open::<Board>();
    cx.simulate_focus("before");
    assert!(heard(&mut cx, &board).is_empty());
    cx.simulate_tab(true);
    assert_eq!(heard(&mut cx, &board), [true]);
    cx.simulate_tab(true);
    assert!(heard(&mut cx, &board).is_empty());
    cx.simulate_tab(true);
    assert_eq!(heard(&mut cx, &board), [false]);
    cx.simulate_click("open");
    assert_eq!(heard(&mut cx, &board), [true]);

    cx.update(&board, |board, _, cx| {
        board.is_shut = true;
        cx.notify();
    });
    cx.run_until_parked();
    let told = heard(&mut cx, &board);
    assert!(told.is_empty(), "it went with the keyboard in it");
}

#[test]
fn tab_passes_what_only_the_pointer_shows_and_a_reader_does_not_hear_it() {
    let mut cx = TestAppContext::new();
    cx.open::<Board>();
    assert_eq!(cx.heard(), Vec::<String>::new());
    cx.simulate_focus("share");
    cx.simulate_tab(true);
    assert_eq!(cx.focused().and_then(wire::Node::key), Some("after"));
    cx.simulate_tab(false);
    assert_eq!(cx.focused().and_then(wire::Node::key), Some("share"));
}

#[test]
fn a_field_names_the_list_its_arrows_walk() {
    let mut cx = TestAppContext::new();
    cx.open::<Board>();
    let wire::Node::Field { options, .. } = cx.node("name") else {
        panic!("no field");
    };
    assert_eq!(
        options.walks,
        Some(wire::ElementIdWire::Name("names".into()))
    );
}

#[derive(Default, Serialize, Deserialize)]
struct Room {
    active: usize,
    is_short: bool,
}

impl View for Room {
    const NAME: &'static str = "Room";
}

impl Render for Room {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let list = composite("room", Role::ListBox, "Messages").active(self.active, 2);
        let items = list.items();
        let links = ["first", "second"].into_iter().enumerate();
        let rows = links.map(|(at, link)| {
            let row = div().id(("message", at)).aria_label(link);
            let row = row.aria_selected(false).child(press(link));
            items.item(at, row, Role::ListBoxOption)
        });
        let rows: Vec<_> = rows.skip(usize::from(self.is_short)).collect();
        let list = list.build().children(rows);
        div().id("page").child(list).child(press("send"))
    }
}

fn tabbed(cx: &mut TestAppContext) -> Option<String> {
    cx.simulate_tab(true);
    cx.focused().and_then(wire::Node::key).map(str::to_owned)
}

#[test]
fn a_list_is_one_stop_and_its_row_the_arrows_are_on_holds_the_next() {
    let mut cx = TestAppContext::new();
    let room = cx.open::<Room>();
    cx.simulate_focus("room");
    assert_eq!(tabbed(&mut cx).as_deref(), Some("first"));
    assert_eq!(tabbed(&mut cx).as_deref(), Some("send"));

    cx.simulate_focus("first");
    cx.update(&room, |room, _, cx| {
        (room.active, room.is_short) = (1, true);
        cx.notify();
    });
    cx.run_until_parked();
    let left_to = cx.focused().and_then(wire::Node::key);
    assert_eq!(left_to, Some("room"), "its message went");
    assert_eq!(tabbed(&mut cx).as_deref(), Some("second"));
    assert_eq!(tabbed(&mut cx).as_deref(), Some("send"));
}
