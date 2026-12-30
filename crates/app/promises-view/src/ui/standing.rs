//! How a promise stands: in words, as a square for each of the last few that were counted, and by
//! who is on it.
use promises_contract::{Break, BreakOf, Came, Card, Counted, Over, Promise, Share, Stands};
use view::design::{self, Kind};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::parts::{head, ink, pressed, verbs};
use super::{Look, parts};
use crate::words::{self, Holder, Said};
use crate::{Promises, open};

const SQUARE: Rems = design::rem(12.);

/// Who has a promise's task, as far as it is read.
pub(super) fn holder(view: &Promises, promise: &Promise) -> Holder {
    let standing = view.standing_of(open::break_whose_task_is_open(promise));
    match standing.map(|standing| standing.owner) {
        Some(Some(owner)) => Holder::Who(view.named(owner)),
        Some(None) => Holder::Nobody,
        None => Holder::Unread,
    }
}

/// When the last time it broke was over, for a promise that holds.
fn is_back_since(view: &Promises) -> Option<u64> {
    let breaks: Option<&Break> = view.open.breaks.ready()?.first();
    match breaks?.over? {
        Over::Back { time } => Some(time),
        Over::Ended { .. } => None,
    }
}

pub(super) fn line(
    view: &Promises,
    card: &Card,
    look: Look,
    cx: &mut Context<Promises>,
) -> Stateful<Div> {
    let promise = &card.promise;
    let timed = |said: fn(u64, u64) -> String, at: u64| {
        let said = cx.timed(move |now| said(at, now));
        said.unwrap_or_default()
    };
    let Said { said, tone } = match promise.stands() {
        Stands::Proposed => words::quiet(words::proposed_by(&view.named(promise.proposed.by))),
        Stands::Kept => match is_back_since(view) {
            Some(since) => words::good(timed(words::kept_again, since)),
            None if promise.tally.counted == 0 => words::quiet(say!(nothing_came_to_count_yet)),
            None => words::good(say!(kept)),
        },
        Stands::Broken => {
            let since = card.broken.map(|broke| broke.since).unwrap_or_default();
            words::bad(timed(words::broken_since, since))
        }
        Stands::Ended => {
            let ended = promise.ended.map(|ended| ended.at.time).unwrap_or_default();
            let said = match promise.agreed {
                Some(_) => words::kept_until,
                None => words::dropped,
            };
            words::quiet(timed(said, ended))
        }
    };
    design::announced(div().id("promise-stands"))
        .text_color(ink(tone, look.theme))
        .child(said)
}

fn square(is_kept: Option<bool>, theme: &Theme) -> Div {
    let square = div().flex_none().size(SQUARE);
    match is_kept {
        Some(true) => square.bg(theme.muted),
        Some(false) => square.bg(theme.danger),
        None => square.border_1().border_color(theme.border),
    }
}

/// The last of those counted, oldest first, with room for those still to come.
fn squares(counted: &[Counted], share: Share, said: &str, look: Look) -> Option<Stateful<Div>> {
    let many = u64::from(share.of).min(open::LAST) as usize;
    let to_come = many.saturating_sub(counted.len());
    let came = counted.iter().rev().map(|one| Some(one.kept));
    let all = came.chain(std::iter::repeat_n(None, to_come));
    let squares = all.map(|is_kept| square(is_kept, look.theme));
    let row = div()
        .id("promise-squares")
        .role(Role::Image)
        .aria_label(said.to_owned())
        .flex()
        .flex_wrap()
        .gap(design::space::XS)
        .children(squares);
    (many > 1).then_some(row)
}

/// How the last few went, and what it takes for the promise to hold.
pub(super) fn count(
    view: &Promises,
    promise: &Promise,
    look: Look,
    cx: &mut Context<Promises>,
) -> AnyElement {
    let read = &view.open.counted;
    if let Some(refusal) = read.failed() {
        let why = say!(
            counted_did_not_read,
            why = design::clause(&design::sentence(refusal))
        );
        let retry = pressed(cx, |view, cx| view.read_open(cx));
        return design::refused("promise-counted", why, look.ladder, look.theme, retry)
            .into_any_element();
    }
    let share = promise.terms.share;
    let measure = &promise.terms.measure;
    let Some(counted) = read.ready() else {
        return parts::to_come(look)
            .inset()
            .facts(1)
            .build()
            .into_any_element();
    };
    let many = usize::try_from(share.of).unwrap_or(usize::MAX);
    let counted = &counted[..counted.len().min(many)];
    let kept = counted.iter().filter(|one| one.kept).count();
    let said = words::of_the_last(measure, kept, counted.len() - kept);
    let holds = words::holds_while(measure, share, promise.stands(), &promise.tally);
    let last = counted.first().map(|one| match one.came {
        Came::At(time) | Came::Failed(time) | Came::Off(time) => time,
        Came::NotYet | Came::Never => one.since,
    });
    let last = last.map(|last| {
        let said = cx.timed(move |now| words::last_came(last, now));
        design::quiet(said.unwrap_or_default(), look.theme)
    });
    let passed_over = promise.passed_over.as_ref().map(|over| {
        let said = words::passed_over(over.times, &over.why);
        design::quiet(said, look.theme).text_color(look.theme.danger)
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .children(squares(counted, share, &said, look))
        .when(!counted.is_empty(), |part| part.child(said.clone()))
        .child(design::quiet(holds, look.theme))
        .children(last)
        .children(passed_over)
        .into_any_element()
}

/// Who has what a broken promise opened, with the way to its task.
pub(super) fn on_it(
    view: &Promises,
    promise: &Promise,
    look: Look,
    cx: &mut Context<Promises>,
) -> Option<AnyElement> {
    let is_broken = promise.stands() == Stands::Broken;
    let part = div().flex().flex_col().gap(design::space::XS);
    let part = part.child(head("promise-on-it", say!(on_it), look));
    let Some(task) = promise.task else {
        let said = match view.does_no_program_keep_tasks() {
            true => design::quiet(say!(no_program_keeps_tasks_here), look.theme).into_any_element(),
            false => design::under_way(
                "promise-opening",
                say!(its_task_is_being_opened),
                look.theme,
            )
            .into_any_element(),
        };
        return is_broken.then(|| part.child(said).into_any_element());
    };
    let of = open::break_whose_task_is_open(promise);
    let opens = view.link_to_task(of).map(|link| {
        let id = "promise-task";
        design::open_button(id, words::task(task), link, look.ladder, look.theme).kind(Kind::Quiet)
    });
    let standing = view.standing_of(of);
    let Some(owner) = standing.and_then(|standing| standing.owner) else {
        let nobody = standing.is_some().then(|| nobody(view, of, look, cx));
        let part = part.children(nobody);
        let part = part.children(opens.map(|opens| verbs(look).child(opens)));
        return Some(part.into_any_element());
    };
    let face = view.accounts.faces().of(owner);
    let who = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(design::face(face, look.ladder.avatar_inline, look.theme))
        .child(view.named(owner))
        .children(opens);
    Some(part.child(who).into_any_element())
}

/// That nobody holds it, and the way to take it.
fn nobody(
    view: &Promises,
    of: BreakOf,
    look: Look,
    cx: &mut Context<Promises>,
) -> impl IntoElement + use<> {
    let take = pressed(cx, move |view, cx| view.take(of, cx));
    let take = design::button("promise-take", say!(take_it), look.ladder, look.theme, take)
        .kind(Kind::Outline)
        .busy(view.is_busy());
    let may = view.account.is_some();
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(
            div()
                .text_color(look.theme.danger)
                .child(say!(nobody_is_on_it)),
        )
        .child(design::quiet(say!(everyone_it_names_is_gone), look.theme))
        .when(may, |part| part.child(verbs(look).child(take)))
}
