use super::*;
use futures::StreamExt;
use gpui::{Image, ImageFormat};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use crate::testing::TestAppContext;
use crate::wire::Event;

#[derive(Default, Serialize, Deserialize)]
struct Probe {
    received: Vec<String>,
    #[serde(skip)]
    streams: Vec<Task<()>>,
}
impl Probe {
    fn watch(&mut self, cx: &mut Context<Self>, kind: &'static str) {
        let asked = wire::methods::MethodKind {
            name: kind,
            since: 1,
        };
        let mut stream = cx.host().raw_subscribe(asked, &[]);
        self.streams.push(cx.spawn(async move |this, cx| {
            while let Some(reply) = stream.next().await {
                reply.unwrap();
                if this
                    .update(cx, |view, cx| {
                        view.received.push(kind.into());
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
}
impl View for Probe {
    const NAME: &'static str = "Probe";
    const CAPABILITIES: &'static [wire::methods::Capability] = &[wire::methods::Capability::Host];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.watch(cx, "visible");
        self.watch(cx, "data");
    }
}
impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let press = cx.listener(|view, _: &ClickEvent, _, cx| {
            view.received.push("press".into());
            cx.notify();
        });
        div()
            .id("press")
            .role(crate::Role::Button)
            .focusable()
            .on_click(press)
            .child(self.received.len().to_string())
    }
}
fn response(id: u64, done: bool) -> wire::Event {
    wire::Event::Response {
        id,
        result: Ok(Vec::new()),
        done,
    }
}
fn opened<V: View>() -> (TestAppContext, Entity<V>) {
    let mut cx = TestAppContext::new();
    let view = cx.open::<V>();
    (cx, view)
}

#[test]
fn held_streams_remain_open_and_dropping_tasks_cancels_them() {
    let (mut cx, probe) = opened::<Probe>();
    let first = cx.last_frame().requests.clone();
    assert_eq!(first.len(), 2);
    let id = first[0].id;
    cx.tick(vec![]);
    assert!(cx.last_frame().requests.is_empty());
    cx.tick(vec![response(id, false)]);
    probe.read(|view| assert_eq!(view.received, ["visible"]));
    assert!(
        cx.snapshot().is_ok(),
        "held streams can be restored independently"
    );
    cx.update(&probe, |view, _, cx| {
        view.streams.clear();
        view.watch(cx, "replacement");
    });
    cx.tick(vec![]);
    let frame = cx.last_frame();
    assert_eq!(frame.cancels.len(), 2);
    assert!(frame.cancels.contains(&id));
    assert_eq!(frame.requests.len(), 1);
    assert_eq!(frame.requests[0].kind, "replacement");
}

#[test]
fn a_view_mid_write_hands_its_state_over_and_its_restore_asks_again_for_what_it_follows() {
    use wire::methods::{HostRandom, Method};
    let (mut cx, _) = opened::<Probe>();
    cx.host().never::<HostRandom>();
    cx.app_mut()
        .spawn(async move |cx| {
            cx.host().ask::<HostRandom>(4).await.unwrap();
        })
        .detach();
    cx.tick(vec![]);
    let snapshot = cx
        .snapshot()
        .expect("a view mid-write hands its state over");
    assert!(cx.restore::<Probe>(&[]).is_err());
    assert_eq!(cx.snapshot().unwrap(), snapshot);
    cx.restore::<Probe>(&snapshot).unwrap();
    let asked: Vec<String> = cx
        .last_frame()
        .requests
        .iter()
        .map(|request| request.kind.clone())
        .collect();
    assert_eq!(asked.len(), 2, "attach follows again: {asked:?}");
    assert!(!asked.iter().any(|kind| kind == HostRandom::KIND));
}

#[test]
fn stream_updates_follow_response_order_instead_of_spawn_order() {
    let (mut cx, probe) = opened::<Probe>();
    let requests = cx.last_frame().requests.clone();
    for order in [["data", "visible"], ["visible", "data"]] {
        cx.update(&probe, |view, _, cx| {
            view.received.clear();
            cx.notify();
        });
        let events = order
            .iter()
            .map(|kind| {
                response(
                    requests
                        .iter()
                        .find(|request| request.kind == *kind)
                        .unwrap()
                        .id,
                    false,
                )
            })
            .collect();
        cx.tick(events);
        probe.read(|view| assert_eq!(view.received, order));
    }
}

#[test]
fn unchanged_frames_preserve_listener_tables_and_resync_renders() {
    let (mut cx, probe) = opened::<Probe>();
    assert!(cx.last_frame().root.is_some());
    cx.tick(vec![]);
    let renders = cx.renders();
    for _ in 0..3 {
        cx.tick(vec![]);
        assert!(cx.last_frame().unchanged);
    }
    assert_eq!(cx.renders(), renders);
    cx.simulate_click("press");
    assert!(cx.reports()[0].rendered && cx.reports()[0].patches > 0);
    probe.read(|view| assert_eq!(view.received, ["press"]));
    let renders = cx.renders();
    cx.tick(vec![Event::Resync]);
    assert!(cx.last_frame().root.is_some());
    assert_eq!(cx.renders(), renders + 1);
}

#[test]
fn two_views_on_one_thread_have_independent_hosts() {
    let (mut first, first_probe) = opened::<Probe>();
    let (mut second, second_probe) = opened::<Probe>();
    let first_requests = first.last_frame().requests.clone();
    let second_requests = second.last_frame().requests.clone();
    assert_eq!(first_requests.len(), 2);
    assert_eq!(second_requests.len(), 2);
    assert_eq!(
        first_requests[0].id, second_requests[0].id,
        "each host starts its own ID sequence"
    );
    first.tick(vec![response(first_requests[0].id, false)]);
    second.tick(vec![]);
    first_probe.read(|view| assert_eq!(view.received, ["visible"]));
    second_probe.read(|view| assert!(view.received.is_empty()));
    first.app_mut().host().log("only first");
    second.tick(vec![]);
    assert!(second.last_frame().requests.is_empty());
    first.tick(vec![]);
    let frame = first.last_frame();
    assert_eq!(frame.requests.len(), 1);
    assert_eq!(
        frame.requests[0].payload,
        crate::wire::encode(&"only first")
    );
}

#[test]
fn tasks_are_awaitable_drop_cancels_and_detach_runs() {
    let (mut cx, _) = opened::<Probe>();
    let app = cx.app_mut();
    let order = Rc::new(RefCell::new(Vec::new()));
    let child_order = order.clone();
    let child = app.spawn(async move |_| {
        child_order.borrow_mut().push(1);
        3
    });
    let parent_order = order.clone();
    let parent = app.spawn(async move |_| {
        let value = child.await;
        parent_order.borrow_mut().push(value);
        value + 1
    });
    let canceled_order = order.clone();
    drop(app.spawn(async move |_| {
        canceled_order.borrow_mut().push(99);
    }));
    let detached_order = order.clone();
    app.spawn(async move |_| {
        detached_order.borrow_mut().push(5);
    })
    .detach();
    cx.tick(vec![]);
    assert_eq!(futures::executor::block_on(parent), 4);
    assert_eq!(*order.borrow(), vec![1, 3, 5]);
}

#[derive(Default, Serialize, Deserialize)]
struct UniformProbe;

impl View for UniformProbe {
    const NAME: &'static str = "UniformProbe";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}

impl Render for UniformProbe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        uniform_list("rows", 2_000, |range, _, _| {
            range
                .map(|index| {
                    div()
                        .id(format!("row-{index}"))
                        .child(format!("row {index}"))
                })
                .collect::<Vec<_>>()
        })
    }
}

fn uniform_rows(cx: &TestAppContext) -> (usize, Vec<u32>, usize) {
    match cx.root() {
        wire::Node::UniformList {
            count,
            indices,
            children,
            ..
        } => (*count, indices.clone(), children.len()),
        node => panic!("expected uniform list, got {node:?}"),
    }
}

#[test]
fn uniform_list_lowers_a_screenful_before_the_host_asks_and_grows_to_what_it_shows() {
    let (mut cx, _) = opened::<UniformProbe>();
    let (count, indices, children) = uniform_rows(&cx);
    assert_eq!(count, 2_000);
    let row = f32::from(crate::design::size::ROW.to_pixels(cx.rem_size()));
    let rows = (crate::testing::VIEWPORT.1 / row).ceil() as usize;
    let margin = crate::list::MARGIN_ROWS as u32;
    let first: Vec<u32> = (0..rows as u32 + margin).collect();
    assert_eq!(indices, first, "the viewport's rows and a margin past them");
    assert_eq!(children, indices.len());
    let renders = cx.renders();
    cx.simulate_range("rows", 0..rows);
    assert!(cx.last_frame().unchanged, "the rows shown are held already");
    assert_eq!(cx.renders(), renders);

    cx.simulate_range("rows", 1_000..1_020);
    let (_, indices, children) = uniform_rows(&cx);
    assert_eq!(children, indices.len());
    assert_eq!(
        indices.first(),
        Some(&0),
        "the measurement row is always sent"
    );
    assert_eq!(
        &indices[1..],
        (1_000 - margin..1_020 + margin).collect::<Vec<_>>(),
        "the rows shown with a margin past each edge"
    );

    cx.simulate_range("rows", 1_005..1_025);
    assert!(
        cx.last_frame().unchanged,
        "a range inside the window does not rerender"
    );

    cx.simulate_range("rows", 0..u32::MAX as usize);
    let (_, indices, _) = uniform_rows(&cx);
    assert_eq!(indices.len(), 2_000);
    assert_eq!(
        indices.last().copied(),
        Some(1_999),
        "the window's last row is sent, the measurement row inside it"
    );
}

thread_local! {
    static PAINTED: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[derive(Default, Serialize, Deserialize)]
struct CountedRows;

impl View for CountedRows {
    const NAME: &'static str = "CountedRows";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}

impl Render for CountedRows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        uniform_list("rows", 2_000, |range, _, _| {
            range
                .map(|index| {
                    PAINTED.with(|painted| painted.borrow_mut().push(index));
                    div()
                        .id(format!("row-{index}"))
                        .child(format!("row {index}"))
                })
                .collect::<Vec<_>>()
        })
    }
}

#[test]
fn a_uniform_list_paints_each_row_it_sends_once() {
    let painted = || PAINTED.with(|painted| std::mem::take(&mut *painted.borrow_mut()));
    painted();
    let (mut cx, _) = opened::<CountedRows>();
    let rows = painted();
    let (_, indices, _) = uniform_rows(&cx);
    assert_eq!(
        rows,
        indices
            .iter()
            .map(|index| *index as usize)
            .collect::<Vec<_>>()
    );
    cx.simulate_range("rows", 1_000..1_020);
    let rows = painted();
    let (_, indices, _) = uniform_rows(&cx);
    assert_eq!(rows.iter().filter(|index| **index == 0).count(), 1);
    assert_eq!(
        rows.len(),
        indices.len(),
        "far down: the window and the measurement row"
    );
}

#[test]
fn a_uniform_list_whose_rows_come_back_holds_a_screenful_again() {
    #[derive(Default, Serialize, Deserialize)]
    struct Filtered {
        count: usize,
    }
    impl View for Filtered {
        const NAME: &'static str = "Filtered";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self { count: 300 }
        }
    }
    impl Render for Filtered {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            uniform_list("rows", self.count, |range, _, _| {
                range
                    .map(|index| {
                        div()
                            .id(format!("row-{index}"))
                            .child(format!("row {index}"))
                    })
                    .collect::<Vec<_>>()
            })
        }
    }
    let (mut cx, view) = opened::<Filtered>();
    let (_, before, _) = uniform_rows(&cx);
    assert!(before.len() > 20);
    cx.update(&view, |view, _, cx| {
        view.count = 1;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(uniform_rows(&cx).1, [0]);
    cx.update(&view, |view, _, cx| {
        view.count = 300;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(uniform_rows(&cx).1, before);
}

#[derive(Default, Serialize, Deserialize)]
struct Scrolled {
    #[serde(skip)]
    scroll: UniformListScrollHandle,
}

impl View for Scrolled {
    const NAME: &'static str = "Scrolled";
}

impl Render for Scrolled {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        uniform_list("rows", 2_000, |range, _, _| {
            range
                .map(|index| {
                    div()
                        .id(format!("row-{index}"))
                        .child(format!("row {index}"))
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(&self.scroll)
    }
}

fn scrolled_to(
    cx: &mut TestAppContext,
    view: &Entity<Scrolled>,
    index: usize,
    strategy: gpui::ScrollStrategy,
) -> Vec<u32> {
    cx.update(view, |view, _, cx| {
        view.scroll.scroll_to_item(index, strategy);
        cx.notify();
    });
    cx.run_until_parked();
    uniform_rows(cx).1
}

fn missing(rows: &[u32], shown: Range<u32>) -> Vec<u32> {
    shown.filter(|row| !rows.contains(row)).collect()
}

#[test]
fn a_uniform_list_lowers_the_row_it_is_scrolled_to_in_the_same_frame() {
    let (mut cx, view) = opened::<Scrolled>();
    let (_, before, _) = uniform_rows(&cx);
    assert!(!before.contains(&1_500));
    let indices = scrolled_to(&mut cx, &view, 1_500, gpui::ScrollStrategy::Nearest);
    assert!(indices.contains(&1_500), "{indices:?}");
    let wire::Node::UniformList {
        scroll_request,
        revision,
        ..
    } = cx.root()
    else {
        unreachable!()
    };
    assert_eq!(scroll_request.map(|request| request.index), Some(1_500));
    assert_eq!(*revision, 1);
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    let again = cx.last_frame();
    assert!(
        again.root.is_none() && again.patches.is_empty(),
        "a request the host obeyed by its revision is not sent again"
    );
    assert_eq!(uniform_rows(&cx).1, indices, "the window keeps its place");
}

#[test]
fn a_scroll_to_a_row_on_screen_keeps_the_rows_on_screen() {
    use gpui::ScrollStrategy::{Nearest, Top};
    let margin = crate::list::MARGIN_ROWS as u32;
    let (mut cx, view) = opened::<Scrolled>();
    cx.simulate_range("rows", 100..120);
    let (_, held, _) = uniform_rows(&cx);
    for at in [119, 110, 107, 100] {
        let rows = scrolled_to(&mut cx, &view, at, Nearest);
        assert_eq!(rows, held, "nearest {at}: the list does not move");
    }
    let rows = scrolled_to(&mut cx, &view, 110, Top);
    assert_eq!(rows, held, "a row on screen is left where it is");

    let rows = scrolled_to(&mut cx, &view, 85, Nearest);
    assert_eq!(rows[1..], (85 - margin..120 + margin).collect::<Vec<u32>>());
    cx.simulate_range("rows", 85..105);
    let rows = scrolled_to(&mut cx, &view, 125, Nearest);
    assert_eq!(missing(&rows, 85..126), [0u32; 0], "{rows:?}");
    assert_eq!(rows.last(), Some(&(126 + margin - 1)), "a margin below it");

    let rows = scrolled_to(&mut cx, &view, 1_500, Nearest);
    assert_eq!(missing(&rows, 1_481..1_501), [0u32; 0], "{rows:?}");
    assert!(!rows.contains(&125), "the rows left behind are let go");
}

#[test]
fn a_uniform_window_grown_by_a_scroll_is_trimmed_by_the_hosts_range() {
    use gpui::ScrollStrategy::Nearest;
    let margin = crate::list::MARGIN_ROWS as u32;
    let (mut cx, view) = opened::<Scrolled>();
    cx.simulate_range("rows", 100..120);
    let rows = scrolled_to(&mut cx, &view, 80, Nearest);
    assert_eq!(
        (rows[1], rows.last()),
        (80 - margin, Some(&(120 + margin - 1))),
        "grown, not moved"
    );
    cx.simulate_range("rows", 80..100);
    assert!(cx.last_frame().unchanged, "rows it holds: nothing to draw");
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    let (_, rows, _) = uniform_rows(&cx);
    assert_eq!(
        (rows[1], rows.last()),
        (80 - margin, Some(&(100 + margin - 1))),
        "{rows:?}"
    );
}

#[test]
fn a_pane_resized_taller_lowers_the_rows_it_now_shows() {
    let (mut cx, _) = opened::<Scrolled>();
    cx.simulate_range("rows", 100..120);
    let row = f32::from(crate::design::size::ROW.to_pixels(cx.rem_size()));
    cx.simulate_resize(766., 501. + 16. * row);
    let (_, rows, _) = uniform_rows(&cx);
    assert_eq!(missing(&rows, 100..136), [0u32; 0], "{rows:?}");
}

#[test]
fn spawning_from_an_entity_update_settles_without_borrowing_the_view() {
    let (mut cx, probe) = opened::<Probe>();
    cx.update(&probe, |_, _, cx| {
        cx.spawn(async move |this, cx| {
            this.update(cx, |view, cx| {
                view.received.push("first".into());
                cx.notify();
                cx.spawn(async move |this, cx| {
                    this.update(cx, |view, cx| {
                        view.received.push("second".into());
                        cx.notify();
                    })
                    .unwrap();
                })
                .detach();
            })
            .unwrap();
        })
        .detach();
    });
    assert!(!cx.tick(vec![]).busy);
    probe.read(|view| assert_eq!(view.received, ["first", "second"]));
}

#[test]
fn weak_entity_updates_fail_after_the_view_is_released() {
    let (mut cx, probe) = opened::<Probe>();
    let weak = probe.downgrade();
    let saved = Rc::new(RefCell::new(None));
    let captured = saved.clone();
    cx.app_mut()
        .spawn(async move |cx| {
            *captured.borrow_mut() = Some(cx.clone());
        })
        .detach();
    cx.tick(vec![]);
    let mut async_cx = saved.borrow_mut().take().unwrap();
    drop(cx);
    assert!(weak.upgrade().is_none());
    assert_eq!(weak.update(&mut async_cx, |_, _| ()), Err(Released));
}

#[test]
fn a_self_waking_future_keeps_the_frame_busy() {
    let (mut cx, _) = opened::<Probe>();
    let polls = Rc::new(Cell::new(0));
    let counted = polls.clone();
    let task = cx.app_mut().spawn(async move |_| {
        std::future::poll_fn(move |cx| {
            counted.set(counted.get() + 1);
            cx.waker().wake_by_ref();
            std::task::Poll::<()>::Pending
        })
        .await;
    });
    assert!(cx.tick(vec![]).busy);
    let first = polls.get();
    assert!(first > 0);
    assert!(cx.tick(vec![]).busy);
    assert!(polls.get() > first, "the next tick polls it again");
    assert!(cx.snapshot().is_ok(), "a busy view hands its state over");
    drop(task);
    assert!(!cx.tick(vec![]).busy);
}

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
#[test]
#[should_panic(expected = "state changed without cx.notify()")]
fn update_guard_detects_missing_notify() {
    let (mut cx, probe) = opened::<Probe>();
    cx.update(&probe, |view, _, _| view.received.push("forgot".into()));
}

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
#[test]
#[should_panic(expected = "state changed without cx.notify()")]
fn listener_guard_detects_missing_notify() {
    #[derive(Default, Serialize, Deserialize)]
    struct Silent(bool);
    impl View for Silent {
        const NAME: &'static str = "Silent";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self(false)
        }
    }
    impl Render for Silent {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let press = cx.listener(|view, _: &ClickEvent, _, _| view.0 = true);
            div()
                .id("silent")
                .role(crate::Role::Button)
                .focusable()
                .on_click(press)
                .child("Silent")
        }
    }
    let (mut cx, _) = opened::<Silent>();
    cx.simulate_click("silent");
}

#[test]
fn messages_and_responses_settle_in_input_order() {
    let (mut cx, probe) = opened::<Probe>();
    let requests = cx.last_frame().requests.clone();
    let press = Event::Click {
        handler: cx.interactivity("press").on_click.unwrap(),
        event: (&ClickEvent::default()).into(),
    };
    cx.tick(vec![press.clone(), response(requests[1].id, false), press]);
    probe.read(|view| assert_eq!(view.received, ["press", "data", "press"]));
}

#[test]
fn chained_spawns_finish_in_one_tick() {
    fn enqueue(cx: &mut Context<Probe>, remaining: usize) {
        cx.spawn(async move |this, cx| {
            this.update(cx, |view, cx| {
                view.received.push("round".into());
                cx.notify();
                if remaining > 1 {
                    enqueue(cx, remaining - 1);
                }
            })
            .unwrap();
        })
        .detach();
    }
    let (mut cx, probe) = opened::<Probe>();
    cx.update(&probe, |_, _, cx| enqueue(cx, 40));
    assert!(!cx.tick(vec![]).busy);
    probe.read(|view| assert_eq!(view.received.len(), 40));
}

mod avatars;
mod called;
mod drawing;
mod felt;
mod kept_rows;
mod keyboard;
mod lifecycle;
mod looks;
mod measured;
mod memo;
mod moves;
mod narrow;
mod nobody;
mod parts;
mod phone;
mod pictures;
mod presses;
mod primitive_tests;
mod resting;
mod row_width;
mod scopes;
mod seen;
mod sensed;
pub(crate) mod speech;
mod style_table;
mod tells;
mod tick_alloc;
mod twice;
mod until_read;

#[test]
fn the_manifest_bytes_are_what_the_view_trait_says() {
    use wire::methods::Capability;
    const PEN: crate::Shortcut =
        crate::Shortcut::new("pen", speech::in_both(&["Pen", "펜"]), &["d"]).while_not_typing();
    #[derive(Default, Serialize, Deserialize)]
    struct App;
    impl View for App {
        const NAME: &'static str = "App";
        const DESCRIPTION: &'static str = "Words";
        const ICON: &'static str = "icons/hammer.svg";
        const TINT: Tint = Tint::Orange;
        const GROUP: &'static str = "Monitor";
        const OPENS: &'static [&'static str] = &["grida", "md"];
        const CAPABILITIES: &'static [Capability] = &[Capability::Clock, Capability::Program];
        const MIN_WINDOW_WIDTH: Rems = design::rem(560.);
        const WINDOW_WIDTH: Option<Rems> = Some(design::rem(1180.));
        const WINDOW_HEIGHT: Option<Rems> = Some(design::rem(780.));
        const ORDER: Option<u32> = Some(3);
        const CREATES: &'static [&'static str] = &["Chat", "Page"];
        const TAKES: &'static [&'static str] = &["chat/room"];
        const DOORLESS: bool = true;
        const PLACES: &'static [crate::Place] = &[crate::Place {
            route: "desk",
            icon: "icons/house.svg",
            name: "Desk",
        }];
        const SHORTCUTS: &'static [crate::Shortcut] = &[crate::Shortcut::BOLD, PEN];
        const SHARED_LANES: &'static [&'static str] = &["feed"];
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            App
        }
    }
    impl Render for App {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
    let bytes: [u8; manifest_len::<App>()] = manifest_bytes::<App, { manifest_len::<App>() }>();
    assert_eq!(
        std::str::from_utf8(&bytes).unwrap(),
        format!(
            "ducktape.view.manifest\nApp\nWords\nclock,program,\n560\n{}\n\nicons/hammer.svg\norange\n1180\n\n13\nMonitor\ngrida,md,\n780\n3\n\nChat,Page,\nchat/room,\n\n1\ndesk icons/house.svg Desk,\n{}\n\n\nfeed,\n\n\n\n\n\n",
            wire::WIRE_LEVEL,
            r#"[{"act":"bold"},{"id":"pen","name":[["en","Pen"],["ko","펜"]],"keys":["d"],"typing":false}]"#
        )
    );
    let manifest = wire::manifest::Manifest::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert_eq!(manifest.min_width, 560);
    assert_eq!(manifest.level(), wire::WIRE_LEVEL);
    assert_eq!(manifest.capabilities, App::CAPABILITIES);
    assert!(manifest.targets.is_empty());
    assert_eq!(manifest.icon, App::ICON);
    assert_eq!(manifest.tint, Tint::Orange);
    assert_eq!(manifest.width, Some(1180));
    assert_eq!(
        wire::manifest::sizes_root(std::str::from_utf8(&bytes).unwrap()),
        Some(13)
    );
    assert_eq!(
        wire::manifest::group(std::str::from_utf8(&bytes).unwrap()).as_deref(),
        Some("Monitor")
    );
    assert_eq!(
        wire::manifest::opens(std::str::from_utf8(&bytes).unwrap()),
        ["grida", "md"]
    );
    assert_eq!(
        wire::manifest::creates(std::str::from_utf8(&bytes).unwrap()),
        ["Chat", "Page"]
    );
    assert_eq!(
        wire::manifest::shared_lanes(std::str::from_utf8(&bytes).unwrap()),
        ["feed"]
    );
    assert_eq!(
        wire::manifest::height(std::str::from_utf8(&bytes).unwrap()),
        Some(780)
    );
    assert_eq!(
        wire::manifest::order(std::str::from_utf8(&bytes).unwrap()),
        Some(3)
    );
    assert_eq!((&*manifest.name, &*manifest.description), ("App", "Words"));
    assert!(wire::manifest::doorless(
        std::str::from_utf8(&bytes).unwrap()
    ));
    assert_eq!(<UniformProbe as View>::MIN_WINDOW_WIDTH, design::rem(480.));
    assert_eq!(<UniformProbe as View>::WINDOW_WIDTH, None);
    assert_eq!(<UniformProbe as View>::WINDOW_HEIGHT, None);
    assert_eq!(<UniformProbe as View>::DESCRIPTION, "");
    assert_eq!(<UniformProbe as View>::ICON, "");
    assert!(<UniformProbe as View>::CAPABILITIES.is_empty());
    let bytes: [u8; manifest_len::<UniformProbe>()] =
        manifest_bytes::<UniformProbe, { manifest_len::<UniformProbe>() }>();
    let manifest = wire::manifest::Manifest::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert_eq!(manifest.min_width, 480);
    assert_eq!(manifest.name, "UniformProbe");
    assert!(!wire::manifest::doorless(
        std::str::from_utf8(&bytes).unwrap()
    ));
    assert_eq!(manifest.icon, "");
    assert_eq!(manifest.tint, Tint::None);
    assert_eq!(manifest.width, None);
    assert_eq!(
        wire::manifest::group(std::str::from_utf8(&bytes).unwrap()),
        None
    );
    assert_eq!(
        wire::manifest::order(std::str::from_utf8(&bytes).unwrap()),
        None
    );
    assert_eq!(
        wire::manifest::height(std::str::from_utf8(&bytes).unwrap()),
        None
    );
}

const fn manifested(min_width: Rems, width: Option<Rems>) -> crate::Manifested {
    crate::Manifested {
        name: "App",
        description: "",
        asks_its_network: false,
        capabilities: &[],
        min_width,
        icon: "",
        tint: Tint::None,
        width,
        group: "",
        opens: &[],
        height: None,
        order: None,
        creates: &[],
        takes: &[],
        doorless: false,
        places: &[],
        shortcuts: &[],
        starts: "",
        notices: "",
        shared_lanes: &[],
        menus: &[],
        menu_cards: &[],
        help: &[],
        over_all: "",
        spots: &[],
        pack: None,
    }
}

const fn taking(takes: &'static [&'static str]) -> crate::Manifested {
    let mut manifested = manifested(design::rem(300.), None);
    manifested.takes = takes;
    manifested
}

const CHAT: crate::Manifested = taking(&["chat/room", "ducktape-industries/pages/page"]);

#[test]
fn a_view_lists_the_resource_types_it_takes_on_their_line() {
    let bytes = CHAT.bytes::<{ CHAT.encoded_len() }>();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert_eq!(
        wire::manifest::takes(text),
        ["chat/room", "ducktape-industries/pages/page"]
    );
    assert!(wire::manifest::creates(text).is_empty());
    assert!(wire::manifest::Manifest::parse(text).is_some());
}

const fn laying_out_spotlight(
    capabilities: &'static [wire::methods::Capability],
    doorless: bool,
) -> crate::Manifested {
    let mut manifested = manifested(design::rem(300.), None);
    manifested.capabilities = capabilities;
    manifested.doorless = doorless;
    manifested
}

const SEARCH: crate::Manifested =
    laying_out_spotlight(&[wire::methods::Capability::Spotlight], true);

#[test]
fn a_view_that_lays_out_spotlight_asks_for_that_alone_and_an_older_app_shows_it_no_door() {
    use wire::methods::Capability;
    let bytes = SEARCH.bytes::<{ SEARCH.encoded_len() }>();
    let text = std::str::from_utf8(&bytes).unwrap();
    let read = wire::manifest::Manifest::parse(text).unwrap();
    assert_eq!(read.capabilities, [Capability::Spotlight]);
    assert!(wire::manifest::doorless(text));
    let refused = [
        laying_out_spotlight(&[Capability::Spotlight], false),
        laying_out_spotlight(&[Capability::Spotlight, Capability::Store], true),
        laying_out_spotlight(&[Capability::Blob, Capability::Spotlight], true),
    ];
    for refused in refused {
        let built = std::panic::catch_unwind(|| refused.bytes::<512>());
        assert!(built.is_err(), "{:?}", refused.capabilities);
    }
}

const fn asking(capabilities: &'static [wire::methods::Capability]) -> crate::Manifested {
    let mut manifested = manifested(design::rem(300.), None);
    manifested.capabilities = capabilities;
    manifested
}

#[test]
#[should_panic(expected = "CAPABILITIES names each capability once")]
fn a_view_that_names_a_capability_twice_is_not_built() {
    use wire::methods::Capability::{Clock, Link};
    asking(&[Link, Clock, Link]).bytes::<512>();
}

const fn placing(places: &'static [crate::Place]) -> crate::Manifested {
    let mut manifested = manifested(design::rem(300.), None);
    manifested.places = places;
    manifested
}

const DESK: crate::Manifested = placing(&[
    crate::Place {
        route: "desk",
        icon: "icons/house.svg",
        name: "Desk",
    },
    crate::Place {
        route: "resources",
        icon: "icons/layout-grid.svg",
        name: "All resources",
    },
]);

const OPENS_ON_CHAT: crate::Manifested = {
    let mut manifested = manifested(design::rem(300.), None);
    manifested.starts = "@ducktape-industries/chat";
    manifested.notices = "@ducktape-industries/notices";
    manifested.over_all = "@ducktape-industries/quickchat";
    manifested.spots = &[(crate::Spot::NewTab, "new-tab")];
    manifested
};

#[test]
fn a_view_says_what_a_first_window_opens() {
    let bytes = OPENS_ON_CHAT.bytes::<{ OPENS_ON_CHAT.encoded_len() }>();
    let text = std::str::from_utf8(&bytes).unwrap();
    let starts = wire::manifest::starts(text);
    assert_eq!(starts.as_deref(), Some("@ducktape-industries/chat"));
    let says_nothing = DESK.bytes::<{ DESK.encoded_len() }>();
    let says_nothing = std::str::from_utf8(&says_nothing).unwrap();
    assert_eq!(wire::manifest::starts(says_nothing), None);
    assert_eq!(
        wire::manifest::starts("ducktape.view.manifest\nSized\n"),
        None
    );
}

#[test]
fn a_view_names_the_one_that_lists_the_notices() {
    let bytes = OPENS_ON_CHAT.bytes::<{ OPENS_ON_CHAT.encoded_len() }>();
    let text = std::str::from_utf8(&bytes).unwrap();
    let notices = wire::manifest::notices(text);
    assert_eq!(notices.as_deref(), Some("@ducktape-industries/notices"));
    let names_none = DESK.bytes::<{ DESK.encoded_len() }>();
    let names_none = std::str::from_utf8(&names_none).unwrap();
    assert_eq!(wire::manifest::notices(names_none), None);
    let (built_before, _) = names_none.trim_end().rsplit_once('\n').unwrap();
    assert_eq!(wire::manifest::notices(built_before), None);
}

#[test]
fn a_view_names_the_one_that_stays_over_every_screen() {
    let bytes = OPENS_ON_CHAT.bytes::<{ OPENS_ON_CHAT.encoded_len() }>();
    let text = std::str::from_utf8(&bytes).unwrap();
    let over_all = wire::manifest::over_all(text);
    assert_eq!(over_all.as_deref(), Some("@ducktape-industries/quickchat"));
    let names_none = DESK.bytes::<{ DESK.encoded_len() }>();
    let names_none = std::str::from_utf8(&names_none).unwrap();
    assert_eq!(wire::manifest::over_all(names_none), None);
    let built_before = names_none.strip_suffix('\n').unwrap();
    assert_eq!(wire::manifest::over_all(built_before), None);
}

#[test]
fn a_view_names_its_page_for_an_empty_tab() {
    let bytes = OPENS_ON_CHAT.bytes::<{ OPENS_ON_CHAT.encoded_len() }>();
    let text = std::str::from_utf8(&bytes).unwrap();
    let new_tab = |text: &str| wire::manifest::spot(text, crate::Spot::NewTab);
    assert_eq!(new_tab(text).as_deref(), Some("new-tab"));
    let a_later_one = text.replace("new_tab new-tab,", "porch veranda,new_tab new-tab,");
    assert_eq!(new_tab(&a_later_one).as_deref(), Some("new-tab"));
    let names_none = DESK.bytes::<{ DESK.encoded_len() }>();
    let names_none = std::str::from_utf8(&names_none).unwrap();
    assert_eq!(new_tab(names_none), None);
    let built_before = names_none.strip_suffix('\n').unwrap();
    let (built_before, _) = built_before.rsplit_once('\n').unwrap();
    assert_eq!(new_tab(built_before), None);
}

#[test]
fn a_view_lists_its_places_on_their_line() {
    let bytes = DESK.bytes::<{ DESK.encoded_len() }>();
    let text = std::str::from_utf8(&bytes).unwrap();
    let named: Vec<_> = (wire::manifest::places(text).into_iter())
        .map(|place| (place.route, place.icon, place.name))
        .collect();
    let place = |route: &str, icon: &str, name: &str| (route.into(), icon.into(), name.into());
    assert_eq!(
        named,
        [
            place("desk", "icons/house.svg", "Desk"),
            place("resources", "icons/layout-grid.svg", "All resources"),
        ]
    );
    assert!(!wire::manifest::doorless(text));
    assert!(wire::manifest::Manifest::parse(text).is_some());
}

#[test]
#[should_panic(expected = "PLACES names each a route and an icon with no space or comma")]
fn a_place_whose_route_holds_a_space_fails_the_build() {
    placing(&[crate::Place {
        route: "my desk",
        icon: "icons/house.svg",
        name: "Desk",
    }])
    .bytes::<300>();
}

#[test]
fn a_shared_lane_has_one_name_after_its_programs() {
    let shared = ["feed", "feed/one", "a,b", ""].map(wire::manifest::is_shared_lane);
    assert_eq!(shared, [true, false, false, false]);
}

#[test]
fn a_view_of_an_earlier_build_shares_no_lane() {
    let bytes = DESK.bytes::<{ DESK.encoded_len() }>();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(wire::manifest::shared_lanes(text).is_empty());
    let earlier = text.strip_suffix("\n\n\n").unwrap();
    assert!(wire::manifest::shared_lanes(earlier).is_empty());
    assert_eq!(wire::manifest::places(earlier).len(), 2);
}

#[test]
#[should_panic(expected = "TAKES lists resource types as program/kind")]
fn a_taken_type_without_its_kind_fails_the_build() {
    taking(&["chat"]).bytes::<200>();
}

#[test]
#[should_panic(expected = "CREATES lists labels of one line with no comma")]
fn a_label_with_a_comma_fails_the_build() {
    let mut chat = manifested(design::rem(300.), None);
    chat.creates = &["Chat,Page"];
    chat.bytes::<200>();
}

#[test]
fn a_window_size_writes_its_px_at_the_13_px_root() {
    const VOICE: crate::Manifested = manifested(design::rem(300.), Some(design::rem(1200.)));
    let text = VOICE.bytes::<{ VOICE.encoded_len() }>();
    let manifest = wire::manifest::Manifest::parse(std::str::from_utf8(&text).unwrap()).unwrap();
    assert_eq!((manifest.min_width, manifest.width), (300, Some(1200)));
    const THIRTY_REM: crate::Manifested = manifested(Rems(30.), None);
    let text = THIRTY_REM.bytes::<{ THIRTY_REM.encoded_len() }>();
    let manifest = wire::manifest::Manifest::parse(std::str::from_utf8(&text).unwrap()).unwrap();
    assert_eq!(manifest.min_width, 390);
}

#[test]
#[should_panic(expected = "MIN_WINDOW_WIDTH is at least 1 px at the root")]
fn a_min_width_under_a_px_is_refused() {
    manifested(Rems(0.), None).bytes::<64>();
}

#[test]
#[should_panic(expected = "WINDOW_WIDTH is at least MIN_WINDOW_WIDTH")]
fn a_window_width_under_the_min_width_is_refused() {
    manifested(design::rem(640.), Some(design::rem(600.))).bytes::<64>();
}

#[test]
#[should_panic(expected = "WINDOW_HEIGHT is at least 1 px at the root")]
fn a_window_height_under_a_px_is_refused() {
    crate::Manifested {
        height: Some(Rems(0.)),
        ..manifested(design::rem(300.), None)
    }
    .bytes::<64>();
}

#[test]
#[should_panic(expected = "ORDER is at least 1")]
fn an_order_of_none_written_as_zero_is_refused() {
    crate::Manifested {
        order: Some(0),
        ..manifested(design::rem(300.), None)
    }
    .bytes::<64>();
}

#[test]
#[should_panic(expected = "a window size is a whole number of px at the root")]
fn a_window_size_between_px_is_refused() {
    manifested(Rems(18.7), None).bytes::<64>();
}

#[derive(Default, Serialize, Deserialize)]
struct Rooted;

impl View for Rooted {
    const NAME: &'static str = "Rooted";
}

impl Render for Rooted {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rem = window.rem_size();
        let class = cx.measure(move |size| crate::design::width_class(size.width, rem));
        div()
            .child(format!("{class:?} at {}", f32::from(window.rem_size())))
            .child(
                crate::anchored()
                    .snap_to_window_with_margin(gpui::Edges::all(crate::design::space::SM))
                    .child(div()),
            )
    }
}

fn margin_of(root: &wire::Node) -> Option<[f32; 4]> {
    let mut margin = None;
    crate::testing::chain(root, &mut |chain| {
        if let Some(wire::Node::Anchored {
            fit: wire::AnchoredFitMode::SnapToWindowWithMargin(edges),
            ..
        }) = chain.last()
        {
            margin = Some(*edges);
        }
        margin.is_some()
    });
    margin
}

#[test]
fn a_view_lays_out_at_the_root_its_host_sends() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1000., 600.);
    cx.open::<Rooted>();
    assert!(
        cx.texts().contains(&"Wide at 13".to_owned()),
        "{:?}",
        cx.texts()
    );
    assert_eq!(margin_of(cx.root()), Some([8.; 4]));
    cx.simulate_rem_size(20.);
    assert!(
        cx.texts().contains(&"Medium at 20".to_owned()),
        "{:?}",
        cx.texts()
    );
    assert_eq!(
        margin_of(cx.root()).map(|edges| edges.map(|edge| (edge * 100.).round() / 100.)),
        Some([12.31; 4])
    );
    for unusable in [0., -4., f32::NAN, f32::INFINITY] {
        cx.simulate_rem_size(unusable);
        assert!(cx.texts().contains(&"Wide at 13".to_owned()), "{unusable}");
    }
}
