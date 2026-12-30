//! The pages over the list: one storage, and what is asked before one is taken out or validators delete a file at another
//! time.
use setting_view::ui::{self, On, group, quiet};
use validators_role::Motion;
use view::Div;
use view::design::Kind;
use view::prelude::*;
use vote_view::open;

use super::{button, clicked, form, held, state, told, verbs};
use crate::adding::TRIES_AGAIN;
use crate::here::Here;
use crate::kept::{self, Doing, Kept, Listed};
use crate::{Over, Storages, words};

/// The heading of the page that lies over the list, none where the list is shown.
pub(super) fn title(view: &Storages) -> Option<String> {
    let name = view.open.as_ref();
    Some(match (view.over, name) {
        (Some(Over::Form), Some(name)) => say!(change_settings_of_name, name),
        (Some(Over::Form), None) => say!(add_storage).to_owned(),
        (Some(Over::TakeOut), Some(name)) => say!(take_out_name, name),
        (Some(Over::Copies(0)), _) => say!(keep_every_file_on_validators).to_owned(),
        (Some(Over::Copies(_)), _) => say!(when_validators_delete_file).to_owned(),
        (Some(Over::TakeOut) | None, name) => name?.clone(),
    })
}

pub(super) fn sections(
    view: &Storages,
    on: On,
    kept: &Kept,
    cx: &mut Context<Storages>,
) -> Vec<Div> {
    if let Some(Over::Copies(copies)) = view.over {
        return changes_the_rule(view, on, kept, copies, cx);
    }
    let Some(name) = &view.open else {
        return form::sections(view, on, kept, cx);
    };
    let Some(listed) = kept.named(name) else {
        return vec![quiet(say!(no_storage_has_that_name, name), on)];
    };
    match view.over {
        Some(Over::Form) => form::sections(view, on, kept, cx),
        Some(Over::TakeOut) => takes_out(view, on, kept, name, cx),
        Some(Over::Copies(_)) | None => one(view, on, kept, listed, cx),
    }
}

fn one(
    view: &Storages,
    on: On,
    kept: &Kept,
    listed: &Listed,
    cx: &mut Context<Storages>,
) -> Vec<Div> {
    let On { ladder, theme, .. } = on;
    let storage = &listed.storage;
    let here = view.here.ready();
    let doing = kept.doing(listed, here.map(|here| &here.stowage));
    let word = state(&doing).map(|(word, tone)| {
        design::status("storage-state", word, tone, theme).text_type(ladder.secondary)
    });
    let fact = |label: &'static str, value: String| design::fact(label, value, ladder, theme);
    let mut facts = Vec::new();
    if let Some(here) = here {
        let (held, lacked) = held(&here.stowage, listed);
        facts.push(fact(say!(has), words::pieces(held.blobs, held.bytes)));
        if lacked.blobs > 0 {
            let lacked = words::pieces(lacked.blobs, lacked.bytes);
            facts.push(fact(say!(lacks), lacked));
        }
    }
    let runs_on = div()
        .id("storage-runs-on")
        .child(view.node_words(&storage.node));
    let runs_on = design::read_as(runs_on, view.node_heard(&storage.node));
    facts.push(fact(say!(kind), kept.title(&storage.program).to_owned()));
    facts.push(design::fact(say!(runs_on), runs_on, ladder, theme));
    let set = settings(listed).into_iter().enumerate();
    facts.extend(set.map(|(index, (label, value))| {
        let id = format!("storage-setting-{index}");
        let value = design::value_to_copy(id, label.clone(), value, ladder, theme).copies(
            &view.answers,
            |view| &mut view.answers,
            cx,
        );
        design::fact(label, value, ladder, theme)
    }));
    let why = match &doing {
        Doing::Stopped(why) => {
            let other = here.and_then(|here| kept.stands_in(&storage.name, &here.stowage));
            let other = other.map(|other| other.storage.name.as_str());
            let free = here.and_then(|here| here.free);
            let meanwhile = words::stopped_meanwhile(free, other);
            vec![told(why.clone(), theme.danger, on), quiet(meanwhile, on)]
        }
        _ => Vec::new(),
    };
    let is_tried = on.setting.is_busy_with(TRIES_AGAIN);
    let trying =
        is_tried.then(|| design::under_way("storage-trying", say!(node_is_trying_it_it), theme));
    let shown = group()
        .children(word.map(|word| div().flex().child(word)))
        .children(facts)
        .children(why)
        .children(ui::problems(on.setting, ladder, theme))
        .children(trying)
        .child(presses(view, on, kept, listed, &doing, cx));
    vec![shown]
}

fn settings(listed: &Listed) -> Vec<(String, String)> {
    let (Some(form), Some(place)) = (&listed.form, &listed.place) else {
        return Vec::new();
    };
    let shown = form.asks().into_iter().filter_map(|field| {
        let mut set = place.settings.iter();
        let (_, value) = set.find(|(name, _)| *name == field.name)?;
        Some((field.title, value.clone()?))
    });
    shown.collect()
}

fn presses(
    view: &Storages,
    on: On,
    kept: &Kept,
    listed: &Listed,
    doing: &Doing,
    cx: &mut Context<Storages>,
) -> Div {
    let place = listed.place.as_ref();
    let is_theirs = place.is_some_and(|place| Some(place.by) == on.setting.reader.account);
    let is_stopped = doing.is_stopped();
    let mut shown = Vec::new();
    if is_theirs {
        let press = clicked(cx, Storages::opens_the_form);
        let kind = if is_stopped {
            Kind::Primary
        } else {
            Kind::Outline
        };
        let change = button("storage-change", say!(change_settings), kind, press, on);
        shown.push(change);
    }
    if is_theirs & is_stopped {
        let press = clicked(cx, Storages::tries_again);
        let again = button(TRIES_AGAIN, say!(try_again), Kind::Outline, press, on);
        shown.push(again.busy(on.setting.is_busy_with(TRIES_AGAIN)));
    }
    if view.may_ask(kept) {
        let press = clicked(cx, |view, cx| view.opens(Over::TakeOut, cx));
        let out = button("storage-out", say!(take_out), Kind::Outline, press, on);
        shown.push(out);
    }
    verbs(shown.into_iter().map(IntoElement::into_any_element))
}

/// What a page says before its press asks for a vote, as it is drawn and as it is said once the page opens. Its amounts
/// move with every block, so the drawn words are never live.
pub(super) struct Question {
    title: String,
    /// Each line, and whether it warns.
    lines: Vec<(String, bool)>,
    /// The same for whoever approves it, on a computer of their own.
    note: Vec<String>,
    is_safe: bool,
}

impl Question {
    pub(super) fn heard(&self) -> String {
        let lines = self.lines.iter().map(|(line, _)| line.as_str());
        let lines: Vec<&str> = [self.title.as_str()].into_iter().chain(lines).collect();
        lines.join(" ")
    }

    fn drawn(&self, on: On) -> Div {
        let lines = self.lines.iter().map(|(line, warns)| match warns {
            true => told(line.clone(), on.theme.danger, on),
            false => quiet(line.clone(), on),
        });
        group().children(lines)
    }
}

/// The question of the page that is open, once what it rests on is read.
pub(super) fn question(view: &Storages) -> Option<Question> {
    let kept = view.kept.ready()?;
    match (view.over?, &view.open) {
        (Over::TakeOut, Some(name)) => Some(before_taking_out(kept, view.here.ready()?, name)),
        (Over::Copies(0), _) => Some(before_bringing_back(view.here.ready()?)),
        (Over::Copies(copies), _) => Some(before_another_rule(kept, copies)),
        (Over::TakeOut | Over::Form, _) => None,
    }
}

fn before_taking_out(kept: &Kept, here: &Here, name: &str) -> Question {
    let lost = kept.alone(name, &here.stowage);
    let stands_in = kept.stands_in(name, &here.stowage);
    let is_safe = (lost.blobs == 0) | stands_in.is_some();
    let mut others = kept.each.iter().map(|other| other.storage.name.as_str());
    let other = others.find(|other| *other != name);
    let has_every = |who: &str| {
        let who = stands_in.map_or(who, |other| other.storage.name.as_str());
        say!(who_has_every_file_so, who)
    };
    let lost = words::taken_out_lost(name, lost.bytes);
    let left = kept.left();
    let fewer = (left < kept.copies).then(|| words::becomes(left, kept.copies));
    let stays = say!(what_it_has_stays_there).to_owned();
    let (mut lines, first) = match is_safe {
        true => (
            vec![(has_every(say!(this_node)), false)],
            has_every(say!(computer_of_this_network)),
        ),
        false => (
            vec![(lost.clone(), true), (words::keep_them_open(other), false)],
            lost,
        ),
    };
    let after = fewer.into_iter().chain([stays]);
    let after: Vec<String> = after.collect();
    lines.extend(after.iter().map(|line| (line.clone(), false)));
    Question {
        title: say!(take_out_name, name),
        lines,
        note: [first].into_iter().chain(after).collect(),
        is_safe,
    }
}

fn before_bringing_back(here: &Here) -> Question {
    let gone = here.stowage.gone.bytes;
    let short = here.free.filter(|free| *free < gone);
    let short = short.map(|free| (words::not_enough(free), true));
    let meanwhile = say!(files_open_as_usual_meanwhile).to_owned();
    let is_safe = short.is_none();
    let lines = [(words::fetches(gone), false), (meanwhile.clone(), false)];
    Question {
        title: say!(keep_every_file_on_validators).to_owned(),
        lines: lines.into_iter().chain(short).collect(),
        note: vec![say!(each_validator_fetches_back).to_owned(), meanwhile],
        is_safe,
    }
}

fn before_another_rule(kept: &Kept, copies: u32) -> Question {
    let becomes = words::becomes(copies, kept.copies);
    let is_the_only_one = (copies, kept.each.len()) == (1, 1);
    let warns = is_the_only_one.then(|| say!(with_one_storage_losing_it).to_owned());
    let was_another = (kept.copies > 0).then(|| becomes.clone());
    let lines = std::iter::once(becomes).chain(warns.clone());
    Question {
        title: say!(when_validators_delete_file).to_owned(),
        lines: lines.map(|line| (line, false)).collect(),
        note: was_another.into_iter().chain(warns).collect(),
        is_safe: true,
    }
}

/// How the vote for `motion` stands, or the press that has it asked for.
fn asks(
    on: On,
    label: &'static str,
    motion: Option<Motion>,
    (says, note): (String, Vec<String>),
    cx: &mut Context<Storages>,
) -> Option<Div> {
    let motion = motion?;
    let id = open::id(&abi::encode(&motion));
    if let Some(vote) = on.open.votes.iter().find(|vote| vote.id == id) {
        return Some(ui::stands(on, vote));
    }
    let lines: Vec<String> = [says.clone()].into_iter().chain(note).collect();
    let asked = (motion, lines.join("\n"));
    let press = ui::press(on, ("storage-yes", label), asked, says, cx);
    Some(ui::starts(on, press))
}

fn asked_on(on: On, question: &Question, asks: Option<Div>) -> Vec<Div> {
    let problems = ui::problems(on.setting, on.ladder, on.theme);
    vec![question.drawn(on).children(problems).children(asks)]
}

fn takes_out(
    view: &Storages,
    on: On,
    kept: &Kept,
    name: &str,
    cx: &mut Context<Storages>,
) -> Vec<Div> {
    let here = ui::read(
        &view.here,
        Storages::tries_here_again,
        on.ladder,
        on.theme,
        cx,
    );
    let question = match here {
        Ok(here) => before_taking_out(kept, here, name),
        Err(waits) => return vec![waits],
    };
    let label = match question.is_safe {
        true => say!(take_out),
        false => say!(take_out_anyway),
    };
    let says = say!(take_storage_name_off_list, name);
    let asked = (says, question.note.clone());
    let asks = asks(on, label, kept.taking_out(name), asked, cx);
    asked_on(on, &question, asks)
}

fn changes_the_rule(
    view: &Storages,
    on: On,
    kept: &Kept,
    copies: u32,
    cx: &mut Context<Storages>,
) -> Vec<Div> {
    let (question, label) = match copies {
        0 => match ui::read(
            &view.here,
            Storages::tries_here_again,
            on.ladder,
            on.theme,
            cx,
        ) {
            Ok(here) => (before_bringing_back(here), say!(bring_back)),
            Err(waits) => return vec![waits],
        },
        copies => (before_another_rule(kept, copies), vote_view::ui::ASK.said()),
    };
    let motion = kept::motion([blobs_contract::Op::Copies { copies }]);
    let asked = (words::rule(copies), question.note.clone());
    let asks = asks(on, label, motion, asked, cx);
    asked_on(on, &question, asks)
}
