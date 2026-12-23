//! How Updates reads on screen: on a desktop the shelf (check or update all, the apps that differ,
//! the rest) beside the picked app; on a phone the shelf on its page and each app on one of its own.
use std::collections::BTreeMap;

use hosting_view::{ON_A_NODE, Row};
use schedule_view::{Way, Whose};
use view::design::{Kind, Ladder, Nav, Tone};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::channel::{self, Channels, Update};
use crate::pack::{Checked, Next, Pack, Stands};
use crate::{Busy, Shelf, Updates, web_app};

const BEFORE_THE_CHECK: &str = "Checking brings the new code onto the network and reads whether it fits what runs. Nothing changes until you update.";
const NOT_YOURS: &str = "Updates are applied by the account the release channel tells, or by whoever holds release's name.";
const WEB_APP_GOES_UP: &str = "The web app goes up as soon as the vote passes.";
const NOT_ALLOWED: &str = "Not allowed yet";
const NOT_ON_A_NODE: &str = "Not allowed on a node yet";
const UNTIL_ALLOWED: &str = "This does not work until the validators' vote allows it. The vote is refused while the owner of a node it runs on does not allow it there.";
const UNTIL_OTHERS_ALLOW: &str =
    "This does not work until the validators' vote allows it, and you hold no vote.";
const FOLLOWS_NOTHING: &str =
    "This network follows no release channel, so nothing arrives until it does.";

#[derive(Clone, Copy)]
struct On<'a> {
    view: &'a Updates,
    shelf: &'a Shelf,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

fn title<'a>(shelf: &'a Shelf, app: &'a str) -> &'a str {
    shelf
        .offered()
        .iter()
        .find(|offered| offered.id == app)
        .map_or(app, |offered| offered.title.as_str())
}

fn joined(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn many(count: usize, one: &str, more: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{} {more}", design::grouped(count as u64)),
    }
}

fn arrival_state(stands: &channel::Stands) -> (&'static str, Tone) {
    use channel::Stands;
    match stands {
        Stands::Waits => ("Update", Tone::Warning),
        Stands::Failed(_) => ("Update failed", Tone::Danger),
        Stands::Fetching | Stands::Setting | Stands::Lands(_) => ("Updating", Tone::Warning),
        Stands::Refused(_) => ("Update refused", Tone::Danger),
        Stands::NotLanded(_) => ("Update did not land", Tone::Danger),
        Stands::ReadyToSet => ("Update ready", Tone::Warning),
        Stands::Review(_) => ("In review", Tone::Warning),
    }
}

fn arrival_words(stands: &channel::Stands) -> String {
    use channel::Stands;
    match stands {
        Stands::Waits => "waits for a go".to_owned(),
        Stands::Failed(why) => format!("fetching it failed: {why}"),
        Stands::Fetching => "its code is being fetched".to_owned(),
        Stands::Setting => "its Set is being scheduled".to_owned(),
        Stands::Lands(at) => format!("lands at block {}", design::grouped(*at)),
        Stands::Refused(why) => format!("programs refused its Set: {why}"),
        Stands::NotLanded(why) => format!("its Set did not land: {why}"),
        Stands::ReadyToSet => "fetched; whoever holds its name sets it".to_owned(),
        Stands::Review(why) => format!("held for an agent's review, not applied: {why}"),
    }
}

fn update<'a>(channels: &'a Channels, app: &str) -> Option<&'a Update> {
    channels.updates.iter().find(|update| update.app == app)
}

fn state(view: &Updates, shelf: &Shelf, app: &str) -> (&'static str, Tone) {
    let (word, tone) = match shelf {
        Shelf::Pack(pack) => match pack.stands(app) {
            Stands::Same => ("Up to date", Tone::Good),
            Stands::NotOffered => ("Not in the pack", Tone::Quiet),
            Stands::Differs => ("Update", Tone::Warning),
            Stands::Gathering { .. } => ("Vote gathering", Tone::Warning),
            Stands::Lands(_) => ("Updating", Tone::Warning),
        },
        Shelf::Channels(channels) => match update(channels, app) {
            Some(update) => arrival_state(&update.stands),
            None => ("Up to date", Tone::Good),
        },
    };
    let has_no_update = matches!(tone, Tone::Good | Tone::Quiet);
    match has_no_update && view.lacks(app).is_some() {
        true => (NOT_ALLOWED, Tone::Warning),
        false => (word, tone),
    }
}

fn caption(view: &Updates, shelf: &Shelf) -> String {
    let waits = waits(view, shelf).len();
    let differs = match (shelf, shelf.updates().len()) {
        (Shelf::Channels(channels), _) => Some(channels_caption(channels)),
        (Shelf::Pack(_), 0) if waits > 0 => None,
        (Shelf::Pack(_), 0) => Some("Every app runs this node's pack".to_owned()),
        (Shelf::Pack(_), 1) => Some("1 differs from this node's pack".to_owned()),
        (Shelf::Pack(_), more) => Some(format!(
            "{} differ from this node's pack",
            design::grouped(more as u64)
        )),
    };
    let waits = (waits > 0).then(|| format!("{} not allowed yet", design::grouped(waits as u64)));
    let votes = match shelf {
        Shelf::Pack(pack) => !pack.voices.is_empty(),
        Shelf::Channels(_) => false,
    };
    let votes = votes.then(|| "you hold a validator vote".to_owned());
    let said: Vec<String> = [differs, waits, votes].into_iter().flatten().collect();
    said.join(" · ")
}

fn waits<'a>(view: &Updates, shelf: &'a Shelf) -> Vec<&'a str> {
    let same = shelf.same().into_iter();
    same.filter(|app| view.lacks(app).is_some()).collect()
}

fn channels_caption(channels: &Channels) -> String {
    match channels.follows {
        false => "No release channel followed".to_owned(),
        true => {
            let count = many(channels.updates.len(), "update", "updates");
            let mut from: Vec<&str> = channels
                .updates
                .iter()
                .map(|update| update.channel.as_str())
                .collect();
            from.sort_unstable();
            from.dedup();
            match from.is_empty() {
                true => "Up to date".to_owned(),
                false => format!("{count} from {}", joined(&from)),
            }
        }
    }
}

fn danger(words: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(words.into())
}

fn problem(view: &Updates, ladder: &Ladder, theme: &Theme) -> Vec<Div> {
    let lines = view.problem.iter();
    lines
        .map(|line| danger(line.clone(), ladder, theme))
        .collect()
}

fn warning(words: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.warning)
        .child(words.into())
}

fn code(id: &str) -> Div {
    design::mono(id.to_owned()).whitespace_normal()
}

fn heading(words: impl Into<SharedString>, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words.into())
}

fn shelf_head(
    view: &Updates,
    shelf: &Shelf,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Updates>,
) -> Div {
    let head = div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::SM);
    match shelf {
        Shelf::Pack(pack) => {
            let left = pack.outdated().len();
            if left == 0 {
                return head;
            }
            let pressed = cx.listener(|view: &mut Updates, _: &ClickEvent, _, cx| {
                view.check_all(cx);
            });
            let label = format!("Check all · {}", design::grouped(left as u64));
            let verb = design::button("updates-check-all", label, ladder, theme, pressed)
                .kind(Kind::Primary)
                .enabled(view.busy.is_none())
                .busy(view.busy == Some(Busy::Checking));
            head.child(div().flex().child(verb))
        }
        Shelf::Channels(channels) => channels_head(head, view, channels, ladder, theme, cx),
    }
}

fn channels_head(
    mut head: Div,
    view: &Updates,
    channels: &Channels,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Updates>,
) -> Div {
    let count = |of: fn(&Update) -> bool| {
        let counted = channels.updates.iter().filter(|update| of(update));
        counted.count()
    };
    let goes = count(Update::goes_by_update_all);
    let others = count(|update| update.waits && !update.yours);
    let in_review = count(|update| matches!(update.stands, channel::Stands::Review(_)));
    if goes > 0 {
        let pressed = cx.listener(|view: &mut Updates, _: &ClickEvent, _, cx| {
            view.update_all(cx);
        });
        let label = format!("Update all · {}", design::grouped(goes as u64));
        let verb = design::button("updates-update-all", label, ladder, theme, pressed)
            .kind(Kind::Primary)
            .enabled(view.busy.is_none())
            .busy(view.busy == Some(Busy::Updating));
        head = head.child(div().flex().child(verb));
    }
    if !channels.follows {
        head = head.child(design::quiet(FOLLOWS_NOTHING, theme));
    }
    if others > 0 {
        head = head.child(design::quiet(NOT_YOURS, theme));
    }
    let reviewed = match in_review {
        0 => None,
        1 => Some("1 update breaks what runs now, so an agent reviews it first.".to_owned()),
        many => Some(format!(
            "{} updates break what runs now, so an agent reviews them first.",
            design::grouped(many as u64)
        )),
    };
    head.children(reviewed.map(|words| design::quiet(words, theme)))
        .children(problem(view, ladder, theme))
}

fn app_row(
    view: &Updates,
    app: &str,
    shelf: &Shelf,
    is_picked: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Updates>,
) -> Stateful<Div> {
    let id = |prefix: &str| ElementId::Name(format!("{prefix}-{app}").into());
    let name = title(shelf, app).to_owned();
    let summary = shelf
        .offered()
        .iter()
        .find(|offered| offered.id == app)
        .map_or_else(|| app.to_owned(), |offered| offered.summary.clone());
    let (word, tone) = state(view, shelf, app);
    let words = design::row_words(design::row_title(name.clone(), ladder, theme))
        .child(design::row_caption(summary, ladder, theme));
    let row = design::row(id("update"), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_shrink_0()
        .child(words)
        .child(design::status(id("update-state"), word, tone, theme));
    let row = match is_picked {
        true => row.bg(theme.accent_soft),
        false => row,
    };
    let chosen = app.to_owned();
    let pressed = cx.listener(move |view: &mut Updates, _: &ClickEvent, _, cx| {
        view.select(chosen.clone(), cx);
    });
    design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(format!("Show {name}"))
        .aria_toggled(if is_picked {
            view::Toggled::True
        } else {
            view::Toggled::False
        })
        .focusable()
        .on_click(pressed)
}

fn shelf_side(
    view: &Updates,
    shelf: &Shelf,
    chosen: Option<&str>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Updates>,
) -> Stateful<Div> {
    let mut side = div()
        .id("updates-shelf")
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(shelf_head(view, shelf, ladder, theme, cx));
    if let Loadable::Failed(refusal) = &*view.nodes {
        let unread = format!(
            "What apps may do on a node could not be read: {}",
            design::sentence(refusal)
        );
        side = side.child(
            danger(unread, ladder, theme)
                .px(design::space::BLOCK)
                .py(design::space::SM),
        );
    }
    let (differs, same) = match shelf {
        Shelf::Pack(_) => ("Differs from the pack", "Same as the pack"),
        Shelf::Channels(_) => ("Updates", "Up to date"),
    };
    let waits = waits(view, shelf);
    let settled = shelf.same().into_iter().filter(|app| !waits.contains(app));
    let groups = [
        (differs, shelf.updates()),
        (NOT_ALLOWED, waits.clone()),
        (same, settled.collect()),
    ];
    for (name, listed) in groups {
        if listed.is_empty() {
            continue;
        }
        side = side.child(
            div()
                .flex_shrink_0()
                .flex()
                .justify_between()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(name)
                .child(design::grouped(listed.len() as u64)),
        );
        for app in listed {
            let is_picked = chosen == Some(app);
            side = side.child(app_row(view, app, shelf, is_picked, ladder, theme, cx));
        }
    }
    side
}

fn together(pack: &Pack, shelf: &Shelf, checked: &Checked, app: &str) -> Vec<(String, Div)> {
    checked
        .apps
        .iter()
        .filter(|(id, _)| id != app)
        .filter_map(|(id, _)| pack.offer(id))
        .map(|offer| {
            let runs = pack.runs.get(&offer.id);
            let live = match runs.filter(|runs| !runs.code.is_empty()) {
                Some(runs) => code(&runs.code),
                None => div().child("not running yet"),
            };
            let pair = div()
                .flex()
                .flex_col()
                .child(live)
                .child("to")
                .child(code(&offer.code));
            (title(shelf, &offer.id).to_owned(), pair)
        })
        .collect()
}

fn who(pack: &Pack, shelf: &Shelf, checked: &Checked) -> Vec<(&'static str, String)> {
    let ways = pack.ways(checked);
    [
        ("Your vote", Whose::By(Way::Vote)),
        ("You", Whose::By(Way::Held)),
        ("Not you", Whose::NotYours),
        ("Nobody now", Whose::AtFounding),
    ]
    .into_iter()
    .filter_map(|(label, whose)| {
        let names: Vec<&str> = ways
            .iter()
            .filter(|(_, by)| *by == whose)
            .map(|(app, _)| title(shelf, &app.id))
            .collect();
        (!names.is_empty()).then(|| (label, names.join(", ")))
    })
    .collect()
}

fn counted(votes: u64, needed: u64) -> String {
    let needed = many(needed as usize, "vote", "votes");
    format!("{} of {needed}, more needed", design::grouped(votes))
}

fn stands_words(pack: &Pack, app: &str, next: &Next) -> String {
    let counted = |votes: u64| counted(votes, pack.needed);
    let goes_next = next.sends().contains(&app);
    if goes_next {
        let votes = match next {
            Next::Send { at, .. } if app != web_app::ID => pack.votes_at(app, *at),
            _ => pack.web_votes(),
        };
        return votes.map_or_else(|| "next".to_owned(), counted);
    }
    match pack.stands(app) {
        Stands::Lands(at) => {
            let lands = format!("lands at block {}", design::grouped(at));
            match pack.votes_to_take_back(app) {
                Some(votes) => format!(
                    "{lands}; {} of {} to take it back",
                    design::grouped(votes),
                    many(pack.needed as usize, "vote", "votes")
                ),
                None => lands,
            }
        }
        Stands::Gathering { votes, .. } => counted(votes),
        Stands::Same | Stands::NotOffered => "runs the new code".to_owned(),
        Stands::Differs => "waits".to_owned(),
    }
}

fn pack_section(on: On, pack: &Pack, app: &str, cx: &mut Context<Updates>) -> Vec<Div> {
    let On {
        view,
        shelf,
        ladder,
        theme,
    } = on;
    let stands = pack.stands(app);
    if stands == Stands::Same {
        if view.lacks(app).is_some() {
            return Vec::new();
        }
        return vec![design::section(theme).child(design::quiet(
            "It runs the code this node's pack carries.",
            theme,
        ))];
    }
    let checked = view.checked.as_ref().filter(|checked| checked.covers(app));
    let waiting = pack.waiting();
    let refused = checked.filter(|checked| !checked.breaks.is_empty());
    if let Some(refused) = refused {
        return vec![refused_section(on, refused, cx)];
    }
    let started = match checked {
        Some(_) => !waiting.is_empty(),
        None => waiting.contains(&app),
    };
    let next = checked.map_or(Next::Nothing, |checked| pack.next(checked));
    let mut sections = Vec::new();
    if started {
        let moving = pack.offered.iter().filter(|offer| {
            let in_set = checked.is_some_and(|checked| checked.covers(&offer.id));
            in_set || waiting.contains(&offer.id.as_str())
        });
        let mut list = design::section(theme).child(heading("Stands", ladder));
        for offer in moving {
            let words = stands_words(pack, &offer.id, &next);
            list = list.child(design::fact(offer.title.clone(), words, ladder, theme));
        }
        sections.push(list);
    }
    if let Some(checked) = checked.filter(|_| !started) {
        let others = together(pack, shelf, checked, app);
        if !others.is_empty() {
            let words = match checked.goes_after_programs(app) {
                true => "Updates first",
                false => "Updates together",
            };
            let mut list = design::section(theme).child(heading(words, ladder));
            for (name, pair) in others {
                list = list.child(design::fact(name, pair, ladder, theme));
            }
            sections.push(list);
        }
        let mut list = design::section(theme).child(heading("Who updates it", ladder));
        for (label, names) in who(pack, shelf, checked) {
            list = list.child(design::fact(label, names, ladder, theme));
        }
        sections.push(list);
    }
    let asks = checked.and_then(|checked| pack.asks_with(checked));
    sections.extend(asks.map(|asks| allows_section(on, pack, asks)));
    sections.push(acts(on, pack, app, started, &next, cx));
    sections
}

fn allows_section(on: On, pack: &Pack, asks: &BTreeMap<String, Row>) -> Div {
    let (ladder, theme) = (on.ladder, on.theme);
    let (title_words, does) = match pack.voices.is_empty() {
        true => (
            NOT_ON_A_NODE,
            "Only the validators' vote allows that, and until it does, this does not work:",
        ),
        false => (
            "Newly allowed on a node",
            "Updating also votes to allow it:",
        ),
    };
    let lead = format!("{ON_A_NODE} The new code does more there. {does}");
    let each = asks.iter().map(|(app, row)| {
        let asks = div().flex().flex_col().children(row.asks());
        design::fact(title(on.shelf, app).to_owned(), asks, ladder, theme)
    });
    design::section(theme)
        .child(heading(title_words, ladder))
        .child(design::quiet(lead, theme))
        .children(each)
}

fn waits_section(on: On, app: &str, cx: &mut Context<Updates>) -> Option<Div> {
    let (view, ladder, theme) = (on.view, on.ladder, on.theme);
    let nodes = view.nodes.ready()?;
    let row = nodes.lacks.get(app)?;
    let asks = row.asks().into_iter();
    let lead = format!("{ON_A_NODE} The code this one runs now also asks to:");
    let section = design::section(theme)
        .child(heading(NOT_ON_A_NODE, ladder))
        .child(design::quiet(lead, theme))
        .children(asks.map(|words| hosting_view::asked(words, ladder)));
    if nodes.voices.is_empty() {
        return Some(section.child(design::quiet(UNTIL_OTHERS_ALLOW, theme)));
    }
    let votes = nodes.votes(row);
    let stands = (votes.cast > 0).then(|| counted(votes.cast, nodes.needed));
    let section =
        section.children(stands.map(|words| design::fact("Stands", words, ladder, theme)));
    if votes.mine_are_in {
        let others = "Your vote is in. Other validators allow it on this page too.";
        return Some(section.child(warning(others, ladder, theme)));
    }
    let chosen = app.to_owned();
    let pressed = cx.listener(move |view: &mut Updates, _: &ClickEvent, _, cx| {
        view.allow(&chosen, cx);
    });
    let verb = design::button("updates-allow", "Allow", ladder, theme, pressed)
        .kind(Kind::Primary)
        .enabled(view.busy.is_none())
        .busy(view.busy == Some(Busy::Allowing));
    let refused = view.not_allowed.iter();
    let section = section
        .child(design::quiet(UNTIL_ALLOWED, theme))
        .children(refused.map(|why| danger(why.clone(), ladder, theme)))
        .child(div().flex().child(verb));
    Some(section)
}

fn refused_section(on: On, checked: &Checked, cx: &mut Context<Updates>) -> Div {
    let (view, ladder, theme) = (on.view, on.ladder, on.theme);
    let asked = checked.asked.clone();
    let again = cx.listener(move |view: &mut Updates, _: &ClickEvent, _, cx| {
        view.check(asked.clone(), cx);
    });
    let verb = design::button("updates-check", "Check again", ladder, theme, again)
        .kind(Kind::Primary)
        .enabled(view.busy.is_none());
    design::section(theme)
        .children(
            checked
                .breaks
                .iter()
                .map(|why| danger(why.clone(), ladder, theme)),
        )
        .child(danger("Nothing was scheduled.", ladder, theme))
        .child(div().flex().child(verb))
}

fn cast_words(pack: &Pack) -> Option<String> {
    let at = pack.cast()?;
    Some(format!(
        "A vote already cast cannot be withdrawn: it can still pass before block {}.",
        design::grouped(at)
    ))
}

fn after_programs_words(shelf: &Shelf, checked: &Checked) -> Option<String> {
    let programs = title(shelf, programs_contract::PROGRAM);
    Some(match checked.after_programs.as_slice() {
        [] => return None,
        [app] => {
            let app = title(shelf, app);
            format!(
                "{app} goes after {programs}: the {programs} this network runs now may refuse a change made for the new one. Check {app} again once {programs} has landed."
            )
        }
        apps => format!(
            "{} more apps go after {programs}: the {programs} this network runs now may refuse changes made for the new one. Check them again once {programs} has landed.",
            design::grouped(apps.len() as u64)
        ),
    })
}

fn next_words(shelf: &Shelf, started: bool, next: &Next) -> Option<String> {
    let checked = |left: usize| match left {
        1 => "Checked: the new code fits what runs.".to_owned(),
        left => format!(
            "Checked: the new code fits what runs, once these {} apps update together.",
            design::grouped(left as u64)
        ),
    };
    let words = match next {
        Next::Nothing => return None,
        Next::NotYours(apps) => {
            let names: Vec<&str> = apps.iter().map(|app| title(shelf, app)).collect();
            format!(
                "You cannot update {}: its holder or the validators' vote does.",
                joined(&names)
            )
        }
        Next::NeedsBulk(apps) => format!(
            "These {} apps update together, all of them or none. This network can do that from protocol {}, so its validators vote that first. Then update them here.",
            design::grouped(*apps as u64),
            abi::version::Version::Bulk as u64
        ),
        Next::Votes(at) => format!(
            "Your votes are in. Other validators vote by updating the same apps here before block {}.",
            design::grouped(*at)
        ),
        Next::WebAppVoted => {
            "Your vote is in. The web app goes up once enough other validators update it here."
                .to_owned()
        }
        Next::VoteWebApp(_) => WEB_APP_GOES_UP.to_owned(),
        Next::Send { at, .. } if started => format!(
            "What is left lands together at block {}.",
            design::grouped(*at)
        ),
        Next::Send { steps, .. } => checked(steps.len()),
    };
    Some(match next {
        Next::Send { web: Some(_), .. } => format!("{words} {WEB_APP_GOES_UP}"),
        _ => words,
    })
}

fn acts(
    on: On,
    pack: &Pack,
    app: &str,
    started: bool,
    next: &Next,
    cx: &mut Context<Updates>,
) -> Div {
    let On {
        view,
        shelf,
        ladder,
        theme,
    } = on;
    let free = view.busy.is_none();
    let judged = view.checked.as_ref().filter(|checked| checked.covers(app));
    let checked = judged.is_some();
    let mine_to_vote = pack.offer(app).is_some_and(|offer| !pack.voted(offer));
    let unchecked = match pack.stands(app) {
        Stands::Differs => !checked,
        Stands::Gathering { .. } => !checked && mine_to_vote,
        _ => false,
    };
    let mut section = design::section(theme);
    if unchecked {
        section = section.child(design::quiet(BEFORE_THE_CHECK, theme));
    }
    let takes_back = started && !pack.take_back(&view.reader).is_empty();
    let words = next_words(shelf, started, next);
    section = section.children(words.map(|words| match next {
        Next::NeedsBulk(_) | Next::Votes(_) | Next::WebAppVoted => warning(words, ladder, theme),
        _ => design::quiet(words, theme),
    }));
    let after_programs = judged.and_then(|checked| after_programs_words(shelf, checked));
    section = section.children(after_programs.map(|words| design::quiet(words, theme)));
    let cast = cast_words(pack).filter(|_| started);
    section = section.children(cast.map(|words| design::quiet(words, theme)));
    section = section.children(problem(view, ladder, theme));
    let mut verbs = div().flex().flex_wrap().gap(design::space::SM);
    if unchecked {
        let asked = vec![app.to_owned()];
        let pressed = cx.listener(move |view: &mut Updates, _: &ClickEvent, _, cx| {
            view.check(asked.clone(), cx);
        });
        let verb = design::button("updates-check", "Check", ladder, theme, pressed)
            .kind(Kind::Primary)
            .enabled(free)
            .busy(view.busy == Some(Busy::Checking));
        verbs = verbs.child(verb);
    }
    let sends = next.sends();
    if let Some(first) = sends.first() {
        let label = match sends.len() {
            1 => format!("Update {}", title(shelf, first)),
            many => format!("Update {} apps", design::grouped(many as u64)),
        };
        let pressed = cx.listener(|view: &mut Updates, _: &ClickEvent, _, cx| view.update(cx));
        let verb = design::button("updates-update", label, ladder, theme, pressed)
            .kind(Kind::Primary)
            .enabled(free)
            .busy(view.busy == Some(Busy::Updating));
        verbs = verbs.child(verb);
    }
    if takes_back {
        let pressed = cx.listener(|view: &mut Updates, _: &ClickEvent, _, cx| view.take_back(cx));
        let verb = design::button("updates-take-back", "Take back", ladder, theme, pressed)
            .enabled(free)
            .busy(view.busy == Some(Busy::TakingBack));
        verbs = verbs.child(verb);
    }
    section.child(verbs)
}

fn facts(shelf: &Shelf, app: &str, ladder: &Ladder, theme: &Theme) -> Div {
    let fact = |label: &'static str, words: String| design::fact(label, words, ladder, theme);
    let runs = shelf.runs().get(app);
    let live = runs
        .filter(|runs| !runs.code.is_empty())
        .map(|runs| design::fact("Live code", code(&runs.code), ladder, theme));
    let facts = div().flex().flex_col().children(live);
    match shelf {
        Shelf::Pack(pack) => {
            let offer = pack.offer(app).filter(|_| pack.stands(app) != Stands::Same);
            let Some(offer) = offer else {
                return facts;
            };
            let params = (!offer.view).then(|| fact("Params", "kept byte for byte".to_owned()));
            facts
                .child(design::fact("New code", code(&offer.code), ladder, theme))
                .child(fact("From", "This node's pack".to_owned()))
                .children(params)
        }
        Shelf::Channels(channels) => {
            let Some(update) = update(channels, app) else {
                return facts;
            };
            let from = format!(
                "{} · release {}",
                update.channel,
                design::grouped(update.release)
            );
            facts
                .child(design::fact("New code", code(&update.code), ladder, theme))
                .child(fact("Release", update.note.clone()))
                .child(fact("From", from))
                .child(fact("Stands", arrival_words(&update.stands)))
        }
    }
}

fn detail(
    view: &Updates,
    shelf: &Shelf,
    app: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Updates>,
) -> Stateful<Div> {
    let refused = view
        .checked
        .as_ref()
        .is_some_and(|checked| checked.covers(app) && !checked.breaks.is_empty());
    let (word, tone) = match refused {
        true => ("Not updated", Tone::Danger),
        false => state(view, shelf, app),
    };
    let line = design::status_line(
        design::row_title(title(shelf, app).to_owned(), ladder, theme)
            .font_weight(FontWeight::MEDIUM),
        Some(design::status("update-detail-state", word, tone, theme).into_any_element()),
        None,
        Some(app.to_owned().into()),
        ladder,
        theme,
    );
    let top = design::section(theme)
        .child(line)
        .child(facts(shelf, app, ladder, theme));
    let on = On {
        view,
        shelf,
        ladder,
        theme,
    };
    let checked = view.checked.as_ref().filter(|checked| checked.covers(app));
    let asks = match shelf {
        Shelf::Pack(pack) => checked.and_then(|checked| pack.asks_with(checked)),
        Shelf::Channels(_) => None,
    };
    let waits = match asks.is_some_and(|asks| asks.contains_key(app)) {
        true => None,
        false => waits_section(on, app, cx),
    };
    let sections = match shelf {
        Shelf::Pack(pack) => pack_section(on, pack, app, cx),
        Shelf::Channels(_) => Vec::new(),
    };
    div()
        .id("updates-detail")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
        .child(top)
        .children(waits)
        .children(sections)
}

fn picked(view: &Updates, shelf: &Shelf) -> Option<String> {
    let selected = view
        .selected
        .clone()
        .filter(|id| shelf.runs().contains_key(id));
    selected.or_else(|| {
        let listed = [shelf.updates(), waits(view, shelf), shelf.same()];
        let first = listed.into_iter().flatten().next();
        first.map(str::to_owned)
    })
}

fn back(cx: &mut Context<Updates>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let entity = cx.entity().downgrade();
    move |_, _, cx| {
        let _ = entity.update(cx, Updates::back);
    }
}

fn shown(
    view: &Updates,
    shelf: &Shelf,
    touch: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Updates>,
) -> AnyElement {
    let page = || design::page("updates-page", "Updates", Nav::Child, ladder, theme);
    let Some(app) = picked(view, shelf) else {
        let empty = design::empty_state(
            "updates-empty",
            "download",
            "Nothing to compare",
            "The node this app is connected to offers no code for what this network runs.",
            ladder,
            theme,
        );
        return page().child(empty).into_any_element();
    };
    let on_its_page = touch && view.opened;
    if on_its_page {
        let name = title(shelf, &app).to_owned();
        let back = Nav::back(1, back(cx));
        return design::page("updates-app-page", name, back, ladder, theme)
            .caption(app.clone())
            .child(detail(view, shelf, &app, ladder, theme, cx))
            .into_any_element();
    }
    if touch {
        return page()
            .caption(caption(view, shelf))
            .child(shelf_side(view, shelf, None, ladder, theme, cx).flex_1())
            .into_any_element();
    }
    let side = shelf_side(view, shelf, Some(&app), ladder, theme, cx)
        .w(design::widths::SIDE)
        .flex_none()
        .border_r_1()
        .border_color(theme.border);
    let body = div()
        .flex()
        .flex_1()
        .min_h(px(0.))
        .child(side)
        .child(detail(view, shelf, &app, ladder, theme, cx));
    page()
        .caption(caption(view, shelf))
        .child(body)
        .into_any_element()
}

impl Render for Updates {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &design::ladder(touch);
        let shelf = self.shelf.ready().cloned();
        let page = match &shelf {
            Some(shelf) => shown(self, shelf, touch, ladder, &theme, cx),
            None => {
                let page = design::page("updates-page", "Updates", Nav::Child, ladder, &theme);
                match &*self.shelf {
                    Loadable::Failed(refusal) => {
                        let retry = cx.listener(|view: &mut Updates, _: &ClickEvent, _, cx| {
                            view.reread(cx);
                        });
                        let words = design::sentence(refusal);
                        page.child(design::refused("updates", words, ladder, &theme, retry))
                            .into_any_element()
                    }
                    _ => {
                        let reading = design::waiting("updates-reading", "Reading", &theme);
                        page.child(div().p(design::space::BLOCK).child(reading))
                            .into_any_element()
                    }
                }
            }
        };
        let deeper = touch && shelf.is_some() && self.opened;
        div()
            .id("updates")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                root.on_back(cx.listener(|view: &mut Updates, _: &BackEvent, _, cx| view.back(cx)))
            })
            .child(page)
    }
}
