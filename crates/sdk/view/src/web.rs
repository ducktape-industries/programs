//! The web piece: a page the host's browser engine draws ([`wire::Node::Web`]),
//! for a view that declares [`Capability::Web`](crate::methods::Capability::Web);
//! and the artifact piece ([`wire::Node::Artifact`]), for one that declares `artifact`.
use crate::element::wire_id;
use crate::interactivity::EventListener;
use crate::revised::Revised;
use crate::{App, Element, ElementId, IntoElement, Lowering, Window, wire};
use gpui::{StyleRefinement, Styled};

pub use wire::SocketEvent;
/// What a [`web`] page tells its view: its address now, its title,
/// whether it loads, whether it can go back or forward.
pub use wire::WebState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageSocket {
    pub socket: u32,
    pub event: SocketEvent,
}

/// The navigations a view asks of a [`web`] page, kept until the frame
/// that carries them: give it to the piece with [`Web::track`], call
/// `load`, `back`, `forward`, `reload` or `stop`, and notify. Each
/// reaches the page once.
#[derive(Clone, Default)]
pub struct WebHandle(std::rc::Rc<std::cell::RefCell<Revised<wire::WebCommand>>>);

impl WebHandle {
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&self, command: wire::WebCommand) {
        self.0.borrow_mut().push(command);
    }

    /// Opens `url`. The host loads only an `https://` page, or an
    /// `http://` one on this machine (`localhost`, a loopback address),
    /// with no user name or password in it.
    pub fn load(&self, url: impl Into<String>) {
        self.push(wire::WebCommand::Load(url.into()));
    }
    pub fn back(&self) {
        self.push(wire::WebCommand::Back);
    }
    pub fn forward(&self) {
        self.push(wire::WebCommand::Forward);
    }
    pub fn reload(&self) {
        self.push(wire::WebCommand::Reload);
    }
    pub fn stop(&self) {
        self.push(wire::WebCommand::Stop);
    }
    pub fn accept(&self, socket: u32) {
        self.push(wire::WebCommand::SocketAccept(socket));
    }
    pub fn send(&self, socket: u32, text: impl Into<String>) {
        self.push(wire::WebCommand::SocketSend {
            socket,
            text: text.into(),
        });
    }
    pub fn close(&self, socket: u32) {
        self.push(wire::WebCommand::SocketClose(socket));
    }
    pub fn find(&self, text: impl Into<String>, forward: bool) {
        self.push(wire::WebCommand::Find {
            text: text.into(),
            forward,
        });
    }
    pub fn stop_finding(&self) {
        self.push(wire::WebCommand::StopFinding);
    }
    pub fn zoom(&self, percent: u16) {
        self.push(wire::WebCommand::Zoom(percent));
    }
    pub fn print(&self) {
        self.push(wire::WebCommand::Print);
    }
}

/// A web page the host draws in this element's box, opened on `url` the
/// first time the host sees the element under `id`, and closed when a frame
/// no longer has it. The page is the reader's to press, type and scroll
/// in, so the element takes no listeners but [`Web::on_state`]. Only a
/// view whose manifest declares [`Capability::Web`](crate::methods::Capability::Web)
/// may draw one: the host refuses any other's frame.
///
/// ```
/// # use view::prelude::*;
/// let nav = WebHandle::new();
/// let page = web("page", "https://example.com")
///     .track(&nav)
///     .on_state(|state: &WebState, _, _| println!("{}", state.url))
///     .size_full();
/// nav.back();
/// ```
pub struct Web {
    id: ElementId,
    url: String,
    handle: Option<WebHandle>,
    on_state: Option<EventListener<WebState>>,
    serves: Vec<String>,
    on_socket: Option<EventListener<PageSocket>>,
    on_open: Option<EventListener<String>>,
    style: Box<StyleRefinement>,
}

pub fn web(id: impl Into<ElementId>, url: impl Into<String>) -> Web {
    Web {
        id: id.into(),
        url: url.into(),
        handle: None,
        on_state: None,
        serves: Vec::new(),
        on_socket: None,
        on_open: None,
        style: Box::default(),
    }
}

impl Web {
    /// The page takes its navigations from `handle`.
    pub fn track(mut self, handle: &WebHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    /// Hears where the page is: when it first reports, and whenever its
    /// address, title, loading or back and forward change.
    pub fn on_state(
        mut self,
        listener: impl Fn(&WebState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_state = Some(Box::new(listener));
        self
    }

    pub fn serves(
        mut self,
        prefixes: impl IntoIterator<Item = impl Into<String>>,
        listener: impl Fn(&PageSocket, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.serves = prefixes.into_iter().map(Into::into).collect();
        self.on_socket = Some(Box::new(listener));
        self
    }

    pub fn on_open(mut self, listener: impl Fn(&String, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Box::new(listener));
        self
    }
}

impl IntoElement for Web {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Web {
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let (revision, commands) = self
            .handle
            .map(|handle| handle.0.borrow_mut().take())
            .unwrap_or_default();
        wire::Node::Web {
            id: wire_id(self.id),
            url: self.url,
            style: lowering.style(&self.style),
            revision,
            commands,
            on_state: self
                .on_state
                .map(|listener| lowering.route(crate::slots::Kind::WebState, listener)),
            serves: self.serves,
            on_socket: self
                .on_socket
                .map(|listener| lowering.route(crate::slots::Kind::WebSocket, listener)),
            on_open: self
                .on_open
                .map(|listener| lowering.route(crate::slots::Kind::WebOpen, listener)),
        }
    }
}

impl Styled for Web {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl gpui::prelude::FluentBuilder for Web {}

pub struct Artifact {
    id: ElementId,
    link: String,
    open: bool,
    style: Box<StyleRefinement>,
}

pub fn artifact(id: impl Into<ElementId>, link: impl Into<String>) -> Artifact {
    Artifact {
        id: id.into(),
        link: link.into(),
        open: false,
        style: Box::default(),
    }
}

impl Artifact {
    pub fn open(mut self) -> Self {
        self.open = true;
        self
    }
}

impl IntoElement for Artifact {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Artifact {
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        wire::Node::Artifact {
            id: wire_id(self.id),
            link: self.link,
            style: lowering.style(&self.style),
            open: self.open,
        }
    }
}

impl Styled for Artifact {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl gpui::prelude::FluentBuilder for Artifact {}

impl crate::testing::TestAppContext {
    /// The page of the web piece `name` reports `state`, as the app tells
    /// it when the page moves (a link followed, a load done, a title set).
    pub fn simulate_web_state(&mut self, name: &str, state: WebState) {
        let wire::Node::Web {
            on_state: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no web piece with a state route");
        };
        let handler = *handler;
        self.simulate_event(wire::Event::Web { handler, state });
    }

    pub fn simulate_web_open(&mut self, name: &str, url: &str) {
        let wire::Node::Web {
            on_open: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no web piece with an open route");
        };
        let handler = *handler;
        self.simulate_event(wire::Event::WebOpen {
            handler,
            url: url.to_owned(),
        });
    }

    pub fn simulate_web_socket(&mut self, name: &str, socket: u32, event: SocketEvent) {
        let wire::Node::Web {
            on_socket: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no web piece with a socket route");
        };
        let handler = *handler;
        let at_micros = u64::try_from(self.input_clock().as_micros()).unwrap_or(u64::MAX);
        self.simulate_event(wire::Event::WebSocket {
            handler,
            socket,
            event,
            at_micros,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::methods::Capability;
    use crate::prelude::*;
    use crate::testing::TestAppContext;
    use crate::{View, div};
    #[derive(Default, serde::Deserialize, serde::Serialize)]
    struct WebView {
        #[serde(skip)]
        nav: WebHandle,
        heard: Vec<String>,
    }

    impl View for WebView {
        const NAME: &'static str = "WebView";
        const CAPABILITIES: &'static [Capability] = &[Capability::Web];
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self::default()
        }
    }

    impl Render for WebView {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            web("page", "https://example.com/")
                .track(&self.nav)
                .on_state(cx.listener(|view, state: &WebState, _, cx| {
                    view.heard.push(state.url.clone());
                    cx.notify();
                }))
                .size_full()
        }
    }

    #[derive(Default, serde::Deserialize, serde::Serialize)]
    struct Served {
        heard: Vec<(u32, Option<std::time::Duration>)>,
    }

    impl View for Served {
        const NAME: &'static str = "Served";
        const CAPABILITIES: &'static [Capability] = &[Capability::Web];
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self::default()
        }
    }

    impl Render for Served {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            web("page", "duck://example/town.zip/")
                .serves(
                    ["duck://town/"],
                    cx.listener(|view, socket: &PageSocket, window, cx| {
                        view.heard.push((socket.socket, window.event_at()));
                        cx.notify();
                    }),
                )
                .size_full()
        }
    }

    #[test]
    fn a_page_socket_event_is_heard_at_the_host_input_clock() {
        let mut cx = TestAppContext::new();
        let view = cx.open::<Served>();
        cx.advance_input_clock(std::time::Duration::from_millis(7));
        cx.simulate_web_socket("page", 1, SocketEvent::Text("w".into()));
        cx.advance_input_clock(std::time::Duration::from_millis(5));
        cx.simulate_web_socket("page", 1, SocketEvent::Closed);
        cx.update(&view, |view, _, _| {
            assert_eq!(
                view.heard,
                [
                    (1, Some(std::time::Duration::from_millis(7))),
                    (1, Some(std::time::Duration::from_millis(12)))
                ]
            );
        });
    }

    #[test]
    fn a_web_piece_carries_its_navigations_once_and_hears_its_page() {
        let mut cx = TestAppContext::new();
        let view = cx.open::<WebView>();
        let wire::Node::Web {
            url,
            revision,
            commands,
            on_state: Some(_),
            ..
        } = cx.node("page").clone()
        else {
            panic!("no web piece with a state route: {:?}", cx.root());
        };
        assert_eq!(url, "https://example.com/");
        assert!(commands.is_empty());
        cx.update(&view, |view, _, cx| {
            view.nav.load("https://example.org/");
            view.nav.back();
            cx.notify();
        });
        cx.run_until_parked();
        let wire::Node::Web {
            revision: moved,
            commands,
            ..
        } = cx.node("page").clone()
        else {
            unreachable!()
        };
        assert_eq!(moved, revision + 2);
        assert_eq!(
            commands,
            vec![
                wire::WebCommand::Load("https://example.org/".into()),
                wire::WebCommand::Back
            ]
        );
        cx.simulate_web_state(
            "page",
            WebState {
                url: "https://example.org/a".into(),
                ..Default::default()
            },
        );
        let wire::Node::Web {
            revision: kept,
            commands,
            ..
        } = cx.node("page").clone()
        else {
            unreachable!()
        };
        assert_eq!(kept, moved);
        assert!(commands.is_empty());
        cx.update(&view, |view, _, _| {
            assert_eq!(view.heard, ["https://example.org/a"]);
        });
    }

    #[derive(Default, serde::Deserialize, serde::Serialize)]
    struct Undeclared;

    impl View for Undeclared {
        const NAME: &'static str = "Undeclared";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host];
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self
        }
    }

    impl Render for Undeclared {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(web("page", "https://example.com/"))
        }
    }

    #[test]
    #[should_panic(expected = "undeclared_capability")]
    fn a_web_piece_the_manifest_leaves_out_fails_the_test() {
        TestAppContext::new().open::<Undeclared>();
    }

    const PLAN: &str = "duck://dognet-b5b6ea90/files/shared/plan.html";

    // Embeds an artifact, under the capability named by `ARTIFACT`.
    #[derive(Default, serde::Deserialize, serde::Serialize)]
    struct Embeds<const ARTIFACT: bool>;

    impl<const ARTIFACT: bool> View for Embeds<ARTIFACT> {
        const NAME: &'static str = "Embeds";
        const CAPABILITIES: &'static [Capability] = match ARTIFACT {
            true => &[Capability::Artifact],
            false => &[Capability::Web],
        };
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self
        }
    }

    impl<const ARTIFACT: bool> Render for Embeds<ARTIFACT> {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(artifact("plan", PLAN).w_full())
        }
    }

    // An artifact piece carries its link and nothing a page reports.
    #[test]
    fn an_artifact_piece_carries_its_link() {
        let mut cx = TestAppContext::new();
        cx.open::<Embeds<true>>();
        let wire::Node::Artifact { link, .. } = cx.node("plan").clone() else {
            panic!("no artifact piece: {:?}", cx.root());
        };
        assert_eq!(link, PLAN);
    }

    // Drawing pages is not embedding artifacts: `web` alone is refused.
    #[test]
    #[should_panic(expected = "undeclared_capability")]
    fn an_artifact_piece_needs_its_own_capability() {
        TestAppContext::new().open::<Embeds<false>>();
    }
}
