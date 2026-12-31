//! Where the keys are as a picker's list goes: on what a press outside gave them to, else on its control.
use super::*;
use crate::testing::TestAppContext;
use crate::wire::Node;
use crate::{Bounds, Input, Pixels, TextField, UniformListScrollHandle};

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Form {
    title: TextField,
    search: TextField,
    is_open: bool,
    #[serde(skip)]
    over: Option<Bounds<Pixels>>,
    picked: usize,
    /// How many people a network found, where it is one that looks for them.
    found: Option<usize>,
    /// What stands beside each fixed choice's name.
    caption: Option<String>,
    #[serde(skip)]
    scroll: UniformListScrollHandle,
}

impl crate::View for Form {
    const NAME: &'static str = "Form";
    const CAPABILITIES: &'static [crate::methods::Capability] = &[crate::methods::Capability::Host];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
}

impl Form {
    fn list(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Option<PickerList> {
        let over = self.over.filter(|_| self.is_open)?;
        let closed = cx.listener(|view: &mut Self, _: &(), _, cx| {
            view.is_open = false;
            cx.notify();
        });
        let list = picker_list(
            "who",
            "Who",
            over,
            &self.search,
            &self.scroll,
            ladder,
            theme,
        );
        let list = list.on_dismiss(move |window, app| closed(&(), window, app));
        if let Some(found) = self.found {
            let people = (0..found).map(|at| format!("Person {at}"));
            let people = people.map(|name| picker_choice(name.clone(), name, |_, _| {}));
            return Some(people.fold(list.sought(true, |_, _| {}), PickerList::choice));
        }
        let choices = ["Ada", "Grace"].into_iter().enumerate();
        Some(choices.fold(list, |list, (at, name)| {
            let pick = cx.listener(move |view: &mut Self, _: &(), _, cx| {
                (view.picked, view.is_open) = (at, false);
                cx.notify();
            });
            let choice = picker_choice(name, name, move |window, app| pick(&(), window, app));
            list.choice(match &self.caption {
                Some(caption) => choice.caption(caption.clone()),
                None => choice,
            })
        }))
    }
}

impl crate::Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (ladder, theme) = (window.ladder(), Theme::light());
        let opened = cx.listener(|view: &mut Self, _: &(), _, cx| {
            view.is_open = true;
            cx.notify();
        });
        let placed = cx.listener(|view: &mut Self, over: &Bounds<Pixels>, window, cx| {
            view.over = Some(*over);
            window.focus(picker_search("who"));
            cx.notify();
        });
        let control = picker(
            "who",
            "Who",
            ["Ada", "Grace"][self.picked],
            &ladder,
            &theme,
            move |window, app| opened(&(), window, app),
        );
        let list = self.list(&ladder, &theme, cx);
        let anchor = crate::sensor("anchor", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed);
        div()
            .id("page")
            .child(Input::new("title", &self.title, "Title"))
            .child(
                picker_with(control.open(self.is_open), list)
                    .children(self.is_open.then_some(anchor)),
            )
            .child(button("make", "Make", &ladder, &theme, |_, _, _| {}))
    }
}

fn opened() -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.open::<Form>();
    cx.simulate_click("who");
    cx.simulate_bounds("anchor", (24., 120.), (420., 28.));
    cx.run_until_parked();
    assert_eq!(keys_on(&cx), Some("who-search"));
    cx
}

fn keys_on(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(Node::key)
}

#[test]
fn a_press_outside_an_open_list_keeps_the_keys_where_it_puts_them() {
    for pressed in ["title", "make"] {
        let mut cx = opened();
        cx.simulate_press(pressed);
        cx.run_until_parked();
        assert!(cx.find("who-search").is_none(), "{:?}", cx.texts());
        assert_eq!(keys_on(&cx), Some(pressed));
    }
}

#[test]
fn a_caption_takes_only_what_its_choices_name_leaves() {
    let mut cx = TestAppContext::new();
    let form = cx.open::<Form>();
    cx.update(&form, |form, _, cx| {
        form.caption = Some("●●○○○".into());
        cx.notify();
    });
    cx.simulate_click("who");
    cx.simulate_bounds("anchor", (24., 120.), (220., 28.));
    cx.run_until_parked();
    let [.., name, caption] = cx.node("Ada").children() else {
        panic!("a choice draws its name and its caption");
    };
    let look = |node: &Node| cx.styles()[node.style().expect("styled")].clone();
    assert_eq!(
        look(name).max_size.width,
        Some(gpui::relative(2. / 3.).into())
    );
    assert_eq!(look(caption).min_size.width, Some(gpui::px(0.).into()));
}

#[test]
fn a_list_its_words_narrow_stays_where_it_opened() {
    let mut cx = opened();
    let held = |cx: &TestAppContext| cx.style("who-held").min_size.height;
    let opened_at = held(&cx);
    cx.simulate_input("who-search", "nobody by this name");
    cx.run_until_parked();
    assert!(cx.find("who-none").is_some(), "{:?}", cx.texts());
    assert!(opened_at.is_some() && held(&cx) == opened_at);
}

#[test]
fn a_list_a_network_finds_stays_over_a_phones_keyboard_where_it_opened() {
    let mut cx = TestAppContext::new();
    cx.simulate_touch(true);
    let form = cx.open::<Form>();
    let finds = |cx: &mut TestAppContext, people| {
        cx.update(&form, |form, _, cx| {
            form.found = Some(people);
            cx.notify();
        });
        cx.run_until_parked();
    };
    finds(&mut cx, 2);
    cx.simulate_click("who");
    cx.simulate_bounds("anchor", (24., 120.), (420., 44.));
    cx.run_until_parked();
    let held = |cx: &TestAppContext| cx.style("who-held").min_size.height;
    let opened_at = held(&cx);
    for people in [40, 1] {
        finds(&mut cx, people);
        assert_eq!(held(&cx), opened_at, "{people} found");
    }
    assert!(opened_at.is_some());
    finds(&mut cx, 40);
    let rows = cx.style("who-rows").size.height;
    assert_eq!(rows, Some(Rems(TOUCH.control.0 * 6.).into()));
}

#[test]
fn a_list_that_goes_with_the_keys_in_it_leaves_them_to_its_control() {
    let ways: [fn(&mut TestAppContext); 4] = [
        |cx| cx.simulate_field_key("who-search", "escape"),
        |cx| cx.simulate_submit("who-search"),
        |cx| cx.simulate_press("Grace"),
        |cx| cx.simulate_mouse_down("page", gpui::MouseDownEvent::default()),
    ];
    for goes in ways {
        let mut cx = opened();
        goes(&mut cx);
        cx.run_until_parked();
        assert!(cx.find("who-search").is_none(), "{:?}", cx.texts());
        assert_eq!(keys_on(&cx), Some("who"));
    }
}
