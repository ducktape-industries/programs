//! On the page of a computer whose key is on no account: that nobody is asked for its votes, and the
//! steps by which the reader takes them on (`taking.rs`).
use view::design::{Field, Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::Nodes;
use crate::queries::Node;
use crate::taking::{Taking, command};
use crate::words;

fn head(ladder: &Ladder) -> Stateful<Div> {
    div()
        .id("nodes-taking-head")
        .role(Role::Heading)
        .aria_level(3)
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(say!(nobody_is_asked_for_its))
}

fn starts(
    view: &Nodes,
    node: &Node,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let computer = node.key.clone();
    let press = cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| {
        view.begin_taking(computer.clone(), cx);
    });
    let makes = view.taking(&node.key).is_some_and(Taking::sends);
    let press = design::button(
        "nodes-take-on",
        say!(take_on_its_votes),
        ladder,
        theme,
        press,
    )
    .kind(Kind::Primary)
    .busy(makes);
    div().flex().child(press)
}

fn steps(
    view: &Nodes,
    taking: &Taking,
    account: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Vec<AnyElement> {
    let line = design::value_to_copy(
        "nodes-taking-command",
        say!(this_command),
        command(account),
        ladder,
        theme,
    )
    .mono()
    .copies(&view.answers, |view: &mut Nodes| &mut view.answers, cx);
    let input = Input::new(
        "nodes-taking-printed",
        &taking.printed,
        say!(what_it_printed),
    )
    .required(true)
    .on_submit(cx.listener(|view: &mut Nodes, _: &(), _, cx| view.finish_taking(cx)));
    let press = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.finish_taking(cx));
    let press = design::button(
        "nodes-taking-send",
        say!(take_on_its_votes),
        ladder,
        theme,
        press,
    )
    .kind(Kind::Primary)
    .enabled(view.seats.identity.program().is_some())
    .busy(taking.sends());
    vec![
        design::quiet(say!(run_this_on_that_computer), theme).into_any_element(),
        line.into_any_element(),
        design::field(input, ladder, theme)
            .label(say!(what_it_printed))
            .when_some(taking.misread.clone(), Field::problem)
            .into_any_element(),
        div().flex().child(press).into_any_element(),
    ]
}

fn of_a_resident(view: &Nodes, node: &Node, theme: &Theme) -> Option<Div> {
    let is_next = !view.is_still_weighed(node) && view.needs_no_vote(node).is_none();
    let hint = design::quiet(words::NOBODY_ASKED_ONCE_SEATED, theme);
    (view.voting.votes() && is_next).then(|| div().child(hint))
}

pub(super) fn block(
    view: &Nodes,
    node: &Node,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    if !view.is_on_no_account(node) {
        return None;
    }
    if !node.validator {
        return of_a_resident(view, node, theme);
    }
    let block = div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .pt(design::space::SM)
        .child(head(ladder))
        .child(design::quiet(say!(this_computer_votes_for_network), theme));
    if view.reader.account.is_none() {
        return Some(block);
    }
    let taking = view.taking(&node.key);
    let made = taking.and_then(|taking| Some((taking, taking.account?)));
    let refused = taking.and_then(|taking| taking.refused.clone());
    let refused = refused.map(|why| {
        let line = div()
            .id("nodes-taking-refused")
            .text_type(ladder.secondary)
            .text_color(theme.danger);
        design::alerted(line).child(why)
    });
    let goes_on = match made {
        Some((taking, account)) => steps(view, taking, account, ladder, theme, cx),
        None => vec![starts(view, node, ladder, theme, cx).into_any_element()],
    };
    Some(block.children(goes_on).children(refused))
}
