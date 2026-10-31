//! A child entity's Back: the phone's Back goes to the deepest drawn child with somewhere to go
//! back to, then to its parent, whether the child is drawn anew or kept (`.cached()`).
use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::{AnyView, Entity, View, testing::TestAppContext};

struct Pages {
    depth: usize,
}

impl Pages {
    fn pop(&mut self, cx: &mut Context<Self>) {
        self.depth = self.depth.saturating_sub(1);
        cx.notify();
    }
}

impl Render for Pages {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let deeper = cx.listener(|pages: &mut Pages, _: &ClickEvent, _, cx| {
            pages.depth += 1;
            cx.notify();
        });
        let pressed_back = cx.listener(|pages: &mut Pages, _: &ClickEvent, _, cx| pages.pop(cx));
        let back = cx.listener(|pages: &mut Pages, _: &BackEvent, _, cx| pages.pop(cx));
        let has_somewhere_to_go_back_to = self.depth > 0;
        div()
            .id("pages")
            .when(has_somewhere_to_go_back_to, |root| {
                root.on_back(back).child(
                    div()
                        .id("pages-back")
                        .role(Role::Button)
                        .aria_label("Back")
                        .focusable()
                        .on_click(pressed_back)
                        .child("pages back"),
                )
            })
            .child(
                div()
                    .id("deeper")
                    .role(Role::Button)
                    .focusable()
                    .on_click(deeper)
                    .child(format!("page {}", self.depth)),
            )
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Shell<const CACHED: bool> {
    #[serde(skip)]
    pages: Option<Entity<Pages>>,
    #[serde(skip)]
    renders: usize,
}

impl<const CACHED: bool> Shell<CACHED> {
    fn close(&mut self, cx: &mut Context<Self>) {
        self.pages = None;
        cx.notify();
    }
}

impl<const CACHED: bool> View for Shell<CACHED> {
    const NAME: &'static str = "Shell";
}

impl<const CACHED: bool> Render for Shell<CACHED> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().id("shell").child(
            div()
                .id("again")
                .role(Role::Button)
                .focusable()
                .on_click(
                    cx.listener(|shell: &mut Shell<CACHED>, _: &ClickEvent, _, cx| {
                        shell.renders += 1;
                        cx.notify();
                    }),
                )
                .child(format!("shell drawn again {}", self.renders)),
        );
        match self.pages.clone() {
            None => root.child(
                div()
                    .id("open")
                    .role(Role::Button)
                    .focusable()
                    .on_click(
                        cx.listener(|shell: &mut Shell<CACHED>, _: &ClickEvent, _, cx| {
                            shell.pages = Some(cx.new(|_| Pages { depth: 0 }));
                            cx.notify();
                        }),
                    )
                    .child("open"),
            ),
            Some(pages) => {
                let child = match CACHED {
                    true => AnyView::from(pages).cached(),
                    false => AnyView::from(pages),
                };
                root.on_back(
                    cx.listener(|shell: &mut Shell<CACHED>, _: &BackEvent, _, cx| shell.close(cx)),
                )
                .child(
                    div()
                        .id("shell-back")
                        .role(Role::Button)
                        .aria_label("Back")
                        .focusable()
                        .on_click(cx.listener(
                            |shell: &mut Shell<CACHED>, _: &ClickEvent, _, cx| shell.close(cx),
                        ))
                        .child("shell back"),
                )
                .child(child)
            }
        }
    }
}

fn texts(cx: &TestAppContext) -> Vec<String> {
    cx.texts()
        .into_iter()
        .filter(|text| !text.starts_with("shell drawn again"))
        .collect()
}

#[test]
fn back_goes_to_the_deepest_child_with_somewhere_to_go_then_to_its_parent() {
    let mut cx = TestAppContext::new();
    cx.open::<Shell<false>>();
    assert_eq!(cx.back_handler(), None);

    cx.simulate_click("open");
    let shells = cx.back_handler();
    assert!(shells.is_some());
    assert_eq!(texts(&cx), ["shell back", "page 0"]);

    cx.simulate_click("deeper");
    cx.simulate_click("deeper");
    assert_eq!(texts(&cx), ["shell back", "pages back", "page 2"]);
    assert_ne!(cx.back_handler(), shells);

    cx.simulate_back();
    assert_eq!(texts(&cx), ["shell back", "pages back", "page 1"]);
    cx.simulate_back();
    assert_eq!(texts(&cx), ["shell back", "page 0"]);
    assert!(cx.back_handler().is_some());

    cx.simulate_back();
    assert_eq!(texts(&cx), ["open"]);
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn a_kept_child_keeps_its_back_while_its_parent_draws_again() {
    let mut cx = TestAppContext::new();
    cx.open::<Shell<true>>();
    cx.simulate_click("open");
    cx.simulate_click("deeper");
    cx.simulate_click("again");
    cx.simulate_click("again");
    assert_eq!(texts(&cx), ["shell back", "pages back", "page 1"]);

    cx.simulate_back();
    assert_eq!(texts(&cx), ["shell back", "page 0"]);
    cx.simulate_click("again");
    cx.simulate_back();
    assert_eq!(texts(&cx), ["open"]);
}
