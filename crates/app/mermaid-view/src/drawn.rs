//! The mermaid view: given a page's mermaid source by the frame it is drawn in, it asks the host
//! once for the size of every label it has not measured, then draws and tells the page its size.
use crate::diagram::{self, Drawing, Label, Laid, Piece, Sizes};
use crate::palette;
use mermaid_view_contract::{self as frame, Told};
use rusty_mermaid_core::TextAnchor;
use serde::{Deserialize, Serialize};
use view::prelude::*;

const UNFRAMED: &str = "Draws the mermaid diagram a page's code block holds, inside that block.";
const UNMEASURED: &str = "the host measured fewer labels than were asked";

#[derive(Default, Serialize, Deserialize)]
pub struct Mermaid {
    #[serde(skip)]
    source: Option<String>,
    #[serde(skip)]
    sizes: Sizes,
    #[serde(skip)]
    stage: Stage,
    #[serde(skip)]
    measuring: Option<Task<()>>,
    #[serde(skip)]
    laid_for: Option<Theme>,
}

#[derive(Default)]
enum Stage {
    #[default]
    Unframed,
    Measuring,
    Drawn(Drawing),
    Failed,
}

#[derive(Clone, Copy, PartialEq)]
enum Pass {
    First,
    Measured,
}

impl View for Mermaid {
    const NAME: &'static str = "Mermaid";
    const ICON: &'static str = "icons/workflow.svg";
    const DESCRIPTION: &'static str = UNFRAMED;
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Text];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<FrameGiven>((), |view, framed, cx| match framed {
            Ok(framed) => view.given(framed, cx),
            Err(refusal) => cx.log_refused("the frame it is drawn in", &refusal),
        })
        .detach();
    }
}

impl Mermaid {
    fn given(&mut self, framed: Framed, cx: &mut Context<Self>) {
        if !framed.hears {
            self.source = None;
            self.stage = Stage::Unframed;
            cx.notify();
            return;
        }
        self.source = Some(String::from_utf8_lossy(&framed.given).into_owned());
        self.lay_out(Pass::First, cx);
    }

    fn lay_out(&mut self, pass: Pass, cx: &mut Context<Self>) {
        let Some(source) = &self.source else {
            return;
        };
        let shown = *cx.global::<Theme>();
        self.laid_for = Some(shown);
        let theme = palette::diagram_theme(&shown);
        match (diagram::lay_out(source, &theme, &self.sizes), pass) {
            (Laid::Drawn(drawing), _) => self.drew(drawing, cx),
            (Laid::Failed(error), _) => self.failed(error, cx),
            (Laid::Missing(runs), Pass::First) => self.measure(runs, cx),
            (Laid::Missing(_), Pass::Measured) => self.failed(UNMEASURED.to_owned(), cx),
        }
    }

    fn measure(&mut self, runs: Vec<diagram::Run>, cx: &mut Context<Self>) {
        self.stage = Stage::Measuring;
        let asked = runs.iter().map(diagram::Run::asked).collect();
        let ask = cx.host().ask::<MeasureText>(asked);
        self.measuring = Some(cx.land(ask, move |view, answer, cx| {
            view.measuring = None;
            match answer {
                Ok(sizes) => {
                    view.sizes.extend(runs.into_iter().zip(sizes));
                    view.lay_out(Pass::Measured, cx);
                }
                Err(refusal) => view.failed(refusal.to_string(), cx),
            }
        }));
        cx.notify();
    }

    fn drew(&mut self, drawing: Drawing, cx: &mut Context<Self>) {
        let (width, height) = (drawing.width, drawing.height);
        self.stage = Stage::Drawn(drawing);
        let source = self.source.clone().unwrap_or_default();
        tell(
            Told::Drawn {
                source,
                width,
                height,
            },
            cx,
        );
        cx.notify();
    }

    fn failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.stage = Stage::Failed;
        let source = self.source.clone().unwrap_or_default();
        tell(Told::Failed { source, error }, cx);
        cx.notify();
    }
}

fn tell(told: Told, cx: &mut Context<Mermaid>) {
    let body = frame::encode(&told);
    cx.host().notify::<FrameTell>(FrameAsking {
        kind: frame::KIND.into(),
        body,
    });
}

impl Render for Mermaid {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let recoloured = self.laid_for.is_some_and(|laid| laid != theme);
        if recoloured && !matches!(self.stage, Stage::Measuring) {
            self.lay_out(Pass::First, cx);
        }
        match &self.stage {
            Stage::Drawn(drawing) => div()
                .id("mermaid")
                .size_full()
                .overflow_x_scroll()
                .child(drawn(drawing))
                .into_any_element(),
            Stage::Unframed => div()
                .p(px(16.))
                .text_color(theme.muted)
                .child(UNFRAMED)
                .into_any_element(),
            Stage::Measuring | Stage::Failed => div().into_any_element(),
        }
    }
}

fn drawn(drawing: &Drawing) -> impl IntoElement {
    div()
        .relative()
        .flex_none()
        .w(px(drawing.width))
        .h(px(drawing.height))
        .children(drawing.pieces.iter().map(piece))
}

fn piece(piece: &Piece) -> AnyElement {
    match piece {
        Piece::Shape(boxed) => canvas()
            .draw(boxed.commands.clone())
            .absolute()
            .left(px(boxed.origin[0]))
            .top(px(boxed.origin[1]))
            .w(px(boxed.size[0]))
            .h(px(boxed.size[1]))
            .into_any_element(),
        Piece::Label(label) => label_at(label),
    }
}

fn label_at(label: &Label) -> AnyElement {
    let lines = div()
        .flex_none()
        .flex()
        .flex_col()
        .whitespace_nowrap()
        .text_size(px(label.size))
        .font_weight(view::FontWeight(label.weight))
        .text_color(label.color)
        .children(label.lines.iter().map(|line| div().child(line.clone())));
    let anchored = div()
        .absolute()
        .left(px(label.at[0]))
        .top(px(label.at[1]))
        .w(px(0.))
        .h(px(0.))
        .flex()
        .items_center();
    let anchored = match label.anchor {
        TextAnchor::Start => anchored.justify_start().child(lines.items_start()),
        TextAnchor::Middle => anchored.justify_center().child(lines.items_center()),
        TextAnchor::End => anchored.justify_end().child(lines.items_end()),
    };
    anchored.into_any_element()
}

export_view!(Mermaid);

#[cfg(test)]
#[path = "drawn/tests.rs"]
mod tests;
