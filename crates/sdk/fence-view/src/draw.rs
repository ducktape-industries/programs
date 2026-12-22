//! One fenced block drawn: a diagram at the scale it picks for the room layout gives it, zoomed by two
//! buttons or a pinch and scrolled sideways past that room, or a json-render screen; the switch to its
//! source, its source while edited, and why a source draws nothing.
use rusty_mermaid_core::TextAnchor;
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{ClickEvent, Div};

use crate::diagram::{Drawing, Label, Piece, Shown, Zoom};
use crate::{Fences, Picture};

const ZOOM_STEP: f32 = 2.;
const SHOW_SOURCE: &str = "Show source";
const ZOOM_IN: &str = "Zoom in";
const ZOOM_OUT: &str = "Zoom out";

impl Picture {
    fn icon(self) -> &'static str {
        match self {
            Self::Diagram => "workflow",
            Self::Screen => "layout-dashboard",
        }
    }

    fn show(self) -> &'static str {
        match self {
            Self::Diagram => "Show diagram",
            Self::Screen => "Show screen",
        }
    }

    fn not_drawn(self) -> &'static str {
        match self {
            Self::Diagram => "This diagram could not be drawn",
            Self::Screen => "This screen could not be drawn",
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
/// and the code that stands where its picture does not.
pub struct Fence<'a> {
    pub key: Key<'a>,
    pub lang: &'a str,
    pub text: &'a str,
    pub source: Source,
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
    ladder: &'a Ladder,
    theme: &'a Theme,
}

impl Look<'_> {
    fn framed(&self, drawn: bool) -> Div {
        let column = div().w_full().min_w_0().flex().flex_col().gap(space::SM);
        match (self.source, drawn) {
            (Source::Read, false) => column,
            (Source::Read, true) => column
                .border_1()
                .border_color(self.theme.border)
                .p(space::MD),
            (Source::Editable | Source::Edited, _) => {
                column.bg(self.theme.surface).p(space::MD).rounded_md()
            }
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
    pub fn draw<V: View>(
        &self,
        fence: Fence<'_>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<V>,
    ) -> AnyElement {
        let Some(picture) = Picture::of(fence.lang) else {
            return fence.code;
        };
        let look = Look {
            picture,
            source: fence.source,
            ladder,
            theme,
        };
        match picture {
            Picture::Diagram => self.draw_diagram(fence, look, cx),
            Picture::Screen => self.draw_screen(fence, look, cx),
        }
    }

    fn source_chosen(&self, place: &str) -> bool {
        let held = self.held.borrow();
        held.blocks
            .get(place)
            .is_some_and(|block| block.source_chosen)
    }

    fn draw_diagram<V: View>(
        &self,
        fence: Fence<'_>,
        look: Look<'_>,
        cx: &mut Context<V>,
    ) -> AnyElement {
        let Fence {
            key, lang, text, ..
        } = fence;
        let place = key.place;
        let shown = match look.source {
            Source::Edited => self.laid_out(place, text, look.theme),
            Source::Read | Source::Editable => Some(self.lay_out(place, text, look.theme, cx)),
        };
        let source_chosen = self.source_chosen(place);
        let shows_source = source_chosen | (look.source == Source::Edited);
        let why = match &shown {
            Some(Shown::Failed(why)) => Some(look.why(place, why.clone())),
            _ => None,
        };
        let (body, zoom, drawn) = match (shown, shows_source) {
            (Some(Shown::Drawn(drawing)), false) => {
                let zoom = self.zoom(place);
                let scaled = self.scaled(place, &drawing, zoom, cx);
                (scaled.into_any_element(), zoom, true)
            }
            (Some(Shown::Measuring), false) => (div().into_any_element(), None, true),
            _ => (fence.code, None, false),
        };
        let zooms = zoom
            .filter(Zoom::zooms)
            .map(|zoom| self.zoom_buttons(place, zoom, look, cx));
        let head =
            look.head(lang)
                .children(zooms)
                .child(self.switch(place, source_chosen, look, cx));
        look.framed(drawn)
            .child(head)
            .child(body)
            .children(why)
            .into_any_element()
    }

    fn draw_screen<V: View>(
        &self,
        fence: Fence<'_>,
        look: Look<'_>,
        cx: &mut Context<V>,
    ) -> AnyElement {
        let Fence {
            key, lang, text, ..
        } = fence;
        let unread = match look.source {
            Source::Edited => None,
            Source::Read | Source::Editable => self.screens.unread(key.block, text),
        };
        let source_chosen = self.source_chosen(key.place);
        let shows_source = source_chosen | unread.is_some() | (look.source == Source::Edited);
        let head = look.head(match shows_source {
            true => lang,
            false => "",
        });
        let head = match look.source {
            Source::Read => head,
            Source::Editable | Source::Edited => {
                head.child(self.switch(key.place, source_chosen, look, cx))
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
        let Look { ladder, theme, .. } = look;
        let screen = self.screens.draw(key.block, text, ladder, theme, cx);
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

    fn switch<V: View>(
        &self,
        place: &str,
        source_chosen: bool,
        look: Look<'_>,
        cx: &mut Context<V>,
    ) -> impl IntoElement + use<V> {
        let (icon, label) = match source_chosen {
            true => (look.picture.icon(), look.picture.show()),
            false => ("code", SHOW_SOURCE),
        };
        let (fences, of) = (self.clone(), place.to_owned());
        let turned = cx.listener(move |_: &mut V, _: &ClickEvent, _, cx| {
            fences.change(&of, cx, |block| {
                block.source_chosen = !block.source_chosen;
                true
            })
        });
        design::icon_button(
            format!("{place}-switch"),
            design::icon(icon, look.ladder.icon_row),
            label,
            look.ladder,
            look.theme,
            turned,
        )
    }

    fn zoom(&self, place: &str) -> Option<Zoom> {
        self.held.borrow().blocks.get(place)?.diagram.zoom()
    }

    fn zoom_buttons<V: View>(
        &self,
        place: &str,
        zoom: Zoom,
        look: Look<'_>,
        cx: &mut Context<V>,
    ) -> Div {
        let button = |name: &str, icon: &'static str, label: &'static str, by: f32| {
            let (fences, of) = (self.clone(), place.to_owned());
            let zoomed = cx.listener(move |_: &mut V, _: &ClickEvent, _, cx| {
                fences.change(&of, cx, |block| block.diagram.zoom_by(by))
            });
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

    fn scaled<V: View>(
        &self,
        place: &str,
        drawing: &Drawing,
        zoom: Option<Zoom>,
        cx: &mut Context<V>,
    ) -> impl IntoElement + use<V> {
        let (fences, of) = (self.clone(), place.to_owned());
        let heard = cx.listener(move |_: &mut V, bounds: &Bounds<Pixels>, _, cx| {
            let room = f32::from(bounds.size.width);
            fences.change(&of, cx, |block| block.diagram.heard_room(room))
        });
        let (fences, of) = (self.clone(), place.to_owned());
        let pinched = cx.listener(move |_: &mut V, pinch: &PinchEvent, _, cx| {
            fences.change(&of, cx, |block| block.diagram.zoom_by(1. + pinch.delta))
        });
        let scaled = zoom.map(|zoom| {
            let scale = zoom.scale;
            div()
                .id(format!("{place}-drawing"))
                .relative()
                .flex_none()
                .w(px(drawing.width * scale))
                .h(px(drawing.height * scale))
                .children(drawing.pieces.iter().map(|drawn| piece(drawn, scale)))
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
}

fn piece(piece: &Piece, scale: f32) -> AnyElement {
    match piece {
        Piece::Shape(boxed) => canvas()
            .draw(boxed.commands(scale))
            .absolute()
            .left(px(boxed.origin[0] * scale))
            .top(px(boxed.origin[1] * scale))
            .w(px(boxed.size[0] * scale))
            .h(px(boxed.size[1] * scale))
            .into_any_element(),
        Piece::Label(label) => label_at(label, scale),
    }
}

fn label_at(label: &Label, scale: f32) -> AnyElement {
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
        .left(px(label.at[0] * scale))
        .top(px(label.at[1] * scale))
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
