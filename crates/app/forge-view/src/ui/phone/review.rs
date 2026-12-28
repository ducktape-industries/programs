//! Finish your review (Expo
//! `app/(tabs)/forge/[repo]/changes/[n]/review.tsx`, board 71), a sheet
//! over the change: what the review says overall, the verdict in the
//! desktop's words, then every staged line comment and the verdict as one
//! `ReviewSubmit`; or Discard.
//!
//! Reads the review being written; writes its body and verdict, submits
//! it (`finish_review`) or drops it (`cancel_review`).
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};

use super::parts::{self, Row};
use crate::Forge;
use crate::id;
use crate::state::{ReviewRefusal, ReviewSession, verdict_label};
use crate::ui::change::submit_kind;
use crate::words::VERDICTS;
use view::design::short_hex;

pub(super) fn render(
    forge: &Forge,
    review: &ReviewSession,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let close = cx.listener(|forge, _: &(), _, cx| forge.finishing(false, cx));
    let staged = say!(line_comments_count, comments = review.comments.len());
    let head = design::sheet_title(
        id("forge-finish-head"),
        say!(finish_your_review),
        ladder,
        theme,
    )
    .child(parts::caption(
        say!(
            staged_staged_against_commit,
            staged,
            commit = short_hex(&review.commit)
        ),
        ladder,
        theme,
    ));
    let body = div()
        .id(id("forge-finish-body"))
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(head)
        .child(overall(review, ladder, theme))
        .child(verdicts(review, cx, ladder, theme))
        .child(actions(forge, review, cx, ladder, theme));
    design::sheet(
        id("forge-finish-sheet"),
        say!(finish_your_review),
        ladder,
        theme,
    )
    .on_dismiss(close)
    .child(body)
    .into_any_element()
}

pub(super) fn refusal(review: &ReviewSession) -> &'static str {
    match review.refused {
        Some(ReviewRefusal::EmptyComment) => say!(say_something_or_discard),
        None => "",
    }
}

fn overall(review: &ReviewSession, ladder: &Ladder, theme: &Theme) -> Div {
    let field = Textarea::new(id("forge-review-body"), &review.body, say!(review_body))
        .required(review.needs_words())
        .placeholder(say!(what_this_review_says_overall));
    let refused = refusal(review);
    div().p(design::space::BLOCK).pb(design::space::XS).child(
        design::field(field, ladder, theme).when(!refused.is_empty(), |field| {
            field.problem(refused.to_owned())
        }),
    )
}

fn verdicts(
    review: &ReviewSession,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let at = VERDICTS
        .iter()
        .position(|(verdict, ..)| review.picked() == *verdict)
        .unwrap_or_default();
    let group = design::composite(id("forge-verdicts"), Role::RadioGroup, say!(verdict))
        .active(at, VERDICTS.len())
        .wrap()
        .on_move(cx.processor(|forge, index: usize, _, cx| {
            if let Some((verdict, ..)) = VERDICTS.get(index) {
                forge.pick_verdict(*verdict, cx);
            }
        }));
    let items = group.items();
    group
        .build()
        .flex()
        .flex_col()
        .children(
            VERDICTS
                .iter()
                .enumerate()
                .map(|(index, &(verdict, slug, said))| {
                    let on = review.picked() == verdict;
                    let label = verdict_label(verdict);
                    let row = Row::titled(id(format!("forge-verdict-{slug}")), label)
                        .caption(parts::caption(said, ladder, theme))
                        .tail(design::radio(on, theme))
                        .press(ladder, theme)
                        .aria_toggled(on.into());
                    items.item(index, row, Role::RadioButton)
                }),
        )
}

fn actions(
    forge: &Forge,
    review: &ReviewSession,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let verdict = review.picked();
    let discard = cx.listener(|forge, _: &ClickEvent, _, cx| forge.cancel_review(cx));
    let submit = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.finish_review(verdict, cx));
    design::wraps(div().flex().gap(design::space::LG), ladder)
        .p(design::space::BLOCK)
        .child(parts::share(
            1.,
            design::button(
                id("forge-discard-review-sheet"),
                say!(discard),
                ladder,
                theme,
                discard,
            )
            .kind(Kind::Quiet),
            ladder,
        ))
        .child(parts::share(
            2.,
            design::button(
                id("forge-submit-review"),
                say!(submit_review),
                ladder,
                theme,
                submit,
            )
            .kind(submit_kind(review))
            .enabled(forge.me_principal().is_some()),
            ladder,
        ))
}
