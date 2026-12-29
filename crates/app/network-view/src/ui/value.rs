//! The pane of a setting that holds a value: how it stands, the votes open for it, and the entry or
//! the press that starts one.
use valset_contract::{Motion, QueryPolicy, Setting as Voted};
use view::Div;
use view::accesskit::Invalid;
use view::design::Kind;
use view::prelude::*;

use super::{Elsewhere, On, START, around, fact, group, heading, opens, quiet, vote};
use crate::setting::Setting;
use crate::values::{self, Votable};
use crate::{Busy, Operations};

fn about(on: On, setting: Setting) -> &'static str {
    let is_closed = on.network.answers_its_own_alone();
    match setting {
        Setting::Door if is_closed => {
            say!(each_new_computer_needs_invite)
        }
        Setting::Door => {
            say!(by_invite_each_new_computer)
        }
        Setting::MostMembers => {
            say!(most_computers_this_network_takes)
        }
        Setting::Reading if is_closed => say!(people_with_account_here_and),
        Setting::Reading => {
            say!(whoever_can_reach_this_network)
        }
        Setting::BlockTime => {
            say!(how_often_this_network_saves)
        }
        Setting::Limits => {
            say!(most_work_and_memory_one)
        }
        Setting::Preparing => {
            say!(before_new_code_of_app)
        }
        Setting::Following | Setting::Link | Setting::Web | Setting::Logo => "",
    }
}

/// The votes a press alone names, each with the press's id and label.
fn turns(on: On, setting: Setting) -> Vec<(&'static str, &'static str, Motion)> {
    let values = &on.network.values;
    match setting {
        Setting::Door => {
            let opens = (
                "network-door-open",
                say!(start_vote_to_let_anyone),
                Motion::Door { open: true },
            );
            let shuts = (
                "network-door-shut",
                say!(start_vote_to_join_by),
                Motion::Door { open: false },
            );
            match values.door_is_open {
                _ if on.network.answers_its_own_alone() => Vec::new(),
                Some(true) => vec![shuts],
                Some(false) => vec![opens],
                None => vec![opens, shuts],
            }
        }
        Setting::Reading => {
            let (policy, label) = match on.network.answers_its_own_alone() {
                true => (QueryPolicy::Signed, say!(start_vote_to_let_anyone_read)),
                false => (QueryPolicy::Closed, say!(start_vote_to_let_only)),
            };
            vec![("network-reading-turn", label, Motion::Queries { policy })]
        }
        Setting::Limits => {
            let has_limits = values.limits.is_some_and(|limits| limits.now.is_some());
            let none = Motion::Setting(Voted::Limits(None));
            let lifts = ("network-no-limits", say!(start_vote_for_no_limits), none);
            has_limits.then_some(lifts).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

fn field(
    on: On,
    id: &'static str,
    label: &'static str,
    entry: &TextField,
    cx: &mut Context<Operations>,
) -> Div {
    let changed = cx.listener(|_: &mut Operations, _: &view::wire::TextChange, _, cx| {
        cx.notify();
    });
    let wrong = on.view.wrong.as_ref().filter(|wrong| wrong.field == id);
    let input = Input::new(id, entry, label)
        .on_change(changed)
        .when_some(wrong, |input, wrong| {
            input.invalid(Invalid::True).description(wrong.why.clone())
        });
    let field = design::field(input, on.ladder, on.theme).into_element();
    let entry = match on.ladder.touch {
        true => div().w_full(),
        false => div().w(design::widths::LABEL),
    };
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(quiet(label, on))
        .child(entry.child(field))
}

fn fields(on: On, setting: Setting, cx: &mut Context<Operations>) -> Vec<Div> {
    let entries = &on.view.entries;
    match setting {
        Setting::MostMembers => vec![field(
            on,
            values::MEMBERS,
            say!(new_computer_limit),
            &entries.members,
            cx,
        )],
        Setting::BlockTime => vec![field(
            on,
            values::SECONDS,
            say!(new_time_between_blocks_in),
            &entries.seconds,
            cx,
        )],
        Setting::Limits => vec![
            field(
                on,
                values::RUN_WORK,
                say!(work_in_one_run_in),
                &entries.run_work,
                cx,
            ),
            field(
                on,
                values::RUN_MEMORY,
                say!(memory_in_one_run_in),
                &entries.run_memory,
                cx,
            ),
            field(
                on,
                values::BLOCK_WORK,
                say!(work_in_one_block_in),
                &entries.block_work,
                cx,
            ),
        ],
        Setting::Preparing => vec![field(
            on,
            values::PREPARING_MEMORY,
            say!(memory_for_one_in_mb),
            &entries.preparing_memory,
            cx,
        )],
        _ => Vec::new(),
    }
}

fn asks_for_the_entry(on: On, setting: Setting, cx: &mut Context<Operations>) -> AnyElement {
    let pressed = cx.listener(move |view: &mut Operations, _: &ClickEvent, window, cx| {
        view.ask_for_what_is_entered(setting, window, cx);
    });
    let label = say!(start_vote);
    design::button(START, label, on.ladder, on.theme, pressed)
        .kind(Kind::Primary)
        .enabled(on.view.busy.is_none())
        .busy(on.view.busy == Some(Busy::Asking(START.to_owned())))
        .into_any_element()
}

/// When a change the validators agree on begins, for one that waits for an epoch to open.
fn begins(on: On, setting: Setting) -> Option<Div> {
    let waits = values::begins_with_an_epoch(setting);
    let at = on.network.next_epoch().filter(|_| waits)?;
    let at = around(on, at);
    Some(quiet(say!(it_changes_for_everyone_at, at), on))
}

fn what_changes(on: On, setting: Setting) -> Option<Div> {
    if setting != Setting::Reading {
        return None;
    }
    let (head, words) = match on.network.answers_its_own_alone() {
        true => (
            say!(let_anyone_read),
            say!(whoever_can_reach_this_network_then),
        ),
        false => (
            say!(let_only_people_here_read),
            say!(people_with_account_here_and_this),
        ),
    };
    Some(
        group()
            .child(heading("network-head-changes", head, on))
            .child(quiet(words, on)),
    )
}

fn still_open(on: On, setting: Setting) -> Option<Div> {
    let says_so = setting == Setting::Reading && on.network.answers_its_own_alone();
    let head = heading(
        "network-head-still-open",
        say!(still_open_to_people_here),
        on,
    );
    says_so.then(|| {
        group()
            .child(head)
            .child(quiet(say!(someone_with_account_can_still), on))
    })
}

fn starts(on: On, setting: Setting, cx: &mut Context<Operations>) -> Option<Div> {
    if on.view.reader.account.is_none() {
        return Some(vote::starts(on, Vec::new()));
    }
    let fields = fields(on, setting, cx);
    let mut presses = Vec::new();
    if !fields.is_empty() {
        presses.push(asks_for_the_entry(on, setting, cx));
    }
    let not_asked = turns(on, setting)
        .into_iter()
        .filter(|(.., motion)| !on.network.is_open(motion));
    for (id, label, motion) in not_asked {
        let kind = match fields.is_empty() {
            true => Kind::Primary,
            false => Kind::Outline,
        };
        let asked = (motion, String::new());
        presses.push(vote::press(on, (id.to_owned(), label), kind, asked, cx));
    }
    let has_a_press = !presses.is_empty();
    has_a_press.then(|| {
        group()
            .children(fields)
            .children(begins(on, setting))
            .children(what_changes(on, setting))
            .child(vote::starts(on, presses))
    })
}

fn coming(on: On, setting: Setting) -> Option<Div> {
    let (next, at) = values::coming(on.network, setting)?;
    let now = values::stands(on.network, setting).unwrap_or_default();
    let from = say!(from_at, at = on.network.clock.at(at));
    let facts = group()
        .child(fact(say!(now), now, on))
        .child(fact(from, next, on));
    Some(facts.child(quiet(say!(validators_agreed_it_changes_for), on)))
}

pub fn sections(on: On, setting: Setting, cx: &mut Context<Operations>) -> Vec<Div> {
    let top = group()
        .child(quiet(about(on, setting), on))
        .children(still_open(on, setting))
        .children(coming(on, setting));
    let votes: Vec<Div> = vote::open_for(on, setting)
        .map(|open| vote::open(on, open))
        .collect();
    let refuses = match values::votable(on.network, setting) {
        Votable::Yes => None,
        Votable::AfterRules => Some(say!(it_stays_as_it_was)),
        Votable::AfterValset => Some(say!(part_of_this_network_that)),
    };
    if let Some(why) = refuses {
        let top = top.child(quiet(why, on));
        let top = top.children(opens(on, Elsewhere::Software));
        return [top].into_iter().chain(votes).collect();
    }
    let starts = starts(on, setting, cx);
    if votes.is_empty() {
        return vec![top.children(starts)];
    }
    let other = starts.map(|starts| {
        let head = heading(
            "network-head-something-else",
            say!(propose_something_else),
            on,
        );
        group().child(head).child(starts)
    });
    [top].into_iter().chain(votes).chain(other).collect()
}
