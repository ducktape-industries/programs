//! The sidebar: the user's opened and pushed items on this network, starred first, then the
//! network's programs with their lists folded under them. A row opens its item through the host,
//! which raises the window already showing it or opens one.
mod model;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use borsh::BorshDeserialize;
use serde::{Deserialize, Serialize};
use view::design;
use view::methods::{
    CloseSlotItem, Findable, HostSession, ListAsk, ListRow, Listing, SetSlotFindable, SlotFindable,
    SlotItem, SlotList, SlotNotices, SlotOpened, SlotRail, SlotWindows, StoreChanges,
    WatchSlotListed, WatchSlotNotices, WatchSlotOpened, WatchSlotRail, WatchSlotWindows,
};
use view::prelude::*;
use view::store::Store;
use view::{Div, Stateful, Task};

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

impl View for Sidebar {
    const NAME: &'static str = "Sidebar";
    const DESCRIPTION: &'static str = "What you opened and what was pushed to you.";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Link,
        Capability::Store,
        Capability::Program,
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
        let mut column = div()
            .id("sidebar")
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
        let star = match item.favourite {
            true => "star-off",
            false => "star",
        };
        let mut row = design::row(SharedString::from(format!("row-{key}")), ladder, &theme)
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)))
            .child(design::row_words(design::row_title(
                item.shown_title(),
                ladder,
                &theme,
            )));
        if is_front {
            row = row.bg(theme.foreground.opacity(0.06));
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
        row.child(
            div()
                .id(SharedString::from(format!("star-{key}")))
                .cursor_pointer()
                .child(design::icon(star, ladder.icon_row))
                .on_click(cx.listener(move |view, _, _, cx| view.star(&star_key, cx))),
        )
        .child(
            div()
                .id(SharedString::from(format!("remove-{key}")))
                .cursor_pointer()
                .child(design::icon("x", ladder.icon_row))
                .on_click(cx.listener(move |view, _, _, cx| view.remove(&remove_key, cx))),
        )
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
            let chevron = match self.unfolded.contains(program) {
                true => "chevron-down",
                false => "chevron-right",
            };
            row = row.child(
                div()
                    .id(SharedString::from(format!("fold-{program}")))
                    .cursor_pointer()
                    .child(design::icon(chevron, ladder.icon_row))
                    .on_click(cx.listener(move |view, _, _, cx| view.fold(&fold, cx))),
            );
        }
        row = row.child(
            div()
                .id(SharedString::from(format!("open-{program}")))
                .flex_1()
                .min_w_0()
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, _, cx| view.open(link.clone(), cx)))
                .child(design::row_title(label.to_owned(), ladder, &theme)),
        );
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
        row.cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.more(program.clone(), cx)))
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
        design::row(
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
        )))
    }
}

export_view!(Sidebar);
