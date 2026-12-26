//! An app's last update on its pane: when it came, which release it was and which ran before, and
//! taking it back, or why it cannot be (README).
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::released::{from_words, numbered};
use super::{On, group, heading, vote, went};
use crate::channel::Release;
use crate::pack::Before;
use crate::undo::why_not;
use crate::{Busy, Software};

const MAY_COME_BACK: &str = "If this version does not work here, the one before it can come back. What was written since is kept.";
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

pub fn last_update(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let before = on.shelf.pack.may_go_back(app)?;
    let undo = on.view.shown(app)?.as_ref().ok()?.undo.as_ref()?;
    let last = group()
        .child(heading("Last update", on))
        .children(facts(on, app, before));
    let quiet = |words: String| design::quiet(words, on.theme);
    if let Some(why) = &undo.no_way_back {
        return Some(last.child(quiet(why_not(on.shelf.title(app), why, true))));
    }
    let start = vote::start(
        on,
        ("apps-undo", "Start a vote to undo it"),
        Kind::Outline,
        Busy::Undoing,
        Software::undo,
        cx,
    );
    let last = last
        .child(quiet(MAY_COME_BACK.to_owned()))
        .children(went(on, &[Busy::Undoing]));
    Some(last.child(start))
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
