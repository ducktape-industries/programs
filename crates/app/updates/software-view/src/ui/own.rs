//! The pane of an app this network made itself (README): the version that runs and the one before it,
//! a file chosen as the next one, who looks after the app, and taking it off. Whoever holds the app
//! does each of these alone, and anyone else asks for it. And where an app that is not here yet is
//! added, by an agent or from its file.
use program::source::Source;
use view::design::{Kind, Tone};
use view::prelude::*;
use view::{Div, Stateful};
use vote_view::ui::NEEDS_AN_ACCOUNT;

use super::detail::{self, Named};
use super::undo::day_and_clock;
use super::vote::{self, Act, Way};
use super::words::joined;
use super::{On, adding, codes, full_title, group, heading, under_way, unread, update, verb, went};
use crate::keeper::{Keeper, Kept};
use crate::own::Chosen;
use crate::pack::{Checked, Stands};
use crate::picked::Shown;
use crate::undo::why_not;
use crate::{Busy, Place, Software};

fn kept<'a>(on: On<'a>, app: &str) -> Option<&'a Kept> {
    on.view.shown(app)?.as_ref().ok()?.kept.as_ref()
}

fn source_words(source: &Source) -> String {
    let short = source.commit.get(..7).unwrap_or(&source.commit);
    let commit = say!(commit_commit, commit = short);
    match source.repo.is_empty() {
        true => commit,
        false => format!("{}, {commit}", source.repo),
    }
}

/// Where the code an app of this network is to change to was built from, as far as the code says.
pub fn comes_from(on: On, app: &str) -> Option<Div> {
    let code = &on.shelf.pack.offer(app)?.code;
    let source = kept(on, app)?.sources.get(code)?;
    let words = source_words(source);
    Some(design::fact(say!(built_from), words, on.ladder, on.theme))
}

/// Whether the reader may change the app now: one thing happens to it at a time.
fn may_act(on: On, app: &str) -> bool {
    on.view.reader.account.is_some() && on.shelf.pack.is_at_rest(app)
}

fn version(on: On, title: String, caption: String, end: Option<AnyElement>) -> Div {
    let says_more = !caption.is_empty();
    let caption = says_more.then(|| design::row_caption(caption, on.ladder, on.theme));
    let words = design::row_words(full_title(on, title)).children(caption);
    div()
        .flex()
        .items_center()
        .gap(design::space::LG)
        .min_h(on.ladder.hit)
        .child(words)
        .children(end)
}

fn the_one_that_runs(on: On, app: &str, kept: &Kept) -> Option<Div> {
    let runs = on.shelf.pack.runs.get(app)?;
    let brought = kept.brought.as_ref();
    let by = brought.map(|brought| match &brought.by {
        Some(name) => say!(by_name, name),
        None => say!(approved_here).to_owned(),
    });
    let source = kept.sources.get(&runs.code).map(source_words);
    let caption: Vec<String> = by.into_iter().chain(source).collect();
    let caption = caption.join(" · ");
    let changed = runs.before.as_ref().map(|before| before.time);
    let Some(time) = brought.map(|brought| brought.time).or(changed) else {
        return Some(version(on, say!(runs_now).to_owned(), caption, None));
    };
    let now = div()
        .flex_none()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.muted)
        .child(say!(runs_now));
    let when = design::capital(&day_and_clock(on, time));
    Some(version(on, when, caption, Some(now.into_any_element())))
}

fn the_one_before(
    on: On,
    app: &str,
    (shown, kept): (&Shown, &Kept),
    cx: &mut Context<Software>,
) -> Vec<Div> {
    let runs = on.shelf.pack.runs.get(app);
    let Some(before) = runs.and_then(|runs| runs.before.as_ref()) else {
        return Vec::new();
    };
    if before.undone {
        let words = say!(last_update_was_undone_choose);
        return vec![design::quiet(words, on.theme)];
    }
    let undo = shown.undo.as_ref().filter(|_| may_act(on, app));
    let stays = undo.and_then(|undo| undo.no_way_back.as_ref());
    let goes_back = undo.is_some() && stays.is_none();
    let press = goes_back.then(|| {
        let label = match kept.may.changes {
            true => say!(go_back_to_this),
            false => say!(ask_to_go_back),
        };
        let undoes = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.undo(cx));
        let id = ("apps-undo", label.to_owned());
        let press = verb(on, id, Kind::Outline, Busy::Undoing, undoes);
        press.flex_none().into_any_element()
    });
    let title = design::capital(say!(version_before));
    let source = kept.sources.get(&before.code).map(source_words);
    let why = stays.map(|why| why_not(on.shelf.pack.called(app), why, true));
    let why = why.map(|why| design::quiet(why, on.theme));
    let row = version(on, title, source.unwrap_or_default(), press);
    [row].into_iter().chain(why).collect()
}

fn chooses(on: On, label: &str, kind: Kind, cx: &mut Context<Software>) -> Div {
    let chooses = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.choose_a_file(cx));
    let id = ("apps-choose-file", label.to_owned());
    verb(on, id, kind, Busy::Choosing, chooses)
}

fn versions(on: On, app: &str, read: (&Shown, &Kept), cx: &mut Context<Software>) -> Div {
    let file = may_act(on, app);
    let file = file.then(|| chooses(on, say!(update_from_file), Kind::Outline, cx));
    let is_nobody = on.view.reader.account.is_none();
    let is_nobody = is_nobody.then(|| design::quiet(NEEDS_AN_ACCOUNT, on.theme));
    group()
        .child(heading("apps-head-versions", say!(versions), on))
        .children(the_one_that_runs(on, app, read.1))
        .children(the_one_before(on, app, read, cx))
        .children(under_way(on, Busy::Undoing))
        .children(went(on, &[Busy::Undoing]))
        .children(file)
        .children(is_nobody)
        .children(under_way(on, Busy::Choosing))
        .children(went(on, &[Busy::Choosing]))
}

fn it_fits(on: On, app: &str, checked: Option<&Checked>) -> Option<Div> {
    let pack = &on.shelf.pack;
    let checked = checked.filter(|checked| !pack.left(checked).is_empty())?;
    let keeps_nothing = pack.offer(app).is_some_and(|offer| offer.view);
    let is_for_good = checked.for_good.contains_key(app);
    let says = match (pack.goes_back(app), keeps_nothing || is_for_good) {
        (true, _) => say!(this_file_is_version_before).to_owned(),
        (false, true) => say!(it_fits_what_runs_here).to_owned(),
        (false, false) => say!(it_fits_and_title_keeps, title = on.shelf.pack.called(app)),
    };
    Some(design::quiet(says, on.theme))
}

fn leaves(on: On, cx: &mut Context<Software>) -> Div {
    let leaves = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.leave_the_file(cx));
    let (id, label) = ("apps-leave-file", say!(cancel));
    let leaves = design::button(id, label, on.ladder, on.theme, leaves);
    let leaves = leaves.kind(Kind::Outline).enabled(on.view.busy.is_none());
    div().flex().child(leaves)
}

/// The file the reader chose, and what it was built from.
fn file(on: On, chosen: &Chosen) -> [Option<Div>; 2] {
    let file = format!("{} · {}", chosen.file, design::bytes(chosen.len));
    let file = design::fact(say!(file), file, on.ladder, on.theme);
    [Some(file), comes_from(on, &chosen.app)]
}

/// An app that is not here yet, from the file the reader chose.
fn first_version(on: On, chosen: &Chosen, cx: &mut Context<Software>) -> Div {
    let (app, theme) = (chosen.app.as_str(), on.theme);
    let new = group().children(file(on, chosen).into_iter().flatten());
    let leaves = leaves(on, cx);
    let shown = match on.view.shown(app) {
        Some(Ok(shown)) => shown,
        Some(Err(why)) => return new.child(adding::unread_line(why, on, cx)).child(leaves),
        None => return new.child(unread::reading("apps-pane", on)).child(leaves),
    };
    let titles = on.shelf.pack.called(app);
    let is_alone = shown.adds_directly();
    let (label, keeper) = match is_alone {
        true => (
            say!(add_titles, titles),
            Some(say!(you_from_moment_it_runs)),
        ),
        false => (say!(start_vote_to_add_titles, titles), None),
    };
    let keeper = keeper.map(|you| design::fact(say!(who_looks_after_it), you, on.ladder, theme));
    let act = Act {
        named: ("apps-add", &label),
        kind: Kind::Primary,
        busy: Busy::Adding,
    };
    let way = Way {
        is_alone,
        beside: Some(leaves),
    };
    new.children(keeper)
        .children(adding::comes_with(on, shown))
        .child(design::quiet(say!(what_this_app_can_do), theme))
        .child(vote::makes(on, way, act, Software::add, cx))
        .children(went(on, &[Busy::Adding]))
}

fn new_version(on: On, chosen: &Chosen, may_alone: bool, cx: &mut Context<Software>) -> Div {
    let (pack, app) = (&on.shelf.pack, chosen.app.as_str());
    let new = group()
        .child(heading("apps-head-new-version", say!(new_version), on))
        .children(file(on, chosen).into_iter().flatten());
    let beside = Some(leaves(on, cx));
    if let Some(why) = on.view.unfit(app) {
        return new.child(update::stays_behind(on, app, why, beside, cx));
    }
    let checked = detail::checked(on, app);
    let asks = checked.and_then(|checked| pack.asks_with(checked));
    let other = pack.other_vote(app);
    let other = other.map(|vote| vote::other(on, &[on.shelf.pack.called(app)], vote, pack.needed));
    let way = Way {
        is_alone: may_alone && checked.is_none_or(|checked| checked.is_only(app)),
        beside,
    };
    new.children(it_fits(on, app, checked))
        .children(asks.map(|asks| update::allows(on, asks)))
        .children(other)
        .child(update::starts(on, app, way, cx))
}

/// What is new for the app or on its way.
fn comes(on: On, app: &str, cx: &mut Context<Software>) -> Vec<Div> {
    let pack = &on.shelf.pack;
    let removal = pack.vote_to_remove(app);
    let removal = removal.map(|vote| vote::open(on, say!(in_vote_to_remove_it), vote, pack.needed));
    let is_next = |chosen: &&Chosen| chosen.app == app && pack.stands(app) == Stands::Differs;
    let may_alone = kept(on, app).is_some_and(|kept| kept.may.changes);
    let news = match pack.chosen.as_ref().filter(is_next) {
        Some(chosen) if on.shelf.runs(app) => vec![new_version(on, chosen, may_alone, cx)],
        Some(chosen) => vec![first_version(on, chosen, cx)],
        None if on.shelf.runs(app) => update::groups(on, app, cx),
        None => adding::groups(on, app, cx),
    };
    let first = update::did_not_change(on, app).into_iter().chain(removal);
    first.chain(news).collect()
}

fn keeper_words(keeper: &Keeper, is_always_approved: bool) -> String {
    let (named, count, is_the_reader) = match keeper {
        Keeper::Approvers => return say!(whoever_approves_changes_here_looks).to_owned(),
        Keeper::Accounts {
            others,
            is_the_reader,
        } => {
            let named: Vec<&str> = others.iter().map(String::as_str).collect();
            (joined(&named), others.len(), *is_the_reader)
        }
        Keeper::Team {
            name,
            is_the_reader,
        } => (name.clone(), 1, *is_the_reader),
    };
    if is_always_approved {
        return match is_the_reader {
            true => say!(you_look_after_it_but).to_owned(),
            false => say!(named_look_after_it_but, named),
        };
    }
    match (keeper, is_the_reader) {
        (Keeper::Team { .. }, true) => say!(your_team_looks_after_it, team = named),
        (Keeper::Team { .. }, false) => say!(team_looks_after_it, team = named),
        (_, true) if count == 0 => say!(you_alone_look_after_it).to_owned(),
        (_, true) => say!(you_and_others_look_after, others = named),
        (_, false) => say!(named_look_after_it, named, count),
    }
}

fn keeper(on: On, kept: &Kept) -> Option<Div> {
    let words = keeper_words(kept.keeper.as_ref()?, kept.is_always_approved);
    let keeper = group().child(heading("apps-head-keeper", say!(who_looks_after_it), on));
    Some(keeper.child(design::quiet(words, on.theme)))
}

fn removal(on: On, app: &str, kept: &Kept, cx: &mut Context<Software>) -> Option<Div> {
    let runs = on.shelf.pack.runs.get(app).filter(|_| may_act(on, app))?;
    let keeps = (!runs.is_view).then(|| say!(everything_it_keeps_is_deleted));
    let title = on.shelf.pack.called(app);
    let is_alone = kept.may.removes;
    let label = match is_alone {
        true => say!(remove_title, title),
        false => say!(ask_to_remove_title, title),
    };
    let act = Act {
        named: ("apps-remove", &label),
        kind: Kind::Danger,
        busy: Busy::Removing,
    };
    let way = Way {
        is_alone,
        beside: None,
    };
    let removal = group()
        .child(heading("apps-head-remove", say!(remove), on))
        .children(keeps.map(|words| design::quiet(words, on.theme)))
        .child(vote::makes(on, way, act, Software::remove, cx))
        .children(went(on, &[Busy::Removing]));
    Some(removal)
}

/// The way to where the reader adds an app of their own.
pub fn way_to_add(on: On, cx: &mut Context<Software>) -> impl IntoElement {
    let opens = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| {
        view.select(Place::Own, cx);
    });
    let (id, label) = ("apps-add-own", say!(add_your_own_app));
    design::button(id, label, on.ladder, on.theme, opens).kind(Kind::Outline)
}

/// Where the reader adds an app that is not here yet.
pub fn adds(on: On, by: Named, cx: &mut Context<Software>) -> Stateful<Div> {
    let (ladder, theme) = (on.ladder, on.theme);
    let title = super::title(Some(on.shelf), &Place::Own);
    let head = detail::head(on, by, title, None::<(String, Tone)>, None);
    let ways = [
        say!(tell_agent_here_what_you),
        say!(if_you_have_app_already),
    ];
    let chooses = match on.view.reader.account {
        Some(_) => chooses(on, say!(choose_file), Kind::Primary, cx),
        None => design::quiet(NEEDS_AN_ACCOUNT, theme),
    };
    let guide = on.view.app_guide.ready().map(|address| {
        let link = design::link(
            "apps-own-guide",
            say!(how_app_is_made),
            address.as_str(),
            ladder,
            theme,
        );
        div().flex().child(link)
    });
    let ways = group()
        .children(ways.map(|words| design::quiet(words, theme)))
        .children(guide)
        .child(design::quiet(say!(uploaded_app_files_stay), theme))
        .child(chooses)
        .children(under_way(on, Busy::Choosing))
        .children(went(on, &[Busy::Choosing]));
    detail::scrolls("apps-detail").child(design::section(theme).child(head).child(ways))
}

pub fn pane(on: On, app: &str, by: Named, cx: &mut Context<Software>) -> Stateful<Div> {
    let theme = on.theme;
    let section = |group: Div| design::section(theme).child(group);
    let is_unread = on.shelf.runs(app) && on.view.is_reading(app);
    let shown = on.view.shown(app).and_then(|shown| shown.as_ref().ok());
    let read = shown.and_then(|shown| Some((shown, shown.kept.as_ref()?)));
    let read = read.filter(|_| on.shelf.runs(app));
    let mut groups = comes(on, app, cx);
    groups.extend(detail::waits(on, app, cx));
    if let Some(read) = read {
        groups.push(versions(on, app, read, cx));
        groups.extend(keeper(on, read.1));
    }
    if is_unread {
        groups.push(div().child(unread::reading("apps-own", on)));
    }
    groups.extend(detail::offers(on, app, cx));
    let mut groups = groups.into_iter();
    let first = design::section(theme).child(detail::line(on, app, by));
    let node = detail::on_a_node(on, app, cx).filter(|_| !is_unread);
    let code = codes::section(on, app, cx).filter(|_| !is_unread);
    let removal = read.and_then(|(_, kept)| removal(on, app, kept, cx));
    detail::scrolls("apps-detail")
        .child(first.children(groups.next()))
        .children(groups.map(section))
        .children(detail::about(on, app))
        .children(node)
        .children(code)
        .children(removal.map(section))
}
