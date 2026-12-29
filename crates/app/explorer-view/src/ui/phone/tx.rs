//! Expo `app/(tabs)/explorer/tx/[hash].tsx`, board `10-transaction`: one
//! transaction over the root. Where it sits and how it ran, its hash, who
//! sent it to what, its anchor and time; its op in its program's words;
//! the runs its messages caused. Reads the transaction's page (`OpenTx`), the
//! accounts and the programs role; writes the route (a link).
use activity_contract::Sent;
use view::accounts::Holder;
use view::design::space;
use view::prelude::*;
use view::{Div, Stateful};

use crate::decode::{amount, bytes_preview, clip, date, grouped, preview, short};
use crate::tx::{Known, OpenTx};
use crate::ui::{hash, short_hash};
use crate::words;
use crate::{Cx, Explorer, Note, Route, TxRow};

use super::Look;
use super::parts::{
    Tone, copy_link, data, empty, gone, key_value, linked, linked_as, over, quiet, refused,
    scroller, section, time_and_age,
};

const NEST_STEP: Pixels = px(16.);

pub(super) fn tx(
    view: &Explorer,
    (place, by): (TxPlace, Option<u64>),
    cx: Cx,
    k: &Look,
) -> AnyElement {
    let opened = view.tx_page(place, by).map(Entity::get);
    let known = opened.as_ref().map_or(Known::ToCome, |page| page.known());
    let page = over("explorer-tx", say!(transaction), view, cx, k);
    let (caption, body) = match (&known, &opened) {
        (Known::Whole(tx), Some(opened)) => {
            let program = abi::shown_name(&tx.target);
            let caption = match tx.op().and(tx.did()) {
                Some(did) => format!("{program} · {}", clip(&did)),
                None => program.to_owned(),
            };
            (caption, found(view, opened, tx, cx, k))
        }
        (Known::Recorded { by, sent }, _) => {
            let caption = view::described::untold(&sent.program);
            (caption, recorded(view, (*by, *sent), cx, k))
        }
        _ => {
            let body = missing(view, &known, place, cx, k);
            return page.child(body).into_any_element();
        }
    };
    let TxPlace { height, position } = place;
    let route = Route::Tx {
        height,
        position,
        by,
    };
    let page = page.caption(caption);
    let page = match copy_link(view, &route, cx, k) {
        Some(copy) => page.trailing(copy),
        None => page,
    };
    page.child(body).into_any_element()
}

pub(super) fn by_hash(note: &Note, cx: Cx, k: &Look) -> AnyElement {
    let heading = say!(transaction_not_found);
    gone(
        "explorer-tx-unfound",
        say!(transaction),
        "search-x",
        heading,
        note,
        cx,
        k,
    )
}

fn missing(view: &Explorer, known: &Known<'_>, place: TxPlace, cx: Cx, k: &Look) -> AnyElement {
    match known {
        Known::Nothing => {
            let (title, body) = words::absent_transaction(place, view.chain.unlisted_below());
            empty("explorer-no-tx", "search-x", title, body, k)
        }
        Known::Refused(refusal) => refused(&design::sentence(refusal), cx, k),
        Known::ToCome | Known::Whole(_) | Known::Recorded { .. } => crate::ui::page_to_come(
            "explorer-tx-loading",
            say!(reading_transaction),
            &k.theme,
            &k.ladder,
        ),
    }
}

fn recorded(view: &Explorer, (by, sent): (u64, &Sent), cx: Cx, k: &Look) -> AnyElement {
    scroller("explorer-page")
        .child(key_value(
            "explorer-field-block",
            say!(block),
            data(grouped(sent.height)),
            k,
        ))
        .child(key_value(
            "explorer-field-status",
            say!(status),
            div()
                .flex()
                .child(ran("explorer-tx-status", sent.applied, k)),
            k,
        ))
        .child(key_value(
            "explorer-field-from",
            say!(from),
            account_value(view, by, "from", cx, k),
            k,
        ))
        .child(key_value(
            "explorer-field-program",
            say!(program),
            program(view, &sent.program, cx, k),
            k,
        ))
        .child(key_value(
            "explorer-field-time",
            say!(time),
            time_and_age(sent.time, k),
            k,
        ))
        .child(quiet(
            "explorer-tx-recorded",
            say!(older_transaction_is_kept_as),
            k,
        ))
        .into_any_element()
}

fn ran(id: &str, applied: bool, k: &Look) -> Stateful<Div> {
    let tone = Tone::of_run(applied);
    design::badge(
        SharedString::from(id.to_owned()),
        activity_contract::view::verdict(applied),
        &k.ladder,
        tone.ink(&k.theme),
        tone.ground(&k.theme),
    )
}

fn found(view: &Explorer, page: &OpenTx, tx: &TxRow, cx: Cx, k: &Look) -> AnyElement {
    let block = linked(
        "explorer-tx-block",
        words::in_block(tx.height),
        Route::Block(tx.height),
        cx,
        k,
    );
    let anchor = linked(
        "explorer-tx-anchor",
        words::block(tx.anchor),
        Route::Block(tx.anchor),
        cx,
        k,
    );
    let status = tx.receipt.as_ref().map(|run| {
        key_value(
            "explorer-field-status",
            say!(status),
            status(run, "explorer-tx", k),
            k,
        )
    });
    scroller("explorer-page")
        .child(key_value("explorer-field-block", say!(block), block, k))
        .children(status)
        .child(key_value(
            "explorer-field-hash",
            say!(hash),
            hash(
                view,
                ("tx-hash", say!(hash_in_text)),
                &tx.hash,
                cx,
                (&k.ladder, &k.theme),
            ),
            k,
        ))
        .child(key_value(
            "explorer-field-from",
            say!(from),
            from(view, page, tx, cx, k),
            k,
        ))
        .child(key_value(
            "explorer-field-program",
            say!(program),
            program(view, &tx.target, cx, k),
            k,
        ))
        .child(key_value("explorer-field-anchor", say!(anchor), anchor, k))
        .child(key_value(
            "explorer-field-time",
            say!(time),
            time_and_age(tx.time, k),
            k,
        ))
        .children(operation(view, tx, cx, k))
        .children(messages(tx, k))
        .into_any_element()
}

fn program(view: &Explorer, target: &str, cx: Cx, k: &Look) -> Div {
    let runs = view.runs(target);
    let code = runs.map(|entry| {
        data(say!(code_code, code = short(entry.code.digest()))).text_color(k.theme.muted)
    });
    let shown = abi::shown_name(target).to_owned();
    let named = match runs {
        Some(_) => {
            let route = Route::Program(target.to_owned());
            linked("explorer-tx-program", shown, route, cx, k)
        }
        None => data(shown),
    };
    div()
        .flex()
        .flex_col()
        .items_start()
        .child(named)
        .children(code)
}

fn status(run: &Receipt, id: &str, k: &Look) -> Div {
    let refusal = match &run.outcome {
        Outcome::Applied { .. } => None,
        Outcome::Rejected(refusal) => Some(refusal),
    };
    let badge = ran(&format!("{id}-status"), refusal.is_none(), k);
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(space::XXS)
        .child(badge)
        .children(refusal.map(|refusal| div().child(refusal.message.clone())))
        .children(refusal.map(|refusal| {
            data(refusal.code.clone())
                .text_type(k.ladder.caption)
                .text_color(k.theme.muted)
        }))
}

fn messages(tx: &TxRow, k: &Look) -> Option<Div> {
    let run = tx.receipt.as_ref().filter(|run| !run.nested.is_empty())?;
    let mut lines = Vec::new();
    nested(&run.nested, 0, "explorer-run", k, &mut lines);
    Some(
        div()
            .child(section(
                "explorer-messages-heading",
                say!(messages),
                None,
                k,
            ))
            .child(
                div()
                    .id("explorer-messages")
                    .px(space::BLOCK)
                    .pb(space::LG)
                    .children(lines),
            ),
    )
}

fn nested(runs: &[Receipt], depth: usize, at: &str, k: &Look, lines: &mut Vec<AnyElement>) {
    for (index, run) in runs.iter().enumerate() {
        let id = format!("{at}-{index}");
        lines.push(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .gap_x(space::SM)
                .min_h(k.ladder.row)
                .pl(NEST_STEP * depth as f32)
                .child(
                    data(abi::shown_name(&run.program).to_owned())
                        .text_type(k.ladder.small)
                        .flex_none(),
                )
                .child(status(run, &id, k))
                .into_any_element(),
        );
        nested(&run.nested, depth + 1, &id, k, lines);
    }
}

fn from(view: &Explorer, page: &OpenTx, tx: &TxRow, cx: Cx, k: &Look) -> Div {
    let number = match view.holder(&tx.signer) {
        Holder::Account(number) => number,
        Holder::Coming => return div(),
        Holder::Nobody => return data(abi::hex(&tx.signer)),
    };
    let which = words::key_line(number, page.signer(), &tx.signer);
    let face = design::face(view.signer(&tx.signer), k.ladder.avatar_inline, &k.theme);
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(face)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_start()
                .child(linked_as(
                    "explorer-from",
                    view.name_of(number),
                    view.spoken(number),
                    Route::Account(number),
                    cx,
                    k,
                ))
                .child(
                    data(which)
                        .text_type(k.ladder.caption)
                        .text_color(k.theme.muted),
                ),
        )
}

fn operation(view: &Explorer, tx: &TxRow, cx: Cx, k: &Look) -> Option<Div> {
    let part = div().flex_none();
    let heading = section("explorer-operation-heading", say!(operation), None, k);
    let Some(op) = tx.op() else {
        let id = "explorer-operation-loading";
        let heading = heading.aria_busy(true).motion(design::shows_if_it_lasts());
        return Some(part.child(heading).child(crate::ui::facts_to_come(
            id,
            say!(reading_operation),
            &k.theme,
            &k.ladder,
        )));
    };
    if op.fields.is_empty() {
        return None;
    }
    let fields = op.fields.iter().enumerate().map(|(index, field)| {
        div()
            .flex()
            .flex_wrap()
            .gap_x(space::LG)
            .child(
                data(field.label.clone())
                    .w(design::widths::LABEL)
                    .flex_none()
                    .text_color(k.theme.muted),
            )
            .child(design::room(div(), design::widths::LABEL).child(value(
                view,
                &field.value,
                &index.to_string(),
                cx,
                k,
            )))
    });
    let fields = div()
        .id("explorer-operation")
        .flex_none()
        .mx(space::BLOCK)
        .mb(space::LG)
        .p(space::LG)
        .flex()
        .flex_col()
        .gap(space::SM)
        .bg(k.theme.surface)
        .text_type(k.ladder.small)
        .children(fields);
    Some(part.child(heading).child(fields))
}

pub(super) fn value(view: &Explorer, shown: &Value, at: &str, cx: Cx, k: &Look) -> AnyElement {
    let look = (&k.ladder, &k.theme);
    let named = |what| (format!("explorer-value-{at}"), what);
    match shown {
        Value::Text(text) => div().child(clip(text)).into_any_element(),
        Value::Account(number) => account_value(view, *number, at, cx, k),
        Value::Key(key) => match view.holder(key) {
            Holder::Account(holder) => account_value(view, holder, at, cx, k),
            Holder::Coming => div().into_any_element(),
            Holder::Nobody => short_hash(view, named("key"), key, cx, look).into_any_element(),
        },
        Value::Program(name) => match view.runs(name) {
            Some(_) => linked(
                format!("explorer-value-{at}"),
                name.clone(),
                Route::Program(name.clone()),
                cx,
                k,
            )
            .font_family(design::fonts::FAMILY_MONO)
            .into_any_element(),
            None => data(name.clone()).into_any_element(),
        },
        Value::Hash(bytes) => short_hash(view, named("hash"), bytes, cx, look).into_any_element(),
        Value::Amount { value, decimals } => data(amount(*value, *decimals)).into_any_element(),
        Value::Time(millis) => data(date(*millis)).into_any_element(),
        Value::Bytes { len, preview: head } => data(preview(*len, head)).into_any_element(),
        Value::Op { op, .. } => data(bytes_preview(op)).into_any_element(),
        Value::Item { said, .. } => div().child(clip(said)).into_any_element(),
        Value::List(items) => div()
            .flex()
            .flex_wrap()
            .gap(space::MD)
            .children(
                items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| value(view, item, &format!("{at}-{index}"), cx, k)),
            )
            .into_any_element(),
    }
}

fn account_value(view: &Explorer, number: u64, at: &str, cx: Cx, k: &Look) -> AnyElement {
    let wearer = view.accounts.faces().of(number);
    let face = design::face(wearer, k.ladder.avatar_inline, &k.theme);
    let shown = view.name_of(number);
    div()
        .flex()
        .items_center()
        .gap(space::XS)
        .child(face)
        .child(linked_as(
            format!("explorer-value-{at}"),
            shown,
            view.spoken(number),
            Route::Account(number),
            cx,
            k,
        ))
        .child(data(format!("#{number}")).text_color(k.theme.muted))
        .into_any_element()
}
