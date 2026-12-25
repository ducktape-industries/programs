//! Expo `app/(tabs)/explorer/block/[height].tsx`: one block over the root.
//! Its hash, parent, time, proposer and epoch, the steps to the blocks
//! either side, its transactions. Reads the block from the window, or the
//! one the node was asked for (`block_page`), the validators and the head;
//! writes the route (a step, a row, a link).
use view::design::space;
use view::prelude::*;
use view::{Div, Stateful};

use crate::decode::grouped;
use crate::ui::{hash, proposer_key, short_hash};
use crate::words::{self, unindexed};
use crate::{BlockRow, Cx, Explorer, Note, Route, TxList};

use super::Look;
use super::parts::{
    Press, Who, aside, copy_link, data, empty, gone, key_value, linked, over, quiet, refused,
    section, small, time_and_age, tx_window,
};

const LIST_DOWN: Pixels = px(260.);

pub(super) fn block(view: &Explorer, height: u64, cx: Cx, k: &Look) -> AnyElement {
    let copy = copy_link(view, &Route::Block(height), cx, k);
    let page = over("explorer-block", words::block(height), view, cx, k);
    let page = match copy {
        Some(copy) => page.trailing(copy),
        None => page,
    };
    let body = match view.block(height) {
        Some(block) => found(view, &block, cx, k),
        None => missing(view, height, cx, k),
    };
    page.child(body).into_any_element()
}

pub(super) fn by_hash(note: &Note, cx: Cx, k: &Look) -> AnyElement {
    gone(
        "explorer-block-unfound",
        "Block",
        "search-x",
        "Not found",
        note,
        cx,
        k,
    )
}

fn missing(view: &Explorer, height: u64, cx: Cx, k: &Look) -> AnyElement {
    let page = view.block_page(height).map(Entity::get);
    match page.as_ref().map(|page| &page.read) {
        Some(Loadable::Ready(None) | Loadable::Reloading(None, _)) => {
            let unlisted = view.chain.unlisted_below().filter(|from| height < *from);
            let why = match unlisted {
                Some(from) => unindexed(from),
                None => words::NO_BLOCK_HERE.into(),
            };
            let title = words::no_block(height);
            empty("explorer-no-block", "blocks", title, why, k)
        }
        Some(Loadable::Failed(refusal)) => refused(&design::sentence(refusal), cx, k),
        None
        | Some(
            Loadable::Idle
            | Loadable::Loading(_)
            | Loadable::Ready(Some(_))
            | Loadable::Reloading(Some(_), _),
        ) => super::parts::waiting("explorer-block-loading", words::READING_BLOCK, k),
    }
}

fn found(view: &Explorer, block: &BlockRow, cx: Cx, k: &Look) -> AnyElement {
    let now = view.now();
    let count = block.txs;
    let of = TxList::Block {
        height: block.height,
        count,
    };
    let refusal = view
        .shown_failed(&of)
        .map(|sentence| refused(&sentence, cx, k));
    let list = match count {
        0 => quiet("explorer-block-empty", words::NO_BLOCK_TRANSACTIONS, k),
        _ => tx_window(view, "explorer-block-txs", of, count, Who::Signer, cx, k),
    };
    let list = match k.ladder.narrow {
        true => div()
            .flex_none()
            .h(LIST_DOWN)
            .flex()
            .flex_col()
            .child(list)
            .into_any_element(),
        false => list,
    };
    div()
        .id("explorer-page")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .when(k.ladder.narrow, Stateful::overflow_y_scroll)
        .child(key_value(
            "explorer-field-hash",
            "Hash",
            hash(
                view,
                ("block-hash", "hash"),
                &block.id,
                cx,
                (&k.ladder, &k.theme),
            ),
            k,
        ))
        .child(key_value(
            "explorer-field-parent",
            "Parent",
            parent(view, block, cx, k),
            k,
        ))
        .child(key_value(
            "explorer-field-time",
            "Time",
            time_and_age(block.time, now, k),
            k,
        ))
        .children(proposer(view, block, cx, k))
        .child(key_value(
            "explorer-field-epoch",
            "Epoch",
            data(grouped(block.epoch)),
            k,
        ))
        .child(steps(view, block.height, cx, k))
        .child(section(
            "explorer-block-txs-heading",
            "Transactions",
            Some(aside(grouped(count as u64), k)),
            k,
        ))
        .children(refusal)
        .child(list)
        .into_any_element()
}

fn parent(view: &Explorer, block: &BlockRow, cx: Cx, k: &Look) -> Div {
    let (named, look) = ("parent-hash".to_owned(), (&k.ladder, &k.theme));
    let hash = short_hash(view, (named, "parent hash"), &block.parent, cx, look);
    let hash = hash.text_color(k.theme.muted);
    let Some(previous) = block.height.checked_sub(1) else {
        return hash;
    };
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(design::space::SM)
        .child(
            linked(
                "explorer-parent",
                grouped(previous),
                Route::Block(previous),
                cx,
                k,
            )
            .font_family(design::fonts::FAMILY_MONO),
        )
        .child(hash)
}

fn proposer(view: &Explorer, block: &BlockRow, cx: Cx, k: &Look) -> Option<Stateful<Div>> {
    let key = block.proposer.as_ref()?;
    let look = (&k.ladder, &k.theme);
    let place = view
        .validators
        .ready()
        .and_then(|keys| keys.iter().position(|seated| seated == key));
    let value = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(design::space::SM)
        .child(data(words::validator(place)))
        .child(proposer_key(view, key, cx, look).text_color(k.theme.muted));
    Some(key_value("explorer-field-proposer", "Proposer", value, k))
}

fn steps(view: &Explorer, height: u64, cx: Cx, k: &Look) -> Div {
    let previous = height.checked_sub(1);
    let next = (height < view.tip()).then_some(height + 1);
    let step = |id: &'static str, label: String, to: Option<u64>| {
        let press = to.map(|to| -> Press {
            Box::new(
                cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| view.step(to, cx)),
            )
        });
        small(id, (label.clone(), label), design::Kind::Outline, press, k)
    };
    let back_label = words::step_back(previous);
    let on_label = words::step_on(height + 1);
    div()
        .flex()
        .flex_wrap()
        .gap(space::SM)
        .p(space::BLOCK)
        .child(step("explorer-previous", back_label, previous))
        .child(step("explorer-next", on_label, next))
}
