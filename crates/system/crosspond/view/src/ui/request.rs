//! A network that asks to connect: why, what it would use here, how to be sure it is who it says, and the
//! answer.
use crosspond_contract::{Asked, Connection};
use view::design::{Kind, space};
use view::prelude::*;
use view::{Div, Stateful};

use super::{Look, Pane, about_it, heading, named, of, problems, quiet, section, verb, verbs};
use super::{opens_approvals, votes_of, whole_id};
use crate::press::Change;
use crate::{Links, turns, words};

pub(super) fn pane(look: Look, network: &Connection, cx: &mut Context<Links>) -> Pane {
    let name = named(network);
    let mut blocks = votes_of(look, network, Change::Remove);
    if let Some(asked) = &network.asks {
        let wants = look.asked_for(&asked.roles);
        let why = asked.why.as_deref().unwrap_or_default().trim();
        blocks.extend(reason(look, why).map(IntoElement::into_any_element));
        blocks.push(apps(look, &name, &wants, cx).into_any_element());
        blocks.push(who(look, network, cx).into_any_element());
        blocks.push(answers(look, network, (asked, wants), cx).into_any_element());
    }
    Pane {
        title: name,
        has_a_mark: true,
        stands: Some((say!(wants_to_connect_with, network = look.home()), None)),
        blocks,
    }
}

/// In its own words, set off from everything this network says.
fn reason(look: Look, why: &str) -> Option<Div> {
    let theme = look.theme();
    let words = div()
        .id("crosspond-why")
        .border_l_2()
        .border_color(theme.border_strong)
        .bg(theme.code)
        .px(space::LG)
        .py(space::MD)
        .text_type(look.ladder().body)
        .child(why.to_owned());
    let words = design::read_as(words, format!("{}: {why}", say!(its_reason)));
    (!why.is_empty()).then(|| section(look).child(words))
}

fn apps(look: Look, name: &str, wants: &[String], cx: &mut Context<Links>) -> Div {
    let title = heading(
        "crosspond-may-use",
        say!(what_name_may_use_here, name),
        look,
    );
    let block = section(look).child(title);
    if wants.is_empty() {
        return block.child(quiet(say!(it_asks_for_nothing_here), look));
    }
    let left_out = &look.view.drafts.left_out;
    let apps = look.known.apps().filter(|app| wants.contains(&app.role));
    let ticks = apps.map(|app| {
        let role = app.role.clone();
        let words = (words::title(app), words::says(app));
        let is_on = !left_out.contains(&role);
        let id = format!("crosspond-tick-{role}");
        let press = move |view: &mut Links, cx: &mut Context<Links>| {
            turns(&mut view.drafts.left_out, &role);
            cx.notify();
        };
        ticked(look, id, words, is_on, look.view.decides(), press, cx)
    });
    let ticks: Vec<_> = ticks.collect();
    block.child(div().flex().flex_col().children(ticks))
}

/// One app to let or leave out, the whole line its press.
pub(super) fn ticked(
    look: Look,
    id: String,
    (title, says): (String, String),
    is_on: bool,
    enabled: bool,
    turns: impl Fn(&mut Links, &mut Context<Links>) + 'static,
    cx: &mut Context<Links>,
) -> Stateful<Div> {
    let (ladder, theme) = (look.ladder(), look.theme());
    let words = design::beside(div()).flex().flex_col().gap(space::HAIR);
    let words = words
        .child(design::row_title(title.clone(), ladder, theme))
        .child(about_it(says.clone(), look));
    let line = div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::LG)
        .min_h(ladder.row_tall)
        .py(space::XS)
        .border_b_1()
        .border_color(theme.border)
        .child(design::tick(is_on, theme))
        .child(words);
    let line = design::pressed_row(line, ladder)
        .role(Role::CheckBox)
        .aria_label(title)
        .aria_description(says)
        .aria_toggled(is_on.into());
    let press = cx.listener(move |view: &mut Links, _: &ClickEvent, _, cx| turns(view, cx));
    match enabled {
        true => line.focusable().on_click(press),
        false => line.aria_disabled(true),
    }
}

fn who(look: Look, network: &Connection, cx: &mut Context<Links>) -> Div {
    let name = named(network);
    let title = say!(names_whole_id, name);
    section(look)
        .child(heading("crosspond-id-title", title, look))
        .child(whole_id(look, "crosspond-id", network.network, cx))
        .child(quiet(say!(compare_the_id, name), look))
}

/// Where the request waits in Approvals already, that is the way to answer it, and Accept is there only
/// once something is taken out of it.
fn answers(
    look: Look,
    network: &Connection,
    (asked, wants): (&Asked, Vec<String>),
    cx: &mut Context<Links>,
) -> Div {
    let left_out = &look.view.drafts.left_out;
    let ticked: Vec<String> = (wants.iter())
        .filter(|role| !left_out.contains(role))
        .cloned()
        .collect();
    let has_ticked = !ticked.is_empty();
    let is_whole = ticked.len() == wants.len();
    let accept = Change::Accept {
        of: of(network),
        asked: asked.asked,
        roles: ticked,
        connects: true,
    };
    let decline = Change::Decline {
        of: of(network),
        asked: asked.asked,
        roles: wants.clone(),
        connects: true,
    };
    let may = look.view.may(&accept) & has_ticked & !look.on.setting.is_busy();
    let accept = verb(look, say!(accept), accept, cx)
        .kind(Kind::Primary)
        .enabled(may);
    let request = look.request(asked.approval);
    let is_asked = request.is_some();
    let buttons = match request {
        Some(link) => {
            let open = opens_approvals(look, "crosspond-request", link);
            match is_whole {
                true => vec![open.kind(Kind::Primary).into_any_element()],
                false => vec![
                    accept.into_any_element(),
                    open.kind(Kind::Outline).into_any_element(),
                ],
            }
        }
        None => {
            let decline = verb(look, say!(decline), decline, cx);
            vec![accept.into_any_element(), decline.into_any_element()]
        }
    };
    let comes = match is_asked & is_whole {
        true => Some(say!(it_waits_in_approvals).to_owned()),
        false => look.comes_of_it(),
    };
    let name = named(network);
    let needs_one = (!has_ticked & !wants.is_empty()).then(|| say!(tick_at_least_one));
    section(look)
        .child(verbs(buttons))
        .children(needs_one.map(|words| quiet(words, look)))
        .children(comes.map(|words| quiet(words, look)))
        .child(quiet(say!(decline_keeps_name_out, name), look))
        .children(problems(look))
}
