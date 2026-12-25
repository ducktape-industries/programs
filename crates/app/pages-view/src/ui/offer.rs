//! What a page nobody has written in shows under its title (`crate::offer`): the face of the agent it
//! would ask, the reader's own words first and then the jobs, each one press.
use view::design::{self, space};
use view::prelude::*;

use crate::offer::JOBS;
use crate::{Cx, Kit, Pages, words};

pub(super) fn line(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let offered = view.offered()?;
    let theme = k.theme;
    let asks = words::ask_to_write_it(&offered.agent.name);
    let face = design::face(
        view.faces().of(offered.agent.agent),
        k.ladder.avatar,
        &theme,
    );
    let in_words = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.ask_in_words(cx));
    let in_words = design::button(
        "pages-offer-in-words",
        words::IN_YOUR_OWN_WORDS,
        &k.ladder,
        &theme,
        in_words,
    );
    let jobs = JOBS.iter().map(|job| {
        let ask = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.ask_for(job, cx));
        let id = ElementId::Name(format!("pages-offer-{}", job.id).into());
        design::button(id, job.name, &k.ladder, &theme, ask)
            .kind(design::Kind::Quiet)
            .busy(offered.sent == Some(job.id))
            .flush()
    });
    let jobs: Vec<_> = jobs.collect();
    let line = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(space::MD)
        .child(face)
        .child(in_words.kind(design::Kind::Quiet).flush())
        .children(jobs);
    Some(
        div()
            .id("pages-offer")
            .role(Role::Group)
            .aria_label(asks.clone())
            .w_full()
            .pt(space::LG)
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(design::quiet(asks, &theme))
            .child(line)
            .into_any_element(),
    )
}
