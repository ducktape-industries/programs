//! The apps of Resources, one way under a pointer and under a finger: on top those last opened from
//! there, each with what it says of itself now, then the others by name in columns read down, and
//! each group the rail names as one line that says what it holds and unfolds in place.
use std::rc::Rc;

use view::design::{self, Ladder, placeholder, space};
use view::methods::SlotRow;
use view::prelude::*;
use view::{Div, FontWeight, Hsla, Rems, Stateful, relative};

use crate::glances;
use crate::menu::Target;
use crate::phone::Place;
use crate::recent::Recent;
use crate::render::{Drawn, Menus, head_shown, pressable, widely};
use crate::resources::{Line, Stands};
use crate::rows::{presses, shows_its_menu};
use crate::{LIST, Mode, Node, Sidebar, Spot, words};

const MOST_ACROSS: usize = 4;
const FACE: design::Face = design::Face::of(34.);
const FACES: usize = 3;
const APPS: Words = crate::sentences::apps;
const LAST_OPENED: Words = crate::sentences::recently_opened;

/// Whether a press puts an app on Desk, and those on top: `Recent` as it stood when it could last move,
/// which it can't while a pointer is on it or a phone shows it: an app opened from there would leave
/// its place as its page is still on the way over it.
#[derive(Default)]
pub(crate) struct Apps {
    pub(crate) puts_on_desk: bool,
    on_top: Vec<String>,
}

impl Apps {
    pub(crate) fn stand(&mut self, recent: &Recent) {
        self.on_top = recent.programs().map(str::to_owned).collect();
    }

    pub(crate) fn on_top(&self) -> impl Iterator<Item = &str> {
        self.on_top.iter().map(String::as_str)
    }
}

/// The apps in the order they are read, each once: on top, in no group, then in each group.
pub(crate) struct Sections<'a> {
    recent: Vec<&'a SlotRow>,
    alone: Vec<&'a SlotRow>,
    groups: Vec<(&'a str, Vec<&'a SlotRow>)>,
}

impl Sections<'_> {
    pub(crate) fn is_empty(&self) -> bool {
        self.recent.is_empty() & self.alone.is_empty() & self.groups.is_empty()
    }

    fn group_of(&self, program: &str) -> Option<&str> {
        let holds = |rows: &[&SlotRow]| rows.iter().any(|row| row.program == program);
        (self.groups.iter())
            .find(|(_, rows)| holds(rows))
            .map(|(name, _)| *name)
    }
}

/// How large an app is drawn, in a cell on top and in a line by its name.
struct Sizes {
    least_across: f32,
    side: Rems,
    cell: Rems,
    cell_head: Rems,
    cell_icon: Rems,
    cell_name: design::Type,
    cell_words: design::Type,
    over: Rems,
    under_the_head: Rems,
    under_the_name: Rems,
    line: Rems,
    beside: Rems,
    group: Rems,
}

impl Sizes {
    fn of(ladder: &Ladder) -> Self {
        match ladder.touch {
            true => Self {
                least_across: 172.,
                side: space::BLOCK,
                cell: design::rem(108.),
                cell_head: design::rem(34.),
                cell_icon: design::rem(24.),
                cell_name: ladder.heading,
                cell_words: ladder.small,
                over: space::MD,
                under_the_head: space::XS,
                under_the_name: space::XXS,
                line: ladder.hit,
                beside: space::LG,
                group: space::LG,
            },
            false => Self {
                least_across: 140.,
                side: space::SM,
                cell: design::rem(70.),
                cell_head: design::rem(18.),
                cell_icon: design::rem(18.),
                cell_name: design::Type::size(design::text::SECTION),
                cell_words: ladder.secondary,
                over: space::SM,
                under_the_head: space::XXS,
                under_the_name: design::rem(0.),
                line: ladder.row,
                beside: space::XS,
                group: space::XS,
            },
        }
    }
}

/// What the apps of one draw share; the spots, picked and spoken of, are a pointer's list's alone.
pub(crate) struct Drawing<'a> {
    theme: &'a Theme,
    ladder: &'a Ladder,
    sizes: Sizes,
    across: usize,
    picked: Option<Spot>,
    leads: Option<Spot>,
}

impl<'a> Drawing<'a> {
    pub(crate) fn of(theme: &'a Theme, ladder: &'a Ladder, cx: &mut Context<Sidebar>) -> Self {
        let sizes = Sizes::of(ladder);
        let least = sizes.least_across;
        let drawn = f32::from(cx.rem_size()) / design::ROOT as f32;
        let across = cx.measure(move |size| columns(f32::from(size.width) / drawn, least));
        Self {
            theme,
            ladder,
            sizes,
            across,
            picked: None,
            leads: None,
        }
    }

    fn cells_across(&self) -> usize {
        match (self.across, self.ladder.touch) {
            (MOST_ACROSS, _) => MOST_ACROSS,
            (1, true) => 1,
            _ => 2,
        }
    }

    fn is_picked(&self, spot: &Spot) -> bool {
        self.picked.as_ref() == Some(spot)
    }

    fn leads(&self, spot: &Spot) -> bool {
        self.leads.as_ref() == Some(spot)
    }

    fn words(&self, words: impl Into<SharedString>) -> Div {
        let line = match self.ladder.touch {
            true => design::one_line(div(), self.ladder),
            false => div().min_w_0().whitespace_normal(),
        };
        line.child(words.into())
    }
}

impl Sidebar {
    pub(crate) fn settle_apps(&mut self) {
        let is_under_the_hand = match self.phone.held {
            true => self.attended.on_screen & self.shows_the_apps(),
            false => (self.mode == Mode::Resources) & !self.is_left_alone(),
        };
        if !is_under_the_hand {
            self.apps.stand(&self.recent);
        }
    }

    pub(crate) fn apps_wait_to_move(&self) -> bool {
        !self.apps.on_top().eq(self.recent.programs())
    }

    pub(crate) fn apps_by_name(&self) -> Vec<&SlotRow> {
        let mut apps: Vec<&SlotRow> = self.slot.offered().collect();
        apps.sort_by_cached_key(|row| row.label.to_lowercase());
        apps
    }

    pub(crate) fn app_sections(&self) -> Sections<'_> {
        let apps = self.apps_by_name();
        let recent: Vec<&SlotRow> = (self.apps.on_top())
            .filter_map(|program| apps.iter().find(|row| row.program == program).copied())
            .collect();
        let below = |group: Option<&str>| -> Vec<&SlotRow> {
            (apps.iter().copied())
                .filter(|row| row.group.as_deref() == group)
                .filter(|row| !recent.iter().any(|on_top| on_top.program == row.program))
                .collect()
        };
        let alone = below(None);
        let groups = (self.slot.shelves().into_iter())
            .map(|name| (name, below(Some(name))))
            .filter(|(_, held)| !held.is_empty())
            .collect();
        Sections {
            recent,
            alone,
            groups,
        }
    }

    pub(crate) fn group_spot(&self, program: &str) -> Option<Spot> {
        let sections = self.app_sections();
        let name = sections.group_of(program)?;
        Some(Spot::Shelf(name.to_owned()))
    }

    fn app_spots(&self, sections: &Sections) -> Vec<Spot> {
        let spot = |row: &&SlotRow| Spot::Program(row.program.clone());
        let mut spots: Vec<Spot> = (sections.recent.iter().chain(&sections.alone))
            .map(spot)
            .collect();
        for (name, held) in &sections.groups {
            spots.push(Spot::Shelf((*name).to_owned()));
            if self.shelf_is_unfolded(name) {
                spots.extend(held.iter().map(spot));
            }
        }
        spots
    }

    fn shelf_is_unfolded(&self, name: &str) -> bool {
        self.unfolded.contains(&Node::Shelf(name.to_owned()))
    }

    pub(crate) fn press_app(&mut self, program: &str, cx: &mut Context<Self>) {
        if self.apps.puts_on_desk {
            return self.turn_on_desk(program, cx);
        }
        let shows_its_list = self.phone.held & self.lists(program);
        match shows_its_list {
            true => {
                self.opened_from_resources(program, cx);
                (self.phone.place, self.phone.find) = (Place::Resources, None);
                self.set_mode(Mode::Resources, cx);
                self.enter(Some(program.to_owned()), cx);
                cx.notify();
            }
            false => self.open_program(program, cx),
        }
    }

    pub(crate) fn may_put_apps_on_desk(&self, sections: &Sections) -> bool {
        self.desk_is_known() & !sections.is_empty()
    }

    pub(crate) fn put_word(&self) -> Words {
        match self.apps.puts_on_desk {
            true => crate::sentences::done,
            false => words::PUT_ON_DESK,
        }
    }

    pub(crate) fn turn_putting_on_desk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apps.puts_on_desk = !self.apps.puts_on_desk;
        self.focus_list(LIST, window);
        cx.notify();
    }

    pub(crate) fn column_apps(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let sections = self.app_sections();
        let refused = self.workspace.refused.first().cloned();
        let spots: Vec<Spot> = (refused.iter().map(|_| Spot::Refused))
            .chain(self.app_spots(&sections))
            .collect();
        let menus: Menus = (spots.iter())
            .map(|spot| match spot {
                Spot::Program(program) => Some((app_id(program), Target::Program(program.clone()))),
                _ => None,
            })
            .collect();
        let at = self.active_at(&spots);
        let drawing = Drawing {
            picked: at.and_then(|at| spots.get(at).cloned()),
            leads: spots.get(at.unwrap_or(0)).cloned(),
            ..Drawing::of(theme, ladder, cx)
        };
        let refused = refused.map(|words| {
            let stands = Stands {
                active: drawing.is_picked(&Spot::Refused),
                leads: drawing.leads(&Spot::Refused),
                ..Stands::default()
            };
            let shown = head_shown(&Line::Refused(words), stands);
            self.line_row(&shown, ladder, theme, cx).flex_none()
        });
        let head = self.column_head(&sections, &drawing, cx);
        let drawn = match sections.is_empty() {
            true => vec![names_to_come(&drawing).into_any_element()],
            false => self.apps_drawn(&sections, &drawing, cx),
        };
        self.list(LIST, APPS, Rc::from([]), spots, menus, at, cx)
            .children(refused)
            .child(head)
            .children(drawn)
    }

    fn column_head(
        &self,
        sections: &Sections,
        drawing: &Drawing,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Drawing { theme, ladder, .. } = drawing;
        let name = match sections.recent.is_empty() {
            true => APPS,
            false => LAST_OPENED,
        };
        let put = self.may_put_apps_on_desk(sections).then(|| {
            let says = self.put_word();
            let press = cx.listener(|view, _: &ClickEvent, window, cx| {
                view.turn_putting_on_desk(window, cx);
            });
            let word = div()
                .id("apps-put")
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.sidebar_foreground)
                .child(says)
                .on_click(press);
            pressable(widely(word), says)
        });
        let head = div()
            .id("apps-head")
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(space::SM)
            .min_h(ladder.row)
            .px(drawing.sizes.side)
            .border_b_1()
            .border_color(theme.sidebar_border)
            .text_type(ladder.secondary)
            .text_color(theme.sidebar_muted);
        design::wraps(head, ladder)
            .child(drawing.words(name))
            .children(put)
    }

    pub(crate) fn apps_drawn(
        &self,
        sections: &Sections,
        drawing: &Drawing,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut drawn = Vec::new();
        if !sections.recent.is_empty() {
            let top = self.recent_apps(&sections.recent, drawing, cx);
            drawn.push(top.into_any_element());
        }
        if !sections.alone.is_empty() {
            let names = self.app_names(None, &sections.alone, drawing, cx);
            let names = names
                .border_b_1()
                .border_color(drawing.theme.sidebar_border);
            drawn.push(names.into_any_element());
        }
        for (name, held) in &sections.groups {
            let group = self.app_group(name, held, drawing, cx);
            drawn.push(group.into_any_element());
        }
        drawn
    }

    fn recent_apps(
        &self,
        recent: &[&SlotRow],
        drawing: &Drawing,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Drawing { theme, ladder, .. } = drawing;
        let border = theme.sidebar_border;
        let head = ladder.touch.then(|| {
            design::section_head("apps-recent-head", LAST_OPENED, ladder, theme)
                .pb(space::SM)
                .border_b_1()
                .border_color(border)
        });
        let mut section = div()
            .id("apps-recent")
            .role(Role::Group)
            .aria_label(LAST_OPENED)
            .flex_none()
            .flex()
            .flex_col()
            .children(head);
        for rows in recent.chunks(drawing.cells_across()) {
            let mut line = div().flex().border_b_1().border_color(border);
            for (at, row) in rows.iter().enumerate() {
                let side = div()
                    .w(relative(1. / rows.len() as f32))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .when(at + 1 < rows.len(), |side| {
                        side.border_r_1().border_color(border)
                    });
                line = line.child(side.child(self.app_cell(row, drawing, cx)));
            }
            section = section.child(line);
        }
        section
    }

    fn app_cell(&self, row: &SlotRow, drawing: &Drawing, cx: &mut Context<Self>) -> Stateful<Div> {
        let Drawing {
            theme,
            ladder,
            sizes,
            ..
        } = drawing;
        let glance = self.glance_of(&row.program);
        let shows_who = ladder.touch & !self.apps.puts_on_desk;
        let who = (glance.filter(|_| shows_who)).map_or(&[][..], |glance| glance.who.as_slice());
        let mut faces = div().flex().flex_none().gap(space::XS);
        for account in who.iter().take(FACES) {
            let wearer = self.accounts.faces().of(*account);
            faces = faces.child(design::face(wearer, FACE, theme));
        }
        let head = div()
            .min_h(sizes.cell_head)
            .flex()
            .items_center()
            .justify_between()
            .child(self.app_glyph(row, sizes.cell_icon, drawing))
            .child(faces)
            .children(self.put_mark(row, drawing));
        let name = div()
            .mt(sizes.under_the_head)
            .child(name(row, drawing, |name| {
                name.text_type(sizes.cell_name)
                    .font_weight(FontWeight::MEDIUM)
            }));
        let words = glance.map(|glance| {
            (drawing.words(glance.words.clone()))
                .mt(sizes.under_the_name)
                .text_type(sizes.cell_words)
                .text_color(glances::ink(glance.mark, theme))
        });
        let says = glance.map(|glance| glance.words.as_str());
        self.app_place(row, says, 1, drawing, cx)
            .flex_1()
            .min_h(sizes.cell)
            .flex()
            .flex_col()
            .px(sizes.side)
            .py(sizes.over)
            .child(head)
            .child(name)
            .children(words)
    }

    pub(crate) fn app_names(
        &self,
        group: Option<&str>,
        rows: &[&SlotRow],
        drawing: &Drawing,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = group.map_or_else(|| "apps".to_owned(), |group| format!("apps-{group}"));
        let level = match group {
            Some(_) => 2,
            None => 1,
        };
        let said = group.map_or(APPS.said(), |group| self.slot.shelf_said(group));
        let across = drawing.across;
        let mut names = div()
            .id(SharedString::from(id))
            .role(Role::Group)
            .aria_label(said.to_owned())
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
                column = column.child(self.app_line(row, level, drawing, cx));
            }
            names = names.child(column);
        }
        names
    }

    fn app_line(
        &self,
        row: &SlotRow,
        level: usize,
        drawing: &Drawing,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Drawing { ladder, sizes, .. } = drawing;
        let name = name(row, drawing, |name| name.text_type(ladder.body));
        self.app_place(row, None, level, drawing, cx)
            .min_h(sizes.line)
            .flex()
            .items_center()
            .gap(sizes.beside)
            .px(sizes.side)
            .child(self.app_glyph(row, ladder.icon_row, drawing))
            .child(name.flex_1().min_w_0())
            .children(self.put_mark(row, drawing))
    }

    fn app_group(
        &self,
        name: &str,
        rows: &[&SlotRow],
        drawing: &Drawing,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Drawing {
            theme,
            ladder,
            sizes,
            ..
        } = drawing;
        let unfolded = self.shelf_is_unfolded(name);
        let held: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
        let held = held.join(", ");
        let hides_new = !unfolded & rows.iter().any(|row| row.badge > 0);
        let dot = hides_new.then(|| {
            let id = SharedString::from(format!("new-in-{name}"));
            design::sidebar_mark(id, None, theme).flex_none()
        });
        let said = self.slot.shelf_said(name);
        let title = design::row_title(said.to_owned(), ladder, theme)
            .flex_1()
            .min_w_0()
            .text_color(theme.sidebar_foreground)
            .font_weight(FontWeight::MEDIUM);
        let mark = design::fold_mark(unfolded, ladder.icon_row).text_color(theme.faint);
        let title = div()
            .flex()
            .items_center()
            .gap(space::SM)
            .child(title)
            .children(dot)
            .child(mark);
        let caption = match ladder.touch {
            true => design::row_caption(held.clone(), ladder, theme),
            false => (drawing.words(held.clone()))
                .text_type(ladder.secondary)
                .text_color(theme.sidebar_muted),
        };
        let head = div()
            .id(SharedString::from(format!("shelf-{name}")))
            .min_h(sizes.line)
            .flex()
            .flex_col()
            .px(sizes.side)
            .py(sizes.group)
            .aria_label(said.to_owned())
            .aria_expanded(unfolded)
            .child(title)
            .when(!unfolded, |head| head.aria_description(held).child(caption));
        let head = takes_a_press(head, Spot::Shelf(name.to_owned()), 1, drawing, cx);
        let names = unfolded.then(|| self.app_names(Some(name), rows, drawing, cx));
        let held = SharedString::from(format!("shelf-{name}-held"));
        div()
            .id(SharedString::from(format!("shelf-{name}-whole")))
            .flex_none()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(theme.sidebar_border)
            .child(head)
            .child(design::unfolded(held, names))
    }

    fn app_place(
        &self,
        row: &SlotRow,
        says: Option<&str>,
        level: usize,
        drawing: &Drawing,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let puts = self.apps.puts_on_desk;
        let new = (row.badge > 0).then(|| say!(badge_new, badge = row.badge));
        let said = std::iter::once(row.label.clone())
            .chain(says.map(str::to_owned))
            .chain(new);
        let said = match puts {
            true => say!(put_label_on_desk, label = row.label),
            false => said.collect::<Vec<_>>().join(", "),
        };
        let on_desk = puts.then(|| self.has_on_desk(&row.program));
        let id = app_id(&row.program);
        let (spot, target) = (
            Spot::Program(row.program.clone()),
            Target::Program(row.program.clone()),
        );
        let app = div()
            .id(SharedString::from(id.clone()))
            .aria_label(said)
            .when_some(on_desk, |app, on_desk| app.aria_toggled(on_desk.into()));
        let app = shows_its_menu(app, id, target.clone(), cx);
        let app = match drawing.ladder.touch {
            true => app,
            false => self.hears_a_pointer(app, &spot, target, cx),
        };
        takes_a_press(app, spot, level, drawing, cx)
    }

    fn hears_a_pointer(
        &self,
        app: Stateful<Div>,
        spot: &Spot,
        target: Target,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let anchor = (self.menu_waits_at(&target)).then(|| self.anchor(cx));
        let opens = cx.listener(move |view, event: &MouseDownEvent, window, cx| {
            view.open_menu(target.clone(), Some(event.position), window, cx)
        });
        app.relative()
            .on_mouse_down(MouseButton::Right, opens)
            .when_some(self.address_of(spot), |app, address| app.resource(address))
            .children(anchor)
    }

    fn app_glyph(&self, row: &SlotRow, side: Rems, drawing: &Drawing) -> Div {
        let drawn = self.drawn(&row.program);
        let ink = drawing.theme.sidebar_muted;
        glyph(&drawn, &row.label, side, ink, drawing.ladder)
    }

    fn put_mark(&self, row: &SlotRow, drawing: &Drawing) -> Option<Stateful<Div>> {
        let Drawing { theme, ladder, .. } = drawing;
        let puts = self.apps.puts_on_desk;
        let on_desk = puts.then(|| self.has_on_desk(&row.program))?;
        let (glyph, ink) = match on_desk {
            true => ("check", theme.sidebar_foreground),
            false => ("plus", theme.sidebar_muted),
        };
        let mark = div()
            .id(SharedString::from(format!("put-{}", row.program)))
            .flex_none()
            .child(design::icon(glyph, ladder.icon_row).text_color(ink));
        Some(mark)
    }
}

fn takes_a_press(
    place: Stateful<Div>,
    spot: Spot,
    level: usize,
    drawing: &Drawing,
    cx: &mut Context<Sidebar>,
) -> Stateful<Div> {
    let place = place.on_click(presses(spot.clone(), None, cx));
    if drawing.ladder.touch {
        let place = place.role(Role::Button).focusable();
        return design::pressed_row(place, drawing.ladder);
    }
    let raised = drawing.theme.sidebar_raised;
    let (is_picked, leads) = (drawing.is_picked(&spot), drawing.leads(&spot));
    let hovered = cx.listener(move |view, over: &bool, _, cx| {
        if *over {
            view.pick(spot.clone(), cx);
        }
    });
    let place = place
        .aria_level(level)
        .aria_selected(false)
        .when(is_picked, |place| place.bg(raised))
        .hover(move |style| style.bg(raised))
        .on_hover(hovered);
    design::item(place, Role::TreeItem, leads)
}

fn app_id(program: &str) -> String {
    format!("app-{program}")
}

fn name(row: &SlotRow, drawing: &Drawing, styled: impl FnOnce(Div) -> Div) -> Div {
    let Drawing { theme, ladder, .. } = drawing;
    let new = (row.badge > 0).then(|| {
        let id = SharedString::from(format!("new-{}", row.program));
        let mark = design::sidebar_mark(id, Some(row.badge.to_string()), theme).flex_none();
        match ladder.touch {
            true => mark.text_type(ladder.small),
            false => mark,
        }
    });
    let words = (drawing.words(row.label.clone()))
        .min_w_0()
        .text_color(theme.sidebar_foreground);
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(styled(words))
        .children(new)
}

pub(crate) fn glyph(drawn: &Drawn, program: &str, side: Rems, ink: Hsla, ladder: &Ladder) -> Div {
    let glyph = div()
        .size(side)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_color(ink);
    match &drawn.icon {
        Some(icon) => glyph.child(view::svg().path(icon.clone()).size(side).text_color(ink)),
        None => {
            let initial: String = (program.chars().take(1))
                .flat_map(char::to_uppercase)
                .collect();
            glyph.text_type(ladder.body).child(initial)
        }
    }
}

pub(crate) fn names_to_come(drawing: &Drawing) -> Stateful<Div> {
    let Drawing {
        theme,
        ladder,
        sizes,
        across,
        ..
    } = drawing;
    let fill = match ladder.touch {
        true => theme.surface_raised,
        false => theme.sidebar_raised,
    };
    let name = |side: usize, at: usize| {
        let name = placeholder::line(ladder.body, placeholder::title_at(at + side), fill);
        div()
            .min_h(sizes.line)
            .flex()
            .items_center()
            .gap(sizes.beside)
            .px(sizes.side)
            .opacity(placeholder::faint(at, placeholder::PAGE))
            .child(placeholder::bar(fill).size(ladder.icon_row))
            .child(name.flex_1().min_w_0())
    };
    let column = |side: usize| {
        let names = (0..placeholder::PAGE).map(|at| name(side, at));
        let column = div().w(relative(1. / *across as f32)).flex_none();
        column.flex().flex_col().children(names)
    };
    let columns = div().flex().items_start().py(space::SM);
    let columns = columns.children((0..*across).map(column));
    placeholder::region("apps-reading", words::READING, columns).flex_none()
}

fn columns(width: f32, least: f32) -> usize {
    ((width / least) as usize).clamp(1, MOST_ACROSS)
}
