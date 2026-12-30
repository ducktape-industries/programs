//! Where the reader goes: a page opened over the one on screen, a page
//! opened straight over the places (a place, a crumb of the path, the
//! History tab, a link opened into Files), and Back, which closes the
//! sheet on screen before it leaves a page. Files' links are here too:
//! the one a row's menu copies ([`link`]) and how one opened is read back
//! ([`Files::open_link`]).
use files_contract::NodeRow;
use view::design::Pages;
use view::prelude::*;

use crate::finding::asked_in;
use crate::queries::Linked;
use crate::sealing::At;
use crate::state::{Left, Note, ROOT, Route, Sheet, name_of, parent_of};
use crate::{Files, queries, words};

// What a markdown file at `path` hands a pressed link to, its folder's, and what each leads to.
pub(crate) fn links(path: &str, chain: &str, cx: &mut Context<Files>) -> markdown::OnLink {
    let dir = path[..path.len() - name_of(path).len()].to_owned();
    let (from, chain) = (dir.clone(), chain.to_owned());
    let press = cx.listener(move |view, dest: &String, _, cx| view.follow_link(&dir, dest, cx));
    markdown::OnLink::new(press).leading(move |dest| {
        match markdown::links::target(from.as_bytes(), dest)? {
            markdown::links::Target::Web(url) => Some(url),
            markdown::links::Target::Path(path) => link(&chain, &String::from_utf8_lossy(&path)),
        }
    })
}

pub(crate) const DONE: &str = "files-note";

pub(crate) fn link(chain: &str, path: &str) -> Option<String> {
    let tail: Vec<&str> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    ducklink::mint(chain, files_contract::PROGRAM, &tail)
}

type Open = fn(&mut Files, Route, &mut Context<Files>);

/// The path on its way to the page it opens, or why it does not: any page opened first ends it.
pub(crate) struct Opening {
    path: String,
    open: Open,
    refused: Option<Error>,
    _read: Task<()>,
}

impl Files {
    pub(crate) fn open(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.in_a_card {
            return self.opens_in_the_app(&route.path(), cx);
        }
        match self.listed_link(&route) {
            Some(link) => self.open_through(link, Self::open_route, cx),
            None => self.open_route(route, cx),
        }
    }

    fn listed_link(&self, route: &Route) -> Option<String> {
        let Route::File(path) = route else {
            return None;
        };
        let folder = self.folder_at(parent_of(path));
        let listed = folder.and_then(|folder| folder.entries.iter().find(|row| row.path == *path));
        let listed = listed.or_else(|| self.hit_at(path))?;
        matches!(listed.node, NodeRow::Symlink { .. }).then(|| path.clone())
    }

    fn open_route(&mut self, route: Route, cx: &mut Context<Self>) {
        let mut pages = self.on_screen().clone();
        match self.page() {
            Route::File(_) | Route::Linked(_) | Route::Snapshot(_) => pages.replace(route),
            Route::Places | Route::Folder(_) | Route::History | Route::Found(_) => {
                pages.push(route)
            }
        }
        self.goes_to(pages, false, cx);
    }

    pub(crate) fn open_from_places(&mut self, route: Route, cx: &mut Context<Self>) {
        let mut pages = Pages::root(Route::Places);
        if route != Route::Places {
            pages.push(route);
        }
        self.goes_to(pages, false, cx);
    }

    pub(crate) fn open_link(&mut self, route: &str, cx: &mut Context<Self>) {
        let path = format!("/{route}");
        match self.shows_the_file(&path) {
            true => self.stands_alone(path, cx),
            false => self.open_path(path, cx),
        }
    }

    fn shows_the_file(&self, path: &str) -> bool {
        let read = self.file_at(path);
        let is_its_page = matches!(self.page(), Route::File(shown) if shown == path);
        is_its_page & read.is_none_or(|read| read.file().is_some())
    }

    fn stands_alone(&mut self, path: String, cx: &mut Context<Self>) {
        self.visits.returned();
        self.open_from_places(Route::File(path), cx);
        self.arrives(cx);
    }

    pub(crate) fn open_path(&mut self, path: String, cx: &mut Context<Self>) {
        self.lead_to(path, Self::land_routed, cx)
    }

    fn lead_to(&mut self, path: String, open: Open, cx: &mut Context<Self>) {
        if let Err(refusal) = files_contract::paths::segments(&path) {
            self.note = Some(Note::Refused(refusal.message));
            cx.notify();
            return;
        }
        self.go_to(path, open, cx);
    }

    fn go_to(&mut self, path: String, open: Open, cx: &mut Context<Self>) {
        let refusal = self.history.as_ref().and_then(|history| history.failed());
        let has_what_stays = match self.page() {
            Route::Places => self.has_the_history() & refusal.is_none(),
            Route::Linked(_) => false,
            Route::Folder(_)
            | Route::File(_)
            | Route::History
            | Route::Snapshot(_)
            | Route::Found(_) => true,
        };
        match has_what_stays {
            true => self.open_through(path, open, cx),
            false => open(self, Route::Linked(path), cx),
        }
    }

    pub(crate) fn read_linked(&mut self, path: String, cx: &mut Context<Self>) {
        let opening = self.opening.as_ref();
        let is_read = opening.is_some_and(|opening| opening.refused.is_none());
        if !is_read {
            self.open_through(path, Self::land_where_it_stands, cx);
        }
    }

    pub(crate) fn unopened(&self) -> Option<&Error> {
        self.opening.as_ref()?.refused.as_ref()
    }

    pub(crate) fn open_folder_of(&mut self, path: &str, cx: &mut Context<Self>) {
        match parent_of(path) {
            ROOT => self.open_from_places(Route::Folder(ROOT.to_owned()), cx),
            folder => self.open_path(folder.to_owned(), cx),
        }
    }

    fn land_routed(&mut self, route: Route, cx: &mut Context<Self>) {
        self.visits.routed();
        self.open_from_places(route, cx);
    }

    fn land_followed(&mut self, route: Route, cx: &mut Context<Self>) {
        match route {
            Route::File(path) if self.is_from_a_list() => {
                self.visits.routed();
                self.goes_to(Route::beside_its_folder(path), false, cx);
            }
            route => self.land_routed(route, cx),
        }
    }

    fn land_where_it_stands(&mut self, route: Route, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.open_from_places(route, cx);
    }

    fn land_returned(&mut self, route: Route, cx: &mut Context<Self>) {
        self.visits.returned();
        self.open_from_places(route, cx);
    }

    pub(crate) fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        let visit = String::from_utf8(place).unwrap_or_default();
        match Route::visited(&visit) {
            Some(pages) => {
                self.visits.returned();
                self.goes_to(pages, false, cx);
            }
            None => self.go_to(format!("/{visit}"), Self::land_returned, cx),
        }
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.pages.depth()) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    /// From a page a link or a return landed on to the one under it, as a visit of its own: Back returns here.
    pub(crate) fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.back(cx);
    }

    fn open_through(&mut self, path: String, open: Open, cx: &mut Context<Self>) {
        let clear = self.clear_to(&path);
        let (reader, device) = (self.reader.account, self.device());
        let read = queries::linked(cx.host(), path.clone(), clear, reader, device);
        let read = cx.land(read, move |view, linked, cx| match linked {
            Ok(Linked {
                path,
                found,
                to_its_links,
            }) => {
                view.opening = None;
                let route = match found {
                    At::Entry(entry) => Route::of(&entry),
                    At::Shut(folder) => Route::Folder(folder),
                    At::Nothing => Route::File(path.clone()),
                };
                open(view, route, cx);
                if to_its_links {
                    view.leads_to_its_links(&path, cx);
                }
            }
            Err(refusal) => view.does_not_open(refusal, cx),
        });
        self.opening = Some(Opening {
            path,
            open,
            refused: None,
            _read: read,
        });
        cx.notify();
    }

    fn does_not_open(&mut self, refusal: Error, cx: &mut Context<Self>) {
        let stands_there = matches!(self.page(), Route::Linked(_));
        match self.opening.as_mut().filter(|_| stands_there) {
            Some(opening) => opening.refused = Some(refusal),
            None => {
                self.opening = None;
                self.note = Some(Note::Refused(design::sentence(&refusal)));
            }
        }
        cx.notify();
    }

    pub(crate) fn open_as_the_reader_now(&mut self, cx: &mut Context<Self>) {
        if let Some(Opening { path, open, .. }) = self.opening.take() {
            self.open_through(path, open, cx);
        }
    }

    pub(crate) fn follow_link(&mut self, dir: &str, dest: &str, cx: &mut Context<Self>) {
        match markdown::links::target(dir.as_bytes(), dest) {
            Some(markdown::links::Target::Web(url)) => cx.host().open_link(&url),
            Some(markdown::links::Target::Path(path)) => {
                let path = String::from_utf8_lossy(&path);
                match self.in_a_card {
                    true => self.opens_in_the_app(&path, cx),
                    false => self.lead_to(format!("/{path}"), Self::land_followed, cx),
                }
            }
            None => {}
        }
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if self.seal_form.is_some() {
            return self.close_seal(cx);
        }
        if self.policy_sheet_open() {
            return self.close_policy_sheet(cx);
        }
        if self.links.is_shown() {
            return shareable_view::close(self, cx);
        }
        if self.sheet_shown().is_some() {
            self.show_sheet(None, cx);
            cx.notify();
            return;
        }
        let mut pages = self.pages.clone();
        if pages.pop().is_some() {
            self.goes_to(pages, true, cx);
        }
    }

    pub(crate) fn open_actions(&mut self, cx: &mut Context<Self>) {
        self.show_sheet(Some(Sheet::Actions), cx);
        cx.notify();
    }

    pub(crate) fn did(&mut self, done: Note, cx: &App) {
        self.answers.give(DONE, cx);
        self.note = Some(done);
    }

    pub(crate) fn dismiss_note(&mut self, cx: &mut Context<Self>) {
        self.note = None;
        cx.notify();
    }

    pub(crate) fn close_sheet(&mut self, cx: &mut Context<Self>) {
        self.show_sheet(None, cx);
        cx.notify();
    }

    pub(crate) fn goes_to(&mut self, pages: Pages<Route>, goes_back: bool, cx: &mut Context<Self>) {
        self.opening = None;
        self.show_sheet(None, cx);
        self.close_policy_sheet(cx);
        let lists_the_newest = |page: &Route| matches!(page, Route::Places | Route::History);
        let listed_them = lists_the_newest(self.pages.top());
        self.leaves_for(pages, goes_back);
        if listed_them & lists_the_newest(self.pages.top()) {
            self.start_the_history_over(cx);
        }
        self.read_page(cx);
        cx.notify();
    }

    fn start_the_history_over(&mut self, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.history {
            history.start_over(cx);
        }
        self.list_scroll.set_offset(Default::default());
    }

    pub(crate) fn show_newer_snapshots(
        &mut self,
        pressed: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(history) = &mut self.history {
            history.show_newer(cx);
        }
        let stands_under_other_rows = *self.page() == Route::Places;
        if !stands_under_other_rows {
            self.list_scroll.set_offset(Default::default());
            self.page_scroll.set_offset(Default::default());
            self.keys_go_to_the_newest(pressed, window);
        }
    }

    pub(crate) fn leaves_for(&mut self, pages: Pages<Route>, goes_back: bool) {
        let stood = std::mem::replace(&mut self.pages, pages);
        let (on_screen, folder, file) = match self.left.take() {
            Some(left) => (left.pages, left.folder, left.file),
            None => (stood, None, None),
        };
        self.left = Some(Left {
            pages: on_screen,
            note: self.note.clone(),
            goes_back,
            folder,
            file,
        });
    }

    pub(crate) fn arrives(&mut self, cx: &mut Context<Self>) {
        let Some(left) = self.left.take() else {
            return;
        };
        if left.goes_back {
            self.visits.replaces();
        }
        let was = left.pages.top();
        self.stands_in_the_folder(&was.path());
        self.picture.starts_over();
        self.deleting = Default::default();
        self.page_scroll.set_offset(Default::default());
        let lists_the_same = match (asked_in(&left.pages), asked_in(&self.pages)) {
            (None, None) => was.lists() == self.page().lists(),
            (stood, asked) => stood == asked,
        };
        if !lists_the_same {
            self.list_scroll.set_offset(Default::default());
        }
        if self.note == left.note {
            self.note = None;
        }
        let is_of_what_was_left = matches!(self.sheet, Some(Sheet::Menu(_) | Sheet::Actions));
        if is_of_what_was_left {
            self.show_sheet(None, cx);
        }
        cx.notify();
    }

    /// Under a pointer the history is the other tab of the first page. Under a finger it is a page
    /// opened from a row of that one.
    pub(crate) fn where_it_stands(&self, cx: &Context<Self>) -> view::Stands {
        let visit = self.page().visit(self.is_from_a_list());
        match self.page() {
            Route::History if !cx.touch() => view::Stands::root().on(visit),
            _ => view::Stands::page(self.pages.depth(), visit),
        }
    }

    pub(crate) fn settle_showing(&mut self, cx: &mut Context<Self>) {
        if self.left.is_some() {
            return;
        }
        self.visits.settle(self.where_it_stands(cx), cx);
        let open = self.page().in_the_open(self).path();
        cx.set_showing(open.trim_start_matches('/'));
        cx.set_title(words::called(&open, self.reader.home().ok().as_deref()));
    }
}
