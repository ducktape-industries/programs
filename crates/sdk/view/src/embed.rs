//! The embed piece ([`wire::Node::Embed`]): the view that opens a link, run by the host in a
//! seat of its own and drawn in the piece's box, as a pane draws it.
use crate::element::wire_id;
use crate::{Element, ElementId, IntoElement, Lowering, wire};
use gpui::{StyleRefinement, Styled};

pub struct Embed {
    id: ElementId,
    link: String,
    style: Box<StyleRefinement>,
}

pub fn embed(id: impl Into<ElementId>, link: impl Into<String>) -> Embed {
    Embed {
        id: id.into(),
        link: link.into(),
        style: Box::default(),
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
        wire::Node::Embed {
            id: wire_id(self.id),
            link: self.link,
            style: lowering.style(&self.style),
        }
    }
}

impl Styled for Embed {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl gpui::prelude::FluentBuilder for Embed {}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::testing::TestAppContext;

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
            div().child(
                crate::embed(
                    "frame",
                    "duck://dognet-b5b6ea90/@ducktape-industries/pages/7",
                )
                .w_full()
                .max_h(px(480.)),
            )
        }
    }

    #[test]
    fn an_embed_needs_no_capability_and_lowers_to_its_link() {
        let mut cx = TestAppContext::new();
        cx.open::<Framed>();
        let crate::wire::Node::Embed { link, .. } = cx.node("frame").clone() else {
            panic!("the piece is an embed");
        };
        assert_eq!(link, "duck://dognet-b5b6ea90/@ducktape-industries/pages/7");
    }
}
