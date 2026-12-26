//! The pane of a setting that holds a value: how it stands, the votes open for it, and the entry or
//! the press that starts one.
use valset_contract::{Motion, QueryPolicy, Setting as Voted};
use view::Div;
use view::accesskit::Invalid;
use view::design::Kind;
use view::prelude::*;

use super::{Elsewhere, On, around, fact, group, heading, opens, quiet, vote};
use crate::setting::Setting;
use crate::values::{self, Votable};
use crate::{Busy, Operations};

const AFTER_RULES: &str = "It stays as it was set when this network began. Changing it needs the newer rules that Core in Software begins.";
const AFTER_VALSET: &str = "The part of this network that counts its votes is from before this could be changed. Update Operations in Software first.";
const AGREED: &str = "The validators agreed. It changes for everyone at once.";

fn about(setting: Setting) -> &'static str {
    match setting {
        Setting::Door => {
            "By invite, each new computer needs one from a validator. Open to anyone, any computer joins without asking. A new computer never votes until the validators make it one of them."
        }
        Setting::MostMembers => {
            "The most computers this network takes in, validators among them. A computer that asks to join beyond that is turned away."
        }
        Setting::Reading => {
            "With a key, a reader signs what it asks with a key of its own, whoever it is. With anyone, no key is needed. Neither hides what is here: what is private on this network is sealed."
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
                Some(true) => vec![shuts],
                Some(false) => vec![opens],
                None => vec![opens, shuts],
            }
        }
        Setting::Reading => {
            let (policy, label) = match values.reading {
                QueryPolicy::Signed => (QueryPolicy::Open, "Start a vote to let anyone read"),
                QueryPolicy::Open => (QueryPolicy::Signed, "Start a vote to read with a key only"),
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
                "Work in one run, in millions",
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
                "Work in one block, in millions",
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
    let busy = on.view.busy;
    let label = "Start the vote";
    design::button("network-start", label, on.ladder, on.theme, pressed)
        .kind(Kind::Primary)
        .enabled(busy.is_none())
        .busy(busy == Some(Busy::Asking))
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
        .child(quiet(about(setting), on))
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
