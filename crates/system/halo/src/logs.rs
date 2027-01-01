//! Each reading waits for a reader grant, for the owner to see exactly what they let go, or for the computer.
//! Only the last puts an ask beside the placements a computer reads. The owner's preview never takes that road.
use ::program::within::{call_of, filled_by};
use ::program::{
    Cause, Error, ExecCtx, QueryCtx, Ticket, invalid, not_found, unauthorized, wrong_state,
};
use abi::carrier::Runs;
use abi::open::{Later, Open};
use abi::role::halo::{Class, LOGS_LANE, LogAsk, LogLines};
use approvals_trait::{Choice, Op as Asked, Settled};
use awaits_role::Resolve as _;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::{AccountNumber, AsksAccount as _, CallsAccount as _, in_person};
use notifications_trait::{Relation, Report, Strength};
use notifier_trait::{
    Actor, Change, Object, PanelClear, PanelMark, PanelRow, PanelsFor, Reason, Unanswered, Words,
};
use store::{Item, Map, Set};

use crate::placements::{
    account_of, claimed_signer, its_owners, listed_node, owned_by_sender, placed_at, ran, stated,
};
use crate::{LINES_TO_SEE, LOG_ASK, LogAsked, LogReader, LogSeen, Logs, Op, gave, place, rules};

/// A reading on a computer, by the computer's key and the reading's number.
type At = (Vec<u8>, u64);

pub(crate) const KEPT: Set<(Vec<u8>, String)> = Set::new(abi::role::halo::LOG_KEPT);
pub(crate) const ASKS: Map<At, Open<LogAsk>> = Map::new(abi::role::halo::LOG_ASKS);
pub(crate) const READERS: Map<(Vec<u8>, AccountNumber), u64> = Map::new("log-readers/");
pub(crate) const READINGS: Map<At, Reading> = Map::new("log-readings/");
pub(crate) const TO_SEE: Map<(AccountNumber, u64), Vec<u8>> = Map::new("logs-to-see/");
pub(crate) const NEXT_READING: Item<u64> = Item::new("next-log-reading");

const SEE_THEM_FIRST: &str = "Only you see these lines until you let them be read.";

/// Somebody's call that waits for lines of a log.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Reading {
    ask: LogAsk,
    ticket: Ticket,
    waits_for: WaitsFor,
    since: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum WaitsFor {
    /// The computer, which finds it in `ASKS`.
    Computer = 0,
    /// The owner’s yes to this reader, one question for all the reader’s calls on this computer.
    AReader = 1,
    /// This account, the computer's owner, who is to see the lines and let them go.
    ToSee(AccountNumber) = 2,
}

pub(crate) fn keeps(ctx: &ExecCtx, node: Vec<u8>, program: String) -> Result<(), Error> {
    let lane = format!("{}/{LOGS_LANE}", ctx.env().program);
    if rules::lane(ctx, &lane)?.is_none() {
        rules::open(ctx, lane, Class::Client)?;
    }
    KEPT.insert(ctx, &(node, program));
    Ok(())
}

pub(crate) fn read(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    before: Option<u64>,
    lines: u32,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    in_person(ctx)?;
    let Some(owner) = listed_node(ctx, &node)?.owner else {
        return Err(wrong_state(
            "no account claimed this computer yet, so nobody can let its logs be read",
        ));
    };
    if lines == 0 {
        return Err(invalid("a reading asks for at least one line"));
    }
    let is_shown_first = answers_for(ctx, &node, &program)?.in_app.0;
    if !matches!(ctx.env().cause, Cause::Call { .. }) {
        return Err(wrong_state(
            "the lines come as the answer of a call, and nobody waits for one of an op signed by hand: an agent reads them from here, and whoever is at that computer with `ducktape logs`",
        ));
    }
    let may_read = by == owner || READERS.has(ctx, &(node.clone(), by));
    let waits_for = match (may_read, is_shown_first) {
        (true, _) => WaitsFor::Computer,
        (false, true) => WaitsFor::ToSee(owner),
        (false, false) => WaitsFor::AReader,
    };
    let ask = LogAsk {
        by,
        program,
        before,
        lines,
        exactly: None,
    };
    let at = (node, NEXT_READING.get(ctx)?.unwrap_or(1));
    match waits_for {
        WaitsFor::Computer => ASKS.put(ctx, &at, &Open::of(&ask)),
        WaitsFor::AReader => ask_to_let_in(ctx, &at, &ask, owner)?,
        WaitsFor::ToSee(owner) => ask_to_see(ctx, &at, &ask, owner)?,
    }
    NEXT_READING.put(ctx, &(at.1 + 1));
    let ticket = ctx.defer()?;
    let reading = Reading {
        ask,
        ticket,
        waits_for,
        since: ctx.env().time,
    };
    READINGS.put(ctx, &at, &reading);
    Ok(())
}

fn answers_for(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Runs, Error> {
    let computer = abi::hex(node);
    let Some(runs) = runs(ctx, node)?.filter(|runs| runs.keeps_logs.0) else {
        return Err(wrong_state(format!(
            "computer {computer} keeps no logs: the release it runs is from before it could"
        )));
    };
    let of_it = (node.to_vec(), program.to_owned());
    if KEPT.has(ctx, &of_it) {
        return Ok(runs);
    }
    Err(wrong_state(
        match placed_at(ctx, program.to_owned(), node.to_vec())? {
            None => format!("{program} is not on computer {computer}, so there is no log of it"),
            Some(_) => format!(
                "computer {computer} keeps no log of {program}, which came there before one could be kept: it keeps one from when its owner puts it there again, by {}",
                gave::with_all_of_it(ctx, node, program)?
            ),
        },
    ))
}

fn runs(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Runs>, Error> {
    Ok(ran(ctx, node)?.and_then(|told| told.read()))
}

pub(crate) fn waits_for_its_sender(op: &Op) -> bool {
    match op {
        Op::ReadLog { .. } => true,
        Op::AnswerLogAsk { lets, .. } => lets.is_some(),
        Op::ChangeLogReaders { add, .. } => !add.is_empty(),
        _ => false,
    }
}

fn key(node: &[u8], by: AccountNumber) -> String {
    format!("log-reader/{}/{by}", abi::hex(node))
}

fn ask_to_let_in(ctx: &ExecCtx, at: &At, ask: &LogAsk, owner: AccountNumber) -> Result<(), Error> {
    let (node, _) = at;
    let LogAsk { by, program, .. } = ask;
    if is_asked(ctx, at, *by)? {
        return Ok(());
    }
    let Some(seat) = filled_by::<Asked>(ctx) else {
        return Err(nobody_asks(ctx, node, *by, owner)?);
    };
    let readers = |add, remove| Op::ChangeLogReaders {
        node: node.clone(),
        add,
        remove,
    };
    let who = ctx.called_apart(*by)?;
    let app = its_title(ctx, program)?;
    let computer = called(ctx, node)?;
    let choice = Choice {
        key: key(node, *by),
        approve: abi::encode(&readers(vec![*by], Vec::new())),
        decline: abi::encode(&readers(Vec::new(), vec![*by])),
        why: format!(
            "{who} asks to read the logs of the apps on {computer}\nThis time it wants the log of {app}. A yes lets it read the log of every app there from now on, until you take that back on the computer's page. What it reads is then there for everyone in this workspace to see, and can't be deleted.\nA no tells it so. It waits until you answer."
        ),
        signers: vec![owner],
        from: None,
    };
    call_of(ctx, seat, &Asked::Ask(choice));
    Ok(())
}

fn ask_to_see(ctx: &ExecCtx, at: &At, ask: &LogAsk, owner: AccountNumber) -> Result<(), Error> {
    if ask.lines > LINES_TO_SEE {
        return Err(invalid(format!(
            "account {owner} reads the lines themself before they let you have them, so a reading of that computer's logs is of {LINES_TO_SEE} lines at most: ask for those, and for the ones before them next"
        )));
    }
    TO_SEE.put(ctx, &(owner, at.1), &at.0);
    tell(ctx, at, ask.by, Some(owner))
}

fn tell(
    ctx: &ExecCtx,
    (node, number): &At,
    by: AccountNumber,
    owner: Option<AccountNumber>,
) -> Result<(), Error> {
    let relations = owner.map(|recipient| Relation {
        recipient,
        reason: Reason::Mention,
        detail: Vec::new(),
    });
    let report = Report {
        object: Object::new(LOG_ASK, format!("{}.{number}", abi::hex(node)))?,
        actor: Actor::Account(by),
        relations: relations
            .map(|related| related.noted(Some(Strength::Alert)))
            .into_iter()
            .collect(),
    };
    notifications_trait::try_report(ctx, vec![report]);
    Ok(())
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    let object = &change.source.object;
    let of = (object.id().split_once('.')).filter(|_| object.kind() == LOG_ASK);
    let at = of.and_then(|(node, number)| Some((abi::unhex(node)?, number.parse().ok()?)));
    let Some((at, reading)) = at.map(|at| to_see(ctx, at)).transpose()?.flatten() else {
        return Ok(None);
    };
    let called = format!("The log of {}", its_title(ctx, &reading.ask.program)?);
    let title = wants(ctx, &at, &reading)?;
    let item = address(&at);
    Ok(Some(Words {
        waits: true,
        ..Words::of(
            &ctx.env().program,
            &item,
            called,
            title,
            SEE_THEM_FIRST.to_owned(),
        )
    }))
}

pub(crate) fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
    let to_be_seen = TO_SEE.scan(ctx, TO_SEE.prefix_of(&of.account))?;
    let mut rows = Vec::new();
    for ((_, number), node) in to_be_seen.into_iter().rev().take(of.rows.into()) {
        let Some((at, reading)) = to_see(ctx, (node, number))? else {
            continue;
        };
        let address = address(&at);
        let address: Vec<&str> = address.iter().map(String::as_str).collect();
        rows.push(PanelRow {
            who: Some(reading.ask.by),
            text: wants(ctx, &at, &reading)?,
            mark: PanelMark::Due,
            link: ducklink::path(&ctx.env().program, &address),
            line: Later(SEE_THEM_FIRST.to_owned()),
            at: Later(Some(reading.since)),
            more: Later(0),
            press: Later(None),
            clears: Later(Some(PanelClear {
                leaves_it: Unanswered::Declined,
                op: abi::encode(&Op::AnswerLogAsk {
                    node: at.0,
                    ask: number,
                    lets: None,
                }),
            })),
        });
    }
    Ok(rows)
}

fn address((node, number): &At) -> [String; 3] {
    [LOG_ASK.to_owned(), abi::hex(node), number.to_string()]
}

fn to_see(ctx: &QueryCtx, at: At) -> Result<Option<(At, Reading)>, Error> {
    let reading = READINGS.get(ctx, &at)?;
    let waits = |reading: &Reading| matches!(reading.waits_for, WaitsFor::ToSee(_));
    Ok(reading.filter(waits).map(|reading| (at, reading)))
}

fn wants(ctx: &QueryCtx, (node, _): &At, reading: &Reading) -> Result<String, Error> {
    let who = ctx.called_apart(reading.ask.by)?;
    let app = its_title(ctx, &reading.ask.program)?;
    let computer = called(ctx, node)?;
    Ok(format!(
        "{who} asks to read what {app} logged on {computer}"
    ))
}

pub(crate) fn its_title(ctx: &QueryCtx, program: &str) -> Result<String, Error> {
    let title = stated(ctx, program)?.and_then(|stated| Some(stated.on_a_computer?.title));
    Ok(title.unwrap_or_else(|| program.to_owned()))
}

fn called(ctx: &QueryCtx, node: &[u8]) -> Result<String, Error> {
    match account_of(ctx, node) {
        Ok(Some(account)) => ctx.called(account),
        Ok(None) | Err(_) => Ok(format!("computer {}", abi::hex(node))),
    }
}

fn nobody_asks(
    ctx: &QueryCtx,
    node: &[u8],
    by: AccountNumber,
    owner: AccountNumber,
) -> Result<Error, Error> {
    let node = abi::hex(node);
    let op = format!(r#"{{"change_log_readers":{{"node":"{node}","add":[{by}],"remove":[]}}}}"#);
    Ok(unauthorized(format!(
        "account {by} is not among those who read this computer's logs, and nothing on this network puts a question to its people (the role approvals). {}",
        ctx.ask_account_to_sign(owner, &op)?
    )))
}

fn is_asked(ctx: &QueryCtx, at: &At, by: AccountNumber) -> Result<bool, Error> {
    let mut others = on(ctx, &at.0)?.into_iter().filter(|(other, _)| other != at);
    Ok(others.any(|(_, other)| other.waits_for == WaitsFor::AReader && other.ask.by == by))
}

fn on(ctx: &QueryCtx, node: &Vec<u8>) -> Result<Vec<(At, Reading)>, Error> {
    READINGS.scan(ctx, READINGS.prefix_of(node))
}

fn settle(ctx: &ExecCtx, at: &At, reading: &Reading, settled: Settled) -> Result<(), Error> {
    let by = reading.ask.by;
    match reading.waits_for {
        WaitsFor::Computer => {}
        WaitsFor::AReader => {
            let seat = filled_by::<Asked>(ctx);
            let waits_on = is_asked(ctx, at, by)?;
            if let Some(seat) = seat.filter(|_| !waits_on) {
                let key = key(&at.0, by);
                call_of(ctx, seat, &Asked::Settle { key, settled });
            }
        }
        WaitsFor::ToSee(owner) => {
            TO_SEE.remove(ctx, &(owner, at.1));
            tell(ctx, at, by, None)?;
        }
    }
    Ok(())
}

fn hand(
    ctx: &ExecCtx,
    at: &At,
    reading: &Reading,
    ask: LogAsk,
    by: AccountNumber,
) -> Result<(), Error> {
    ASKS.put(ctx, at, &Open::of(&ask));
    let handed = Reading {
        ask,
        waits_for: WaitsFor::Computer,
        ..reading.clone()
    };
    READINGS.put(ctx, at, &handed);
    settle(ctx, at, reading, Settled::Approved { by })
}

fn end(
    ctx: &ExecCtx,
    at: &At,
    reading: &Reading,
    answer: Result<Open<LogLines>, Error>,
    settled: Settled,
) -> Result<(), Error> {
    READINGS.remove(ctx, at);
    ASKS.remove(ctx, at);
    settle(ctx, at, reading, settled)?;
    let answer = answer.map(|lines| abi::encode(&lines));
    ctx.resolve(reading.ticket, answer).map(drop)
}

pub(crate) fn told(
    ctx: &ExecCtx,
    number: u64,
    read: Result<Open<LogLines>, String>,
) -> Result<(), Error> {
    let at = (claimed_signer(ctx)?, number);
    let handed = |reading: &Reading| reading.waits_for == WaitsFor::Computer;
    let Some(reading) = READINGS.get(ctx, &at)?.filter(handed) else {
        return Err(not_found(format!(
            "nobody waits for the lines of reading {number} on this computer"
        )));
    };
    end(
        ctx,
        &at,
        &reading,
        read.map_err(wrong_state),
        Settled::TakenBack,
    )
}

pub(crate) fn answer(ctx: &ExecCtx, at: At, lets: Option<LogSeen>) -> Result<(), Error> {
    let listed = listed_node(ctx, &at.0)?;
    let Some(reading) = READINGS.get(ctx, &at)? else {
        return Err(not_found(format!(
            "reading {} on this computer is over, so nothing waits for this answer",
            at.1
        )));
    };
    let by = reading.ask.by;
    let sender = ctx.sender_account()?;
    let withdrawn = lets.is_none() && sender == by;
    if withdrawn {
        let over = wrong_state(format!("account {by} took this reading back"));
        return end(ctx, &at, &reading, Err(over), Settled::TakenBack);
    }
    if listed.owner != Some(sender) {
        return Err(its_owners(ctx, &listed, "this op")?);
    }
    let Some(seen) = lets else {
        let declined = Settled::Declined { by: sender };
        return end(ctx, &at, &reading, Err(said_no(sender)), declined);
    };
    in_person(ctx)?;
    if !matches!(reading.waits_for, WaitsFor::ToSee(_)) {
        return Err(wrong_state(format!(
            "reading {} waits for nobody to see its lines, so there are none to let go",
            at.1
        )));
    }
    let LogSeen {
        before,
        lines,
        sha256,
    } = seen;
    if !(1..=reading.ask.lines).contains(&lines) {
        return Err(invalid(format!(
            "reading {} is of 1 to {} lines, not {lines}",
            at.1, reading.ask.lines
        )));
    }
    if reading.ask.before.is_some_and(|end| before > end) {
        return Err(invalid(format!(
            "the last line shown would be past the end of reading {}",
            at.1
        )));
    }
    let ask = LogAsk {
        before: Some(before),
        lines,
        exactly: Some(sha256),
        ..reading.ask.clone()
    };
    hand(ctx, &at, &reading, ask, sender)
}

fn said_no(owner: AccountNumber) -> Error {
    unauthorized(format!(
        "account {owner}, who owns that computer, does not let you read its logs"
    ))
}

pub(crate) fn change_readers(
    ctx: &ExecCtx,
    node: Vec<u8>,
    add: Vec<AccountNumber>,
    remove: Vec<AccountNumber>,
) -> Result<(), Error> {
    owned_by_sender(ctx, &node)?;
    let owner = ctx.sender_account()?;
    if !add.is_empty() {
        in_person(ctx)?;
        if runs(ctx, &node)?.is_some_and(|runs| runs.in_app.0) {
            return Err(wrong_state(
                "nobody is let read the logs of a computer that runs in its person's app from now on: you are shown the lines of each reading there before you let them go (AnswerLogAsk)",
            ));
        }
        place::exist(ctx, &add)?;
    }
    for account in &remove {
        READERS.remove(ctx, &(node.clone(), *account));
    }
    for account in &add {
        let reader = (node.clone(), *account);
        if !READERS.has(ctx, &reader) {
            READERS.put(ctx, &reader, &ctx.env().time);
        }
    }
    for (at, reading) in on(ctx, &node)? {
        let by = reading.ask.by;
        if add.contains(&by) {
            if reading.waits_for == WaitsFor::AReader {
                hand(ctx, &at, &reading, reading.ask.clone(), owner)?;
            }
        } else if remove.contains(&by) {
            let declined = Settled::Declined { by: owner };
            end(ctx, &at, &reading, Err(said_no(owner)), declined)?;
        }
    }
    Ok(())
}

pub(crate) fn ends_there(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<(), Error> {
    KEPT.remove(ctx, &(node.to_vec(), program.to_owned()));
    end_of(
        ctx,
        node,
        program,
        "it was taken off that computer, and its log with it",
    )
}

pub(crate) fn follow(ctx: &ExecCtx, node: &[u8], from: &str, to: &str) -> Result<(), Error> {
    let before = (node.to_vec(), from.to_owned());
    if KEPT.has(ctx, &before) {
        KEPT.remove(ctx, &before);
        KEPT.insert(ctx, &(before.0, to.to_owned()));
    }
    let why = format!("it is called {to} now: read its log by that name");
    end_of(ctx, node, from, &why)
}

fn end_of(ctx: &ExecCtx, node: &[u8], program: &str, why: &str) -> Result<(), Error> {
    let of_it = |(_, reading): &(At, Reading)| reading.ask.program == program;
    for (at, reading) in on(ctx, &node.to_vec())?.into_iter().filter(of_it) {
        let over = wrong_state(format!("nobody reads what {program} logged there: {why}"));
        end(ctx, &at, &reading, Err(over), Settled::TakenBack)?;
    }
    Ok(())
}

pub(crate) fn forget(ctx: &ExecCtx, node: &Vec<u8>) -> Result<(), Error> {
    for (reader, _) in READERS.scan(ctx, READERS.prefix_of(node))? {
        READERS.remove(ctx, &reader);
    }
    Ok(())
}

pub(crate) fn shown_first(ctx: &ExecCtx, node: &Vec<u8>) -> Result<(), Error> {
    forget(ctx, node)?;
    let owner = crate::placements::node(ctx, node)?.and_then(|node| node.owner);
    for (at, reading) in on(ctx, node)? {
        let is_let_go = reading.ask.exactly.is_some() || Some(reading.ask.by) == owner;
        let goes_on = is_let_go || matches!(reading.waits_for, WaitsFor::ToSee(_));
        if !goes_on {
            let over = wrong_state(
                "that computer runs in its person's app now, who sees the lines of each reading before you do: ask again",
            );
            end(ctx, &at, &reading, Err(over), Settled::TakenBack)?;
        }
    }
    Ok(())
}

pub(crate) fn logs(ctx: &QueryCtx, node: Vec<u8>) -> Result<Option<Open<Logs>>, Error> {
    if crate::placements::node(ctx, &node)?.is_none() {
        return Ok(None);
    }
    let kept = KEPT.scan(ctx, KEPT.prefix_of(&node))?;
    let readers = READERS.scan(ctx, READERS.prefix_of(&node))?.into_iter();
    let readers = readers.map(|((_, account), since_ms)| LogReader { account, since_ms });
    let runs = runs(ctx, &node)?;
    let is = |of: fn(&Runs) -> bool| runs.as_ref().is_some_and(of);
    let waits = |reading: &Reading| matches!(reading.waits_for, WaitsFor::ToSee(_));
    let asks = on(ctx, &node)?.into_iter();
    let asks = asks.filter(|(_, reading)| waits(reading));
    let asks = asks.map(|((_, ask), reading)| {
        let LogAsk {
            by,
            program,
            before,
            lines,
            exactly: _,
        } = reading.ask;
        LogAsked {
            ask,
            by,
            program,
            before,
            lines,
            since_ms: reading.since,
        }
    });
    let logs = Logs {
        programs: kept.into_iter().map(|(_, program)| program).collect(),
        readers: readers.collect(),
        asks_each_time: is(|runs| runs.in_app.0),
        answers: is(|runs| runs.keeps_logs.0),
        asks: asks.collect(),
    };
    Ok(Some(Open::of(&logs)))
}
