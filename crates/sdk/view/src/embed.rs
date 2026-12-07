//! The embed piece ([`wire::Node::Embed`]): the view that opens a link, run by the host in a
//! seat of its own and drawn in the piece's box, as a pane draws it.
use crate::element::wire_id;
use crate::interactivity::EventListener;
use crate::{App, Element, ElementId, IntoElement, Lowering, Window, wire};
use gpui::{StyleRefinement, Styled};

/// What the view drawn in an [`embed`] asked the view that embeds it: an ask (`host.frame_ask`), answered with `host.frame_answer` naming `ask`, or a notice (`host.frame_tell`), with no `ask` and nothing to answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameAsked {
    pub ask: Option<u64>,
    pub kind: String,
    pub body: Vec<u8>,
}

pub const ASK_TO_OPEN: &str = "open";

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Given {
    #[serde(default)]
    pub still: bool,
    #[serde(default)]
    pub inline: bool,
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
    style: Box<StyleRefinement>,
}

pub fn embed(id: impl Into<ElementId>, link: impl Into<String>) -> Embed {
    Embed {
        id: id.into(),
        link: link.into(),
        given: Vec::new(),
        on_ask: None,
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
        let style = lowering.style(&self.style);
        let on_ask = self
            .on_ask
            .map(|listener| lowering.route(crate::slots::Kind::FrameAsk, listener));
        wire::Node::Embed {
            id: wire_id(self.id),
            link: self.link,
            style,
            given: self.given,
            on_ask,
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
        #[derive(serde::Serialize)]
        struct Later {
            still: bool,
            inline: bool,
            more: u32,
        }
        let later = crate::wire::encode(&Later {
            still: true,
            inline: true,
            more: 7,
        });
        let read = Given::of(&later);
        assert!(
            read.still && read.inline,
            "a field appended later is skipped"
        );
        #[derive(serde::Serialize)]
        struct Earlier {
            still: bool,
        }
        let earlier = Given::of(&crate::wire::encode(&Earlier { still: true }));
        assert!(
            earlier.still && !earlier.inline,
            "a given from before inline reads it unset"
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
                    .given(b"entry 7".to_vec())
                    .on_ask(|asked, _, _| {
                        let heard = (asked.ask, asked.kind.clone(), asked.body.clone());
                        ASKED.with(|asks| asks.borrow_mut().push(heard));
                    })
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
            ..
        } = cx.node("frame").clone()
        else {
            panic!("the piece is an embed");
        };
        assert_eq!(link, LINK);
        assert!(given.is_empty(), "an embed hands nothing unless told");
        assert_eq!(on_ask, None, "and hears nothing unless told");
    }

    #[test]
    fn an_embed_hands_its_frame_what_it_is_given_and_hears_what_the_frame_asks() {
        let mut cx = TestAppContext::new();
        cx.open::<Hearing>();
        let crate::wire::Node::Embed { given, on_ask, .. } = cx.node("frame").clone() else {
            panic!("the piece is an embed");
        };
        assert_eq!(given, b"entry 7");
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
}
