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

const AFTER_RULES: &str = "It stays as it was set when this network began. Changing it needs the newer rules that Core in Software begins.";
const AFTER_VALSET: &str = "The part of this network that counts its votes is from before this could be changed. Update Operations in Software first.";
const AGREED: &str = "The validators agreed. It changes for everyone at once.";

const ONLY_PEOPLE_HERE: &str = "People with an account here and this network’s computers read what is here. New people and new computers come in by invite only.";
const STILL_OPEN: &str = "Someone with an account can still read a private room or a personal page by asking this network’s computers directly. Only what is sealed stays hidden from them.";

fn about(on: On, setting: Setting) -> &'static str {
    let is_closed = on.network.answers_its_own_alone();
    match setting {
        Setting::Door if is_closed => {
            "Each new computer needs an invite from a validator, because only people here read this network. A new computer never votes until the validators make it one of them."
        }
        Setting::Door => {
            "By invite, each new computer needs one from a validator. Open to anyone, any computer joins without asking. A new computer never votes until the validators make it one of them."
        }
        Setting::MostMembers => {
            "The most computers this network takes in, validators among them. A computer that asks to join beyond that is turned away."
        }
        Setting::Reading if is_closed => ONLY_PEOPLE_HERE,
        Setting::Reading => {
            "Whoever can reach this network reads what is not sealed, and anyone can make an account here."
        }
        Setting::BlockTime => {
            "How often this network saves what happened. A shorter time feels quicker. A longer one asks less of each computer’s disk and connection."
        }
        Setting::Limits => {
            "The most work and memory one run of an app may use, and the most work one block may hold. Without limits, one long run can hold everyone up."
        }
        Setting::Preparing => {
            "Before new code of an app starts here, the validators’ computers prepare it. This is the most memory one may take for that. Code that needs more never starts, and the app stays as it is."
        }
        Setting::Following | Setting::Web | Setting::Logo => "",
    }
}

/// The votes a press alone names, each with the press's id and label.
fn turns(on: On, setting: Setting) -> Vec<(&'static str, &'static str, Motion)> {
    let values = &on.network.values;
    match setting {
        Setting::Door => {
            let opens = (
                "network-door-open",
                "Start a vote to let anyone join",
                Motion::Door { open: true },
            );
            let shuts = (
                "network-door-shut",
                "Start a vote to join by invite only",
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
                true => (QueryPolicy::Signed, "Start a vote to let anyone read"),
                false => (
                    QueryPolicy::Closed,
                    "Start a vote to let only people here read",
                ),
            };
            vec![("network-reading-turn", label, Motion::Queries { policy })]
        }
        Setting::Limits => {
            let has_limits = values.limits.is_some_and(|limits| limits.now.is_some());
            let none = Motion::Setting(Voted::Limits(None));
            let lifts = ("network-no-limits", "Start a vote for no limits", none);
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
            "New computer limit",
            &entries.members,
            cx,
        )],
        Setting::BlockTime => vec![field(
            on,
            values::SECONDS,
            "New time between blocks, in seconds",
            &entries.seconds,
            cx,
        )],
        Setting::Limits => vec![
            field(
                on,
                values::RUN_WORK,
                "Work in one run, in millions of steps",
                &entries.run_work,
                cx,
            ),
            field(
                on,
                values::RUN_MEMORY,
                "Memory in one run, in MB",
                &entries.run_memory,
                cx,
            ),
            field(
                on,
                values::BLOCK_WORK,
                "Work in one block, in millions of steps",
                &entries.block_work,
                cx,
            ),
        ],
        Setting::Preparing => vec![field(
            on,
            values::PREPARING_MEMORY,
            "Memory for one, in MB",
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
    let label = "Start the vote";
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
    Some(quiet(
        format!("It changes for everyone at once, {at} at the earliest."),
        on,
    ))
}

fn what_changes(on: On, setting: Setting) -> Option<Div> {
    if setting != Setting::Reading {
        return None;
    }
    let (head, words) = match on.network.answers_its_own_alone() {
        true => (
            "Let anyone read",
            "Whoever can reach this network then reads what is not sealed, and anyone can make an account.",
        ),
        false => (
            "Let only people here read",
            "People with an account here and this network’s computers read. New people and new computers come in by invite only, and guests from linked networks stop reading here.",
        ),
    };
    Some(group().child(heading(head, on)).child(quiet(words, on)))
}

fn still_open(on: On, setting: Setting) -> Option<Div> {
    let says_so = setting == Setting::Reading && on.network.answers_its_own_alone();
    let head = heading("Still open to people here", on);
    says_so.then(|| group().child(head).child(quiet(STILL_OPEN, on)))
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
    let from = format!("From {}", on.network.clock.at(at));
    let facts = group()
        .child(fact("Now", now, on))
        .child(fact(from, next, on));
    Some(facts.child(quiet(AGREED, on)))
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
        Votable::AfterRules => Some(AFTER_RULES),
        Votable::AfterValset => Some(AFTER_VALSET),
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
        let head = heading("Propose something else", on);
        group().child(head).child(starts)
    });
    [top].into_iter().chain(votes).chain(other).collect()
}
