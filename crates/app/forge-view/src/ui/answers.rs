//! A line of a change's conversation among the others: marked where a link named it, and under it what was
//! answered to it, folded until its reader asks or a link names one of the answers.
use conversations_contract::MsgRow;
use view::Paged;
use view::design::{Kind, Ladder, space};
use view::prelude::*;

use crate::Forge;
use crate::id;
use crate::words;

/// How a design draws one message somebody wrote.
pub(crate) type DrawsMessage =
    fn(&Forge, &MsgRow, &mut Context<Forge>, &Ladder, &Theme) -> AnyElement;

pub(crate) fn with_its_answers(
    forge: &Forge,
    row: &MsgRow,
    said: AnyElement,
    draws: DrawsMessage,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> AnyElement {
    let said = marked(forge, row, said, Stands::Line, (ladder, theme));
    let is_answered = row.reply_count > 0;
    if !is_answered | forge.in_a_card {
        return said;
    }
    let root = row.seq;
    let unfolded = forge.on_page.answers_to.get(&root);
    let press = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.fold_answers(root, cx));
    let count = words::replies(row.reply_count);
    let fold = design::button(
        id(format!("forge-answers-{root}")),
        count,
        ladder,
        theme,
        press,
    )
    .kind(Kind::Quiet)
    .small()
    .flush()
    .folds(unfolded.is_some());
    let answers = unfolded.map(|lines| {
        let answers = answers(forge, root, lines, draws, cx, (ladder, theme));
        div()
            .id(id(format!("forge-answers-{root}-shown")))
            .flex()
            .flex_col()
            .when(!ladder.touch, |answers| answers.gap(space::BLOCK))
            .children(answers)
    });
    let under = div()
        .flex()
        .flex_col()
        .items_start()
        .map(|under| match ladder.touch {
            true => {
                let edge = forge.inset();
                under.pl(edge + ladder.avatar.side + space::LG).pr(edge)
            }
            false => under.pl(design::UNDER_NAME),
        })
        .child(fold)
        .children(answers.map(|answers| answers.w_full()));
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(said)
        .child(under)
        .into_any_element()
}

fn answers(
    forge: &Forge,
    root: u64,
    lines: &Paged<MsgRow, Forge>,
    draws: DrawsMessage,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> Vec<AnyElement> {
    let name = format!("forge-answers-{root}-read");
    if let Some(refusal) = lines.failed() {
        let retry =
            cx.listener(move |forge, _: &ClickEvent, _, cx| forge.read_answers_again(root, cx));
        let said = design::sentence(refusal);
        let refused = design::refused(&name, said, ladder, theme, retry);
        return vec![refused.into_any_element()];
    }
    let rows = lines.rows();
    let is_named = forge.are_named(rows.iter().map(|row| &row.author));
    if lines.is_loading() | !is_named {
        let reading = words::READING_REPLIES.drawn(id(name), ladder, theme);
        return vec![reading.into_any_element()];
    }
    let press =
        cx.listener(move |forge, _: &ClickEvent, _, cx| forge.show_earlier_answers(root, cx));
    let earlier = format!("forge-answers-{root}-earlier");
    let named = (earlier.as_str(), "replies");
    let earlier = design::show_earlier(lines.further(), named, ladder, theme, press);
    let earlier = earlier.map(IntoElement::into_any_element).into_iter();
    let said = rows.iter().rev().map(|row| {
        let answer = draws(forge, row, cx, ladder, theme);
        marked(forge, row, answer, Stands::Under, (ladder, theme))
    });
    earlier.chain(said).collect()
}

#[derive(Clone, Copy)]
enum Stands {
    Line,
    Under,
}

fn marked(
    forge: &Forge,
    row: &MsgRow,
    said: AnyElement,
    stands: Stands,
    (ladder, theme): (&Ladder, &Theme),
) -> AnyElement {
    let Some(landed) = forge.landed_on(row.seq) else {
        return said;
    };
    let ground = div()
        .id(id(format!("forge-landed-{}", landed.nth)))
        .role(Role::Group)
        .aria_label(words::LINKED_MESSAGE)
        .aria_active_descendant()
        .absolute()
        .map(|ground| match (ladder.touch, stands) {
            (true, Stands::Line) => ground.inset_0(),
            (true, Stands::Under) => ground.inset_0().left(-space::SM).right(-space::SM),
            (false, _) => ground
                .top(-space::XS)
                .bottom(-space::XS)
                .left(-space::SM)
                .right(-space::SM),
        })
        .bg(theme.accent_soft);
    div()
        .id(id("forge-linked-message"))
        .relative()
        .child(ground)
        .child(said)
        .into_any_element()
}
