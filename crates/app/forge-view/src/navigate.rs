//! Where the reader is: every event that moves between screens, tabs, files and panels. A move
//! drops what was open on the page (`OnPage`) and re-syncs the reads.
use view::prelude::*;

use crate::Stage;
use crate::editor::Editor;
use crate::markdown::Target;
use crate::select::{BRANCHES, TAGS};
use crate::state::{
    ChangeTab, Dock, Dropdown, Filter, Forge, Marked, Menu, Nav, OnPage, Overlay, Page, RepoTab,
    Sheet, Talk, change_key,
};
use crate::turned::Turned;
use crate::ui::code::folder_of;
use crate::words;
use forge_contract::{Query, RefInfo, Reply};

type Lines = (usize, usize);

impl Forge {
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.stepped = true;
        self.notice.clear();
        self.on_page = OnPage::default();
        self.turned.end();
        self.nav.gone = None;
        self.close_policy_sheet(cx);
        cx.notify();
        self.sync(cx);
    }

    /// Lets go of what the page the reader left had asked for as it was drawn.
    pub(crate) fn settle_page(&mut self, cx: &mut Context<Self>) {
        let page = self.nav.page();
        if self.stands != page {
            self.left = std::mem::replace(&mut self.stands, page);
            self.leave_links(cx);
            self.code_sources.leave();
            for editor in self.editors.values() {
                editor.update(cx, Editor::lay_down);
            }
        }
        let is_out_of_sight = self.code_sources.has_left() && self.is_page_read();
        if is_out_of_sight {
            self.code_sources.close_left(cx);
        }
    }

    pub(crate) fn open_repos(&mut self, cx: &mut Context<Self>) {
        self.nav = Default::default();
        self.moved(cx);
    }

    pub(crate) fn overlay(&self) -> Option<Overlay> {
        if self.policy_sheet_open() {
            return Some(Overlay::Policy);
        }
        if let Some(menu) = self.menu() {
            return Some(Overlay::Menu(menu));
        }
        if let Some(sheet) = self.on_page.sheet {
            return Some(Overlay::Sheet(sheet));
        }
        if self.repo_form().is_some() {
            return Some(Overlay::NewRepository);
        }
        let finishing = self.review().is_some_and(|review| review.finishing);
        finishing.then_some(Overlay::FinishReview)
    }

    pub(crate) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.overlay() {
            Some(Overlay::Menu(menu)) => return self.close_dropdown(menu, window, cx),
            Some(Overlay::Sheet(_)) => return self.close_sheet(cx),
            Some(Overlay::NewRepository) => return self.cancel_repo(cx),
            Some(Overlay::FinishReview) => return self.finishing(false, cx),
            Some(Overlay::Policy) => return self.close_policy_sheet(cx),
            None => {}
        }
        if self.change_form().is_some() {
            return self.cancel_change(cx);
        }
        self.visits.replaces();
        match self.nav.pages().last().copied().unwrap_or(Page::Repos) {
            Page::Repos => {}
            Page::Repo => self.open_repos(cx),
            Page::Change => self.open_change(None, cx),
            Page::File => self.single_file(None, cx),
            Page::Commit => self.open_commit(None, cx),
            Page::Folder => {
                let up = self.nav.folder.as_deref().and_then(|path| {
                    let at = path.iter().rposition(|byte| *byte == b'/')?;
                    Some(path[..at].to_vec())
                });
                self.open_folder(up, cx);
            }
            Page::Blob | Page::Missing => self.nav_close_blob(cx),
            Page::Landing => {
                self.nav.close_file();
                self.nav.linked = None;
                self.moved(cx);
            }
        }
    }

    pub(crate) fn show_page_under(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.back(window, cx);
    }

    pub(crate) fn page_under(&self) -> String {
        let pages = self.nav.pages();
        let change = self.nav.change.map(|n| format!("#{n}"));
        match (pages.iter().rev().nth(1), change) {
            (Some(Page::Change), Some(change)) => change,
            (Some(Page::Folder), _) => say!(folder).to_owned(),
            (Some(Page::Repo), _) => self.repo_name(),
            _ => say!(repositories).to_owned(),
        }
    }

    pub(crate) fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.visits.pops(self.nav.depth()) {
            true => self.back(window, cx),
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn place(&self) -> Vec<u8> {
        match self.nav.repo {
            None => Vec::new(),
            Some(_) => serde_json::to_vec(&self.nav.place()).unwrap_or_default(),
        }
    }

    pub(crate) fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        self.visits.returned();
        let Ok(nav) = serde_json::from_slice::<Nav>(&place) else {
            return self.open_route(&String::from_utf8(place).unwrap_or_default(), cx);
        };
        let gone = nav.gone.clone();
        let is_back = nav.depth() < self.nav.depth();
        self.nav = nav;
        self.layout.dock_open = false;
        self.closing = None;
        self.moved(cx);
        self.nav.gone = gone;
        if is_back {
            self.turns(Turned::Back, cx);
        }
    }

    pub(crate) fn open_sheet(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        self.on_page.sheet = Some(sheet);
        cx.notify();
    }

    pub(crate) fn close_sheet(&mut self, cx: &mut Context<Self>) {
        self.on_page.sheet = None;
        self.closing = None;
        cx.notify();
    }

    pub(crate) fn stands_in(&self, route: &str) -> bool {
        let names_an_item = !route.is_empty() && item_of(route) == route;
        names_an_item && self.nav.linked.is_none() && item_of(&self.shown_route()) == route
    }

    pub(crate) fn open_route(&mut self, route: &str, cx: &mut Context<Self>) {
        if let Some((name, n)) = change_of(route) {
            self.open_repo(name, cx);
            self.open_change(Some(n), cx);
            return;
        }
        let segments: Vec<String> = route.split('/').map(str::to_owned).collect();
        let checked = forge_contract::check_link(&segments).map(|check| (check.repo, check.commit));
        if let Some((repo, commit)) = checked.or_else(|| forge_contract::commit_link(&segments)) {
            self.open_repo(repo, cx);
            self.open_tab(RepoTab::Commits, cx);
            return self.open_commit(Some(commit), cx);
        }
        let Some((name, rest)) = forge_contract::repo_in(&segments) else {
            self.open_repos(cx);
            if !route.is_empty() {
                self.on_page.lost_link = design::nothing_opened(route);
            }
            return;
        };
        match rest {
            [] => self.open_repo(name, cx),
            [kind, first, rest @ ..] if matches!(kind.as_str(), "blob" | "tree") => {
                self.open_repo(name, cx);
                self.nav.tab = RepoTab::Code;
                let segments = std::iter::once(first).chain(rest);
                self.nav.linked = Some(segments.cloned().collect());
                cx.notify();
                self.sync(cx);
            }
            path => {
                self.open_repo(name, cx);
                self.open_path(path.join("/").into_bytes(), None, cx);
            }
        }
    }

    pub(crate) fn linked_segments(&self) -> Option<(Vec<String>, Option<Lines>)> {
        let mut segments = self.nav.linked.clone()?;
        let lines = segments
            .last()
            .and_then(|last| forge_contract::line_range(last))
            .map(|(first, last)| (first as usize, last as usize));
        if lines.is_some() {
            segments.pop();
        }
        Some((segments, lines))
    }

    fn refs_named(&self, segments: &[String]) -> Query {
        Query::RefsNamed {
            repo: self.repo_name(),
            names: (1..=segments.len())
                .flat_map(|at| names_of(&segments[..at]))
                .collect(),
        }
    }

    pub(crate) fn linked_refs_query(&self) -> Option<Query> {
        let (segments, _) = self.linked_segments()?;
        Some(self.refs_named(&segments))
    }

    /// The refs whose names go on from the browsed one's, any of which a link that names it may be
    /// read as; none while no link of it names it.
    pub(crate) fn refs_past_browsed(&self) -> Vec<Query> {
        let rev = self.head_name();
        let label = rev.strip_prefix(BRANCHES).or(rev.strip_prefix(TAGS));
        let Some(label) = label.filter(|_| self.links_name_browsed()) else {
            return Vec::new();
        };
        [BRANCHES, TAGS]
            .map(|kind| self.refs_under(&[kind, label, b"/"].concat()))
            .to_vec()
    }

    fn links_name_browsed(&self) -> bool {
        if self.head_name() != self.default_head() {
            return true;
        }
        let root = self.tree_query(Vec::new());
        match root.and_then(|query| self.ready(&query)) {
            Some(Reply::Tree { page, .. }) => page.items.iter().any(|entry| {
                let name = words::path_text(&entry.name);
                bare_path_reads_otherwise(std::slice::from_ref(&name))
                    || bare_path_reads_otherwise(&[name, String::new()])
            }),
            _ => false,
        }
    }

    pub(crate) fn land_link(&mut self, cx: &mut Context<Self>) {
        let Some((segments, lines)) = self.linked_segments() else {
            return;
        };
        let refs = match self.stage(&self.refs_named(&segments)) {
            Stage::Loading => return,
            Stage::Failed(refusal) => Err(design::sentence(refusal)),
            Stage::Ready(Reply::RefsNamed(refs)) => Ok(refs.clone()),
            Stage::Ready(_) => return,
        };
        let hash = match self.stage(&self.repo_query()) {
            Stage::Loading => return,
            Stage::Failed(refusal) => Err(design::sentence(refusal)),
            Stage::Ready(Reply::Repo { repo, .. }) => Ok(repo.repo.hash),
            Stage::Ready(_) => return,
        };
        let (refs, hash) = match (refs, hash) {
            (Ok(refs), Ok(hash)) => (refs, hash),
            (Err(_), _) | (_, Err(_)) if self.touch => return,
            (Err(said), _) | (_, Err(said)) => {
                self.leaves_the_link();
                self.on_page.lost_link = said;
                cx.notify();
                return;
            }
        };
        if let Some((rev, path)) = linked(&segments, &refs, oid_hex(hash)) {
            self.leaves_the_link();
            self.nav.rev = Some(rev);
            return self.land_path(path, lines, cx);
        }
        let root = self.tree_query(Vec::new());
        let mut reads = self.head_query().into_iter().chain(root.clone());
        if reads.any(|query| matches!(self.stage(&query), Stage::Loading)) {
            return;
        }
        let names: Vec<Vec<u8>> = match root.and_then(|root| self.ready(&root)) {
            Some(Reply::Tree { page, .. }) => {
                page.items.iter().map(|entry| entry.name.clone()).collect()
            }
            _ => Vec::new(),
        };
        let at = (1..segments.len())
            .find(|at| names.iter().any(|name| name == segments[*at].as_bytes()))
            .unwrap_or(1)
            .min(segments.len());
        self.leaves_the_link();
        self.open_tab(RepoTab::Code, cx);
        self.nav.gone = Some((segments[..at].join("/"), segments[at..].join("/")));
        cx.notify();
    }

    fn leaves_the_link(&mut self) {
        self.nav.linked = None;
        self.visits.replaces();
    }

    pub(crate) fn open_gone(&mut self, cx: &mut Context<Self>) {
        let Some((_, path)) = self.nav.gone.take() else {
            return;
        };
        self.nav.rev = None;
        self.land_path(path, None, cx);
    }

    pub(crate) fn blob_route(&self, path: &str) -> Vec<String> {
        self.browsed().route("blob", parts(path.as_bytes()))
    }

    pub(crate) fn browsed(&self) -> Browsed {
        let rev = self.head_name();
        let over = branch_over(&rev);
        let held = match self.head_query().and_then(|query| self.ready(&query)) {
            Some(Reply::RefsNamed(refs)) => refs.as_slice(),
            _ => &[],
        };
        let over = held.iter().filter(|info| Some(&info.name) == over.as_ref());
        let past = self.refs_past_browsed();
        let past = past.iter().filter_map(|query| self.refs.get(query));
        let read_first = over.chain(past.flat_map(|list| list.rows()));
        self.browsing(&rev, self.head_oid(), read_first.cloned().collect())
    }

    /// Where the tree stands at a listed ref. The list holds every branch before its first tag.
    pub(crate) fn ref_link(&self, info: &RefInfo, listed: &[RefInfo]) -> Option<String> {
        let over = branch_over(&info.name)
            .and_then(|over| listed.binary_search_by(|held| held.name.cmp(&over)).ok())
            .map(|at| listed[at].clone());
        let commit = Some(info.target.clone());
        self.browsing(&info.name, commit, over.into_iter().collect())
            .link("tree", &[])
    }

    fn browsing(&self, rev: &[u8], commit: Option<String>, read_first: Vec<RefInfo>) -> Browsed {
        Browsed {
            chain: self.session.chain_id.clone(),
            program: self.program().to_owned(),
            repo: self.repo_name(),
            is_default: rev == self.default_head(),
            label: words::ref_label(rev),
            commit,
            read_first,
        }
    }

    pub(crate) fn shown_route(&self) -> String {
        let Some(repo) = &self.nav.repo else {
            return String::new();
        };
        let path: Vec<String> = match self.nav.change {
            Some(n) => forge_contract::change_path(repo, n),
            None => std::iter::once(repo.clone())
                .chain(self.code_route())
                .collect(),
        };
        path.join("/")
    }

    fn code_route(&self) -> Vec<String> {
        self.code_path()
            .map_or_else(Vec::new, |(kind, path)| self.browsed().route(kind, path))
    }

    fn code_path(&self) -> Option<(&'static str, Vec<String>)> {
        let off_default = self.head_name() != self.default_head();
        if self.nav.tab == RepoTab::Readme && off_default {
            return Some(match self.readme() {
                Some((name, _)) => ("blob", parts(&name)),
                None => ("tree", Vec::new()),
            });
        }
        if self.nav.tab != RepoTab::Code {
            return None;
        }
        if let Some((path, _)) = &self.nav.blob {
            return Some(("blob", parts(path)));
        }
        let folder = self.nav.folder.as_deref().unwrap_or_default();
        Some(("tree", parts(folder)))
    }

    fn land_path(&mut self, path: String, lines: Option<Lines>, cx: &mut Context<Self>) {
        match path.is_empty() {
            true => self.open_tab(RepoTab::Code, cx),
            false => self.open_path(path.into_bytes(), lines, cx),
        }
    }

    pub(crate) fn open_repo(&mut self, name: String, cx: &mut Context<Self>) {
        self.nav = Default::default();
        self.nav.repo = Some(name);
        self.moved(cx);
    }

    pub(crate) fn open_tab(&mut self, tab: RepoTab, cx: &mut Context<Self>) {
        let kept = std::mem::take(&mut self.nav);
        self.nav.repo = kept.repo;
        self.nav.rev = kept.rev;
        self.nav.expanded = kept.expanded;
        self.nav.cursor = kept.cursor;
        self.nav.blob = kept.blob;
        self.nav.folder = kept.folder;
        self.nav.goto = kept.goto;
        self.nav.marked = kept.marked;
        self.nav.tab = tab;
        if self.touch && tab != RepoTab::Code {
            self.nav.folder = None;
            self.nav.close_file();
        }
        if tab == RepoTab::Settings {
            *self.settings_form_mut() = Default::default();
        }
        self.moved(cx);
    }

    pub(crate) fn seat_menu(&mut self) {
        let unseated = self.dropdown().filter(|open| open.cursor.is_none());
        let Some(menu) = unseated.map(|open| open.menu) else {
            return;
        };
        let read = self.menu_query().and_then(|query| self.refs.get(&query));
        if read.is_none_or(|list| list.is_loading()) {
            return;
        }
        let picked = self.menu_picked(menu);
        let index = self.menu_list(menu).iter().position(|name| *name == picked);
        self.menu_mark(index.unwrap_or(0), ScrollStrategy::Center);
    }

    fn menu_mark(&mut self, index: usize, at: ScrollStrategy) {
        if let Some(open) = &mut self.on_page.dropdown {
            open.cursor = Some(index);
            open.scroll.scroll_to_item(index, at);
        }
    }

    pub(crate) fn menu_of(&mut self, tags: bool, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.on_page.dropdown {
            open.tags = tags;
        }
        self.sync(cx);
        self.menu_step(0, cx);
    }

    pub(crate) fn list_refs(&mut self, tags: bool, cx: &mut Context<Self>) {
        self.refs_tags = tags;
        self.sync(cx);
        cx.notify();
    }

    pub(crate) fn open_dropdown(
        &mut self,
        menu: Menu,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pressed = event.position();
        let pressed = (pressed.x.into(), pressed.y.into());
        let picked = self.menu_picked(menu);
        self.on_page.dropdown = Some(Dropdown {
            menu,
            at: self.hangs_at.get(menu.key()).copied().unwrap_or(pressed),
            tags: self.menu_offers_tags(menu) && picked.starts_with(b"refs/tags/"),
            ..Dropdown::default()
        });
        self.sync(cx);
        cx.notify();
        if !self.touch {
            window.focus(crate::id(format!("{}-filter", menu.key())));
        }
    }

    pub(crate) fn menu_at(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.on_page.dropdown {
            open.cursor = Some(index);
        }
        cx.notify();
    }

    pub(crate) fn menu_step(&mut self, index: usize, cx: &mut Context<Self>) {
        self.menu_mark(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(crate) fn menu_pick(
        &mut self,
        menu: Menu,
        name: Vec<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match menu {
            Menu::Ref => self.pick_ref(name, cx),
            Menu::Head if self.touch => self.configure_with(|settings| settings.head = name, cx),
            Menu::Head => self.change_settings(|settings| settings.head = name, cx),
            Menu::Source | Menu::Target => {
                if let Some(form) = self.change_form_mut() {
                    match menu {
                        Menu::Source => form.from = name,
                        _ => form.into = name,
                    }
                }
                self.sync(cx);
            }
        }
        self.close_dropdown(menu, window, cx);
    }

    pub(crate) fn close_dropdown(
        &mut self,
        menu: Menu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.on_page.dropdown = None;
        self.sync(cx);
        cx.notify();
        window.focus(crate::id(menu.key().to_owned()));
    }

    pub(crate) fn pick_ref(&mut self, name: Vec<u8>, cx: &mut Context<Self>) {
        self.nav.rev = Some(name);
        self.nav.expanded.clear();
        self.nav.cursor = None;
        self.nav.folder = None;
        self.nav.close_file();
        self.nav.commit = None;
        self.moved(cx);
    }

    pub(crate) fn open_folder(&mut self, path: Option<Vec<u8>>, cx: &mut Context<Self>) {
        self.tree_search.reset("");
        self.nav.folder = path;
        self.nav.close_file();
        self.moved(cx);
    }

    pub(crate) fn open_file(&mut self, path: Vec<u8>, oid: String, cx: &mut Context<Self>) {
        self.wrap = false;
        self.source = false;
        self.nav.cursor = Some(path.clone());
        self.nav.close_file();
        let is_pinned = self.touch;
        self.in_editor(cx, |editor, cx| {
            editor.open_in_tab(&path, &oid, is_pinned);
            cx.notify();
        });
        self.nav.blob = Some((path, oid));
        self.moved(cx);
    }

    pub(crate) fn follow_link(&mut self, dir: &[u8], dest: &str, cx: &mut Context<Self>) {
        match crate::markdown::target(dir, dest) {
            Some(Target::Web(url)) => cx.host().open_link(&url),
            Some(Target::Path(path)) if self.in_a_card => {
                if let Some(link) = self.browsed().link("blob", &path) {
                    cx.host().open_link(&link);
                }
            }
            Some(Target::Path(path)) => {
                self.visits.routed();
                self.open_path(path, None, cx);
            }
            None => {}
        }
    }

    pub(crate) fn open_path(
        &mut self,
        path: Vec<u8>,
        lines: Option<Lines>,
        cx: &mut Context<Self>,
    ) {
        if self.readme().is_some_and(|(name, _)| name == path) {
            return self.open_tab(RepoTab::Readme, cx);
        }
        if self.touch {
            let folder = folder_of(&path);
            self.nav.folder = (!folder.is_empty()).then(|| folder.to_vec());
            self.nav.close_file();
        } else {
            let mut dir = &path[..];
            while let Some(at) = dir.iter().rposition(|b| *b == b'/') {
                dir = &dir[..at];
                self.nav.expanded.insert(dir.to_vec());
            }
        }
        self.nav.marked = lines.map(|(first, last)| Marked {
            path: path.clone(),
            first,
            last,
            reveals: true,
        });
        self.nav.goto = Some(path);
        self.open_tab(RepoTab::Code, cx);
    }

    pub(crate) fn land_goto(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.nav.goto.clone() else {
            return;
        };
        let folder = folder_of(&path);
        let name = path[folder.len()..].strip_prefix(b"/");
        let name = name.unwrap_or(&path);
        let Some(query) = self.tree_query(folder.to_vec()) else {
            return;
        };
        let entry = match self.stage(&query) {
            Stage::Loading => return,
            Stage::Failed(_) => None,
            Stage::Ready(Reply::Tree { page, .. }) => page
                .items
                .iter()
                .find(|entry| entry.name == name)
                .map(|entry| (entry.kind, entry.oid.clone())),
            Stage::Ready(_) => None,
        };
        self.nav.goto = None;
        self.nav.cursor = Some(path.clone());
        match entry {
            Some((forge_contract::EntryKind::Directory, _)) if self.touch => {
                self.nav.folder = Some(path)
            }
            Some((forge_contract::EntryKind::Directory, _)) => {
                self.nav.expanded.insert(path);
            }
            Some((_, oid)) => {
                self.reveal_marked(&path, cx);
                self.nav.blob = Some((path, oid));
            }
            None if self.touch => self.nav.missing = Some(path),
            None => self.on_page.lost_link = words::no_path(&path),
        }
    }

    fn reveal_marked(&mut self, path: &[u8], cx: &mut Context<Self>) {
        let mark = self.nav.marked.as_ref();
        let Some(mark) = mark.filter(|mark| (mark.path == path) & mark.reveals) else {
            return;
        };
        let first = mark.first;
        self.in_editor(cx, |editor, cx| {
            editor.mark(first, ScrollStrategy::Top);
            cx.notify();
        });
    }

    pub(crate) fn marked_lines(&self, path: &[u8]) -> Option<(usize, usize)> {
        let mark = self.nav.marked.as_ref()?;
        (mark.path == path).then_some((mark.first, mark.last))
    }

    pub(crate) fn nav_close_blob(&mut self, cx: &mut Context<Self>) {
        self.nav.close_file();
        self.moved(cx);
    }

    pub(crate) fn open_commit(&mut self, oid: Option<String>, cx: &mut Context<Self>) {
        self.nav.diff_path = None;
        self.nav.commit = oid;
        self.moved(cx);
    }

    pub(crate) fn open_change(&mut self, n: Option<u64>, cx: &mut Context<Self>) {
        self.nav.tab = RepoTab::Changes;
        self.nav.change = n;
        self.nav.change_tab = ChangeTab::default();
        self.nav.diff_path = None;
        self.nav.all_files = false;
        self.nav.dock = None;
        self.layout.dock_open = false;
        self.closing = None;
        self.moved(cx);
    }

    pub(crate) fn open_change_tab(&mut self, tab: ChangeTab, cx: &mut Context<Self>) {
        self.nav.change_tab = tab;
        self.nav.diff_path = None;
        self.nav.all_files = false;
        self.nav.commit = None;
        self.moved(cx);
    }

    pub(crate) fn open_details(&mut self, cx: &mut Context<Self>) {
        self.on_page.change_tab_cursor = None;
        self.on_page.details = true;
        cx.notify();
    }

    pub(crate) fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.moved(cx);
    }

    pub(crate) fn toggle_dock(&mut self, dock: Dock, cx: &mut Context<Self>) {
        self.nav.dock = (self.nav.dock != Some(dock)).then_some(dock);
        self.layout.dock_open = self.nav.dock.is_some();
        cx.notify();
    }

    pub(crate) fn single_file(&mut self, path: Option<Vec<u8>>, cx: &mut Context<Self>) {
        let lists = [crate::ui::change::FILE_LIST_ID, crate::ui::diff::STRIP_ID];
        let cursor = &mut self.on_page.list_cursor;
        if path.is_none() {
            cursor.take_if(|(on, ..)| lists.contains(on));
        }
        if path.is_none() {
            self.nav.all_files = false;
        }
        self.on_page.reveal = path.clone();
        self.land_reveal();
        self.stepped |= self.touch && path.is_some();
        self.nav.diff_path = path;
        cx.notify();
    }

    pub(crate) fn open_all_files(&mut self, cx: &mut Context<Self>) {
        self.nav.diff_path = None;
        self.nav.all_files = true;
        self.stepped |= self.touch;
        cx.notify();
    }

    pub(crate) fn open_file_comment(&mut self, path: Vec<u8>, cx: &mut Context<Self>) {
        self.nav.change_tab = ChangeTab::Files;
        self.nav.diff_path = Some(path.clone());
        self.moved(cx);
        self.on_page.reveal = Some(path);
        self.land_reveal();
        self.turns(Turned::Lines, cx);
    }

    pub(crate) fn land_reveal(&mut self) {
        let Some(path) = self.on_page.reveal.clone() else {
            return;
        };
        if self.nav.change.is_none() || self.nav.change_tab != ChangeTab::Files {
            self.on_page.reveal = None;
            return;
        }
        let Some(query) = self.diff_query() else {
            return;
        };
        let at = match self.stage(&query) {
            Stage::Loading => return,
            Stage::Ready(Reply::Diff { page, .. }) => {
                let at = (page.items.iter())
                    .position(|file| crate::select::path_of(file).as_ref() == Some(&path));
                let is_still_to_come = at.is_none() && page.next.is_some();
                if is_still_to_come {
                    return;
                }
                at
            }
            Stage::Ready(_) | Stage::Failed(_) => None,
        };
        self.on_page.reveal = None;
        if let Some(at) = at {
            self.files_scroll
                .scroll_to_item(at, ScrollStrategy::Nearest);
            self.on_page.list_cursor = Some((crate::ui::change::FILE_LIST_ID, at, 0));
        }
    }

    pub(crate) fn toggle_viewed(&mut self, path: &[u8], cx: &mut Context<Self>) {
        let Some(key) = self.file_key(path) else {
            return;
        };
        if !self.viewed.remove(&key) {
            self.viewed.insert(key);
        }
        cx.notify();
    }

    pub(crate) fn file_key(&self, path: &[u8]) -> Option<String> {
        Some(format!(
            "{}:{}",
            change_key(self.nav().repo.as_deref()?, self.nav().change?),
            String::from_utf8_lossy(path)
        ))
    }
}

fn names_of(label: &[String]) -> [Vec<u8>; 2] {
    let label = label.join("/");
    [BRANCHES, TAGS].map(|kind| [kind, label.as_bytes()].concat())
}

/// The branch of a tag's own name, which a link that names the tag is read as.
pub(crate) fn branch_over(name: &[u8]) -> Option<Vec<u8>> {
    name.strip_prefix(TAGS)
        .map(|label| [BRANCHES, label].concat())
}

fn ref_named(segments: &[String], refs: &[RefInfo]) -> Option<(Vec<u8>, String)> {
    (1..=segments.len()).rev().find_map(|at| {
        names_of(&segments[..at])
            .into_iter()
            .find(|full| refs.iter().any(|info| info.name == *full))
            .map(|full| (full, segments[at..].join("/")))
    })
}

fn linked(segments: &[String], refs: &[RefInfo], hex: usize) -> Option<(Vec<u8>, String)> {
    ref_named(segments, refs).or_else(|| {
        let first = segments.first()?;
        let commit = first.len() == hex
            && first
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        commit.then(|| (first.clone().into_bytes(), segments[1..].join("/")))
    })
}

fn oid_hex(hash: abi::HashKind) -> usize {
    match hash {
        abi::HashKind::Sha1 => 40,
        abi::HashKind::Sha256 => 64,
    }
}

/// A revision as every link to a path of it names it: the default branch by nothing where the bare
/// path is read as itself, any other by its label, and by its commit where the label and the path
/// would be read as one of `read_first`, the refs a reader takes them for before it.
pub(crate) struct Browsed {
    chain: String,
    program: String,
    repo: String,
    is_default: bool,
    label: String,
    commit: Option<String>,
    read_first: Vec<RefInfo>,
}

impl Browsed {
    pub(crate) fn route(&self, kind: &str, path: Vec<String>) -> Vec<String> {
        let is_bare = self.is_default && !bare_path_reads_otherwise(&path);
        if is_bare {
            return path;
        }
        let label = self.label.split('/').map(str::to_owned);
        let labelled: Vec<String> = label.chain(path.iter().cloned()).collect();
        let is_another = ref_named(&labelled, &self.read_first).is_some();
        let named = match self.commit.as_ref().filter(|_| is_another) {
            Some(commit) => std::iter::once(commit.clone()).chain(path).collect(),
            None => labelled,
        };
        std::iter::once(kind.to_owned()).chain(named).collect()
    }

    pub(crate) fn link(&self, kind: &str, path: &[u8]) -> Option<String> {
        let route = self.route(kind, parts(path));
        let mut segments = forge_contract::repo_segments(&self.repo);
        segments.extend(route.iter().map(String::as_str));
        ducklink::mint(&self.chain, &self.program, &segments)
    }
}

fn parts(path: &[u8]) -> Vec<String> {
    if path.is_empty() {
        return Vec::new();
    }
    let path = String::from_utf8_lossy(path);
    path.split('/').map(str::to_owned).collect()
}

fn bare_path_reads_otherwise(path: &[String]) -> bool {
    match path {
        [one] => ducklink::number(one).is_some(),
        [first, _, ..] => first == "blob" || first == "tree",
        [] => false,
    }
}

fn change_of(route: &str) -> Option<(String, u64)> {
    said_on(route).map(|(talk, _)| (talk.repo, talk.n))
}

pub(crate) fn message_of(route: &str) -> Option<(Talk, u64)> {
    let (talk, seq) = said_on(route)?;
    Some((talk, seq?))
}

/// The change a route names, with the message of its conversation where it names one.
fn said_on(route: &str) -> Option<(Talk, Option<u64>)> {
    let segments: Vec<String> = route.split('/').map(str::to_owned).collect();
    let taken = view::wire::manifest::Taken::of_taken(route, forge_contract::CHANGE_KIND);
    let taken = taken.and_then(|taken| {
        let change = forge_contract::change_named(forge_contract::CHANGE_KIND, &taken.id)?;
        Some((change, taken.seq))
    });
    let named = || Some((forge_contract::change_link(&segments)?, None));
    let message = || {
        let (repo, n, seq) = forge_contract::change_message_link(&segments)?;
        Some(((repo, n), Some(seq)))
    };
    let ((repo, n), seq) = taken.or_else(named).or_else(message)?;
    Some((Talk { repo, n }, seq))
}

pub(crate) fn item_of(route: &str) -> String {
    if let Some((repo, n)) = change_of(route) {
        return forge_contract::change_path(&repo, n).join("/");
    }
    let segments: Vec<String> = route.split('/').map(str::to_owned).collect();
    forge_contract::repo_in(&segments).map_or_else(|| route.to_owned(), |(repo, _)| repo)
}

#[cfg(test)]
mod taken_routes {
    #[test]
    fn a_change_conversation_route_opens_the_change() {
        let change = Some(("app".to_owned(), 851));
        assert_eq!(super::change_of("app:851/12"), change);
        assert_eq!(super::change_of("app:851"), change);
        let marked = format!("{}:app:851/12", forge::CHANGE_KIND);
        assert_eq!(super::change_of(&marked), change);
        assert_eq!(super::change_of("app/change/851"), change);
        assert_eq!(super::change_of("app/851"), change);
        assert_eq!(super::change_of("app/change/851/12"), change);
        assert_eq!(super::change_of("app/src/lib.rs"), None);
        let message =
            |route: &str| super::message_of(route).map(|(talk, seq)| (talk.repo, talk.n, seq));
        for route in ["app/change/851/12", "app:851/12", &marked] {
            assert_eq!(message(route), Some(("app".to_owned(), 851, 12)), "{route}");
        }
        assert_eq!(message("app/change/851"), None);
    }

    #[test]
    fn every_route_to_a_change_names_the_path_forge_names_it_by() {
        for route in [
            "app/851",
            "app/change/851",
            "app:851/12",
            "change:app:851/12",
        ] {
            assert_eq!(super::item_of(route), "app/change/851", "{route}");
        }
    }

    #[test]
    fn every_place_in_a_repository_is_a_place_in_that_one_item() {
        for route in [
            "app",
            "app/tree/main",
            "app/blob/main/a.rs",
            "app/src/lib.rs",
        ] {
            assert_eq!(super::item_of(route), "app", "{route}");
        }
        assert_eq!(super::item_of("~7/notes/tree/main"), "~7/notes");
        assert_eq!(super::item_of(""), "");
    }

    #[test]
    fn forge_takes_its_change_conversations() {
        let taken = view::wire::manifest::taken_type(forge::PROGRAM, forge::CHANGE_KIND);
        assert_eq!(<crate::Forge as view::View>::TAKES, [taken.as_str()]);
    }
}
