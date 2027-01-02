//! Finding anything by its name from the sidebar: what is typed, and what goes by it. First an app, a
//! place in one, a page of the app's own and what any program holds that is called so, the best fit
//! first; then, by program, what says it and what is put away. A finger holds it as a page over a
//! place (`phone/find.rs`), and an empty tab is for it (`new_tab.rs`).
//! An app and a place are called by their English name too, whatever language they are drawn in.
use std::cmp::Reverse;
use std::collections::BTreeSet;

use view::methods::{
    HostPage, HostShow, Hosted, Method as _, Place as HostPlace, SlotFoundRow, SlotRow,
    WatchHostPages,
};
use view::prelude::*;
use words::Fit;

use crate::render::Drawn;
use crate::slot::told_or_logged;
use crate::words::{APP, SETTINGS};
use crate::{Listed, Sidebar};

pub(crate) const SEARCHING: Words = crate::sentences::searching;
pub(crate) const MISSED: Words = crate::sentences::some_of_it_could_not;
const SETTINGS_ICON: &str = "icons/settings.svg";

/// What is typed to find something, whether something found was opened out of it, and the app's own
/// pages, which one that has them names while that is asked.
#[derive(Default)]
pub(crate) struct Find {
    pub(crate) text: TextField,
    is_left: bool,
    pages: Vec<HostPage>,
    pub(crate) called: Vec<Row>,
    pub(crate) beneath: Vec<(String, Vec<Row>)>,
    nothing_matched: bool,
    _pages_heard: Option<Task<()>>,
    _hosted: Option<Task<()>>,
}

impl Find {
    pub(crate) fn asked(cx: &mut Context<Sidebar>) -> Self {
        let hosted = cx.hear(cx.host().hosted(), |view: &mut Sidebar, hosted, cx| {
            let names_pages = |hosted: Hosted| hosted.has(WatchHostPages::KIND);
            if hosted.is_some_and(names_pages) {
                view.follow_pages(cx);
            }
        });
        Find {
            _hosted: Some(hosted),
            ..Find::default()
        }
    }

    pub(crate) fn sought(&self) -> String {
        self.text.text().trim().to_owned()
    }
}

/// What a press on a row found opens: an app, a link, or a page of the app's own by its key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Opens {
    App(String),
    Link(String),
    Page(String),
}

/// A row found: its title, what it is in, a few words more, and the icon of what it is in.
#[derive(Clone)]
pub(crate) struct Row {
    pub(crate) title: String,
    pub(crate) of: String,
    pub(crate) beside: String,
    pub(crate) drawn: Drawn,
    pub(crate) opens: Opens,
}

impl Row {
    pub(crate) fn id(&self) -> String {
        match &self.opens {
            Opens::App(program) => format!("found-app-{program}"),
            Opens::Link(link) => format!("found-{link}"),
            Opens::Page(key) => format!("found-page-{key}"),
        }
    }
}

/// What is said where the rows found end: nothing goes by what was typed, it is still looked for and
/// nothing is found yet, or some of what was asked did not answer.
pub(crate) enum Ends {
    Nothing(String),
    Coming,
    Missed,
}

impl Sidebar {
    fn follow_pages(&mut self, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        find._pages_heard = Some(cx.follow::<WatchHostPages>((), |view, pages, cx| {
            let pages = told_or_logged(pages, "the app's own pages", cx);
            if let Some((find, pages)) = view.find.as_mut().zip(pages) {
                find.pages = pages.pages;
                cx.notify();
            }
        }));
    }

    pub(crate) fn settle_find(&mut self) {
        let Some(find) = &self.find else {
            return;
        };
        let typed = words::fold(&find.sought());
        let mut names = match typed.is_empty() {
            true => Vec::new(),
            false => self.local_names(find, &typed),
        };
        let found = self.finder.found();
        let named = found.rows.iter().filter(|row| row.by_name);
        names.extend(named.enumerate().map(|(place, row)| {
            let fit = Fit::of(&typed, &row.title, "").unwrap_or(Fit::Caption);
            (Reverse(fit), place, self.row_of(row))
        }));
        names.sort_by_key(|(fit, place, _)| (*fit, *place));
        let mut seen = BTreeSet::new();
        let mut first = |row: &Row| seen.insert(row.opens.clone());
        let called: Vec<Row> = names
            .into_iter()
            .map(|(_, _, row)| row)
            .filter(&mut first)
            .collect();
        let mut beneath: Vec<(String, Vec<Row>)> = Vec::new();
        for hit in found.rows.iter().filter(|row| !row.by_name) {
            let row = Row {
                of: hit.meta.clone(),
                beside: String::new(),
                ..self.row_of(hit)
            };
            if !first(&row) {
                continue;
            }
            match beneath.iter_mut().find(|(of, _)| *of == hit.program) {
                Some((_, rows)) => rows.push(row),
                None => beneath.push((hit.program.clone(), vec![row])),
            }
        }
        let empty = called.is_empty() & beneath.is_empty();
        let answered = !found.text.is_empty() & !found.missed;
        let stands = !self.finder.is_looking() | find.nothing_matched;
        if let Some(find) = &mut self.find {
            find.nothing_matched = empty & answered & stands;
            find.called = called;
            find.beneath = beneath;
        }
    }

    fn local_names(&self, find: &Find, typed: &str) -> Vec<(Reverse<Fit>, usize, Row)> {
        let fits = |row: &Row| Fit::of(typed, &row.title, "");
        let either_name = |(also, row): (&str, Row)| {
            let fit = fits(&row).max(Fit::of(typed, also, ""));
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
            let fit = Fit::of_the_apps_own(typed, &page.name, &page.beside);
            let fit = fit.filter(|fit| *fit > Fit::Caption)?;
            Some((fit, page_found(page)))
        });
        // What was left lately has its title here, so it stands before its program has answered. Where a
        // word of it starts so, it stands above what programs find, or Enter would open another thing
        // once they have.
        let lately = self.lately().into_iter().filter_map(|left| {
            let (title, program) = (left.title, left.program);
            let fit = match Fit::of(typed, &title, "")? {
                Fit::Word => Fit::Start,
                fit => fit,
            };
            let link = self.listed_link(&program, &left.item)?;
            let listed = Listed {
                title,
                program,
                link,
            };
            Some((Reverse(fit), 0, self.listed_found(listed)))
        });
        let lately: Vec<(Reverse<Fit>, usize, Row)> = lately.collect();
        let listed = (self
            .listed_unless(|program| self.finder.asks(program))
            .into_iter())
        .filter_map(|listed| {
            let row = self.listed_found(listed);
            Some((fits(&row)?, row))
        });
        let placed = |of_one_kind: Vec<(Fit, Row)>| {
            let placed = of_one_kind.into_iter().enumerate();
            placed.map(|(place, (fit, row))| (Reverse(fit), place, row))
        };
        let mut rows: Vec<(Reverse<Fit>, usize, Row)> = placed(apps.collect()).collect();
        if !lately.is_empty() {
            // every app that fits as well stands before what was left, and not only the first
            rows.iter_mut().for_each(|(_, place, _)| *place = 0);
        }
        rows.extend(lately);
        rows.extend(placed(places.collect()));
        rows.extend(placed(pages.collect()));
        rows.extend(placed(listed.collect()));
        rows
    }

    pub(crate) fn find_ends(&self, find: &Find, found_none: bool) -> Option<Ends> {
        let found = self.finder.found();
        let is_looking = self.finder.is_looking();
        if find.nothing_matched {
            return Some(Ends::Nothing(found.text.clone()));
        }
        if found_none & is_looking {
            return Some(Ends::Coming);
        }
        (found.missed & !is_looking).then_some(Ends::Missed)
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

    pub(crate) fn listed_found(&self, listed: Listed) -> Row {
        Row {
            title: listed.title,
            of: self.slot.label(&listed.program),
            beside: String::new(),
            drawn: self.drawn(&listed.program),
            opens: Opens::Link(listed.link),
        }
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

    pub(crate) fn open_found(&mut self, opens: &Opens, cx: &mut Context<Self>) {
        match opens {
            Opens::App(program) => self.press_app(program, cx),
            Opens::Link(link) => self.open(Some(link.clone()), cx),
            Opens::Page(key) => cx.host().notify::<HostShow>(HostPlace::Page(key.clone())),
        }
        if let Some(find) = &mut self.find {
            find.is_left = true;
        }
    }

    /// The sidebar went out of sight. Once something found was opened that is what covers it, so its
    /// place stands there again before the sidebar is next seen.
    pub(crate) fn find_is_covered(&mut self, cx: &mut Context<Self>) {
        if self.find.as_ref().is_some_and(|find| find.is_left) {
            self.find = None;
            cx.notify();
        }
    }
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
