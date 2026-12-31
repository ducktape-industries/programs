//! The sidebar under a finger: one place at a time, Desk, Workspace or Resources, picked by the
//! phone's dock (`View::PLACES`, `host.route`) and told back (`host.showing`), each under its title.
//! A program pressed in Resources shows its list one level in, or goes on Desk while its button
//! there is on.
mod apps;
mod find;
mod pull;

use std::rc::Rc;

use serde::{Deserialize, Serialize};
use store::glance::GlanceMark;
use view::design::{self, Carries as _, Ladder, Orientation, space};
use view::methods::SlotRow;
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use crate::apps::glyph;
use crate::glances::ink;
use crate::menu::{At, Over, Target};
use crate::model::{DeskLine, OpenItem};
use crate::render::{Drawn, desk_gaps, desk_spots, head_shown};
use crate::resources::{self, Stands, end_mark};
use crate::rows::{self, DeskRow};
use crate::tidy::{Chat, Says};
use crate::workspace::Refused;
use crate::{DESK, Longer, MENU, Mode, Sidebar, words};
pub(crate) use find::Find;
use pull::Pull;
pub(crate) use pull::rows_rest;

pub(crate) const ROW_TILE: Rems = design::rem(36.);
const HAIRLINE: Pixels = view::px(1.);

pub(crate) const PLACES: &[view::Place] = &[
    view::Place {
        route: "desk",
        icon: "icons/panels-top-left.svg",
        name: words::DESK.english(),
    },
    view::Place {
        route: "workspace",
        icon: "icons/folders.svg",
        name: words::WORKSPACE.english(),
    },
    view::Place {
        route: "resources",
        icon: "icons/layout-grid.svg",
        name: words::RESOURCES.english(),
    },
];

/// A place the phone's dock offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Place {
    #[default]
    Desk,
    Workspace,
    Resources,
}

impl Place {
    fn of(route: &str) -> Option<Self> {
        match route {
            "desk" => Some(Place::Desk),
            "workspace" => Some(Place::Workspace),
            "resources" => Some(Place::Resources),
            _ => None,
        }
    }

    fn route(self) -> &'static str {
        match self {
            Place::Desk => "desk",
            Place::Workspace => "workspace",
            Place::Resources => "resources",
        }
    }

    fn mode(self) -> Option<Mode> {
        match self {
            Place::Desk => None,
            Place::Workspace => Some(Mode::Workspace),
            Place::Resources => Some(Mode::Resources),
        }
    }
}

/// What the phone shows: whether a finger holds the sidebar at all, its place, the program whose
/// list Resources is in, Desk's second tab, what is looked for by name, while something is, and
/// where a finger has pulled the place, if the host tells of that.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Phone {
    pub(crate) place: Place,
    pub(crate) held: bool,
    within: Option<String>,
    unread_alone: bool,
    #[serde(skip)]
    pub(crate) find: Option<Find>,
    pub(crate) hears_pulls: bool,
    #[serde(skip)]
    pull: Pull,
    /// What Desk stood as when its rows last went with the page: they do until it stands as anything
    /// else.
    #[serde(skip)]
    pulled_with: Option<Vec<String>>,
}

impl Phone {
    pub(crate) fn at_its_place(&self) -> Phone {
        Phone {
            place: self.place,
            held: self.held,
            hears_pulls: self.hears_pulls,
            ..Phone::default()
        }
    }

    pub(crate) fn mode(&self) -> Option<Mode> {
        self.place.mode().filter(|_| self.held)
    }

    pub(crate) fn app(&self) -> Option<&str> {
        self.within.as_deref().filter(|_| self.held)
    }

    pub(crate) fn entered(&self, program: &str) -> bool {
        self.app() == Some(program)
    }
}

impl Sidebar {
    pub(crate) fn tell_place(&mut self, cx: &mut Context<Self>) {
        let held = cx.touch();
        if self.phone.held != held {
            self.phone.held = held;
            cx.notify();
        }
        if self.phone.held {
            cx.set_showing(self.phone.place.route());
        }
    }

    pub(crate) fn turn_to(&mut self, route: &str, cx: &mut Context<Self>) {
        let Some(place) = Place::of(route) else {
            return;
        };
        (self.phone.place, self.phone.find, self.phone.pull) = (place, None, Pull::Rests);
        self.apps.puts_on_desk = false;
        self.over.close_menu_or_question();
        self.enter(None, cx);
        if let Some(mode) = place.mode() {
            self.set_mode(mode, cx);
        }
        cx.notify();
    }

    pub(crate) fn enter(&mut self, program: Option<String>, cx: &mut Context<Self>) {
        if self.phone.within == program {
            return;
        }
        (self.phone.within, self.picked) = (program, None);
        cx.notify();
    }

    pub(crate) fn entered_app(&self) -> Option<&SlotRow> {
        let mut apps = (self.slot.offered()).filter(|row| self.phone.entered(&row.program));
        apps.next()
            .filter(|row| (self.phone.place == Place::Resources) & self.lists(&row.program))
    }

    /// Whether the page that shows is Resources' own, with every app.
    pub(crate) fn shows_the_apps(&self) -> bool {
        let is_over_them = self.phone.find.is_some() | self.entered_app().is_some();
        (self.phone.place == Place::Resources) & !is_over_them
    }

    pub(crate) fn draws_the_list(&self) -> bool {
        match self.phone.place {
            _ if !self.phone.held => true,
            Place::Workspace => true,
            Place::Resources => self.entered_app().is_some(),
            Place::Desk => false,
        }
    }

    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_a_question = self.over.asking().is_some() | self.over.deleting().is_some();
        let is_under_a_sheet = self.over.menu().is_some() | is_a_question;
        match self.phone.find.is_some() {
            _ if is_under_a_sheet => self.step_out(window, cx),
            true => self.finds(false, window, cx),
            false => self.enter(None, cx),
        }
    }

    pub(crate) fn phone(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let place = self.phone.place;
        let theme = &on_the_window(*theme);
        let entered = self.entered_app();
        let body = match (&self.phone.find, place, entered) {
            (Some(find), _, _) => self.phone_find(find, theme, ladder, cx),
            (None, Place::Desk, _) => self.phone_desk(theme, ladder, cx),
            (None, Place::Workspace, _) => self.phone_workspace(theme, ladder, cx),
            (None, Place::Resources, Some(row)) => self.phone_list(row, theme, ladder, cx),
            (None, Place::Resources, None) => self.phone_resources(theme, ladder, cx),
        };
        let sheet = match self.over {
            Over::Menu(_) => self.phone_menu(theme, ladder, cx),
            Over::Deleting(_) => self.delete_sheet(ladder, theme, cx),
            Over::Asking(_) | Over::Naming(_) | Over::Nothing => self.ask_sheet(ladder, theme, cx),
        };
        let finds = self.phone.find.is_some();
        let steps_back = sheet.is_some() | entered.is_some() | finds;
        let back = steps_back
            .then(|| cx.listener(|view, _: &BackEvent, window, cx| view.step_back(window, cx)));
        let screen = div()
            .id("sidebar")
            .role(Role::Group)
            .aria_label(words::SIDEBAR)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body)
            .children(self.copy_notice(ladder, theme, cx))
            .child(body);
        div()
            .id("sidebar-root")
            .size_full()
            .when_some(back, |root, back| root.on_back(back))
            .child(screen)
            .children(sheet)
            .children(self.tells(cx))
            .into_any_element()
    }

    fn phone_menu(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.over.menu()?;
        let title = match &menu.target {
            Target::Item(item, _) | Target::Row(item) => item.title.clone(),
            Target::Program(program) => self.rail_label(program),
            Target::Group(group) => group.clone(),
            Target::Folder(Some(folder)) => (self.folder_row(*folder))
                .map_or_else(|| menu.target.label().to_owned(), |row| row.name.clone()),
            target => target.label().to_owned(),
        };
        let close = cx.listener(|view, _: &(), window, cx| view.close_menu(window, cx));
        let mut rows: Vec<AnyElement> = Vec::new();
        for offer in self.offers(menu) {
            let face = self.offer_face(menu, offer);
            let run = cx.listener(move |view, _: &ClickEvent, window, cx| {
                view.run_offer(offer, window, cx)
            });
            let id = SharedString::from(format!("{MENU}/{}", face.slug));
            let row = design::sheet_row(id, face.label, ladder, theme, run).icon(face.glyph);
            let row = match face.danger {
                true => row.danger(),
                false => row,
            };
            rows.push(row.into_any_element());
        }
        let head = design::sheet_title("sidebar-menu-head", title, ladder, theme);
        let sheet = design::sheet(MENU, menu.target.label(), ladder, theme)
            .on_dismiss(close)
            .child(div().flex().flex_col().child(head).children(rows));
        Some(sheet.into_any_element())
    }

    fn phone_rows(&self) -> Vec<(&String, &OpenItem)> {
        (self.desk.rows.shown().into_iter())
            .filter(|(_, item)| {
                !self.phone.unread_alone | self.desk.rows.is_unread(&item.program, &item.item)
            })
            .collect()
    }

    fn phone_desk(&self, theme: &Theme, ladder: &Ladder, cx: &mut Context<Self>) -> AnyElement {
        let kept = self.desk.rows.shown();
        let rows = self.phone_rows();
        let shows = self.desk_shows(cx);
        let mut lines = self.desk.rows.lines(&rows);
        let more = lines.len() > shows as usize;
        lines.truncate(shows as usize);
        let came = self.came_on_desk(&lines, &kept, cx);
        let rides = self.rows_ride();
        let notes = self.notes_drawn(|note| self.phone_note(note, theme, ladder, cx));
        let now = self.happening(ladder, theme, cx);
        let waits = self.waits_line(ladder, theme, cx);
        let acts = self.phone_acts(ladder, theme, cx);
        let title = title(words::DESK, None, Some(acts), theme, ladder);
        let column = self
            .pulled_column(title, theme, ladder)
            .child(self.phone_refused(theme, ladder, cx))
            .child(notes)
            .child(now.px(space::SM))
            .child(waits.px(space::SM))
            .child(self.phone_desk_strip(theme, ladder, cx))
            .child(self.phone_tidy_status(theme, ladder, cx));
        if rows.is_empty() {
            let none_kept = kept.is_empty();
            let is_yet_to_come = self.waits_for_its_desk() | self.may_yet_begin();
            let is_known = self.desk_ready() | self.desk_rested();
            let is_read = is_known & !(none_kept & is_yet_to_come);
            let is_told = is_read | !none_kept | self.desk_stood_empty();
            let says = match (is_told, none_kept) {
                (false, _) => {
                    let coming = self.rows_to_come(ladder, theme, cx);
                    let column = column.children(coming.map(Styled::flex_none));
                    return self.place("phone-desk", column, theme, cx);
                }
                (true, true) => design::empty_state(
                    "desk-empty",
                    "panels-top-left",
                    say!(nothing_on_desk_yet),
                    say!(what_you_open_in_app),
                    ladder,
                    theme,
                ),
                (true, false) => design::empty_state(
                    "desk-empty",
                    "bell",
                    say!(nothing_unread),
                    say!(what_is_new_shows_here),
                    ladder,
                    theme,
                ),
            };
            return self.place("phone-desk", column.child(says), theme, cx);
        }
        let (spots, gaps) = (desk_spots(&lines), desk_gaps(&lines));
        let menus = self.desk_menus(&lines);
        let at = self.active_at(&spots);
        let ids: Rc<[String]> = lines.iter().map(DeskLine::id).collect();
        let carried = self.carried_of(&ids);
        self.carrying.stands_in(&ids);
        let list = self.list(DESK, words::DESK, ids.clone(), spots, menus, at, cx);
        let mut children: Vec<AnyElement> = Vec::new();
        let mut follows_a_star = false;
        for (index, line) in lines.iter().enumerate() {
            let starred = matches!(line, DeskLine::Row { row, .. } if row.favourite);
            if follows_a_star & !starred {
                let line = rule(theme).id("desk-stars-end").motion(rows_rest(rides));
                children.push(line.into_any_element());
            }
            follows_a_star = starred;
            if let Some(writing) = self.named_by(line) {
                let field = self.naming_row(writing, 0, index > 0, ladder, theme, cx);
                children.push(div().px(space::SM).child(field).into_any_element());
                if matches!(line, DeskLine::Head(_)) {
                    continue;
                }
            }
            let stands = Stands {
                depth: 0,
                active: false,
                leads: index == at.unwrap_or(0),
                gap: gaps[index],
            };
            let (ladder, theme) = (*ladder, *theme);
            let moves = carried.get(&ids[index]).cloned();
            let drawn = match line {
                DeskLine::Head(head) => {
                    let head = Rc::new(head_shown(head, stands));
                    let id = ElementId::Name(line.id().into());
                    let shows = (head.clone(), moves.clone(), rides, ladder);
                    cx.memo(id, shows, move |view, _, cx| {
                        let row = view.line_row(&head, &ladder, &theme, cx);
                        let row = row
                            .pl(stepped_in(0))
                            .pr(space::XXS)
                            .motion(rows_rest(rides));
                        moves_by_action(&moves, row, cx)
                    })
                }
                DeskLine::Row { key, row, depth } => {
                    let folder = self.nearest_folder(&row.program, &row.item);
                    let glance = self.glance_on_desk(row);
                    let of = match (glance, row.is_an_app()) {
                        (Some(glance), _) => glance.words.clone(),
                        (None, true) => words::APP.to_owned(),
                        (None, false) => self.slot.label(&row.program),
                    };
                    let shown = Rc::new(DeskRow {
                        key: (*key).clone(),
                        item: (*row).clone(),
                        title: self.row_title(row),
                        address: self.item_link(row),
                        drawn: self.drawn(&row.program),
                        beside: Some(of),
                        mark: glance.map_or(GlanceMark::Rests, |glance| glance.mark),
                        described: self.described(row, folder.as_deref()),
                        wears: self.wears(None, &row.program, &row.item),
                        stands: Stands {
                            depth: *depth,
                            ..stands
                        },
                        came: came.get(*key).copied(),
                        rides,
                        hand_is_at: false,
                    });
                    let id = ElementId::Name(shown.id().into());
                    let shows = (shown.clone(), moves.clone(), ladder);
                    cx.memo(id, shows, move |view, _, cx| {
                        let row = view.phone_row(&shown, &theme, &ladder, cx);
                        moves_by_action(&moves, row, cx)
                    })
                }
            };
            children.push(drawn.into_any_element());
        }
        if more {
            let near = cx.listener(move |view, _: &Bounds<Pixels>, _, cx| {
                view.reach(&Longer::Desk, shows, cx)
            });
            let id = Longer::Desk.mark(shows);
            let line = resources::more(id, 0, self.page(ladder, cx), ladder, theme, near);
            children.push(line.into_any_element());
        }
        let list = tab_of_its_own(self.phone.unread_alone).child(list.children(children));
        self.place("phone-desk", column.child(list), theme, cx)
    }

    fn phone_desk_strip(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let whole = !self.phone.unread_alone;
        let tidies = whole & self.tidies();
        let clears = whole & self.desk.rows.clears();
        let tidy = tidies.then(|| {
            let press = cx.listener(|view, _: &ClickEvent, window, cx| view.press_tidy(window, cx));
            design::button("desk-tidy", self.tidy_word(), ladder, theme, press)
                .kind(design::Kind::Quiet)
                .small()
        });
        let clear = clears.then(|| {
            let press = cx.listener(|view, _: &ClickEvent, window, cx| view.clear(window, cx));
            design::button("desk-clear", words::CLEAR, ladder, theme, press)
                .kind(design::Kind::Quiet)
                .small()
        });
        let acts = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .justify_end()
            .max_w_full()
            .items_center()
            .children(tidy)
            .children(clear);
        let tabs = self.desk_tabs(theme, ladder, cx);
        div()
            .id("desk-strip")
            .stays()
            .flex()
            .flex_none()
            .flex_wrap()
            .justify_end()
            .min_h(ladder.strip)
            .pr(space::XXS)
            .border_b_1()
            .border_color(theme.border)
            .child(tabs.flex_auto().min_w_0().max_w_full().border_b_0())
            .child(acts)
    }

    fn phone_tidy_status(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let says = self.tidy_says();
        let line = says.map(|says| self.phone_tidy_line(says, theme, ladder, cx));
        over_the_rows("desk-tidy-held", line)
    }

    fn phone_tidy_line(
        &self,
        says: Says,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let act = |id, label| bare_word(id, label, theme, ladder).text_type(ladder.secondary);
        let agent = says.agent;
        let chat = says.talk.clone().map(|chat| {
            let word = act("desk-tidy-chat", words::SEE_CHAT);
            match chat {
                Chat::At(opened) => {
                    let press =
                        cx.listener(move |view, _: &ClickEvent, _, cx| view.see_chat(&opened, cx));
                    design::pressed(word.on_click(press), ladder)
                }
                Chat::Coming => word.aria_disabled(true).opacity(0.5),
            }
        });
        let undo = says.undoes.then(|| {
            let press = cx.listener(|view, _: &ClickEvent, _, cx| view.undo_tidy(cx));
            design::pressed(act("desk-tidy-undo", words::UNDO).on_click(press), ladder)
        });
        let away = says.is_over.then(|| {
            let press = cx.listener(|view, _: &ClickEvent, _, cx| view.hear_the_tidy(cx));
            let cross = design::icon("x", ladder.icon_row).text_color(theme.muted);
            let mark = end_mark("desk-tidy-heard".to_owned(), cross, design::DISMISS, ladder);
            mark.focusable().on_click(press)
        });
        let acts = div().flex().flex_none().items_center();
        let words = says.drawn(ladder.narrow, |words| {
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(words)
        });
        let words = words
            .flex_auto()
            .max_w_full()
            .pl(space::BLOCK)
            .pr(space::SM)
            .py(space::XS);
        let words = div()
            .flex()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .justify_end()
            .min_h(ladder.hit)
            .child(self.once_named(words, agent))
            .child(acts.children(chat).children(undo));
        div()
            .id("desk-tidy-status")
            .flex_none()
            .flex()
            .items_start()
            .pr(space::XXS)
            .child(words)
            .children(away)
    }

    fn phone_row(
        &self,
        shown: &DeskRow,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let DeskRow { key, item, .. } = shown;
        let unread = shown.wears.unread;
        let title = design::row_title(shown.title.clone(), ladder, theme)
            .when(unread, |title| title.font_weight(theme.strong));
        let of = shown.beside.clone().unwrap_or_default();
        let program = match item.is_an_app() {
            true => shown.title.clone(),
            false => of.clone(),
        };
        let tile = tile(&shown.drawn, &program, theme, ladder);
        let of = design::row_caption(of, ladder, theme).text_color(ink(shown.mark, theme));
        let words = design::row_words(title).child(of);
        let end = match item.favourite {
            true => {
                let (program, id, name) =
                    (item.program.clone(), item.item.clone(), item.title.clone());
                let star = design::icon("star-fill", ladder.icon_row).text_color(theme.accent);
                end_mark(format!("star-{key}"), star, words::UNSTAR, ladder).on_click(cx.listener(
                    move |view, _: &ClickEvent, _, cx| {
                        view.star(&program, &id, &name, cx);
                    },
                ))
            }
            false => {
                let key = key.clone();
                let cross = design::icon("x", ladder.icon_row).text_color(theme.muted);
                end_mark(format!("remove-{key}"), cross, words::REMOVE, ladder).on_click(
                    cx.listener(move |view, _: &ClickEvent, _, cx| {
                        view.remove(&key, cx);
                    }),
                )
            }
        };
        let dot = unread.then(|| {
            let id = SharedString::from(format!("unread-{key}"));
            design::sidebar_mark(id, None, theme).flex_none()
        });
        let row = design::row(SharedString::from(shown.id()), ladder, theme);
        let row = design::pressed(row, ladder)
            .min_h(ladder.row_tall)
            .pr(space::XXS)
            .border_b_0()
            .aria_selected(false)
            .child(tile)
            .child(words)
            .children(dot)
            .child(end)
            .pl(stepped_in(shown.stands.depth));
        self.lists_on_desk(row, shown, cx)
    }

    fn phone_workspace(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lines = self.workspace_lines();
        let lines = self.lines(lines, ladder, theme, cx);
        let acts = self.phone_acts(ladder, theme, cx);
        let title = title(words::WORKSPACE, None, Some(acts), theme, ladder);
        let column = self.pulled_column(title, theme, ladder);
        let column = column.child(lines.flex_none().px(space::SM));
        self.place("phone-workspace", column, theme, cx)
    }

    fn phone_list(
        &self,
        row: &SlotRow,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lines = self.lines(self.resource_lines(), ladder, theme, cx);
        let leaves = cx.listener(|view, _: &ClickEvent, _, cx| view.enter(None, cx));
        let back = back(ladder, theme, leaves);
        let program = row.program.clone();
        let opens = cx.listener(move |view, _: &ClickEvent, _, cx| view.open_program(&program, cx));
        let open = design::button("app-open", words::OPEN, ladder, theme, opens).small();
        let open = Some(open.into_any_element());
        let title = title(row.label.clone(), Some(back), open, theme, ladder);
        let column = column(title).child(lines.flex_none().px(space::SM));
        page("phone-list", 1, column, theme)
    }

    fn phone_refused(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let refused = self.workspace.refused.first();
        let row = refused.map(|refused| self.phone_refusal(refused, theme, ladder, cx));
        over_the_rows("phone-refused-held", row)
    }

    fn phone_refusal(
        &self,
        refused: &Refused,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let clears = cx.listener(|view, _: &ClickEvent, _, cx| {
            view.workspace.refusal_heard();
            cx.notify();
        });
        let raise = rows::raise(&None, &None, cx);
        let words = design::row_words(refused.says.clone())
            .text_type(ladder.secondary)
            .text_color(theme.muted);
        let row = design::row("phone-refused", ladder, theme)
            .flex_none()
            .w_auto()
            .role(Role::Button)
            .aria_label(format!("{}: {}", design::DISMISS, refused.says))
            .focusable()
            .on_click(clears)
            .child(resources::goes_once_read(refused, words, &raise))
            .child(design::icon("x", ladder.icon_row).text_color(theme.muted));
        design::pressed(row, ladder)
    }

    fn phone_acts(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let opens = cx.listener(|view, _: &ClickEvent, window, cx| {
            view.open_menu(Target::Folder(None), At::Button, window, cx)
        });
        let plus = design::icon("plus", ladder.icon);
        let new = design::icon_button("sidebar-new", plus, words::NEW, ladder, theme, opens)
            .mr(out_to_the_edge());
        let new = self.may_arrange().then_some(new);
        div()
            .flex()
            .flex_none()
            .items_center()
            .child(self.find_button(ladder, theme, cx))
            .children(new)
            .into_any_element()
    }

    fn desk_tabs(&self, theme: &Theme, ladder: &Ladder, cx: &mut Context<Self>) -> Stateful<Div> {
        const TABS: [Words; 2] = [crate::sentences::all, crate::sentences::unread];
        let at = usize::from(self.phone.unread_alone);
        let bar = design::composite("desk-tabs", Role::TabList, words::DESK)
            .orientation(Orientation::Horizontal)
            .wrap()
            .active(at, TABS.len())
            .on_move(cx.processor(|view, index: usize, _, cx| {
                view.phone.unread_alone = index == 1;
                cx.notify();
            }));
        let items = bar.items();
        let mut bar = design::strip(bar.build(), ladder, theme);
        for (index, name) in TABS.into_iter().enumerate() {
            let id = SharedString::from(format!("desk-tabs-{index}"));
            let tab = design::tab(id, name, index == at, ladder, theme, items.click(index));
            bar = bar.child(items.placed(index, tab, Role::Tab));
        }
        bar
    }
}

fn on_the_window(mut theme: Theme) -> Theme {
    theme.sidebar = theme.background;
    theme.sidebar_foreground = theme.foreground;
    theme.sidebar_muted = theme.muted;
    theme.sidebar_raised = theme.surface_raised;
    theme.sidebar_border = theme.border;
    theme
}

/// The rows of one of Desk's tabs. A row that stands in both is put in its place as the tab turns:
/// moved there from where the other tab had it, it would cross the rows that stand already.
fn tab_of_its_own(unread_alone: bool) -> Stateful<Div> {
    let id = match unread_alone {
        true => "desk-unread",
        false => "desk-all",
    };
    div().id(id).flex_none()
}

fn page(id: &'static str, depth: u32, column: Stateful<Div>, theme: &Theme) -> AnyElement {
    div()
        .id(id)
        .page_depth(depth)
        .size_full()
        .min_h_0()
        .bg(theme.background)
        .child(column)
        .into_any_element()
}

fn column(title: Stateful<Div>) -> Stateful<Div> {
    div()
        .id("phone-column")
        .size_full()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(title)
}

/// How far an icon button at an end of a title row moves out, so that its glyph and not the press box
/// around it stands over the edge what is under it keeps.
fn out_to_the_edge() -> Rems {
    space::XS - space::BLOCK
}

fn back(
    ladder: &Ladder,
    theme: &Theme,
    leaves: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let arrow = design::icon("arrow-left", ladder.icon);
    design::icon_button("sidebar-back", arrow, design::BACK, ladder, theme, leaves)
        .ml(out_to_the_edge())
        .into_any_element()
}

fn title(
    name: impl Into<SharedString>,
    back: Option<AnyElement>,
    end: Option<AnyElement>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let row = design::TitleRow {
        back: back.is_some(),
        rises: true,
    };
    let name = design::heading("sidebar-place", name, 1, theme).min_w_0();
    let name = design::one_line(name, ladder)
        .text_type(ladder.large)
        .font_weight(FontWeight::MEDIUM);
    let lead = design::beside(div())
        .flex()
        .items_center()
        .gap(space::XS)
        .children(back)
        .child(name);
    design::title_row("sidebar-title", row, ladder, theme)
        .flex_wrap()
        .justify_end()
        .gap(space::SM)
        .px(space::BLOCK)
        .child(lead)
        .children(end)
}

fn bare_word(id: &'static str, says: Words, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .min_h(ladder.hit)
        .px(space::SM)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .role(Role::Button)
        .aria_label(says)
        .focusable()
        .child(says)
}

fn stepped_in(depth: usize) -> Rems {
    space::SM + design::sidebar_indent(depth)
}

fn moves_by_action(
    row: &Option<String>,
    drawn: Stateful<Div>,
    cx: &mut Context<Sidebar>,
) -> Stateful<Div> {
    match row {
        Some(row) => design::moves_by_action(row.clone(), drawn, cx),
        None => drawn,
    }
}

/// A line that comes over the rows and goes, in a height they go along with. It stays in sight while
/// there is one.
fn over_the_rows(id: &'static str, line: Option<Stateful<Div>>) -> Stateful<Div> {
    let has_a_line = line.is_some();
    design::unfolded(id, line)
        .flex_none()
        .when(has_a_line, |held| held.stays())
}

fn rule(theme: &Theme) -> Div {
    div()
        .flex_none()
        .h(HAIRLINE)
        .mx(space::BLOCK)
        .my(space::XS)
        .bg(theme.border)
}

pub(crate) fn tile(drawn: &Drawn, program: &str, theme: &Theme, ladder: &Ladder) -> Div {
    let [ground, ink] = theme.tile(drawn.tint);
    div()
        .size(ROW_TILE)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(ground)
        .child(glyph(drawn, program, ladder.icon_row, ink, ladder))
}
