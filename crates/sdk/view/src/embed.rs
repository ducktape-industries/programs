//! The embed piece ([`wire::Node::Embed`]): the view that opens a link, run by the host in a
//! seat of its own and drawn in the piece's box, as a pane draws it.
use crate::element::wire_id;
use crate::interactivity::EventListener;
use crate::{App, Element, ElementId, IntoElement, Lowering, Window, wire};
use gpui::{Bounds, Pixels, StyleRefinement, Styled, px};

/// What the view drawn in an [`embed`] asked the view that embeds it: an ask (`host.frame_ask`), answered with `host.frame_answer` naming `ask`, or a notice (`host.frame_tell`), with no `ask` and nothing to answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameAsked {
    pub ask: Option<u64>,
    pub kind: String,
    pub body: Vec<u8>,
}

/// The view drawn in an [`embed`] stopped (it faulted, its code did not load, or there is none to show), `fault` saying why in the host's words; only the host tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameStopped {
    pub fault: String,
}

pub const ASK_TO_OPEN: &str = "open";

const TALLEST_WITH_NOTHING_IN_IT: Pixels = px(4.);

pub fn frame_is_open(frame: &Bounds<Pixels>) -> bool {
    frame.size.height > TALLEST_WITH_NOTHING_IN_IT
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Given {
    #[serde(default)]
    pub still: bool,
    #[serde(default)]
    pub inline: bool,
    #[serde(default)]
    pub titled: bool,
}

impl Given {
    pub fn to_bytes(&self) -> Vec<u8> {
        crate::wire::encode(self)
    }

    pub fn of(given: &[u8]) -> Self {
        crate::wire::decode(given).unwrap_or_default()
    }
}

pub struct Embed {
    id: ElementId,
    link: String,
    given: Vec<u8>,
    on_ask: Option<EventListener<FrameAsked>>,
    on_stopped: Option<EventListener<FrameStopped>>,
    flows: bool,
    fits: bool,
    shares_layer: bool,
    body: bool,
    style: Box<StyleRefinement>,
}

pub fn embed(id: impl Into<ElementId>, link: impl Into<String>) -> Embed {
    Embed {
        id: id.into(),
        link: link.into(),
        given: Vec::new(),
        on_ask: None,
        on_stopped: None,
        flows: false,
        fits: false,
        shares_layer: false,
        body: false,
        style: Box::default(),
    }
}

impl Embed {
    pub fn given(mut self, given: Vec<u8>) -> Self {
        self.given = given;
        self
    }

    pub fn on_ask(
        mut self,
        listener: impl Fn(&FrameAsked, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_ask = Some(Box::new(listener));
        self
    }

    pub fn on_stopped(
        mut self,
        listener: impl Fn(&FrameStopped, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_stopped = Some(Box::new(listener));
        self
    }

    pub fn body(mut self) -> Self {
        self.body = true;
        self
    }

    pub fn flows(mut self) -> Self {
        self.flows = true;
        self
    }

    /// The frame is as tall as what it shows, up to the `max_h` its style says: without one the host
    /// lets it be as tall as the window, whatever room there is where it stands, and what is past that
    /// room, such as the field at a conversation's foot, is out of sight. One that says none panics.
    pub fn fits(mut self) -> Self {
        self.fits = true;
        self
    }

    pub fn shares_layer(mut self) -> Self {
        self.shares_layer = true;
        self
    }
}

impl IntoElement for Embed {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Embed {
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let says_its_most = self.style.max_size.height.is_some();
        assert!(
            says_its_most | self.flows | !self.fits,
            "an embed that fits says how tall it may be at most, with max_h"
        );
        let style = lowering.style(&self.style);
        let on_ask = self
            .on_ask
            .map(|listener| lowering.route(crate::slots::Kind::FrameAsk, listener));
        let on_stopped = self
            .on_stopped
            .map(|listener| lowering.route(crate::slots::Kind::FrameStopped, listener));
        wire::Node::Embed {
            id: wire_id(self.id),
            link: self.link,
            style,
            given: self.given,
            on_ask,
            on_stopped,
            flows: self.flows,
            retired_lend: false,
            fits: self.fits,
            shares_layer: self.shares_layer,
            body: self.body,
        }
    }
}

impl Styled for Embed {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl gpui::prelude::FluentBuilder for Embed {}

impl crate::testing::TestAppContext {
    pub fn simulate_frame_ask(&mut self, name: &str, ask: Option<u64>, kind: &str, body: Vec<u8>) {
        let wire::Node::Embed {
            on_ask: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no embed with an ask route");
        };
        let handler = *handler;
        self.simulate_event(wire::Event::FrameAsked {
            handler,
            ask,
            kind: kind.to_owned(),
            body,
        });
    }

    pub fn simulate_frame_stopped(&mut self, name: &str, fault: &str) {
        let wire::Node::Embed {
            on_stopped: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no embed with a stopped route");
        };
        let handler = *handler;
        self.simulate_event(wire::Event::FrameStopped {
            handler,
            fault: fault.to_owned(),
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::testing::TestAppContext;
    use std::cell::RefCell;

    const LINK: &str = "duck://dognet-b5b6ea90/@ducktape-industries/pages/7";

    #[test]
    fn a_given_reads_its_still_whatever_fields_come_after_it() {
        use super::Given;
        let said = Given {
            still: true,
            inline: true,
            titled: true,
        };
        let Given {
            still,
            inline,
            titled,
        } = said;
        let and_more = 7u32;
        let later = crate::wire::encode(&(still, inline, titled, and_more));
        assert_eq!(
            Given::of(&later),
            said,
            "a field appended after every one known here is skipped"
        );
        #[derive(serde::Serialize)]
        struct Earlier {
            still: bool,
        }
        let earlier = Given::of(&crate::wire::encode(&Earlier { still: true }));
        assert!(
            earlier.still && !earlier.inline && !earlier.titled,
            "a given from before a field reads it unset"
        );
        let still = Given {
            still: true,
            ..Given::default()
        };
        assert_eq!(Given::of(&still.to_bytes()), still);
        assert_eq!(
            Given::of(b"room"),
            Given::default(),
            "any other given is no still"
        );
    }

    type Ask = (Option<u64>, String, Vec<u8>);

    thread_local! {
        static ASKED: RefCell<Vec<Ask>> = const { RefCell::new(Vec::new()) };
        static STOPPED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    #[derive(Default, serde::Deserialize, serde::Serialize)]
    struct Framed;

    impl View for Framed {
        const NAME: &'static str = "Framed";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self
        }
    }

    impl Render for Framed {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(crate::embed("frame", LINK).w_full().max_h(px(480.)))
        }
    }

    #[derive(Default, serde::Deserialize, serde::Serialize)]
    struct Hearing;

    impl View for Hearing {
        const NAME: &'static str = "Hearing";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self
        }
    }

    impl Render for Hearing {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(
                crate::embed("frame", LINK)
                    .body()
                    .given(b"entry 7".to_vec())
                    .on_ask(|asked, _, _| {
                        let heard = (asked.ask, asked.kind.clone(), asked.body.clone());
                        ASKED.with(|asks| asks.borrow_mut().push(heard));
                    })
                    .on_stopped(|stopped, _, _| {
                        let fault = stopped.fault.clone();
                        STOPPED.with(|faults| faults.borrow_mut().push(fault));
                    })
                    .flows()
                    .w_full(),
            )
        }
    }

    #[test]
    fn an_embed_needs_no_capability_and_lowers_to_its_link() {
        let mut cx = TestAppContext::new();
        cx.open::<Framed>();
        let crate::wire::Node::Embed {
            link,
            given,
            on_ask,
            on_stopped,
            flows,
            fits,
            body: false,
            ..
        } = cx.node("frame").clone()
        else {
            panic!("the piece is an embed");
        };
        assert_eq!(link, LINK);
        assert!(!flows, "an embed is a pane unless told it flows");
        assert!(!fits, "or that it fits what its frame holds");
        assert!(given.is_empty(), "an embed hands nothing unless told");
        assert_eq!(on_ask, None, "and hears nothing unless told");
        assert_eq!(on_stopped, None, "nor that its frame stopped");
    }

    #[test]
    fn an_embed_hands_its_frame_what_it_is_given_and_hears_what_the_frame_asks() {
        let mut cx = TestAppContext::new();
        cx.open::<Hearing>();
        let crate::wire::Node::Embed {
            given,
            on_ask,
            flows,
            body: true,
            ..
        } = cx.node("frame").clone()
        else {
            panic!("the piece is an embed");
        };
        assert_eq!(given, b"entry 7");
        assert!(flows, "a flowing embed says so to its host");
        assert!(on_ask.is_some(), "the embed carries its ask route");
        cx.simulate_frame_ask("frame", Some(3), "thread.open", vec![1, 2]);
        cx.simulate_frame_ask("frame", None, "thread.shown", vec![9]);
        let heard = ASKED.with(|asks| asks.borrow().clone());
        assert_eq!(
            heard,
            [
                (Some(3), "thread.open".to_owned(), vec![1, 2]),
                (None, "thread.shown".to_owned(), vec![9])
            ]
        );
    }

    #[derive(Default, serde::Deserialize, serde::Serialize)]
    struct Fitting;

    impl View for Fitting {
        const NAME: &'static str = "Fitting";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self
        }
    }

    impl Render for Fitting {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(crate::embed("frame", LINK).fits().w_full().max_h(px(440.)))
        }
    }

    #[test]
    #[should_panic(expected = "says how tall it may be at most")]
    fn a_fitting_embed_that_says_no_most_is_refused() {
        crate::testing::lower(|_: &mut Context<Fitting>| crate::embed("frame", LINK).fits());
    }

    #[test]
    fn a_fitting_embed_says_so_to_its_host_and_flows_nowhere() {
        let mut cx = TestAppContext::new();
        cx.open::<Fitting>();
        let crate::wire::Node::Embed {
            flows,
            fits,
            shares_layer,
            ..
        } = cx.node("frame").clone()
        else {
            panic!("the piece is an embed");
        };
        assert!(fits, "a fitting embed says so to its host");
        assert!(!flows, "and never flows in the page");
        assert!(!shares_layer, "nor shares a layer it was not given");
    }

    #[derive(Default, serde::Deserialize, serde::Serialize)]
    struct Sharing;

    impl View for Sharing {
        const NAME: &'static str = "Sharing";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self
        }
    }

    impl Render for Sharing {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(crate::embed("frame", LINK).shares_layer().size_full())
        }
    }

    #[test]
    fn an_embed_that_shares_its_layer_says_so_to_its_host() {
        let mut cx = TestAppContext::new();
        cx.open::<Sharing>();
        let crate::wire::Node::Embed { shares_layer, .. } = cx.node("frame").clone() else {
            panic!("the piece is an embed");
        };
        assert!(
            shares_layer,
            "the frame draws what floats in it in its embedder's layer"
        );
    }

    #[test]
    fn an_embed_hears_its_frame_stop_apart_from_what_the_frame_asks() {
        let mut cx = TestAppContext::new();
        cx.open::<Hearing>();
        let crate::wire::Node::Embed {
            on_ask, on_stopped, ..
        } = cx.node("frame").clone()
        else {
            panic!("the piece is an embed");
        };
        assert!(on_stopped.is_some(), "the embed carries its stopped route");
        assert_ne!(on_stopped, on_ask, "a stop has a route of its own");
        cx.simulate_frame_stopped("frame", "out of fuel");
        let stopped = STOPPED.with(|faults| faults.borrow().clone());
        assert_eq!(stopped, ["out of fuel".to_owned()]);
        let asked = ASKED.with(|asks| asks.borrow().clone());
        assert!(asked.is_empty(), "a stop is never heard as an ask");
    }
}
