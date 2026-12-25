//! The sidebar under a finger: one place at a time, Desk, Workspace or Resources, picked by the
//! phone's dock (`View::PLACES`, `host.route`) and told back (`host.showing`), each under its title.
//! A program pressed in Resources shows its list one level in, or goes on Desk while its button
//! there is on.
use std::rc::Rc;

use view::design::{self, Carries as _, Ladder, Orientation, space};
use view::methods::SlotRow;
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, relative};

use crate::menu::Target;
use crate::model::{DeskLine, OpenItem};
use crate::render::{Drawn, desk_gaps, desk_menus, desk_spots, head_shown};
use crate::resources::{self, Line, Stands, end_mark};
use crate::rows::{DeskRow, shows_its_menu};
use crate::words::Tongue;
use crate::{APP, DESK, Longer, MENU, Mode, Sidebar};

const TILE: Rems = design::rem(44.);
const TILE_ICON: Rems = design::rem(22.);
const ROW_TILE: Rems = design::rem(36.);
const PUT_MARK: Rems = design::rem(20.);
const PUT_ICON: Rems = design::rem(14.);
const HAIRLINE: Pixels = view::px(1.);
const TILES_ACROSS: u8 = 4;
const TILE_KEEPS: f32 = 76.;

pub(crate) const PLACES: &[view::Place] = &[
    view::Place {
        route: "desk",
        icon: "icons/panels-top-left.svg",
        name: "Desk",
    },
    view::Place {
        route: "workspace",
        icon: "icons/folders.svg",
        name: "Workspace",
    },
    view::Place {
        route: "resources",
        icon: "icons/layout-grid.svg",
        name: "Resources",
    },
];

/// A place the phone's dock offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
/// list Resources is in, Desk's and Resources' second tab, whether a press on an app puts it on
/// Desk, and the words an app is looked for by.
pub(crate) struct Phone {
    pub(crate) place: Place,
    pub(crate) held: bool,
    within: Option<String>,
    unread_alone: bool,
    new_alone: bool,
    puts_on_desk: bool,
    find: TextField,
}

impl Default for Phone {
    fn default() -> Self {
        Self {
            place: Place::default(),
            held: false,
            within: None,
            unread_alone: false,
            new_alone: false,
            puts_on_desk: false,
            find: TextField::new(""),
        }
    }
}

impl Phone {
    pub(crate) fn at_its_place(&self) -> Phone {
        Phone {
            place: self.place,
            held: self.held,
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

struct Tabs {
    id: &'static str,
    label: &'static str,
    names: [String; 2],
    second: bool,
    pick: fn(&mut Phone, bool),
}

impl Sidebar {
    pub(crate) fn tell_place(&mut self, cx: &mut Context<Self>) {
        self.phone.held = cx.touch();
        if self.phone.held {
            cx.set_showing(self.phone.place.route());
        }
    }

    pub(crate) fn turn_to(&mut self, route: &str, cx: &mut Context<Self>) {
        let Some(place) = Place::of(route) else {
            return;
        };
        (self.phone.place, self.phone.puts_on_desk) = (place, false);
        self.over.close_menu_or_ask();
        self.enter(None, cx);
        if let Some(mode) = place.mode() {
            self.set_mode(mode, cx);
        }
        cx.notify();
    }

    fn enter(&mut self, program: Option<String>, cx: &mut Context<Self>) {
        if self.phone.within == program {
            return;
        }
        (self.phone.within, self.picked) = (program, None);
        cx.notify();
    }

    fn press_app(
        &mut self,
        program: &str,
        press: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_held = matches!(press, ClickEvent::Touch(touch) if touch.long_press);
        if is_held {
            return self.open_menu(Target::Program(program.to_owned()), None, window, cx);
        }
        if self.phone.puts_on_desk {
            return self.turn_on_desk(program, cx);
        }
        match self.slot.by_level(program) {
            Some(_) => self.enter(Some(program.to_owned()), cx),
            None => self.open_program(program, cx),
        }
    }

    fn put_apps_on_desk(&mut self, puts: bool, cx: &mut Context<Self>) {
        self.phone.puts_on_desk = puts;
        cx.notify();
    }

    fn entered_app(&self) -> Option<&SlotRow> {
        let mut apps = (self.slot.offered()).filter(|row| self.phone.entered(&row.program));
        apps.next().filter(|row| {
            (self.phone.place == Place::Resources) & self.slot.by_level(&row.program).is_some()
        })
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
        let is_under_a_sheet = self.over.menu().is_some() | self.over.asking().is_some();
        match (is_under_a_sheet, self.phone.puts_on_desk) {
            (true, _) => self.step_out(window, cx),
            (false, true) => self.put_apps_on_desk(false, cx),
            (false, false) => self.enter(None, cx),
        }
    }

    pub(crate) fn phone(
        &self,
        tongue: Tongue,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let place = self.phone.place;
        let theme = &on_the_window(*theme);
        let entered = self.entered_app();
        let body = match (place, entered) {
            (Place::Desk, _) => self.phone_desk(tongue, theme, ladder, cx),
            (Place::Workspace, _) => self.phone_workspace(theme, ladder, cx),
            (Place::Resources, Some(row)) => self.phone_list(row, theme, ladder, cx),
            (Place::Resources, None) => self.phone_resources(theme, ladder, cx),
        };
        let sheet = match self.phone_menu(theme, ladder, cx) {
            Some(menu) => Some(menu),
            None => self.ask_sheet(tongue, ladder, theme, cx),
        };
        let steps_back = sheet.is_some() | entered.is_some() | self.phone.puts_on_desk;
        let back = steps_back
            .then(|| cx.listener(|view, _: &BackEvent, window, cx| view.step_back(window, cx)));
        let screen = div()
            .id("sidebar")
            .role(Role::Group)
            .aria_label("Sidebar")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body)
            .child(body);
        div()
            .id("sidebar-root")
            .size_full()
            .when_some(back, |root, back| root.on_back(back))
            .child(screen)
            .children(sheet)
            .children(self.tells(tongue, cx))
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
            Target::Item(item) | Target::Row(item) => item.title.clone(),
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

    fn phone_desk(
        &self,
        tongue: Tongue,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kept = self.desk.rows.shown();
        let rows: Vec<(&String, &OpenItem)> = (kept.iter().copied())
            .filter(|(_, item)| {
                !self.phone.unread_alone | self.desk.rows.is_unread(&item.program, &item.item)
            })
            .collect();
        let shows = self.desk_shows(cx);
        let mut lines = self.desk.rows.lines(&rows);
        let more = lines.len() > shows as usize;
        lines.truncate(shows as usize);
        let came = self.came_on_desk(&lines, &kept, cx);
        let tabs = Tabs {
            id: "desk-tabs",
            label: "Desk",
            names: ["All".to_owned(), "Unread".to_owned()],
            second: self.phone.unread_alone,
            pick: |phone, second| phone.unread_alone = second,
        };
        let notes: Vec<_> = (self.notes())
            .map(|note| self.phone_note(note, theme, ladder, cx))
            .collect();
        let now = self.happening(ladder, theme, cx);
        let new = self.phone_new(ladder, theme, cx);
        let column = column(title("Desk", None, Some(new), theme, ladder))
            .children(self.phone_refused(theme, ladder, cx))
            .children(notes)
            .children(now.map(|now| now.px(space::SM)))
            .child(self.phone_desk_strip(tabs, theme, ladder, cx))
            .children(self.phone_tidy_status(tongue, theme, ladder, cx));
        if rows.is_empty() {
            let none_kept = kept.is_empty();
            let is_told = self.desk_ready() & !(none_kept & self.waits_for_its_desk());
            let says = match (is_told, none_kept) {
                (false, _) => return page("phone-desk", 0, column, theme),
                (true, true) => design::empty_state(
                    "desk-empty",
                    "panels-top-left",
                    "Nothing on Desk yet",
                    "What you open and what you are told of stays here.",
                    ladder,
                    theme,
                ),
                (true, false) => design::empty_state(
                    "desk-empty",
                    "bell",
                    "Nothing unread",
                    "What is new shows here until you read it.",
                    ladder,
                    theme,
                ),
            };
            return page("phone-desk", 0, column.child(says), theme);
        }
        let (spots, gaps) = (desk_spots(&lines), desk_gaps(&lines));
        let menus = desk_menus(&lines);
        let at = self.active_at(&spots);
        let ids: Rc<[String]> = lines.iter().map(DeskLine::id).collect();
        let carried = self.carried_of(&ids);
        self.carrying.stands_in(&ids);
        let list = self.list(DESK, "Desk", ids.clone(), spots, menus, at, cx);
        let mut children: Vec<AnyElement> = Vec::new();
        let mut follows_a_star = false;
        for (index, line) in lines.iter().enumerate() {
            let starred = matches!(line, DeskLine::Row { row, .. } if row.favourite);
            if follows_a_star & !starred {
                let line = rule(theme).id("desk-stars-end").motion(design::slides());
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
                    let shows = (head.clone(), moves.clone(), ladder);
                    cx.memo(id, shows, move |view, _, cx| {
                        let row = view.line_row(&head, &ladder, &theme, cx);
                        let row = row
                            .pl(stepped_in(0))
                            .pr(space::XXS)
                            .motion(design::slides());
                        moves_by_action(&moves, row, cx)
                    })
                }
                DeskLine::Row { key, row, depth } => {
                    let folder = self.nearest_folder(&row.program, &row.item);
                    let of = match row.is_an_app() {
                        true => APP.to_owned(),
                        false => self.slot.label(&row.program),
                    };
                    let shown = Rc::new(DeskRow {
                        key: (*key).clone(),
                        item: (*row).clone(),
                        drawn: self.drawn(&row.program),
                        beside: Some(of),
                        described: self.described(row, folder.as_deref()),
                        wears: self.wears(None, &row.program, &row.item),
                        stands: Stands {
                            depth: *depth,
                            ..stands
                        },
                        came: came.get(*key).copied(),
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
        let list = list.flex_none().children(children);
        page("phone-desk", 0, column.child(list), theme)
    }

    fn phone_desk_strip(
        &self,
        tabs: Tabs,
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
            design::button("desk-clear", "Clear", ladder, theme, press)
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
        let tabs = self.phone_tabs(tabs, theme, ladder, cx);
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
        tongue: Tongue,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let says = self.tidy_says(tongue)?;
        let act = |id, label| bare_word(id, label, theme, ladder).text_type(ladder.secondary);
        let chat = says.quickchat.map(|quickchat| {
            let press =
                cx.listener(move |view, _: &ClickEvent, _, cx| view.see_chat(quickchat, cx));
            design::pressed(act("desk-tidy-chat", "See chat").on_click(press), ladder)
        });
        let undo = says.undoes.then(|| {
            let press = cx.listener(|view, _: &ClickEvent, _, cx| view.undo_tidy(cx));
            design::pressed(act("desk-tidy-undo", "Undo").on_click(press), ladder)
        });
        let away = says.is_over.then(|| {
            let press = cx.listener(|view, _: &ClickEvent, _, cx| view.hear_the_tidy(cx));
            let cross = design::icon("x", ladder.icon_row).text_color(theme.muted);
            let mark = end_mark("desk-tidy-heard".to_owned(), cross, "Dismiss", ladder);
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
            .child(words)
            .child(acts.children(chat).children(undo));
        let line = div()
            .id("desk-tidy-status")
            .stays()
            .flex_none()
            .flex()
            .items_start()
            .pr(space::XXS)
            .child(words)
            .children(away);
        Some(line)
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
        let title = design::row_title(item.shown_title(), ladder, theme)
            .when(unread, |title| title.font_weight(theme.strong));
        let of = shown.beside.clone().unwrap_or_default();
        let program = match item.is_an_app() {
            true => item.shown_title(),
            false => of.clone(),
        };
        let sides = [ROW_TILE, ladder.icon_row];
        let tile = tile(&shown.drawn, &program, sides, theme, ladder);
        let words = design::row_words(title).child(design::row_caption(of, ladder, theme));
        let end = match item.favourite {
            true => {
                let (program, id, name) =
                    (item.program.clone(), item.item.clone(), item.title.clone());
                let star = design::icon("star-fill", ladder.icon_row).text_color(theme.accent);
                end_mark(format!("star-{key}"), star, "Unstar", ladder).on_click(cx.listener(
                    move |view, _: &ClickEvent, _, cx| {
                        view.star(&program, &id, &name, cx);
                    },
                ))
            }
            false => {
                let key = key.clone();
                let cross = design::icon("x", ladder.icon_row).text_color(theme.muted);
                end_mark(format!("remove-{key}"), cross, "Remove", ladder).on_click(cx.listener(
                    move |view, _: &ClickEvent, _, cx| {
                        view.remove(&key, cx);
                    },
                ))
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
        let new = self.phone_new(ladder, theme, cx);
        let title = title("Workspace", None, Some(new), theme, ladder);
        let column = column(title).child(lines.flex_none().px(space::SM));
        page("phone-workspace", 0, column, theme)
    }

    fn phone_list(
        &self,
        row: &SlotRow,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lines = (self.resource_lines().into_iter())
            .filter(|(_, line)| !matches!(line, Line::Program { .. }))
            .map(|(depth, line)| (depth.saturating_sub(1), line))
            .collect();
        let lines = self.lines(lines, ladder, theme, cx);
        let leaves = cx.listener(|view, _: &ClickEvent, _, cx| view.enter(None, cx));
        let arrow = design::icon("arrow-left", ladder.icon);
        let back = design::icon_button("sidebar-back", arrow, "Back", ladder, theme, leaves)
            .ml(space::XS - space::BLOCK)
            .into_any_element();
        let program = row.program.clone();
        let opens = cx.listener(move |view, _: &ClickEvent, _, cx| view.open_program(&program, cx));
        let open = design::button("app-open", "Open", ladder, theme, opens).small();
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
    ) -> Option<AnyElement> {
        let refused = self.workspace.refused.first()?.clone();
        let clears = cx.listener(|view, _: &ClickEvent, _, cx| {
            view.workspace.refusal_heard();
            cx.notify();
        });
        let row = design::row("phone-refused", ladder, theme)
            .stays()
            .flex_none()
            .w_auto()
            .role(Role::Button)
            .aria_label(format!("Dismiss: {refused}"))
            .focusable()
            .on_click(clears)
            .child(design::row_words(design::row_caption(
                refused, ladder, theme,
            )))
            .child(design::icon("x", ladder.icon_row).text_color(theme.muted));
        Some(design::pressed(row, ladder).into_any_element())
    }

    fn phone_resources(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut apps: Vec<&SlotRow> = self.slot.offered().collect();
        apps.sort_by_cached_key(|row| row.label.to_lowercase());
        let is_new = |row: &&SlotRow| row.badge > 0;
        let (count, new) = (apps.len(), apps.iter().filter(|row| is_new(row)).count());
        let words = self.phone.find.text().trim().to_lowercase();
        let answers = |row: &&SlotRow| {
            row.label.to_lowercase().contains(&words) || row.program.contains(&words)
        };
        let shown: Vec<&SlotRow> = (apps.into_iter())
            .filter(|row| !self.phone.new_alone | is_new(row))
            .filter(answers)
            .collect();
        let puts = self.phone.puts_on_desk;
        let may_put = (count > 0) & self.desk_ready();
        let put = may_put.then(|| {
            let says = match puts {
                true => "Done",
                false => "Put on Desk",
            };
            let press =
                cx.listener(move |view, _: &ClickEvent, _, cx| view.put_apps_on_desk(!puts, cx));
            let word = bare_word("apps-put", says, theme, ladder)
                .mr(-space::SM)
                .text_type(ladder.body)
                .on_click(press);
            design::pressed(word, ladder).into_any_element()
        });
        let find = Input::new("app-find", &self.phone.find, "Find an app")
            .placeholder("Find an app")
            .virtual_keyboard(VirtualKeyboard::Search)
            .input_action(TextInputAction::Search);
        let clears = cx.listener(|view, _: &ClickEvent, _, cx| {
            view.phone.find.reset("");
            cx.notify();
        });
        let cross = design::icon("x", ladder.icon);
        let clear = design::icon_button("app-find-clear", cross, "Clear", ladder, theme, clears);
        let field = design::field(find, ladder, theme).lead("search");
        let find = div()
            .flex_none()
            .flex()
            .items_center()
            .px(space::BLOCK)
            .pt(space::SM)
            .child(div().flex_1().min_w_0().child(field))
            .children((!self.phone.find.text().is_empty()).then_some(clear));
        let tabs = Tabs {
            id: "app-tabs",
            label: "Apps",
            names: [
                "All".to_owned(),
                match new {
                    0 => "New".to_owned(),
                    new => format!("New {new}"),
                },
            ],
            second: self.phone.new_alone,
            pick: |phone, second| phone.new_alone = second,
        };
        let column = column(title("Resources", None, put, theme, ladder))
            .children(self.phone_refused(theme, ladder, cx))
            .child(find)
            .child(self.phone_tabs(tabs, theme, ladder, cx).stays());
        if shown.is_empty() {
            let says = match (count, words.is_empty()) {
                (0, _) => crate::LOADING,
                (_, false) => "No app by that name",
                (_, true) => "Nothing new",
            };
            let says = div()
                .id("apps-none")
                .p(space::BLOCK)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(says);
            return page("phone-resources", 0, column.child(says), theme);
        }
        let drawn = f32::from(cx.rem_size()) / design::ROOT as f32;
        let across = cx.measure(move |size| tiles_across(f32::from(size.width) / drawn));
        let mut tiles: Vec<Stateful<Div>> = Vec::new();
        for row in shown {
            tiles.push(self.phone_app(row, across, theme, ladder, cx));
        }
        let grid = div()
            .id("apps")
            .role(Role::Group)
            .aria_label("Apps")
            .flex_none()
            .flex()
            .flex_wrap()
            .px(space::SM)
            .py(space::LG)
            .children(tiles);
        page("phone-resources", 0, column.child(grid), theme)
    }

    fn phone_app(
        &self,
        row: &SlotRow,
        across: u8,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let new = row.badge > 0;
        let puts = self.phone.puts_on_desk;
        let on_desk = puts.then(|| self.has_on_desk(&row.program));
        let program = row.program.clone();
        let presses = cx.listener(move |view, press: &ClickEvent, window, cx| {
            view.press_app(&program, press, window, cx);
        });
        let mark = match on_desk {
            Some(on_desk) => Some(put_mark(&row.program, on_desk, theme)),
            None => new.then(|| {
                let id = SharedString::from(format!("new-{}", row.program));
                div()
                    .top(-space::XXS)
                    .right(-space::XXS)
                    .child(design::sidebar_mark(id, None, theme))
            }),
        };
        let drawn = self.drawn(&row.program);
        let tile = tile(&drawn, &row.label, [TILE, TILE_ICON], theme, ladder)
            .relative()
            .children(mark.map(|mark| mark.absolute()));
        let name = match (puts, new) {
            (true, _) => resources::puts_on_desk(&row.label),
            (false, true) => format!("{}, new", row.label),
            (false, false) => row.label.clone(),
        };
        let id = format!("app-{}", row.program);
        let app = div()
            .id(SharedString::from(id.clone()))
            .w(relative(1. / f32::from(across)))
            .min_h(ladder.hit)
            .flex()
            .flex_col()
            .items_center()
            .gap(space::SM)
            .py(space::SM)
            .px(space::XXS)
            .role(Role::Button)
            .aria_label(name)
            .focusable()
            .on_click(presses)
            .when_some(on_desk, |app, on_desk| app.aria_toggled(on_desk.into()))
            .child(tile)
            .child(
                div()
                    .max_w_full()
                    .map(|name| match across == TILES_ACROSS {
                        true => name.truncate(),
                        false => name.text_center(),
                    })
                    .text_type(ladder.small)
                    .text_color(theme.foreground)
                    .child(row.label.clone()),
            );
        let app = shows_its_menu(app, id, Target::Program(row.program.clone()), cx);
        match across {
            1 => design::pressed_row(app, ladder),
            _ => design::pressed(app, ladder),
        }
    }

    fn phone_new(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let opens = cx.listener(|view, _: &ClickEvent, window, cx| {
            view.open_menu(Target::Folder(None), None, window, cx)
        });
        let plus = design::icon("plus", ladder.icon);
        design::icon_button("sidebar-new", plus, "New", ladder, theme, opens).into_any_element()
    }

    fn phone_tabs(
        &self,
        tabs: Tabs,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Tabs {
            id,
            label,
            names,
            second,
            pick,
        } = tabs;
        let at = usize::from(second);
        let bar = design::composite(id, Role::TabList, label)
            .orientation(Orientation::Horizontal)
            .wrap()
            .active(at, names.len())
            .on_move(cx.processor(move |view, index: usize, _, cx| {
                pick(&mut view.phone, index == 1);
                cx.notify();
            }));
        let items = bar.items();
        let mut bar = design::strip(bar.build(), ladder, theme);
        for (index, name) in names.into_iter().enumerate() {
            let tab_id = SharedString::from(format!("{id}-{index}"));
            let on = index == at;
            let tab = design::tab(tab_id, name, on, ladder, theme, items.click(index));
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
        .text_type(ladder.large_title)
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

fn bare_word(
    id: &'static str,
    says: &'static str,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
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

fn put_mark(program: &str, on_desk: bool, theme: &Theme) -> Div {
    let (glyph, ground, ink) = match on_desk {
        true => ("check", theme.primary, theme.primary_foreground),
        false => ("plus", theme.background, theme.foreground),
    };
    let mark = div()
        .id(SharedString::from(format!("put-{program}")))
        .size(PUT_MARK)
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(theme.border_strong)
        .bg(ground)
        .child(design::icon(glyph, PUT_ICON).text_color(ink));
    div().top(-space::SM).right(-space::SM).child(mark)
}

fn tiles_across(width: f32) -> u8 {
    let fit = (width / TILE_KEEPS).floor() as u8;
    fit.clamp(1, TILES_ACROSS)
}

fn rule(theme: &Theme) -> Div {
    div()
        .flex_none()
        .h(HAIRLINE)
        .mx(space::BLOCK)
        .my(space::XS)
        .bg(theme.border)
}

fn tile(
    drawn: &Drawn,
    program: &str,
    [side, glyph]: [Rems; 2],
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let [ground, ink] = theme.tile(drawn.tint);
    let tile = div()
        .size(side)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(ground)
        .text_color(ink);
    match &drawn.icon {
        Some(icon) => {
            let glyph = view::svg().path(icon.clone()).size(glyph);
            tile.child(glyph.text_color(ink))
        }
        None => {
            let initial: String = (program.chars().take(1))
                .flat_map(char::to_uppercase)
                .collect();
            tile.text_type(ladder.body).child(initial)
        }
    }
}
