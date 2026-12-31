//! What a reader sees of an agent's work. Who may read a place is its own program's to say (the
//! `resource` trait's `Access`), and work asked there is read by the same people
//! (`private_work.rs`): everyone else is told that it went on, when and with which tools, and one
//! line stands where its words are. The chain holds them unsealed, so this hides them from a screen
//! and keeps no secret. An agent reads a line in place of what a model refused for good too, since its
//! own would refuse it as well. The words of an encrypted conversation (`talks`) stand encrypted on the
//! chain, and nobody who reads here has a key to them, so one name stands in their place for all.
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, Origin, Principal, QueryCtx};
use identity_role::{Reading, ReadingAccount as _};
use messaging_trait::Resource;
use resource_trait::Readers;
use serde_json::{Value, json};

use crate::gathered::{GATHER, calls_of};
use crate::post_input::{self, Destination, PostInput};
use crate::private_work::{self, HANDOFF_FROM, Places};
use crate::refusals::{KEPT_FROM_AGENTS, REFUSED, left_out};
use crate::state::{BOOKINGS, TOPICS};
use crate::talks;
use crate::threads::lasting;
use crate::tools;
use crate::{
    Body, Booking, CallRow, CarriedOp, Frame, HarnessNotice, HeardInput, HeardWhy, Partial, Ran,
    SAID_PRIVATELY, Said, Waiter, Wire,
};

/// None where the place's program cannot say, which is no word that anyone may.
pub(crate) fn readers(ctx: &QueryCtx, at: &Resource) -> Result<Option<Readers>, Error> {
    let said = crate::messages::access(ctx, at)?;
    Ok(said.map(|access| access.map_or(Readers::Anyone, |access| access.readers)))
}

/// Whom one query is read for, and each place they were found to read or not.
pub(crate) struct Sight<'a> {
    ctx: &'a QueryCtx,
    reads: OnceCell<Reading>,
    is_an_agent: OnceCell<bool>,
    places: RefCell<BTreeMap<Resource, bool>>,
}

impl<'a> Sight<'a> {
    pub(crate) fn of(ctx: &'a QueryCtx) -> Sight<'a> {
        Sight {
            ctx,
            reads: OnceCell::new(),
            is_an_agent: OnceCell::new(),
            places: RefCell::default(),
        }
    }

    pub(crate) fn of_account(ctx: &'a QueryCtx, account: AccountNumber) -> Sight<'a> {
        Sight::of_reader(ctx, Some(account))
    }

    /// Of whom a program says that it asks for them, or for nobody. Whoever asks for themselves, by a key
    /// or as an agent through this program, says that of nobody else.
    pub(crate) fn told_by_a_program(ctx: &'a QueryCtx, reader: Option<AccountNumber>) -> Sight<'a> {
        let is_a_program = matches!(ctx.env().origin, Origin::Program(_));
        match is_a_program && ctx.reads_for().is_none() {
            true => Sight::of_reader(ctx, reader),
            false => Sight::of(ctx),
        }
    }

    fn of_reader(ctx: &'a QueryCtx, reader: Option<AccountNumber>) -> Sight<'a> {
        Sight {
            reads: OnceCell::from(Reading::Account(reader)),
            ..Sight::of(ctx)
        }
    }

    fn reads(&self) -> &Reading {
        let asked = || self.ctx.reading().unwrap_or(Reading::Account(None));
        self.reads.get_or_init(asked)
    }

    /// The account it is read for, where that is one.
    pub(crate) fn reader(&self) -> Option<AccountNumber> {
        self.reads().account()
    }

    /// Whether a model reads it, which would refuse its own agent over what another one refused.
    fn is_an_agent(&self) -> Result<bool, Error> {
        if let Some(known) = self.is_an_agent.get() {
            return Ok(*known);
        }
        let is_one = match self.reads().account() {
            Some(reader) => crate::posted::takes_turns(self.ctx, reader)?,
            None => false,
        };
        Ok(*self.is_an_agent.get_or_init(|| is_one))
    }

    pub(crate) fn may_read(&self, at: &Resource) -> bool {
        if *self.reads() == Reading::Chain {
            return true;
        }
        if let Some(known) = self.places.borrow().get(at) {
            return *known;
        }
        let admits = |readers: Readers| match self.reads().account() {
            Some(account) => readers.admit(account),
            None => readers == Readers::Anyone,
        };
        let may = readers(self.ctx, at).is_ok_and(|readers| readers.is_some_and(admits));
        self.places.borrow_mut().insert(at.clone(), may);
        may
    }

    pub(crate) fn of_conversation(&self, thread: u64) -> Seen<'_> {
        Seen {
            sight: self,
            thread,
            sees_all: OnceCell::new(),
            sees_unnoted: OnceCell::new(),
            is_talk: OnceCell::new(),
        }
    }

    pub(crate) fn topic(&self, thread: u64) -> Result<Option<String>, Error> {
        let Some(topic) = TOPICS.get(self.ctx, &thread)? else {
            return Ok(None);
        };
        let is_seen = self.of_conversation(thread).sees_topic()?;
        Ok(is_seen.then_some(topic))
    }

    /// One that names no conversation is seen by its agent alone: nothing says where it was asked.
    pub(crate) fn sees_booking(&self, booking: &Booking) -> Result<bool, Error> {
        match booking.thread {
            Some(thread) => self.of_conversation(thread).sees_block(booking.booked),
            None => Ok(self.reads().sees(Some(booking.agent))),
        }
    }

    pub(crate) fn sees_waiter(&self, waiter: &Waiter) -> Result<bool, Error> {
        match waiter {
            Waiter::Call { thread, call, .. } => self.of_conversation(*thread).sees_call(call),
            Waiter::Run { entry } => self.sees_entry(*entry),
        }
    }

    fn sees_entry(&self, entry: u64) -> Result<bool, Error> {
        match BOOKINGS.get(self.ctx, &entry)? {
            Some(booking) => self.sees_booking(&booking),
            None => Ok(true),
        }
    }

    pub(crate) fn booking(&self, booking: Booking) -> Result<Booking, Error> {
        if self.sees_booking(&booking)? {
            return Ok(booking);
        }
        let ran = booking.ran.map(|ran| Ran {
            text: SAID_PRIVATELY.to_owned(),
            ..ran
        });
        Ok(Booking {
            payload: Vec::new(),
            ran,
            ..booking
        })
    }
}

/// What the reader sees of one conversation, whose own agent sees all of it.
pub(crate) struct Seen<'a> {
    sight: &'a Sight<'a>,
    thread: u64,
    sees_all: OnceCell<bool>,
    sees_unnoted: OnceCell<bool>,
    is_talk: OnceCell<bool>,
}

impl Seen<'_> {
    fn sees_all(&self) -> bool {
        *self.sees_all.get_or_init(|| {
            let reads = self.sight.reads();
            let Some(reader) = reads.account() else {
                return *reads == Reading::Chain;
            };
            let one = lasting(self.sight.ctx, self.thread);
            one.is_ok_and(|one| one.is_some_and(|one| one.agent == reader))
        })
    }

    fn is_talk(&self) -> bool {
        let asked = || talks::is_talk(self.sight.ctx, self.thread);
        *self.is_talk.get_or_init(asked)
    }

    pub(crate) fn sees(&self, at: &Resource) -> bool {
        self.sees_all() || self.sight.may_read(at)
    }

    fn sees_unnoted(&self) -> bool {
        *self.sees_unnoted.get_or_init(|| {
            let named = private_work::place_till_noted(self.sight.ctx, self.thread);
            named.is_ok_and(|named| named.is_none_or(|at| self.sees(&at)))
        })
    }

    fn sees_each(&self, places: Places) -> bool {
        self.sees_unnoted() && places.iter().all(|at| self.sees(at))
    }

    pub(crate) fn sees_now(&self) -> Result<bool, Error> {
        let places = private_work::now(self.sight.ctx, self.thread)?;
        Ok(self.sees_each(places))
    }

    /// Whether the reader may read all of what it ever did, whatever it did it for.
    pub(crate) fn sees_whatever_it_did(&self) -> Result<bool, Error> {
        let places = private_work::ever(self.sight.ctx, self.thread)?;
        Ok(self.sees_each(places))
    }

    fn sees_block(&self, height: u64) -> Result<bool, Error> {
        let places = private_work::in_block(self.sight.ctx, self.thread, height)?;
        Ok(self.sees_each(places))
    }

    fn sees_topic(&self) -> Result<bool, Error> {
        let places = private_work::of_topic(self.sight.ctx, self.thread)?;
        Ok(self.sees_each(places))
    }

    pub(crate) fn sees_call(&self, call: &str) -> Result<bool, Error> {
        let places = private_work::of_call(self.sight.ctx, self.thread, call)?;
        let places = match places {
            Some(places) => places,
            None => private_work::ever(self.sight.ctx, self.thread)?,
        };
        Ok(self.sees_each(places))
    }

    /// Whether the reply forming now is seen: it is work of what the reader reads, and what it posts
    /// so far goes nowhere else. A post that says its words before its place waits for the place, and
    /// a gather for all it holds.
    pub(crate) fn sees_reply(&self, head: &Partial) -> Result<bool, Error> {
        if self.sees_all() {
            return Ok(true);
        }
        for (block, said) in (0..).zip(&head.said) {
            let Said::ToolUse { name, input, .. } = said else {
                continue;
            };
            let grown = crate::replies::block_text(self.sight.ctx, self.thread, block)?;
            if !self.sees_where_it_posts(name, &[input.as_str(), &grown].concat()) {
                return Ok(false);
            }
        }
        self.sees_now()
    }

    fn sees_where_it_posts(&self, tool: &str, input: &str) -> bool {
        if post_input::posts(tool) {
            return match PostInput::of(input).destination() {
                Destination::At(at) => self.sees(&at.resource),
                Destination::Unsaid => true,
                Destination::Nowhere => false,
            };
        }
        if tool != GATHER {
            return true;
        }
        let Ok(held) = serde_json::from_str(input) else {
            return false;
        };
        calls_of(&held).all(|(tool, input)| self.sees_where_it_posts(tool, &input.to_string()))
    }

    pub(crate) fn frame(&self, mut frame: Frame) -> Result<Frame, Error> {
        if self.is_talk() {
            talks::hide_body(&mut frame.body);
        }
        if self.sees_all() {
            return self.without_what_was_refused(frame);
        }
        let places = private_work::of_frame(self.sight.ctx, self.thread, &frame)?;
        let told_of = private_work::of_unheard(self.sight.ctx, self.thread, &frame.body)?;
        let is_seen = self.sees_each(places) && told_of.is_some_and(|at| self.sees_each(at));
        let frame = self.without_what_was_refused(frame)?;
        let body = self.body(frame.body, is_seen)?;
        Ok(Frame { body, ..frame })
    }

    fn without_what_was_refused(&self, frame: Frame) -> Result<Frame, Error> {
        let was_refused = REFUSED.has(self.sight.ctx, &(self.thread, frame.seq));
        Ok(match was_refused && self.sight.is_an_agent()? {
            true => left_out(frame, KEPT_FROM_AGENTS),
            false => frame,
        })
    }

    pub(crate) fn held(&self, mut body: Body) -> Result<Body, Error> {
        if self.is_talk() {
            talks::hide_body(&mut body);
        }
        if self.sees_all() {
            return Ok(body);
        }
        let row = crate::agents::thread(self.sight.ctx, self.thread)?;
        let places = private_work::of_input(self.sight.ctx, &row, &body)?;
        self.body(body, self.sees_each(places))
    }

    fn body(&self, body: Body, is_seen: bool) -> Result<Body, Error> {
        let text = SAID_PRIVATELY.to_owned();
        Ok(match body {
            Body::Heard { items } => {
                let items = items.into_iter().map(|item| self.heard(item));
                Body::Heard {
                    items: items.collect(),
                }
            }
            Body::Turn {
                model,
                config,
                said,
                stop,
                usage,
            } => Body::Turn {
                model,
                config,
                said: self.said(said, is_seen),
                stop,
                usage,
            },
            Body::Harness { notice } => Body::Harness {
                notice: match is_seen {
                    true => self.notice(notice)?,
                    false => notice.left_out(text),
                },
            },
            Body::Receipt { .. } => body,
            Body::Post { author, text: said } if is_seen => Body::Post {
                text: match self.sees_handoff(&author)? {
                    true => said,
                    false => text,
                },
                author,
            },
            _ if is_seen => body,
            #[allow(deprecated)]
            Body::Post { author, .. } => Body::Post { author, text },
            #[allow(deprecated)]
            Body::Light { author, .. } => Body::Light { author, text },
            Body::Refused { call, tool, .. } => Body::Refused {
                call,
                tool,
                problem: text,
            },
            Body::Result {
                call, tool, failed, ..
            } => Body::Result {
                call,
                tool,
                text,
                failed,
            },
            Body::Arrived {
                call, tool, failed, ..
            } => Body::Arrived {
                call,
                tool,
                text,
                failed,
            },
            Body::Read { call, tool, .. } => Body::Result {
                call,
                tool,
                text,
                failed: false,
            },
            Body::Notice { .. } => Body::Notice { text },
            Body::Compaction { .. } => Body::Compaction {
                wire: Wire::Harness,
                block: crate::wire::harness::unsealed_summary(text),
            },
        })
    }

    fn heard(&self, mut item: HeardInput) -> HeardInput {
        let envelope = &mut item.envelope;
        let is_seen = self.sees(&envelope.place.resource);
        let named = envelope.names.take();
        envelope.names = named.filter(|named| is_seen && self.sees(&named.place.resource));
        if !is_seen {
            envelope.text = SAID_PRIVATELY.to_owned();
            envelope.place.label = None;
            let says_more = matches!(
                envelope.why,
                HeardWhy::Reaction { .. } | HeardWhy::ToSay { .. }
            );
            if says_more {
                envelope.why = HeardWhy::Notice;
            }
        }
        item
    }

    /// What a work conversation began with is the agent's own word from the one it was opened from,
    /// and is seen as that one's work is.
    fn sees_handoff(&self, author: &Principal) -> Result<bool, Error> {
        let ctx = self.sight.ctx;
        let Some(opener) = HANDOFF_FROM.get(ctx, &self.thread)? else {
            return Ok(true);
        };
        let one = lasting(ctx, self.thread)?;
        match one.filter(|one| *author == Principal::Account(one.agent)) {
            Some(one) => self.sight.of_conversation(opener).sees_block(one.opened),
            None => Ok(true),
        }
    }

    fn sees_run(&self, notice: &HarnessNotice) -> Result<bool, Error> {
        match notice {
            HarnessNotice::Ran { entry, .. } => self.sight.sees_entry(*entry),
            HarnessNotice::WorkEnded { of, .. } => self.sight.sees_waiter(&of.waiter),
            _ => Ok(true),
        }
    }

    /// A notice that repeats another conversation's words is seen as those are, and one of what a
    /// booked run did as the booking is.
    fn notice(&self, notice: HarnessNotice) -> Result<HarnessNotice, Error> {
        if !self.sees_run(&notice)? {
            return Ok(notice.left_out(SAID_PRIVATELY.to_owned()));
        }
        Ok(match notice {
            HarnessNotice::Handed {
                from,
                place,
                height,
                text,
            } => {
                let is_seen = self.sight.of_conversation(from).sees_block(height)?;
                HarnessNotice::Handed {
                    from,
                    place,
                    height,
                    text: match is_seen {
                        true => text,
                        false => SAID_PRIVATELY.to_owned(),
                    },
                }
            }
            HarnessNotice::WorkClosed {
                conversation,
                place,
                height,
                topic,
            } => {
                let is_seen = self.sight.of_conversation(conversation).sees_topic()?;
                HarnessNotice::WorkClosed {
                    conversation,
                    place,
                    height,
                    topic: topic.filter(|_| is_seen),
                }
            }
            notice => notice,
        })
    }

    fn said(&self, said: Vec<Said>, is_seen: bool) -> Vec<Said> {
        let words_are_seen = is_seen
            && said.iter().all(|said| match said {
                Said::ToolUse { name, input, .. } => self.sees_where_it_posts(name, input),
                _ => true,
            });
        let mut told: Vec<Said> = Vec::new();
        for said in said {
            told.push(match said {
                Said::ToolUse { id, name, input } => Said::ToolUse {
                    input: self.input(&name, input, is_seen),
                    id,
                    name,
                },
                said if words_are_seen => said,
                Said::Text(_) | Said::Cited { .. } => match told.last() {
                    Some(Said::Text(_)) => continue,
                    _ => Said::Text(SAID_PRIVATELY.to_owned()),
                },
                Said::Thinking { .. } | Said::RedactedThinking(_) => continue,
                said if is_seen => said,
                Said::ServerToolUse { id, name, .. } => Said::ServerToolUse {
                    id,
                    name,
                    input: json!(SAID_PRIVATELY).to_string(),
                },
                Said::ServerToolResult(_) => Said::ServerToolResult(SAID_PRIVATELY.to_owned()),
            });
        }
        told
    }

    pub(crate) fn call(&self, mut row: CallRow) -> Result<CallRow, Error> {
        if self.is_talk() {
            talks::hide_input(&mut row.input);
        }
        if self.sees_all() {
            return Ok(row);
        }
        let is_seen = self.sees_block(row.made)?;
        let input = std::mem::take(&mut row.input);
        row.input = self.input(&row.tool, input, is_seen);
        Ok(row)
    }

    pub(crate) fn carried(&self, call: &str, carried: CarriedOp) -> Result<CarriedOp, Error> {
        if self.sees_call(call)? {
            return Ok(carried);
        }
        Ok(CarriedOp {
            op: json!(SAID_PRIVATELY).to_string(),
            answer: None,
            ..carried
        })
    }

    fn input(&self, tool: &str, input: String, is_seen: bool) -> String {
        let told = match serde_json::from_str(&input) {
            Ok(taken) => self.instead_of(tool, &taken, is_seen),
            Err(_) => (!is_seen).then(|| json!(SAID_PRIVATELY)),
        };
        told.map_or(input, |told| told.to_string())
    }

    /// What is told in place of a call's input, none where the reader sees that whole. A post is seen
    /// by who reads the place it goes to, whatever work it was part of, and a gather call by call.
    fn instead_of(&self, tool: &str, input: &Value, is_seen: bool) -> Option<Value> {
        let posts_to = match post_input::posts(tool) {
            true => PostInput::of(&input.to_string()).destination(),
            false => Destination::Unsaid,
        };
        if let Destination::At(at) = posts_to {
            let told = || {
                let place = ["at", "reply_to"].into_iter();
                let place = place.filter_map(|part| Some((part, input.get(part)?.clone())));
                let words = ("text", json!(SAID_PRIVATELY));
                let told = place.chain([words]);
                Value::Object(told.map(|(part, told)| (part.to_owned(), told)).collect())
            };
            return (!self.sees(&at.resource)).then(told);
        }
        let holds_calls = tool == GATHER && input["calls"].is_array();
        let told = match holds_calls {
            true => self.instead_of_each(input, is_seen)?,
            false if is_seen => return None,
            false => json!(SAID_PRIVATELY),
        };
        Some(match (tools::detached(input), told) {
            (true, Value::Object(mut fields)) => {
                fields.insert("detach".into(), json!(true));
                Value::Object(fields)
            }
            (true, told) => json!({ "detach": true, "input": told }),
            (false, told) => told,
        })
    }

    fn instead_of_each(&self, gathered: &Value, is_seen: bool) -> Option<Value> {
        let mut is_whole = true;
        let mut told = Vec::new();
        for (tool, input) in calls_of(gathered) {
            let instead = self.instead_of(tool, input, is_seen);
            is_whole &= instead.is_none();
            let input = instead.unwrap_or_else(|| input.clone());
            told.push(json!({ "tool": tool, "input": input }));
        }
        (!is_whole).then(|| json!({ "calls": told }))
    }
}
