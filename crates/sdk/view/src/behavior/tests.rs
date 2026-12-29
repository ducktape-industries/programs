use crate::prelude::*;
use crate::testing::TestAppContext;
use crate::{View, modal_overlay, resize_handle, sensor, while_drawn, wire};
use std::rc::Rc;

#[derive(Default, serde::Deserialize, serde::Serialize)]
struct BehaviorView {
    measured: [f32; 4],
    heard: u32,
    gone: bool,
    dragged: (f32, f32),
    dismissed: bool,
}

impl View for BehaviorView {
    const NAME: &'static str = "BehaviorView";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
}

impl Render for BehaviorView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let measured = cx.listener(|view, bounds: &Bounds<Pixels>, _, cx| {
            let (origin, size) = (bounds.origin, bounds.size);
            view.measured = [origin.x, origin.y, size.width, size.height].map(f32::from);
            view.heard += 1;
            cx.notify();
        });
        if self.gone {
            return div().into_any_element();
        }
        let dragged = cx.listener(|view, delta: &(Pixels, Pixels), _, cx| {
            view.dragged = (delta.0.into(), delta.1.into());
            cx.notify();
        });
        let dismissed = cx.listener(|view, _: &(), _, cx| {
            view.dismissed = true;
            cx.notify();
        });
        modal_overlay(
            ElementId::Name("behavior-overlay".into()),
            "Behavior dialog",
            sensor(
                ElementId::Name("behavior-sensor".into()),
                resize_handle(
                    ElementId::Name("behavior-resize".into()),
                    div().child("base"),
                )
                .role(Role::Splitter)
                .aria_label("Resize the base")
                .focusable()
                .on_key_down(|_, _, _| {})
                .on_drag(dragged),
            )
            .on_bounds(measured)
            .size_full(),
            Some(div().child("modal")),
        )
        .flex()
        .items_center()
        .justify_center()
        .on_dismiss(dismissed)
        .into_any_element()
    }
}

#[test]
fn behavior_elements_lower_typed_routes_and_children() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<BehaviorView>();
    let full = crate::StyleRefinement::default().size_full();
    let Some(wire::Node::Sensor {
        on_bounds: Some(_),
        style,
        ..
    }) = cx.find("behavior-sensor")
    else {
        panic!("behavior sensor")
    };
    assert_eq!(cx.styles()[*style].size.width, full.size.width);
    assert_eq!(cx.styles()[*style].size.height, full.size.height);
    assert!(matches!(
        cx.find("behavior-resize"),
        Some(wire::Node::ResizeHandle {
            on_drag: Some(_),
            ..
        })
    ));
    assert!(matches!(
        cx.find("behavior-overlay"),
        Some(wire::Node::Overlay {
            label: Some(label),
            on_dismiss: Some(_),
            children,
            ..
        }) if label == "Behavior dialog" && children.len() == 2
    ));
    cx.simulate_bounds("behavior-sensor", (10., 20.), (321., 123.));
    cx.simulate_drag("behavior-resize", 12., -3.);
    cx.simulate_dismiss("behavior-overlay");
    view.read(|view| {
        assert_eq!(view.measured, [10., 20., 321., 123.]);
        assert_eq!(view.dragged, (12., -3.));
        assert!(view.dismissed);
    });
}

#[test]
fn a_sensor_hears_its_bounds_at_first_sight_and_when_they_differ() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<BehaviorView>();
    let heard = |view: &crate::Entity<BehaviorView>| view.read(|view| (view.heard, view.measured));
    assert_eq!(heard(&view).0, 0, "no bounds before the host lays it out");
    cx.simulate_bounds("behavior-sensor", (10., 20.), (300., 200.));
    assert_eq!(heard(&view), (1, [10., 20., 300., 200.]), "the first sight");
    let ticks = cx.ticks();
    cx.simulate_bounds("behavior-sensor", (10., 20.), (300., 200.));
    assert_eq!(heard(&view).0, 1, "nothing changed");
    assert_eq!(cx.ticks(), ticks, "and nothing ticked");
    cx.simulate_bounds("behavior-sensor", (40., 20.), (300., 200.));
    assert_eq!(
        heard(&view),
        (2, [40., 20., 300., 200.]),
        "moved, same size"
    );
    cx.simulate_bounds("behavior-sensor", (40., 20.), (300., 260.));
    assert_eq!(
        heard(&view),
        (3, [40., 20., 300., 260.]),
        "resized in place"
    );
}

#[test]
fn a_sensor_back_in_the_tree_hears_its_bounds_again() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<BehaviorView>();
    let show = |cx: &mut TestAppContext, gone: bool| {
        cx.update(&view, |view, _, cx| {
            view.gone = gone;
            cx.notify();
        });
        cx.run_until_parked();
    };
    cx.simulate_bounds("behavior-sensor", (10., 20.), (300., 200.));
    show(&mut cx, true);
    assert!(cx.find("behavior-sensor").is_none());
    show(&mut cx, false);
    cx.simulate_bounds("behavior-sensor", (10., 20.), (300., 200.));
    assert_eq!(view.read(|view| view.heard), 2);
}

#[test]
fn a_resize_handle_carries_role_name_focus_and_keys_to_the_wire() {
    let mut app = crate::App::for_driver();
    let mut window = app.window();
    let handle = resize_handle("pane-resize", div())
        .role(Role::Splitter)
        .aria_label("Resize the pane")
        .focusable()
        .on_key_down(|_, _, _| {});
    let node = crate::Lowering::new(&mut window, &mut app).lower(handle);
    let wire::Node::ResizeHandle {
        id,
        interactivity: Some(interactivity),
        ..
    } = node
    else {
        panic!("a resize handle")
    };
    assert_eq!(id, wire::ElementIdWire::Name("pane-resize".into()));
    assert_eq!(interactivity.role, Some(Role::Splitter));
    assert_eq!(interactivity.aria.label.as_deref(), Some("Resize the pane"));
    assert!(interactivity.focusable);
    assert!(interactivity.on_key_down.is_some());
}

#[test]
fn a_sheet_draws_every_child_it_holds() {
    let mut app = crate::App::for_driver();
    let mut window = app.window();
    let sheet = crate::sheet("picker", "Pick one")
        .child("Pick one")
        .child("options");
    let node = crate::Lowering::new(&mut window, &mut app).lower(sheet);
    let wire::Node::Sheet { child, .. } = node else {
        panic!("a sheet")
    };
    let words: Vec<_> = child
        .children()
        .iter()
        .map(|node| match node {
            wire::Node::Text(text) => text.content.as_str(),
            other => panic!("a line of text, not {other:?}"),
        })
        .collect();
    assert_eq!(words, ["Pick one", "options"]);
}

#[test]
fn a_modal_opening_leaves_its_base_where_it_was() {
    fn list_path(node: &wire::Node) -> Option<Vec<wire::ElementIdWire>> {
        if let wire::Node::UniformList { path, .. } = node {
            return Some(path.clone());
        }
        node.children().iter().find_map(list_path)
    }
    let lower = |fits: bool, open: bool| {
        let mut app = crate::App::for_driver();
        let mut window = app.window();
        let base = div()
            .id("base")
            .child(crate::uniform_list("rows", 1, |_, _, _| vec![div()]));
        let overlay = modal_overlay("overlay", "Dialog", base, open.then(div))
            .fit_base(fits)
            .p(px(24.))
            .backdrop(gpui::hsla(0., 0., 0., 0.5));
        crate::Lowering::new(&mut window, &mut app).lower(overlay)
    };
    let closed = lower(false, false);
    let wire::Node::Overlay {
        label: None,
        on_dismiss: None,
        children,
        ..
    } = &closed
    else {
        panic!("closed: an overlay that is no dialog")
    };
    assert_eq!(children.len(), 1, "closed: no modal");
    let path = list_path(&closed).expect("the base's list");
    for (fits, open) in [(false, true), (true, false), (true, true)] {
        let laid = lower(fits, open);
        assert_eq!(list_path(&laid).as_ref(), Some(&path), "{fits} {open}");
    }
}

/// What fits its frame shrinks its rows to keep what stands under them in it, and a menu that opens
/// over it changes nothing of that.
#[test]
fn a_fitted_base_stands_as_it_did_whatever_opens_over_it() {
    let stands = |open: bool| {
        let (tree, styles, _) = crate::testing::lower(|_: &mut Context<Asks>| {
            let rows = div()
                .id("rows")
                .flex_initial()
                .min_h_0()
                .child(div().h(px(600.)));
            let field = div().id("field").flex_none().h(px(40.));
            let base = div().id("holds").w_full().flex_initial().min_h_0();
            let base = base.flex().flex_col().child(rows).child(field);
            let over = modal_overlay("menu", "Menu", base, open.then(div)).fit_base(true);
            let frame = div().w_full().flex().flex_col();
            frame.max_h(px(200.)).child(over)
        });
        let laid = crate::testing::laid::laid(&tree, &styles, 300.);
        ["rows", "field"].map(|part| laid.place(part).expect("it is drawn"))
    };
    let [rows, field] = stands(false);
    assert_eq!((rows.height(), field.bottom), (160., 200.));
    assert_eq!(stands(true), [rows, field]);
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
struct Asks {
    lines: usize,
    fits: bool,
    open: bool,
}

impl View for Asks {
    const NAME: &'static str = "Asks";
}

impl Render for Asks {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let lines = (0..self.lines).map(|line| format!("line {line}"));
        let modal = self.open.then(|| div().child("Sure?"));
        modal_overlay("asks", "Sure?", div().children(lines), modal).fit_base(self.fits)
    }
}

#[test]
fn a_modal_that_opens_and_closes_sends_itself_and_none_of_its_base() {
    for fits in [false, true] {
        let [short, long] = [10, 1_000].map(|lines| {
            let mut cx = TestAppContext::new();
            let view = cx.open::<Asks>();
            let mut draws = |open| -> Vec<(usize, usize)> {
                cx.update(&view, |view, _, cx| {
                    (view.lines, view.fits, view.open) = (lines, fits, open);
                    cx.notify();
                });
                cx.run_until_parked();
                let ticks = cx.reports().iter();
                ticks.map(|tick| (tick.patches, tick.bytes)).collect()
            };
            draws(false);
            [true, false].map(draws)
        });
        assert_eq!(
            short, long,
            "patches and bytes, as it opens and as it closes, fitted {fits}"
        );
    }
}

#[test]
#[should_panic(expected = "a dialog has a name: its label is empty")]
fn an_open_modal_overlay_needs_a_label() {
    let _ = modal_overlay("dialog", "", div(), Some(div()));
}

#[test]
fn a_closed_modal_overlay_needs_no_label() {
    let _ = modal_overlay("dialog", "", div(), None::<crate::Div>);
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
struct Holding {
    #[serde(skip)]
    held: Option<Rc<()>>,
    stands: bool,
    moved: u32,
}

impl View for Holding {
    const NAME: &'static str = "Holding";
}

impl Render for Holding {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let held = self.held.take();
        let id = ElementId::Name("holding-row".into());
        let drawn = self.stands.then(|| {
            cx.memo(id.clone(), (), move |_: &mut Holding, _, _| {
                let held = held.clone().unwrap_or_default();
                div()
                    .id(id.clone())
                    .child(while_drawn(held, div().child("base")))
            })
        });
        div().children(drawn).child(self.moved.to_string())
    }
}

#[test]
fn what_a_drawn_element_holds_goes_as_no_frame_draws_it() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<Holding>();
    cx.memo_checks(false);
    let held = Rc::new(());
    let is_held = Rc::downgrade(&held);
    cx.update(&view, |view, _, cx| {
        view.held = Some(held);
        view.stands = true;
        cx.notify();
    });
    cx.run_until_parked();
    let while_it_stands = is_held.strong_count();
    assert!(while_it_stands > 0, "what is drawn holds it");
    cx.update(&view, |view, _, cx| {
        view.moved += 1;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        is_held.strong_count() > 0,
        "a row kept as it was drawn holds it on"
    );
    cx.update(&view, |view, _, cx| {
        view.stands = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(is_held.strong_count(), 0);
}
