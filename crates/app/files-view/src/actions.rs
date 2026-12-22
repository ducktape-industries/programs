//! Where the reader goes: a page opened over the one on screen, a page
//! opened straight over the places (a place, a crumb of the path, the
//! History tab, a link opened into Files), and Back, which closes the
//! sheet on screen before it leaves a page. Files' links are here too:
//! the one a row's menu copies ([`link`]) and how one opened is read back
//! ([`Files::open_link`]).
use files_contract::NodeRow;
use view::design::Pages;
use view::prelude::*;

use crate::sealing::At;
use crate::state::{Note, Route, Sheet, name_of, parent_of};
use crate::{Files, queries};

// What a markdown file at `path` hands a pressed link to: its folder's.
pub(crate) fn links(path: &str, cx: &mut Context<Files>) -> markdown::OnLink {
    let dir = path[..path.len() - name_of(path).len()].to_owned();
    std::rc::Rc::new(
        cx.listener(move |view, dest: &String, _, cx| view.follow_link(&dir, dest, cx)),
    )
}

pub(crate) const PAGES: &str = "ducktape-industries/pages";

pub(crate) fn in_pages(chain: &str, path: &str) -> Option<String> {
    let tail: Vec<&str> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    ducklink::mint(chain, PAGES, &tail)
}

pub(crate) fn link(chain: &str, path: &str) -> Option<String> {
    let tail: Vec<&str> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    ducklink::mint(chain, files_contract::PROGRAM, &tail)
}

impl Files {
    pub(crate) fn open(&mut self, route: Route, cx: &mut Context<Self>) {
        match self.listed_link(&route) {
            Some(link) => self.open_through(link, Self::open_route, cx),
            None => self.open_route(route, cx),
        }
    }

    fn listed_link(&self, route: &Route) -> Option<String> {
        let Route::File(path) = route else {
            return None;
        };
        let listed = self
            .folder_at(parent_of(path))?
            .entries
            .iter()
            .find(|entry| entry.path == *path)?;
        matches!(listed.node, NodeRow::Symlink { .. }).then(|| path.clone())
    }

    fn open_route(&mut self, route: Route, cx: &mut Context<Self>) {
        match self.page() {
            Route::File(_) | Route::Snapshot(_) => self.pages.replace(route),
            Route::Places | Route::Folder(_) | Route::History => self.pages.push(route),
        }
        self.moved(cx);
    }

    pub(crate) fn open_from_places(&mut self, route: Route, cx: &mut Context<Self>) {
        self.pages = Pages::root(Route::Places);
        if route != Route::Places {
            self.pages.push(route);
        }
        self.moved(cx);
    }

    pub(crate) fn edit_in_pages(&mut self, path: &str, cx: &mut Context<Self>) {
        if let Some(link) = in_pages(&self.chain, path) {
            cx.host().open_link(&link);
        }
    }

    pub(crate) fn open_link(&mut self, route: &str, cx: &mut Context<Self>) {
        let path = format!("/{route}");
        if let Err(refusal) = files_contract::paths::segments(&path) {
            self.note = Some(Note::Refused(refusal.message));
            cx.notify();
            return;
        }
        self.open_through(path, Self::land_routed, cx);
    }

    fn land_routed(&mut self, route: Route, cx: &mut Context<Self>) {
        self.visits.routed();
        self.open_from_places(route, cx);
    }

    fn land_returned(&mut self, route: Route, cx: &mut Context<Self>) {
        self.visits.returned();
        self.open_from_places(route, cx);
    }

    pub(crate) fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        let path = String::from_utf8(place).unwrap_or_default();
        match path.is_empty() {
            true => self.land_returned(Route::Places, cx),
            false => self.open_through(format!("/{path}"), Self::land_returned, cx),
        }
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.pages.depth()) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    fn open_through(
        &mut self,
        path: String,
        open: fn(&mut Self, Route, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        let clear = self.clear_to(&path);
        let (reader, device) = (self.reader.account, self.device());
        let read = queries::entry(cx.host(), path.clone(), clear, reader, device);
        cx.land(read, move |view, found, cx| match found {
            Ok(found) => {
                let route = match found {
                    At::Entry(entry) => Route::of(&entry),
                    At::Shut(folder) => Route::Folder(folder),
                    At::Nothing => Route::File(path),
                };
                open(view, route, cx);
            }
            Err(refusal) => {
                view.note = Some(Note::Refused(design::sentence(&refusal)));
                cx.notify();
            }
        })
        .detach();
    }

    // A link pressed in a markdown file in `dir`: the web through the host,
    // a path of the network's files opened as a link into Files is.
    pub(crate) fn follow_link(&mut self, dir: &str, dest: &str, cx: &mut Context<Self>) {
        match markdown::links::target(dir.as_bytes(), dest) {
            Some(markdown::links::Target::Web(url)) => cx.host().open_link(&url),
            Some(markdown::links::Target::Path(path)) => {
                self.open_link(&String::from_utf8_lossy(&path), cx)
            }
            None => {}
        }
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if self.sealing.form.is_some() {
            return self.close_seal(cx);
        }
        if self.policy_sheet_open() {
            return self.close_policy_sheet(cx);
        }
        if self.sheet_shown().is_some() {
            self.show_sheet(None, cx);
            cx.notify();
            return;
        }
        if self.pages.pop().is_some() {
            self.visits.replaces();
            self.moved(cx);
        }
    }

    pub(crate) fn open_actions(&mut self, cx: &mut Context<Self>) {
        self.show_sheet(Some(Sheet::Actions), cx);
        cx.notify();
    }

    pub(crate) fn close_sheet(&mut self, cx: &mut Context<Self>) {
        self.show_sheet(None, cx);
        cx.notify();
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.picture_zoom = 1.;
        self.show_sheet(None, cx);
        self.note = None;
        self.read_page(cx);
        cx.notify();
    }

    pub(crate) fn settle_showing(&mut self, cx: &mut Context<Self>) {
        let path = self.page().path();
        let named = path.trim_start_matches('/').to_owned();
        let depth = self.pages.depth();
        self.visits.settle(depth, named.into_bytes(), cx);
        let open = self.page().in_the_open(self).path();
        let showing = open.trim_start_matches('/').to_owned();
        if self.showing.as_ref() != Some(&showing) {
            cx.host().notify::<HostShowing>(showing.clone());
            self.showing = Some(showing);
        }
        if self.titled.as_ref() != Some(&path) {
            cx.host().notify::<view::methods::HostTitle>(path.clone());
            self.titled = Some(path);
        }
    }
}
