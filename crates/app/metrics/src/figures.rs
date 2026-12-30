//! The figures made of what programs answer: made and changed by whoever may, said by a program's own
//! code, read, and put to rest where reading one broke off or its total fell.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ExecCtx, ProgramId, not_found, unauthorized, wrong_state};
use ownership_contract::Party;

use crate::asked::{self, Amount, Answered, Found};
use crate::shelf::{self, Fell, Reading, Shelf, Teller, read_as, slot_at};
use crate::state::{ASKED, LAST_NUMBER, LAST_READ, MADE, Made, OF, Place, SETTLED, Settled};
use crate::{
    Changed, Definition, FigureId, Maker, Of, Own, Source, Takes, Tongue, Trouble, Work, looked,
    own_figure, telling, work,
};

fn made(ctx: &ExecCtx, figure: &FigureId) -> Result<Made, Error> {
    MADE.get(ctx, figure)?.ok_or_else(|| {
        not_found(format!(
            "nobody made a figure {figure}: figures lists what there is, those with a source are made"
        ))
    })
}

pub(crate) fn is_an_owner(ctx: &ExecCtx, sender: AccountNumber) -> Result<bool, Error> {
    match ownership_contract::network_owners(ctx)? {
        Some(group) => ownership_contract::acts_for(ctx, &Party::Group(group), sender),
        None => Ok(false),
    }
}

pub(crate) fn an_owner(ctx: &ExecCtx) -> Result<String, Error> {
    Ok(match ownership_contract::network_owners(ctx)? {
        Some(group) => format!("a member of the network's owners, group {group}"),
        None => {
            "a member of the network's owners, once ownership's NameOwners names them".to_owned()
        }
    })
}

fn may_change(ctx: &ExecCtx, figure: &str, made: &Made) -> Result<AccountNumber, Error> {
    let Maker::Account(by) = made.maker else {
        return Err(unauthorized(format!(
            "{} says figure {figure} of itself in its own code, whose next version changes it",
            made.program
        )));
    };
    let sender = ctx.sender_account()?;
    if by == sender {
        return Ok(sender);
    }
    if is_an_owner(ctx, sender)? {
        return Ok(sender);
    }
    Err(unauthorized(format!(
        "figure {figure} is changed by account {by}, who made it, or {}",
        an_owner(ctx)?
    )))
}

fn begin(
    ctx: &ExecCtx,
    figure: &FigureId,
    program: ProgramId,
    maker: Maker,
    definition: Definition,
    is_whole: bool,
) {
    OF.insert(ctx, &(program.clone(), figure.clone()));
    let now = ctx.env().time;
    ASKED.put(ctx, figure, &0);
    LAST_READ.put(ctx, figure, &slot_at(now));
    let made = Made {
        program,
        definition,
        maker,
        made: now,
        changed: None,
        trouble: None,
        is_whole,
    };
    MADE.put(ctx, figure, &made);
}

fn take_out(ctx: &ExecCtx, figure: &FigureId, program: &ProgramId) -> Result<(), Error> {
    MADE.remove(ctx, figure);
    OF.remove(ctx, &(program.clone(), figure.clone()));
    SETTLED.remove(ctx, figure);
    ASKED.remove(ctx, figure);
    LAST_READ.remove(ctx, figure);
    if let Some(shelf) = shelf::let_go(ctx, Shelf::Figure(figure))? {
        work::go_on(ctx, Work::Sweep { shelf });
    }
    Ok(())
}

pub(crate) fn define(
    ctx: &ExecCtx,
    program: ProgramId,
    definition: Definition,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let Answered { found, is_whole } = asked::read(ctx, &program, &definition)?;
    let takes = definition.takes;
    let number = LAST_NUMBER.get(ctx)?.unwrap_or(0) + 1;
    LAST_NUMBER.put(ctx, &number);
    let figure = &number.to_string();
    begin(
        ctx,
        figure,
        program,
        Maker::Account(by),
        definition,
        is_whole,
    );
    keep(ctx, figure, readings(ctx, figure, takes, found))?;
    work::begin_a_round(ctx)?;
    ctx.set_return_data(abi::encode(figure));
    Ok(())
}

pub(crate) fn reword(
    ctx: &ExecCtx,
    figure: &FigureId,
    title: String,
    meaning: String,
    also: Vec<Tongue>,
) -> Result<(), Error> {
    let mut made = made(ctx, figure)?;
    may_change(ctx, figure, &made)?;
    asked::titled(&title)?;
    made.definition = Definition {
        title,
        meaning,
        also,
        ..made.definition
    };
    MADE.put(ctx, figure, &made);
    Ok(())
}

pub(crate) fn mend(ctx: &ExecCtx, figure: &FigureId, source: Source) -> Result<(), Error> {
    let mut made = made(ctx, figure)?;
    let by = may_change(ctx, figure, &made)?;
    if made.trouble.is_none() {
        return Err(wrong_state(format!(
            "figure {figure} reads well, and once it reads something else it is another figure: make that with define"
        )));
    }
    made.definition.source = source;
    let Answered { found, is_whole } = asked::read(ctx, &made.program, &made.definition)?;
    made.is_whole = is_whole;
    made.trouble = None;
    made.changed = Some(Changed {
        at: ctx.env().time,
        by: Some(by),
    });
    MADE.put(ctx, figure, &made);
    SETTLED.remove(ctx, figure);
    ASKED.put(ctx, figure, &0);
    counts_anew(ctx, figure)?;
    let readings = readings(ctx, figure, made.definition.takes, found);
    keep(ctx, figure, readings)
}

fn counts_anew(ctx: &ExecCtx, figure: &str) -> Result<(), Error> {
    match shelf::id_of(ctx, Shelf::Figure(figure))? {
        Some(shelf) => shelf::counts_anew(ctx, shelf),
        None => Ok(()),
    }
}

pub(crate) fn end(ctx: &ExecCtx, figure: &FigureId) -> Result<(), Error> {
    let made = made(ctx, figure)?;
    let program = &made.program;
    if let Maker::Account(_) = made.maker {
        may_change(ctx, figure, &made)?;
        return take_out(ctx, figure, program);
    }
    if !is_an_owner(ctx, ctx.sender_account()?)? {
        return Err(unauthorized(format!(
            "{program} says figure {figure} of itself in its own code, so only {} ends it",
            an_owner(ctx)?
        )));
    }
    take_out(ctx, figure, program)?;
    looked::again(ctx, program)
}

fn are_the_same_things(one: &Of, other: &Of) -> bool {
    match (one, other) {
        (Of::Parts(one), Of::Parts(other)) | (Of::Things(one), Of::Things(other)) => {
            one.name == other.name
        }
        _ => one == other,
    }
}

fn without_a_spread(definition: &Definition) -> Takes {
    match definition.takes {
        Takes::Spread => Takes::Mean,
        takes => takes,
    }
}

fn is_alike(one: &Definition, other: &Definition) -> bool {
    let is_of_the_same = are_the_same_things(&one.of, &other.of);
    is_of_the_same & (one.unit == other.unit) & (without_a_spread(one) == without_a_spread(other))
}

fn goes_on(
    ctx: &ExecCtx,
    figure: &FigureId,
    mut made: Made,
    definition: Definition,
) -> Result<(), Error> {
    let is_elsewhere = made.definition.source != definition.source;
    let rested = made.trouble.take_if(|trouble| trouble.is_resting).is_some();
    if is_elsewhere {
        made.changed = Some(Changed {
            at: ctx.env().time,
            by: None,
        });
        SETTLED.remove(ctx, figure);
    }
    if is_elsewhere | rested {
        ASKED.put(ctx, figure, &0);
        counts_anew(ctx, figure)?;
    }
    made.definition = definition;
    MADE.put(ctx, figure, &made);
    Ok(())
}

fn is_unsaid(ctx: &ExecCtx, figure: &FigureId, why: &str) -> Result<(), Error> {
    LAST_READ.remove(ctx, figure);
    rest(ctx, figure, why)
}

pub(crate) fn said_by(ctx: &ExecCtx, program: &ProgramId, own: Vec<Own>) -> Result<(), Error> {
    let own = own.into_iter();
    let own = own.map(|own| (own_figure(program, &own.word), own));
    let mut own: BTreeMap<FigureId, Own> = own.collect();
    for (_, figure) in OF.scan(ctx, OF.prefix_of(program))? {
        let Some(made) = MADE.get(ctx, &figure)? else {
            continue;
        };
        let Maker::Program { word } = &made.maker else {
            continue;
        };
        match own.remove(&figure).map(|own| own.figure) {
            Some(now) if is_alike(&now, &made.definition) => goes_on(ctx, &figure, made, now)?,
            Some(_) => {
                let why = format!(
                    "the code {program} runs now calls something else {word}: of other things, in another unit or counted otherwise. One figure is one thing for good, so what was kept stands as it was, and the new one wants a word of its own"
                );
                is_unsaid(ctx, &figure, &why)?;
            }
            None => {
                let why = format!(
                    "the code {program} runs now says no {word} of itself. What was kept stands, and it is read on once the code says {word} again"
                );
                is_unsaid(ctx, &figure, &why)?;
            }
        }
    }
    for (figure, Own { word, figure: of }) in own {
        let maker = Maker::Program { word };
        begin(ctx, &figure, program.clone(), maker, of, false);
    }
    Ok(())
}

fn readings(ctx: &ExecCtx, figure: &str, takes: Takes, found: Found) -> Vec<Reading> {
    let now = ctx.env().time;
    let readings = found.into_iter().map(|(thing, amount)| {
        let Amount { value, per, spread } = amount;
        let read = read_as(takes, value, per, now);
        Reading {
            spread,
            ..Reading::new(figure, thing, read)
        }
    });
    readings.collect()
}

fn keep(ctx: &ExecCtx, figure: &FigureId, readings: Vec<Reading>) -> Result<(), Error> {
    let slot = slot_at(ctx.env().time);
    let was_read = LAST_READ.get(ctx, figure)? == Some(slot);
    LAST_READ.put(ctx, figure, &slot);
    shelf::keep(ctx, Shelf::Figure(figure), Teller::default(), readings)?;
    match was_read {
        true => Ok(()),
        false => telling::read(ctx, std::slice::from_ref(figure)),
    }
}

fn troubled(ctx: &ExecCtx, made: &Made, why: String, is_resting: bool) -> Trouble {
    let stood = made.trouble.as_ref().map(|trouble| trouble.since);
    Trouble {
        why,
        since: stood.unwrap_or(ctx.env().time),
        is_resting,
    }
}

fn says_it_fell(Fell { thing, from, to }: Fell) -> String {
    let whose = match thing.as_str() {
        "" => "its total".to_owned(),
        thing => format!("the total of {thing}"),
    };
    format!(
        "{whose} fell from {from} to {to}, and one that only grows does not, so nobody can tell how many came since the reading before: that time has no value, and what comes is counted on from {to}. Where this goes on, something is taken out of that total now and then, and the program has to keep one that only grows"
    )
}

fn settled(ctx: &ExecCtx, figure: &FigureId, made: &Made) -> Result<Settled, Error> {
    let runs = asked::runs(ctx, &made.program)?;
    let stood = SETTLED.get(ctx, figure)?;
    if let Some(stands) = stood.filter(|stood| stood.code == runs) {
        return Ok(stands);
    }
    let settled = asked::settle(ctx, &made.program, &made.definition)?;
    SETTLED.put(ctx, figure, &settled);
    Ok(settled)
}

fn answered(ctx: &ExecCtx, figure: &FigureId, made: &Made) -> Result<Answered, Error> {
    let settled = settled(ctx, figure, made)?;
    asked::ask(ctx, &made.program, &made.definition, settled)
}

pub(crate) fn read(ctx: &ExecCtx, figure: &FigureId) -> Result<(), Error> {
    let Some(stood) = MADE.get(ctx, figure)? else {
        return Ok(());
    };
    let mut made = stood.clone();
    match answered(ctx, figure, &made) {
        Err(why) => made.trouble = Some(troubled(ctx, &stood, why.message, false)),
        Ok(Answered { found, is_whole }) => {
            made.is_whole = is_whole;
            let readings = readings(ctx, figure, made.definition.takes, found);
            let fell = shelf::fell(ctx, Shelf::Figure(figure), &readings)?;
            if fell.is_some() {
                counts_anew(ctx, figure)?;
            }
            keep(ctx, figure, readings)?;
            made.trouble = fell.map(|fell| troubled(ctx, &stood, says_it_fell(fell), false));
        }
    }
    if made != stood {
        MADE.put(ctx, figure, &made);
    }
    Ok(())
}

pub(crate) fn rest(ctx: &ExecCtx, figure: &FigureId, why: &str) -> Result<(), Error> {
    ASKED.remove(ctx, figure);
    if let Some(mut made) = MADE.get(ctx, figure)? {
        made.trouble = Some(troubled(ctx, &made, why.to_owned(), true));
        MADE.put(ctx, figure, &made);
    }
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &ProgramId, to: &ProgramId) -> Result<(), Error> {
    for (_, figure) in OF.scan(ctx, OF.prefix_of(from))? {
        OF.remove(ctx, &(from.clone(), figure.clone()));
        let Some(made) = MADE.get(ctx, &figure)? else {
            continue;
        };
        let now = match &made.maker {
            Maker::Program { word } => own_figure(to, word),
            Maker::Account(_) => figure.clone(),
        };
        OF.insert(ctx, &(to.clone(), now.clone()));
        MADE.remove(ctx, &figure);
        let program = to.clone();
        MADE.put(ctx, &now, &Made { program, ..made });
        if now != figure {
            moves(ctx, &figure, &now)?;
        }
    }
    Ok(())
}

fn moves(ctx: &ExecCtx, from: &FigureId, to: &FigureId) -> Result<(), Error> {
    SETTLED.remove(ctx, from);
    for last in [ASKED, LAST_READ] {
        if let Some(slot) = last.get(ctx, from)? {
            last.remove(ctx, from);
            last.put(ctx, to, &slot);
        }
    }
    let called = |place: Place| Place {
        figure: to.clone(),
        ..place
    };
    let (stood, now) = (Shelf::Figure(from), Shelf::Figure(to));
    if let Some(shelf) = shelf::renamed(ctx, stood, now, called)? {
        work::go_on(ctx, Work::Sweep { shelf });
    }
    Ok(())
}
