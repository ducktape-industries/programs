//! A network that is connected: what it asks for, each app with what either side says, what each app here
//! has between the two, and the ways to end it.
use chat_contract::PROGRAM as CHAT;
use crosspond_contract::{Connection, LinkId, Usable};
use forge_contract::PROGRAM as FORGE;
use forge_sync_contract::{Mirror, Shared, Sharing, Syncing};
use setting_view::ui::opens_software;
use view::design::{Kind, Tone, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::list::row_id;
use super::{Look, Pane, about_it, clicked, heading, named, of, opens, problems, quiet, section};
use super::{opens_approvals, verb, verbs, votes_of};
use crate::press::Change;
use crate::reads::{MESSAGES, REPOSITORIES, Uses, Waiting};
use crate::{Links, Over, Place, words};

/// How wide the column is that says what the other network has on, and the page that holds one.
const THEIRS: Rems = design::rem(72.);
const COLUMNS: Rems = design::rem(440.);

pub(super) fn pane(
    look: Look,
    network: &Connection,
    link: LinkId,
    cx: &mut Context<Links>,
) -> Pane {
    let name = named(network);
    let uses = look.view.uses.ready();
    let mut blocks: Vec<AnyElement> = Vec::new();
    let problems = problems(look);
    if !problems.is_empty() {
        blocks.push(section(look).children(problems).into_any_element());
    }
    blocks.extend(stuck(look, network).map(IntoElement::into_any_element));
    blocks.extend(asks_for_more(look, network, cx).map(IntoElement::into_any_element));
    let sharing = uses.and_then(|uses| uses.sharing.as_ref());
    let wish = sharing.and_then(|sharing| wish(look, network, sharing, cx));
    blocks.extend(wish.map(IntoElement::into_any_element));
    blocks.extend(votes_of(look, network, Change::Disconnect));
    blocks.push(apps(look, network, cx).into_any_element());
    if let Some(uses) = uses {
        blocks.extend(copies(look, network, uses, cx).map(IntoElement::into_any_element));
    }
    blocks.push(facts(look, network, link, cx).into_any_element());
    blocks.push(ends(look, cx).into_any_element());
    Pane {
        title: name,
        has_a_mark: true,
        stands: Some((say!(connected).to_owned(), Some(Tone::Good))),
        blocks,
    }
}

fn stuck(look: Look, network: &Connection) -> Option<Div> {
    let why = network.stuck.as_ref()?;
    let dot = design::status("crosspond-stuck", "", Tone::Warning, look.theme());
    let words = design::beside(div())
        .text_type(look.ladder().secondary)
        .child(say!(not_everything_gets_through, why));
    let line = div().flex().items_center().gap(space::SM);
    Some(section(look).child(line.child(dot).child(words)))
}

/// What it asks for, over the answers to it, or over the way to where it is approved.
struct Banner {
    id: &'static str,
    title: String,
    says: Option<&'static str>,
    approval: Option<u64>,
    yes: (&'static str, Change),
    no: Change,
}

fn banner(look: Look, banner: Banner, cx: &mut Context<Links>) -> Div {
    let (yes, change) = banner.yes;
    let answers = match look.request(banner.approval) {
        Some(link) => {
            let id = format!("{}-request", banner.id);
            let open = opens_approvals(look, id, link).kind(Kind::Primary);
            vec![open.into_any_element()]
        }
        None => vec![
            verb(look, yes, change, cx)
                .kind(Kind::Primary)
                .into_any_element(),
            verb(look, say!(no), banner.no, cx).into_any_element(),
        ],
    };
    section(look)
        .bg(look.theme().accent_soft)
        .child(heading(banner.id, banner.title, look))
        .children(banner.says.map(|says| quiet(says, look)))
        .child(verbs(answers))
}

fn asks_for_more(look: Look, network: &Connection, cx: &mut Context<Links>) -> Option<Div> {
    let asks = network.asks.as_ref()?;
    let roles = look.asked_for(&asks.roles);
    if roles.is_empty() {
        return None;
    }
    let apps = words::titles(roles.iter().map(String::as_str), look.known.every_app());
    let name = named(network);
    let title = say!(name_turned_on_apps, name, apps, network = look.home());
    let accept = Change::Accept {
        of: of(network),
        asked: asks.asked,
        roles: roles.clone(),
        connects: false,
    };
    let decline = Change::Decline {
        of: of(network),
        asked: asks.asked,
        roles,
        connects: false,
    };
    let more = Banner {
        id: "crosspond-asks-for-more",
        title,
        says: None,
        approval: asks.approval,
        yes: (say!(turn_on_here_too), accept),
        no: decline,
    };
    Some(banner(look, more, cx))
}

fn wish(
    look: Look,
    network: &Connection,
    sharing: &Sharing,
    cx: &mut Context<Links>,
) -> Option<Div> {
    let wish = sharing.wish.as_ref()?;
    let (name, repo) = (named(network), wish.repo.clone());
    let repos = match &sharing.repos {
        Shared::All => Shared::All,
        Shared::These(repos) => {
            let with_it = repos.iter().chain([&repo]).cloned();
            Shared::These(with_it.collect())
        }
    };
    let share = Change::Share {
        of: of(network),
        repos,
        asked: Some(wish.asked),
    };
    let title = say!(name_asks_to_copy, name, repo);
    let decline = Change::DontShare {
        of: of(network),
        repo,
        asked: wish.asked,
    };
    let asks = Banner {
        id: "crosspond-wish",
        title,
        says: Some(say!(a_copy_cant_be_taken_back)),
        approval: wish.approval,
        yes: (say!(share_it), share),
        no: decline,
    };
    Some(banner(look, asks, cx))
}

/// Whether the page of a network, beside the list where that stands there, holds a column for either side.
fn holds_columns(look: Look, cx: &Context<Links>) -> bool {
    let list = match design::one_page(design::widths::SIDE, cx) {
        true => design::rem(0.),
        false => design::widths::SIDE,
    };
    let least = (list.0 + COLUMNS.0) * f32::from(cx.rem_size());
    let is_wide = cx.measure(move |size| f32::from(size.width) >= least);
    !look.ladder().touch & is_wide
}

/// Each app here with this network's switch, and what the other one says beside it.
pub(super) fn apps(look: Look, network: &Connection, cx: &mut Context<Links>) -> Div {
    let (ladder, theme) = (look.ladder(), look.theme());
    let has_columns = network.theirs.is_some() && holds_columns(look, cx);
    let column = |id: &'static str, name: String| {
        div()
            .id(id)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .truncate()
            .child(name)
    };
    let head = has_columns.then(|| {
        let theirs = column("crosspond-column-theirs", named(network)).w(THEIRS);
        let ours = column("crosspond-column-ours", look.home().to_owned());
        let ours = ours.max_w(THEIRS).text_right();
        div()
            .flex()
            .items_end()
            .justify_end()
            .gap(space::LG)
            .px(space::BLOCK)
            .pt(space::MD)
            .pb(space::XS)
            .border_b_1()
            .border_color(theme.border)
            .child(theirs.flex_none())
            .child(ours.flex_none())
    });
    let mut rows = div().flex().flex_col().flex_none().children(head);
    for app in look.known.apps() {
        let under = under(look, network, app, cx);
        let row = app_row(look, network, app, has_columns, cx);
        rows = rows
            .child(row.when(!under.is_empty(), |row| row.border_b_0()))
            .children(under);
    }
    let comes = look.comes_of_each();
    let comes = comes.map(|words| quiet(words, look).px(space::BLOCK).py(space::MD));
    rows.children(comes)
}

fn app_row(
    look: Look,
    network: &Connection,
    app: &Usable,
    has_columns: bool,
    cx: &mut Context<Links>,
) -> Stateful<Div> {
    let (ladder, theme) = (look.ladder(), look.theme());
    let name = named(network);
    let title = words::title(app);
    let is_on = network.ours.lets(&app.role);
    let theirs = network.theirs.as_ref().filter(|_| !app.one_sided);
    let is_on_there = theirs.map(|theirs| theirs.lets(&app.role));
    let says = match is_on & (is_on_there == Some(false)) {
        true => say!(works_once_name_turns_it_on, name),
        false => words::says(app),
    };
    let icon = design::icon(words::icon(&app.role), ladder.icon).text_color(theme.muted);
    let words = design::beside(div()).flex().flex_col().gap(space::HAIR);
    let words = words
        .child(design::row_title(title.clone(), ladder, theme))
        .child(about_it(says, look));
    let there = has_columns.then(|| {
        let cell = div()
            .id(format!("crosspond-theirs-{}", app.role))
            .w(THEIRS)
            .flex_none()
            .text_type(ladder.secondary);
        let Some(is_on) = is_on_there else {
            return cell;
        };
        let (stands, tone) = match is_on {
            true => (say!(on), theme.foreground),
            false => (say!(off), theme.muted),
        };
        let heard = say!(app_at_name, app = title, name, stands);
        design::read_as(cell.text_color(tone), heard).child(stands)
    });
    let turn = Change::Turn {
        of: of(network),
        role: app.role.clone(),
        on: !is_on,
    };
    let label = say!(let_name_use, name, apps = title);
    design::row(format!("crosspond-row-{}", app.role), ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::lead(icon))
        .child(words)
        .children(there)
        .child(switch(look, label, is_on, turn, cx))
}

fn switch(
    look: Look,
    label: String,
    is_on: bool,
    change: Change,
    cx: &mut Context<Links>,
) -> Stateful<Div> {
    let may = look.view.may(&change) & !look.on.setting.is_busy();
    let id = change.id();
    let press = clicked(cx, move |view, cx| view.does(change.clone(), cx));
    design::switch(id, label, is_on, may, look.ladder(), look.theme(), press)
}

/// A line of an app's own under its row, set in under its name.
fn own_line(
    look: Look,
    id: &'static str,
    title: String,
    says: Option<String>,
    press: AnyElement,
) -> Stateful<Div> {
    let (ladder, theme) = (look.ladder(), look.theme());
    let words = design::beside(div()).flex().flex_col().gap(space::HAIR);
    let title = div().text_type(ladder.body).child(title);
    let words = words
        .child(title)
        .children(says.map(|says| about_it(says, look)));
    design::row(id, ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::lead(div()))
        .child(words)
        .child(press)
}

/// What an app that is on has of its own between the two networks.
fn under(
    look: Look,
    network: &Connection,
    app: &Usable,
    cx: &mut Context<Links>,
) -> Vec<Stateful<Div>> {
    let uses = look.view.uses.ready();
    let Some(uses) = uses.filter(|_| network.ours.lets(&app.role)) else {
        return Vec::new();
    };
    let lines = match app.role.as_str() {
        MESSAGES => messages(look, network, uses, cx),
        REPOSITORIES => vec![
            shared(look, network, uses, cx),
            stays_here(look, network, uses),
        ],
        _ => Vec::new(),
    };
    let lines: Vec<_> = lines.into_iter().flatten().collect();
    let last = lines.len().saturating_sub(1);
    let lines = lines.into_iter().enumerate();
    lines
        .map(|(at, line)| line.when(at < last, |line| line.border_b_0()))
        .collect()
}

fn messages(
    look: Look,
    network: &Connection,
    uses: &Uses,
    cx: &mut Context<Links>,
) -> Vec<Option<Stateful<Div>>> {
    let name = named(network);
    let direct = uses.writes_directly.map(|may| {
        let change = Change::Direct {
            of: of(network),
            may: !may,
        };
        let says = say!(people_may_write_to_anyone, name);
        let label = say!(direct_messages);
        let switch = switch(look, label.to_owned(), may, change, cx);
        let press = switch.into_any_element();
        own_line(
            look,
            "crosspond-row-direct",
            label.to_owned(),
            Some(says),
            press,
        )
    });
    let room = uses.room.as_ref();
    let room = room.and_then(|room| ducklink::mint(&look.on.setting.chain, CHAT, &[room]));
    let room = room.map(|link| {
        let (ladder, theme) = (look.ladder(), look.theme());
        let label = say!(open_the_channel);
        let open = design::open_button("crosspond-room", label, link, ladder, theme);
        let open = open.kind(Kind::Outline).small();
        design::row("crosspond-row-room", ladder, theme)
            .child(design::lead(div()))
            .child(open)
    });
    vec![direct, room]
}

fn shared(
    look: Look,
    network: &Connection,
    uses: &Uses,
    cx: &mut Context<Links>,
) -> Option<Stateful<Div>> {
    let sharing = uses.sharing.as_ref()?;
    let name = named(network);
    let is_none = uses.shares_nothing();
    let title = match &sharing.repos {
        Shared::All => say!(every_repository_is_shared).to_owned(),
        Shared::These(_) if is_none => say!(nothing_is_shared).to_owned(),
        Shared::These(repos) => say!(shared_are, repos = repos.join(", ")),
    };
    let (says, label) = match is_none {
        true => (say!(name_copies_what_you_pick, name), say!(pick_more)),
        false => (say!(name_keeps_its_copies, name), say!(change_more)),
    };
    let press = opens(
        look,
        ("crosspond-share", label),
        Over::Share,
        look.view.decides(),
        cx,
    );
    let press = press.small().into_any_element();
    Some(own_line(
        look,
        "crosspond-row-shared",
        title,
        Some(says),
        press,
    ))
}

/// Where something is shared and no computer here sends it.
fn stays_here(look: Look, network: &Connection, uses: &Uses) -> Option<Stateful<Div>> {
    if uses.sends | uses.sharing.is_none() | uses.shares_nothing() {
        return None;
    }
    let label = say!(choose_a_computer);
    let opens = ("crosspond-sends", label);
    let press = opens_software(look.on, opens, Some(forge_sync_contract::PROGRAM));
    Some(own_line(
        look,
        "crosspond-row-sends",
        say!(no_computer_sends_them, network = look.home()),
        Some(say!(name_copies_them_once_one_does, name = named(network))),
        div().children(press).into_any_element(),
    ))
}

/// The repositories copied here from it, and the way to copy one more.
fn copies(look: Look, network: &Connection, uses: &Uses, cx: &mut Context<Links>) -> Option<Div> {
    let (ladder, theme) = (look.ladder(), look.theme());
    let is_on = uses.sharing.is_some() & look.in_use(network).contains(&REPOSITORIES);
    if !is_on & uses.mirrors.is_empty() {
        return None;
    }
    let title = say!(copied_from_name, name = named(network));
    let label = say!(copy_one_more);
    let may = look.on.setting.reader.account.is_some();
    let more = is_on.then(|| opens(look, ("crosspond-copy", label), Over::Copy, may, cx).small());
    let head = design::section_head("crosspond-copies", title, ladder, theme);
    let rows = uses.mirrors.iter().map(|mirror| copy(look, mirror, cx));
    let rows: Vec<_> = rows.collect();
    let head = head.children(more);
    Some(
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(head)
            .children(rows),
    )
}

fn stands(mirror: &Mirror) -> String {
    match &mirror.state {
        Syncing::Failed { why } => say!(did_not_come_why, why),
        Syncing::Idle => match mirror.synced {
            Some(_) => say!(in_step).to_owned(),
            None => say!(not_fetched_yet).to_owned(),
        },
        _ => say!(fetching_now).to_owned(),
    }
}

fn copy(look: Look, mirror: &Mirror, cx: &mut Context<Links>) -> Stateful<Div> {
    let (ladder, theme) = (look.ladder(), look.theme());
    let local = mirror.local.clone();
    let says = say!(
        copy_of_repo_stands,
        repo = mirror.repo,
        stands = stands(mirror)
    );
    let link = ducklink::mint(&look.on.setting.chain, FORGE, &[&local]);
    let open = link.map(|link| {
        let id = format!("crosspond-open-{local}");
        design::open_button(id, say!(open_in_text), link, ladder, theme)
            .named(say!(open_local, local))
            .kind(Kind::Outline)
            .small()
    });
    let fetch = Change::Fetch {
        local: local.clone(),
    };
    let fetch = verb(look, say!(get_whats_new), fetch, cx);
    let fetch = fetch.named(say!(get_whats_new_in, local)).small();
    let words = design::beside(div()).flex().flex_col().gap(space::HAIR);
    let words = words
        .child(design::row_title(local.clone(), ladder, theme))
        .child(about_it(says, look));
    design::row(format!("crosspond-copy-{local}"), ladder, theme)
        .min_h(ladder.row_tall)
        .child(words)
        .children(open)
        .child(fetch)
}

fn waits(waiting: Waiting) -> String {
    match (waiting.count, waiting.goes_on) {
        (0, _) => say!(nothing_waits).to_owned(),
        (count, true) => say!(over_count_wait, count),
        (count, false) => say!(count_wait, count),
    }
}

fn facts(look: Look, network: &Connection, link: LinkId, cx: &mut Context<Links>) -> Div {
    let (ladder, theme) = (look.ladder(), look.theme());
    let hex = abi::hex(&network.network);
    let copied = design::value_to_copy("crosspond-id", say!(whole_id), hex, ladder, theme)
        .shown(words::ends_of(&network.network))
        .heard(design::spelled(&words::short(&network.network)))
        .mono()
        .copies(&look.view.answers, |view| &mut view.answers, cx);
    let id = design::fact(say!(whole_id), copied, ladder, theme);
    let uses = look.view.uses.ready();
    let waits = uses.map(|uses| waits(uses.waiting)).unwrap_or_default();
    let place = Place::Way(link);
    let picks = clicked(cx, move |view, cx| view.picks(place, cx));
    let value = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(space::SM)
        .child(design::beside(div()).child(waits.clone()))
        .child(design::chevron(ladder, theme));
    let way = div()
        .id(row_id(place))
        .min_h(ladder.hit)
        .flex()
        .flex_col()
        .justify_center()
        .child(design::fact(say!(on_its_way), value, ladder, theme));
    let way = design::pressed_row(way, ladder)
        .role(Role::Button)
        .aria_label(say!(see_what_is_on_its_way, name = named(network)))
        .aria_description(waits)
        .focusable()
        .on_click(picks);
    section(look).child(id).child(way)
}

/// The two ways to end it.
fn ends(look: Look, cx: &mut Context<Links>) -> Div {
    let may = look.view.decides();
    let disconnect = ("crosspond-disconnect", say!(disconnect_more));
    let disconnect = opens(look, disconnect, Over::Disconnect, may, cx);
    let keep_out = ("crosspond-keep-out", say!(keep_out_more));
    let keep_out = opens(look, keep_out, Over::KeepOut, may, cx);
    let buttons = [disconnect.into_any_element(), keep_out.into_any_element()];
    section(look).child(verbs(buttons))
}
