//! The menu a name being typed opens at its field: above or below it, wherever has more room, each
//! choice a row with its picture and hint, the picked one drawn as chosen.
use std::ops::Range;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::wire::keyboard::{Key, Named};
use view::{
    Anchor, AnchoredPositionMode, Bounds, Deferred, Edges, FontWeight, HighlightStyle, Img,
    Modifiers, Pixels, Point, Rems, StyledText, UniformList, UniformListScrollHandle, wire,
};

use crate::MentionChoice;

pub const MENU_ROWS: f32 = 12.;

/// Where an element was drawn, in window pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl From<&Bounds<Pixels>> for Place {
    fn from(bounds: &Bounds<Pixels>) -> Self {
        Self {
            x: bounds.origin.x.into(),
            y: bounds.origin.y.into(),
            width: bounds.size.width.into(),
            height: bounds.size.height.into(),
        }
    }
}

/// Where the menu opens: its corner, the corner it hangs from, its width and the room it has.
pub struct Opening {
    pub at: Point<Pixels>,
    pub anchor: Anchor,
    pub width: Pixels,
    pub room: Pixels,
}

pub fn opening(field: Place, pane: Place, rem: f32, row: Rems) -> Option<Opening> {
    let margin = f32::from(design::space::SM.to_pixels(px(rem)));
    let above = field.y - pane.y - margin;
    let below = pane.y + pane.height - (field.y + field.height) - margin;
    let upward = above >= below;
    let (anchor, y, room) = match upward {
        true => (Anchor::BottomLeft, field.y, above),
        false => (Anchor::TopLeft, field.y + field.height, below),
    };
    let fits = room > 0.;
    let most = f32::from(row.to_pixels(px(rem))) * MENU_ROWS + 2.;
    fits.then(|| Opening {
        at: Point {
            x: px(field.x),
            y: px(y),
        },
        anchor,
        width: px(field.width),
        room: px(room.min(most)),
    })
}

pub fn height(text: design::Type) -> Rems {
    text.line.unwrap_or(Rems(text.size.0 * 1.25))
}

pub fn picture(shown: &str, blob: &str, height: Rems) -> Img {
    let shown = shown.to_owned();
    blob_img(vec![blob.to_owned()])
        .size(height)
        .flex_none()
        .object_fit(ObjectFit::Contain)
        .with_fallback(move || div().child(shown.clone()).into_any_element())
}

pub fn mention_style(theme: &Theme) -> HighlightStyle {
    HighlightStyle {
        color: Some(theme.link),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    }
}

pub fn drawn(
    text: impl Into<SharedString>,
    mentions: impl IntoIterator<Item = Range<usize>>,
    theme: &Theme,
) -> StyledText {
    let style = mention_style(theme);
    StyledText::new(text).with_highlights(mentions.into_iter().map(|range| (range, style)))
}

pub fn menu_claims() -> Vec<wire::KeyClaim> {
    [
        Named::Enter,
        Named::ArrowUp,
        Named::ArrowDown,
        Named::Escape,
    ]
    .map(|key| wire::KeyClaim {
        key: Key::Named(key),
        modifiers: Modifiers::default(),
        command: false,
    })
    .into()
}

pub type Pick = Rc<dyn Fn(&str, &mut Window, &mut App)>;
pub type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// One row of the menu: a choice, its picture and hint, and whether it is the picked one.
#[derive(IntoElement)]
pub struct Item {
    pub id: ElementId,
    pub glyph: Option<SharedString>,
    pub label: SharedString,
    pub hint: Option<SharedString>,
    pub picture: Option<String>,
    pub selected: bool,
    pub on_click: Option<Click>,
}

impl RenderOnce for Item {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let line = height(design::Type::size(design::text::BODY));
        let picture = (self.picture.as_ref()).map(|blob| picture(&self.label, blob, line));
        let glyph = (self.glyph.as_ref()).map(|glyph| {
            design::icon(glyph, line)
                .flex_none()
                .text_color(theme.muted)
        });
        let name = match &self.hint {
            Some(hint) => format!("{}, {hint}", self.label).into(),
            None => self.label.clone(),
        };
        let hint = self.hint.map(|hint| {
            let id = ElementId::Name(format!("{}/hint", self.id).into());
            design::badge(
                id,
                hint,
                &design::POINTER,
                theme.warning,
                theme.warning_soft,
            )
        });
        let (ground, ink) = match self.selected {
            true => (theme.accent_soft, theme.accent_foreground),
            false => (theme.background, theme.foreground),
        };
        let mut row = div()
            .id(self.id)
            .role(Role::ListBoxOption)
            .aria_label(name)
            .aria_selected(self.selected)
            .focusable()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .min_h(design::size::ROW)
            .px_2()
            .bg(ground)
            .text_color(ink)
            .text_size(design::text::BODY)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .children(glyph)
                    .children(picture)
                    .child(self.label),
            )
            .children(hint);
        if let Some(on_click) = self.on_click {
            row = row.on_click(on_click);
        }
        row
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRow {
    Head(usize),
    Choice(usize),
}

pub fn menu_rows<'a>(groups: impl IntoIterator<Item = Option<&'a str>>) -> Vec<MenuRow> {
    let mut rows = Vec::new();
    let mut open = None;
    for (index, group) in groups.into_iter().enumerate() {
        if group.is_some() && group != open {
            rows.push(MenuRow::Head(index));
        }
        open = group;
        rows.push(MenuRow::Choice(index));
    }
    rows
}

pub fn menu_row_of(rows: &[MenuRow], index: usize) -> usize {
    let row = rows.iter().position(|row| *row == MenuRow::Choice(index));
    row.unwrap_or(index)
}

#[derive(IntoElement)]
pub struct Head {
    pub id: ElementId,
    pub label: SharedString,
}

impl RenderOnce for Head {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        div()
            .id(self.id)
            .role(Role::Heading)
            .aria_level(2)
            .w_full()
            .flex()
            .items_center()
            .min_h(design::size::ROW)
            .px_2()
            .bg(theme.background)
            .text_color(theme.muted)
            .text_size(design::text::CAPTION)
            .font_weight(FontWeight::MEDIUM)
            .child(self.label)
    }
}

pub fn menu(
    key: &str,
    opening: Opening,
    matches: Rc<[MentionChoice]>,
    selected: usize,
    on_pick: Option<Pick>,
    scroll: &UniformListScrollHandle,
    theme: &Theme,
) -> Deferred {
    let menu_key = key.to_owned();
    let groups = matches.iter().map(|choice| choice.group.as_deref());
    let shown: Rc<[MenuRow]> = menu_rows(groups).into();
    let rows = uniform_list(
        ElementId::Name(format!("{key}/mentions").into()),
        shown.len(),
        move |range, _, _| {
            range
                .map(|row| {
                    let index = match shown[row] {
                        MenuRow::Head(index) => {
                            let group = matches[index].group.clone().unwrap_or_default();
                            let id = format!("{menu_key}/mention-group/{group}");
                            let head = Head {
                                id: ElementId::Name(id.into()),
                                label: group.into(),
                            };
                            return head.into_any_element();
                        }
                        MenuRow::Choice(index) => index,
                    };
                    let choice = &matches[index];
                    let on_click = on_pick.clone().map(|pick| {
                        let token = choice.token.clone();
                        let click: Click =
                            Box::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                pick(&token, window, cx)
                            });
                        click
                    });
                    Item {
                        id: ElementId::Name(format!("{menu_key}/mention/{}", choice.token).into()),
                        glyph: None,
                        label: choice.shown().into(),
                        hint: choice.hint.clone().map(Into::into),
                        picture: choice.picture.clone(),
                        selected: index == selected,
                        on_click,
                    }
                    .into_any_element()
                })
                .collect::<Vec<_>>()
        },
    )
    .track_scroll(scroll);
    popup(key, opening, rows, theme)
}

pub fn popup(key: &str, opening: Opening, rows: UniformList, theme: &Theme) -> Deferred {
    let rows = rows
        .with_sizing_behavior(ListSizingBehavior::Infer)
        .flex_shrink(1.)
        .min_h(px(0.));
    let frame = div()
        .id(ElementId::Name(format!("{key}/mention-menu").into()))
        .role(Role::ListBox)
        .aria_label("People")
        .w(opening.width)
        .max_h(opening.room)
        .flex()
        .flex_col()
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg()
        .occlude()
        .child(rows);
    deferred(
        anchored()
            .position(opening.at)
            .anchor(opening.anchor)
            .position_mode(AnchoredPositionMode::Window)
            .snap_to_window_with_margin(Edges::all(design::space::SM))
            .child(frame),
    )
}
