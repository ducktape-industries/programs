//! Resources under a finger: the apps last opened on top, each with what it says of itself now, then
//! the other apps in columns read down, and each group the rail names as one line that says what it
//! holds and unfolds in place. An app stands once: one on top leaves its place below. Looking for one
//! by name is a page of its own over that one, with every app in it whatever stands on top.
use view::design::{self, Ladder, space};
use view::methods::SlotRow;
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, relative};

use super::{back, bare_word, column, glyph, out_to_the_edge, page, title};
use crate::glances;
use crate::menu::Target;
use crate::resources;
use crate::rows::shows_its_menu;
use crate::{Node, Sidebar};

const LEAST_ACROSS: f32 = 172.;
const MOST_ACROSS: usize = 4;
const CELL: Rems = design::rem(108.);
const CELL_HEAD: Rems = design::rem(34.);
const CELL_ICON: Rems = design::rem(24.);
const FACE: design::Face = design::Face::of(34.);
const FACES: usize = 3;
const FIND: &str = "app-find";

impl Sidebar {
    pub(super) fn find_apps(&mut self, finds: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.phone.find = finds.then(|| TextField::new(""));
        if finds {
            window.focus(FIND);
        }
        cx.notify();
    }

    pub(super) fn put_apps_on_desk(&mut self, puts: bool, cx: &mut Context<Self>) {
        self.phone.puts_on_desk = puts;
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
            Some(_) => {
                self.opened_from_resources(program, cx);
                self.enter(Some(program.to_owned()), cx);
            }
            None => self.open_program(program, cx),
        }
    }

    pub(super) fn phone_resources(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let apps = self.apps_by_name();
        let acts = self.apps_acts(!apps.is_empty(), theme, ladder, cx);
        let column = column(title("Resources", None, Some(acts), theme, ladder))
            .children(self.phone_refused(theme, ladder, cx));
        let column = match apps.is_empty() {
            true => column.child(says(crate::LOADING, theme, ladder)),
            false => {
                let across = across(cx);
                column.children(self.app_sections(&apps, across, theme, ladder, cx))
            }
        };
        page("phone-resources", 0, column, theme)
    }

    pub(super) fn phone_find(
        &self,
        find: &TextField,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let leaves = cx.listener(|view, _: &ClickEvent, window, cx| {
            view.find_apps(false, window, cx);
        });
        let line = find_line(find, back(ladder, theme, leaves), theme, ladder);
        let words = find.text().trim().to_lowercase();
        let mut apps = self.apps_by_name();
        apps.retain(|row| row.label.to_lowercase().contains(&words) | row.program.contains(&words));
        let found = match apps.is_empty() {
            true => says("No app by that name", theme, ladder),
            false => self.app_names(None, &apps, across(cx), theme, ladder, cx),
        };
        page("phone-find", 1, column(line).child(found), theme)
    }

    fn apps_by_name(&self) -> Vec<&SlotRow> {
        let mut apps: Vec<&SlotRow> = self.slot.offered().collect();
        apps.sort_by_cached_key(|row| row.label.to_lowercase());
        apps
    }

    fn apps_acts(
        &self,
        any: bool,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let puts = self.phone.puts_on_desk;
        let put = (any & self.desk_ready()).then(|| {
            let says = match puts {
                true => "Done",
                false => "Put on Desk",
            };
            let press =
                cx.listener(move |view, _: &ClickEvent, _, cx| view.put_apps_on_desk(!puts, cx));
            let word = bare_word("apps-put", says, theme, ladder).text_type(ladder.body);
            design::pressed(word.on_click(press), ladder)
        });
        let look = any.then(|| {
            let press = cx.listener(|view, _: &ClickEvent, window, cx| {
                view.find_apps(true, window, cx);
            });
            let glyph = design::icon("search", ladder.icon);
            design::icon_button("apps-find", glyph, "Find an app", ladder, theme, press)
                .mr(out_to_the_edge())
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .children(put)
            .children(look)
            .into_any_element()
    }

    fn app_sections(
        &self,
        apps: &[&SlotRow],
        across: usize,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut sections = Vec::new();
        let recent: Vec<&SlotRow> = (self.recent.programs())
            .filter_map(|program| apps.iter().find(|row| row.program == program).copied())
            .collect();
        if !recent.is_empty() {
            let top = self.recent_apps(&recent, across, theme, ladder, cx);
            sections.push(top.into_any_element());
        }
        let of = |group: Option<&str>| -> Vec<&SlotRow> {
            (apps.iter().copied())
                .filter(|row| row.group.as_deref() == group)
                .filter(|row| !recent.iter().any(|on_top| on_top.program == row.program))
                .collect()
        };
        let alone = of(None);
        if !alone.is_empty() {
            let names = self.app_names(None, &alone, across, theme, ladder, cx);
            let names = names.border_b_1().border_color(theme.border);
            sections.push(names.into_any_element());
        }
        for name in self.slot.shelves() {
            let held = of(Some(name));
            if !held.is_empty() {
                let group = self.app_group(name, &held, across, theme, ladder, cx);
                sections.push(group.into_any_element());
            }
        }
        sections
    }

    fn recent_apps(
        &self,
        recent: &[&SlotRow],
        across: usize,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let across = match across {
            3 => 2,
            across => across,
        };
        let head = design::section_head("apps-recent-head", "Recently opened", ladder, theme)
            .pb(space::SM)
            .border_b_1()
            .border_color(theme.border);
        let mut section = div()
            .id("apps-recent")
            .role(Role::Group)
            .aria_label("Recently opened")
            .flex_none()
            .flex()
            .flex_col()
            .child(head);
        for rows in recent.chunks(across) {
            let mut line = div().flex().border_b_1().border_color(theme.border);
            for at in 0..across {
                let cell = match rows.get(at) {
                    Some(row) => self.app_cell(row, theme, ladder, cx).into_any_element(),
                    None => div().into_any_element(),
                };
                let side = div()
                    .w(relative(1. / across as f32))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .when(at + 1 < across, |side| {
                        side.border_r_1().border_color(theme.border)
                    });
                line = line.child(side.child(cell));
            }
            section = section.child(line);
        }
        section
    }

    fn app_cell(
        &self,
        row: &SlotRow,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let glance = self.glance_of(&row.program);
        let who = match (self.phone.puts_on_desk, glance) {
            (false, Some(glance)) => glance.who.as_slice(),
            _ => &[],
        };
        let mut faces = div().flex().flex_none().gap(space::XS);
        for account in who.iter().take(FACES) {
            let wearer = self.accounts.faces().of(*account);
            faces = faces.child(design::face(wearer, FACE, theme));
        }
        let head = div()
            .min_h(CELL_HEAD)
            .flex()
            .items_center()
            .justify_between()
            .child(self.app_glyph(row, CELL_ICON, theme, ladder))
            .child(faces)
            .children(self.put_mark(row, theme, ladder));
        let name = div().mt(space::XS).child(name(row, theme, ladder, |name| {
            name.text_type(ladder.heading)
                .font_weight(FontWeight::MEDIUM)
        }));
        let words = glance.map(|glance| {
            design::one_line(div(), ladder)
                .mt(space::XXS)
                .text_type(ladder.small)
                .text_color(glances::ink(glance.mark, theme))
                .child(glance.words.clone())
        });
        let cell = self
            .app_place(row, glance.map(|glance| glance.words.as_str()), cx)
            .flex_1()
            .min_h(CELL)
            .flex()
            .flex_col()
            .px(space::BLOCK)
            .py(space::MD)
            .child(head)
            .child(name)
            .children(words);
        design::pressed_row(cell, ladder)
    }

    /// Apps by name in columns read down: those of a group, or those in none.
    fn app_names(
        &self,
        group: Option<&str>,
        rows: &[&SlotRow],
        across: usize,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = group.map_or_else(|| "apps".to_owned(), |group| format!("apps-{group}"));
        let mut names = div()
            .id(SharedString::from(id))
            .role(Role::Group)
            .aria_label(group.unwrap_or("Apps").to_owned())
            .flex_none()
            .flex()
            .items_start()
            .py(space::SM);
        for down in rows.chunks(rows.len().div_ceil(across)) {
            let mut column = div()
                .w(relative(1. / across as f32))
                .flex_none()
                .flex()
                .flex_col();
            for row in down {
                column = column.child(self.app_line(row, theme, ladder, cx));
            }
            names = names.child(column);
        }
        names
    }

    fn app_line(
        &self,
        row: &SlotRow,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = name(row, theme, ladder, |name| name.text_type(ladder.body));
        let line = self
            .app_place(row, None, cx)
            .min_h(ladder.hit)
            .flex()
            .items_center()
            .gap(space::LG)
            .px(space::BLOCK)
            .child(self.app_glyph(row, ladder.icon_row, theme, ladder))
            .child(name.flex_1().min_w_0())
            .children(self.put_mark(row, theme, ladder));
        design::pressed_row(line, ladder)
    }

    fn app_group(
        &self,
        name: &str,
        rows: &[&SlotRow],
        across: usize,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let node = Node::Shelf(name.to_owned());
        let unfolded = self.unfolded.contains(&node);
        let turns = cx.listener(move |view, _: &ClickEvent, _, cx| view.toggle(node.clone(), cx));
        let held: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
        let held = held.join(", ");
        let hides_new = !unfolded & rows.iter().any(|row| row.badge > 0);
        let dot = hides_new.then(|| {
            let id = SharedString::from(format!("new-in-{name}"));
            design::sidebar_mark(id, None, theme).flex_none()
        });
        let title = design::row_title(name.to_owned(), ladder, theme)
            .flex_1()
            .min_w_0()
            .font_weight(FontWeight::MEDIUM);
        let mark = design::fold_mark(unfolded, ladder.icon_row).text_color(theme.faint);
        let title = div()
            .flex()
            .items_center()
            .gap(space::SM)
            .child(title)
            .children(dot)
            .child(mark);
        let head = div()
            .id(SharedString::from(format!("shelf-{name}")))
            .min_h(ladder.hit)
            .flex()
            .flex_col()
            .px(space::BLOCK)
            .py(space::LG)
            .role(Role::Button)
            .aria_label(name.to_owned())
            .aria_expanded(unfolded)
            .focusable()
            .on_click(turns)
            .child(title)
            .when(!unfolded, |head| {
                head.aria_description(held.clone())
                    .child(design::row_caption(held, ladder, theme))
            });
        let names = unfolded.then(|| self.app_names(Some(name), rows, across, theme, ladder, cx));
        let held = SharedString::from(format!("shelf-{name}-held"));
        div()
            .id(SharedString::from(format!("shelf-{name}-whole")))
            .flex_none()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(theme.border)
            .child(design::pressed_row(head, ladder))
            .child(design::unfolded(held, names))
    }

    /// An app's place, whichever form it takes: what a press there does, and how it is said.
    fn app_place(
        &self,
        row: &SlotRow,
        says: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let program = row.program.clone();
        let presses = cx.listener(move |view, press: &ClickEvent, window, cx| {
            view.press_app(&program, press, window, cx);
        });
        let puts = self.phone.puts_on_desk;
        let new = (row.badge > 0).then(|| format!("{} new", row.badge));
        let said = std::iter::once(row.label.clone())
            .chain(says.map(str::to_owned))
            .chain(new);
        let said = match puts {
            true => resources::puts_on_desk(&row.label),
            false => said.collect::<Vec<_>>().join(", "),
        };
        let on_desk = puts.then(|| self.has_on_desk(&row.program));
        let id = format!("app-{}", row.program);
        let app = div()
            .id(SharedString::from(id.clone()))
            .role(Role::Button)
            .aria_label(said)
            .focusable()
            .on_click(presses)
            .when_some(on_desk, |app, on_desk| app.aria_toggled(on_desk.into()));
        shows_its_menu(app, id, Target::Program(row.program.clone()), cx)
    }

    fn app_glyph(&self, row: &SlotRow, side: Rems, theme: &Theme, ladder: &Ladder) -> Div {
        let drawn = self.drawn(&row.program);
        glyph(&drawn, &row.label, side, theme.muted, ladder)
    }

    fn put_mark(&self, row: &SlotRow, theme: &Theme, ladder: &Ladder) -> Option<Stateful<Div>> {
        let on_desk = self
            .phone
            .puts_on_desk
            .then(|| self.has_on_desk(&row.program))?;
        let (glyph, ink) = match on_desk {
            true => ("check", theme.foreground),
            false => ("plus", theme.muted),
        };
        let mark = div()
            .id(SharedString::from(format!("put-{}", row.program)))
            .flex_none()
            .child(design::icon(glyph, ladder.icon_row).text_color(ink));
        Some(mark)
    }
}

/// An app's name, and how much is new in it beside the name.
fn name(row: &SlotRow, theme: &Theme, ladder: &Ladder, styled: impl FnOnce(Div) -> Div) -> Div {
    let new = (row.badge > 0).then(|| {
        let id = SharedString::from(format!("new-{}", row.program));
        design::sidebar_mark(id, Some(row.badge.to_string()), theme)
            .flex_none()
            .text_type(ladder.small)
    });
    let words = design::one_line(div(), ladder)
        .min_w_0()
        .text_color(theme.foreground)
        .child(row.label.clone());
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(styled(words))
        .children(new)
}

fn find_line(find: &TextField, back: AnyElement, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let input = Input::new(FIND, find, "Find an app")
        .placeholder("Find an app")
        .virtual_keyboard(VirtualKeyboard::Search)
        .input_action(TextInputAction::Search);
    let field = design::field(input, ladder, theme).lead("search");
    let row = design::TitleRow {
        back: true,
        rises: false,
    };
    design::title_row("app-find-line", row, ladder, theme)
        .stays()
        .px(space::BLOCK)
        .child(back)
        .child(design::drawn_out(field, find.is_blank(), ladder))
}

fn says(words: &'static str, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id("apps-none")
        .p(space::BLOCK)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words)
}

fn across(cx: &mut Context<Sidebar>) -> usize {
    let drawn = f32::from(cx.rem_size()) / design::ROOT as f32;
    cx.measure(move |size| columns(f32::from(size.width) / drawn))
}

fn columns(width: f32) -> usize {
    ((width / LEAST_ACROSS) as usize).clamp(1, MOST_ACROSS)
}
