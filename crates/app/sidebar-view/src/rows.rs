//! The rows of Desk, Workspace and Resources as each is lowered: all a row draws is in what it is
//! handed, so a list lowers again the rows whose own moved and no other, and what a row does acts on
//! its own spot, wherever the list has moved it by then.
use std::rc::Rc;

use store::glance::GlanceMark;
use view::design::{self, Ladder};
use view::prelude::*;
use view::wire::Action;
use view::{Div, Stateful};

use crate::menu::{At, Target};
use crate::model::{OpenItem, names_an_app};
use crate::phone::rows_rest;
use crate::picks::{spot_of, target_of};
use crate::render::Drawn;
use crate::resources::{self, Picked, Raise, Raised, Shown, Stands, Wears};
use crate::workspace::Holder;
use crate::{Sidebar, Spot, words};

/// All an item's row on Desk draws: the row, and the `title` it goes by here. What stands `beside` its
/// title is the nearest folder it is filed in, and under a finger what its program is called or what an
/// app says of itself now, with what those words are to the reader (`mark`); `described` is what a
/// screen reader adds. It `rides` with the page while a finger pulls that. A row the hand is at listens
/// to it no more.
#[derive(Clone, PartialEq)]
pub(crate) struct DeskRow {
    pub(crate) key: String,
    pub(crate) item: OpenItem,
    pub(crate) title: String,
    pub(crate) address: Option<String>,
    pub(crate) drawn: Drawn,
    pub(crate) beside: Option<String>,
    pub(crate) mark: GlanceMark,
    pub(crate) described: String,
    pub(crate) wears: Wears,
    pub(crate) stands: Stands,
    pub(crate) came: Option<usize>,
    pub(crate) rides: bool,
    pub(crate) hand_is_at: bool,
}

impl DeskRow {
    pub(crate) fn id(&self) -> String {
        format!("row-{}", self.key)
    }

    fn picked(&self) -> Picked {
        Picked {
            program: self.item.program.clone(),
            item: self.item.item.clone(),
            title: self.title.clone(),
        }
    }
}

impl Sidebar {
    pub(crate) fn wears(&self, front: Option<&str>, program: &str, item: &str) -> Wears {
        let key = self.desk.rows.key(program, item);
        Wears {
            front: front == Some(key.as_str()),
            unread: self.desk.rows.is_unread(program, item),
        }
    }

    /// What a program and what is named in it are: an app, or a thing of the program the rail names.
    pub(crate) fn is_of(&self, program: &str, item: &str) -> String {
        match names_an_app(item) {
            true => words::APP.to_owned(),
            false => self.rail_label(program),
        }
    }

    pub(crate) fn described(&self, item: &OpenItem, within: Option<&str>) -> String {
        let of = self.is_of(&item.program, &item.item);
        let now = self.glance_on_desk(item).map(|glance| glance.words.clone());
        let within = within.map(|folder| say!(in_folder, folder));
        let starred = item.favourite.then(|| say!(starred).to_owned());
        let said = std::iter::once(of).chain(now).chain(within);
        said.chain(starred).collect::<Vec<_>>().join(", ")
    }

    pub(crate) fn line_row(
        &self,
        shown: &Shown,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (spot, target) = (spot_of(&shown.line), target_of(&shown.line));
        let anchor = shown
            .measures_gear
            .then(|| self.anchor(cx).into_any_element());
        let row = resources::line(shown, ladder, theme, &raise(&spot, &target, cx), anchor)
            .when_some(shown.of.clone(), |row, of| row.aria_description(of));
        let Some(spot) = spot else {
            return row;
        };
        let row = match &target {
            Some(target) => shows_its_menu(row, shown.line.id(), target.clone(), cx),
            None => row,
        };
        row.when_some(shown.address.clone(), |row, address| row.resource(address))
            .on_click(presses(spot, target, cx))
    }

    pub(crate) fn desk_row(
        &self,
        shown: &DeskRow,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let DeskRow {
            key,
            item,
            wears,
            stands,
            ..
        } = shown;
        let starred = (item.program.clone(), item.item.clone(), item.title.clone());
        let remove_key = key.clone();
        let star_name = match item.favourite {
            true => words::UNSTAR,
            false => words::STAR,
        };
        let hovered = key.clone();
        let hover = cx.listener(move |view, over: &bool, _, cx| match over {
            true => view.pick(Spot::Row(hovered.clone()), cx),
            false => view.hand_leaves(&hovered, cx),
        });
        let gone_to = key.clone();
        let hand =
            cx.listener(move |view, _: &MouseMoveEvent, _, cx| view.hand_goes_to(&gone_to, cx));
        let target = Target::Row(shown.picked());
        let menu = cx.listener(move |view, event: &MouseDownEvent, window, cx| {
            view.open_menu(target.clone(), At::context(event.position), window, cx)
        });
        let row = resources::item_row(
            shown.id(),
            *wears,
            stands.active,
            stands.depth,
            ladder,
            theme,
        )
        .when(!ladder.narrow, |row| {
            row.gap_x(resources::DESK_SEPARATION)
                .pr(resources::DESK_GAP)
        })
        .aria_selected(wears.front)
        .on_hover(hover)
        .when(!shown.hand_is_at, |row| row.on_mouse_move(hand))
        .on_mouse_down(MouseButton::Right, menu);
        let opens = design::beside(div())
            .id(SharedString::from(format!("open-{key}")))
            .min_h(resources::DESK_NAMES)
            .when(ladder.narrow, |row| row.flex_basis(view::relative(1.)))
            .flex()
            .items_center();
        let opens = resources::face(
            opens,
            key,
            &shown.drawn.icon,
            resources::Name::Desk {
                folder: shown.beside.as_deref(),
                title: &shown.title,
            },
            *wears,
            ladder,
            theme,
        );
        let star = design::star(item.favourite, ladder.icon_row, theme.sidebar_foreground);
        let stars = resources::end_mark(format!("star-{key}"), star, star_name, ladder).on_click(
            cx.listener(move |view, _, _, cx| {
                let (program, item, title) = &starred;
                view.star(program, item, title, cx);
            }),
        );
        let cross = design::icon("x", ladder.icon_row);
        let removes = resources::end_mark(format!("remove-{key}"), cross, words::REMOVE, ladder)
            .on_click(cx.listener(move |view, _, _, cx| {
                view.remove(&remove_key, cx);
            }));
        let row = row
            .child(opens)
            .child(resources::ends().ml_auto().child(stars).child(removes));
        self.lists_on_desk(row, shown, cx)
    }

    /// A row of Desk as an item of its list, whichever way the row itself is drawn.
    pub(crate) fn lists_on_desk(
        &self,
        row: Stateful<Div>,
        shown: &DeskRow,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row = design::sidebar_gap(row, shown.stands.gap)
            .motion(design::appears_in_turn(shown.came, rows_rest(shown.rides)))
            .aria_label(resources::said(&shown.title, shown.wears.unread))
            .aria_description(shown.described.clone())
            .when_some(shown.address.clone(), |row, address| row.resource(address))
            .aria_level(shown.stands.depth + 1);
        let target = Target::Row(shown.picked());
        let row = shows_its_menu(row, shown.key.clone(), target.clone(), cx);
        let presses = presses(Spot::Row(shown.key.clone()), Some(target), cx);
        design::item(row, view::Role::TreeItem, shown.stands.leads).on_click(presses)
    }

    /// A press on a row, by a click, a finger or a key of the list it stands in.
    pub(crate) fn pressed(
        &mut self,
        spot: &Spot,
        target: Option<&Target>,
        click: &ClickEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(click, ClickEvent::Touch(_)) {
            self.press(spot, cx);
            self.picked = None;
            return;
        }
        let is_a_second_click = click.click_count() == 2;
        match target {
            Some(Target::Item(item, _)) if is_a_second_click => self.put_on_desk(item, cx),
            _ => self.press(spot, cx),
        }
    }
}

pub(crate) fn presses(
    spot: Spot,
    target: Option<Target>,
    cx: &mut Context<Sidebar>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |view, click: &ClickEvent, _, cx| {
        view.pressed(&spot, target.as_ref(), click, cx)
    })
}

/// A line that opens its menu to a finger held on it and to a screen reader. A right click opens it
/// where the pointer is, which is the line's own to hear.
pub(crate) fn shows_its_menu(
    row: Stateful<Div>,
    line: String,
    target: Target,
    cx: &mut Context<Sidebar>,
) -> Stateful<Div> {
    let shows = Rc::new(cx.listener(move |view, _: &(), window, cx| {
        view.open_line_menu(&line, target.clone(), window, cx)
    }));
    let held = shows.clone();
    row.when(cx.touch(), |row| {
        row.on_aux_click(move |_, window, app| held(&(), window, app))
    })
    .on_a11y_action(Action::ShowContextMenu, move |_, window, app| {
        shows(&(), window, app)
    })
}

pub(crate) fn raise(
    spot: &Option<Spot>,
    target: &Option<Target>,
    cx: &mut Context<Sidebar>,
) -> Raise {
    let (spot, target) = (spot.clone(), target.clone());
    Rc::new(cx.listener(
        move |view, raised: &Raised, window, cx| match (raised, &spot) {
            (Raised::Hovered, Some(spot)) => view.pick(spot.clone(), cx),
            (Raised::Folded, Some(Spot::Filed(address))) => {
                view.toggle_held(Holder::Entry(address.clone()), cx)
            }
            (Raised::Menu(point), _) => {
                if let Some(target) = &target {
                    let at = match view.phone.held {
                        true => At::Row,
                        false => At::context(*point),
                    };
                    view.open_menu(target.clone(), at, window, cx);
                }
            }
            (Raised::Gear, _) => {
                if let Some(target) = &target {
                    view.open_menu(target.clone(), At::Button, window, cx);
                }
            }
            (Raised::Read, _) => {
                view.workspace.refusal_heard();
                cx.notify();
            }
            (Raised::Hovered | Raised::Folded, _) => {}
        },
    ))
}
