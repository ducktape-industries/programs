//! Finding anything by its name under a finger: a page over the place it was opened on, with every
//! app until something is typed. Then come an app, a place in one, a page of the app's own and what
//! any program holds that is called so, the best fit first, and under them, by program, what says it
//! and what is put away.
//! An app and a place are called by their English name too, whatever language they are drawn in.
use std::cmp::Reverse;
use std::collections::BTreeSet;

use view::design::{self, IconButton, Ladder, placeholder, space};
use view::methods::{
    HostPage, HostShow, Hosted, Method as _, Place as HostPlace, SlotFoundRow, SlotRow,
    WatchHostPages,
};
use view::prelude::*;
use view::{Div, Stateful};
use words::Fit;

use super::pull::{self, Pull};
use super::{back, column, page, stepped_in, tile};
use crate::Sidebar;
use crate::apps::{Drawing, names_to_come};
use crate::render::Drawn;
use crate::slot::told_or_logged;
use crate::words::{APP, SETTINGS};

const FIND: &str = "sidebar-find-text";
const FINDS: Words = crate::sentences::find_anything_by_name;
const NAMES: Words = crate::sentences::names;
const SEARCHING: Words = crate::sentences::searching;
const MISSED: Words = crate::sentences::some_of_it_could_not;
const SETTINGS_ICON: &str = "icons/settings.svg";

/// What is typed to find something, whether something found was opened out of it, and the app's own
/// pages, which one that has them names while that is asked.
#[derive(Default)]
pub(crate) struct Find {
    text: TextField,
    is_left: bool,
    pages: Vec<HostPage>,
    local: Vec<(Reverse<Fit>, usize, Row)>,
    nothing_matched: bool,
    _pages_heard: Option<Task<()>>,
    _hosted: Option<Task<()>>,
}

impl Find {
    pub(crate) fn sought(&self) -> String {
        self.text.text().trim().to_owned()
    }
}

/// What a press on a row found opens: an app, a link, or a page of the app's own by its key.
#[derive(Clone, Debug)]
enum Opens {
    App(String),
    Link(String),
    Page(String),
}

/// A row found: its title, what it is in, a few words more, and the icon of what it is in.
struct Row {
    title: String,
    of: String,
    beside: String,
    drawn: Drawn,
    opens: Opens,
}

impl Row {
    fn id(&self) -> String {
        match &self.opens {
            Opens::App(program) => format!("found-app-{program}"),
            Opens::Link(link) => format!("found-{link}"),
            Opens::Page(key) => format!("found-page-{key}"),
        }
    }
}

impl Sidebar {
    pub(super) fn finds(&mut self, finds: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.phone.find = finds.then(|| Find {
            _hosted: Some(cx.hear(cx.host().hosted(), |view: &mut Self, hosted, cx| {
                let names_pages = |hosted: Hosted| hosted.has(WatchHostPages::KIND);
                if hosted.is_some_and(names_pages) {
                    view.follow_pages(cx);
                }
            })),
            ..Find::default()
        });
        self.phone.pull = Pull::Rests;
        self.apps.puts_on_desk = false;
        if finds {
            window.focus(FIND);
        }
        cx.notify();
    }

    fn follow_pages(&mut self, cx: &mut Context<Self>) {
        let Some(find) = &mut self.phone.find else {
            return;
        };
        find._pages_heard = Some(cx.follow::<WatchHostPages>((), |view, pages, cx| {
            let pages = told_or_logged(pages, "the app's own pages", cx);
            if let Some((find, pages)) = view.phone.find.as_mut().zip(pages) {
                find.pages = pages.pages;
                cx.notify();
            }
        }));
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
        let called = self.called(find, theme, ladder, cx);
        if !called.is_empty() {
            let names = rows_of("found-names", NAMES).children(called);
            sections.push(names.into_any_element());
        }
        let found = self.finder.found();
        let mut beneath: Vec<(&String, Vec<&SlotFoundRow>)> = Vec::new();
        for row in found.rows.iter().filter(|row| !row.by_name) {
            match beneath.iter_mut().find(|(of, _)| **of == row.program) {
                Some((_, rows)) => rows.push(row),
                None => beneath.push((&row.program, vec![row])),
            }
        }
        for (program, of_one) in beneath {
            let label = self.slot.label(program);
            let head = SharedString::from(format!("found-in-{program}-head"));
            let head = design::section_head(head, label.clone(), ladder, theme).px(space::BLOCK);
            let rows = of_one.iter().map(|row| {
                let row = Row {
                    of: row.meta.clone(),
                    beside: String::new(),
                    ..self.row_of(row)
                };
                self.found_row(&row, theme, ladder, cx)
            });
            let rows: Vec<Stateful<Div>> = rows.collect();
            let id = SharedString::from(format!("found-in-{program}"));
            let section = rows_of(id, label).child(head).children(rows);
            sections.push(section.into_any_element());
        }
        let is_looking = self.finder.is_looking();
        if find.nothing_matched {
            let text = &found.text;
            let line = says(say!(nothing_matches_text, text), theme, ladder);
            sections.push(line.into_any_element());
        } else if sections.is_empty() & is_looking {
            let coming = design::coming("found-coming", SEARCHING, ladder, theme);
            let coming = coming.rows(design::Lead::Icon, placeholder::PAGE);
            sections.push(coming.build().into_any_element());
        } else if found.missed & !is_looking {
            sections.push(says(MISSED, theme, ladder).into_any_element());
        }
        sections
    }

    pub(crate) fn settle_phone_find(&mut self) {
        let Some(find) = &self.phone.find else {
            return;
        };
        let local = match find.sought().is_empty() {
            true => Vec::new(),
            false => self.local_names(find),
        };
        let found = self.finder.found();
        let empty = local.is_empty() & found.rows.is_empty();
        let answered = !found.text.is_empty() & !found.missed;
        let stands = !self.finder.is_looking() | find.nothing_matched;
        if let Some(find) = &mut self.phone.find {
            find.nothing_matched = empty & answered & stands;
            find.local = local;
        }
    }

    fn local_names(&self, find: &Find) -> Vec<(Reverse<Fit>, usize, Row)> {
        let typed = words::fold(&find.sought());
        let fits = |row: &Row| Fit::of(&typed, &row.title, "");
        let either_name = |(also, row): (&str, Row)| {
            let fit = fits(&row).max(Fit::of(&typed, also, ""));
            Some((fit?, row))
        };
        let apps = (self.slot.offered())
            .map(|row| (&*row.also, self.app_found(row)))
            .filter_map(either_name);
        let others = |row: &&SlotRow| row.program != sidebar_contract::PROGRAM;
        let places = (self.slot.rail.rows.iter().filter(others))
            .flat_map(|row| self.places_found(row))
            .filter_map(either_name);
        let pages = (find.pages.iter()).filter_map(|page| {
            let fit = Fit::of_the_apps_own(&typed, &page.name, &page.beside);
            let fit = fit.filter(|fit| *fit > Fit::Caption)?;
            Some((fit, page_found(page)))
        });
        let mut links = BTreeSet::new();
        let listed = (self
            .listed_unless(|program| self.finder.asks(program))
            .into_iter())
        .filter(|listed| links.insert(listed.link.clone()))
        .filter_map(|listed| {
            let row = Row {
                title: listed.title,
                of: self.slot.label(&listed.program),
                beside: String::new(),
                drawn: self.drawn(&listed.program),
                opens: Opens::Link(listed.link),
            };
            Some((fits(&row)?, row))
        });
        let mut rows: Vec<(Reverse<Fit>, usize, Row)> = Vec::new();
        let mut stand = |of_one_kind: Vec<(Fit, Row)>| {
            let placed = of_one_kind.into_iter().enumerate();
            rows.extend(placed.map(|(place, (fit, row))| (Reverse(fit), place, row)));
        };
        stand(apps.collect());
        stand(places.collect());
        stand(pages.collect());
        stand(listed.collect());
        rows
    }

    fn called(
        &self,
        find: &Find,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let typed = words::fold(&find.sought());
        let local = find
            .local
            .iter()
            .map(|(fit, place, row)| (*fit, *place, row));
        let found = self.finder.found().rows.iter().filter(|row| row.by_name);
        let remote: Vec<Row> = found.map(|row| self.row_of(row)).collect();
        let named = remote.iter().enumerate().map(|(place, row)| {
            let fit = Fit::of(&typed, &row.title, "").unwrap_or(Fit::Caption);
            (Reverse(fit), place, row)
        });
        let mut rows: Vec<_> = local.chain(named).collect();
        rows.sort_by_key(|(fit, place, _)| (*fit, *place));
        rows.into_iter()
            .map(|(_, _, row)| self.found_row(row, theme, ladder, cx))
            .collect()
    }

    fn app_found(&self, row: &SlotRow) -> Row {
        Row {
            title: row.label.clone(),
            of: APP.to_owned(),
            beside: String::new(),
            drawn: self.drawn(&row.program),
            opens: Opens::App(row.program.clone()),
        }
    }

    /// Each place a link opens, beside its English name.
    fn places_found<'a>(&'a self, row: &'a SlotRow) -> impl Iterator<Item = (&'a str, Row)> + 'a {
        row.places.iter().filter_map(|place| {
            let link = self.listed_link(&row.program, &place.route)?;
            let found = Row {
                title: place.name.clone(),
                of: row.label.clone(),
                beside: String::new(),
                drawn: Drawn {
                    icon: Some(place.icon.clone()),
                    tint: Tint::None,
                },
                opens: Opens::Link(link),
            };
            Some((&*place.also, found))
        })
    }

    fn row_of(&self, found: &SlotFoundRow) -> Row {
        Row {
            title: found.title.clone(),
            of: self.slot.label(&found.program),
            beside: found.meta.clone(),
            drawn: self.drawn(&found.program),
            opens: Opens::Link(found.link.clone()),
        }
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

    fn open_found(&mut self, opens: &Opens, cx: &mut Context<Self>) {
        match opens {
            Opens::App(program) => self.press_app(program, cx),
            Opens::Link(link) => self.open(Some(link.clone()), cx),
            Opens::Page(key) => cx.host().notify::<HostShow>(HostPlace::Page(key.clone())),
        }
        if let Some(find) = &mut self.phone.find {
            find.is_left = true;
        }
    }

    /// The sidebar went out of sight. Once something found was opened that is what covers it, so its
    /// place stands there again before the sidebar is next seen.
    pub(crate) fn find_is_covered(&mut self, cx: &mut Context<Self>) {
        if self.phone.find.as_ref().is_some_and(|find| find.is_left) {
            self.phone.find = None;
            cx.notify();
        }
    }
}

/// The field before anything is typed, for what shows it on its way here.
pub(super) fn blank(id: &'static str) -> Input {
    field_of(id, &TextField::default())
}

fn field_of(id: &'static str, text: &TextField) -> Input {
    Input::new(id, text, FINDS).placeholder(FINDS)
}

fn page_found(page: &HostPage) -> Row {
    Row {
        title: page.name.clone(),
        of: SETTINGS.to_owned(),
        beside: String::new(),
        drawn: Drawn {
            icon: Some(SETTINGS_ICON.to_owned()),
            tint: Tint::None,
        },
        opens: Opens::Page(page.key.clone()),
    }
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
