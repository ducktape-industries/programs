//! The view's single window: what the host says about it, and the
//! platform work it delegates to the host.
use crate::context::AppState;
use crate::{ElementId, slots, wire};
use gpui::{Pixels, Size};
use std::rc::Rc;
pub struct Window {
    app: Rc<AppState>,
}
/// A frame the host drew for [`Window::request_animation_frame`]: when, on the clock [`Window::event_at`] reads, and how long since the draw before (or since the asking tick, for a first request).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimationFrame {
    pub at: std::time::Duration,
    pub elapsed: std::time::Duration,
}
/// One request [`Window::request_animation_frame`] made, to take back with [`Window::cancel_animation_frame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimationFrameRequest(u64);
impl Window {
    pub(crate) fn new(app: Rc<AppState>) -> Self {
        Self { app }
    }
    /// The size the view is laid out in, in the view's pixels (the window's
    /// logical pixels over the reader's zoom): its pane's
    /// body, as the host knows it before the frame is drawn
    /// ([`Event::Viewport`](wire::Event::Viewport)). It is in hand on the
    /// first tick, moves ahead of the draw that shows a resize, and a
    /// replacement has it before its first tree, so a layout decided from
    /// it is right in the first frame it draws. A tree that reads it is
    /// built again at every size: [`App::measure`](crate::App::measure) the
    /// answer a layout is decided by instead.
    pub fn viewport_size(&self) -> Size<Pixels> {
        self.app
            .measured
            .answer(self.app.viewport.get(), |size| size)
    }
    pub fn rem_size(&self) -> Pixels {
        self.app.rem.get()
    }
    /// The device's primary pointer is a finger (a phone), or not
    /// ([`Event::Pointer`](wire::Event::Pointer)): in hand on the first
    /// tick like the viewport, so [`Self::ladder`] is right in the first
    /// frame it draws.
    pub fn touch(&self) -> bool {
        self.app.touch.get()
    }
    pub fn ladder(&self) -> crate::design::Ladder {
        let (pane, least) = (self.app.viewport.get(), self.app.least_room());
        crate::design::Ladder {
            narrow: (self.app.measured).answer(pane, move |pane| pane.width < least),
            ..crate::design::ladder(self.touch())
        }
    }
    pub fn locale(&self) -> Vec<String> {
        self.app.locale.borrow().clone()
    }
    pub fn is_key(&self, keystroke: &gpui::Keystroke, written: &str) -> bool {
        let os = match self.app.command_keys.get() {
            Some(true) => gpui::OperatingSystem::Mac,
            Some(false) => gpui::OperatingSystem::Linux,
            None => return false,
        };
        gpui::Keystroke::parse_with_os(written, os)
            .is_ok_and(|key| key.key == keystroke.key && key.modifiers == keystroke.modifiers)
    }
    pub fn secondary_held(&self, modifiers: gpui::Modifiers) -> bool {
        match self.app.command_keys.get() {
            Some(true) => modifiers.platform,
            Some(false) => modifiers.control,
            None => false,
        }
    }
    /// Gives the keyboard to the element `id` names in the frame this tick
    /// renders. `id` is the element's own: the SDK, which lowered the ids
    /// above it, sends the host the element's whole path. An id two scopes
    /// hold names neither, and the host refuses it; [`focus_path`]
    /// names one.
    ///
    /// [`focus_path`]: Self::focus_path
    pub fn focus(&mut self, id: impl Into<ElementId>) {
        self.focus_path([id]);
    }
    /// Gives the keyboard to the element whose path ends with `path`: the
    /// ids above it that tell it apart, its own last (`["reply",
    /// "input"]`).
    pub fn focus_path<I: Into<ElementId>>(&mut self, path: impl IntoIterator<Item = I>) {
        let target = path
            .into_iter()
            .map(|id| crate::element::wire_id(id.into()))
            .collect();
        self.dispatch(wire::WidgetCommand::Focus { target });
    }
    /// Moves the keyboard to the next Tab stop, as Tab does: round the open
    /// dialog that holds it, never out of it.
    pub fn focus_next(&mut self) {
        self.dispatch(wire::WidgetCommand::FocusNext);
    }
    /// Moves the keyboard to the previous Tab stop, as Shift-Tab does:
    /// round the open dialog that holds it, never out of it.
    pub fn focus_prev(&mut self) {
        self.dispatch(wire::WidgetCommand::FocusPrevious);
    }
    /// Asks the host for `command` with the frame this tick renders: what
    /// a [`TextField`](crate::TextField)'s `replace` asks is sent here. A
    /// target the command names by an element's own id goes out as that
    /// element's whole path, as [`focus`](Self::focus)'s does.
    pub fn dispatch(&mut self, command: wire::WidgetCommand) {
        self.app.drawing.refuses("a widget command");
        slots::widget(&self.app.slots, command);
    }
    pub fn request_animation_frame(
        &mut self,
        callback: impl FnOnce(&AnimationFrame, &mut Window, &mut crate::App) + 'static,
    ) -> AnimationFrameRequest {
        let id = self.app.next_animation_frame.get();
        self.app.next_animation_frame.set(
            id.checked_add(1)
                .expect("animation frame request space exhausted"),
        );
        self.app
            .animation_frames
            .borrow_mut()
            .push((id, Box::new(callback)));
        AnimationFrameRequest(id)
    }
    pub fn event_at(&self) -> Option<std::time::Duration> {
        self.app.event_at.get()
    }
    pub fn key_from_inside(&self) -> bool {
        self.app.key_from_inside.get()
    }
    pub fn cancel_animation_frame(&mut self, request: AnimationFrameRequest) {
        self.app
            .animation_frames
            .borrow_mut()
            .retain(|(id, _)| *id != request.0);
    }
}

/// A tree, or a part of one with the path around it.
pub(crate) struct Tree<'a> {
    pub around: &'a [wire::ElementIdWire],
    pub row: Option<usize>,
    pub node: &'a wire::Node,
}

/// Tells the host each command, its target by the whole path of the one node it names in `root` or,
/// for one the frame kept, in what stood `behind` it. In a tick that draws nothing it tells only what
/// gives the keys to something that stands, which the host judges by who holds them now. The rest
/// goes with the next draw, but for an ask for the keys that a later one ended.
pub(crate) fn send_widgets(
    context: &slots::Context,
    root: Option<&wire::Node>,
    behind: &[Tree<'_>],
    draws: bool,
) {
    let host = slots::host(context);
    let mut waiting = Vec::new();
    for mut command in slots::take_widgets(context) {
        if asks_for_keys(&command) {
            waiting.retain(|earlier| !asks_for_keys(earlier));
        }
        if !draws && !gives_the_keys_to_what_stands(&command, root) {
            waiting.push(command);
            continue;
        }
        if let (Some(root), Some(target)) = (root, target_mut(&mut command)) {
            let found = resolve(&[tree_of(root)], target).or_else(|| resolve(behind, target));
            if let Some(path) = found {
                *target = path;
            }
        }
        host.notify::<crate::methods::HostWidget>(command);
    }
    slots::keep_widgets(context, waiting);
}

fn asks_for_keys(command: &wire::WidgetCommand) -> bool {
    use wire::WidgetCommand as C;
    matches!(
        command,
        C::FocusPrevious | C::FocusNext | C::FocusHandle { .. } | C::Focus { .. }
    )
}

fn gives_the_keys_to_what_stands(command: &wire::WidgetCommand, root: Option<&wire::Node>) -> bool {
    use wire::WidgetCommand as C;
    fn holds(node: &wire::Node, handle: u64) -> bool {
        let own = node.interactivity().and_then(|own| own.focus_handle);
        own == Some(handle) || node.children().iter().any(|child| holds(child, handle))
    }
    match command {
        C::FocusPrevious | C::FocusNext => true,
        C::Focus { target } => root.is_some_and(|root| {
            let mut stands = false;
            each_path(&tree_of(root), &mut |path| stands |= path.ends_with(target));
            stands
        }),
        C::FocusHandle { handle } => root.is_some_and(|root| holds(root, *handle)),
        _ => false,
    }
}

fn target_mut(command: &mut wire::WidgetCommand) -> Option<&mut wire::WidgetTarget> {
    use wire::WidgetCommand as C;
    match command {
        C::FocusPrevious | C::FocusNext | C::FocusHandle { .. } => None,
        C::Replace { target, .. }
        | C::TakeIn { target, .. }
        | C::Focus { target }
        | C::CursorFront { target }
        | C::CursorEnd { target }
        | C::Cursor { target, .. }
        | C::SelectAll { target }
        | C::Select { target, .. }
        | C::Snap { target, .. }
        | C::SnapEnd { target }
        | C::ScrollTo { target, .. }
        | C::ScrollBy { target, .. } => Some(target),
    }
}

fn tree_of(root: &wire::Node) -> Tree<'_> {
    Tree {
        around: &[],
        row: None,
        node: root,
    }
}

fn each_path(tree: &Tree<'_>, visit: &mut impl FnMut(&[wire::ElementIdWire])) {
    fn walk(
        node: &wire::Node,
        row: Option<usize>,
        path: &mut Vec<wire::ElementIdWire>,
        visit: &mut impl FnMut(&[wire::ElementIdWire]),
    ) {
        let segment = wire::identity::segment(node.identity().cloned(), row);
        let entered = segment.is_some();
        if let Some(segment) = segment {
            path.push(segment);
            visit(path);
        }
        for (at, child) in node.children().iter().enumerate() {
            walk(child, wire::identity::row(node, at), path, visit);
        }
        if entered {
            path.pop();
        }
    }
    walk(tree.node, tree.row, &mut tree.around.to_vec(), visit);
}

fn resolve(trees: &[Tree<'_>], target: &[wire::ElementIdWire]) -> Option<wire::WidgetTarget> {
    let (mut whole, mut ending) = (false, Vec::new());
    for tree in trees {
        each_path(tree, &mut |path| {
            whole |= path == target;
            if path.ends_with(target) {
                ending.push(path.to_vec());
            }
        });
    }
    match (whole, <[_; 1]>::try_from(ending)) {
        (false, Ok([path])) => Some(path),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use crate::methods::{Capability, HostWidget, Method, MethodKind};
    use crate::testing::TestAppContext;
    use crate::{
        AnimationFrame, AnimationFrameRequest, Context, ElementId, Host, Input, Render, View,
        Window, host, wire,
    };
    use serde::{Deserialize, Serialize};

    fn target(name: &str) -> wire::WidgetTarget {
        vec![wire::ElementIdWire::Name(name.into())]
    }

    async fn perform(host: Host, command: wire::WidgetCommand) -> Result<Vec<u8>, host::Error> {
        host.request(MethodKind::of::<HostWidget>(), &wire::encode(&command))
            .await
    }

    #[derive(Default, Serialize, Deserialize)]
    struct WidgetView(bool);
    impl View for WidgetView {
        const NAME: &'static str = "WidgetView";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host];
        fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
            let host = cx.host();
            cx.spawn(async move |this, cx| {
                perform(
                    host,
                    wire::WidgetCommand::Focus {
                        target: target("App/draft"),
                    },
                )
                .await
                .unwrap();
                this.update(cx, |view, cx| {
                    view.0 = true;
                    cx.notify();
                })
                .unwrap();
            })
            .detach();
            Self(false)
        }
    }
    impl Render for WidgetView {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
            Input::new(
                ElementId::Name("App/draft".into()),
                &crate::TextField::default(),
                "Draft",
            )
            .on_change(cx.listener(|_, _: &wire::TextChange, _, _| {}))
        }
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Walker {
        walked: Vec<std::time::Duration>,
        stamped: Vec<(std::time::Duration, Option<std::time::Duration>)>,
        steps_left: u32,
    }
    impl View for Walker {
        const NAME: &'static str = "Walker";
        fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
            let mut walker = Self {
                walked: Vec::new(),
                stamped: Vec::new(),
                steps_left: 2,
            };
            walker.step(window, cx);
            walker
        }
    }
    impl Walker {
        fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            window.request_animation_frame(cx.listener(
                |walker: &mut Self, frame: &AnimationFrame, window, cx| {
                    walker.walked.push(frame.elapsed);
                    walker.stamped.push((frame.at, window.event_at()));
                    walker.steps_left -= 1;
                    cx.notify();
                    if walker.steps_left > 0 {
                        walker.step(window, cx);
                    }
                },
            ));
        }
    }
    impl Render for Walker {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
            crate::div()
        }
    }

    #[test]
    fn an_animation_frame_runs_each_request_once_and_the_view_asks_again_from_it() {
        let mut cx = TestAppContext::new();
        let walker = cx.open::<Walker>();
        assert!(cx.wants_animation_frame());
        let frame = std::time::Duration::from_micros(16_667);
        cx.simulate_animation_frame(frame);
        walker.read(|walker| assert_eq!(walker.walked, [frame]));
        assert!(cx.wants_animation_frame(), "asked again from the frame");
        let late = std::time::Duration::from_micros(33_334);
        cx.simulate_animation_frame(late);
        walker.read(|walker| assert_eq!(walker.walked, [frame, late]));
        assert!(!cx.wants_animation_frame(), "asked no more");
    }

    #[test]
    fn an_animation_frame_and_the_window_say_when_the_host_drew_it() {
        let mut cx = TestAppContext::new();
        let walker = cx.open::<Walker>();
        let (elapsed, at) = (
            std::time::Duration::from_micros(16_667),
            std::time::Duration::from_micros(900_000),
        );
        cx.set_input_clock(at);
        cx.simulate_animation_frame(elapsed);
        walker.read(|walker| assert_eq!(walker.stamped, [(at, Some(at))]));
        assert_eq!(cx.app_mut().window().event_at(), None, "only while it runs");
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Board {
        heard: Vec<(String, Option<std::time::Duration>)>,
    }
    impl View for Board {
        const NAME: &'static str = "Board";
    }
    impl Render for Board {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl crate::IntoElement {
            use crate::prelude::*;
            crate::div()
                .id("board")
                .role(Role::Group)
                .aria_label("Board")
                .focusable()
                .on_key_down(
                    cx.listener(|board: &mut Self, _: &gpui::KeyDownEvent, window, cx| {
                        board.heard.push(("down".into(), window.event_at()));
                        cx.notify();
                    }),
                )
                .on_key_up(
                    cx.listener(|board: &mut Self, _: &gpui::KeyUpEvent, window, cx| {
                        board.heard.push(("up".into(), window.event_at()));
                        cx.notify();
                    }),
                )
                .on_modifiers_changed(cx.listener(
                    |board: &mut Self, _: &gpui::ModifiersChangedEvent, window, cx| {
                        board.heard.push(("modifiers".into(), window.event_at()));
                        cx.notify();
                    },
                ))
        }
    }

    #[test]
    fn a_key_listener_reads_when_the_host_took_its_key() {
        let mut cx = TestAppContext::new();
        let board = cx.open::<Board>();
        cx.simulate_focus("board");
        let millis = std::time::Duration::from_millis;
        cx.set_input_clock(millis(1));
        cx.simulate_key_down("board", "left");
        cx.advance_input_clock(millis(5));
        cx.simulate_key_up("board", "left");
        cx.advance_input_clock(millis(2));
        let ctrl = gpui::ModifiersChangedEvent {
            modifiers: gpui::Modifiers {
                control: true,
                ..Default::default()
            },
            capslock: gpui::Capslock { on: false },
        };
        cx.simulate_modifiers_changed("board", ctrl);
        board.read(|board| {
            let heard: Vec<(&str, Option<std::time::Duration>)> = board
                .heard
                .iter()
                .map(|(kind, at)| (kind.as_str(), *at))
                .collect();
            assert_eq!(
                heard,
                [
                    ("down", Some(millis(1))),
                    ("up", Some(millis(6))),
                    ("modifiers", Some(millis(8)))
                ]
            )
        });
        assert_eq!(cx.app_mut().window().event_at(), None, "only while it runs");
    }

    #[test]
    fn a_late_animation_frame_runs_neither_a_cancelled_request_nor_one_made_after_it() {
        type Ran = std::rc::Rc<std::cell::RefCell<Vec<(&'static str, std::time::Duration)>>>;
        fn request(
            cx: &mut TestAppContext,
            ran: &Ran,
            name: &'static str,
        ) -> AnimationFrameRequest {
            let ran = ran.clone();
            cx.app_mut()
                .window()
                .request_animation_frame(move |frame, _, _| {
                    ran.borrow_mut().push((name, frame.elapsed))
                })
        }
        let mut cx = TestAppContext::new();
        cx.open::<Walker>();
        cx.simulate_animation_frame(std::time::Duration::from_micros(16_667));
        cx.simulate_animation_frame(std::time::Duration::from_micros(16_667));
        assert!(!cx.wants_animation_frame());
        let ran = Ran::default();
        let pressed = request(&mut cx, &ran, "pressed");
        cx.run_until_parked();
        let asked_for_the_press = cx.last_frame().animation_frame.expect("the press asked");
        cx.app_mut().window().cancel_animation_frame(pressed);
        cx.run_until_parked();
        assert!(!cx.wants_animation_frame(), "released");
        request(&mut cx, &ran, "pressed again");
        cx.run_until_parked();
        cx.simulate_event(wire::Event::AnimationFrame {
            elapsed_micros: 40_000,
            requests_through: asked_for_the_press,
            at_micros: 0,
        });
        assert!(
            ran.borrow().is_empty(),
            "the press's late frame ran nothing"
        );
        assert!(cx.wants_animation_frame(), "the second press still waits");
        let frame = std::time::Duration::from_micros(16_667);
        cx.simulate_animation_frame(frame);
        assert_eq!(*ran.borrow(), [("pressed again", frame)]);
        assert!(!cx.wants_animation_frame());
    }

    #[test]
    fn widget_futures_wait_for_the_hosts_acknowledgment() {
        let mut cx = TestAppContext::new();
        cx.host().never::<HostWidget>();
        let view = cx.open::<WidgetView>();
        let frame = cx.last_frame();
        let [focus] = frame.requests.as_slice() else {
            panic!("one focus request: {:?}", frame.requests)
        };
        assert_eq!(focus.kind, HostWidget::KIND);
        assert_eq!(
            cx.host().requests::<HostWidget>(),
            [wire::WidgetCommand::Focus {
                target: target("App/draft")
            }]
        );
        let id = focus.id;
        cx.tick(vec![]);
        view.read(|view| assert!(!view.0, "the future waits for the answer"));
        cx.simulate_event(wire::Event::Response {
            id,
            result: Ok(wire::encode(&())),
            done: true,
        });
        view.read(|view| assert!(view.0));
    }

    #[test]
    fn widget_commands_go_out_with_the_frame_in_order() {
        let app = crate::App::for_driver();
        let host = app.host();
        let mut window = app.window();
        window.focus("first");
        window.focus_next();
        window.focus("second");
        assert!(
            host.drain_outbox().is_empty(),
            "nothing goes out before the frame"
        );
        super::send_widgets(&app.inner.slots, None, &[], true);
        let sent: Vec<_> = host
            .drain_outbox()
            .iter()
            .map(|request| wire::decode::<wire::WidgetCommand>(&request.payload).unwrap())
            .collect();
        assert_eq!(
            sent,
            [
                wire::WidgetCommand::Focus {
                    target: target("first")
                },
                wire::WidgetCommand::FocusNext,
                wire::WidgetCommand::Focus {
                    target: target("second")
                },
            ]
        );
    }

    #[test]
    fn focus_handle_schedules_its_opaque_host_command() {
        let mut app = crate::App::for_driver();
        let handle = app.focus_handle();
        let mut window = app.window();
        handle.focus(&mut window, &mut app);
        super::send_widgets(&app.inner.slots, None, &[], true);
        let requests = app.host().drain_outbox();
        let [request] = requests.as_slice() else {
            panic!("one focus command")
        };
        assert_eq!(
            wire::decode::<wire::WidgetCommand>(&request.payload).unwrap(),
            wire::WidgetCommand::FocusHandle { handle: 0 }
        );
    }

    #[derive(Default, Serialize, Deserialize)]
    struct TwoForms;
    impl View for TwoForms {
        const NAME: &'static str = "TwoForms";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    }
    impl Render for TwoForms {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
            use crate::{InteractiveElement, ParentElement, StatefulInteractiveElement, div};
            let form = |id: &'static str| {
                div()
                    .id(id)
                    .child(Input::new("input", &crate::TextField::default(), id))
            };
            let press = |id: &'static str, focus: fn(&mut Window)| {
                div()
                    .id(id)
                    .role(gpui::Role::Button)
                    .focusable()
                    .on_click(move |_, window, _| focus(window))
                    .child(id)
            };
            div()
                .id("forms")
                .child(form("left"))
                .child(form("right"))
                .child(press("right-input", |window| {
                    window.focus_path(["right", "input"])
                }))
                .child(press("any-input", |window| window.focus("input")))
        }
    }

    fn path(names: &[&str]) -> wire::WidgetTarget {
        names
            .iter()
            .map(|name| wire::ElementIdWire::Name((*name).into()))
            .collect()
    }

    #[test]
    fn a_focus_names_the_one_element_it_asks_for_by_its_whole_path() {
        let mut cx = TestAppContext::new();
        cx.open::<TwoForms>();
        cx.simulate_click("right-input");
        assert_eq!(
            cx.host().requests::<HostWidget>().last(),
            Some(&wire::WidgetCommand::Focus {
                target: path(&["forms", "right", "input"])
            })
        );
        let focused = cx.focused().expect("a field has the keys");
        assert!(std::ptr::eq(
            focused,
            &cx.root().children()[1].children()[0]
        ));
    }

    #[test]
    #[should_panic(expected = "the host refuses to focus")]
    fn an_id_two_scopes_hold_focuses_neither() {
        let mut cx = TestAppContext::new();
        cx.open::<TwoForms>();
        cx.simulate_click("any-input");
    }
}
