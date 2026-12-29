//! What one account sent one program, under a pointer. All of it went to one place, so a row leads
//! with when it was sent.
use activity_contract::Sent;
use view::design::Further;

use super::*;
use crate::sent::OpenSent;

pub(crate) const SENT: &str = "explorer-sent-list";

pub(super) fn sent(
    view: &Explorer,
    page: &OpenSent,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let name = view.name_of(page.account);
    let account = link(
        view,
        "explorer-sent-account".into(),
        name.clone(),
        Route::Account(page.account),
        cx,
        theme,
    )
    .aria_label(view.spoken(page.account));
    let counted = page.count();
    let counted = counted.map(|count| caption(words::recorded(count), theme));
    let beside = div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .children(newer(page.rows.newer(), cx, theme, ladder))
        .children(counted)
        .child(account);
    let title = words::sent_to(&name, &page.program);
    let head = heading(
        "explorer-sent-heading",
        &title,
        Some(beside.into_any_element()),
        theme,
    );
    div()
        .id("explorer-sent")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head.mr(design::bar_room(ladder.touch)))
        .children(list(view, page, cx, theme, ladder))
        .into_any_element()
}

fn list(
    view: &Explorer,
    page: &OpenSent,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let listed = match landed(&page.rows) {
        Ok(listed) => listed,
        Err(Some(refusal)) => return vec![failed(&design::sentence(&refusal), cx, theme, ladder)],
        Err(None) => {
            let reads = say!(reading_transactions);
            return vec![rows_to_come("explorer-sent-loading", reads, theme, ladder)];
        }
    };
    let refused = match listed.further() {
        Further::Refused(why) => Some(failed(&design::sentence(why), cx, theme, ladder)),
        Further::Ended | Further::Offered | Further::Reading => None,
    };
    let reads_on = listed.goes_on() & refused.is_none();
    let count = listed.rows().len() + usize::from(reads_on);
    if count == 0 {
        let none = quiet("explorer-no-activity", say!(no_activity_recorded), theme);
        return vec![refused.unwrap_or(none)];
    }
    let rows = rows(SENT, say!(transactions), view).goes_on(reads_on);
    let rows = rows.ranged(
        count,
        |view, index| view.sent_on_show()?.get().route_at(index),
        |view, range| {
            if let Some(page) = view.sent_on_show() {
                page.get().rows.show(range);
            }
        },
        |view, range, cx, theme| {
            let Some(page) = view.sent_on_show().map(Entity::get) else {
                return Vec::new();
            };
            let row = |index| match page.rows.rows().get(index) {
                Some(sent) => sent_row(sent, cx, theme),
                None => reading_row(index, theme),
            };
            range.map(row).collect()
        },
    );
    let rows = rows.build(cx).into_any_element();
    refused.into_iter().chain([rows]).collect()
}

fn sent_row(sent: &Sent, app: &App, theme: &Theme) -> Stateful<Div> {
    let (height, position) = (sent.height, sent.position);
    let (word, color, _) = verdict(sent.applied, theme);
    let label =
        activity_contract::view::label(&sent.program, sent.applied, &grouped(height), position);
    let refused = (!sent.applied).then(|| div().text_color(color).child(word));
    row(
        ElementId::Name(tx_id(height, position)),
        label,
        spoken_ago(sent.time, app),
        theme,
    )
    .child(ran_mark(TxPlace { height, position }, color))
    .child(mono(date(sent.time)).flex_1())
    .children(refused)
    .child(mono(words::block(height)).text_color(theme.muted))
    .child(
        aged(sent.time, ago)
            .w(AGE_W)
            .flex()
            .justify_end()
            .text_color(theme.muted),
    )
}
