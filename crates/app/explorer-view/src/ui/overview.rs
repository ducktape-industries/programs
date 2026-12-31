//! The Overview tab: the head, the latest blocks and transactions.
use super::*;

const PANEL_MIN_W: Pixels = px(320.);
const TXS_MIN_W: Pixels = px(624.);

fn side_by_side(width: Pixels, ladder: &Ladder) -> bool {
    width - design::bar_room(ladder.touch) >= PANEL_MIN_W + TXS_MIN_W
}

pub(super) fn overview(view: &Explorer, cx: Cx, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let ladder = *ladder;
    let side = cx.measure(move |size| side_by_side(size.width, &ladder));
    let latest = div()
        .id("explorer-latest")
        .flex()
        .when(side, |row| row.flex_wrap().flex_1())
        .when(!side, |column| column.flex_col())
        .child(latest_blocks(view, side, cx, theme))
        .child(latest_txs(view, side, cx, theme));
    div()
        .id("explorer-overview")
        .flex()
        .flex_col()
        .flex_1()
        .child(figures(
            "explorer-stats",
            view.overview_facts(),
            &design::POINTER,
            theme,
        ))
        .child(latest)
        .into_any_element()
}

fn latest_blocks(view: &Explorer, side: bool, cx: Cx, theme: &Theme) -> impl IntoElement {
    let all = link(
        view,
        "explorer-all-blocks".into(),
        say!(all_blocks),
        Route::Blocks,
        cx,
        theme,
    )
    .text_type(design::text::SECONDARY)
    .into_any_element();
    let list = rows("explorer-latest-blocks-list", say!(latest_blocks), view);
    let blocks = block_lines(list, view, LATEST).whole(view, cx, theme);
    div()
        .id("explorer-latest-blocks")
        .when(side, |panel| {
            panel
                .flex_1()
                .min_w(PANEL_MIN_W)
                .max_w(LATEST_BLOCKS_W)
                .border_r_1()
                .border_color(theme.border)
        })
        .child(heading(
            "explorer-latest-blocks-heading",
            say!(latest_activity),
            Some(all),
            theme,
        ))
        .child(blocks.build(cx))
}

fn latest_txs(view: &Explorer, side: bool, cx: Cx, theme: &Theme) -> impl IntoElement {
    let all = link(
        view,
        "explorer-all-txs".into(),
        say!(all_transactions),
        Route::Transactions(None),
        cx,
        theme,
    )
    .text_type(design::text::SECONDARY)
    .into_any_element();
    let list = rows("explorer-latest-txs-list", say!(latest_transactions), view);
    let txs = latest(view, list, cx, theme);
    div()
        .id("explorer-latest-txs")
        .when(side, |panel| panel.flex_1().min_w(TXS_MIN_W))
        .child(heading(
            "explorer-latest-txs-heading",
            say!(latest_transactions),
            Some(all),
            theme,
        ))
        .child(txs)
}

// The newest of the window's transactions.
fn latest(view: &Explorer, list: Rows, cx: Cx, theme: &Theme) -> AnyElement {
    if view.chain.transactions() == 0 {
        let blocks = view.chain.blocks.len() as u64;
        return quiet("explorer-no-txs", words::no_transactions_in(blocks), theme);
    }
    tx_rows(list, view, |view| {
        (0..LATEST)
            .filter_map(|index| view.shown_at(&TxList::Window, index))
            .map(|tx| tx.clone())
            .collect()
    })
    .whole(view, cx, theme)
    .build(cx)
    .into_any_element()
}
