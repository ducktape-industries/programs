//! A letter on its paper, as whoever gets it will see it: its heads, a rule, its text. What is an example and
//! what goes or comes where it takes the place of another letter stand on a ground of their own, and a legend
//! under the paper says what each ground means.
use super::*;
use crate::{HighlightStyle, StrikethroughStyle, StyledText};

/// How a stretch of a letter is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inking {
    Said,
    Example,
    Gone,
    New,
}

/// A stretch of a letter in one inking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inked {
    pub text: String,
    pub inking: Inking,
}

impl Inked {
    pub fn new(text: impl Into<String>, inking: Inking) -> Inked {
        Inked {
            text: text.into(),
            inking,
        }
    }
}

/// A letter: what stands over its text by label, and the text with its line breaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paper {
    pub heads: Vec<(String, Vec<Inked>)>,
    pub text: Vec<Inked>,
}

impl Paper {
    pub fn has(&self, inking: Inking) -> bool {
        let heads = self.heads.iter().flat_map(|(_, said)| said);
        let mut each = heads.chain(&self.text);
        each.any(|inked| inked.inking == inking)
    }
}

/// The ground and the colour of the words.
fn colours(inking: Inking, theme: &Theme) -> Option<(Hsla, Hsla)> {
    match inking {
        Inking::Said => None,
        Inking::Example => Some((theme.highlight_soft, theme.foreground)),
        Inking::Gone => Some((theme.danger_soft, theme.danger)),
        Inking::New => Some((theme.success_soft, theme.success)),
    }
}

/// The words of a letter as one text.
pub fn inked(said: &[Inked], theme: &Theme) -> StyledText {
    let mut from = 0;
    let parts = said.iter().filter_map(|part| {
        let range = from..from + part.text.len();
        from = range.end;
        let (ground, colour) = colours(part.inking, theme)?;
        let struck = StrikethroughStyle {
            thickness: px(1.),
            color: None,
        };
        let look = HighlightStyle {
            background_color: Some(ground),
            color: Some(colour),
            strikethrough: (part.inking == Inking::Gone).then_some(struck),
            ..HighlightStyle::default()
        };
        Some((range, look))
    });
    let parts: Vec<_> = parts.filter(|(range, _)| !range.is_empty()).collect();
    let whole: String = said.iter().map(|part| part.text.as_str()).collect();
    StyledText::new(whole).with_highlights(parts)
}

/// What stands beside a column of labels, wide enough for the longest of them.
pub fn labels_width<'a>(labels: impl IntoIterator<Item = &'a str>, ladder: &Ladder) -> Rems {
    let widest = labels.into_iter().map(at_most_wide).fold(0., f32::max);
    Rems(widest * ladder.secondary.size.0)
}

pub fn paper(
    id: impl Into<ElementId>,
    paper: &Paper,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let labels = paper.heads.iter().map(|(label, _)| label.as_str());
    let labels = labels_width(labels, ladder);
    let head = |(at, (label, said)): (usize, &(String, Vec<Inked>))| {
        let label = div()
            .flex_none()
            .w(labels)
            .text_color(theme.muted)
            .child(label.clone());
        div()
            .id(("paper-head", at))
            .flex()
            .gap(space::MD)
            .child(label)
            .child(div().flex_1().min_w_0().child(inked(said, theme)))
    };
    let heads = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .p(space::LG)
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
        .children(paper.heads.iter().enumerate().map(head));
    let text = div()
        .id("paper-text")
        .p(space::LG)
        .text_type(ladder.body)
        .child(inked(&paper.text, theme));
    div()
        .id(id)
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .bg(theme.background)
        .border_1()
        .border_color(theme.border_strong)
        .text_color(theme.foreground)
        .child(heads)
        .child(text)
}

/// What the grounds on a paper mean, each beside a swatch of it.
pub fn paper_legend<'a>(
    means: impl IntoIterator<Item = (Inking, &'a str)>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let each = means.into_iter().filter_map(|(inking, said)| {
        let (ground, colour) = colours(inking, theme)?;
        let edge = match inking {
            Inking::Example => theme.highlight,
            _ => colour,
        };
        let struck = div().h(px(1.)).w_full().bg(colour);
        let swatch = div()
            .flex_none()
            .w(rem(14.))
            .h(rem(12.))
            .px(space::XXS)
            .flex()
            .items_center()
            .bg(ground)
            .border_1()
            .border_color(edge)
            .when(inking == Inking::Gone, |swatch| swatch.child(struck));
        let said = div().min_w_0().child(said.to_owned());
        let said = div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(space::XS)
            .child(swatch)
            .child(said);
        Some(said)
    });
    div()
        .flex()
        .flex_wrap()
        .gap_x(space::LG)
        .gap_y(space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .children(each)
}
