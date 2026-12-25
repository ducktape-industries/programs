//! The Blocks tab and one block.
use super::*;
use view::design::Ladder;

pub(super) fn blocks(view: &Explorer, cx: Cx, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let held = view.chain.blocks.len() as u64;
    let list = rows("explorer-blocks-list", "Blocks", view).goes_on(!view.chain.complete);
    let list = block_lines(list, view, view.chain.blocks.len());
    let unlisted = view
        .chain
        .unlisted_below()
        .filter(|_| view.chain.complete)
        .map(|from| quiet("explorer-blocks-unindexed", unindexed(from), theme));
    div()
        .id("explorer-blocks")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            heading(
                "explorer-blocks-heading",
                "Blocks",
                Some(caption(words::last_blocks(held), theme)),
                theme,
            )
            .mr(design::bar_room(ladder.touch)),
        )
        .child(list.build(cx))
        .children(unlisted)
        .into_any_element()
}

pub(super) fn block(
    view: &Explorer,
    height: u64,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(block) = view.block(height) else {
        let page = view.block_page(height).map(Entity::get);
        return match page.as_ref().map(|page| &page.read) {
            Some(Loadable::Ready(None) | Loadable::Reloading(None, _)) => {
                let unlisted = view.chain.unlisted_below().filter(|from| height < *from);
                let why = match unlisted {
                    Some(from) => unindexed(from),
                    None => words::NO_BLOCK_HERE.into(),
                };
                empty_state(
                    "explorer-no-block",
                    "blocks",
                    words::no_block(height),
                    why,
                    ladder,
                    theme,
                )
                .into_any_element()
            }
            Some(Loadable::Failed(refusal)) => {
                failed(&design::sentence(refusal), cx, theme, ladder)
            }
            None
            | Some(
                Loadable::Idle
                | Loadable::Loading(_)
                | Loadable::Ready(Some(_))
                | Loadable::Reloading(Some(_), _),
            ) => waiting("explorer-block-loading", words::READING_BLOCK, theme),
        };
    };
    let now = view.now();
    let look = (&design::POINTER, theme);
    let count = block.txs;
    let empty =
        (count == 0).then(|| quiet("explorer-block-empty", words::NO_BLOCK_TRANSACTIONS, theme));
    let of = TxList::Block { height, count };
    let refused = shown_refused(view, &of, cx, theme, ladder);
    let list = rows("explorer-block-txs", "Transactions", view);
    let rows = (count > 0).then(|| tx_list(list, of, count).build(cx));
    div()
        .id("explorer-block")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(title(view, height, cx, theme))
        .child(
            design::section(theme)
                .gap(design::space::XXS)
                .child(field(
                    "Hash",
                    hash(view, ("explorer-block-hash", "hash"), &block.id, cx, look),
                    theme,
                ))
                .child(field("Parent", parent(view, &block, cx, theme), theme))
                .child(field(
                    "Time",
                    div()
                        .flex()
                        .gap(design::space::SM)
                        .child(date(block.time))
                        .child(mono(words::age(now, block.time)).text_color(theme.muted)),
                    theme,
                ))
                .children(proposer(view, &block, cx, theme))
                .child(field("Epoch", mono(grouped(block.epoch)), theme)),
        )
        .child(heading(
            "explorer-block-txs-heading",
            "Transactions",
            Some(caption(grouped(count as u64), theme)),
            theme,
        ))
        .children(refused)
        .children(rows)
        .children(empty)
        .into_any_element()
}

fn title(view: &Explorer, height: u64, cx: Cx, theme: &Theme) -> impl IntoElement {
    let previous = height.checked_sub(1);
    let next = (height < view.tip()).then_some(height + 1);
    let back = words::step_back(previous);
    let on = words::step_on(height + 1);
    div()
        .flex()
        .items_center()
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .child(titled("Block", grouped(height), theme)),
        )
        .child(
            div()
                .flex()
                .gap(design::space::SM)
                .px(design::space::BLOCK)
                .children(copy_button(view, &Route::Block(height), cx, theme))
                .child(step("explorer-previous", back, previous, cx, theme))
                .child(step("explorer-next", on, next, cx, theme)),
        )
}

fn step(
    id: &'static str,
    text: String,
    to: Option<u64>,
    cx: Cx,
    theme: &Theme,
) -> impl IntoElement {
    let go = cx.listener(move |view: &mut Explorer, _: &ClickEvent, _, cx| {
        if let Some(to) = to {
            view.step(to, cx);
        }
    });
    design::button(id, text, &design::POINTER, theme, go).enabled(to.is_some())
}

fn parent(view: &Explorer, block: &BlockRow, cx: Cx, theme: &Theme) -> impl IntoElement {
    let (named, look) = ("explorer-parent-hash".to_owned(), (&design::POINTER, theme));
    let hash = short_hash(view, (named, "parent hash"), &block.parent, cx, look);
    let hash = hash.text_color(theme.muted);
    let Some(previous) = block.height.checked_sub(1) else {
        return div().child(hash);
    };
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            link(
                view,
                "explorer-parent".into(),
                grouped(previous),
                Route::Block(previous),
                cx,
                theme,
            )
            .font_family(design::fonts::FAMILY_MONO)
            .text_size(design::text::SECONDARY),
        )
        .child(hash)
}

fn proposer(view: &Explorer, block: &BlockRow, cx: Cx, theme: &Theme) -> Option<impl IntoElement> {
    let key = block.proposer.as_ref()?;
    let look = (&design::POINTER, theme);
    let place = view
        .validators
        .ready()
        .and_then(|keys| keys.iter().position(|seated| seated == key));
    Some(field(
        "Proposer",
        div()
            .flex()
            .gap(design::space::SM)
            .child(mono(words::validator(place)))
            .child(proposer_key(view, key, cx, look).text_color(theme.muted)),
        theme,
    ))
}
