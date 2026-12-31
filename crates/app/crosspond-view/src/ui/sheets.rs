//! What is asked for over the page: connecting by a link, which repositories a network may copy, copying
//! one of its own, and the questions before a network is let go or kept out.
use crosspond_contract::{Connection, LONGEST_WHY, LinkId, Position};
use forge_sync_contract::Shared;
use view::design::{Kind, space};
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, Rems, Stateful};

use super::request::ticked;
use super::{Click, Look, about_it, clicked, heading, named, of, quiet, said, verb};
use crate::press::{Change, Of};
use crate::reads::{self, MESSAGES, REPOSITORIES, Stands};
use crate::{Links, Over, Ticked, turns, words};

/// How many repositories are listed at once, and how many there are before one is found by name.
const LISTED: usize = 60;
const FOUND_BY_NAME: usize = 8;
const REASON: Rems = design::rem(88.);

pub(super) fn over(look: Look, cx: &mut Context<Links>) -> Option<AnyElement> {
    let between = look.view.between();
    let sheet = match look.view.over? {
        Over::Connect => connect(look, cx),
        Over::Share => share(look, between?, cx),
        Over::Copy => {
            let between = between?;
            copy(look, between, between.link?, cx)
        }
        Over::Disconnect => disconnect(look, between?, cx),
        Over::KeepOut => keep_out(look, between?, cx),
    };
    Some(sheet)
}

struct Asks {
    title: String,
    body: Vec<AnyElement>,
    /// What comes of the press, over it.
    foot: Option<String>,
}

fn sheet(
    look: Look,
    Asks { title, body, foot }: Asks,
    verb: design::Button<Click>,
    cx: &mut Context<Links>,
) -> AnyElement {
    let (ladder, theme) = (look.ladder(), look.theme());
    let closes = cx.listener(|view: &mut Links, _: &(), _, cx| view.closes(cx));
    let cancel = clicked(cx, Links::closes);
    let cancel = design::button("crosspond-cancel", say!(cancel), ladder, theme, cancel);
    let foot = foot.into_iter().chain(look.comes_of_it());
    let foot = foot.map(|words| quiet(words, look));
    let inside = div()
        .id("crosspond-asks")
        .flex()
        .flex_col()
        .gap(space::MD)
        .px(space::BLOCK)
        .pt(space::SM)
        .pb(space::LG)
        .children(body)
        .children(foot)
        .children(said(look.on.setting, look))
        .child(design::form_verbs(cancel.kind(Kind::Quiet), verb));
    let head = design::sheet_title("crosspond-sheet", title.clone(), ladder, theme);
    design::changing_sheet("crosspond-over", title, ladder, theme)
        .on_dismiss(closes)
        .child(div().flex().flex_col().child(head).child(inside))
        .into_any_element()
}

fn group(title: Stateful<Div>, lines: Vec<Stateful<Div>>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .child(title)
        .children(lines)
        .into_any_element()
}

fn connect(look: Look, cx: &mut Context<Links>) -> AnyElement {
    let (ladder, theme) = (look.ladder(), look.theme());
    let drafts = &look.view.drafts;
    let typed = drafts.address.text();
    let read = reads::address(&typed, look.known.home);
    let is_blank = typed.trim().is_empty();
    let problem = read.as_ref().err().filter(|_| !is_blank);
    let label = say!(its_link);
    let pasted = cx.listener(|view: &mut Links, _: &TextChange, _, cx| view.reads_pasted(cx));
    let input = Input::new("crosspond-connect-link", &drafts.address, label)
        .autocorrect(false)
        .on_change(pasted);
    let link = design::field(input, ladder, theme)
        .label(label)
        .caption(say!(somebody_there_copies_it))
        .mono()
        .when_some(problem.map(|why| why.said()), |field, why| {
            field.problem(why)
        });
    let name = read.as_ref().ok().map(|address| address.name.clone());
    let title = match &name {
        Some(name) => say!(what_name_may_use_here, name),
        None => say!(what_it_may_use_here).to_owned(),
    };
    let picked = look.view.picked_apps();
    let heading = heading("crosspond-connect-apps", title, look);
    let ticks = match &picked {
        Some(picked) => group(heading, each_app(look, picked, cx)),
        None => {
            let block = match look.view.pasted.failed() {
                Some(refusal) => {
                    let again = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| {
                        view.reads_pasted(cx);
                    });
                    let why = design::sentence(refusal);
                    design::refused("crosspond-pasted", why, ladder, theme, again)
                }
                None => design::reading(
                    "crosspond-pasted-reading",
                    say!(reading_what_it_uses),
                    theme,
                ),
            };
            group(heading, vec![block])
        }
    };
    let label = say!(why_for_its_owner);
    let input = Textarea::new("crosspond-connect-why", &drafts.why, label);
    let is_too_long = drafts.why.text().trim().len() > LONGEST_WHY;
    let why = design::field(input.w_full().min_h(REASON), ladder, theme).label(label);
    let why = why.when(is_too_long, |why| why.problem(say!(this_is_too_long)));
    let roles = look.asked_for(&picked.unwrap_or_default());
    let is_whole = !roles.is_empty() & !is_too_long & read.is_ok();
    let to = read.ok();
    let change = Change::Connect {
        of: Of {
            network: to.as_ref().map(|to| to.network).unwrap_or_default(),
            name: to.map(|to| to.name).unwrap_or_default(),
        },
        address: typed.trim().to_owned(),
        roles,
        why: drafts.why.text().trim().to_owned(),
    };
    let may = look.view.may(&change) & is_whole & !look.on.setting.is_busy();
    let asks = verb(look, say!(ask_to_connect), change, cx)
        .kind(Kind::Primary)
        .enabled(may);
    let is_connected =
        matches!(look.view.pasted.ready(), Some(Stands::Between(known)) if known.link.is_some());
    let asks_whom = name.filter(|_| !is_connected);
    let inside = Asks {
        title: say!(connect_with_a_network).to_owned(),
        body: vec![link.into_any_element(), ticks, why.into_any_element()],
        foot: asks_whom.map(|name| say!(names_owner_gets_a_request, name)),
    };
    sheet(look, inside, asks, cx)
}

/// The apps here to tick for the network to connect with.
fn each_app(look: Look, picked: &[String], cx: &mut Context<Links>) -> Vec<Stateful<Div>> {
    let ticks = look.known.apps().map(|app| {
        let role = app.role.clone();
        let says = match role == REPOSITORIES {
            true => say!(you_pick_which_next).to_owned(),
            false => words::says(app),
        };
        let words = (words::title(app), says);
        let is_on = picked.contains(&role);
        let id = format!("crosspond-connect-{role}");
        let mut turned = picked.to_vec();
        turns(&mut turned, &role);
        let press = move |view: &mut Links, cx: &mut Context<Links>| {
            view.drafts.ticked = Some(Ticked {
                of: view.pasted_of,
                roles: turned.clone(),
            });
            cx.notify();
        };
        ticked(look, id, words, is_on, true, press, cx)
    });
    ticks.collect()
}

impl Links {
    /// What the network the pasted link leads to may use here: as the reader ticked it for that one, else as
    /// it stands, since one that is left unticked is turned off. One this network knows nothing of starts with
    /// what was ticked before its link came, or with messages. None until it is read how it stands.
    fn picked_apps(&self) -> Option<Vec<String>> {
        let ticked = self.drafts.ticked.as_ref();
        if let Some(ticked) = ticked.filter(|ticked| ticked.of == self.pasted_of) {
            return Some(ticked.roles.clone());
        }
        let stands = match self.pasted_of {
            Some(_) => Some(self.pasted.ready()?),
            None => None,
        };
        let stands: Vec<String> = match stands {
            Some(Stands::Between(known)) => known.ours.open().map(str::to_owned).collect(),
            Some(Stands::KeptOut(_) | Stands::Nothing) | None => Vec::new(),
        };
        if !stands.is_empty() {
            return Some(stands);
        }
        let ticked = ticked.map(|ticked| ticked.roles.clone());
        Some(ticked.unwrap_or_else(|| vec![MESSAGES.to_owned()]))
    }

    /// What the network shown may copy as the reader has picked it, or as it stands.
    fn picked_repos(&self) -> Shared {
        let sharing = self.uses.ready().and_then(|uses| uses.sharing.as_ref());
        let stands = sharing.map(|sharing| &sharing.repos);
        let picked = self.drafts.shared.as_ref().or(stands).cloned();
        picked.unwrap_or(Shared::These(Vec::new()))
    }

    /// Between all of them and the ones that are picked by name.
    fn picks_repos(&mut self, at: usize, cx: &mut Context<Self>) {
        self.drafts.shared = match (at, self.picked_repos()) {
            (0, Shared::All) => {
                let sharing = self.uses.ready().and_then(|uses| uses.sharing.as_ref());
                let stood = sharing.map(|sharing| &sharing.repos);
                let named = stood.filter(|stood| **stood != Shared::All);
                Some(named.cloned().unwrap_or(Shared::These(Vec::new())))
            }
            (1, Shared::These(_)) => Some(Shared::All),
            _ => return,
        };
        cx.notify();
    }

    fn turns_a_repo(&mut self, repo: &str, cx: &mut Context<Self>) {
        if let Shared::These(mut repos) = self.picked_repos() {
            turns(&mut repos, repo);
            repos.sort();
            self.drafts.shared = Some(Shared::These(repos));
            cx.notify();
        }
    }
}

fn share(look: Look, network: &Connection, cx: &mut Context<Links>) -> AnyElement {
    let (view, ladder, theme) = (look.view, look.ladder(), look.theme());
    let picked = view.picked_repos();
    let at = usize::from(picked == Shared::All);
    let title = say!(what_may_name_copy, name = named(network));
    let moves = cx.processor(|view: &mut Links, at: usize, _, cx| view.picks_repos(at, cx));
    let presses = cx.listener(|view: &mut Links, press: &design::Press, _, cx| {
        view.picks_repos(press.index, cx);
    });
    let radios = design::composite("crosspond-share-which", Role::RadioGroup, title.clone())
        .active(at, 2)
        .wrap()
        .on_move(moves)
        .on_press(presses);
    let items = radios.items();
    let which = [say!(only_these), say!(every_repository)].into_iter();
    let which = which.enumerate().map(|(index, label)| {
        let is_on = index == at;
        let row = div()
            .id(format!("crosspond-share-{index}"))
            .flex()
            .items_center()
            .gap(space::LG)
            .min_h(ladder.row)
            .child(design::radio(is_on, theme))
            .child(design::beside(div()).child(design::row_title(label, ladder, theme)))
            .aria_label(label)
            .aria_toggled(is_on.into());
        items.item(index, design::pressed_row(row, ladder), Role::RadioButton)
    });
    let which: Vec<_> = which.collect();
    let which = radios.build().flex().flex_col().children(which);
    let mut body = vec![which.into_any_element()];
    if let Shared::These(repos) = &picked {
        body.extend(each_repo(look, repos, cx));
    }
    let sharing = view.uses.ready().and_then(|uses| uses.sharing.as_ref());
    let is_changed = sharing.is_some_and(|sharing| sharing.repos != picked);
    let label = match &picked {
        Shared::All => say!(share_every_one).to_owned(),
        Shared::These(repos) if !repos.is_empty() => say!(share_count, count = repos.len()),
        Shared::These(_) if is_changed => say!(share_none).to_owned(),
        Shared::These(_) => say!(share).to_owned(),
    };
    let change = Change::Share {
        of: of(network),
        repos: picked,
        asked: None,
    };
    let may = view.may(&change) & is_changed & !look.on.setting.is_busy();
    let shares = verb(look, label, change, cx)
        .kind(Kind::Primary)
        .enabled(may);
    let foot = Some(say!(unticking_stops_new_versions).to_owned());
    sheet(look, Asks { title, body, foot }, shares, cx)
}

/// The repositories here to tick, those that are ticked first.
fn each_repo(look: Look, picked: &[String], cx: &mut Context<Links>) -> Vec<AnyElement> {
    let (view, ladder, theme) = (look.view, look.ladder(), look.theme());
    let Some(repos) = view.repos.ready() else {
        let block = match view.repos.failed() {
            Some(refusal) => {
                let again = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| {
                    view.reads_repos(cx);
                });
                let why = design::sentence(refusal);
                design::refused("crosspond-repos", why, ladder, theme, again)
            }
            None => design::reading("crosspond-repos-reading", say!(reading_repositories), theme),
        };
        return vec![block.into_any_element()];
    };
    let sharing = view.uses.ready().and_then(|uses| uses.sharing.as_ref());
    let stood = match sharing.map(|sharing| &sharing.repos) {
        Some(Shared::These(stood)) => stood.as_slice(),
        Some(Shared::All) | None => &[],
    };
    let gone = stood.iter().filter(|repo| !repos.contains(repo));
    let here = repos.iter().filter(|repo| !stood.contains(repo));
    let shared = stood.iter().filter(|repo| repos.contains(repo));
    let every: Vec<&String> = shared.chain(gone).chain(here).collect();
    if every.is_empty() {
        return vec![quiet(say!(no_repository_here), look).into_any_element()];
    }
    let sought = view.drafts.find.text().trim().to_lowercase();
    let found: Vec<&String> = (every.iter())
        .filter(|repo| repo.to_lowercase().contains(&sought))
        .copied()
        .collect();
    let mut lines: Vec<AnyElement> = Vec::new();
    if every.len() > FOUND_BY_NAME {
        let label = say!(find_a_repository);
        let input = Input::new("crosspond-find", &view.drafts.find, label)
            .placeholder(label)
            .autocorrect(false);
        let find = design::field(input, ladder, theme).lead("search");
        lines.push(find.into_any_element());
    }
    if found.is_empty() {
        let none = quiet(say!(no_repository_of_that_name), look);
        lines.push(none.into_any_element());
    }
    let ticks = found.iter().take(LISTED).map(|repo| {
        let name = (*repo).clone();
        let id = format!("crosspond-repo-{name}");
        let is_on = picked.contains(&name);
        let press = cx.listener({
            let name = name.clone();
            move |view: &mut Links, _: &ClickEvent, _, cx| view.turns_a_repo(&name, cx)
        });
        design::checkbox(id, name, is_on, true, ladder, theme, press)
    });
    let ticks: Vec<_> = ticks.collect();
    lines.push(div().flex().flex_col().children(ticks).into_any_element());
    let more = found.len().saturating_sub(LISTED);
    if more > 0 {
        let more = about_it(say!(more_are_found_by_name, more), look);
        lines.push(more.into_any_element());
    }
    lines
}

fn copy(look: Look, network: &Connection, link: LinkId, cx: &mut Context<Links>) -> AnyElement {
    let (view, ladder, theme) = (look.view, look.ladder(), look.theme());
    let drafts = &view.drafts;
    let name = named(network);
    let (there, here) = (drafts.there.text(), drafts.here.text());
    let repo = there.trim().to_owned();
    let local = match here.trim() {
        "" => repo.clone(),
        here => here.to_owned(),
    };
    let taken = view.repos.ready();
    let is_taken = !local.is_empty() & taken.is_some_and(|taken| taken.contains(&local));
    let field = |id: &'static str, text: &TextField, label: &'static str| {
        let input = Input::new(id, text, label).autocorrect(false);
        design::field(input, ladder, theme).label(label)
    };
    let there = field("crosspond-copy-there", &drafts.there, say!(its_name_there));
    let here = Input::new("crosspond-copy-here", &drafts.here, say!(its_name_here))
        .placeholder(repo.clone())
        .autocorrect(false);
    let here = design::field(here, ladder, theme)
        .label(say!(its_name_here))
        .when(is_taken, |here| here.problem(say!(there_is_one_here)));
    let is_whole = !repo.is_empty() & !is_taken;
    let change = Change::Copy {
        of: of(network),
        link,
        repo,
        local,
    };
    let may = view.may(&change) & is_whole & !look.on.setting.is_busy();
    let copies = verb(look, say!(copy_it), change, cx)
        .kind(Kind::Primary)
        .enabled(may);
    let inside = Asks {
        title: say!(copy_one_of_names, name),
        body: vec![there.into_any_element(), here.into_any_element()],
        foot: Some(say!(it_copies_what_is_shared, name)),
    };
    sheet(look, inside, copies, cx)
}

fn disconnect(look: Look, network: &Connection, cx: &mut Context<Links>) -> AnyElement {
    let after = match &look.known.position {
        Position::Open { .. } => Some(say!(it_can_come_right_back)),
        Position::Ask => Some(say!(it_may_ask_again)),
        Position::Shut => None,
    };
    let says = [Some(say!(everything_stops_both_ways)), after];
    let says = says.into_iter().flatten();
    let inside = Asks {
        title: say!(disconnect_name_ask, name = named(network)),
        body: says
            .map(|says| quiet(says, look).into_any_element())
            .collect(),
        foot: None,
    };
    let change = Change::Disconnect(of(network));
    let disconnects = verb(look, say!(disconnect), change, cx).kind(Kind::Danger);
    sheet(look, inside, disconnects, cx)
}

fn keep_out(look: Look, network: &Connection, cx: &mut Context<Links>) -> AnyElement {
    let says = [
        say!(everything_stops_both_ways),
        say!(it_cant_connect_or_ask),
    ];
    let says = says.into_iter();
    let inside = Asks {
        title: say!(keep_name_out_ask, name = named(network)),
        body: says
            .map(|says| quiet(says, look).into_any_element())
            .collect(),
        foot: None,
    };
    let change = Change::KeepOut(of(network));
    let keeps_out = verb(look, say!(keep_out), change, cx).kind(Kind::Danger);
    sheet(look, inside, keeps_out, cx)
}
