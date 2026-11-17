//! Browser: web pages in tabs, each one page of the app's browser engine, with an address bar that
//! opens an address or searches Google, bookmarks, find, zoom, back, forward, reload and stop.
//! The tabs, the bookmarks and the pages visited sync between your devices, sealed (`sync.rs`).
mod address;
mod find;
mod marks;
mod suggest;
mod sync;
#[cfg(test)]
mod tests;

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::wire::TextChange;
use view::wire::keyboard::{Key, Named};
use view::{Div, Rems, Stateful};

pub use address::{Address, classify, search, shown, site};
use marks::{Marks, ZoomStep};
use std::sync::Arc;

const KEPT: &str = "tabs";

const RECENT: usize = 50;

const MARKS: &str = "marks";

const PAGE_TOOLS: u32 = 30;

/// The browser: its tabs, the one shown, and the pages visited on this device, newest first.
#[derive(Default, Serialize, Deserialize)]
pub struct Browser {
    tabs: Vec<Tab>,
    at: usize,
    recent: Vec<Visit>,
    next: u64,
    address: TextField,
    editing: bool,
    typed: bool,
    listing: bool,
    kept_read: bool,
    #[serde(default)]
    marks: Marks,
    #[serde(default)]
    marks_read: bool,
    #[serde(default)]
    closed: Vec<Visit>,
    #[serde(default)]
    suggested: Option<usize>,
    #[serde(default)]
    finding: bool,
    #[serde(default)]
    find: TextField,
    #[serde(default)]
    host_level: u32,
    #[serde(skip)]
    reading: Option<Task<()>>,
    #[serde(skip)]
    reading_marks: Option<Task<()>>,
    #[serde(skip)]
    focus: Option<FocusHandle>,
    #[serde(skip)]
    me: Option<u64>,
    #[serde(skip)]
    synced: Vec<sync::Shared>,
    #[serde(skip)]
    sync_said: Option<&'static str>,
    #[serde(skip)]
    syncing: Option<Task<()>>,
    #[serde(skip)]
    sync_again: bool,
    #[serde(skip)]
    sync_ready: Option<sync::Ready>,
    #[serde(skip)]
    sync_sent: Option<sync::Shared>,
    #[serde(skip)]
    sync_unlisted: bool,
    #[serde(skip)]
    joining: Option<Task<()>>,
    #[serde(skip)]
    session: view::methods::Session,
}

/// One tab: where its page is, as the page last said, and what it says in the page's place.
#[derive(Default, Serialize, Deserialize)]
struct Tab {
    id: u64,
    url: String,
    title: String,
    loading: bool,
    can_go_back: bool,
    can_go_forward: bool,
    notice: Option<Address>,
    #[serde(default)]
    found: Option<view::wire::Found>,
    #[serde(default)]
    icon: Vec<u8>,
    #[serde(default)]
    zoom: u16,
    #[serde(skip)]
    picture: Option<Arc<view::Image>>,
    #[serde(skip)]
    nav: WebHandle,
}

impl Tab {
    fn blank(&self) -> bool {
        let no_page = self.url.is_empty();
        no_page && self.notice.is_none()
    }

    fn label(&self) -> String {
        match (self.title.is_empty(), self.url.is_empty()) {
            (false, _) => self.title.clone(),
            (true, false) => shown(&self.url, true),
            (true, true) => "New tab".to_owned(),
        }
    }
}

/// A page visited: its address and its title.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
struct Visit {
    url: String,
    title: String,
}

/// What this device keeps between runs: the tabs (an empty address is a new tab), the one shown,
/// and the pages visited, newest first.
#[derive(Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Kept {
    tabs: Vec<Visit>,
    at: u32,
    recent: Vec<Visit>,
}

impl View for Browser {
    const NAME: &'static str = "Browser";
    const ORDER: Option<u32> = Some(8);
    const DESCRIPTION: &'static str = "Web pages in tabs, with Google search, bookmarks, find and zoom. The tabs, bookmarks and pages you visit sync between your devices, sealed so only they read them.";
    const ICON: &'static str = "icons/globe.svg";
    const TINT: Tint = Tint::Teal;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Host,
        Capability::Web,
        Capability::Browse,
        Capability::Store,
        Capability::Program,
        Capability::Op,
        Capability::Link,
        Capability::Key,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        let mut browser = Self::default();
        browser.add_tab(String::new());
        browser
    }

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if !self.kept_read {
            let read = cx.store().get::<Kept>(KEPT);
            self.reading = Some(cx.land(read, |view, kept, cx| {
                view.reading = None;
                match kept {
                    Ok(kept) => {
                        view.kept_read = true;
                        view.restore(kept.unwrap_or_default());
                        view.keep(cx);
                    }
                    Err(refusal) => cx.log_refused("the kept tabs", &refusal),
                }
                cx.notify();
            }));
        }
        if !self.marks_read {
            let read = cx.store().get::<Marks>(MARKS);
            self.reading_marks = Some(cx.land(read, |view, marks, cx| {
                view.reading_marks = None;
                match marks {
                    Ok(marks) => {
                        view.marks_read = true;
                        let marks = marks.unwrap_or_default();
                        view.marks.merge(&marks.bookmarks, marks.stamp);
                        let unzoomed_here: Vec<_> = (marks.zooms.into_iter())
                            .filter(|kept| view.marks.zooms.iter().all(|z| z.site != kept.site))
                            .collect();
                        view.marks.zooms.extend(unzoomed_here);
                        view.keep_marks(cx);
                        view.apply_zooms();
                    }
                    Err(refusal) => cx.log_refused("the bookmarks", &refusal),
                }
                cx.notify();
            }));
        }
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await;
            let _ = this.update(cx, |view: &mut Browser, cx| {
                view.host_level = hosted.map_or(0, |hosted| hosted.level);
                view.apply_zooms();
                cx.notify();
            });
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.signed_in(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.routed(&route, cx),
            Err(refusal) => cx.log_refused("the links opened here", &refusal),
        })
        .detach();
    }
}

impl Browser {
    fn shown(&self) -> Option<&Tab> {
        self.tabs.get(self.at)
    }

    fn add_tab(&mut self, url: String) -> usize {
        self.tabs.push(Tab {
            id: self.next,
            url,
            ..Tab::default()
        });
        self.next += 1;
        self.tabs.len() - 1
    }

    fn select(&mut self, at: usize) {
        if self.finding {
            if let Some(tab) = self.tabs.get_mut(self.at) {
                tab.nav.stop_finding();
                tab.found = None;
            }
            self.finding = false;
        }
        self.suggested = None;
        self.at = at.min(self.tabs.len().saturating_sub(1));
        self.listing = false;
        self.editing = false;
        let url = self.shown().map(|tab| tab.url.clone()).unwrap_or_default();
        self.show_address(&url);
    }

    fn blank_or_new(&mut self) -> usize {
        let shown_is_blank = self.shown().is_some_and(Tab::blank);
        match shown_is_blank {
            true => self.at,
            false => self.add_tab(String::new()),
        }
    }

    fn restore(&mut self, kept: Kept) {
        let opened: Vec<Tab> = std::mem::take(&mut self.tabs)
            .into_iter()
            .filter(|tab| !tab.blank())
            .collect();
        if opened.is_empty() {
            self.next = 0;
        }
        for visit in kept.tabs {
            let at = self.add_tab(visit.url);
            self.tabs[at].title = visit.title;
        }
        let at = match opened.is_empty() {
            true => usize::try_from(kept.at).unwrap_or_default(),
            false => self.tabs.len(),
        };
        self.tabs.extend(opened);
        if self.tabs.is_empty() {
            self.add_tab(String::new());
        }
        for visit in kept.recent {
            let known = self.recent.iter().any(|seen| seen.url == visit.url);
            if !known {
                self.recent.push(visit);
            }
        }
        self.recent.truncate(RECENT);
        self.select(at);
    }

    fn keep(&mut self, cx: &mut Context<Self>) {
        if !self.kept_read {
            return;
        }
        self.sync(cx);
        let tabs = self
            .tabs
            .iter()
            .map(|tab| Visit {
                url: tab.url.clone(),
                title: tab.title.clone(),
            })
            .collect();
        let kept = Kept {
            tabs,
            at: u32::try_from(self.at).unwrap_or_default(),
            recent: self.recent.clone(),
        };
        cx.store().set(KEPT, &kept);
    }

    fn routed(&mut self, route: &str, cx: &mut Context<Self>) {
        let route = route.trim();
        if route.is_empty() {
            return;
        }
        let at = self.blank_or_new();
        match classify(route) {
            Address::Open(url) => self.tabs[at].url = url,
            refused => self.tabs[at].notice = Some(refused),
        }
        self.select(at);
        self.keep(cx);
        cx.notify();
    }

    fn go(&mut self, url: &str, cx: &mut Context<Self>) {
        let at = self.blank_or_new();
        self.tabs[at].url = url.to_owned();
        self.tabs[at].notice = None;
        self.select(at);
        self.keep(cx);
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let chosen = (self.suggested).and_then(|at| self.suggestions().into_iter().nth(at));
        if let Some(suggestion) = chosen {
            return self.take(suggestion, cx);
        }
        let typed = self.address.text().to_owned();
        self.open_typed(&typed, cx);
    }

    fn open_typed(&mut self, typed: &str, cx: &mut Context<Self>) {
        let typed = typed.trim().to_owned();
        if typed.is_empty() {
            return;
        }
        self.editing = false;
        self.suggested = None;
        let Some(tab) = self.tabs.get_mut(self.at) else {
            return;
        };
        match classify(&typed) {
            Address::Open(url) => {
                tab.notice = None;
                match tab.url.is_empty() {
                    true => tab.url = url.clone(),
                    false => tab.nav.load(url.clone()),
                }
                self.show_address(&url);
            }
            refused => tab.notice = Some(refused),
        }
        self.typed = false;
        self.keep(cx);
        cx.notify();
    }

    fn stated(&mut self, id: u64, state: &WebState, cx: &mut Context<Self>) {
        let Some(at) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        let tab = &mut self.tabs[at];
        let moved = !state.url.is_empty() && tab.url != state.url;
        if moved {
            tab.url = state.url.clone();
            tab.notice = None;
        }
        tab.title = state.title.clone();
        tab.loading = state.loading;
        tab.can_go_back = state.can_go_back;
        tab.can_go_forward = state.can_go_forward;
        tab.found = state.found;
        if tab.icon != state.icon {
            tab.icon = state.icon.clone();
            tab.picture = (!tab.icon.is_empty()).then(|| {
                Arc::new(view::Image::from_bytes(
                    view::ImageFormat::Png,
                    tab.icon.clone(),
                ))
            });
        }
        let landed = !state.loading && !state.url.is_empty();
        if landed {
            self.visited(Visit {
                url: state.url.clone(),
                title: state.title.clone(),
            });
        }
        let retype = moved && at == self.at && !self.editing && !self.typed;
        if retype {
            self.show_address(&state.url);
        }
        self.apply_zoom(at);
        self.keep(cx);
        cx.notify();
    }

    fn show_address(&mut self, url: &str) {
        self.address.reset(url);
        self.typed = false;
    }

    fn visited(&mut self, visit: Visit) {
        self.recent.retain(|seen| seen.url != visit.url);
        self.recent.insert(0, visit);
        self.recent.truncate(RECENT);
    }

    fn opened(&mut self, url: &str, cx: &mut Context<Self>) {
        let Address::Open(url) = classify(url) else {
            return;
        };
        let at = self.add_tab(url);
        self.select(at);
        self.keep(cx);
        cx.notify();
    }

    fn pick(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(at) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        self.select(at);
        self.keep(cx);
        cx.notify();
    }

    fn pick_at(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(id) = self.tabs.get(index).map(|tab| tab.id) else {
            return;
        };
        self.pick(id, cx);
    }

    fn close(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(at) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        let tab = self.tabs.remove(at);
        if !tab.url.is_empty() {
            self.closed.push(Visit {
                url: tab.url,
                title: tab.title,
            });
        }
        if self.tabs.is_empty() {
            self.add_tab(String::new());
        }
        let shown = match at < self.at {
            true => self.at - 1,
            false => self.at,
        };
        self.select(shown);
        self.keep(cx);
        cx.notify();
    }

    fn reopen(&mut self, cx: &mut Context<Self>) {
        let Some(visit) = self.closed.pop() else {
            return;
        };
        let at = self.add_tab(visit.url);
        self.tabs[at].title = visit.title;
        self.select(at);
        self.keep(cx);
        cx.notify();
    }

    fn keep_marks(&mut self, cx: &mut Context<Self>) {
        if self.marks_read {
            cx.store().set(MARKS, &self.marks);
            self.sync(cx);
        }
    }

    fn signed_in(&mut self, session: view::methods::Session, cx: &mut Context<Self>) {
        let account = session.account;
        self.session = session;
        if account == self.me {
            return;
        }
        self.me = account;
        self.synced.clear();
        self.sync_said = None;
        self.sync_unlisted = false;
        self.sync_ready = None;
        self.sync_sent = None;
        self.sync(cx);
    }

    fn shared(&self) -> sync::Shared {
        let tabs = (self.tabs.iter())
            .filter(|tab| !tab.url.is_empty())
            .map(|tab| Visit {
                url: tab.url.clone(),
                title: tab.title.clone(),
            })
            .collect();
        sync::Shared {
            tabs,
            recent: self.recent.clone(),
            bookmarks: self.marks.bookmarks.clone(),
            stamp: self.marks.stamp,
        }
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let loading = self.tabs.iter().any(|tab| tab.loading);
        let read = self.kept_read & self.marks_read & !loading;
        let Some(me) = self.me.filter(|_| read) else {
            return;
        };
        if self.syncing.is_some() {
            self.sync_again = true;
            return;
        }
        let shared = self.shared();
        if self.sync_sent.as_ref() == Some(&shared) {
            return;
        }
        let run = sync::sync(cx.host(), me, self.sync_ready.clone(), shared.clone());
        self.syncing = Some(cx.land(run, move |view, synced, cx| {
            view.syncing = None;
            let synced = synced.map(|(ready, synced)| {
                view.sync_ready = ready;
                synced
            });
            let landed = matches!(
                synced,
                Ok(sync::Synced::With(_)
                    | sync::Synced::Unlisted
                    | sync::Synced::Waiting
                    | sync::Synced::Refused(_))
            );
            view.sync_sent = landed.then_some(shared);
            view.synced(synced, cx);
            if std::mem::take(&mut view.sync_again) {
                view.sync(cx);
            }
            cx.notify();
        }));
    }

    fn synced(&mut self, synced: Result<sync::Synced, Error>, cx: &mut Context<Self>) {
        match synced {
            Ok(sync::Synced::With(others)) => {
                for other in &others {
                    self.marks.merge(&other.bookmarks, other.stamp);
                }
                cx.store().set(MARKS, &self.marks);
                self.synced = others;
                self.sync_said = None;
                self.sync_unlisted = false;
            }
            Ok(sync::Synced::Unlisted) => {
                self.sync_said = None;
                self.sync_unlisted = true;
            }
            Ok(sync::Synced::Waiting) => {
                self.sync_said = Some(sync::WAITING);
                self.sync_unlisted = false;
            }
            Ok(sync::Synced::Moved) => self.sync_again = true,
            Ok(sync::Synced::Refused(why)) => {
                self.sync_said = Some(why);
                self.sync_unlisted = false;
            }
            Err(refusal) => cx.log_refused("the sync between your devices", &refusal),
        }
    }

    fn join_sync(&mut self, cx: &mut Context<Self>) {
        let signer = sync::unhex(&self.session.signer).filter(|key| !key.is_empty());
        let (Some(me), Some(signer)) = (self.me, signer) else {
            return;
        };
        if self.joining.is_some() {
            return;
        }
        let network = self.session.chain_id.clone();
        let run = sync::publish(cx.host(), me, signer, network);
        self.joining = Some(cx.land(run, |view, published, cx| {
            view.joining = None;
            match published {
                Ok(()) => {
                    view.sync_unlisted = false;
                    view.sync_sent = None;
                    view.sync(cx);
                }
                Err(refusal) => cx.log_refused("this device's browser entry", &refusal),
            }
            cx.notify();
        }));
    }

    fn toggle_mark(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.shown().filter(|tab| !tab.url.is_empty()) else {
            return;
        };
        let (url, title) = (tab.url.clone(), tab.title.clone());
        self.marks.toggle(&url, &title);
        self.keep_marks(cx);
        cx.notify();
    }

    fn unpin(&mut self, url: &str, cx: &mut Context<Self>) {
        if self.marks.marked(url) {
            self.marks.toggle(url, "");
            self.keep_marks(cx);
        }
        cx.notify();
    }

    fn apply_zoom(&mut self, at: usize) {
        if self.host_level < PAGE_TOOLS {
            return;
        }
        let Some(tab) = self.tabs.get_mut(at).filter(|tab| !tab.url.is_empty()) else {
            return;
        };
        let wanted = self.marks.zoom(&site(&tab.url));
        let asked = match tab.zoom {
            0 => 100,
            asked => asked,
        };
        if wanted != asked {
            tab.nav.zoom(wanted);
            tab.zoom = wanted;
        }
    }

    fn apply_zooms(&mut self) {
        for at in 0..self.tabs.len() {
            self.apply_zoom(at);
        }
    }

    fn zoom_step(&mut self, step: ZoomStep, cx: &mut Context<Self>) {
        let Some(url) = self.shown().map(|tab| tab.url.clone()) else {
            return;
        };
        self.marks.step_zoom(&site(&url), step);
        self.apply_zooms();
        self.keep_marks(cx);
        cx.notify();
    }

    fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.blank_or_new();
        self.select(at);
        window.focus("address");
        self.keep(cx);
        cx.notify();
    }

    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = true;
        window.focus("address");
        cx.notify();
    }

    fn navigate(&mut self, go: fn(&WebHandle), cx: &mut Context<Self>) {
        if let Some(tab) = self.shown() {
            go(&tab.nav);
        }
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        match self.listing {
            true => self.listing = false,
            false => self.navigate(WebHandle::back, cx),
        }
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.tabs.len();
        let at = match forward {
            true => (self.at + 1) % count,
            false => (self.at + count - 1) % count,
        };
        self.pick_at(at, cx);
    }

    fn takes(&self, key: BrowserKey) -> bool {
        let has_page = self.shown().is_some_and(|tab| !tab.url.is_empty());
        let page_tools = has_page && self.host_level >= PAGE_TOOLS;
        match key {
            BrowserKey::CloseTab
            | BrowserKey::PreviousTab
            | BrowserKey::NextTab
            | BrowserKey::SelectTab(_)
            | BrowserKey::LastTab => self.tabs.len() > 1,
            BrowserKey::Reopen => !self.closed.is_empty(),
            BrowserKey::Bookmark => has_page,
            BrowserKey::Find
            | BrowserKey::ZoomIn
            | BrowserKey::ZoomOut
            | BrowserKey::ZoomReset
            | BrowserKey::Print => page_tools,
            _ => true,
        }
    }

    fn consumed_keys(&self) -> Vec<&'static str> {
        (BROWSER_KEYS.iter())
            .filter(|(_, key)| self.takes(*key))
            .map(|(written, _)| *written)
            .collect()
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let pressed = (BROWSER_KEYS.iter())
            .find(|(written, key)| self.takes(*key) && window.is_key(&event.keystroke, written))
            .map(|(_, key)| *key);
        match pressed {
            Some(BrowserKey::Reload) => self.navigate(WebHandle::reload, cx),
            Some(BrowserKey::Back) => self.navigate(WebHandle::back, cx),
            Some(BrowserKey::Forward) => self.navigate(WebHandle::forward, cx),
            Some(BrowserKey::PreviousTab) => self.step(false, cx),
            Some(BrowserKey::NextTab) => self.step(true, cx),
            Some(BrowserKey::NewTab) => self.new_tab(window, cx),
            Some(BrowserKey::SelectTab(at)) => self.pick_at(at, cx),
            Some(BrowserKey::LastTab) => self.pick_at(self.tabs.len().saturating_sub(1), cx),
            Some(BrowserKey::CloseTab) => {
                if let Some(id) = self.shown().map(|tab| tab.id) {
                    self.close(id, cx);
                }
            }
            Some(BrowserKey::Reopen) => self.reopen(cx),
            Some(BrowserKey::Find) => self.open_find(window, cx),
            Some(BrowserKey::ZoomIn) => self.zoom_step(ZoomStep::In, cx),
            Some(BrowserKey::ZoomOut) => self.zoom_step(ZoomStep::Out, cx),
            Some(BrowserKey::ZoomReset) => self.zoom_step(ZoomStep::Reset, cx),
            Some(BrowserKey::Print) => self.navigate(WebHandle::print, cx),
            Some(BrowserKey::Bookmark) => self.toggle_mark(cx),
            None => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BrowserKey {
    Reload,
    Back,
    Forward,
    PreviousTab,
    NextTab,
    NewTab,
    SelectTab(usize),
    LastTab,
    CloseTab,
    Reopen,
    Find,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Print,
    Bookmark,
}

const BROWSER_KEYS: [(&str, BrowserKey); 32] = [
    ("secondary-r", BrowserKey::Reload),
    ("secondary-[", BrowserKey::Back),
    ("secondary-]", BrowserKey::Forward),
    ("secondary-shift-[", BrowserKey::PreviousTab),
    ("secondary-shift-{", BrowserKey::PreviousTab),
    ("secondary-shift-]", BrowserKey::NextTab),
    ("secondary-shift-}", BrowserKey::NextTab),
    ("secondary-{", BrowserKey::PreviousTab),
    ("secondary-}", BrowserKey::NextTab),
    ("ctrl-tab", BrowserKey::NextTab),
    ("ctrl-shift-tab", BrowserKey::PreviousTab),
    ("secondary-t", BrowserKey::NewTab),
    ("secondary-1", BrowserKey::SelectTab(0)),
    ("secondary-2", BrowserKey::SelectTab(1)),
    ("secondary-3", BrowserKey::SelectTab(2)),
    ("secondary-4", BrowserKey::SelectTab(3)),
    ("secondary-5", BrowserKey::SelectTab(4)),
    ("secondary-6", BrowserKey::SelectTab(5)),
    ("secondary-7", BrowserKey::SelectTab(6)),
    ("secondary-8", BrowserKey::SelectTab(7)),
    ("secondary-9", BrowserKey::LastTab),
    ("secondary-w", BrowserKey::CloseTab),
    ("secondary-shift-t", BrowserKey::Reopen),
    ("secondary-f", BrowserKey::Find),
    ("secondary-=", BrowserKey::ZoomIn),
    ("secondary-+", BrowserKey::ZoomIn),
    ("secondary-shift-=", BrowserKey::ZoomIn),
    ("secondary-shift-+", BrowserKey::ZoomIn),
    ("secondary--", BrowserKey::ZoomOut),
    ("secondary-0", BrowserKey::ZoomReset),
    ("secondary-p", BrowserKey::Print),
    ("secondary-d", BrowserKey::Bookmark),
];

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        let pages = self.pages(cx);
        let body = self.body(pages, &ladder, &theme, cx);
        let focus = self.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        let keys = cx.listener(|view: &mut Browser, event: &KeyDownEvent, window, cx| {
            view.key(event, window, cx)
        });
        let root = div()
            .id("browser")
            .role(view::Role::Group)
            .aria_label("Browser")
            .track_focus(&focus)
            .on_key_down(keys)
            .consumes_keys(self.consumed_keys())
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body);
        let find = self.finding.then(|| self.find_bar(&ladder, &theme, cx));
        if !ladder.touch {
            let tab_bar = self.tab_bar(&ladder, &theme, cx);
            let bar = self.bar(&ladder, &theme, cx);
            return root.child(tab_bar).child(bar).children(find).child(body);
        }
        let goes_back = self.listing || self.shown().is_some_and(|tab| tab.can_go_back);
        let back = cx.listener(|view: &mut Browser, _: &BackEvent, _, cx| view.back(cx));
        let root = root.when(goes_back, |root| root.on_back(back));
        match self.listing {
            true => root
                .child(self.tab_list(&ladder, &theme, cx))
                .child(body.hidden()),
            false => root
                .child(self.header(&ladder, &theme, cx))
                .children(find)
                .child(body)
                .child(self.toolbar(&ladder, &theme, cx)),
        }
    }
}

impl Browser {
    fn pages(&self, cx: &mut Context<Self>) -> Div {
        let covered = self.shown().is_some_and(|tab| tab.notice.is_some()) || self.suggesting();
        let pieces: Vec<Div> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| !tab.url.is_empty())
            .map(|(index, tab)| {
                let id = tab.id;
                let hidden = index != self.at || covered;
                let state = cx.listener(move |view: &mut Browser, state: &WebState, _, cx| {
                    view.stated(id, state, cx)
                });
                let open =
                    cx.listener(|view: &mut Browser, url: &String, _, cx| view.opened(url, cx));
                let page = web(SharedString::from(format!("page-{id}")), tab.url.clone())
                    .track(&tab.nav)
                    .on_state(state)
                    .on_open(open)
                    .size_full();
                div()
                    .absolute()
                    .inset_0()
                    .when(hidden, |piece| piece.hidden())
                    .child(page)
            })
            .collect();
        div().size_full().relative().children(pieces)
    }

    fn body(&self, pages: Div, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(pages)
            .children(self.cover(ladder, theme, cx))
    }

    fn cover(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let tab = self.shown()?;
        let content = match &tab.notice {
            _ if self.suggesting() => self.suggestion_list(ladder, theme, cx).into_any_element(),
            Some(_) => design::empty_state(
                "refused",
                "link-2-off",
                "Can't open this address",
                "It names a user or a password, or a scheme no page opens here.",
                ladder,
                theme,
            )
            .into_any_element(),
            None if tab.url.is_empty() => div()
                .children(self.pinned_list(ladder, theme, cx))
                .children(self.elsewhere_list(ladder, theme, cx))
                .child(self.recent_list(ladder, theme, cx))
                .into_any_element(),
            None => return None,
        };
        let cover = div()
            .id("cover")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .bg(theme.background)
            .child(content);
        Some(cover)
    }

    fn recent_list(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let head = design::section_head("recent", "Recent · on this device", ladder, theme);
        if self.recent.is_empty() {
            let empty = design::empty_state(
                "no-recent",
                "clock",
                "Nothing visited yet",
                "Type an address, or words to search Google.",
                ladder,
                theme,
            );
            return div().child(head).child(empty);
        }
        let rows: Vec<Stateful<Div>> = self
            .recent
            .iter()
            .enumerate()
            .map(|(index, visit)| {
                let url = visit.url.clone();
                let go =
                    cx.listener(move |view: &mut Browser, _: &ClickEvent, _, cx| view.go(&url, cx));
                let title = match visit.title.is_empty() {
                    true => visit.url.clone(),
                    false => visit.title.clone(),
                };
                let words = design::row_words(design::row_title(title.clone(), ladder, theme))
                    .child(design::row_caption(visit.url.clone(), ladder, theme));
                design::row(SharedString::from(format!("recent-{index}")), ladder, theme)
                    .min_h(ladder.row_tall)
                    .role(Role::Button)
                    .aria_label(title)
                    .focusable()
                    .cursor_pointer()
                    .on_click(go)
                    .child(design::lead(
                        design::icon("clock", ladder.icon_row).text_color(theme.muted),
                    ))
                    .child(words)
            })
            .collect();
        div().child(head).children(rows)
    }

    fn pinned_list(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let rows: Vec<Div> = (self.marks.pinned())
            .map(|bookmark| {
                let url = bookmark.url.clone();
                let title = match bookmark.title.is_empty() {
                    true => url.clone(),
                    false => bookmark.title.clone(),
                };
                let go = cx.listener({
                    let url = url.clone();
                    move |view: &mut Browser, _: &ClickEvent, _, cx| view.go(&url, cx)
                });
                let unpin = cx.listener({
                    let url = url.clone();
                    move |view: &mut Browser, _: &ClickEvent, _, cx| view.unpin(&url, cx)
                });
                let unpin = design::icon_button(
                    SharedString::from(format!("unpin-{url}")),
                    design::icon("x", ladder.icon_row),
                    "Remove bookmark",
                    ladder,
                    theme,
                    unpin,
                );
                let words = design::row_words(design::row_title(title.clone(), ladder, theme))
                    .child(design::row_caption(url.clone(), ladder, theme));
                let row = design::row(SharedString::from(format!("pinned-{url}")), ladder, theme)
                    .flex_1()
                    .min_w_0()
                    .min_h(ladder.row_tall)
                    .role(Role::Button)
                    .aria_label(title)
                    .focusable()
                    .cursor_pointer()
                    .on_click(go)
                    .child(design::lead(
                        design::icon("star", ladder.icon_row).text_color(theme.muted),
                    ))
                    .child(words);
                div().flex().items_center().child(row).child(unpin)
            })
            .collect();
        if rows.is_empty() {
            return None;
        }
        let head = design::section_head("pinned", "Bookmarks", ladder, theme);
        Some(div().child(head).children(rows))
    }

    fn page_marks(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(tab) = self.shown().filter(|tab| !tab.url.is_empty()) else {
            return Vec::new();
        };
        let mut marks = Vec::new();
        let zoom = self.marks.zoom(&site(&tab.url));
        let zoomed = zoom != 100 && self.host_level >= PAGE_TOOLS;
        if zoomed {
            let reset = cx.listener(|view: &mut Browser, _: &ClickEvent, _, cx| {
                view.zoom_step(ZoomStep::Reset, cx)
            });
            let percent = div().text_type(ladder.caption).child(format!("{zoom}%"));
            let reset =
                design::icon_button("zoom-reset", percent, "Reset zoom", ladder, theme, reset);
            marks.push(reset.into_any_element());
        }
        let marked = self.marks.marked(&tab.url);
        let star = design::icon("star", ladder.icon);
        let (star, label) = match marked {
            true => (star.text_color(theme.accent), "Remove bookmark"),
            false => (star, "Bookmark this page"),
        };
        let toggle = cx.listener(|view: &mut Browser, _: &ClickEvent, _, cx| view.toggle_mark(cx));
        let star = design::icon_button("bookmark", star, label, ladder, theme, toggle);
        marks.push(star.into_any_element());
        marks
    }

    fn tab_bar(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let tabs: Vec<Stateful<Div>> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let id = tab.id;
                let chosen = index == self.at;
                let pick =
                    cx.listener(move |view: &mut Browser, _: &ClickEvent, _, cx| view.pick(id, cx));
                let close = cx
                    .listener(move |view: &mut Browser, _: &ClickEvent, _, cx| view.close(id, cx));
                let close = design::icon_button(
                    SharedString::from(format!("close-{id}")),
                    design::icon("x", ladder.icon_row),
                    "Close tab",
                    ladder,
                    theme,
                    close,
                );
                let label = tab.label();
                let tab_id = SharedString::from(format!("tab-{id}"));
                let tab = match tab.picture.clone() {
                    Some(picture) => design::tab(tab_id, "", chosen, ladder, theme, pick)
                        .child(img(picture).size(ladder.icon_row).mr(space::XS).flex_none())
                        .child(label),
                    None => design::tab(tab_id, label, chosen, ladder, theme, pick),
                }
                .flex_none();
                div()
                    .id(SharedString::from(format!("tab-entry-{id}")))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(design::item(tab, Role::Tab, chosen))
                    .child(close)
            })
            .collect();
        let bar = design::composite("tabs", Role::TabList, "Tabs")
            .orientation(design::Orientation::Horizontal)
            .wrap()
            .active(self.at, self.tabs.len())
            .on_move(
                cx.processor(|view: &mut Browser, index: usize, _, cx| view.pick_at(index, cx)),
            )
            .on_press(
                cx.processor(|view: &mut Browser, index: usize, _, cx| view.pick_at(index, cx)),
            )
            .build();
        let new_tab =
            cx.listener(|view: &mut Browser, _: &ClickEvent, window, cx| view.new_tab(window, cx));
        let new_tab = design::icon_button(
            "new-tab",
            design::icon("plus", ladder.icon),
            "New tab",
            ladder,
            theme,
            new_tab,
        );
        design::strip(bar, ladder, theme)
            .children(tabs)
            .child(new_tab)
    }

    fn bar(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let field = self.address_field(ladder, theme, cx);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space::XS)
            .px(space::SM)
            .py(space::XS)
            .border_b_1()
            .border_color(theme.border)
            .children(self.controls(ladder, theme, cx))
            .child(field)
            .children(self.page_marks(ladder, theme, cx))
    }

    fn controls(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> [AnyElement; 3] {
        let tab = self.shown();
        let can_go_back = tab.is_some_and(|tab| tab.can_go_back);
        let can_go_forward = tab.is_some_and(|tab| tab.can_go_forward);
        let has_page = tab.is_some_and(|tab| !tab.url.is_empty());
        let loading = tab.is_some_and(|tab| tab.loading);
        let back = design::icon_button(
            "back",
            design::icon("arrow-left", ladder.icon),
            "Back",
            ladder,
            theme,
            cx.listener(|view: &mut Browser, _: &ClickEvent, _, cx| {
                view.navigate(WebHandle::back, cx)
            }),
        )
        .enabled(can_go_back)
        .into_any_element();
        let forward = design::icon_button(
            "forward",
            design::icon("arrow-right", ladder.icon),
            "Forward",
            ladder,
            theme,
            cx.listener(|view: &mut Browser, _: &ClickEvent, _, cx| {
                view.navigate(WebHandle::forward, cx)
            }),
        )
        .enabled(can_go_forward)
        .into_any_element();
        let reload = match loading {
            true => design::icon_button(
                "stop",
                design::icon("x", ladder.icon),
                "Stop",
                ladder,
                theme,
                cx.listener(|view: &mut Browser, _: &ClickEvent, _, cx| {
                    view.navigate(WebHandle::stop, cx)
                }),
            )
            .into_any_element(),
            false => design::icon_button(
                "reload",
                design::icon("rotate-cw", ladder.icon),
                "Reload",
                ladder,
                theme,
                cx.listener(|view: &mut Browser, _: &ClickEvent, _, cx| {
                    view.navigate(WebHandle::reload, cx)
                }),
            )
            .enabled(has_page)
            .into_any_element(),
        };
        [back, forward, reload]
    }

    fn field(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let shown_url = self.shown().map(|tab| tab.url.as_str()).unwrap_or_default();
        let secure = shown_url.starts_with("https://");
        let not_secure = shown_url.starts_with("http://");
        let input = Input::new("address", &self.address, "Address")
            .placeholder("Address")
            .virtual_keyboard(VirtualKeyboard::Url)
            .input_action(TextInputAction::Go)
            .autocorrect(false)
            .autocapitalize(Autocapitalize::None)
            .suggestions(false)
            .claims(
                [Named::ArrowUp, Named::ArrowDown, Named::Escape].map(|key| view::wire::KeyClaim {
                    key: Key::Named(key),
                    modifiers: Default::default(),
                    command: false,
                }),
            )
            .on_key(
                cx.listener(|view: &mut Browser, event: &KeyDownEvent, window, cx| {
                    match (
                        window.is_key(&event.keystroke, "up"),
                        window.is_key(&event.keystroke, "down"),
                    ) {
                        (true, _) => view.suggest_step(false, cx),
                        (_, true) => view.suggest_step(true, cx),
                        _ => view.unsuggest(cx),
                    }
                }),
            )
            .on_change(
                cx.listener(|view: &mut Browser, change: &TextChange, _, cx| {
                    let typed = change.edit.is_some();
                    if typed {
                        view.typed = true;
                        view.suggested = None;
                        cx.notify();
                    }
                }),
            )
            .on_submit(cx.listener(|view: &mut Browser, _: &(), _, cx| view.submit(cx)));
        design::field(input, ladder, theme)
            .mono()
            .small()
            .when(secure, |field| field.lead("lock"))
            .when(not_secure, |field| field.lead("lock-open"))
    }

    fn address_field(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let not_secure = self
            .shown()
            .is_some_and(|tab| tab.url.starts_with("http://"));
        let field = div()
            .flex_1()
            .min_w_0()
            .child(self.field(ladder, theme, cx));
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(space::SM)
            .when(not_secure, |row| row.child(not_secure_mark(ladder, theme)))
            .child(field)
    }

    fn header(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let typing = self.editing || self.shown().is_none_or(|tab| tab.url.is_empty());
        let address = match typing {
            true => self.address_field(ladder, theme, cx).into_any_element(),
            false => self.chip(ladder, theme, cx).into_any_element(),
        };
        let address_clear_of_the_capsule = div()
            .flex_1()
            .min_w_0()
            .flex()
            .mr(space::BLOCK)
            .child(address);
        div()
            .flex_none()
            .flex()
            .items_center()
            .min_h(ladder.header)
            .px(space::BLOCK)
            .pr(design::CAPSULE_CLEARANCE)
            .border_b_1()
            .border_color(theme.border)
            .child(address_clear_of_the_capsule)
    }

    fn chip(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let url = self.shown().map(|tab| tab.url.clone()).unwrap_or_default();
        let secure = url.starts_with("https://");
        let not_secure = url.starts_with("http://");
        let edit =
            cx.listener(|view: &mut Browser, _: &ClickEvent, window, cx| view.edit(window, cx));
        let host = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(ladder.secondary)
            .child(shown(&url, true));
        let face = div()
            .id("address-box")
            .flex_1()
            .min_w_0()
            .h(design::rem(design::height::touch::SMALL))
            .flex()
            .items_center()
            .gap(space::SM)
            .px(space::LG)
            .border_1()
            .border_color(theme.border_strong)
            .bg(theme.background)
            .when(secure, |face| {
                face.child(design::icon("lock", ladder.icon_row).text_color(theme.muted))
            })
            .when(not_secure, |face| {
                face.child(design::icon("lock-open", ladder.icon_row).text_color(theme.muted))
                    .child(not_secure_mark(ladder, theme))
            })
            .child(host);
        let named = match not_secure {
            true => "Address, not secure",
            false => "Address",
        };
        div()
            .id("address-shown")
            .flex_1()
            .min_w_0()
            .h(ladder.hit)
            .flex()
            .items_center()
            .role(Role::Button)
            .aria_label(named)
            .focusable()
            .cursor_pointer()
            .on_click(edit)
            .child(face)
    }

    fn toolbar(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let count = self.tabs.len();
        let named = match count {
            1 => "1 tab".to_owned(),
            count => format!("{count} tabs"),
        };
        let glyph = div()
            .flex()
            .items_center()
            .gap(space::XXS)
            .child(design::icon("layers", ladder.icon))
            .child(count.to_string());
        let list = cx.listener(|view: &mut Browser, _: &ClickEvent, _, cx| {
            view.listing = true;
            cx.notify();
        });
        let list = design::icon_button("tabs", glyph, named, ladder, theme, list);
        let glyph_inset_in_its_button = Rems((ladder.hit.0 - ladder.icon.0) / 2.);
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px(space::BLOCK - glyph_inset_in_its_button)
            .min_h(ladder.header)
            .border_t_1()
            .border_color(theme.border)
            .children(self.controls(ladder, theme, cx))
            .child(list)
    }

    fn tab_list(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let new_tab =
            cx.listener(|view: &mut Browser, _: &ClickEvent, window, cx| view.new_tab(window, cx));
        let new_tab = design::icon_button(
            "new-tab",
            design::icon("plus", ladder.icon),
            "New tab",
            ladder,
            theme,
            new_tab,
        );
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .min_h(ladder.header)
            .px(space::BLOCK)
            .pr(design::CAPSULE_CLEARANCE)
            .border_b_1()
            .border_color(theme.border)
            .child(div().text_type(ladder.title).child("Tabs"))
            .child(new_tab);
        let rows: Vec<Stateful<Div>> = self
            .tabs
            .iter()
            .map(|tab| {
                let id = tab.id;
                let pick =
                    cx.listener(move |view: &mut Browser, _: &ClickEvent, _, cx| view.pick(id, cx));
                let close = cx
                    .listener(move |view: &mut Browser, _: &ClickEvent, _, cx| view.close(id, cx));
                let close = design::icon_button(
                    SharedString::from(format!("close-{id}")),
                    design::icon("x", ladder.icon),
                    "Close tab",
                    ladder,
                    theme,
                    close,
                );
                let label = tab.label();
                let words = design::row_words(design::row_title(label.clone(), ladder, theme))
                    .when(!tab.url.is_empty(), |words| {
                        words.child(design::row_caption(shown(&tab.url, true), ladder, theme))
                    });
                let open = div()
                    .id(SharedString::from(format!("listed-{id}")))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .role(Role::Button)
                    .aria_label(label)
                    .focusable()
                    .cursor_pointer()
                    .on_click(pick)
                    .child(words);
                let row_id = SharedString::from(format!("listed-row-{id}"));
                design::row(row_id, ladder, theme)
                    .min_h(ladder.row_tall)
                    .child(open)
                    .child(close)
            })
            .collect();
        let listed = div()
            .id("listed")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(rows);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(listed)
    }
}

fn not_secure_mark(ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex_none()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child("Not secure")
}

export_view!(Browser);
