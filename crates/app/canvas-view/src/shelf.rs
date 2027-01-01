//! The canvases in Files, by folder, name and when each last changed. A computer has a narrow list
//! beside a gallery of first screens. A phone has the list alone.
mod cards;
mod covers;
mod folders;
mod lanes;

use std::cmp::Reverse;
use std::ops::Range;

use futures::future::try_join_all;
use view::design::space;
use view::faces::Wearer;
use view::methods::ChainHeads;
use view::{FontWeight, ListScrollEvent, Reread};

use super::*;
use crate::shelf::cards::{Across, Look};
use crate::shelf::covers::Covers;
use crate::shelf::folders::{Line, Listed, above, all_in, found, level, shown, tree};
use crate::shelf::lanes::{Lanes, Part};

pub use folders::depth;

pub const LIST: &str = "canvas/list-of";

pub const GALLERY: &str = "canvas/gallery";

const FIELD: &str = "canvas/find";

const WIDTH: f32 = 224.;

const fn foremost(by_finger: bool) -> &'static str {
    match by_finger {
        true => LIST,
        false => GALLERY,
    }
}

const RECENT: usize = 6;

const ASKED: usize = 500;

#[derive(Default, Serialize, Deserialize)]
pub struct Shelf {
    #[serde(default)]
    folder: String,
    #[serde(skip)]
    typed: TextField,
    #[serde(skip)]
    canvases: Reread<Vec<Rc<Listed>>>,
    #[serde(skip)]
    list: Lanes,
    #[serde(skip)]
    gallery: Lanes,
    #[serde(skip)]
    laid: Option<Asks>,
    #[serde(skip)]
    has_news: bool,
    #[serde(skip)]
    covers: Covers,
}

#[derive(PartialEq)]
struct Asks {
    folder: String,
    typed: String,
    has_gallery: bool,
}

impl Shelf {
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Has those covers drawn again that are there.
    pub fn draws_covers_anew(&mut self) {
        self.covers.forget();
    }

    fn typed(&self) -> String {
        self.typed.text().trim().to_owned()
    }

    fn chosen(&self) -> Option<&str> {
        self.typed().is_empty().then_some(self.folder.as_str())
    }

    fn listed(&self) -> &[Rc<Listed>] {
        self.canvases.ready().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn screens_over(&self) -> usize {
        folders::screens_over(self.listed(), &self.folder)
    }

    fn title(&self) -> String {
        match self.folder.is_empty() {
            true => say!(canvases).to_owned(),
            false => shown(&self.folder).to_owned(),
        }
    }

    fn recent(&self) -> (Part, Vec<Line>) {
        let recent = self.listed().iter().take(RECENT);
        (Part::Recent, recent.map(|one| Line::of(one, "")).collect())
    }

    fn alone(&self) -> Vec<(Part, Vec<Line>)> {
        let (canvases, typed) = (self.listed(), self.typed());
        if !typed.is_empty() {
            return vec![(Part::Whole, found(canvases, &self.folder, &typed))];
        }
        let mut level = level(canvases, &self.folder);
        let has_folders = level.iter().any(Line::is_a_folder);
        if !self.folder.is_empty() | !has_folders {
            return vec![(Part::Whole, level)];
        }
        let recent = self.recent();
        level.retain(|line| !recent.1.iter().any(|one| one.path() == line.path()));
        vec![recent, (Part::Folders, level)]
    }

    fn beside(&self) -> Vec<(Part, Vec<Line>)> {
        let canvases = self.listed();
        let all = Line::Folder {
            path: String::new(),
            name: say!(all_canvases).to_owned(),
            count: canvases.len(),
            deep: 0,
        };
        let folders = tree(canvases, &self.folder);
        let whole = (Part::Whole, vec![all]);
        vec![whole, self.recent(), (Part::Folders, folders)]
    }

    fn pictured(&self) -> Vec<Line> {
        match self.typed().as_str() {
            "" => all_in(self.listed(), &self.folder),
            typed => found(self.listed(), "", typed),
        }
    }

    fn lay(&mut self, across: Option<Across>) {
        let asks = Asks {
            folder: self.folder.clone(),
            typed: self.typed(),
            has_gallery: across.is_some(),
        };
        let is_another = self.laid.as_ref() != Some(&asks);
        let is_as_wide = across.is_none_or(|across| across.columns == self.gallery.columns());
        let has_news = std::mem::take(&mut self.has_news);
        if is_as_wide & !is_another & !has_news {
            return;
        }
        self.laid = Some(asks);
        let Some(across) = across else {
            if is_another {
                self.list.start_over();
            }
            return self.list.lay(self.alone(), 1);
        };
        if is_another {
            self.gallery.start_over();
        }
        self.list.lay(self.beside(), 1);
        let pictured = vec![(Part::Whole, self.pictured())];
        self.gallery.lay(pictured, across.columns);
    }

    pub fn turns_to(&mut self, folder: String) {
        self.folder = folder;
        self.typed.reset("");
    }

    pub fn stands_on(&mut self, path: &str) {
        for lanes in [&mut self.list, &mut self.gallery] {
            lanes.stand_on(path.to_owned());
        }
    }

    fn lanes(&self, id: &str) -> &Lanes {
        match id {
            GALLERY => &self.gallery,
            _ => &self.list,
        }
    }

    fn lanes_mut(&mut self, id: &str) -> &mut Lanes {
        match id {
            GALLERY => &mut self.gallery,
            _ => &mut self.list,
        }
    }

    pub fn rest(&mut self) {
        self.canvases.rest();
        self.covers.leave();
    }
}

/// When each of `files` was changed last, none where files keeps no record of it.
pub async fn changed(host: &Host, files: &[(String, BlobId)]) -> Result<Vec<Option<u64>>, Error> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let paths = files.iter().map(|(path, _)| path.clone()).collect();
    let asked = host.query_where_known(files_trait::ask::Records { paths });
    let records = asked.await?.unwrap_or_default();
    let changed = records
        .iter()
        .map(|record| record.read().and_then(|record| record.changed_at));
    let changed = changed.chain(std::iter::repeat(None));
    Ok(changed.take(files.len()).collect())
}

async fn listed(host: Host) -> Result<Vec<Rc<Listed>>, Error> {
    let entries = host.query_all(|page| files_trait::ask::List {
        which: Which::WithExtension(EXTENSION.to_owned()),
        at: None,
        page,
    });
    let files = entries
        .await?
        .into_iter()
        .filter_map(|entry| match entry.node {
            Node::File { file, .. } => Some((entry.path, file)),
            _ => None,
        });
    let files: Vec<(String, BlobId)> = files.collect();
    let host = &host;
    let asked = files.chunks(ASKED).map(|files| async move {
        let changed = changed(host, files).await?;
        Ok::<_, Error>((files, changed))
    });
    let mut listed = Vec::with_capacity(files.len());
    for (files, changed) in try_join_all(asked).await? {
        let files = files
            .iter()
            .zip(changed)
            .map(|((path, file), changed)| Listed {
                path: path.clone(),
                file: *file,
                changed,
            });
        listed.extend(files.map(Rc::new));
    }
    listed.sort_by_key(|canvas| Reverse(canvas.changed));
    Ok(listed)
}

impl Canvas {
    pub fn follows_the_shelf(&mut self, cx: &mut Context<Self>) {
        cx.follow::<ChainHeads>((), |_, head, cx| match head {
            Ok(head) => cx.time_is(head.time),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        let moved = cx.listener(|view: &mut Canvas, event: &ListScrollEvent, _, cx| {
            if view.shelf.gallery.sees(event.visible_range.clone()) {
                cx.notify();
            }
        });
        self.shelf.gallery.drawn.set_scroll_handler(moved);
        self.heeds_the_covers(cx);
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.asks_refused_covers_again(cx);
        cx.reread_then(
            self,
            |view| &mut view.shelf.canvases,
            |_, reading| listed(reading.host()),
            Self::refresh,
            |view, _| view.shelf.has_news = true,
        );
    }

    fn opens_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        self.shelf.turns_to(folder);
        self.name_place(cx);
        cx.notify();
    }

    fn goes_up(&mut self, cx: &mut Context<Self>) {
        let left = self.shelf.folder.clone();
        let above = above(self.shelf.listed(), &left);
        self.visits.replaces();
        self.opens_folder(above, cx);
        self.shelf.list.stand_on(left);
    }

    pub(crate) fn leaves_the_folder(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(depth(&self.shelf.folder)) {
            true => self.goes_up(cx),
            false => self.visits.back(cx),
        }
    }

    fn clears_the_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shelf.typed.reset("");
        if !cx.touch() {
            window.focus(FIELD);
        }
        cx.notify();
    }

    pub fn keys_go_back(&mut self, window: &mut Window) {
        let shelf = &self.shelf;
        let stands_beside = !shelf.gallery.has_its_stand() & shelf.list.has_its_stand();
        self.keys_go_to(foremost(window.touch() | stands_beside), window);
    }

    fn keys_go_to(&mut self, id: &'static str, window: &mut Window) {
        let shelf = &mut self.shelf;
        let is_drawn = match shelf.canvases.ready() {
            Some(_) => shelf.lanes(id).count() > 0,
            None => shelf.canvases.unread().is_none(),
        };
        if is_drawn {
            shelf.lanes_mut(id).is_walked();
            window.focus(id);
        }
    }

    fn across(&self, cx: &Context<Self>) -> Across {
        let zoom = f32::from(cx.rem_size()) / design::ROOT as f32;
        cx.measure(move |size| Across::of(f32::from(size.width) / zoom - WIDTH))
    }

    pub fn shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let across = (!ladder.touch).then(|| self.across(cx));
        self.shelf.lay(across);
        let nowhere = self
            .visits
            .led_nowhere(|view| &mut view.visits, &ladder, &theme, cx);
        let instead = self.instead(&ladder, &theme, cx);
        let field = match &instead {
            Some(_) => None,
            None => Some(self.search_field(&ladder, &theme, cx).flex_none()),
        };
        let Some(across) = across else {
            self.shelf.covers.want(&[]);
            let title = self.shelf.title();
            let field = field.map(|field| field.px(space::BLOCK).py(space::SM));
            let rows = instead.unwrap_or_else(|| self.list(&ladder, &theme, cx));
            return design::page("canvas/page", title, self.nav(cx), &ladder, &theme)
                .over_content(nowhere)
                .children(field)
                .child(rows)
                .into_any_element();
        };
        self.shelf.covers.want(&self.shelf.gallery.in_sight());
        let beside = field.map(|field| {
            div()
                .flex_none()
                .w(design::rem(WIDTH.into()))
                .h_full()
                .flex()
                .flex_col()
                .border_r_1()
                .border_color(theme.border)
                .child(field.px(space::BLOCK).py(space::LG))
                .child(self.list(&ladder, &theme, cx))
        });
        let pictures = instead.unwrap_or_else(|| self.pictures(across, &ladder, &theme, cx));
        let rest = div().flex_1().min_w_0().h_full().flex().flex_col();
        div()
            .id("canvas/canvases")
            .size_full()
            .flex()
            .children(beside)
            .child(rest.children(nowhere).child(pictures))
            .into_any_element()
    }

    fn nav(&self, cx: &Context<Self>) -> design::Nav {
        let depth = depth(&self.shelf.folder);
        if depth == 0 {
            let faces = self.drew.accounts().faces();
            let reader = self.reader.map_or_else(Wearer::unknown, |me| faces.of(me));
            return design::Nav::root(reader);
        }
        let back =
            cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.leaves_the_folder(cx));
        // Which screens stand under a folder is known once the canvases are listed.
        if self.shelf.canvases.ready().is_none() {
            return design::Nav::arriving(back);
        }
        let over = self.shelf.screens_over();
        match self.visits.landed_on(depth) {
            true => {
                let first = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
                    view.visits.steps_under();
                    view.opens_folder(String::new(), cx);
                });
                design::Nav::landed(over, back, say!(canvases), first)
            }
            false => design::Nav::back(over, back),
        }
    }

    fn search_field(&self, ladder: &design::Ladder, theme: &Theme, cx: &Context<Self>) -> Div {
        let folder = &self.shelf.folder;
        let named = match !ladder.touch | folder.is_empty() {
            true => say!(search_canvases).to_owned(),
            false => say!(search_in_folder, folder = shown(folder)),
        };
        let changed = cx.listener(|_: &mut Canvas, _: &view::wire::TextChange, _, cx| cx.notify());
        let submit = cx.listener(|view: &mut Canvas, _: &(), window, _| {
            view.keys_go_to(foremost(window.touch()), window);
        });
        let input = view::Input::new(FIELD, &self.shelf.typed, named.clone())
            .placeholder(named)
            .on_change(changed)
            .on_submit(submit);
        let clear = cx.listener(|view: &mut Canvas, _: &ClickEvent, window, cx| {
            view.clears_the_field(window, cx)
        });
        let clear = design::icon_button(
            "canvas/find-clear",
            design::icon("x", ladder.icon),
            say!(clear_search),
            ladder,
            theme,
            clear,
        );
        let field = design::field(input, ladder, theme).lead("search");
        let is_typed_in = !self.shelf.typed.text().is_empty();
        field
            .with_clear(is_typed_in.then_some(clear))
            .into_element()
    }

    fn instead(
        &self,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let canvases = &self.shelf.canvases;
        let Some(refusal) = canvases.unread() else {
            let holds_none = canvases.ready().is_some_and(Vec::is_empty);
            return holds_none.then(|| scrolls(self.nothing(ladder, theme)));
        };
        let why = design::sentence(refusal);
        if canvases.is_tried() {
            let again = design::refused_again("canvas/refused", why, ladder, theme);
            return Some(scrolls(again));
        }
        let retry = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.refresh(cx));
        let refused = design::refused("canvas/refused", why, ladder, theme, retry);
        Some(scrolls(refused))
    }

    fn list(&self, ladder: &design::Ladder, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let shelf = &self.shelf;
        let is_read = shelf.canvases.ready().is_some();
        if is_read & (shelf.list.count() == 0) {
            return scrolls(self.nothing(ladder, theme));
        }
        let label = match ladder.touch {
            true => shelf.title(),
            false => say!(folders).to_owned(),
        };
        let list = self.walked(LIST, label, cx);
        let look = Look {
            ladder: *ladder,
            theme: *theme,
            items: list.items(),
        };
        let list = list.build().flex_1().min_h_0().flex().flex_col();
        if !is_read {
            let to_come = match ladder.touch {
                true => {
                    let reading = say!(reading_canvases_in_files);
                    let to_come = design::coming("canvas-reading", reading, ladder, theme);
                    let to_come = to_come.rows(design::Lead::Icon, design::placeholder::PAGE);
                    to_come.build().into_any_element()
                }
                false => cards::names_to_come(ladder, theme).into_any_element(),
            };
            return list.overflow_hidden().child(to_come).into_any_element();
        }
        let line =
            cx.processor(move |view: &mut Canvas, at: usize, _, cx| view.listed(at, &look, cx));
        let line = move |at: usize, window: &mut Window, app: &mut App| line(at, window, app);
        let lines = view::list("canvas/rows", shelf.list.drawn.clone(), line);
        list.child(lines.flex_1().min_h_0()).into_any_element()
    }

    fn pictures(
        &self,
        across: Across,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let shelf = &self.shelf;
        let is_read = shelf.canvases.ready().is_some();
        if is_read & (shelf.gallery.count() == 0) {
            return scrolls(self.nothing(ladder, theme));
        }
        let gallery = self.walked(GALLERY, shelf.title(), cx).grid(across.columns);
        let look = Look {
            ladder: *ladder,
            theme: *theme,
            items: gallery.items(),
        };
        let gallery = gallery.build().flex_1().min_h_0().flex().flex_col();
        if !is_read {
            let reading = say!(reading_canvases_in_files);
            let to_come = cards::cards_to_come(across, ladder, theme);
            let to_come = design::placeholder::region("canvas-reading", reading, to_come);
            return gallery.overflow_hidden().child(to_come).into_any_element();
        }
        let lane = cx
            .processor(move |view: &mut Canvas, at: usize, _, cx| view.lane(at, across, &look, cx));
        let lane = move |at: usize, window: &mut Window, app: &mut App| lane(at, window, app);
        let lanes = view::list("canvas/lanes", shelf.gallery.drawn.clone(), lane);
        gallery.child(lanes.flex_1().min_h_0()).into_any_element()
    }

    fn walked(&self, id: &'static str, label: String, cx: &Context<Self>) -> design::Composite {
        let lanes = self.shelf.lanes(id);
        let moved = cx.processor(move |view: &mut Canvas, place: usize, _, cx| {
            view.shelf.lanes_mut(id).walk_to(place);
            cx.notify();
        });
        let pressed = cx.listener(
            move |view: &mut Canvas, press: &design::Press, window, cx| {
                view.opens_the_line(id, press, window, cx);
            },
        );
        design::composite(id, Role::ListBox, label)
            .active(lanes.stands_at(), lanes.count())
            .on_move(moved)
            .on_press(pressed)
    }

    fn opens_the_line(
        &mut self,
        id: &'static str,
        press: &design::Press,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lanes = self.shelf.lanes_mut(id);
        let Some(line) = lanes.line(press.index).cloned() else {
            return;
        };
        let is_by_keys = matches!(press.click, ClickEvent::Keyboard(_));
        lanes.pressed(press.index, is_by_keys);
        let path = line.path().to_owned();
        if line.is_a_folder() {
            return self.opens_folder(path, cx);
        }
        self.go_to(Place::Canvas(path, None), cx);
        if is_by_keys {
            window.focus(aloud::DRAWN);
        }
    }

    fn nothing(&self, ladder: &design::Ladder, theme: &Theme) -> AnyElement {
        let holds_none = self.shelf.listed().is_empty();
        let typed = self.shelf.typed();
        let folder = shown(&self.shelf.folder);
        let (id, glyph, title, detail) = match (holds_none, typed.is_empty()) {
            (true, _) => (
                "canvas/none",
                "pen-tool",
                say!(no_canvases_yet).to_owned(),
                say!(file_made_in_files, extension = EXTENSION),
            ),
            (false, true) => (
                "canvas/none-there",
                "folder",
                say!(no_canvases_in_folder, folder),
                say!(they_were_moved_or_removed).to_owned(),
            ),
            (false, false) => (
                "canvas/none-found",
                "search",
                say!(no_results_for_text, text = typed),
                say!(try_part_of_a_name).to_owned(),
            ),
        };
        design::empty_state(id, glyph, title, detail, ladder, theme).into_any_element()
    }
}

fn scrolls(shown: impl IntoElement) -> AnyElement {
    let shown = div().id("canvas/instead").child(shown).overflow_y_scroll();
    shown.flex_1().min_h_0().into_any_element()
}
