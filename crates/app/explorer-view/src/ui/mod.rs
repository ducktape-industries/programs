//! The explorer's pages under a pointer, which the root picks where a list and its page fit
//! (`lib.rs`; the rest are `ui/phone/`). Square corners, rows split by one-pixel rules, hashes
//! and numbers in the data face.
use std::ops::Range;
use std::rc::Rc;

use view::accounts::Holder;
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, FontWeight, Stateful};

use crate::account::OpenAccount;
use crate::actions::{COPY_CODE, COPY_LINK, COPY_SENT, DONE};
use crate::chain::{Line, lines};
use crate::decode::{ago, date, grouped, short};
use crate::state::{blob_ref, landed};
use crate::words::{self, unindexed};
use crate::{BlockRow, Cx, Explorer, Note, Route, TxList, TxRow};
use design::{empty_state, mono};
use programs_contract::Provenance;

pub(crate) const LATEST: usize = 12;
pub(crate) const ACTIVITY: &str = "explorer-activity-list";

const BAR_H: Pixels = px(44.);
const SEARCH_W: Pixels = px(360.);
const SEARCH_MIN_W: Pixels = px(160.);
pub(crate) const ROW_H: Pixels = px(40.);
const PRESS_TARGET: Pixels = px(24.);
const SIGNER_W: Pixels = px(180.);
const HEIGHT_W: Pixels = px(72.);
const AGE_W: Pixels = px(36.);
const MARK: Pixels = px(6.);
const NEST_W: Pixels = px(20.);
const DEVICES_W: Pixels = px(90.);
const COUNT_W: Pixels = px(60.);
const LATEST_BLOCKS_W: Pixels = px(420.);
const PAGE_AVATAR: Pixels = px(40.);

mod accounts;
mod blocks;
mod days;
mod figures;
mod form;
mod overview;
pub(crate) mod phone;
mod programs;
mod send;
mod sent;
mod suggested;
mod transactions;
use crate::suggest::SUGGESTIONS;
use accounts::{account, accounts};
use blocks::{block, blocks};
use figures::figures;
use overview::overview;
use programs::{program, programs};
pub(crate) use sent::SENT;
use sent::sent;
use suggested::{arrows, suggested};
use transactions::{transactions, tx};
use view::design::Ladder;

pub fn render(view: &Explorer, cx: Cx) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::POINTER;
    let root = div()
        .id("explorer")
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .relative()
        .child(bar(view, cx, &theme, ladder))
        .child(view.arrived.tells("explorer-arrived", arrived(view), cx))
        .children(note(view, cx, &theme, ladder));
    let scroller = div().id("explorer-page").flex_1().flex().flex_col();
    let scroller = match view.pages.top() {
        Route::Transactions(_)
        | Route::Blocks
        | Route::Accounts
        | Route::Sent { .. }
        | Route::Block(_) => scroller.min_h_0(),
        _ => scroller.overflow_y_scroll(),
    };
    root.child(scroller.child(page(view, cx, &theme, ladder)))
        .children(form::sheet(view, cx, (ladder, &theme)))
        .into_any_element()
}

fn note(view: &Explorer, cx: Cx, theme: &Theme, ladder: &Ladder) -> Option<Div> {
    let note = view.here.note.as_ref()?;
    let said = words::note(note);
    let line = div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted);
    if let Note::Sent(_) = note {
        let answered = view.here.answers.of(DONE, cx)?;
        let line = line.child(said.clone());
        return design::done_line(said, answered, line, theme);
    }
    let words = said.clone();
    let said = heard(div().id("explorer-note-words"), note).child(said);
    let id = "explorer-note";
    if note.is_of_a_link() {
        let dismiss =
            cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.dismiss_note(cx));
        return Some(design::stays_line(id, said, line, ladder, theme, dismiss));
    }
    let dismiss = cx.listener(|view: &mut Explorer, _: &(), _, cx| view.dismiss_note(cx));
    Some(design::goes_line(
        id, words, said, line, ladder, theme, dismiss,
    ))
}

fn heard(line: Stateful<Div>, note: &Note) -> Stateful<Div> {
    match note {
        Note::Refused(_) => design::alerted(line),
        Note::Sent(_) | Note::NotFound(_) | Note::NoSuchHash { .. } | Note::Unlinked(_) => {
            design::announced(line)
        }
    }
}

fn arrived(view: &Explorer) -> Option<design::Said> {
    let words = match view.pages.top() {
        Route::Block(height) => say!(block_height, height = *height),
        Route::Tx {
            height, position, ..
        } => {
            say!(
                transaction_position_of_block_height,
                position,
                height = *height
            )
        }
        Route::Transactions(Some(program)) => say!(transactions_to_program, program),
        Route::Account(number) => say!(account_number, number = view.name_of(*number)),
        Route::Sent { account, program } => words::sent_to(&view.name_of(*account), program),
        Route::Program(name) => name.clone(),
        Route::Overview
        | Route::Blocks
        | Route::Transactions(None)
        | Route::Accounts
        | Route::Programs => return None,
    };
    Some(design::Said::polite(words))
}

fn copied(view: &Explorer, value: design::ValueToCopy, cx: &Context<Explorer>) -> Div {
    value.copies(&view.here.answers, |view| &mut view.here.answers, cx)
}

type Named = (&'static str, &'static str);

fn hash(
    view: &Explorer,
    (id, what): Named,
    bytes: &[u8],
    cx: &Context<Explorer>,
    (ladder, theme): (&Ladder, &Theme),
) -> Div {
    let value = design::value_to_copy(id, what, abi::hex(bytes), ladder, theme);
    copied(view, value.mono(), cx)
}

fn short_hash(
    view: &Explorer,
    (id, what): (String, &'static str),
    bytes: &[u8],
    cx: &Context<Explorer>,
    (ladder, theme): (&Ladder, &Theme),
) -> Div {
    let value = design::value_to_copy(id, what, abi::hex(bytes), ladder, theme);
    copied(view, value.shown(short(bytes)).mono(), cx)
}

fn proposer_key(
    view: &Explorer,
    key: &[u8],
    cx: &Context<Explorer>,
    (ladder, theme): (&Ladder, &Theme),
) -> Div {
    let (id, whole) = ("explorer-proposer-key", abi::hex(key));
    let value = design::value_to_copy(id, say!(validator_key), whole, ladder, theme);
    copied(view, value.shown(words::validator_key(key)).mono(), cx)
}

fn code_id(
    view: &Explorer,
    code: &abi::BlobId,
    cx: &Context<Explorer>,
    (ladder, theme): (&Ladder, &Theme),
) -> Div {
    let value = design::value_to_copy(COPY_CODE, say!(code_in_text), blob_ref(code), ladder, theme);
    copied(view, value.mono(), cx)
}

fn built_from(
    view: &Explorer,
    source: &Provenance,
    cx: &Context<Explorer>,
    (ladder, theme): (&Ladder, &Theme),
) -> Div {
    let words = words::built_from(source);
    let Provenance::Commit(source) = source else {
        return div().child(words);
    };
    let commit = source.commit.clone();
    let value = design::value_to_copy(
        "explorer-built-from",
        say!(commit_in_text),
        commit,
        ladder,
        theme,
    );
    copied(view, value.shown(words).mono(), cx)
}

fn bar(view: &Explorer, cx: Cx, theme: &Theme, ladder: &Ladder) -> impl IntoElement {
    let tabs = [
        ("overview", say!(overview), Route::Overview),
        ("blocks", say!(blocks), Route::Blocks),
        (
            "transactions",
            say!(transactions),
            Route::Transactions(None),
        ),
        ("accounts", say!(accounts), Route::Accounts),
        ("programs", say!(programs), Route::Programs),
    ];
    let submit = cx.listener(|view: &mut Explorer, _: &(), _, cx| view.search(cx));
    let changed = cx.listener(|view: &mut Explorer, _: &TextChange, _, cx| {
        view.here.cursor = view.here.cursor.filter(|(list, _)| *list != SUGGESTIONS);
        view.suggested.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    });
    let walk = cx.listener(|view: &mut Explorer, event: &KeyDownEvent, window, cx| {
        let forward = [("down", true), ("up", false)]
            .into_iter()
            .find(|(key, _)| window.is_key(&event.keystroke, key))
            .map(|(_, forward)| forward);
        if let Some(forward) = forward {
            view.walk_suggestions(forward, cx);
        }
    });
    let shown = view.pages.top().tab();
    let routes: Vec<Route> = tabs.iter().map(|(_, _, route)| route.clone()).collect();
    let pressed = routes.clone();
    let bar = design::composite("explorer-tabs", Role::TabList, say!(pages))
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(shown, routes.len())
        .on_move(
            cx.processor(move |view: &mut Explorer, index: usize, _, cx| {
                let page = view.left[index].clone();
                view.go(page.unwrap_or_else(|| routes[index].clone()), cx)
            }),
        )
        .on_press(
            cx.listener(move |view: &mut Explorer, press: &design::Press, _, cx| {
                view.go(pressed[press.index].clone(), cx)
            }),
        );
    let items = bar.items();
    let tabs = tabs
        .into_iter()
        .enumerate()
        .map(|(index, (key, label, route))| {
            let active = shown == route.tab();
            items.placed(
                index,
                design::tab(
                    format!("explorer-tab-{key}"),
                    label,
                    active,
                    ladder,
                    theme,
                    items.click(index),
                )
                .h_full()
                .mx(design::space::XXS),
                Role::Tab,
            )
        });
    div()
        .id("explorer-bar")
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .px(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(bar.build().h(BAR_H).flex().items_center().children(tabs))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w(SEARCH_MIN_W)
                .max_w(SEARCH_W)
                .h(BAR_H)
                .flex()
                .items_center()
                .child(
                    design::field_box(
                        Input::new("explorer-search", &view.search, say!(search_chain))
                            .walks(SUGGESTIONS),
                        &design::POINTER,
                        theme,
                    )
                    .w_full()
                    .placeholder(say!(search_by_height_hash_account))
                    .claims(arrows(view))
                    .on_key(walk)
                    .on_submit(submit)
                    .on_change(changed),
                )
                .children(suggested(view, cx, theme))
                .child((view.suggesting).tells(
                    "explorer-suggested",
                    view.told_of_suggestions(),
                    cx,
                )),
        )
}

fn page(view: &Explorer, cx: Cx, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let without_chain = matches!(
        view.pages.top(),
        Route::Programs | Route::Program(_) | Route::Accounts | Route::Sent { .. }
    );
    if view.chain.blocks.is_empty() && !without_chain {
        return match &view.chain.failed {
            Some(sentence) => failed(sentence, cx, theme, ladder),
            None => rows_to_come("explorer-loading", say!(reading_chain), theme, ladder),
        };
    }
    match view.pages.top().clone() {
        Route::Overview => overview(view, cx, theme, ladder),
        Route::Blocks => blocks(view, cx, theme, ladder),
        Route::Block(height) => block(view, height, cx, theme, ladder),
        Route::Transactions(program) => transactions(view, program, cx, theme, ladder),
        Route::Tx {
            height,
            position,
            by,
        } => tx(view, (TxPlace { height, position }, by), cx, theme, ladder),
        Route::Accounts => match &view.account_list {
            Some(list) => accounts(view, &list.get(), cx, theme, ladder),
            None => rows_to_come(
                "explorer-accounts-loading",
                say!(reading_accounts),
                theme,
                ladder,
            ),
        },
        Route::Account(number) => match view.account_page(number) {
            Some(page) => account(view, &page.get(), cx, theme, ladder),
            None => page_to_come(
                "explorer-account-loading",
                say!(reading_account),
                theme,
                ladder,
            ),
        },
        Route::Sent { account, program } => match view.sent_page(account, &program) {
            Some(page) => sent(view, &page.get(), cx, theme, ladder),
            None => rows_to_come(
                "explorer-sent-loading",
                say!(reading_transactions),
                theme,
                ladder,
            ),
        },
        Route::Programs => programs(view, cx, theme, ladder),
        Route::Program(name) => program(view, &name, cx, theme, ladder),
    }
}

fn quiet(id: &'static str, text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    design::quiet(text, theme)
        .id(id)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .into_any_element()
}

fn rows_to_come(
    id: &'static str,
    reads: &'static str,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    design::coming(id, reads, ladder, theme)
        .rows(design::Lead::Nothing, design::placeholder::PAGE)
        .build()
        .into_any_element()
}

fn facts_to_come(
    id: &'static str,
    reads: &'static str,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    design::coming(id, reads, ladder, theme)
        .facts(design::placeholder::ROWS)
        .build()
        .into_any_element()
}

fn page_to_come(
    id: &'static str,
    reads: &'static str,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    design::coming(id, reads, ladder, theme)
        .head(design::Lead::Nothing)
        .facts(4)
        .rows(design::Lead::Nothing, design::placeholder::PAGE)
        .build()
        .into_any_element()
}

fn failed(sentence: &str, cx: Cx, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let retry = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.read_all(cx));
    design::refused("explorer", sentence.to_owned(), ladder, theme, retry)
        .m(design::space::BLOCK)
        .into_any_element()
}

fn heading(id: &str, title: &str, right: Option<AnyElement>, theme: &Theme) -> Stateful<Div> {
    design::section(theme)
        .id(SharedString::from(id.to_string()))
        .child(design::section_bar(
            design::heading(format!("{id}-title"), title.to_owned(), 2, theme),
            div()
                .flex()
                .items_center()
                .gap(design::space::MD)
                .children(right),
        ))
}

fn caption(text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    design::quiet(text, theme)
        .text_size(design::text::CAPTION)
        .into_any_element()
}

fn link(
    view: &Explorer,
    id: String,
    text: impl IntoElement,
    route: Route,
    cx: Cx,
    theme: &Theme,
) -> Stateful<Div> {
    let address = view.link(&route);
    let go =
        cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| view.go(route.clone(), cx));
    div()
        .id(SharedString::from(id))
        .when_some(address, |link, address| link.resource(address))
        .min_w(PRESS_TARGET)
        .min_h(PRESS_TARGET)
        .flex()
        .items_center()
        .text_color(theme.link)
        .hover(|s| s.underline())
        .role(Role::Link)
        .focusable()
        .on_click(go)
        .child(text)
}

fn row(id: ElementId, label: String, says: String, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::LG)
        .w_full()
        .h(ROW_H)
        .px(design::space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .hover(|s| s.bg(theme.hover))
        .aria_label(label)
        .aria_description(says)
        .aria_selected(false)
}

struct Rows {
    chain: String,
    id: &'static str,
    label: &'static str,
    active: usize,
    scroll: UniformListScrollHandle,
    routes: Vec<Route>,
    count: Option<usize>,
    goes_on: bool,
    route_at: Option<RouteAt>,
    drawn: Option<Drawn>,
    children: Vec<Stateful<Div>>,
    paint: Option<Painter>,
}

type Painter = Box<dyn Fn(&Explorer, Range<usize>, Cx, &Theme) -> Vec<Stateful<Div>>>;
type RouteAt = Rc<dyn Fn(&Explorer, usize) -> Option<Route>>;
type Drawn = Box<dyn Fn(&Explorer, Range<usize>)>;

fn rows(id: &'static str, label: &'static str, view: &Explorer) -> Rows {
    let active = match view.here.cursor {
        Some((list, index)) if list == id => index,
        _ => 0,
    };
    Rows {
        chain: view.session_chain.clone(),
        id,
        label,
        active,
        scroll: view.scroll.clone(),
        routes: Vec::new(),
        count: None,
        goes_on: false,
        route_at: None,
        drawn: None,
        children: Vec::new(),
        paint: None,
    }
}

fn option(
    items: &design::Items,
    index: usize,
    active: usize,
    (row, address): (Stateful<Div>, Option<String>),
    theme: &Theme,
) -> AnyElement {
    let row = row.when_some(address, |row, address| row.resource(address));
    items
        .item(index, row, Role::ListBoxOption)
        .when(index == active, |row| row.bg(theme.surface_raised))
        .into_any_element()
}

impl Rows {
    fn goes_on(mut self, goes_on: bool) -> Self {
        self.goes_on = goes_on;
        self
    }
    fn row(mut self, route: Route, row: Stateful<Div>) -> Self {
        self.routes.push(route);
        self.children.push(row);
        self
    }
    fn shown(
        mut self,
        routes: Vec<Route>,
        paint: impl Fn(&Explorer, Range<usize>, Cx, &Theme) -> Vec<Stateful<Div>> + 'static,
    ) -> Self {
        self.routes = routes;
        self.paint = Some(Box::new(paint));
        self
    }
    fn ranged(
        mut self,
        count: usize,
        route_at: impl Fn(&Explorer, usize) -> Option<Route> + 'static,
        drawn: impl Fn(&Explorer, Range<usize>) + 'static,
        paint: impl Fn(&Explorer, Range<usize>, Cx, &Theme) -> Vec<Stateful<Div>> + 'static,
    ) -> Self {
        self.count = Some(count);
        self.route_at = Some(Rc::new(route_at));
        self.drawn = Some(Box::new(drawn));
        self.paint = Some(Box::new(paint));
        self
    }
    /// The painted rows built now, drawn whole: for a list in a page that
    /// scrolls (the Overview's panels, a block's transactions, an account's
    /// activity), which is laid out by its rows; a list sized by its box
    /// has no size of its own to give.
    fn whole(mut self, view: &Explorer, cx: Cx, theme: &Theme) -> Self {
        if let Some(paint) = self.paint.take() {
            let rows = paint(view, 0..self.routes.len(), cx, theme);
            self.children.extend(rows);
        }
        self
    }
    fn build(self, cx: Cx) -> Stateful<Div> {
        let Self {
            chain,
            id,
            label,
            active,
            scroll,
            routes,
            count,
            goes_on,
            route_at,
            drawn,
            children,
            paint,
        } = self;
        let count = count.unwrap_or(routes.len());
        let active = active.min(count.saturating_sub(1));
        let addresses: Vec<_> = (routes.iter())
            .map(|route| crate::actions::address(&chain, route))
            .collect();
        let held = move |_: &Explorer, index: usize| routes.get(index).cloned();
        let route_at: RouteAt = match route_at {
            Some(route_at) => route_at,
            None => Rc::new(held),
        };
        let pressed = route_at.clone();
        let mut list = design::composite(id, Role::ListBox, label).active(active, count);
        if paint.is_some() {
            list = list.track_scroll(&scroll);
        }
        let list = list
            .on_move(
                cx.processor(move |view: &mut Explorer, index: usize, _, cx| {
                    view.here.cursor = Some((id, index));
                    cx.notify();
                }),
            )
            .on_press(
                cx.listener(move |view: &mut Explorer, press: &design::Press, _, cx| {
                    if let Some(route) = pressed(view, press.index) {
                        view.go(route, cx)
                    }
                }),
            );
        let items = list.items().goes_on(goes_on);
        let theme = *cx.global::<Theme>();
        let options = children
            .into_iter()
            .zip(addresses)
            .enumerate()
            .map(|(index, row)| option(&items, index, active, row, &theme));
        let list = list.build().children(options);
        let Some(paint) = paint else {
            return list;
        };
        let window = uniform_list(
            SharedString::from(format!("{id}-rows")),
            count,
            cx.processor(move |view: &mut Explorer, range: Range<usize>, _, cx| {
                if let Some(drawn) = &drawn {
                    drawn(view, range.clone());
                }
                paint(view, range.clone(), cx, &theme)
                    .into_iter()
                    .zip(range)
                    .map(|(row, index)| {
                        let address = route_at(view, index).and_then(|route| view.link(&route));
                        option(&items, index, active, (row, address), &theme)
                    })
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&scroll)
        .flex_1()
        .min_h_0();
        list.flex_1().min_h_0().flex().flex_col().child(window)
    }
}

fn signer(view: &Explorer, key: &[u8], theme: &Theme) -> impl IntoElement {
    let name = view.signer_name(key);
    let number = match view.holder(key) {
        Holder::Account(number) if !name.is_empty() => Some(number),
        _ => None,
    };
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .w(SIGNER_W)
        .flex_shrink_0()
        .child(design::face(view.signer(key), design::size::AVATAR, theme))
        .child(div().truncate().child(name))
        .children(number.map(|number| {
            mono(format!("#{number}"))
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
        }))
}

fn aged(time: u64, words: design::Worded) -> Div {
    div()
        .font_family(design::fonts::FAMILY_MONO)
        .text_size(design::text::MONO)
        .child(design::aged("ago", time, words))
}

fn spoken_ago(time: u64, app: &App) -> String {
    let ago = app.timed(move |now| design::ago_in_words(now, time));
    ago.unwrap_or_else(|| design::ago_in_words(time, time))
}

fn block_row(block: &BlockRow, app: &App, theme: &Theme) -> Stateful<Div> {
    let id = SharedString::from(format!("explorer-block-{}", block.height)).into();
    let says = format!(
        "{}, {}",
        words::tx_count(block.txs as u64),
        spoken_ago(block.time, app)
    );
    row(
        id,
        say!(block_height_plain, height = block.height),
        says,
        theme,
    )
    .when(block.txs == 0, |row| row.text_color(theme.muted))
    .child(
        mono(grouped(block.height))
            .w(HEIGHT_W)
            .when(block.txs > 0, |height| {
                height.font_weight(FontWeight::SEMIBOLD)
            }),
    )
    .child(mono(short(&block.id)).flex_1().text_color(theme.muted))
    .child(
        div()
            .text_color(theme.muted)
            .child(words::tx_count(block.txs as u64)),
    )
    .child(
        aged(block.time, ago)
            .w(AGE_W)
            .flex()
            .justify_end()
            .text_color(theme.muted),
    )
}

fn line_route(line: &Line) -> Route {
    match line {
        Line::Block(block) => Route::Block(block.height),
        Line::Empty { newest, .. } => Route::Block(*newest),
    }
}

fn line_row(line: &Line, app: &App, theme: &Theme) -> Stateful<Div> {
    match line {
        Line::Block(block) => block_row(block, app, theme),
        Line::Empty { newest, oldest } => {
            let text = words::empty_run(*oldest, *newest);
            row(
                SharedString::from(format!("explorer-empty-{newest}")).into(),
                text.clone(),
                String::new(),
                theme,
            )
            .text_color(theme.muted)
            .child(mono(text))
        }
    }
}

fn block_lines(list: Rows, view: &Explorer, rows: usize) -> Rows {
    let routes = lines(&view.chain.blocks, rows)
        .iter()
        .map(line_route)
        .collect();
    list.shown(routes, move |view, range, cx, theme| {
        let lines = lines(&view.chain.blocks, rows);
        range
            .filter_map(|index| lines.get(index))
            .map(|line| line_row(line, cx, theme))
            .collect()
    })
}

fn tx_rows(
    list: Rows,
    view: &Explorer,
    select: impl Fn(&Explorer) -> Vec<TxRow> + 'static,
) -> Rows {
    let routes = txs_once(select(view)).iter().map(tx_route).collect();
    list.shown(routes, move |view, range, cx, theme| {
        let txs = txs_once(select(view));
        range
            .map(|index| tx_row(view, &txs[index], cx, theme))
            .collect()
    })
}

fn tx_id(height: impl std::fmt::Display, position: impl std::fmt::Display) -> SharedString {
    SharedString::from(format!("explorer-tx-{height}-{position}"))
}

fn txs_once(txs: Vec<TxRow>) -> Vec<TxRow> {
    view::keyed(txs, |tx| tx_id(tx.height, tx.index))
        .map(|(_, tx)| tx)
        .collect()
}

fn frames_once(frames: &[activity_contract::Frame]) -> Vec<&activity_contract::Frame> {
    view::keyed(frames, |frame| tx_id(frame.height, frame.position))
        .map(|(_, frame)| frame)
        .collect()
}

fn tx_row(view: &Explorer, tx: &TxRow, app: &App, theme: &Theme) -> Stateful<Div> {
    let (height, position) = (tx.height, tx.index);
    let id = tx_id(height, position);
    let place = format!("{} · {position}", grouped(height));
    let applied = tx.applied;
    let label = match applied {
        Some(applied) => {
            activity_contract::view::label(&tx.target, applied, &grouped(height), position)
        }
        None => say!(
            target_block_place,
            target = abi::shown_name(&tx.target),
            place
        ),
    };
    let color = applied.map(|applied| verdict(applied, theme).1);
    let says = words::signed_by(&view.signer_name(&tx.signer), spoken_ago(tx.time, app));
    let mark = div()
        .size(MARK)
        .flex_shrink_0()
        .children(color.map(|color| ran_mark(tx.place(), color)));
    row(ElementId::Name(id), label, says, theme)
        .child(mark)
        .child(
            div()
                .flex_1()
                .truncate()
                .child(abi::shown_name(&tx.target).to_owned()),
        )
        .child(signer(view, &tx.signer, theme))
        .child(mono(place).text_color(theme.muted))
}

fn ran_mark(place: TxPlace, color: Hsla) -> Stateful<Div> {
    let TxPlace { height, position } = place;
    let id = SharedString::from(format!("explorer-tx-mark-{height}-{position}"));
    div().id(id).size(MARK).flex_shrink_0().bg(color)
}

fn tx_list(list: Rows, of: TxList, count: usize) -> Rows {
    let (at, wanted) = (of.clone(), of.clone());
    list.ranged(
        count,
        move |view, index| view.place_at(&at, index).map(place_route),
        move |view, range| view.drew(&wanted, range),
        move |view, range, cx, theme| {
            range
                .map(|index| match view.shown_at(&of, index) {
                    Some(tx) => tx_row(view, &tx, cx, theme),
                    None => reading_row(index, theme),
                })
                .collect()
        },
    )
}

fn place_route(place: TxPlace) -> Route {
    Route::Tx {
        height: place.height,
        position: place.position,
        by: None,
    }
}

fn reading_row(index: usize, theme: &Theme) -> Stateful<Div> {
    let width = design::placeholder::title_at(index);
    let words = design::placeholder::line(design::POINTER.secondary, width, theme.surface_raised);
    div()
        .id(SharedString::from(format!("explorer-tx-reading-{index}")))
        .flex()
        .items_center()
        .w_full()
        .h(ROW_H)
        .px(design::space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .text_color(theme.muted)
        .aria_label(say!(reading_transaction).to_owned())
        .aria_selected(false)
        .child(design::placeholder::region("reading", say!(reading_transaction), words).flex_1())
}

fn shown_refused(
    view: &Explorer,
    of: &TxList,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    view.shown_failed(of)
        .map(|sentence| failed(&sentence, cx, theme, ladder))
}

fn tx_route(tx: &TxRow) -> Route {
    place_route(tx.place())
}

fn frame_rows(list: Rows, page: &OpenAccount) -> Rows {
    let number = page.number;
    let picked = frames_once(page.acted.rows());
    let route = |frame: &activity_contract::Frame| Route::Tx {
        height: frame.height,
        position: frame.position,
        by: Some(number),
    };
    let routes = picked.into_iter().map(route).collect();
    list.shown(routes, move |view, range, cx, theme| {
        let Some(page) = view.account_page(number) else {
            return Vec::new();
        };
        let page = page.get();
        let picked = frames_once(page.acted.rows());
        let rows = picked.get(range.start..range.end.min(picked.len()));
        let rows = rows.unwrap_or_default().iter();
        rows.map(|frame| frame_row(view, frame, cx, theme))
            .collect()
    })
}

fn newer(newer: Option<design::Newer>, cx: Cx, theme: &Theme, ladder: &Ladder) -> Option<Div> {
    let newer = newer?;
    let show = cx.listener(|view: &mut Explorer, press: &ClickEvent, window, cx| {
        view.show_newer(press, window, cx)
    });
    let names = ("explorer-newer", "transactions");
    Some(design::show_new(newer, names, ladder, theme, show))
}

fn read_older(view: &mut Explorer, cx: &mut Context<Explorer>) {
    if let Some(page) = &view.open_account {
        page.update(cx, |page, cx| page.acted.more(cx));
    }
}

fn frame_row(
    view: &Explorer,
    frame: &activity_contract::Frame,
    app: &App,
    theme: &Theme,
) -> Stateful<Div> {
    let (height, position) = (frame.height, frame.position);
    let id = tx_id(height, position);
    let (_, color, _) = verdict(frame.applied, theme);
    let label =
        activity_contract::view::label(&frame.target, frame.applied, &grouped(height), position);
    let says = words::signed_by(
        &view.signer_name(&frame.signer),
        spoken_ago(frame.time, app),
    );
    let mark = ran_mark(crate::account::place_of(frame), color);
    row(ElementId::Name(id), label, says, theme)
        .child(mark)
        .child(
            div()
                .flex_1()
                .truncate()
                .child(abi::shown_name(&frame.target).to_owned()),
        )
        .child(signer(view, &frame.signer, theme))
        .child(mono(grouped(height)).text_color(theme.muted))
        .child(
            aged(frame.time, ago)
                .w(AGE_W)
                .flex()
                .justify_end()
                .text_color(theme.muted),
        )
}

fn outcome(run: &Receipt, theme: &Theme) -> (&'static str, Hsla, Hsla) {
    let applied = matches!(run.outcome, Outcome::Applied { .. });
    verdict(applied, theme)
}

fn verdict(applied: bool, theme: &Theme) -> (&'static str, Hsla, Hsla) {
    let word = activity_contract::view::verdict(applied);
    if applied {
        (word, theme.success, theme.success_soft)
    } else {
        (word, theme.danger, theme.danger_soft)
    }
}

fn field(label: &str, value: impl IntoElement, theme: &Theme) -> impl IntoElement {
    design::fact(label.to_owned(), value, &design::POINTER, theme)
}

fn titled(kind: &str, title: String, theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .child(
            div()
                .child(kind.to_string())
                .text_size(design::text::CAPTION)
                .text_color(theme.muted),
        )
        .child(design::heading("explorer-title", title, 1, theme))
}

fn press(
    id: impl Into<SharedString>,
    label: &str,
    cx: Cx,
    theme: &Theme,
    pressed: impl Fn(&mut Explorer, &mut Window, &mut Context<Explorer>) + 'static,
) -> AnyElement {
    press_named(id, (label, label), cx, theme, pressed)
}

fn press_named(
    id: impl Into<SharedString>,
    (label, named): (&str, &str),
    cx: Cx,
    theme: &Theme,
    pressed: impl Fn(&mut Explorer, &mut Window, &mut Context<Explorer>) + 'static,
) -> AnyElement {
    let click = cx
        .listener(move |view: &mut Explorer, _: &ClickEvent, window, cx| pressed(view, window, cx));
    div()
        .id(id.into())
        .flex_shrink_0()
        .px(design::space::SM)
        .h(design::size::CONTROL)
        .flex()
        .items_center()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .text_size(design::text::SECONDARY)
        .text_color(theme.foreground)
        .hover(|s| s.bg(theme.hover))
        .role(Role::Button)
        .aria_label(named.to_owned())
        .focusable()
        .on_click(click)
        .consumes_click()
        .consumes_keys(["enter", "space"])
        .child(label.to_owned())
        .into_any_element()
}

fn copy_button(view: &Explorer, route: &Route, cx: Cx, theme: &Theme) -> Option<AnyElement> {
    let link = view.link(route)?;
    let copy = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
        view.copy(link.clone(), COPY_LINK, cx)
    });
    let answer = view.here.answers.of(COPY_LINK, cx);
    Some(
        design::button(COPY_LINK, say!(copy_link), &design::POINTER, theme, copy)
            .kind(design::Kind::Outline)
            .result(say!(link_copied), answer)
            .into_any_element(),
    )
}
