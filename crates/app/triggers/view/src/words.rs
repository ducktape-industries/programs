//! What the triggers view says of a trigger and of a time one was met, beside the sentences of its
//! `pack/`.
use metrics_contract::{Figure, Kind, Of, Unit, on_a_computer};
use triggers_contract::{
    Asks, Card, Crossing, Firing, Is, Layer, Over, Part, Question, Silent, Span, Stood, Terms,
    Than, Trigger,
};
use view::{design, sentence};

use crate::amount::{amount, share};
use crate::open::Open;

/// How something stands, and how it is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Said {
    pub(crate) said: String,
    pub(crate) tone: Tone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tone {
    #[default]
    Quiet,
    /// What a row is there to say, so it is said whole however long it is.
    Plain,
    Bad,
}

fn said(tone: Tone, said: impl Into<String>) -> Said {
    Said {
        said: said.into(),
        tone,
    }
}

pub(crate) fn quiet(words: impl Into<String>) -> Said {
    said(Tone::Quiet, words)
}

pub(crate) fn plain(words: impl Into<String>) -> Said {
    said(Tone::Plain, words)
}

pub(crate) fn bad(words: impl Into<String>) -> Said {
    said(Tone::Bad, words)
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    name.map_or_else(|| say!(account_number, number), str::to_owned)
}

pub(crate) fn refused_of(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn layer(layer: Layer) -> &'static str {
    match layer {
        Layer::Program => say!(the_programs),
        Layer::App => say!(the_app),
        Layer::Node => say!(the_computers),
        Layer::Network => say!(the_workspace),
    }
}

pub(crate) fn asks(asks: Asks) -> &'static str {
    match asks {
        Asks::Alive => say!(whether_it_is_alive),
        Asks::InTime => say!(whether_it_is_in_time),
        Asks::Fails => say!(whether_it_fails),
        Asks::Room => say!(whether_there_is_room),
    }
}

pub(crate) fn question(question: Question) -> String {
    let (layer, asks) = (layer(question.layer), asks(question.asks));
    say!(question_of_a_layer, layer, asks)
}

/// The time a trigger is met now.
pub(crate) fn met(card: &Card) -> Option<&Firing> {
    card.last.as_ref().filter(|last| last.over.is_none())
}

/// How a trigger stands: `ender` ended it.
pub(crate) fn stands(card: &Card, ender: &str, now: u64) -> Said {
    let trigger = &card.trigger;
    if let Some(ended) = trigger.ended {
        let when = design::moment(ended.at.time, now);
        return quiet(say!(ended_by, who = ender, when));
    }
    if let Some(met) = met(card) {
        return met_since(met.since, now);
    }
    if card.silent.is_some() {
        return bad(say!(not_checking).to_owned());
    }
    let is_new = !was_judged(trigger);
    match &card.last {
        Some(last) => {
            let when = design::moment(last.since, now);
            quiet(say!(last_met, when))
        }
        None if is_new => quiet(say!(judged_from_the_next_reading)),
        None => quiet(say!(watching)),
    }
}

fn was_judged(trigger: &Trigger) -> bool {
    trigger.judged > trigger.set.time
}

/// When a trigger that stands was judged last, where how it stands does not say so already.
pub(crate) fn judged(card: &Card, now: u64) -> Option<String> {
    let trigger = &card.trigger;
    if trigger.ended.is_some() {
        return None;
    }
    if was_judged(trigger) {
        return Some(say!(
            judged_last,
            when = design::moment(trigger.judged, now)
        ));
    }
    card.silent.as_ref().map(|_| say!(never_checked).to_owned())
}

fn met_since(since: u64, now: u64) -> Said {
    let since = design::moment(since, now);
    bad(say!(alert_since, since))
}

/// From when until when a trigger was met.
pub(crate) fn from_to(firing: &Firing, now: u64) -> String {
    let since = design::moment(firing.since, now);
    match firing.over {
        Some(Over::Back { time } | Over::Ended { time }) => {
            let over = design::moment(time, firing.since);
            say!(since_to, since, over)
        }
        None => say!(since_when, since),
    }
}

/// How one time a trigger was met stands, over its own page.
pub(crate) fn time_stands(firing: &Firing, now: u64) -> Said {
    let when = from_to(firing, now);
    match firing.over {
        None => met_since(firing.since, now),
        Some(Over::Back { .. }) => plain(say!(everything_is_back, when)),
        Some(Over::Ended { .. }) => plain(say!(its_trigger_ended, when)),
    }
}

/// What came of one time it was met, in a line of a list.
pub(crate) fn came_of_it(firing: &Firing, holder: &str) -> Said {
    match (&firing.found, firing.over) {
        (Some(found), _) => quiet(found.what.clone()),
        (None, None) => bad(say!(sent_to_who, who = holder)),
        (None, Some(_)) => quiet(say!(nobody_wrote_down_what_it_was)),
    }
}

/// What a figure is called in the reader's language, or in English where it was named in no other.
pub(crate) fn title(figure: &Figure) -> &str {
    let language = sentence::spoken().language();
    let also = figure.also.iter().find(|also| also.tag == language);
    also.map_or(&figure.title, |also| &also.title)
}

/// The figures of the open trigger, by their ids.
pub(crate) struct Figures<'a>(pub(crate) &'a Open);

impl Figures<'_> {
    fn called(&self, id: &str) -> String {
        let figure = self.0.figure(id);
        figure.map_or_else(|| say!(figure_of_id, id), |figure| title(figure).to_owned())
    }

    pub(crate) fn unit(&self, id: &str) -> Unit {
        let figure = self.0.figure(id);
        figure.map_or(Unit::Count, |figure| figure.unit)
    }

    /// Why the open trigger is not judged now.
    pub(crate) fn why_silent(&self, silent: &Silent) -> String {
        match silent {
            Silent::Ended { figure } => {
                say!(its_figure_ended, figure = self.called(figure))
            }
            Silent::Unread { figure, why } => {
                let figure = self.called(figure);
                say!(its_figure_is_not_read, figure, why = design::clause(why))
            }
            Silent::Refused { why } => say!(its_judging_is_refused, why = design::clause(why)),
        }
    }

    /// Which value a part of a trigger looks at.
    pub(crate) fn value(&self, part: &Part) -> String {
        let figure = self.called(&part.figure);
        match part.span {
            Span::Reading => figure,
            Span::Hour => say!(over_an_hour, figure),
            Span::Day => say!(over_a_day, figure),
        }
    }

    fn limit(&self, part: &Part) -> String {
        let than = than(part, |id| self.0.figure(id), |id| self.called(id));
        match part.is {
            Is::Over(_) => say!(over_so_much, than),
            Is::Under(_) => say!(under_so_much, than),
        }
    }

    /// The limit as it was when something crossed it: a share says how much that came to.
    fn limit_then(&self, part: &Part, stood: Stood) -> String {
        let limit = self.limit(part);
        match part.is.than() {
            Than::Number(_) => limit,
            Than::WeekBefore(_) | Than::ShareOf { .. } => {
                let came_to = amount(self.unit(&part.figure), stood.limit);
                format!("{limit} ({came_to})")
            }
        }
    }

    /// What stood against which limits as a thing crossed: a value held against two is said once.
    pub(crate) fn stood(&self, terms: &Terms, crossing: &Crossing) -> Vec<String> {
        let mut said: Vec<String> = Vec::new();
        let mut before: Option<&Part> = None;
        for (part, stood) in terms.when.iter().zip(&crossing.stood) {
            let limit = self.limit_then(part, *stood);
            let is_the_same = before
                .is_some_and(|before| before.figure == part.figure && before.span == part.span);
            before = Some(part);
            match said.last_mut().filter(|_| is_the_same) {
                Some(last) => last.push_str(&format!(", {limit}")),
                None => {
                    let value = amount(self.unit(&part.figure), stood.value);
                    said.push(format!("{}: {value}, {limit}", self.value(part)));
                }
            }
        }
        said
    }
}

fn than<'a>(
    part: &Part,
    figure: impl Fn(&str) -> Option<&'a Figure>,
    called: impl Fn(&str) -> String,
) -> String {
    match part.is.than() {
        Than::Number(number) => amount(
            figure(&part.figure).map_or(Unit::Count, |figure| figure.unit),
            *number,
        ),
        Than::WeekBefore(millionths) => say!(share_of_a_week_before, share = share(*millionths)),
        Than::ShareOf { figure, millionths } => {
            let whole = called(figure);
            say!(share_of_another, share = share(*millionths), whole)
        }
    }
}

pub(crate) fn test<'a>(
    part: &Part,
    full: bool,
    figure: impl Fn(&str) -> Option<&'a Figure>,
) -> (String, String) {
    let called = |id: &str| {
        if id.bytes().all(|byte| byte.is_ascii_digit()) {
            return figure(id)
                .map_or_else(|| say!(figure_of_id, id), |figure| title(figure).to_owned());
        }
        match full {
            true => id,
            false => id.rsplit_once(':').map_or(id, |(_, name)| name),
        }
        .to_owned()
    };
    let name = called(&part.figure);
    let span = match part.span {
        Span::Reading => "",
        Span::Hour => " [1h]",
        Span::Day => " [1d]",
    };
    let sign = match part.is {
        Is::Over(_) => ">",
        Is::Under(_) => "<",
    };
    let than = than(part, &figure, called);
    (format!("{name}{span}"), format!("{sign} {than}"))
}

/// A thing as its reader knows it. An account goes by its name, which `named` answers.
pub(crate) fn thing(of: Option<&Of>, thing: &str, named: impl Fn(u64) -> String) -> String {
    let account = thing.parse().ok();
    if let Some((what, computer)) = on_a_computer(thing) {
        return format!("{what}, {}", design::short_hex(computer));
    }
    match (of, account) {
        _ if thing.is_empty() => say!(the_whole_network).to_owned(),
        (Some(Of::Accounts), Some(account)) => named(account),
        (Some(Of::Computers), _) => design::short_hex(thing),
        _ => thing.to_owned(),
    }
}

/// For how many readings in a row it has to be so.
pub(crate) fn in_a_row(readings: u32) -> String {
    match readings {
        0 | 1 => say!(at_the_first_reading).to_owned(),
        readings => say!(for_readings_in_a_row, readings),
    }
}

/// What it is about, where that is more than the network as a whole.
pub(crate) fn about(of: Option<&Of>, things: &[String], except: &[String]) -> Option<String> {
    if matches!(of, Some(Of::Network)) {
        return None;
    }
    let about = match things {
        [] => every_one(of),
        [one] => say!(about_one, thing = one),
        many => say!(each_of_these, things = many.join(", ")),
    };
    Some(match except {
        [] => about,
        except => say!(but_not, about, things = except.join(", ")),
    })
}

/// Every thing of the figure's sort, by the sort's name.
fn every_one(of: Option<&Of>) -> String {
    match of {
        Some(Of::Programs) => say!(each_program).to_owned(),
        Some(Of::Accounts) => say!(each_account).to_owned(),
        Some(Of::Computers) => say!(each_computer).to_owned(),
        Some(Of::Parts(kind) | Of::Things(kind)) => say!(each_of_a_kind, kind = kind_title(kind)),
        Some(Of::Network) | None => say!(each_one_there_is).to_owned(),
    }
}

fn kind_title(kind: &Kind) -> &str {
    let language = sentence::spoken().language();
    let also = kind.also.iter().find(|also| also.tag == language);
    also.map_or(&kind.title, |also| &also.title)
}

pub(crate) fn set_by(who: &str, time: u64, now: u64) -> String {
    say!(set_by, who, when = design::moment(time, now))
}

pub(crate) fn written_by(who: &str, time: u64, now: u64) -> String {
    say!(written_by, who, when = design::moment(time, now))
}

pub(crate) fn not_back_yet(open: &Open, trigger: &Trigger, crossing: &Crossing) -> String {
    let ([part], [stood]) = (trigger.terms.when.as_slice(), crossing.stood.as_slice()) else {
        return say!(not_back_yet).to_owned();
    };
    if !matches!(part.is.than(), Than::Number(_)) {
        return say!(not_back_yet).to_owned();
    }
    let limit = amount(Figures(open).unit(&part.figure), stood.limit);
    match part.is {
        Is::Over(_) => say!(not_back_at_most, limit),
        Is::Under(_) => say!(not_back_at_least, limit),
    }
}

pub(crate) fn back_since(time: u64, now: u64) -> String {
    say!(back_since, when = design::moment(time, now))
}
