//! The program: each op to whoever does it, and what it did settled at once: what is due by now is done,
//! and the run for the moment after booked.
use ::program::requires::Requires;
use ::program::schema::Table;
use ::program::tools::Tools;
use ::program::{
    AccountNumber, Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx,
};
use borsh::BorshSerialize;

use crate::state::{self, ZONES};
use crate::{
    EventId, Op, PROGRAM, Query, Reply, When, days, due, listed, made, moving, queries, seated,
};

pub struct Calendar;

impl Program for Calendar {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[abi::role::SCHEDULER],
        halo: None,
    };

    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Calendar: resource_trait,
        written_trait,
        subscriber_trait,
        notifier_trait,
        calendar_trait
    ));
    const ASKS: ::program::implements::Traits = ::program::asks!();

    const TABLES: &'static [Table] = state::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(_: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    /// What it sends (an announcement, a notice, a cancelled booking) may be refused, and what it did
    /// stands.
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        queries::query(ctx, query)
    }
}

fn set_zone(ctx: &ExecCtx, by: AccountNumber, zone: Option<String>) -> Result<(), Error> {
    match zone {
        Some(zone) => {
            let zone = days::zone(&zone)?.name().to_owned();
            ZONES.put(ctx, &by, &zone);
        }
        None => ZONES.remove(ctx, &by),
    }
    Ok(())
}

/// What an op did: the events for which something may be due by it, and what it answers.
struct Did {
    events: Vec<EventId>,
    answers: Option<Vec<u8>>,
}

impl Did {
    /// Nothing comes due by it.
    fn at_rest() -> Self {
        Self::to(Vec::new())
    }

    fn to(events: Vec<EventId>) -> Self {
        Self {
            events,
            answers: None,
        }
    }

    fn answers(self, answer: &impl BorshSerialize) -> Self {
        Self {
            answers: Some(abi::encode(answer)),
            ..self
        }
    }
}

async fn act(ctx: &Ctx, by: AccountNumber, op: Op) -> Result<Did, Error> {
    match op {
        Op::Create {
            title,
            about,
            when,
            people,
            work,
            place,
            links,
            due,
            with,
            after,
            private,
            from,
        } => {
            let new = made::New {
                title,
                about,
                when,
                people,
                work,
                place,
                links,
                due,
                with,
                after,
                private,
                from,
            };
            let event = made::create(ctx, by, new)?;
            Ok(Did::to(vec![event]).answers(&event))
        }
        Op::Edit {
            event,
            title,
            about,
            place,
            link,
            unlink,
            due,
            with,
            after,
            not_after,
        } => {
            let edited = made::Edited {
                title,
                about,
                place,
                link,
                unlink,
                due,
                with,
                after,
                not_after,
            };
            made::edit(ctx, by, event, edited)?;
            Ok(Did::to(vec![event]))
        }
        Op::Seal { event, words, over } => {
            made::seal(ctx, by, event, words, over)?;
            Ok(Did::at_rest())
        }
        Op::AddPeople { event, people } => {
            seated::add_people(ctx, by, event, people)?;
            Ok(Did::to(vec![event]))
        }
        Op::TakeOut { event, account } => {
            seated::take_out(ctx, by, event, account)?;
            Ok(Did::to(vec![event]))
        }
        Op::SetWork { event, agent, work } => {
            seated::set_work(ctx, by, event, agent, work)?;
            Ok(Did::to(vec![event]))
        }
        Op::Move { moves } => {
            let events = moves.iter().map(|to| to.event).collect();
            moving::move_all(ctx, by, moves)?;
            Ok(Did::to(events))
        }
        Op::SetWhen { event, from, when } => {
            let first = moving::set_when(ctx, by, event, from, when)?;
            Ok(Did::to(vec![event]).answers(&first))
        }
        Op::Answer {
            event,
            time,
            answer,
        } => {
            seated::answer(ctx, by, event, time, answer)?;
            Ok(Did::at_rest())
        }
        Op::CallOff { event, time } => {
            moving::call_off(ctx, by, event, time)?;
            Ok(Did::to(vec![event]))
        }
        Op::BringBack { event, time } => {
            moving::bring_back(ctx, by, event, time)?;
            Ok(Did::to(vec![event]))
        }
        Op::DoNow { event, time } => {
            let asked_for = moving::do_now(ctx, by, event, time).await?;
            Ok(Did::to(vec![event]).answers(&asked_for))
        }
        Op::Show { list } => {
            listed::show(ctx, by, &list)?;
            Ok(Did::at_rest())
        }
        Op::Hide { list } => {
            listed::hide(ctx, by, &list)?;
            Ok(Did::at_rest())
        }
        Op::SetZone { zone } => {
            set_zone(ctx, by, zone)?;
            Ok(Did::at_rest())
        }
        Op::Finish { event, time, done } => {
            moving::finish(ctx, by, event, time, done)?;
            Ok(Did::at_rest())
        }
        Op::Due { event, booked } => {
            due::due(ctx, event, booked).await?;
            Ok(Did::at_rest())
        }
        Op::NotDue {
            event,
            booked,
            refused,
        } => {
            due::not_due(ctx, event, booked, refused).await?;
            Ok(Did::at_rest())
        }
    }
}

impl Awaiting for Calendar {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        // the scheduler's runs and its word that one was refused are nobody's
        let is_its_own = matches!(op, Op::Due { .. } | Op::NotDue { .. });
        let by = match is_its_own {
            true => 0,
            false => ctx.sender_account()?,
        };
        let did = act(&ctx, by, op).await?;
        for event in did.events {
            due::settle(&ctx, event).await?;
        }
        // an answer that is set before the last wait is lost with it
        if let Some(answer) = did.answers {
            ctx.set_return_data(answer);
        }
        Ok(())
    }
}

fn when(when: &When) -> String {
    let ends = when.ends.as_ref().map(|ends| format!(" to {ends}"));
    let zone = when.zone.as_ref().map(|zone| format!(" ({zone})"));
    let repeats = when.repeats.as_ref().map(|rule| format!(", {rule}"));
    let parts = [ends, zone, repeats].into_iter().flatten();
    parts.fold(when.starts.clone(), |said, part| said + &part)
}

pub fn describe(op: &Op) -> describe::Description {
    use ::describe::{Description, Value, field};
    let number = |event: &EventId| field("event", Value::count(*event));
    let one = |time: &crate::Time| {
        let named = format!("{}-{}", time.rule, time.n);
        field("time", Value::text(named))
    };
    let (title, fields) = match op {
        Op::Create {
            title,
            when: at,
            people,
            work,
            private,
            ..
        } => {
            let mut fields = vec![field("when", Value::text(when(at)))];
            let title = title
                .as_ref()
                .map(|title| field("title", Value::text(title)));
            fields.extend(title);
            fields.extend(people.iter().map(|one| field("asks", Value::Account(*one))));
            for does in work {
                fields.push(field("agent", Value::Account(does.agent)));
                fields.push(field("does", Value::text(&does.work)));
            }
            let title = match private {
                true => "Put a private event on the calendar",
                false => "Put an event on the calendar",
            };
            (title, fields)
        }
        Op::Edit { event, title, .. } => {
            let title = title
                .as_ref()
                .map(|title| field("title", Value::text(title)));
            let fields = std::iter::once(number(event)).chain(title);
            ("Change an event", fields.collect())
        }
        Op::Seal { event, .. } => ("Write a private event", vec![number(event)]),
        Op::AddPeople { event, people } => {
            let people = people.iter().map(|one| field("asks", Value::Account(*one)));
            let fields = std::iter::once(number(event)).chain(people);
            ("Ask people into an event", fields.collect())
        }
        Op::TakeOut { event, account } => {
            let who = field("who", Value::Account(*account));
            ("Take somebody out of an event", vec![number(event), who])
        }
        Op::SetWork { event, agent, work } => {
            let agent = field("agent", Value::Account(*agent));
            let fields = vec![number(event), agent, field("does", Value::text(work))];
            ("Say what an agent does in an event", fields)
        }
        Op::Move { moves } => {
            let moves = moves.iter().map(|to| {
                let to = format!("event {} to {}", to.event, to.starts);
                field("moves", Value::text(to))
            });
            ("Move events", moves.collect())
        }
        Op::SetWhen {
            event,
            from,
            when: at,
        } => {
            let at = field("when", Value::text(when(at)));
            (
                "Change when an event is",
                vec![number(event), one(from), at],
            )
        }
        Op::Answer { event, answer, .. } => {
            let answer = field("answer", Value::text(format!("{answer:?}")));
            ("Say whether you come", vec![number(event), answer])
        }
        Op::CallOff { event, time } => {
            let fields = std::iter::once(number(event)).chain(time.as_ref().map(one));
            ("Call off an event", fields.collect())
        }
        Op::BringBack { event, time } => {
            let fields = std::iter::once(number(event)).chain(time.as_ref().map(one));
            ("Have an event take place after all", fields.collect())
        }
        Op::DoNow { event, time } => {
            let fields = std::iter::once(number(event)).chain(time.as_ref().map(one));
            ("Have an event's agents work now", fields.collect())
        }
        Op::Show { list } => (
            "Show a list on everyone's calendar",
            vec![field("list", Value::text(list))],
        ),
        Op::Hide { list } => (
            "Take a list off everyone's calendar",
            vec![field("list", Value::text(list))],
        ),
        Op::SetZone { zone } => {
            let zone = zone.as_ref().map(|zone| field("zone", Value::text(zone)));
            ("Tell others your time zone", zone.into_iter().collect())
        }
        Op::Due { event, .. } => ("Do what is due of an event", vec![number(event)]),
        Op::NotDue { event, refused, .. } => {
            let why = field("because", Value::text(&refused.refusal.sentence));
            ("Pass over what could not be done", vec![number(event), why])
        }
        Op::Finish { event, time, done } => {
            let fields = std::iter::once(number(event)).chain(time.as_ref().map(one));
            let title = match done {
                true => "Mark something due as done",
                false => "Mark something due as not done",
            };
            (title, fields.collect())
        }
    };
    Description {
        title: title.to_owned(),
        fields,
    }
}
