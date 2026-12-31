mod fields_stay;
mod judged;
mod keys_left;
mod press_cancel;
mod press_kept;
mod press_over;

use super::*;
use crate::methods::Capability;
use crate::{
    ClickEvent, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    Role, StatefulInteractiveElement, Styled, Task, Window, methods::Changes, testing::Probe,
};
use futures::StreamExt;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct LiveView {
    items: usize,
    #[serde(skip)]
    task: Option<Task<()>>,
}
impl View for LiveView {
    const NAME: &'static str = "LiveView";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let mut stream = cx.host().subscribe::<Changes<Probe>>(());
        self.task = Some(cx.spawn(async move |this, cx| {
            while let Some(item) = stream.next().await {
                item.unwrap();
                this.update(cx, |view, cx| {
                    view.items += 1;
                    cx.notify();
                })
                .unwrap();
            }
        }));
    }
}
impl Render for LiveView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div().id("items").child(self.items.to_string())
    }
}

#[test]
fn a_view_that_subscribes_in_attach_keeps_its_followers_across_a_restore() {
    let mut cx = TestAppContext::new();
    let feed = cx.host().stream::<Changes<Probe>>();
    cx.open::<LiveView>();
    feed.send(None);
    cx.run_until_parked();
    assert!(cx.has_text("1"));
    let snapshot = cx.snapshot().unwrap();
    assert!(snapshot[0] >= 0x80, "a named MessagePack map, not JSON");
    feed.send(None);
    let restored = cx.restore::<LiveView>(&snapshot).unwrap();
    restored.read(|view| assert_eq!(view.items, 1));
    feed.send(None);
    cx.run_until_parked();
    restored.read(|view| assert_eq!(view.items, 2));
    assert_eq!(cx.host().requests::<Changes<Probe>>().len(), 2);
}

#[derive(Default, Serialize, Deserialize)]
struct Undeclared;
impl View for Undeclared {
    const NAME: &'static str = "Undeclared";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.host().log("hello");
        Self
    }
}
impl Render for Undeclared {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div()
    }
}

#[test]
#[should_panic(expected = "undeclared_capability")]
fn a_method_the_manifest_leaves_out_fails_the_test() {
    TestAppContext::new().open::<Undeclared>();
}

#[derive(Default, Serialize, Deserialize)]
struct Nameless;
impl View for Nameless {
    const NAME: &'static str = "Nameless";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Nameless {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div()
            .id("nameless")
            .role(crate::Role::Button)
            .focusable()
            .on_click(|_, _, _| {})
    }
}

#[test]
#[should_panic(expected = "Unnamed at nameless")]
fn every_frame_a_view_sends_is_audited() {
    TestAppContext::new().open::<Nameless>();
}

#[derive(Default, Serialize, Deserialize)]
struct Nested;
impl View for Nested {
    const NAME: &'static str = "Nested";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Nested {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        (0..=crate::wire::MAX_DEPTH).fold(crate::div().child("leaf"), |inner, _| {
            crate::div().child(inner)
        })
    }
}

#[test]
#[should_panic(expected = "the host would cut this frame")]
fn a_frame_the_host_would_cut_fails_its_test() {
    TestAppContext::new().open::<Nested>();
}

#[derive(Default, Serialize, Deserialize)]
struct Card {
    stop: Stop,
    heard: Vec<String>,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
enum Stop {
    #[default]
    Nothing,
    Consumes,
    Occludes,
    Dialog,
    Toolbar,
}
impl View for Card {
    const NAME: &'static str = "Card";
}
impl Render for Card {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
        let delete = crate::div()
            .id("delete")
            .role(Role::Button)
            .focusable()
            .on_click(cx.listener(|card: &mut Self, _: &ClickEvent, _, cx| {
                card.heard.push("delete".into());
                cx.notify();
            }))
            .child("Delete");
        crate::div()
            .id("card")
            .resource("duck://chat/general")
            .role(Role::Group)
            .aria_label("Card")
            .focusable()
            .on_click(cx.listener(|card: &mut Self, _: &ClickEvent, _, cx| {
                card.heard.push("card".into());
                cx.notify();
            }))
            .child("Card")
            .child(match self.stop {
                Stop::Nothing => delete.into_any_element(),
                Stop::Consumes => delete.consumes_click().into_any_element(),
                Stop::Occludes => delete.absolute().occlude().into_any_element(),
                Stop::Dialog => {
                    crate::modal_overlay("dialog", "Delete?", crate::div(), Some(delete))
                        .into_any_element()
                }
                Stop::Toolbar => crate::div()
                    .id("toolbar")
                    .consumes_click()
                    .child(delete)
                    .into_any_element(),
            })
    }
}

#[test]
fn a_click_reaches_the_nodes_around_it_until_one_consumes_it() {
    let mut cx = TestAppContext::new();
    let card = cx.open::<Card>();
    for (stop, heard) in [
        (Stop::Nothing, &["delete", "card"][..]),
        (Stop::Consumes, &["delete"]),
        (Stop::Occludes, &["delete"]),
        (Stop::Dialog, &["delete"]),
    ] {
        cx.update(&card, |view, _, cx| {
            view.stop = stop;
            view.heard.clear();
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_click("delete");
        card.read(|view| assert_eq!(view.heard, heard));
    }
}

#[test]
fn a_press_with_the_key_held_on_what_says_its_address_is_the_hosts() {
    let keys = [
        (true, crate::Modifiers::command()),
        (false, crate::Modifiers::control()),
    ];
    for (command_keys, held) in keys {
        let mut cx = TestAppContext::new();
        let card = cx.open::<Card>();
        cx.simulate_command_keys(command_keys);
        cx.simulate_click_with("card", held);
        assert_eq!(cx.opened_by_the_host(), ["duck://chat/general"]);
        card.read(|view| assert!(view.heard.is_empty(), "{:?}", view.heard));
        cx.simulate_click_with("delete", held);
        assert_eq!(cx.opened_by_the_host().len(), 2, "it goes on to the card");
        cx.update(&card, |view, _, cx| {
            view.stop = Stop::Consumes;
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_click_with("delete", held);
        assert_eq!(cx.opened_by_the_host().len(), 2, "a control keeps its own");
        cx.simulate_click_with("card", crate::Modifiers::shift());
        card.read(|view| assert_eq!(view.heard, ["delete", "delete", "card"]));
    }
}

#[test]
#[should_panic(expected = "consumes a click it does not take")]
fn a_click_consumed_where_no_click_is_taken_fails_the_test() {
    let mut cx = TestAppContext::new();
    let card = cx.open::<Card>();
    cx.update(&card, |view, _, cx| {
        view.stop = Stop::Toolbar;
        cx.notify();
    });
    cx.run_until_parked();
}

type Framed = crate::Stateful<crate::Div>;
#[derive(Default, Serialize, Deserialize)]
struct Boxed {
    #[serde(skip)]
    stands: Option<fn(Framed) -> crate::AnyElement>,
}
impl View for Boxed {
    const NAME: &'static str = "Boxed";
}
impl Render for Boxed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        let boxed = crate::div().id("boxed").child("Words");
        crate::div().children(self.stands.map(|stands| stands(boxed)))
    }
}

fn boxed_frame(stands: fn(Framed) -> crate::AnyElement) {
    let mut cx = TestAppContext::new();
    let boxed = cx.open::<Boxed>();
    cx.update(&boxed, |view, _, cx| {
        view.stands = Some(stands);
        cx.notify();
    });
    cx.run_until_parked();
}

fn in_what_scrolls(row: Framed) -> crate::AnyElement {
    let page = crate::div().id("page").overflow_y_scroll();
    page.child(row).into_any_element()
}

fn dialog_over(base: Framed, dialog: Framed) -> crate::AnyElement {
    crate::modal_overlay("over", "Dialog", base, Some(dialog)).into_any_element()
}

#[test]
fn a_box_may_keep_the_press_and_what_floats_the_wheel_too() {
    boxed_frame(|boxed| in_what_scrolls(boxed.block_mouse_except_scroll()));
    boxed_frame(|boxed| in_what_scrolls(boxed.absolute().occlude()));
    boxed_frame(|boxed| dialog_over(crate::div().id("base"), boxed.occlude()));
}

#[test]
#[should_panic(expected = "row > boxed")]
fn a_box_in_the_flow_that_keeps_the_wheel_fails_its_test_with_nothing_that_scrolls() {
    boxed_frame(|boxed| {
        let row = crate::div().id("row").child(boxed.occlude());
        row.into_any_element()
    });
}

#[test]
#[should_panic(expected = "over > boxed")]
fn a_box_under_a_dialog_that_keeps_the_wheel_fails_its_test() {
    boxed_frame(|boxed| dialog_over(boxed.occlude(), crate::div().id("dialog")));
}

#[test]
#[should_panic(expected = "page > menu > boxed")]
fn a_box_in_a_menu_that_scrolls_fails_its_test_where_it_keeps_the_wheel() {
    boxed_frame(|boxed| {
        let menu = crate::div().id("menu").absolute().overflow_y_scroll();
        in_what_scrolls(menu.child(boxed.occlude()))
    });
}

#[derive(Default, Serialize, Deserialize)]
struct Twins;
impl View for Twins {
    const NAME: &'static str = "Twins";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Twins {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div()
            .child(crate::div().id(1usize))
            .child(crate::div().id(1usize))
    }
}

#[test]
#[should_panic(
    expected = "the host refuses this frame: Container at [1]: duplicate typed element identity \
                among siblings: 1 twice under the root"
)]
fn every_frame_is_held_to_the_host_sanitizer() {
    TestAppContext::new().open::<Twins>();
}

#[derive(Default, Serialize, Deserialize)]
struct NamelessTip;
impl View for NamelessTip {
    const NAME: &'static str = "NamelessTip";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for NamelessTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div()
            .id("target")
            .child("Target")
            .tooltip(|_, cx| cx.new(|_| Nameless).into())
    }
}

#[test]
#[should_panic(expected = "Unnamed at nameless")]
fn a_tooltip_the_host_draws_is_audited() {
    let mut cx = TestAppContext::new();
    cx.open::<NamelessTip>();
    cx.simulate_hover("target", true);
}

#[derive(Default, Serialize, Deserialize)]
struct Rows;
impl View for Rows {
    const NAME: &'static str = "Rows";
}
impl Render for Rows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::uniform_list("rows", 100, |range, _, _| {
            range
                .map(|row| crate::div().id(row).child(format!("row {row}")))
                .collect::<Vec<_>>()
        })
    }
}

fn rows(rows: impl Iterator<Item = usize>) -> Vec<String> {
    rows.map(|row| format!("row {row}")).collect()
}

#[test]
fn a_uniform_list_shows_the_rows_its_viewport_shows() {
    let mut cx = TestAppContext::new();
    cx.open::<Rows>();
    let row = f32::from(crate::design::size::ROW.to_pixels(cx.rem_size()));
    let screen = (super::VIEWPORT.1 / row).ceil() as usize + crate::list::MARGIN_ROWS;
    assert_eq!(cx.texts(), rows(0..screen));
    cx.simulate_viewport(10);
    assert_eq!(cx.texts(), rows(0..screen), "rows the window holds already");
    cx.simulate_range("rows", 40..50);
    let margin = crate::list::MARGIN_ROWS;
    assert_eq!(
        cx.texts(),
        rows(std::iter::once(0).chain(40 - margin..50 + margin))
    );
}

#[derive(Default, Serialize, Deserialize)]
struct Keys {
    heard: Vec<String>,
}
impl Keys {
    fn hear(
        at: &'static str,
    ) -> impl Fn(&mut Self, &KeyDownEvent, &mut Window, &mut Context<Self>) {
        move |view, event, _, cx| {
            view.heard.push(format!("{at} {}", event.keystroke.key));
            cx.notify();
        }
    }
}
impl View for Keys {
    const NAME: &'static str = "Keys";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}
impl Render for Keys {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div()
            .id("pane")
            .role(Role::Group)
            .aria_label("Pane")
            .capture_key_down(cx.listener(Self::hear("pane capture")))
            .on_key_down(cx.listener(Self::hear("pane")))
            .child(
                crate::div()
                    .id("list")
                    .role(Role::ListBox)
                    .aria_label("Rows")
                    .focusable()
                    .on_key_down(cx.listener(Self::hear("list")))
                    .child("row"),
            )
            .child(
                crate::div()
                    .id("other")
                    .role(Role::Button)
                    .focusable()
                    .on_click(|_: &ClickEvent, _, _| {})
                    .child("Other"),
            )
            .child(
                crate::div()
                    .id("jump")
                    .role(Role::Button)
                    .focusable()
                    .on_click(|_: &ClickEvent, window, _| window.focus("list"))
                    .child("Jump"),
            )
            .child(
                crate::div()
                    .id("note")
                    .child(format!("{} keys", self.heard.len())),
            )
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Owned {
    heard: Vec<String>,
}
impl Owned {
    fn hear(
        at: &'static str,
    ) -> impl Fn(&mut Self, &KeyDownEvent, &mut Window, &mut Context<Self>) {
        move |view, event, window, cx| {
            let from = match window.key_from_inside() {
                true => "inside",
                false => "here",
            };
            view.heard
                .push(format!("{at} {} {from}", event.keystroke.key));
            cx.notify();
        }
    }
}
impl View for Owned {
    const NAME: &'static str = "Owned";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}
impl Render for Owned {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div()
            .id("room")
            .role(Role::Group)
            .aria_label("Room")
            .on_key_down(cx.listener(Self::hear("room")))
            .child(
                crate::div()
                    .id("grid")
                    .role(Role::Group)
                    .aria_label("Messages")
                    .focusable()
                    .consumes_own_keys(["e"])
                    .on_key_down(cx.listener(Self::hear("grid")))
                    .child(
                        crate::div()
                            .id("reply")
                            .role(Role::Group)
                            .aria_label("Reply")
                            .focusable()
                            .on_key_down(cx.listener(Self::hear("reply")))
                            .child("reply"),
                    ),
            )
    }
}

#[test]
fn a_key_from_inside_says_so_and_passes_a_node_that_consumes_it_only_as_its_own() {
    let mut cx = TestAppContext::new();
    let owned = cx.open::<Owned>();
    cx.simulate_focus("reply");
    cx.simulate_key_down("reply", "e");
    owned.read(|view| {
        assert_eq!(
            view.heard,
            ["reply e here", "grid e inside", "room e inside"]
        )
    });
    cx.simulate_focus("grid");
    cx.simulate_key_down("grid", "e");
    owned.read(|view| assert_eq!(view.heard[3..], ["grid e here"]));
}

#[test]
#[should_panic(
    expected = "the host refuses this key: \"list\" is not on the focus path (nothing has focus)"
)]
fn a_key_at_a_node_nothing_focused_is_refused() {
    let mut cx = TestAppContext::new();
    cx.open::<Keys>();
    cx.simulate_key_down("list", "down");
}

#[test]
#[should_panic(expected = "\"list\" is not on the focus path (focus is at \"other\")")]
fn a_key_at_a_sibling_of_the_focused_node_is_refused() {
    let mut cx = TestAppContext::new();
    cx.open::<Keys>();
    cx.simulate_click("other");
    cx.simulate_key_down("list", "down");
}

#[test]
fn keys_go_down_the_focus_path_and_back_up_it() {
    let mut cx = TestAppContext::new();
    let keys = cx.open::<Keys>();
    cx.simulate_focus("list");
    cx.simulate_key_down("list", "down");
    keys.read(|view| assert_eq!(view.heard, ["pane capture down", "list down", "pane down"]));
    cx.simulate_click("other");
    assert_eq!(cx.focused().and_then(Node::key), Some("other"));
    cx.simulate_key_down("pane", "escape");
    keys.read(|view| assert_eq!(view.heard[3..], ["pane capture escape", "pane escape"]));
    cx.simulate_click("jump");
    assert_eq!(cx.focused().and_then(Node::key), Some("list"));
}

#[test]
#[should_panic(expected = "\"note\" cannot hold focus")]
fn a_node_that_cannot_hold_focus_is_not_focused() {
    let mut cx = TestAppContext::new();
    cx.open::<Keys>();
    cx.simulate_focus("note");
}

#[derive(Default, Serialize, Deserialize)]
struct Dialog {
    open: bool,
}
impl View for Dialog {
    const NAME: &'static str = "Dialog";
}
impl Render for Dialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
        let open = cx.listener(|view: &mut Self, _: &ClickEvent, _, cx| {
            view.open = true;
            cx.notify();
        });
        let base = crate::div()
            .id("screen")
            .role(Role::Button)
            .focusable()
            .on_click(open)
            .child("Open");
        let modal = self.open.then(|| {
            crate::div()
                .id("card")
                .child(crate::div().child("Sure?"))
                .child(
                    crate::div()
                        .id("confirm")
                        .role(Role::Button)
                        .focusable()
                        .on_click(|_: &ClickEvent, _, _| {})
                        .child("Confirm"),
                )
        });
        crate::modal_overlay("dialog", "Confirm", base, modal).on_dismiss(cx.listener(
            |view: &mut Self, _: &(), _, cx| {
                view.open = false;
                cx.notify();
            },
        ))
    }
}

#[test]
fn a_dialog_that_opens_takes_the_keyboard() {
    let mut cx = TestAppContext::new();
    cx.open::<Dialog>();
    cx.simulate_click("screen");
    assert_eq!(cx.focused().and_then(Node::key), Some("confirm"));
}

#[test]
fn a_dialog_that_opens_under_a_finger_keeps_the_keyboard_on_itself() {
    let mut cx = TestAppContext::new();
    cx.simulate_touch(true);
    cx.open::<Dialog>();
    cx.simulate_click("screen");
    assert_eq!(cx.focused().and_then(Node::key), Some("dialog"));
    cx.simulate_tab(true);
    assert_eq!(cx.focused().and_then(Node::key), Some("confirm"));
}

#[test]
fn escape_dismisses_a_dialog_that_holds_the_keyboard_itself() {
    let mut cx = TestAppContext::new();
    cx.simulate_touch(true);
    cx.open::<Dialog>();
    cx.simulate_click("screen");
    cx.simulate_key_down("dialog", "escape");
    assert!(cx.find("confirm").is_none());
    assert_eq!(
        cx.focused().and_then(Node::key),
        Some("screen"),
        "what held it as the dialog opened"
    );
}

#[derive(Default, Serialize, Deserialize)]
struct Notice {
    open: bool,
}
impl View for Notice {
    const NAME: &'static str = "Notice";
}
impl Render for Notice {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
        let open = cx.listener(|view: &mut Self, _: &ClickEvent, _, cx| {
            view.open = true;
            cx.notify();
        });
        let base = crate::div()
            .id("screen")
            .role(Role::Button)
            .focusable()
            .on_click(open)
            .child("Open");
        let modal = (self.open).then(|| crate::div().id("card").child("Copying"));
        crate::modal_overlay("dialog", "Copying", base, modal)
    }
}

#[test]
fn a_dialog_with_no_tab_stop_keeps_the_keyboard_as_tab_is_pressed() {
    let mut cx = TestAppContext::new();
    cx.open::<Notice>();
    cx.simulate_click("screen");
    for forward in [true, false] {
        cx.simulate_tab(forward);
        assert_eq!(cx.focused().and_then(Node::key), Some("dialog"));
    }
}

#[test]
fn tab_stays_in_an_open_dialog() {
    let mut cx = TestAppContext::new();
    cx.open::<Dialog>();
    cx.simulate_tab(true);
    assert_eq!(cx.focused().and_then(Node::key), Some("screen"));
    cx.simulate_click("screen");
    assert_eq!(cx.focused().and_then(Node::key), Some("confirm"));
    for forward in [true, false] {
        cx.simulate_tab(forward);
        assert_eq!(
            cx.focused().and_then(Node::key),
            Some("confirm"),
            "the dialog's one stop, not the screen"
        );
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Moves;
impl View for Moves {
    const NAME: &'static str = "Moves";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}
impl Render for Moves {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        let press = |id: &'static str, then: fn(&mut Window)| {
            crate::div()
                .id(id)
                .role(Role::Button)
                .focusable()
                .on_click(move |_: &ClickEvent, window, _| then(window))
                .child(id)
        };
        crate::div()
            .id("moves")
            .child(press("next", |window| window.focus_next()))
            .child(press("back", |window| window.focus_prev()))
            .child(press("rows", |window| window.focus("table")))
            .child(crate::uniform_list("table", 3, |range, _, _| {
                range
                    .map(|row| crate::div().id(row).child(format!("row {row}")))
                    .collect()
            }))
    }
}

#[test]
fn focus_next_and_prev_move_as_tab_does() {
    let mut cx = TestAppContext::new();
    cx.open::<Moves>();
    cx.simulate_click("next");
    assert_eq!(cx.focused().and_then(Node::key), Some("back"));
    cx.simulate_click("back");
    assert_eq!(cx.focused().and_then(Node::key), Some("next"));
}

#[test]
#[should_panic(expected = "it focuses a container or a field")]
fn a_focus_on_a_uniform_list_is_refused() {
    let mut cx = TestAppContext::new();
    cx.open::<Moves>();
    cx.simulate_click("rows");
}

#[derive(Default, Serialize, Deserialize)]
struct Fanout {
    answers: usize,
    #[serde(skip)]
    asks: Vec<Task<()>>,
}
impl View for Fanout {
    const NAME: &'static str = "Fanout";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        for n in 0..300 {
            let ask = cx.host().ask::<crate::methods::HostRandom>(n);
            self.asks.push(cx.spawn(async move |this, cx| {
                ask.await.unwrap();
                this.update(cx, |view, cx| {
                    view.answers += 1;
                    cx.notify();
                })
                .unwrap();
            }));
        }
    }
}
impl Render for Fanout {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        crate::div().child(self.answers.to_string())
    }
}

#[test]
fn three_hundred_asks_go_out_in_one_frame_and_every_one_is_answered() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<crate::methods::HostRandom>(|length| Ok(vec![1; length as usize]));
    let fanout = cx.open::<Fanout>();
    let sent: Vec<_> = cx.reports().iter().map(|tick| tick.requests).collect();
    assert_eq!(sent.first(), Some(&300));
    assert_eq!(sent.iter().sum::<usize>(), 300);
    fanout.read(|view| assert_eq!(view.answers, 300));
    let asked = cx.host().requests::<crate::methods::HostRandom>();
    assert_eq!(asked.first(), Some(&0));
    assert_eq!(asked.last(), Some(&299));
}

#[test]
fn a_tick_reports_what_it_rendered_and_sent() {
    let mut cx = TestAppContext::new();
    cx.open::<Keys>();
    let first = cx.reports()[0];
    assert!(first.rendered && first.patches == 0 && first.bytes > 0);
    assert_eq!(first.nodes, cx.root().count());
    assert!(first.lowered > 0, "a first frame lowers the tree");
    let quiet = cx.tick(Vec::new());
    assert!(!quiet.rendered && quiet.patches == 0 && !quiet.busy);
    assert_eq!(
        quiet.lowered, 0,
        "a tick that renders nothing lowers nothing"
    );
    cx.simulate_focus("list");
    cx.simulate_key_down("list", "down");
    let key = cx.reports()[0];
    assert!(key.rendered && key.patches > 0 && key.bytes < first.bytes);
}

#[derive(Default, Serialize, Deserialize)]
struct Note {
    text: crate::TextField,
    #[serde(skip)]
    heard: Vec<(Option<std::ops::Range<usize>>, String)>,
}
impl View for Note {
    const NAME: &'static str = "Note";
}
impl Render for Note {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
        let heard = cx.listener(|note: &mut Self, change: &wire::TextChange, _, _| {
            let edit = change.edit.map(|edit| edit.range.range());
            note.heard.push((edit, change.text.clone()));
        });
        let again = cx.listener(|note: &mut Self, _: &ClickEvent, _, cx| {
            note.text.reset("new");
            cx.notify();
        });
        crate::div()
            .child(crate::Input::new("note", &self.text, "Note").on_change(heard))
            .child(
                crate::div()
                    .id("again")
                    .role(Role::Button)
                    .focusable()
                    .on_click(again)
                    .child("Start over"),
            )
    }
}

#[test]
fn a_new_generation_replaces_the_hosts_text_and_the_view_hears_it() {
    let mut cx = TestAppContext::new();
    let note = cx.open::<Note>();
    cx.simulate_input("note", "typed");
    cx.simulate_click("again");
    cx.simulate_input("note", "new!");
    note.read(|note| {
        assert_eq!(
            note.heard,
            [
                (Some(0..0), "typed".into()),
                (None, "new".into()),
                (Some(3..3), "new!".into()),
            ]
        );
        assert_eq!(note.text.state().revision, 3);
    });
}

#[derive(Default, Serialize, Deserialize)]
struct Carried {
    heard: Vec<String>,
}
impl View for Carried {
    const NAME: &'static str = "Carried";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
}
impl Render for Carried {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
        let hears = |by: &'static str| {
            cx.listener(move |view: &mut Self, _: &gpui::MouseDownEvent, _, cx| {
                view.heard.push(by.to_owned());
                cx.notify();
            })
        };
        let handle = crate::resize_handle("carried", crate::div().id("name").child("Call"))
            .role(Role::Button)
            .aria_label("Call")
            .focusable()
            .on_click(|_, _, _| {})
            .on_key_down(|_, _, _| {})
            .on_mouse_down(gpui::MouseButton::Left, hears("left"))
            .on_mouse_down(gpui::MouseButton::Right, hears("right"));
        crate::div()
            .id("under")
            .role(Role::Group)
            .aria_label("Friday")
            .on_mouse_down(gpui::MouseButton::Right, hears("under"))
            .child(handle)
    }
}

#[test]
fn a_handle_and_what_lies_under_it_hear_no_button_but_the_left_one() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<Carried>();
    for button in [gpui::MouseButton::Right, gpui::MouseButton::Left] {
        for name in ["carried", "name"] {
            let press = gpui::MouseDownEvent {
                button,
                ..Default::default()
            };
            cx.simulate_mouse_down(name, press);
        }
    }
    view.read(|view| assert_eq!(view.heard, ["left", "left"]));
}
