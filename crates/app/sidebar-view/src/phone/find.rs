//! Finding anything by its name under a finger: a page over the place it was opened on, with every
//! app until something is typed, then what goes by it (`crate::find`), the names first and under them,
//! by program, what says it and what is put away.
use view::design::{self, IconButton, Ladder, placeholder, space};
use view::prelude::*;
use view::{Div, Stateful};

use super::pull::{self, Pull};
use super::{back, column, page, stepped_in, tile};
use crate::Sidebar;
use crate::apps::{Drawing, names_to_come};
use crate::find::{Ends, Find, MISSED, Row, SEARCHING};

const FIND: &str = "sidebar-find-text";
const FINDS: Words = crate::sentences::find_anything_by_name;
const NAMES: Words = crate::sentences::names;

impl Sidebar {
    pub(super) fn finds(&mut self, finds: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.find = finds.then(|| Find::asked(cx));
        self.phone.pull = Pull::Rests;
        self.apps.puts_on_desk = false;
        if finds {
            window.focus(FIND);
        }
        cx.notify();
    }

    pub(super) fn find_button(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> IconButton<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<>> {
        let press = cx.listener(|view, _: &ClickEvent, window, cx| view.finds(true, window, cx));
        let glyph = design::icon("search", ladder.icon);
        design::icon_button("sidebar-find", glyph, FINDS, ladder, theme, press)
    }

    pub(super) fn phone_find(
        &self,
        find: &Find,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let apps = self.apps_by_name();
        let drawing = Drawing::of(theme, ladder, cx);
        let under = div()
            .id("phone-found")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll();
        let under = match (find.sought().is_empty(), apps.is_empty()) {
            (false, _) => under.children(self.found(find, theme, ladder, cx)),
            (true, true) => under.child(names_to_come(&drawing)),
            (true, false) => under.child(self.app_names(None, &apps, &drawing, cx)),
        };
        let column = column(self.find_line(find, theme, ladder, cx)).child(under);
        page("phone-find", 1, column, theme)
    }

    /// The field, in a row that stands where each place has its title, so the network's name over it
    /// stays as the pages move. What is found scrolls under it, so the field never goes up from there.
    fn find_line(
        &self,
        find: &Find,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let leaves = cx.listener(|view, _: &ClickEvent, window, cx| view.finds(false, window, cx));
        let typed = cx.listener(|_, _: &view::wire::TextChange, _, cx| cx.notify());
        let input = field_of(FIND, &find.text)
            .virtual_keyboard(VirtualKeyboard::Search)
            .input_action(TextInputAction::Search)
            .on_change(typed);
        let field = design::field(input, ladder, theme).lead("search");
        let field = match self.phone.pull {
            Pull::Opened => pull::opened(field).into_any_element(),
            _ => design::drawn_out(field, find.text.is_blank(), ladder).into_any_element(),
        };
        let row = design::TitleRow {
            back: true,
            rises: true,
        };
        let lead = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(space::XXS)
            .child(back(ladder, theme, leaves))
            .child(field);
        design::title_row("find-line", row, ladder, theme)
            .px(space::BLOCK)
            .child(lead)
    }

    fn found(
        &self,
        find: &Find,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut sections = Vec::new();
        let called = self.found_by_name(find);
        if !called.is_empty() {
            let called = called
                .iter()
                .map(|row| self.found_row(row, theme, ladder, cx));
            let called: Vec<Stateful<Div>> = called.collect();
            let names = rows_of("found-names", NAMES).children(called);
            sections.push(names.into_any_element());
        }
        for (program, rows) in self.beneath(find) {
            let label = self.slot.label(program);
            let head = SharedString::from(format!("found-in-{program}-head"));
            let head = design::section_head(head, label.clone(), ladder, theme).px(space::BLOCK);
            let rows = rows
                .iter()
                .map(|row| self.found_row(row, theme, ladder, cx));
            let rows: Vec<Stateful<Div>> = rows.collect();
            let id = SharedString::from(format!("found-in-{program}"));
            let section = rows_of(id, label).child(head).children(rows);
            sections.push(section.into_any_element());
        }
        let ends = self.find_ends(find, sections.is_empty());
        sections.extend(ends.map(|ends| match ends {
            Ends::Nothing(text) => {
                says(say!(nothing_matches_text, text), theme, ladder).into_any_element()
            }
            Ends::Coming => {
                let coming = design::coming("found-coming", SEARCHING, ladder, theme);
                let coming = coming.rows(design::Lead::Icon, placeholder::PAGE);
                coming.build().into_any_element()
            }
            Ends::Missed => says(MISSED, theme, ladder).into_any_element(),
        }));
        sections
    }

    fn found_row(
        &self,
        row: &Row,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let holds = |said: &&str| !said.is_empty();
        let caption: Vec<&str> = [&*row.of, &*row.beside].into_iter().filter(holds).collect();
        let said = [&[&*row.title], &*caption].concat().join(", ");
        let caption = (!caption.is_empty()).then(|| caption.join(" \u{b7} "));
        let opens = row.opens.clone();
        let press = cx.listener(move |view, _: &ClickEvent, _, cx| view.open_found(&opens, cx));
        let title = design::row_title(row.title.clone(), ladder, theme);
        let words = design::row_words(title)
            .children(caption.map(|caption| design::row_caption(caption, ladder, theme)));
        let drawn = design::row(SharedString::from(row.id()), ladder, theme)
            .min_h(ladder.row_tall)
            .pl(stepped_in(0))
            .border_b_0()
            .role(Role::Button)
            .aria_label(said)
            .focusable()
            .on_click(press)
            .child(tile(&row.drawn, &row.of, theme, ladder))
            .child(words);
        design::pressed(drawn, ladder)
    }
}

/// The field before anything is typed, for what shows it on its way here.
pub(super) fn blank(id: &'static str) -> Input {
    field_of(id, &TextField::default())
}

fn field_of(id: &'static str, text: &TextField) -> Input {
    Input::new(id, text, FINDS).placeholder(FINDS)
}

fn rows_of(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(label)
        .flex_none()
        .flex()
        .flex_col()
        .py(space::SM)
}

fn says(words: impl IntoElement, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id("found-says")
        .w_full()
        .flex_none()
        .p(space::BLOCK)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words)
}
