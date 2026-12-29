//! Where the keys go when what held them is drawn no more, and where Tab goes from a control it does
//! not stop at.
use super::*;
use crate::prelude::*;

#[derive(Default, Serialize, Deserialize)]
struct Rows {
    gone: Vec<usize>,
    is_busy: bool,
    asks: bool,
}

impl View for Rows {
    const NAME: &'static str = "Rows";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}

impl Rows {
    fn press(
        &self,
        id: impl Into<crate::ElementId>,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self) + 'static,
    ) -> crate::Stateful<crate::Div> {
        let press = cx.listener(move |view, _: &ClickEvent, _, cx| {
            then(view);
            cx.notify();
        });
        let id = id.into();
        let words = id.to_string();
        crate::div()
            .id(id)
            .role(Role::Button)
            .focusable()
            .on_click(press)
            .child(words)
    }
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
        let rows = (0..3).filter(|row| !self.gone.contains(row));
        let rows: Vec<_> = rows
            .map(|row| self.press(format!("row-{row}"), cx, move |view| view.gone.push(row)))
            .collect();
        let save = match self.is_busy {
            true => crate::div()
                .id("save")
                .role(Role::Button)
                .aria_disabled(true)
                .aria_busy(true)
                .child("save"),
            false => self.press("save", cx, |view| view.is_busy = true),
        };
        let asks = self.asks.then(|| {
            let sure = self.press("sure", cx, |view| {
                view.asks = false;
                view.gone.push(1);
            });
            crate::div().id("ask").child(sure)
        });
        let asking = self.press("ask-first", cx, |view| view.asks = true);
        let screen = crate::div()
            .id("rows")
            .children(rows)
            .child(save)
            .child(asking);
        crate::modal_overlay("over", "Remove it?", screen, asks).on_dismiss(|_, _, _| {})
    }
}

fn held(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(Node::key)
}

fn opened() -> (TestAppContext, Entity<Rows>) {
    let mut cx = TestAppContext::new();
    let rows = cx.open::<Rows>();
    (cx, rows)
}

#[test]
fn a_row_that_goes_leaves_the_keys_to_the_next_and_the_last_to_the_one_before() {
    let (mut cx, _) = opened();
    cx.simulate_click("row-0");
    assert_eq!(held(&cx), Some("row-1"));
    cx.simulate_click("row-1");
    assert_eq!(held(&cx), Some("row-2"));
    cx.simulate_click("row-2");
    assert_eq!(held(&cx), Some("save"), "what stands after the rows");
}

#[test]
fn a_control_under_way_keeps_the_keys_and_tab_goes_on_from_it() {
    let (mut cx, _) = opened();
    cx.simulate_click("save");
    assert_eq!(held(&cx), Some("save"));
    cx.simulate_tab(true);
    assert_eq!(held(&cx), Some("ask-first"));
    cx.simulate_tab(false);
    assert_eq!(held(&cx), Some("row-2"), "tab does not stop at it");
}

#[test]
fn a_dialog_whose_opener_went_leaves_the_keys_where_the_opener_stood() {
    let (mut cx, rows) = opened();
    cx.simulate_focus("row-1");
    cx.update(&rows, |view, _, cx| {
        view.asks = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(held(&cx), Some("sure"));
    cx.simulate_click("sure");
    assert_eq!(held(&cx), Some("row-2"));
}

#[derive(Default, Serialize, Deserialize)]
struct Panes {
    is_made: bool,
}

impl View for Panes {
    const NAME: &'static str = "Panes";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}

impl Render for Panes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
        let make = cx.listener(|view: &mut Self, _: &ClickEvent, _, cx| {
            view.is_made = true;
            cx.notify();
        });
        let stop = |id: &'static str| {
            let stop = crate::div().id(id).role(Role::Button);
            stop.focusable().tab_stop(true).child(id)
        };
        let line = stop("line").role(Role::Splitter);
        let line = line.aria_label("Resize the list").on_key_down(|_, _, _| {});
        let list = stop("list").on_click(|_, _, _| {});
        let make = (!self.is_made).then(|| stop("make").on_click(make));
        crate::div()
            .id("panes")
            .child(list)
            .child(line)
            .children(make)
    }
}

#[test]
fn the_line_between_two_panes_is_left_no_keys() {
    let mut cx = TestAppContext::new();
    cx.open::<Panes>();
    cx.simulate_click("make");
    assert_eq!(held(&cx), Some("list"));
}
