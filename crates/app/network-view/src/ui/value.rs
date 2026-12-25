//! The pane of a setting that holds a value: how it stands, the votes open for it, and the entry or
//! the press that proposes another.
use valset_contract::{Limits, Motion, QueryPolicy, Setting as Voted};
use view::Div;
use view::accesskit::Invalid;
use view::design::Kind;
use view::prelude::*;

use super::vote::{self, Begins};
use super::{Elsewhere, On, fact, group, heading, opens, quiet};
use crate::setting::{Place, Setting};
use crate::values::{self, Votable};
use crate::{Busy, NetworkSettings};

const AFTER_RULES: &str = "It stays as it was set when this network began. Changing it needs the new rules that wait in Software version.";
const AFTER_VALSET: &str = "The Validators app this network runs is from before this could be changed. Update Validators in Apps first.";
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
        Setting::Software | Setting::Following | Setting::Web | Setting::Logo => "",
    }
}

fn press(
    on: On,
    id: &'static str,
    label: String,
    motion: Motion,
    cx: &mut Context<NetworkSettings>,
) -> impl IntoElement + use<> {
    let pressed = cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
        view.vote(vec![motion.clone()], cx);
    });
    let busy = on.view.busy;
    let verb = design::button(id, label, on.ladder, on.theme, pressed)
        .kind(Kind::Primary)
        .enabled(busy.is_none())
        .busy(busy == Some(Busy::Voting));
    verb.into_any_element()
}

fn turns(on: On, setting: Setting, cx: &mut Context<NetworkSettings>) -> Vec<AnyElement> {
    let door = |open| Motion::Door { open };
    let asks = match setting {
        Setting::Door => {
            let opens = (
                "network-door-open",
                "letting anyone join",
                "Let anyone join",
                door(true),
            );
            let shuts = (
                "network-door-shut",
                "joining by invite",
                "Join by invite only",
                door(false),
            );
            match on.network.values.door_is_open {
                Some(true) => vec![shuts],
                Some(false) => vec![opens],
                None => vec![opens, shuts],
            }
        }
        Setting::Reading => {
            let policy = match on.network.values.reading {
                QueryPolicy::Signed => QueryPolicy::Open,
                QueryPolicy::Open => QueryPolicy::Signed,
            };
            let (proposed, done) = match policy {
                QueryPolicy::Open => ("letting anyone read", "Let anyone read"),
                QueryPolicy::Signed => ("reading with a key", "Read with a key only"),
            };
            vec![(
                "network-reading-turn",
                proposed,
                done,
                Motion::Queries { policy },
            )]
        }
        _ => Vec::new(),
    };
    let passes_alone = on.network.voices.len() as u64 >= on.network.needed;
    let mut presses = Vec::new();
    for (id, proposed, done, motion) in asks {
        let label = match passes_alone {
            true => done.to_owned(),
            false => format!("Propose {proposed}"),
        };
        presses.push(press(on, id, label, motion, cx).into_any_element());
    }
    presses
}

fn field(
    on: On,
    id: &'static str,
    label: &'static str,
    entry: &TextField,
    cx: &mut Context<NetworkSettings>,
) -> Div {
    let changed = cx.listener(
        |_: &mut NetworkSettings, _: &view::wire::TextChange, _, cx| {
            cx.notify();
        },
    );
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

fn fields(on: On, setting: Setting, cx: &mut Context<NetworkSettings>) -> Vec<Div> {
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

fn entered(on: On, setting: Setting, cx: &mut Context<NetworkSettings>) -> AnyElement {
    let pressed = cx.listener(
        move |view: &mut NetworkSettings, _: &ClickEvent, window, cx| {
            view.propose_what_is_entered(setting, window, cx);
        },
    );
    let busy = on.view.busy;
    design::button(
        "network-propose",
        vote::verb(on),
        on.ladder,
        on.theme,
        pressed,
    )
    .kind(Kind::Primary)
    .enabled(busy.is_none())
    .busy(busy == Some(Busy::Voting))
    .into_any_element()
}

fn no_limits(on: On, setting: Setting, cx: &mut Context<NetworkSettings>) -> Option<AnyElement> {
    let limits: Option<Limits> = on.network.values.limits.and_then(|limits| limits.now);
    let has_limits = setting == Setting::Limits && limits.is_some();
    let motion = Motion::Setting(Voted::Limits(None));
    let pressed = cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
        view.vote(vec![motion.clone()], cx);
    });
    let label = match vote::verb(on) {
        "Change" => "Take the limits away",
        _ => "Propose no limits",
    };
    has_limits.then(|| {
        design::button("network-no-limits", label, on.ladder, on.theme, pressed)
            .kind(Kind::Outline)
            .enabled(on.view.busy.is_none())
            .into_any_element()
    })
}

fn proposes(on: On, setting: Setting, cx: &mut Context<NetworkSettings>) -> Div {
    let fields = fields(on, setting, cx);
    let mut presses = turns(on, setting, cx);
    if !fields.is_empty() {
        presses.push(entered(on, setting, cx));
    }
    presses.extend(no_limits(on, setting, cx));
    let row = div().flex().flex_wrap().gap(design::space::SM);
    group()
        .children(fields)
        .child(quiet(vote::proposed(on, Begins::of(setting)), on))
        .child(row.children(presses))
}

fn another(on: On, setting: Setting, cx: &mut Context<NetworkSettings>) -> Option<Div> {
    let takes_an_entry = matches!(
        setting,
        Setting::MostMembers | Setting::BlockTime | Setting::Limits | Setting::Preparing
    );
    if !takes_an_entry {
        return None;
    }
    if on.view.proposes_another {
        let head = heading("Propose something else", on);
        return Some(group().child(head).child(proposes(on, setting, cx)));
    }
    let pressed = cx.listener(
        move |view: &mut NetworkSettings, _: &ClickEvent, window, cx| {
            view.propose_another(setting, window, cx);
        },
    );
    let label = "Propose something else";
    let verb =
        design::button("network-another", label, on.ladder, on.theme, pressed).kind(Kind::Outline);
    Some(div().flex().child(verb))
}

pub fn sections(on: On, setting: Setting, cx: &mut Context<NetworkSettings>) -> Vec<Div> {
    let votes = on.view.votes_at(on.network, &Place::Setting(setting));
    let votes_here = on.network.votes_here();
    let about = quiet(about(setting), on);
    let explained = |about: Div| group().child(heading("About", on)).child(about);
    if !votes.is_empty() {
        let mut blocks = Vec::new();
        for vote in votes {
            blocks.push(vote::block(on, vote, Begins::of(setting), cx));
        }
        let other = votes_here.then(|| another(on, setting, cx)).flatten();
        blocks.extend(other);
        blocks.push(explained(about));
        return blocks;
    }
    let refuses = match values::votable(on.network, setting) {
        Votable::Yes => None,
        Votable::AfterRules => Some((AFTER_RULES, None)),
        Votable::AfterValset => Some((AFTER_VALSET, opens(on, Elsewhere::Apps))),
    };
    if let Some((why, elsewhere)) = refuses {
        let body = group().child(about).child(quiet(why, on));
        let body = body.children(elsewhere);
        return vec![body, vote::who_decides(on)];
    }
    if let Some((next, at)) = values::coming(on.network, setting) {
        let now = values::stands(on.network, setting).unwrap_or_default();
        let from = format!("From {}", on.network.clock.at(at));
        let facts = group()
            .child(fact("Now", now, on))
            .child(fact(from, next, on))
            .child(quiet(AGREED, on));
        let other = votes_here.then(|| another(on, setting, cx)).flatten();
        let sections = [Some(facts), other, Some(explained(about))];
        return sections.into_iter().flatten().collect();
    }
    match votes_here {
        true => vec![group().child(about).child(proposes(on, setting, cx))],
        false => vec![about, vote::who_decides(on)],
    }
}
