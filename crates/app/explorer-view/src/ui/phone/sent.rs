//! What one account sent one program, over the page it was opened from: the program its title, the
//! account and the count under it. Reads the page (`OpenSent`); writes the route (a row).
use std::ops::Range;

use view::design::Further;
use view::prelude::*;

use crate::state::landed;
use crate::ui::{SENT, newer};
use crate::words;
use crate::{Cx, Explorer};

use super::Look;
use super::parts::{over, quiet, refused, sent_line, sent_row};

pub(super) fn sent(view: &Explorer, account: u64, program: &str, cx: Cx, k: &Look) -> AnyElement {
    let name = view.name_of(account);
    let page = view.sent_page(account, program).map(Entity::get);
    let counted = page.as_ref().and_then(|page| page.count());
    let caption = match counted.map(words::recorded) {
        Some(recorded) => format!("{name} · {recorded}"),
        None => name,
    };
    let title = abi::shown_name(program).to_owned();
    let over = over("explorer-sent", title, view, cx, k).caption(caption);
    let to_come = || {
        crate::ui::rows_to_come(
            "explorer-sent-loading",
            say!(reading_transactions),
            &k.theme,
            &k.ladder,
        )
    };
    let Some(page) = page else {
        return over.child(to_come()).into_any_element();
    };
    let listed = match landed(&page.rows) {
        Ok(listed) => listed,
        Err(Some(refusal)) => {
            let why = design::sentence(&refusal);
            return over.child(refused(&why, cx, k)).into_any_element();
        }
        Err(None) => return over.child(to_come()).into_any_element(),
    };
    let refusal = match listed.further() {
        Further::Refused(why) => Some(refused(&design::sentence(why), cx, k)),
        Further::Ended | Further::Offered | Further::Reading => None,
    };
    let reads_on = listed.goes_on() & refusal.is_none();
    let count = listed.rows().len() + usize::from(reads_on);
    let none = (count == 0) & refusal.is_none();
    let none = none.then(|| quiet("explorer-no-activity", say!(no_activity_recorded), k));
    let rows = (count > 0).then(|| list(count, cx, k));
    let newer = newer(page.rows.newer(), cx, &k.theme, &k.ladder);
    let body = div()
        .id("explorer-page")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .children(newer)
        .children(refusal)
        .children(none)
        .children(rows);
    over.child(body).into_any_element()
}

fn list(count: usize, cx: Cx, k: &Look) -> AnyElement {
    let look = *k;
    let rows = uniform_list(
        "explorer-sent-rows",
        count,
        cx.processor(move |view: &mut Explorer, range: Range<usize>, _, cx| {
            let Some(page) = view.sent_on_show().map(Entity::get) else {
                return Vec::new();
            };
            page.rows.show(range.clone());
            let row = |index| match page.rows.rows().get(index) {
                Some(sent) => sent_line(page.account, &page.program, sent, cx, &look),
                None => sent_row("explorer-sent-more".into(), &look).child(design::reading(
                    "reading",
                    say!(reading_transactions),
                    &look.theme,
                )),
            };
            range.map(row).collect::<Vec<_>>()
        }),
    )
    .flex_1()
    .min_h_0();
    div()
        .id(SENT)
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(rows)
        .into_any_element()
}
