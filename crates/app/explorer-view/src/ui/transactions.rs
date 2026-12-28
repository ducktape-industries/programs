//! The Transactions tab and one transaction.
use super::*;
use crate::decode::{amount, bytes_preview, clip, preview};
use crate::tx::OpenTx;
use view::design::Ladder;

// The window's transactions, newest first, or those sent to `program`, followed at the head as
// the Blocks tab is. While the window does not reach the chain's start, the line under the list
// says where the older ones are: their block's page, or a search for their hash.
pub(super) fn transactions(
    view: &Explorer,
    program: Option<String>,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let blocks = view.chain.blocks.len() as u64;
    let (of, title) = match &program {
        Some(program) => (TxList::To(program.clone()), words::transactions_to(program)),
        None => (TxList::Window, say!(transactions).into()),
    };
    let matching = view.shown_count(&of);
    let reading = view.shown_goes_on(&of);
    let counted = match &of {
        TxList::To(_) => {
            let read = view.shown_read(&of) as u64;
            words::transactions_read(read, view.shown_ended(&of), blocks)
        }
        TxList::Block { .. } | TxList::Window => {
            Some(words::transactions_in(matching as u64, blocks))
        }
    };
    let refused = shown_refused(view, &of, cx, theme, ladder);
    let list = rows("explorer-transactions-list", say!(transactions), view);
    let list = list.goes_on(reading | !view.chain.complete);
    let rows = (matching > 0).then(|| tx_list(list, of, matching).build(cx));
    let empty = ((matching == 0) & refused.is_none())
        .then(|| quiet("explorer-no-txs", words::no_transactions_in(blocks), theme));
    let count = count_read(
        counted.map(|counted| caption(counted, theme)),
        reading,
        theme,
    );
    let older = match view.chain.unlisted_below().filter(|_| view.chain.complete) {
        Some(from) => Some(quiet("explorer-txs-unindexed", unindexed(from), theme)),
        None => (!view.chain.complete & !reading).then(|| {
            quiet(
                "explorer-older-txs",
                say!(older_transactions_open_block_or),
                theme,
            )
        }),
    };
    div()
        .id("explorer-transactions")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            heading("explorer-transactions-heading", &title, count, theme)
                .mr(design::bar_room(ladder.touch)),
        )
        .children(refused)
        .children(rows)
        .children(empty)
        .children(older)
        .into_any_element()
}

pub(super) fn count_read(
    counted: Option<AnyElement>,
    reading: bool,
    theme: &Theme,
) -> Option<AnyElement> {
    let id = "explorer-transactions-reading";
    match (counted, reading) {
        (counted, false) => counted,
        (Some(counted), true) => {
            let line = div().id(id).child(counted);
            Some(design::spinner_after(line, theme).into_any_element())
        }
        (None, true) => {
            Some(design::reading(id, say!(reading_transactions), theme).into_any_element())
        }
    }
}

pub(super) fn tx(
    view: &Explorer,
    height: u64,
    position: u32,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let page = view.tx_page(TxPlace { height, position }).map(Entity::get);
    let Some((page, tx)) = page.as_deref().and_then(|page| Some((page, page.tx()?))) else {
        return match page.as_ref().map(|page| &page.read) {
            Some(Loadable::Ready(None) | Loadable::Reloading(None, _)) => empty_state(
                "explorer-no-tx",
                "search-x",
                say!(transaction_not_found),
                words::no_transaction_at(height, position),
                ladder,
                theme,
            )
            .into_any_element(),
            Some(Loadable::Failed(refusal)) => {
                failed(&design::sentence(refusal), cx, theme, ladder)
            }
            None
            | Some(
                Loadable::Idle
                | Loadable::Loading(_)
                | Loadable::Ready(Some(_))
                | Loadable::Reloading(Some(_), _),
            ) => page_to_come(
                "explorer-tx-loading",
                say!(reading_transaction),
                theme,
                ladder,
            ),
        };
    };
    let code = view
        .runs(&tx.target)
        .map(|entry| short(entry.code.digest()));
    let program = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(program(view, &tx.target, cx, theme))
        .children(code.map(|code| mono(say!(code_code, code)).text_color(theme.muted)));
    let look = (&design::POINTER, theme);
    let title = clip(&tx.title());
    let copy = copy_button(view, &Route::Tx { height, position }, cx, theme);
    div()
        .id("explorer-tx")
        .child(
            div()
                .flex()
                .items_center()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex_1()
                        .child(titled(say!(transaction), title, theme)),
                )
                .children(copy.map(|copy| div().px(design::space::BLOCK).child(copy))),
        )
        .child(
            design::section(theme)
                .gap(design::space::XXS)
                .child(field(
                    say!(block),
                    link(
                        view,
                        "explorer-tx-block".into(),
                        words::in_block(tx.height),
                        Route::Block(tx.height),
                        cx,
                        theme,
                    ),
                    theme,
                ))
                .children(tx.receipt.as_ref().map(|run| {
                    field(
                        say!(status),
                        status(run, "explorer-tx", theme, ladder),
                        theme,
                    )
                }))
                .child(field(
                    say!(hash),
                    hash(
                        view,
                        ("explorer-tx-hash", say!(hash_in_text)),
                        &tx.hash,
                        cx,
                        look,
                    ),
                    theme,
                ))
                .child(field(say!(from), from(view, page, tx, cx, theme), theme))
                .child(field(say!(program), program, theme))
                .child(field(
                    say!(anchor),
                    link(
                        view,
                        "explorer-tx-anchor".into(),
                        words::block(tx.anchor),
                        Route::Block(tx.anchor),
                        cx,
                        theme,
                    ),
                    theme,
                ))
                .child(field(
                    say!(time),
                    div()
                        .flex()
                        .gap(design::space::SM)
                        .child(date(tx.time))
                        .child(aged(tx.time, words::age).text_color(theme.muted)),
                    theme,
                )),
        )
        .child(div().h(design::space::LG))
        .children(operation(view, tx, cx, theme, ladder))
        .children(
            tx.receipt
                .as_ref()
                .and_then(|run| messages(run, theme, ladder)),
        )
        .into_any_element()
}

fn program(view: &Explorer, target: &str, cx: Cx, theme: &Theme) -> AnyElement {
    let shown = abi::shown_name(target).to_owned();
    match view.runs(target) {
        Some(_) => {
            let route = Route::Program(target.to_owned());
            link(view, "explorer-tx-program".into(), shown, route, cx, theme).into_any_element()
        }
        None => mono(shown).into_any_element(),
    }
}

fn status(run: &Receipt, id: &str, theme: &Theme, ladder: &Ladder) -> Div {
    let (word, color, soft) = outcome(run, theme);
    let refusal = match &run.outcome {
        Outcome::Applied { .. } => None,
        Outcome::Rejected(refusal) => Some(refusal),
    };
    let refusal = refusal.map(|refusal| {
        div()
            .flex()
            .gap(design::space::SM)
            .flex_1()
            .min_w_0()
            .child(div().min_w_0().child(refusal.message.clone()))
            .child(
                mono(refusal.code.clone())
                    .flex_none()
                    .text_color(theme.muted),
            )
    });
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .flex_1()
        .min_w_0()
        .child(design::badge(
            format!("{id}-status"),
            word,
            ladder,
            color,
            soft,
        ))
        .children(refusal)
}

fn messages(run: &Receipt, theme: &Theme, ladder: &Ladder) -> Option<impl IntoElement> {
    if run.nested.is_empty() {
        return None;
    }
    let mut rows = Vec::new();
    nested(&run.nested, 0, "explorer-run", theme, ladder, &mut rows);
    Some(
        div()
            .child(
                div()
                    .id("explorer-messages-heading")
                    .px(design::space::BLOCK)
                    .py(design::space::SM)
                    .text_size(design::text::SECTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .role(Role::Heading)
                    .aria_level(2)
                    .child(say!(messages)),
            )
            .child(
                div()
                    .id("explorer-messages")
                    .mx(design::space::BLOCK)
                    .mb(design::space::LG)
                    .children(rows),
            ),
    )
}

fn nested(
    runs: &[Receipt],
    depth: usize,
    at: &str,
    theme: &Theme,
    ladder: &Ladder,
    rows: &mut Vec<AnyElement>,
) {
    for (index, run) in runs.iter().enumerate() {
        let id = format!("{at}-{index}");
        rows.push(
            div()
                .flex()
                .items_center()
                .gap(design::space::LG)
                .min_h(ROW_H)
                .pl(NEST_W * depth as f32)
                .border_b_1()
                .border_color(theme.border)
                .child(mono(abi::shown_name(&run.program).to_owned()).flex_shrink_0())
                .child(status(run, &id, theme, ladder))
                .into_any_element(),
        );
        nested(&run.nested, depth + 1, &id, theme, ladder, rows);
    }
}

fn from(view: &Explorer, page: &OpenTx, tx: &TxRow, cx: Cx, theme: &Theme) -> Div {
    let look = (&design::POINTER, theme);
    let number = match view.holder(&tx.signer) {
        Holder::Account(number) => number,
        Holder::Coming => return div(),
        Holder::Nobody => {
            return hash(
                view,
                ("explorer-from-key", say!(key_in_text)),
                &tx.signer,
                cx,
                look,
            );
        }
    };
    let face = design::face(view.signer(&tx.signer), design::size::AVATAR, theme);
    let key = words::key_line(number, page.signer(), &tx.signer);
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(face)
        .child(
            link(
                view,
                "explorer-from".into(),
                view.name_of(number),
                Route::Account(number),
                cx,
                theme,
            )
            .aria_label(view.spoken(number)),
        )
        .child(mono(key).text_color(theme.muted))
}

fn operation(view: &Explorer, tx: &TxRow, cx: Cx, theme: &Theme, ladder: &Ladder) -> Option<Div> {
    let heading = div()
        .id("explorer-operation-heading")
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_size(design::text::SECTION)
        .font_weight(FontWeight::SEMIBOLD)
        .role(Role::Heading)
        .aria_level(2)
        .child(say!(operation));
    let Some(op) = tx.op() else {
        let reading = facts_to_come(
            "explorer-operation-loading",
            say!(reading_operation),
            theme,
            ladder,
        );
        return Some(div().child(heading).child(reading));
    };
    if op.fields.is_empty() {
        return None;
    }
    let fields: Vec<AnyElement> = op
        .fields
        .iter()
        .enumerate()
        .map(|(index, part)| {
            described_field(view, part, &index.to_string(), cx, theme).into_any_element()
        })
        .collect();
    let fields = div()
        .id("explorer-operation")
        .mx(design::space::BLOCK)
        .mb(design::space::LG)
        .p(design::space::LG)
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .children(fields);
    Some(div().child(heading).child(fields))
}

pub(super) fn described_field(
    view: &Explorer,
    shown: &Field,
    at: &str,
    cx: Cx,
    theme: &Theme,
) -> Div {
    let label = mono(shown.label.clone())
        .id(SharedString::from(format!("explorer-label-{at}")))
        .min_w(design::widths::LABEL)
        .max_w(view::relative(0.5))
        .whitespace_normal()
        .flex_shrink_0()
        .text_color(theme.muted);
    div()
        .flex()
        .items_center()
        .gap(design::space::LG)
        .child(label)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(value(view, &shown.value, at, cx, theme)),
        )
}

pub(super) fn value(view: &Explorer, shown: &Value, at: &str, cx: Cx, theme: &Theme) -> AnyElement {
    let look = (&design::POINTER, theme);
    let named = |what| (format!("explorer-value-{at}"), what);
    match shown {
        Value::Text(text) => div().child(clip(text)).into_any_element(),
        Value::Account(number) => account(view, *number, at, cx, theme),
        Value::Key(key) => match view.holder(key) {
            Holder::Account(holder) => account(view, holder, at, cx, theme),
            Holder::Coming => div().into_any_element(),
            Holder::Nobody => short_hash(view, named("key"), key, cx, look).into_any_element(),
        },
        Value::Program(name) => match view.runs(name) {
            Some(_) => link(
                view,
                format!("explorer-value-{at}"),
                name.clone(),
                Route::Program(name.clone()),
                cx,
                theme,
            )
            .into_any_element(),
            None => mono(name.clone()).into_any_element(),
        },
        Value::Hash(bytes) => short_hash(view, named("hash"), bytes, cx, look).into_any_element(),
        Value::Amount { value, decimals } => mono(amount(*value, *decimals)).into_any_element(),
        Value::Time(millis) => mono(date(*millis)).into_any_element(),
        Value::Bytes { len, preview: head } => mono(preview(*len, head)).into_any_element(),
        Value::Op { op, .. } => mono(bytes_preview(op)).into_any_element(),
        Value::Item { said, .. } => div().child(clip(said)).into_any_element(),
        Value::List(items) => div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::MD)
            .children(
                items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| value(view, item, &format!("{at}-{index}"), cx, theme)),
            )
            .into_any_element(),
    }
}

fn account(view: &Explorer, number: u64, at: &str, cx: Cx, theme: &Theme) -> AnyElement {
    let wearer = view.accounts.faces().of(number);
    let face = design::face(wearer, design::size::AVATAR_SM, theme);
    let shown = view.name_of(number);
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(face)
        .child(
            link(
                view,
                format!("explorer-value-{at}"),
                shown,
                Route::Account(number),
                cx,
                theme,
            )
            .aria_label(view.spoken(number)),
        )
        .child(mono(format!("#{number}")).text_color(theme.muted))
        .into_any_element()
}
