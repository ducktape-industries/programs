//! The reader's own two lists (`/shared/design/approval-lists.grida`), a tab each and a page at a
//! time as each is scrolled: the requests that wait for them and the answers they gave. A row
//! opens its request.
use std::ops::Range;

use approvals::{AnsweredRequest, Approval, PageRequest};
use view::design::{Ladder, Nav, Page, space};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use crate::{Requests, Tab, words};

type Rows<T> = (Vec<T>, Option<Vec<u8>>);

pub(crate) struct Lists {
    of: u64,
    waiting: Paged<Approval, Requests>,
    history: Paged<AnsweredRequest, Requests>,
}

impl Lists {
    pub(crate) fn read(reader: u64, cx: &mut Context<Requests>) -> Self {
        let host = cx.host();
        let waiting = Paged::new(
            move |cursor| waiting_page(host.clone(), reader, cursor),
            |view: &mut Requests| view.lists.as_mut().map(|lists| &mut lists.waiting),
            cx,
        );
        let host = cx.host();
        let history = Paged::new(
            move |cursor| history_page(host.clone(), reader, cursor),
            |view: &mut Requests| view.lists.as_mut().map(|lists| &mut lists.history),
            cx,
        );
        Lists {
            of: reader,
            waiting,
            history,
        }
    }

    pub(crate) fn of(&self) -> u64 {
        self.of
    }

    pub(crate) fn reread(&mut self, cx: &mut Context<Requests>) {
        self.waiting.reread(cx);
        self.history.reread(cx);
    }
}

async fn waiting_page(
    host: Host,
    signer: u64,
    cursor: Option<Vec<u8>>,
) -> Result<Rows<Approval>, Error> {
    let page = PageRequest {
        after: cursor,
        limit: None,
    };
    let asked = approvals::ask::Waiting { signer, page };
    let found = host.query(asked).await?;
    Ok((found.items, found.next))
}

async fn history_page(
    host: Host,
    signer: u64,
    cursor: Option<Vec<u8>>,
) -> Result<Rows<AnsweredRequest>, Error> {
    let page = PageRequest {
        after: cursor,
        limit: None,
    };
    let asked = approvals::ask::History { signer, page };
    let found = host.query(asked).await?;
    Ok((found.items, found.next))
}

pub(crate) fn page(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Page {
    let title = Requests::NAME;
    let page = design::page("approvals-page", title, Nav::Child, ladder, theme);
    let Some(lists) = view.lists.as_ref() else {
        return page.child(unsigned(view, ladder, theme));
    };
    let list = match view.tab {
        Tab::Waiting => waiting_list(lists, ladder, theme, cx),
        Tab::History => history_list(lists, ladder, theme, cx),
    };
    page.child(tabs(view, ladder, theme, cx)).child(list)
}

fn unsigned(view: &Requests, ladder: &Ladder, theme: &Theme) -> AnyElement {
    if view.chain.is_none() {
        return reading(theme);
    }
    design::empty_state(
        "approvals-unsigned",
        "check-circle",
        words::NO_READER,
        words::NO_READER_HINT,
        ladder,
        theme,
    )
    .into_any_element()
}

fn reading(theme: &Theme) -> AnyElement {
    div()
        .p(space::BLOCK)
        .child(design::waiting(
            "approvals-list-reading",
            words::READING,
            theme,
        ))
        .into_any_element()
}

fn tabs(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Stateful<Div> {
    let shown = view.tab;
    let at = Tab::ALL.iter().position(|it| *it == shown).unwrap_or(0);
    let moved = cx.processor(|view: &mut Requests, index: usize, _, cx| {
        if let Some(tab) = Tab::ALL.get(index) {
            view.pick_tab(*tab, cx);
        }
    });
    let bar = design::composite("approval-tabs", Role::TabList, words::TABS)
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(at, Tab::ALL.len())
        .on_move(moved)
        .build();
    let mut bar = design::strip(bar, ladder, theme);
    for tab in Tab::ALL {
        let selected = tab == shown;
        let pick =
            cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.pick_tab(tab, cx));
        let drawn = design::tab(tab.id(), tab.label(), selected, ladder, theme, pick);
        bar = bar.child(design::item(drawn, Role::Tab, selected));
    }
    bar
}

fn standing<T>(
    name: &'static str,
    rows: &Paged<T, Requests>,
    none: (&'static str, &'static str),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Option<AnyElement> {
    if let Some(refusal) = rows.failed() {
        let retry = cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.changed(cx));
        let why = design::sentence(refusal);
        let refused = design::refused(name, why, ladder, theme, retry);
        return Some(refused.into_any_element());
    }
    if rows.is_loading() {
        return Some(reading(theme));
    }
    if rows.count() > 0 {
        return None;
    }
    let (title, hint) = none;
    let id = format!("{name}-empty");
    let empty = design::empty_state(id, "check-circle", title, hint, ladder, theme);
    Some(empty.into_any_element())
}

fn waiting_list(
    lists: &Lists,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let rows = &lists.waiting;
    let none = (words::NONE_WAITING, words::NONE_WAITING_HINT);
    if let Some(shown) = standing("approval-waiting", rows, none, ladder, theme, cx) {
        return shown;
    }
    let (ladder, theme) = (*ladder, *theme);
    let paint = cx.processor(move |view: &mut Requests, range: Range<usize>, _, cx| {
        let Some(lists) = view.lists.as_mut() else {
            return Vec::new();
        };
        lists.waiting.show(range.clone(), cx);
        let held = lists.waiting.rows();
        range
            .map(|index| match held.get(index) {
                Some(row) => waiting_row(row, &ladder, &theme, cx),
                None => more_row("approval-waiting-more", &ladder, &theme),
            })
            .collect::<Vec<_>>()
    });
    uniform_list("approval-waiting", rows.count(), paint)
        .flex_1()
        .min_h(px(0.))
        .into_any_element()
}

fn history_list(
    lists: &Lists,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let rows = &lists.history;
    let none = (words::NONE_ANSWERED, words::NONE_ANSWERED_HINT);
    if let Some(shown) = standing("approval-history", rows, none, ladder, theme, cx) {
        return shown;
    }
    let (ladder, theme) = (*ladder, *theme);
    let paint = cx.processor(move |view: &mut Requests, range: Range<usize>, _, cx| {
        let Some(lists) = view.lists.as_mut() else {
            return Vec::new();
        };
        lists.history.show(range.clone(), cx);
        let held = lists.history.rows();
        range
            .map(|index| match held.get(index) {
                Some(row) => answered_row(row, &ladder, &theme, cx),
                None => more_row("approval-history-more", &ladder, &theme),
            })
            .collect::<Vec<_>>()
    });
    uniform_list("approval-history", rows.count(), paint)
        .flex_1()
        .min_h(px(0.))
        .into_any_element()
}

fn waiting_row(
    row: &Approval,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Requests>,
) -> Stateful<Div> {
    let id = format!("approval-waiting-{}", row.n);
    let title = design::row_title(row.why.clone(), ladder, theme);
    let caption = design::row_caption(words::asked_by(row.asker), ladder, theme);
    let element = design::row(id, ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::row_words(title).child(caption))
        .child(design::chevron(ladder, theme));
    opens(element, row.n, ladder, cx)
}

fn answered_row(
    row: &AnsweredRequest,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Requests>,
) -> Stateful<Div> {
    let (n, height) = (row.n, row.height);
    let id = format!("approval-answered-{n}-at-{height}");
    let answer_id = format!("approval-answer-{n}-at-{height}");
    let (word, tone) = words::answered(&row.answered);
    let answer = design::status(answer_id, word, tone, theme);
    let title = design::row_title(row.why.clone(), ladder, theme);
    let caption = design::row_caption(words::answered_at(row.asker, height), ladder, theme);
    let element = design::row(id, ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::row_words(title).child(caption))
        .child(answer.text_type(ladder.caption))
        .child(design::chevron(ladder, theme));
    opens(element, n, ladder, cx)
}

fn more_row(id: &'static str, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    design::row(id, ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::waiting("reading", words::READING, theme))
}

fn opens(row: Stateful<Div>, n: u64, ladder: &Ladder, cx: &Context<Requests>) -> Stateful<Div> {
    let pick = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.pick(n, cx));
    design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(words::open_request(n))
        .focusable()
        .on_click(pick)
}
