//! One vote for everything new: what goes, each with a tick, what does not and why, who decides, and
//! what the reader says of it to whoever approves (README).
use view::design::{Kind, Tone};
use view::prelude::*;
use view::{Div, Stateful};
use vote_view::open::Vote;

use super::core::bringing;
use super::detail::{self, Named};
use super::list::counted;
use super::update::{allows, notes};
use super::words::{CORE_AND_HALO, joined, many, news};
use super::{On, group, heading, under_way, vote, went};
use crate::core::Core;
use crate::pack::{Checked, Stands};
use crate::{Busy, Place, Software};

const ONE_VOTE: &str = "One vote for everything ticked. Once it passes the network updates in the right order by itself.";
const NEW_RULES: &str =
    "New network rules. They cannot be undone, so they are a vote of their own, under Core.";
const NOTHING_LEFT: &str = "Nothing new is left to start a vote for.";
const SAYS: &str = "What it brings";
const SAYS_HINT: &str = "Whoever approves reads this. Left empty, each release speaks for itself.";

enum Tick {
    In,
    Out,
    /// Something that is in cannot go without it.
    Needed,
    Stays(String),
}

struct Item {
    place: Place,
    title: String,
    says: String,
    tick: Tick,
}

fn ticked(on: On, place: &Place) -> Tick {
    match on.view.left_out.contains(place) {
        true => Tick::Out,
        false => Tick::In,
    }
}

fn goes_after(on: On, first: &str) -> Tick {
    let first = on.shelf.title(first);
    Tick::Stays(format!("It goes once {first} has changed."))
}

fn tick(on: On, checked: Option<&Checked>, app: &str) -> Tick {
    let place = Place::App(app.to_owned());
    let Some(checked) = checked else {
        return ticked(on, &place);
    };
    if let Some(why) = checked.unfit.get(app).and_then(|why| why.first()) {
        return Tick::Stays(why.says.clone());
    }
    if let Some(first) = checked.later.get(app) {
        return goes_after(on, first);
    }
    let goes = checked.apps.iter().any(|id| id == app);
    match (ticked(on, &place), goes) {
        (Tick::Out, true) => Tick::Needed,
        (tick, _) => tick,
    }
}

fn app(on: On, checked: Option<&Checked>, id: &str) -> Item {
    let note = on.shelf.released(id).map(|update| update.note.clone());
    let note = note.filter(|note| !note.is_empty());
    let says = match on.shelf.runs(id) {
        true => note.unwrap_or_else(|| on.shelf.summary(id)),
        false => "Added new".to_owned(),
    };
    Item {
        place: Place::App(id.to_owned()),
        title: on.shelf.title(id).to_owned(),
        says,
        tick: tick(on, checked, id),
    }
}

fn items(on: On, core: Option<&Core>, checked: Option<&Checked>) -> Vec<Item> {
    let here = on.shelf.pack.voting.here();
    let first = here.and_then(|here| here.first.first());
    let core = core.filter(|core| core.update().is_some()).map(|core| {
        let brings = core.what_it_brings();
        Item {
            place: Place::Core,
            title: CORE_AND_HALO.to_owned(),
            says: match brings.is_empty() {
                true => "The node and what runs the apps' work on it".to_owned(),
                false => brings,
            },
            tick: first.map_or_else(|| ticked(on, &Place::Core), |first| goes_after(on, first)),
        }
    });
    let outdated = on.shelf.outdated();
    let joins = checked.map(|checked| on.shelf.pack.left(checked));
    let joins = joins.into_iter().flatten().map(|offer| &offer.id);
    let joins = joins.filter(|id| !outdated.contains(id));
    let joins = joins.map(|id| Item {
        tick: Tick::Needed,
        ..app(on, checked, id)
    });
    let apps = outdated.iter().map(|id| app(on, checked, id));
    core.into_iter().chain(apps).chain(joins).collect()
}

fn row(on: On, item: Item, cx: &mut Context<Software>) -> Stateful<Div> {
    let Item {
        place,
        title,
        says,
        tick,
    } = item;
    let (is_on, is_free) = match tick {
        Tick::In => (true, true),
        Tick::Out => (false, true),
        Tick::Needed => (true, false),
        Tick::Stays(_) => (false, false),
    };
    let says = match tick {
        Tick::Stays(why) => why,
        Tick::Needed => format!("{says} · something ticked needs it"),
        Tick::In | Tick::Out => says,
    };
    let key = place.app().unwrap_or("core").to_owned();
    let id = ElementId::Name(format!("apps-tick-{key}").into());
    let row = ElementId::Name(format!("apps-goes-{key}").into());
    let ticks = cx.listener(move |view: &mut Software, _: &ClickEvent, _, cx| {
        view.tick(place.clone(), cx);
    });
    let (ladder, theme) = (on.ladder, on.theme);
    let words = design::row_words(design::row_title(title.clone(), ladder, theme));
    design::row(row, ladder, theme)
        .min_h(ladder.row_tall)
        .flex_shrink_0()
        .child(design::tick_box(
            id, title, is_on, is_free, ladder, theme, ticks,
        ))
        .child(words.child(design::row_caption(says, ladder, theme)))
}

/// The people whose approval the vote waits for, as many as it takes.
fn who_decides(on: On, core: Option<&Core>) -> String {
    let needed = on.shelf.pack.needed;
    let nodes = core.into_iter().flat_map(|core| &core.standing.nodes);
    let validators: Vec<_> = nodes.filter(|node| node.validates).collect();
    match validators.as_slice() {
        [] => many(needed as usize, "validator", "validators"),
        [one] => one.who.person().to_owned(),
        several => format!(
            "{} of the {} validators",
            design::grouped(needed),
            design::grouped(several.len() as u64)
        ),
    }
}

fn not_in_it(on: On, core: Option<&Core>) -> Vec<String> {
    let turning = core.and_then(|core| core.standing.turning.as_ref());
    let has_new_rules = turning.is_some_and(|turning| turning.begins_rules());
    let updates = on.shelf.channels.iter();
    let updates = updates.flat_map(|channels| &channels.updates);
    let (settings, on_the_way): (Vec<_>, Vec<_>) = updates
        .filter(|update| !update.is_here)
        .partition(|update| update.changes_settings);
    let titles = |updates: Vec<&crate::channel::Update>| {
        let titles = updates.iter().map(|update| on.shelf.title(&update.app));
        let titles: Vec<&str> = titles.collect();
        (!titles.is_empty()).then(|| joined(&titles))
    };
    let settings = titles(settings);
    let on_the_way = titles(on_the_way);
    let says = [
        has_new_rules.then(|| NEW_RULES.to_owned()),
        on_the_way.map(|titles| format!("Not here yet: {titles}.")),
        settings.map(|titles| {
            format!("{titles}, whose own settings change too: whoever holds the name does that.")
        }),
    ];
    says.into_iter().flatten().collect()
}

/// An open vote for something new here: whether it brings a version offered here, and what it brings
/// in another.
struct Told<'a> {
    vote: &'a Vote,
    is_offered: bool,
    others: Vec<&'a str>,
}

impl<'a> Told<'a> {
    fn new(vote: &'a Vote, other: Option<&'a str>) -> Self {
        Self {
            vote,
            is_offered: other.is_none(),
            others: other.into_iter().collect(),
        }
    }

    fn adds(&mut self, told: Self) {
        if told.vote.voters.len() < self.vote.voters.len() {
            self.vote = told.vote;
        }
        self.is_offered |= told.is_offered;
        self.others.extend(told.others);
    }

    fn drawn(&self, on: On) -> Div {
        let needed = on.shelf.pack.needed;
        if !self.is_offered {
            return vote::other(on, &self.others, self.vote, needed);
        }
        let older = (!self.others.is_empty()).then(|| {
            let named = joined(&self.others);
            let words = format!("It brings another version of {named} than the one offered now.");
            design::quiet(words, on.theme)
        });
        vote::open(on, "In a vote", self.vote, needed).children(older)
    }
}

/// The votes already open for something new here, each once, however many things it brings. Those a
/// press here cast apart pass only together, so the one of them with the fewest votes speaks for them.
fn votes<'a>(on: On<'a>, core: Option<&'a Core>) -> Vec<Told<'a>> {
    let (shelf, pack) = (on.shelf, &on.shelf.pack);
    let rows = shelf.rows();
    let in_a_vote = rows.iter().copied();
    let in_a_vote = in_a_vote.filter(|id| shelf.packed(id) == Some(Stands::InAVote));
    let apps = in_a_vote.filter_map(|id| pack.vote_for(id));
    let offered = core.and_then(Core::vote).into_iter().chain(apps);
    let offered = offered.map(|vote| Told::new(vote, None));
    let cores = core.into_iter().flat_map(Core::other_votes);
    let cores = cores.map(|vote| (vote, CORE_AND_HALO));
    let others = rows.iter().copied();
    let others = others.filter_map(|id| Some((pack.other_vote(id)?, shelf.title(id))));
    let others = cores.chain(others);
    let others = others.map(|(vote, named)| Told::new(vote, Some(named)));
    let mut votes: Vec<Told> = Vec::new();
    for told in offered.chain(others) {
        let is_cast_here = pack.voting.is_cast_here(told.vote);
        let is_the_same = |seen: &&mut Told| {
            let is_one_set = is_cast_here && pack.voting.is_cast_here(seen.vote);
            seen.vote.id == told.vote.id || (is_one_set && seen.is_offered == told.is_offered)
        };
        match votes.iter_mut().find(is_the_same) {
            Some(seen) => seen.adds(told),
            None => votes.push(told),
        }
    }
    votes
}

fn says(on: On, cx: &mut Context<Software>) -> Div {
    let changed = cx.listener(|_: &mut Software, _: &view::wire::TextChange, _, cx| cx.notify());
    let input = Input::new("apps-says", &on.view.says, SAYS)
        .placeholder("In a sentence")
        .on_change(changed);
    group()
        .child(heading(SAYS, on))
        .child(design::field(input, on.ladder, on.theme).into_element())
        .child(design::quiet(SAYS_HINT, on.theme))
}

fn starts(on: On, checked: &Checked, cx: &mut Context<Software>) -> Div {
    let left = on.shelf.pack.left(checked);
    let left: Vec<&str> = left.iter().map(|offer| offer.id.as_str()).collect();
    let goes = !left.is_empty() || on.view.core_goes().is_some();
    let start = goes.then(|| {
        vote::start(
            on,
            ("apps-update-checked", "Start the vote"),
            Kind::Primary,
            Busy::Updating,
            Software::update,
            cx,
        )
    });
    group()
        .children(notes(on, Some(checked), &left, None))
        .children(start)
        .children(bringing(on))
        .children(went(on, &[Busy::Checking, Busy::Updating]))
}

pub fn pane(on: On, by: Named, cx: &mut Context<Software>) -> Stateful<Div> {
    let core = on.view.core.ready();
    let checked = on.view.checked_for(&Place::All);
    let title = super::title(Some(on.shelf), &Place::All);
    let news = match news(on) {
        0 => "Nothing new".to_owned(),
        news => many(news, "new version", "new versions"),
    };
    let items = items(on, core, checked);
    let is_empty = items.is_empty();
    let about = match is_empty {
        true => NOTHING_LEFT,
        false => ONE_VOTE,
    };
    let rows: Vec<Stateful<Div>> = items.into_iter().map(|item| row(on, item, cx)).collect();
    let listed = (!is_empty).then(|| counted(on, "What changes", rows.len()).aria_level(3));
    let top = design::section(on.theme)
        .child(detail::head(on, by, title, (news, Tone::Quiet), None))
        .child(design::quiet(about, on.theme));
    let votes = votes(on, core).into_iter();
    let votes = votes.map(|told| design::section(on.theme).child(told.drawn(on)));
    let page = detail::scrolls("apps-everything")
        .child(top)
        .children(listed)
        .children(rows)
        .children(votes);
    if is_empty {
        return page;
    }
    let decides = who_decides(on, core);
    let decides = design::fact("Who decides", decides, on.ladder, on.theme);
    let not_in_it = not_in_it(on, core);
    let not_in_it = (!not_in_it.is_empty()).then(|| {
        let lines = not_in_it.into_iter();
        let lines = lines.map(|line| design::quiet(line, on.theme));
        design::section(on.theme)
            .child(heading("Not in it", on))
            .children(lines)
    });
    let asks = checked.and_then(|checked| on.shelf.pack.asks_with(checked));
    let asks = asks.map(|asks| design::section(on.theme).child(allows(on, asks)));
    let last = match checked {
        Some(checked) => starts(on, checked, cx),
        None => match on.view.busy == Some(Busy::Checking) {
            true => {
                let checking =
                    design::under_way("apps-checking", "Checking that it fits", on.theme);
                group()
                    .child(checking)
                    .children(under_way(on, Busy::Checking))
            }
            false => again(on, cx),
        },
    };
    let is_read = on.shelf.pack.voting.here().is_none();
    let says = is_read.then(|| says(on, cx));
    page.child(design::section(on.theme).child(decides).children(says))
        .children(asks)
        .children(not_in_it)
        .child(design::section(on.theme).child(last))
}

/// The check was refused, or what runs changed under it.
fn again(on: On, cx: &mut Context<Software>) -> Div {
    let pressed = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.check_all(cx));
    let id = ("apps-check-all", "Check that it fits".to_owned());
    let check = super::verb(on, id, Kind::Primary, Busy::Checking, pressed);
    group()
        .child(check)
        .children(went(on, &[Busy::Checking, Busy::Updating]))
}
