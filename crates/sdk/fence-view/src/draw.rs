//! One fenced block drawn: a diagram at the scale it picks for the room layout gives it, zoomed by two
//! buttons or a pinch and scrolled sideways past that room, or a json-render screen; the switch to its
//! source, its source while edited, and why a source draws nothing.
use json_render::{Setting, Stance};
use rusty_mermaid_core::TextAnchor;
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{ClickEvent, Div};

use crate::diagram::{Drawing, Label, Piece, Shown, Zoom};
use crate::{Block, Fences, Picture, change};

const ZOOM_STEP: f32 = 2.;
const SHOW_SOURCE: Words = Words::new("Show source", "원문 보기");
const ZOOM_IN: Words = Words::new("Zoom in", "확대");
const ZOOM_OUT: Words = Words::new("Zoom out", "축소");
const READS_AS: Words = Words::new(
    "Diagram, its words in the order they are drawn. Show source reads how they join.",
    "다이어그램입니다. 내용을 그려진 순서대로 읽습니다. 연결 관계는 ‘원문 보기’에서 확인하세요.",
);

impl Picture {
    fn icon(self) -> &'static str {
        match self {
            Self::Diagram => "workflow",
            Self::Screen => "layout-dashboard",
        }
    }

    fn show(self) -> &'static str {
        match self {
            Self::Diagram => says!("Show diagram", "다이어그램 보기"),
            Self::Screen => says!("Show screen", "화면 보기"),
        }
    }

    fn not_drawn(self) -> &'static str {
        match self {
            Self::Diagram => says!(
                "This diagram could not be drawn",
                "이 다이어그램을 그리지 못했습니다"
            ),
            Self::Screen => says!(
                "This screen could not be drawn",
                "이 화면을 그리지 못했습니다"
            ),
        }
    }
}

/// Which block a fence is, by which its screen and what a reader settled there go, and the place it
/// is drawn, by which a diagram's room and zoom, the switch and every other element go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key<'a> {
    pub block: &'a str,
    pub place: &'a str,
}

impl<'a> Key<'a> {
    pub fn of_one_place(block: &'a str) -> Self {
        let place = block;
        Self { block, place }
    }
}

/// One fenced block: its key, its language, its text, what its reader may do with that text here,
/// how its picture stands, when it was written, in milliseconds, where the place it stands in knows,
/// and the code that stands where its picture does not.
pub struct Fence<'a> {
    pub key: Key<'a>,
    pub lang: &'a str,
    pub text: &'a str,
    pub source: Source,
    pub stance: Stance,
    pub written: Option<u64>,
    pub code: AnyElement,
}

/// What a block's reader may do with its text where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// It is read alone: a screen stands bare, as its message or document has it.
    Read,
    /// It is edited in place, once the reader switches to it.
    Editable,
    /// It is being edited: it stands as its code, and nothing is laid out.
    Edited,
}

#[derive(Clone, Copy)]
struct Look<'a> {
    picture: Picture,
    source: Source,
    stance: Stance,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

impl Look<'_> {
    fn framed(&self, drawn: bool) -> Div {
        let column = div().w_full().min_w_0().flex().flex_col().gap(space::SM);
        match (self.source, drawn) {
            (Source::Read, false) => column,
            (Source::Read, true) if self.stance == Stance::Ruled => {
                let ruled = design::ruled(self.theme);
                ruled.gap(space::SM).py(space::LG)
            }
            (Source::Read, true) => column
                .border_1()
                .border_color(self.theme.border)
                .p(space::MD),
            (Source::Editable | Source::Edited, _) => column.bg(self.theme.surface).p(space::MD),
        }
    }

    fn head(&self, lang: &str) -> Div {
        let caption = div()
            .flex_1()
            .text_size(design::text::CAPTION)
            .text_color(self.theme.muted)
            .child(lang.trim().to_owned());
        div().flex().items_center().child(caption)
    }

    fn why(&self, place: &str, why: String) -> impl IntoElement + use<> {
        div()
            .id(format!("{place}-failed"))
            .text_size(design::text::CAPTION)
            .text_color(self.theme.danger)
            .child(format!("{}: {why}", self.picture.not_drawn()))
    }
}

impl Fences {
    pub fn draw(
        &self,
        fence: Fence<'_>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut App,
    ) -> AnyElement {
        let Some(picture) = Picture::of(fence.lang) else {
            return fence.code;
        };
        let look = Look {
            picture,
            source: fence.source,
            stance: fence.stance,
            ladder,
            theme,
        };
        let block = self.block(fence.key.place, cx);
        match picture {
            Picture::Diagram => self.draw_diagram(fence, &block, look),
            Picture::Screen => self.draw_screen(fence, &block, look, cx),
        }
    }

    fn draw_diagram(&self, fence: Fence<'_>, block: &Entity<Block>, look: Look<'_>) -> AnyElement {
        let Fence {
            key, lang, text, ..
        } = fence;
        let place = key.place;
        let (held, labels) = (block.get(), self.labels().get());
        let shown = match look.source {
            Source::Edited => held.diagram.stands(text, look.theme, &labels),
            Source::Read | Source::Editable => {
                Some(held.diagram.lay_out(text, look.theme, &labels))
            }
        };
        let source_chosen = held.source_chosen;
        let shows_source = source_chosen | (look.source == Source::Edited);
        let why = match &shown {
            Some(Shown::Failed(why)) => Some(look.why(place, why.clone())),
            _ => None,
        };
        let (body, zoom, drawn) = match (shown, shows_source) {
            (Some(Shown::Drawn(drawing)), false) => {
                let zoom = held.diagram.zoom();
                let scaled = scaled(block, place, &drawing, zoom);
                (scaled.into_any_element(), zoom, true)
            }
            (Some(Shown::Measuring), false) => (div().into_any_element(), None, true),
            _ => (fence.code, None, false),
        };
        let zooms = zoom
            .filter(Zoom::zooms)
            .map(|zoom| zoom_buttons(block, place, zoom, look));
        let head = look
            .head(lang)
            .children(zooms)
            .child(switch(block, place, source_chosen, look));
        look.framed(drawn)
            .child(head)
            .child(body)
            .children(why)
            .into_any_element()
    }

    fn draw_screen(
        &self,
        fence: Fence<'_>,
        block: &Entity<Block>,
        look: Look<'_>,
        cx: &mut App,
    ) -> AnyElement {
        let Fence {
            key,
            lang,
            text,
            written,
            ..
        } = fence;
        let unread = match look.source {
            Source::Edited => None,
            Source::Read | Source::Editable => self.screens.unread(key.block, text, cx),
        };
        let source_chosen = block.get().source_chosen;
        let shows_source = source_chosen | unread.is_some() | (look.source == Source::Edited);
        let head = look.head(match shows_source {
            true => lang,
            false => "",
        });
        let head = match look.source {
            Source::Read => head,
            Source::Editable | Source::Edited => {
                head.child(switch(block, key.place, source_chosen, look))
            }
        };
        if shows_source {
            return look
                .framed(false)
                .child(head)
                .child(fence.code)
                .children(unread.map(|why| look.why(key.place, why)))
                .into_any_element();
        }
        let Look {
            stance,
            ladder,
            theme,
            ..
        } = look;
        let setting = Setting {
            stance,
            written,
            place: Some(key.place),
        };
        let screen = (self.screens).draw_as(setting, key.block, text, ladder, theme, cx);
        match look.source {
            Source::Read => screen,
            Source::Editable | Source::Edited => div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .child(head)
                .child(screen)
                .into_any_element(),
        }
    }
}

fn switch(
    block: &Entity<Block>,
    place: &str,
    source_chosen: bool,
    look: Look<'_>,
) -> impl IntoElement + use<> {
    let (icon, label) = match source_chosen {
        true => (look.picture.icon(), look.picture.show()),
        false => ("code", SHOW_SOURCE.said()),
    };
    let block = block.clone();
    let turned = move |_: &ClickEvent, _: &mut Window, app: &mut App| {
        change(&block, app, |block| {
            block.source_chosen = !block.source_chosen;
            true
        });
    };
    design::icon_button(
        format!("{place}-switch"),
        design::icon(icon, look.ladder.icon_row),
        label,
        look.ladder,
        look.theme,
        turned,
    )
}

fn zoom_buttons(block: &Entity<Block>, place: &str, zoom: Zoom, look: Look<'_>) -> Div {
    let button = |name: &str, icon: &'static str, label: Words, by: f32| {
        let block = block.clone();
        let zoomed = move |_: &ClickEvent, _: &mut Window, app: &mut App| {
            change(&block, app, |block| block.diagram.zoom_by(by));
        };
        design::icon_button(
            format!("{place}-{name}"),
            design::icon(icon, look.ladder.icon_row),
            label,
            look.ladder,
            look.theme,
            zoomed,
        )
    };
    let shrink = button("shrink", "zoom-out", ZOOM_OUT, 1. / ZOOM_STEP);
    let grow = button("grow", "zoom-in", ZOOM_IN, ZOOM_STEP);
    div()
        .flex()
        .items_center()
        .child(shrink.enabled(zoom.shrinks()))
        .child(grow.enabled(zoom.grows()))
}

fn scaled(
    block: &Entity<Block>,
    place: &str,
    drawing: &Drawing,
    zoom: Option<Zoom>,
) -> impl IntoElement + use<> {
    let (roomed, zoomed) = (block.clone(), block.clone());
    let heard = move |bounds: &Bounds<Pixels>, _: &mut Window, app: &mut App| {
        let room = f32::from(bounds.size.width);
        change(&roomed, app, |block| block.diagram.heard_room(room));
    };
    let pinched = move |pinch: &PinchEvent, _: &mut Window, app: &mut App| {
        change(&zoomed, app, |block| {
            block.diagram.zoom_by(1. + pinch.delta)
        });
    };
    let scaled = zoom.map(|zoom| {
        let scale = zoom.scale;
        div()
            .id(format!("{place}-drawing"))
            .role(Role::Group)
            .aria_label(READS_AS)
            .relative()
            .flex_none()
            .w(px(drawing.width * scale))
            .h(px(drawing.height * scale))
            .children((drawing.pieces.iter()).map(|drawn| piece(drawn, drawing.from, scale)))
    });
    let room = div()
        .id(place.to_owned())
        .w_full()
        .flex()
        .overflow_x_scroll()
        .on_pinch(pinched)
        .children(scaled);
    sensor(format!("{place}-room"), room)
        .w_full()
        .on_bounds(heard)
}

fn piece(piece: &Piece, from: [f32; 2], scale: f32) -> AnyElement {
    let stands = |at: [f32; 2]| [0, 1].map(|axis| px((at[axis] - from[axis]) * scale));
    match piece {
        Piece::Shape(boxed) => {
            let [left, top] = stands(boxed.origin);
            canvas()
                .draw(boxed.commands(scale))
                .absolute()
                .left(left)
                .top(top)
                .w(px(boxed.size[0] * scale))
                .h(px(boxed.size[1] * scale))
                .into_any_element()
        }
        Piece::Label(label) => label_at(label, stands(label.at), scale),
    }
}

fn label_at(label: &Label, [left, top]: [Pixels; 2], scale: f32) -> AnyElement {
    let lines = div()
        .flex_none()
        .flex()
        .flex_col()
        .whitespace_nowrap()
        .text_size(px(label.size * scale))
        .font_weight(view::FontWeight(label.weight))
        .text_color(label.color)
        .children(label.lines.iter().map(|line| div().child(line.clone())));
    let anchored = div()
        .absolute()
        .left(left)
        .top(top)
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
