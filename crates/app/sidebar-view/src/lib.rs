//! The sidebar: the user's opened and pushed items on this network, starred first, then the
//! network's programs with their lists folded under them. A row opens its item through the host,
//! which raises the window already showing it or opens one.
mod model;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::BlobId;
use borsh::BorshDeserialize;
use serde::{Deserialize, Serialize};
use view::design;
use view::methods::{
    BlobManifest, CloseSlotItem, Findable, HostSession, ListAsk, ListRow, Listing, SetSlotFindable,
    SlotFindable, SlotItem, SlotList, SlotNotices, SlotOpened, SlotRail, SlotWindows, StoreChanges,
    WatchSlotListed, WatchSlotNotices, WatchSlotOpened, WatchSlotRail, WatchSlotWindows,
};
use view::prelude::*;
use view::store::Store;
use view::{Div, Point, Stateful, Task};

use model::{OPEN, OpenItem, PUSHED, Rows, Writes};

#[derive(Default, Serialize, Deserialize)]
pub struct Sidebar {
    #[serde(skip)]
    rows: Rows,
    unfolded: BTreeSet<String>,
    #[serde(skip)]
    loaded: bool,
    #[serde(skip)]
    early: Vec<SlotOpened>,
    #[serde(skip)]
    chain: String,
    #[serde(skip)]
    windows: SlotWindows,
    #[serde(skip)]
    rail: SlotRail,
    #[serde(skip)]
    notices: SlotNotices,
    #[serde(skip)]
    listed: BTreeSet<String>,
    #[serde(skip)]
    lists: BTreeMap<String, Fold>,
    #[serde(skip)]
    fits: u32,
    #[serde(skip)]
    icons: BTreeMap<String, Icon>,
    #[serde(skip)]
    drag: Option<Drag>,
    #[serde(skip)]
    drawn_rows: BTreeMap<String, Bounds<Pixels>>,
}

const UNLISTED: &str = "This program keeps no list now.";
const GONE: &str = "Its list went away. It comes back when its program does.";
const LOADING: &str = "Loading…";
const MORE: &str = "More";

/// A program's unfolded list as its notifier answers it (`slot.list`): its first `limit` rows,
/// whether it holds more, and the subscription that keeps them current.
#[derive(Default)]
struct Fold {
    rows: Vec<ListRow>,
    more: bool,
    limit: u32,
    state: FoldState,
    follow: Option<Task<()>>,
}

/// `Failed` goes on as its notifier answers again; `Ended` is a list no notifier answers now, followed
/// again once `slot.listed` names its program.
#[derive(Default)]
enum FoldState {
    #[default]
    Asking,
    Shown,
    Failed(String),
    Ended(String),
}

impl Fold {
    fn ended(&self) -> bool {
        matches!(self.state, FoldState::Ended(_))
    }
}

enum Icon {
    Asking,
    Drawn(String),
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Drag {
    key: String,
    onto: Option<String>,
}

impl View for Sidebar {
    const NAME: &'static str = "Sidebar";
    const DESCRIPTION: &'static str = "What you opened and what was pushed to you.";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Link,
        Capability::Store,
        Capability::Program,
        Capability::Blob,
        Capability::Slot,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(200.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| {
            if let Ok(session) = session {
                view.chain = session.chain_id;
                view.offer_findable(cx);
                cx.notify();
            }
        })
        .detach();
        cx.follow::<StoreChanges>((), |view, key, cx| {
            if let Ok(key) = key {
                view.reread(key, cx);
            }
        })
        .detach();
        cx.follow::<WatchSlotWindows>((), |view, windows, cx| match windows {
            Ok(windows) => {
                view.windows = windows;
                view.settle(cx);
            }
            Err(refusal) => cx.log_refused("the slot's windows", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotOpened>((), |view, opened, cx| match opened {
            Ok(opened) => view.opened(opened, cx),
            Err(refusal) => cx.log_refused("the slot's openings", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotNotices>((), |view, notices, cx| match notices {
            Ok(notices) => {
                view.notices = notices;
                view.settle(cx);
            }
            Err(refusal) => cx.log_refused("the slot's notices", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotListed>((), |view, listed, cx| match listed {
            Ok(listed) => {
                view.listed = listed.programs.into_iter().collect();
                view.follow_unfolded(cx);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the slot's listed programs", &refusal),
        })
        .detach();
        cx.follow::<WatchSlotRail>((), |view, rail, cx| match rail {
            Ok(rail) => {
                view.rail = rail;
                view.ask_icons(cx);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the slot's rail", &refusal),
        })
        .detach();
        self.read_store(cx);
    }
}

impl Sidebar {
    fn read_store(&mut self, cx: &mut Context<Self>) {
        let store = cx.store();
        cx.spawn(async move |this, cx| {
            let open = kept_under::<OpenItem>(&store, OPEN).await;
            let handled = kept_under::<u64>(&store, PUSHED).await;
            let _ = this.update(cx, |view, cx| {
                view.rows.open = open;
                view.rows.handled = handled;
                view.loaded = true;
                view.settle(cx);
            });
        })
        .detach();
    }

    fn reread(&mut self, key: String, cx: &mut Context<Self>) {
        let store = cx.store();
        cx.spawn(async move |this, cx| {
            let open = match key.starts_with(OPEN) {
                true => store.get::<OpenItem>(&key).await.ok().flatten(),
                false => None,
            };
            let handled = match key.starts_with(PUSHED) {
                true => store.get::<u64>(&key).await.ok().flatten(),
                false => None,
            };
            let _ = this.update(cx, |view, cx| {
                view.rows.kept(&key, open, handled);
                view.offer_findable(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        if self.loaded {
            for opened in std::mem::take(&mut self.early) {
                let writes = self.rows.opened(&opened, self.windows.here);
                self.write(writes, cx);
            }
            let pushed = self.rows.notices_moved(&self.windows, &self.notices);
            self.write(pushed, cx);
        }
        cx.notify();
    }

    fn write(&mut self, writes: Writes, cx: &mut Context<Self>) {
        if writes.is_empty() {
            return;
        }
        let store = cx.store();
        for (key, item) in &writes.open {
            store.set(key, item);
        }
        for (key, posted) in &writes.handled {
            store.set(key, posted);
        }
        for key in &writes.dropped {
            store.remove(key);
        }
        self.rows.apply(&writes);
        self.offer_findable(cx);
        cx.notify();
    }

    fn link(&self, program: &str, tail: &[String]) -> Option<String> {
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        ducklink::mint(&self.chain, program, &tail)
    }

    fn listed_link(&self, program: &str, listed: &ListRow) -> Option<String> {
        let tail: Vec<String> = listed.item.split('/').map(str::to_owned).collect();
        self.link(program, &tail)
    }

    fn item_link(&self, item: &OpenItem) -> Option<String> {
        let tail: Vec<String> = item.item.split('/').map(str::to_owned).collect();
        self.link(&item.program, &tail)
    }

    fn offer_findable(&self, cx: &mut Context<Self>) {
        let mut rows = Vec::new();
        for (_, item) in self.rows.shown() {
            if let Some(link) = self.item_link(item) {
                rows.push(Findable {
                    title: item.shown_title(),
                    link,
                });
            }
        }
        for (program, fold) in &self.lists {
            for listed in &fold.rows {
                if let Some(link) = self.listed_link(program, listed) {
                    rows.push(Findable {
                        title: listed.title.clone(),
                        link,
                    });
                }
            }
        }
        cx.host().notify::<SetSlotFindable>(SlotFindable { rows });
    }

    fn open(&self, link: Option<String>, cx: &mut Context<Self>) {
        if let Some(link) = link {
            cx.host().open_link(&link);
        }
    }

    fn star(&mut self, key: &str, cx: &mut Context<Self>) {
        let writes = self.rows.starred(key);
        self.write(writes, cx);
    }

    fn remove(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(item) = self.rows.open.get(key).cloned() else {
            return;
        };
        let writes = self.rows.removed(key);
        self.write(writes, cx);
        cx.host().notify::<CloseSlotItem>(SlotItem {
            program: item.program,
            item: item.item,
        });
    }

    fn opened(&mut self, opened: SlotOpened, cx: &mut Context<Self>) {
        if !self.loaded {
            self.early.push(opened);
            return;
        }
        let writes = self.rows.opened(&opened, self.windows.here);
        self.write(writes, cx);
    }

    fn ask_icons(&mut self, cx: &mut Context<Self>) {
        let unasked: Vec<String> = (self.rail.rows.iter())
            .map(|row| row.program.clone())
            .filter(|program| program != sidebar::PROGRAM)
            .filter(|program| !self.icons.contains_key(program))
            .collect();
        if unasked.is_empty() {
            return;
        }
        for program in &unasked {
            self.icons.insert(program.clone(), Icon::Asking);
        }
        let read = icons_of(cx.host().clone(), unasked.clone());
        cx.land(read, move |view, icons, cx| {
            match icons {
                Ok(icons) => {
                    for (program, icon) in icons {
                        match icon {
                            Ok(icon) => {
                                view.icons.insert(program, Icon::Drawn(icon));
                            }
                            Err(refusal) => {
                                cx.log_refused(&format!("{program}'s manifest"), &refusal);
                                view.icons.insert(program, Icon::Refused);
                            }
                        }
                    }
                }
                Err(refusal) => {
                    cx.log_refused("the programs roster", &refusal);
                    for program in unasked {
                        view.icons.insert(program, Icon::Refused);
                    }
                }
            }
            cx.notify();
        })
        .detach();
    }

    fn row_at(&self, at: Point<Pixels>, drawn: &[String]) -> Option<String> {
        let under = |key: &&String| {
            let bounds = self.drawn_rows.get(key.as_str());
            bounds.is_some_and(|bounds| bounds.contains(&at))
        };
        drawn.iter().find(under).cloned()
    }

    fn hold_row(&mut self, at: Point<Pixels>, drawn: &[String]) {
        self.drag = self.row_at(at, drawn).map(|key| Drag { key, onto: None });
    }

    fn drag_row(&mut self, at: Point<Pixels>, drawn: &[String], cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else {
            return;
        };
        let Some(over) = self.row_at(at, drawn) else {
            return;
        };
        let onto = self.rows.shares_a_section(&drag.key, &over).then_some(over);
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.onto != onto) {
            drag.onto = onto;
            cx.notify();
        }
    }

    fn drop_row(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        cx.notify();
        let Some(onto) = drag.onto else {
            return;
        };
        let writes = self.rows.placed(&drag.key, &onto);
        self.write(writes, cx);
    }

    fn put_down(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    fn landing(&self, key: &str) -> Option<bool> {
        let drag = self.drag.as_ref()?;
        if drag.onto.as_deref() != Some(key) {
            return None;
        }
        let shown = self.rows.shown();
        let at = |wanted: &str| shown.iter().position(|(key, _)| key.as_str() == wanted);
        Some(at(&drag.key)? < at(key)?)
    }

    fn fold(&mut self, program: &str, cx: &mut Context<Self>) {
        match self.unfolded.remove(program) {
            true => {
                self.lists.remove(program);
                self.offer_findable(cx);
            }
            false => {
                self.unfolded.insert(program.to_owned());
                self.follow_list(program.to_owned(), self.fits.max(1), cx);
            }
        }
        cx.notify();
    }

    // Each unfolded list a notifier answers and none is followed for yet, as a restored sidebar
    // holds them, once the rows it fits are known.
    fn follow_unfolded(&mut self, cx: &mut Context<Self>) {
        if self.fits == 0 {
            return;
        }
        let due: Vec<String> = (self.unfolded.iter())
            .filter(|program| self.listed.contains(*program))
            .filter(|program| self.lists.get(*program).is_none_or(Fold::ended))
            .cloned()
            .collect();
        for program in due {
            self.follow_list(program, self.fits, cx);
        }
    }

    fn more(&mut self, program: String, cx: &mut Context<Self>) {
        let Some(limit) = self.lists.get(&program).map(|fold| fold.limit) else {
            return;
        };
        self.follow_list(program, limit.saturating_add(self.fits.max(1)), cx);
    }

    // Follows `program`'s first `limit` rows in place of what its fold followed before.
    fn follow_list(&mut self, program: String, limit: u32, cx: &mut Context<Self>) {
        let ask = ListAsk {
            program: program.clone(),
            limit,
        };
        let heard = program.clone();
        let follow = cx.follow::<SlotList>(ask, move |view, listing, cx| {
            view.listed_rows(&heard, listing, cx)
        });
        let fold = self.lists.entry(program).or_default();
        if fold.rows.is_empty() || fold.ended() {
            fold.state = FoldState::Asking;
        }
        (fold.limit, fold.follow) = (limit, Some(follow));
        cx.notify();
    }

    fn listed_rows(
        &mut self,
        program: &str,
        listing: Result<Listing, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(fold) = self.lists.get_mut(program) else {
            return;
        };
        fold.state = match listing {
            Ok(Listing::Page(page)) => {
                (fold.rows, fold.more) = (page.rows, page.more);
                FoldState::Shown
            }
            Ok(Listing::Failed(why)) => FoldState::Failed(why),
            Ok(Listing::Unlisted) => FoldState::Ended(UNLISTED.to_owned()),
            Ok(Listing::Gone) => FoldState::Ended(GONE.to_owned()),
            Err(refusal) => FoldState::Ended(refusal.to_string()),
        };
        if fold.ended() {
            fold.rows.clear();
        }
        self.offer_findable(cx);
        cx.notify();
    }
}

async fn kept_under<T: BorshDeserialize>(store: &Store, prefix: &str) -> BTreeMap<String, T> {
    let mut kept = BTreeMap::new();
    let Ok(keys) = store.list(prefix).await else {
        return kept;
    };
    for key in keys {
        if let Ok(Some(value)) = store.get::<T>(&key).await {
            kept.insert(key, value);
        }
    }
    kept
}

async fn icons_of(
    host: Host,
    wanted: Vec<String>,
) -> Result<Vec<(String, Result<String, Error>)>, Error> {
    let (_, running, views) = host.query(programs::ask::Roster).await?;
    let codes: BTreeMap<String, BlobId> = (running.into_iter())
        .map(|entry| (entry.program, entry.code))
        .chain(views.into_iter().map(|view| (view.name, view.view)))
        .collect();
    let mut asks = Vec::new();
    for program in wanted {
        let ask = (codes.get(&program)).map(|code| host.ask::<BlobManifest>(blob_name(code)));
        asks.push((program, ask));
    }
    let mut icons = Vec::new();
    for (program, ask) in asks {
        let icon = match ask {
            Some(ask) => ask.await.map(|manifested| {
                let carried = manifested.and_then(|manifested| manifested.view);
                let manifest = carried.and_then(|carried| carried.manifest);
                manifest.map(|manifest| manifest.icon).unwrap_or_default()
            }),
            None => Ok(String::new()),
        };
        icons.push((program, icon));
    }
    Ok(icons)
}

fn blob_name(code: &BlobId) -> String {
    let hash = match code {
        BlobId::Sha256(_) => "sha256",
        BlobId::Sha1(_) => "sha1",
    };
    format!("{hash}:{}", abi::hex(code.digest()))
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let row = ladder.row_tall.to_pixels(window.rem_size());
        let fits = (window.viewport_size().height / row).floor() as u32;
        if fits != self.fits {
            self.fits = fits;
            self.follow_unfolded(cx);
        }
        let front = model::front(&self.windows);
        let shown = self.rows.shown();
        let starred: Vec<_> = shown.iter().filter(|(_, item)| item.favourite).collect();
        let open: Vec<_> = shown.iter().filter(|(_, item)| !item.favourite).collect();
        let drawn: Rc<[String]> = shown.iter().map(|(key, _)| (*key).clone()).collect();
        let (held, over) = (drawn.clone(), drawn);
        let hold = cx.listener(move |view, event: &MouseDownEvent, _, _| {
            view.hold_row(event.position, &held)
        });
        let drag =
            cx.listener(
                move |view, event: &MouseMoveEvent, _, cx| match event.pressed_button {
                    Some(MouseButton::Left) => view.drag_row(event.position, &over, cx),
                    _ => view.put_down(cx),
                },
            );
        let land = cx.listener(|view, _: &MouseUpEvent, _, cx| view.drop_row(cx));
        let mut column = div()
            .id("sidebar")
            .role(view::Role::Group)
            .aria_label("Sidebar")
            .on_mouse_down(MouseButton::Left, hold)
            .on_mouse_move(drag)
            .on_mouse_up(MouseButton::Left, land)
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .bg(theme.background)
            .text_color(theme.foreground);
        if !starred.is_empty() {
            column = column.child(design::section_head("starred", "Starred", ladder, &theme));
            for (key, item) in &starred {
                column = column.child(self.item_row(key, item, front.as_deref(), cx));
            }
        }
        if !open.is_empty() {
            column = column.child(design::section_head("open", "Open", ladder, &theme));
            for (key, item) in &open {
                column = column.child(self.item_row(key, item, front.as_deref(), cx));
            }
        }
        column = column.child(div().flex_1());
        column = column.child(design::section_head("programs", "Programs", ladder, &theme));
        for row in &self.rail.rows {
            if row.program == sidebar::PROGRAM {
                continue;
            }
            column = column.child(self.program_row(&row.program, &row.label, row.badge, cx));
            let fold = (self.unfolded.contains(&row.program))
                .then(|| self.lists.get(&row.program))
                .flatten();
            if let Some(fold) = fold {
                for (at, listed) in fold.rows.iter().enumerate() {
                    column = column.child(self.entry_row(&row.program, at, listed, cx));
                }
                column = column.child(self.fold_end(&row.program, fold, cx));
            }
        }
        column
    }
}

impl Sidebar {
    fn item_row(
        &self,
        key: &str,
        item: &OpenItem,
        front: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let link = self.item_link(item);
        let is_front = front == Some(key);
        let star_key = key.to_owned();
        let remove_key = key.to_owned();
        let (star, star_name) = match item.favourite {
            true => ("star-off", "Unstar"),
            false => ("star", "Star"),
        };
        let title = item.shown_title();
        let placed_key = key.to_owned();
        let heard = cx.listener(move |view, bounds: &Bounds<Pixels>, _, _| {
            view.drawn_rows.insert(placed_key.clone(), *bounds);
        });
        let placed = sensor(format!("bounds-{key}"), div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(heard);
        let mut row = design::row(SharedString::from(format!("row-{key}")), ladder, &theme)
            .relative()
            .child(placed);
        if let Some(Icon::Drawn(icon)) = self.icons.get(&item.program) {
            let names_an_icon = !icon.is_empty();
            if names_an_icon {
                let drawn = view::svg()
                    .path(icon.clone())
                    .size(ladder.icon_row)
                    .flex_none();
                row = row.child(drawn);
            }
        }
        let opens = div()
            .id(SharedString::from(format!("open-{key}")))
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)))
            .child(design::row_words(design::row_title(
                title.clone(),
                ladder,
                &theme,
            )));
        row = row.child(pressable(opens, title));
        if is_front {
            row = row.bg(theme.foreground.opacity(0.06));
        }
        if let Some(after) = self.landing(key) {
            let edged = match after {
                true => row.border_b_2(),
                false => row.border_t_2(),
            };
            row = edged.border_color(theme.accent);
        }
        if item.pushed {
            row = row.child(design::badge(
                SharedString::from(format!("pushed-{key}")),
                "@",
                ladder,
                theme.background,
                theme.foreground,
            ));
        }
        let stars = div()
            .id(SharedString::from(format!("star-{key}")))
            .cursor_pointer()
            .child(design::icon(star, ladder.icon_row))
            .on_click(cx.listener(move |view, _, _, cx| view.star(&star_key, cx)));
        let removes = div()
            .id(SharedString::from(format!("remove-{key}")))
            .cursor_pointer()
            .child(design::icon("x", ladder.icon_row))
            .on_click(cx.listener(move |view, _, _, cx| view.remove(&remove_key, cx)));
        row.child(pressable(stars, star_name))
            .child(pressable(removes, "Remove"))
    }

    fn program_row(
        &self,
        program: &str,
        label: &str,
        badge: i64,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let link = self.link(program, &[]);
        let mut row = design::row(
            SharedString::from(format!("program-{program}")),
            ladder,
            &theme,
        );
        if self.listed.contains(program) {
            let fold = program.to_owned();
            let (chevron, fold_name) = match self.unfolded.contains(program) {
                true => ("chevron-down", "Hide its list"),
                false => ("chevron-right", "Show its list"),
            };
            let folds = div()
                .id(SharedString::from(format!("fold-{program}")))
                .cursor_pointer()
                .child(design::icon(chevron, ladder.icon_row))
                .on_click(cx.listener(move |view, _, _, cx| view.fold(&fold, cx)));
            row = row.child(pressable(folds, fold_name));
        }
        let opens = div()
            .id(SharedString::from(format!("open-{program}")))
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)))
            .child(design::row_title(label.to_owned(), ladder, &theme));
        row = row.child(pressable(opens, label.to_owned()));
        if badge > 0 {
            row = row.child(design::badge(
                SharedString::from(format!("badge-{program}")),
                badge.to_string(),
                ladder,
                theme.background,
                theme.foreground,
            ));
        }
        row
    }

    fn fold_end(&self, program: &str, fold: &Fold, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let id = SharedString::from(format!("fold-end-{program}"));
        let row = design::row(id, ladder, &theme).pl(design::space::XL);
        let (words, more) = match &fold.state {
            FoldState::Asking => (LOADING.to_owned(), false),
            FoldState::Failed(why) | FoldState::Ended(why) => (why.clone(), false),
            FoldState::Shown if fold.more => (MORE.to_owned(), true),
            FoldState::Shown => return row,
        };
        let row = row.child(design::row_caption(words, ladder, &theme));
        if !more {
            return row;
        }
        let program = program.to_owned();
        let asks_more = row
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.more(program.clone(), cx)));
        pressable(asks_more, MORE)
    }

    fn entry_row(
        &self,
        program: &str,
        at: usize,
        listed: &ListRow,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let ladder = &design::POINTER;
        let link = self.listed_link(program, listed);
        let opens = design::row(
            SharedString::from(format!("entry-{program}-{at}")),
            ladder,
            &theme,
        )
        .pl(design::space::XL)
        .cursor_pointer()
        .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)))
        .child(design::row_words(design::row_title(
            listed.title.clone(),
            ladder,
            &theme,
        )));
        pressable(opens, listed.title.clone())
    }
}

fn pressable(press: Stateful<Div>, name: impl Into<SharedString>) -> Stateful<Div> {
    press.role(view::Role::Button).aria_label(name).focusable()
}

export_view!(Sidebar);
