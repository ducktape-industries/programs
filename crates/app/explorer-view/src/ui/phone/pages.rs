//! Expo `src/network/explorer/pages.tsx`: the root's pages under the strip,
//! Overview, Blocks, Transactions and Accounts (Programs is
//! [`programs`]), and the Transactions page one program's page opens
//! ([`txs`]). Reads the window (`chain`), the status, the validators, the
//! accounts and what activity recorded for each; writes nothing but the
//! route a row opens.
use std::ops::Range;

use view::design::{Further, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::accounts::AccountList;
use crate::decode::{grouped, plural};
use crate::state::landed;
use crate::words::{self, unindexed};
use crate::{Cx, Explorer, Route, TxList};

use super::Look;
use super::parts::{
    Fact, Who, aside, block_lines, chevron, column, ends_with, facts, list_row, more_link, opens,
    quiet, refused, scroller, section, tail, title_and_caption, tx_line, tx_window,
};

const LATEST: usize = 12;
const LIST_ROWS: usize = 50;
const ACCOUNT_DOWN: Rems = design::rem(76.);

pub(super) fn body(view: &Explorer, cx: Cx, k: &Look) -> AnyElement {
    match view.pages.first() {
        Route::Blocks => chain_gate(view, cx, k).unwrap_or_else(|| blocks(view, cx, k)),
        Route::Transactions(_) => {
            chain_gate(view, cx, k).unwrap_or_else(|| transactions(view, None, cx, k))
        }
        Route::Accounts => accounts(view, cx, k),
        Route::Programs => super::programs::programs(view, cx, k),
        Route::Overview
        | Route::Block(_)
        | Route::Tx { .. }
        | Route::Account(_)
        | Route::Program(_) => chain_gate(view, cx, k).unwrap_or_else(|| overview(view, cx, k)),
    }
}

pub(super) fn chain_gate(view: &Explorer, cx: Cx, k: &Look) -> Option<AnyElement> {
    if !view.chain.blocks.is_empty() {
        return None;
    }
    Some(match &view.chain.failed {
        Some(sentence) => refused(sentence, cx, k),
        None => super::parts::waiting("explorer-loading", words::READING_CHAIN, k),
    })
}

fn held(view: &Explorer) -> u64 {
    view.chain.blocks.len() as u64
}

fn overview(view: &Explorer, cx: Cx, k: &Look) -> AnyElement {
    let txs = if view.chain.transactions() == 0 {
        quiet("explorer-no-txs", words::no_transactions_in(held(view)), k)
    } else {
        column(
            "explorer-latest-txs-list",
            (0..LATEST)
                .filter_map(|index| view.shown_at(&TxList::Window, index))
                .map(|tx| tx_line(view, &tx, Who::Signer, cx, k))
                .collect(),
        )
        .into_any_element()
    };
    let all_blocks = more_link(
        "explorer-all-blocks",
        words::ALL_BLOCKS,
        Route::Blocks,
        cx,
        k,
    );
    let all_txs = more_link(
        "explorer-all-txs",
        words::ALL_TRANSACTIONS,
        Route::Transactions(None),
        cx,
        k,
    );
    scroller("explorer-page")
        .child(facts("explorer-stats", figures(view), k))
        .child(section(
            "explorer-latest-blocks-heading",
            "Latest activity",
            Some(all_blocks),
            k,
        ))
        .child(column(
            "explorer-latest-blocks-list",
            block_lines(view, LATEST, cx, k),
        ))
        .child(section(
            "explorer-latest-txs-heading",
            "Latest transactions",
            Some(all_txs),
            k,
        ))
        .child(txs)
        .into_any_element()
}

fn figures(view: &Explorer) -> Vec<Fact> {
    let status = view.status.ready();
    let dash = || words::NO_VALUE.to_owned();
    let left = view.epoch_left();
    vec![
        Fact {
            key: "height",
            label: "Height",
            value: status.map_or_else(dash, |status| grouped(status.height)),
            caption: status.map(|status| words::block_every(status.block_time_ms)),
        },
        Fact {
            key: "epoch",
            label: "Epoch",
            value: status
                .filter(|_| left.is_some())
                .map_or_else(dash, |status| grouped(status.epoch)),
            caption: left.map(words::next_in),
        },
        Fact {
            key: "validators",
            label: "Validators",
            value: view
                .validators
                .ready()
                .map_or_else(dash, |keys| grouped(keys.len() as u64)),
            caption: None,
        },
        Fact {
            key: "accounts",
            label: "Accounts",
            value: view.counts.all().map_or_else(dash, grouped),
            caption: None,
        },
    ]
}

fn blocks(view: &Explorer, cx: Cx, k: &Look) -> AnyElement {
    let archive = view
        .chain
        .unlisted_below()
        .filter(|_| view.chain.complete)
        .map(|from| quiet("explorer-blocks-unindexed", unindexed(from), k));
    scroller("explorer-page")
        .child(section(
            "explorer-blocks-heading",
            "Blocks",
            Some(aside(words::last_blocks(held(view)), k)),
            k,
        ))
        .child(column(
            "explorer-blocks-list",
            block_lines(view, LIST_ROWS, cx, k),
        ))
        .children(archive)
        .into_any_element()
}

pub(super) fn transactions(view: &Explorer, program: Option<&str>, cx: Cx, k: &Look) -> AnyElement {
    let (of, title) = match program {
        Some(program) => (
            TxList::To(program.to_owned()),
            words::transactions_to(program),
        ),
        None => (TxList::Window, "Transactions".to_owned()),
    };
    let matching = view.shown_count(&of);
    let reading = matches!(&of, TxList::To(_)) && !view.shown_ended(&of);
    let count = match &of {
        TxList::To(_) => {
            let read = view.shown_read(&of) as u64;
            words::transactions_read(read, view.shown_ended(&of), held(view))
        }
        TxList::Block { .. } | TxList::Window => {
            words::transactions_in(matching as u64, held(view))
        }
    };
    let refusal = view
        .shown_failed(&of)
        .map(|sentence| refused(&sentence, cx, k));
    let list = match (matching, &refusal) {
        (0, Some(_)) => None,
        (0, None) => Some(quiet(
            "explorer-no-txs",
            words::no_transactions_in(held(view)),
            k,
        )),
        _ => Some(tx_window(
            view,
            "explorer-transactions-list",
            of,
            matching,
            Who::Signer,
            cx,
            k,
        )),
    };
    let count = match reading {
        true => {
            let line = div()
                .id("explorer-transactions-reading")
                .child(aside(count, k));
            design::reading(line, &k.theme).into_any_element()
        }
        false => aside(count, k),
    };
    div()
        .id("explorer-page")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(section("explorer-transactions-heading", title, None, k))
        .child(
            div()
                .id("explorer-transactions-count")
                .flex_none()
                .px(space::BLOCK)
                .pb(space::XXS)
                .text_type(k.ladder.caption)
                .text_color(k.theme.muted)
                .child(count),
        )
        .children(refusal)
        .children(list)
        .into_any_element()
}

fn accounts(view: &Explorer, cx: Cx, k: &Look) -> AnyElement {
    let list = view.account_list.as_ref().map(Entity::get);
    let listed = match list
        .as_ref()
        .map_or(Err(None), |list| landed(&list.accounts))
    {
        Ok(listed) => listed,
        Err(Some(refusal)) => return refused(&design::sentence(&refusal), cx, k),
        Err(None) => {
            return super::parts::waiting("explorer-accounts-loading", words::READING_ACCOUNTS, k);
        }
    };
    let counted = view.counts.all().map(words::tx_recorded);
    let counted = counted.map(|counted| aside(counted, k));
    let refusal = match listed.further() {
        Further::Refused(why) => Some(refused(&design::sentence(why), cx, k)),
        Further::Ended | Further::Offered | Further::Reading => None,
    };
    let reads_on = listed.goes_on() & refusal.is_none();
    let look = *k;
    let rows = uniform_list(
        "explorer-accounts-list",
        listed.rows().len() + usize::from(reads_on),
        cx.processor(move |view: &mut Explorer, range: Range<usize>, _, cx| {
            let Some(list) = view.account_list.as_ref().map(Entity::get) else {
                return Vec::new();
            };
            list.show(range.clone());
            let row = |index| match list.accounts.rows().get(index) {
                Some(account) => account_line(view, &list, account, cx, &look),
                None => account_row("explorer-accounts-more".into(), &look).child(
                    div()
                        .truncate()
                        .text_type(look.ladder.caption)
                        .text_color(look.theme.muted)
                        .child(words::READING_ACCOUNTS),
                ),
            };
            range.map(row).collect::<Vec<_>>()
        }),
    )
    .flex_1()
    .min_h_0()
    .pb(space::BLOCK);
    div()
        .id("explorer-page")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(section("explorer-accounts-heading", "Accounts", counted, k))
        .children(refusal)
        .child(rows)
        .into_any_element()
}

fn account_row(id: String, k: &Look) -> Stateful<Div> {
    list_row(SharedString::from(id), k)
        .when(k.ladder.narrow, |row| row.flex_nowrap().h(ACCOUNT_DOWN))
}

fn account_line(
    view: &Explorer,
    list: &AccountList,
    account: &identity_contract::Account,
    cx: Cx,
    k: &Look,
) -> Stateful<Div> {
    let number = account.number;
    let sent = list.sent_by(number);
    let about = format!(
        "#{number} · {} · {}",
        view.kind_of(account),
        plural(account.keys().len() as u64, "device", "devices")
    );
    let says = about.replace(" · ", ", ");
    let row = account_row(format!("explorer-account-{number}"), k);
    let row = opens(
        row,
        account.card.name.clone(),
        Route::Account(number),
        cx,
        k,
    )
    .aria_description(says)
    .child(design::lead(design::face(
        view.wearer(account),
        k.ladder.avatar,
        &k.theme,
    )));
    let words = title_and_caption(
        div().truncate().child(account.card.name.clone()),
        div()
            .truncate()
            .text_type(k.ladder.caption)
            .text_color(k.theme.muted)
            .child(about),
    );
    let sent = tail(
        sent.map_or_else(|| words::NO_COUNT.to_owned(), words::tx_count),
        k,
    );
    ends_with(row, words, sent, k).child(chevron(k))
}
