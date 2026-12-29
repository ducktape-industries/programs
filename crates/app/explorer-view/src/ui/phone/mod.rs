//! Expo `app/(tabs)/explorer/_layout.tsx`: Explorer under a finger, the
//! Expo app's screens word for word (mobile `app/(tabs)/explorer/**`,
//! `src/network/explorer/*`, `src/kit/*`), one file per screen; the root
//! picks this tree under a finger and where the desktop's does not fit
//! (`lib.rs`). The stack is the model's [`Explorer::pages`]: the root
//! ([`explorer`]) is the title row, the page strip and the page's list; a
//! block, a transaction, an account, what it sent one program, a program or a
//! program's transactions goes over the page it was opened from, Back popping one, and a sheet over
//! that; a link that opened nothing is a page of its own. Each file imports
//! what it draws with. Reads the stack, the open sheet and the note; writes
//! Back. The desktop's pages (`ui/*.rs`) are the other design: the reads,
//! routes, writes and words both draw from live outside `ui/`.
use view::design::Ladder;
use view::prelude::*;

use crate::state::{Linked, Sheet};
use crate::{Cx, Explorer, Note, Route};

mod account;
mod block;
mod explorer;
mod pages;
mod parts;
mod program;
mod programs;
mod send;
mod sent;
mod tx;
mod txs;
mod unlinked;

#[derive(Clone, Copy)]
struct Look {
    theme: Theme,
    ladder: Ladder,
    depth: usize,
    rem: Pixels,
}

pub(crate) fn render(view: &Explorer, ladder: Ladder, cx: Cx) -> AnyElement {
    let k = &Look {
        theme: *cx.global::<Theme>(),
        ladder,
        depth: view.pages.depth(),
        rem: cx.rem_size(),
    };
    let gone = match &view.here.note {
        Some(note @ Note::Unlinked(_)) => Some(unlinked::unlinked(note, cx, k)),
        Some(
            note @ Note::NoSuchHash {
                link: Some(link), ..
            },
        ) => Some(match link {
            Linked::Block => block::by_hash(note, cx, k),
            Linked::Tx => tx::by_hash(note, cx, k),
        }),
        _ => None,
    };
    let lost = gone.is_some();
    let page = gone.unwrap_or_else(|| match view.pages.top().clone() {
        Route::Block(height) => block::block(view, height, cx, k),
        Route::Tx {
            height,
            position,
            by,
        } => tx::tx(view, (TxPlace { height, position }, by), cx, k),
        Route::Account(number) => account::account(view, number, cx, k),
        Route::Sent { account, program } => sent::sent(view, account, &program, cx, k),
        Route::Program(name) => program::program(view, &name, cx, k),
        Route::Transactions(Some(name)) => txs::transactions(view, &name, cx, k),
        Route::Overview
        | Route::Blocks
        | Route::Transactions(None)
        | Route::Accounts
        | Route::Programs => explorer::root(view, cx, k),
    });
    let sheet = match &view.here.sheet {
        Some(Sheet::Add) => Some(programs::add_sheet(view, cx, k)),
        Some(Sheet::Program(name)) => programs::program_sheet(view, name, cx, k),
        None => match view.sending() {
            Some(sending) => Some(send::sheet(view, &sending.get(), cx, k)),
            None => super::form::sheet(view, cx, (&k.ladder, &k.theme)),
        },
    };
    let drawn = sheet.is_some();
    let back = (drawn || lost || view.visits.pops(view.pages.depth())).then(|| {
        cx.listener(move |view: &mut Explorer, _: &BackEvent, _, cx| {
            if drawn {
                view.close_sheet(cx)
            } else if lost {
                view.dismiss_note(cx)
            } else {
                view.leave_page(cx)
            }
        })
    });
    div()
        .id("explorer")
        .size_full()
        .flex()
        .flex_col()
        .bg(k.theme.background)
        .text_color(k.theme.foreground)
        .text_type(k.ladder.body)
        .child(page)
        .children(sheet)
        .when_some(back, |root, back| root.on_back(back))
        .into_any_element()
}

fn back(cx: Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(|view: &mut Explorer, _: &ClickEvent, window, cx| {
        view.step_back(cx);
        view.keys_to_the_page(window, cx);
    })
}

fn first_stop(route: &Route) -> &'static str {
    match route {
        Route::Block(_) => "explorer-block-back",
        Route::Tx { .. } => "explorer-tx-back",
        Route::Account(_) => "explorer-account-back",
        Route::Sent { .. } => "explorer-sent-back",
        Route::Program(_) => "explorer-program-back",
        Route::Transactions(Some(_)) => "explorer-program-transactions-back",
        Route::Overview => "explorer-tab-overview",
        Route::Blocks => "explorer-tab-blocks",
        Route::Transactions(None) => "explorer-tab-transactions",
        Route::Accounts => "explorer-tab-accounts",
        Route::Programs => "explorer-tab-programs",
    }
}

impl Explorer {
    fn go_in(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        self.go(route, cx);
        self.keys_to_the_page(window, cx);
    }

    fn keys_to_the_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !cx.touch() {
            window.focus(first_stop(self.pages.top()));
        }
    }
}
