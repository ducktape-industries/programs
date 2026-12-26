//! An app's last update on its pane: when it came, which release it was and which ran before, and
//! taking it back, or why it cannot be (README).
use schedule_view::Whose;
use view::Div;
use view::prelude::*;

use super::released::{from_words, numbered};
use super::{On, group, heading, went};
use crate::channel::Release;
use crate::pack::Before;
use crate::undo::why_not;
use crate::{Apps, Busy};

const MAY_COME_BACK: &str = "If this version does not work here, the one before it can come back. What was written since is kept.";
const ANOTHERS_TO_UNDO: &str = "If this version does not work here, whoever holds its name or the validators' vote can bring the one before it back.";
const UNDONE: &str = "The last update was undone here, so this runs the version from before it. That update is not offered again. A newer one is.";

fn day_and_clock(on: On, time: u64) -> String {
    let day = design::day(time);
    let is_today = day == design::day(on.shelf.pack.clock.time);
    let day = match is_today {
        true => "today".to_owned(),
        false => day,
    };
    format!("{day}, {}", design::clock(time))
}

fn came_as(on: On, release: &Release) -> String {
    from_words(on, release.link, &release.channel, release.n)
}

fn facts(on: On, app: &str, before: &Before) -> Vec<Div> {
    let shelf = on.shelf;
    let live = shelf.pack.runs.get(app).map(|runs| runs.code.as_str());
    let from = live.and_then(|code| shelf.release(code));
    let from = from.map(|release| ("From", came_as(on, release)));
    let was = shelf.release(&before.code);
    let was = was.map(|release| ("Before it", came_as(on, release)));
    let changed = ("Changed", day_and_clock(on, before.time));
    let facts = [Some(changed), from, was].into_iter().flatten();
    let facts = facts.map(|(label, words)| design::fact(label, words, on.ladder, on.theme));
    facts.collect()
}

pub fn last_update(on: On, app: &str, cx: &mut Context<Apps>) -> Option<Div> {
    let before = on.shelf.pack.may_go_back(app)?;
    let undo = on.view.shown(app)?.as_ref().ok()?.undo.as_ref()?;
    let last = group()
        .child(heading("Last update", on))
        .children(facts(on, app, before));
    let quiet = |words: String| design::quiet(words, on.theme);
    if let Some(why) = &undo.no_way_back {
        return Some(last.child(quiet(why_not(on.shelf.title(app), why, true))));
    }
    if !matches!(undo.whose, Whose::By(_)) {
        return Some(last.child(quiet(ANOTHERS_TO_UNDO.to_owned())));
    }
    let pressed = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.undo(cx));
    let verb = design::button(
        "apps-undo",
        "Undo this update",
        on.ladder,
        on.theme,
        pressed,
    )
    .enabled(on.view.busy.is_none())
    .busy(on.view.busy == Some(Busy::Undoing));
    let said = went(on, &[Busy::Undoing]);
    let last = last.child(quiet(MAY_COME_BACK.to_owned())).children(said);
    Some(last.child(div().flex().child(verb)))
}

pub fn was_undone(on: On, app: &str) -> Option<Div> {
    let shelf = on.shelf;
    let undone = shelf.pack.was_undone(app)?;
    let undone = shelf.release(&undone.code);
    let live = shelf.pack.runs.get(app);
    let live = live.and_then(|runs| shelf.release(&runs.code));
    let words = match live.zip(undone) {
        Some((live, undone)) => format!(
            "Runs {} again. Release {} was undone here, so it is not offered again. The next release is.",
            came_as(on, live),
            design::grouped(undone.n)
        ),
        None => UNDONE.to_owned(),
    };
    Some(design::quiet(words, on.theme))
}

pub fn goes_back_to(on: On, app: &str) -> Option<String> {
    let pack = &on.shelf.pack;
    let before = pack.may_go_back(app).filter(|_| pack.goes_back(app))?;
    let release = on.shelf.release(&before.code);
    Some(release.map_or_else(
        || "the version before".to_owned(),
        |release| numbered(release.n),
    ))
}
