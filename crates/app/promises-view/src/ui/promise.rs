//! A promise's page: how it stands, how the last few went, who is on it or takes it, those that were
//! not kept, and what the reader may do about it.
use promises_contract::{Break, BreakOf, Card, Counted, Over, Promise, Stands};
use view::design::{self, Kind};
use view::prelude::*;

use super::parts::{Row, Rows, column, head, pressed, refused, verbs};
use super::{Look, standing};
use crate::{Promises, Route, open, words};

pub(super) fn page(
    view: &Promises,
    card: &Card,
    look: Look,
    cx: &mut Context<Promises>,
) -> AnyElement {
    let promise = &card.promise;
    let is_proposed = promise.stands() == Stands::Proposed;
    let sentence = promise.terms.words.clone();
    let page = column(look)
        .child(design::heading("promise-title", sentence, 1, look.theme))
        .child(standing::line(view, card, look, cx));
    let why = (!promise.terms.why.is_empty()).then(|| promise.terms.why.clone());
    let page = match is_proposed {
        true => {
            let since = promise.proposed.time;
            let counted = match promise.terms.measure.counts_while_proposed() {
                true => cx.timed(move |now| words::counted_since(since, now)),
                false => Some(say!(counted_once_agreed).to_owned()),
            };
            page.children(why.clone().map(|why| div().child(why)))
                .children(in_place_of(view, promise, look, cx))
                .child(head("promise-since", counted.unwrap_or_default(), look))
        }
        false => page,
    };
    let page = page
        .child(standing::count(view, promise, look, cx))
        .children(standing::on_it(view, promise, look, cx))
        .children(takers(view, promise, look))
        .children(missed(view, promise, look, cx))
        .children(breaks(view, promise, look, cx))
        .children(refused(view, look))
        .child(does(view, promise, look, cx));
    let page = match is_proposed {
        true => page.children(agrees(view, look)),
        false => page
            .children(why.map(|why| {
                let part = div().flex().flex_col().gap(design::space::XS);
                let part = part.child(head("promise-why", say!(why), look));
                part.child(why)
            }))
            .children(agreed(view, promise, look, cx))
            .children(in_place_of(view, promise, look, cx)),
    };
    page.into_any_element()
}

/// Who takes it where it breaks, while nobody has to.
fn takers(view: &Promises, promise: &Promise, look: Look) -> Option<impl IntoElement + use<>> {
    let is_to_come = matches!(promise.stands(), Stands::Proposed | Stands::Kept);
    let names = promise.terms.takers.iter().map(|taker| view.named(*taker));
    let names: Vec<String> = names.collect();
    (is_to_come && promise.task.is_none()).then(|| {
        let part = div().flex().flex_col().gap(design::space::XS);
        let part = part.child(head("promise-takers", say!(if_it_breaks), look));
        part.child(words::takes_it(&names))
    })
}

/// What one that was counted is called: by its program, else in the words it was announced with.
fn called(view: &Promises, counted: &Counted, link: Option<&str>) -> String {
    let label = link.and_then(|link| view.open.labels.label(link));
    let said = (!counted.said.trim().is_empty()).then_some(counted.said.as_str());
    let named = label.or(said).map(str::to_owned);
    named
        .or_else(|| link.map(|link| view.open.labels.place(link)))
        .unwrap_or_else(|| say!(nothing_was_said_of_it).to_owned())
}

/// The last of those that were not kept, each with the way to it.
fn missed(
    view: &Promises,
    promise: &Promise,
    look: Look,
    cx: &mut Context<Promises>,
) -> Option<AnyElement> {
    let counted = view.open.counted.ready()?;
    let measure = &promise.terms.measure;
    let chain = view.chain.as_deref().unwrap_or_default();
    let mut rows = Vec::new();
    for one in counted.iter().filter(|one| !one.kept).take(open::NAMED) {
        let link = open::link_of(chain, measure, one);
        let press = link
            .clone()
            .map(|link| pressed(cx, move |_, cx| cx.host().open_link(&link)));
        rows.push(Row {
            id: format!("counted-{}", one.n),
            title: called(view, one, link.as_deref()),
            about: words::bad(words::became(measure, one)),
            is_open: false,
            address: link,
            press,
        });
    }
    if rows.is_empty() {
        return None;
    }
    let list = Rows {
        id: "promise-missed",
        named: say!(the_last_ones),
        goes_on: false,
        stands: |view| &mut view.open.stand,
    };
    let part = div()
        .flex()
        .flex_col()
        .child(head("promise-last", say!(the_last_ones), look))
        .child(list.drawn(&view.open.stand, rows, look, cx));
    Some(part.into_any_element())
}

/// The last few times it broke and was over, each with the way to its task.
fn breaks(
    view: &Promises,
    promise: &Promise,
    look: Look,
    cx: &mut Context<Promises>,
) -> Option<AnyElement> {
    let breaks = view.open.breaks.ready()?;
    let over: Vec<&Break> = breaks.iter().filter(|broke| broke.over.is_some()).collect();
    let times = over.first()?.n;
    let mut rows = Vec::new();
    for broke in over {
        let until = broke.over.map(|over| match over {
            Over::Back { time } | Over::Ended { time } => time,
        });
        let since = broke.since;
        let when = cx.timed(move |now| words::from_to(since, until, now));
        let of = BreakOf {
            promise: promise.id,
            n: broke.n,
        };
        let link = view.link_to_task(of);
        let press = link
            .clone()
            .map(|link| pressed(cx, move |_, cx| cx.host().open_link(&link)));
        let task = broke.task.map(words::task).unwrap_or_default();
        rows.push(Row {
            id: format!("break-{}", broke.n),
            title: when.unwrap_or_default(),
            about: words::quiet(task),
            is_open: false,
            address: link,
            press,
        });
    }
    let list = Rows {
        id: "promise-breaks",
        named: say!(on_it),
        goes_on: false,
        stands: |view| &mut view.open.broke,
    };
    let part = div()
        .flex()
        .flex_col()
        .child(head("promise-broke", words::broke(times), look))
        .child(list.drawn(&view.open.broke, rows, look, cx));
    Some(part.into_any_element())
}

/// Who agreed, and when.
fn agreed(
    view: &Promises,
    promise: &Promise,
    look: Look,
    cx: &mut Context<Promises>,
) -> Option<impl IntoElement + use<>> {
    let agreed = promise.agreed?;
    let who = view.named(agreed.by);
    let said = cx.timed(move |now| words::agreed_by(&who, agreed.time, now));
    Some(design::quiet(said.unwrap_or_default(), look.theme))
}

/// The promise this one is or was to stand in place of, or that stands in its place.
fn in_place_of(
    view: &Promises,
    promise: &Promise,
    look: Look,
    cx: &mut Context<Promises>,
) -> Option<AnyElement> {
    let other = view.open.other.ready()?.as_ref()?;
    let (id, words) = (other.promise.id, other.promise.terms.words.clone());
    let is_its_heir = promise.ended.and_then(|ended| ended.replaced_by) == Some(id);
    let (said, named) = match is_its_heir {
        true => (None, say!(see_what_replaced_it)),
        false => (Some(say!(in_place_of, words)), say!(see_old_one)),
    };
    let open = pressed(cx, move |view, cx| view.go(Route::Promise(id), cx));
    let open = design::button("promise-other", named, look.ladder, look.theme, open);
    let part = div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .children(said.map(|said| design::quiet(said, look.theme)))
        .child(verbs(look).child(open.kind(Kind::Quiet)));
    Some(part.into_any_element())
}

/// What agreeing does, or whose it is to agree.
fn agrees(view: &Promises, look: Look) -> Option<impl IntoElement + use<>> {
    let said = match (view.owners.ready()?, view.may_agree()) {
        (_, true) => say!(opens_work_once_agreed).to_owned(),
        (None, false) => say!(nobody_can_agree_yet).to_owned(),
        (Some(_), false) => {
            let owners = view.members.ready()?.iter();
            let owners: Vec<String> = owners.map(|owner| view.named(*owner)).collect();
            words::who_agrees(&owners)
        }
    };
    Some(design::quiet(said, look.theme))
}

fn does(view: &Promises, promise: &Promise, look: Look, cx: &mut Context<Promises>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    let id = promise.id;
    let (is_proposed, is_over) = match promise.stands() {
        Stands::Proposed => (true, false),
        Stands::Kept | Stands::Broken => (false, false),
        Stands::Ended => (false, true),
    };
    let may_agree = view.may_agree();
    let is_theirs = is_proposed & (view.account == Some(promise.proposed.by));
    let may_end = !is_over & (may_agree | is_theirs);
    if view.open.is_ending & may_end {
        return ends(view, is_proposed, look, cx).into_any_element();
    }
    let agree = pressed(cx, |view, cx| view.agree(cx));
    let agree = design::button("promise-agree", say!(agree), ladder, theme, agree)
        .kind(Kind::Primary)
        .busy(view.is_busy());
    let change = pressed(cx, move |view, cx| view.go(Route::Change(id), cx));
    let change = design::button(
        "promise-change",
        say!(propose_change),
        ladder,
        theme,
        change,
    );
    let talk = pressed(cx, move |view, cx| view.go(Route::Talk(id), cx));
    let talk = design::button("promise-talk-about", say!(discuss), ladder, theme, talk);
    let end = pressed(cx, |view, cx| view.asks_to_end(true, cx));
    let named = ending(is_proposed);
    let end = design::button("promise-end", named, ladder, theme, end).kind(Kind::Quiet);
    let may_change = !is_proposed & !is_over & view.account.is_some();
    verbs(look)
        .when(is_proposed & may_agree, |made| made.child(agree))
        .when(may_change, |made| made.child(change))
        .child(talk)
        .when(may_end, |made| made.child(end))
        .into_any_element()
}

fn ending(is_proposed: bool) -> &'static str {
    match is_proposed {
        true => say!(drop_it),
        false => say!(stop_keeping_it),
    }
}

/// What it opens and counts ends with it, for everyone, so it is asked twice.
fn ends(
    view: &Promises,
    is_proposed: bool,
    look: Look,
    cx: &mut Context<Promises>,
) -> impl IntoElement + use<> {
    let (ladder, theme) = (look.ladder, look.theme);
    let takes = match is_proposed {
        true => say!(drop_takes),
        false => say!(stop_takes),
    };
    let end = pressed(cx, |view, cx| view.end(cx));
    let end = design::button("promise-end-yes", ending(is_proposed), ladder, theme, end)
        .kind(Kind::Danger)
        .busy(view.is_busy());
    let keep = pressed(cx, |view, cx| view.asks_to_end(false, cx));
    let keep = design::button(
        "promise-end-no",
        say!(leave_it_as_it_is),
        ladder,
        theme,
        keep,
    );
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(design::quiet(takes, theme))
        .child(verbs(look).child(end).child(keep.kind(Kind::Quiet)))
}
