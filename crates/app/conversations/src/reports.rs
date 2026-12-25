//! Reports of a message, or of any other resource, to whoever operates the network (identity's
//! `Operators`): each kept with the words it is about as they stood, told to every operator, and
//! settled by one of them, which withdraws the notice.
use ::program::{Error, ExecCtx, QueryCtx, Reply as Wanted, not_found, unauthorized};
use identity_contract::Moderation as _;
use notifications_contract::{Actor, Noted, Object, Reason, Report, Strength};
use store::{PageRequest, PageResponse};

use crate::attributed::REPORT;
use crate::reader::Reader;
use crate::state::{NEW_REPORTS, REPORTS, message, newest_first};
use crate::{AccountNumber, Address, Label, MsgRow, ReportRow, Resource, Settled};

fn said(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

pub(crate) fn report(
    ctx: &ExecCtx,
    resource: Resource,
    seq: Option<u64>,
    note: Option<String>,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    resource.check()?;
    let about = match seq {
        Some(seq) => Some(readable(ctx, by, &resource, seq)?),
        None => None,
    };
    let text = match &about {
        Some(row) => Some(crate::voices::text(ctx, row)?),
        None => None,
    };
    let newest = REPORTS.range(ctx, &PageRequest::first(1))?.items;
    let number = newest.first().map_or(0, |(_, report)| report.number) + 1;
    let row = ReportRow {
        number,
        resource,
        seq,
        author: about.as_ref().map(|row| row.author.clone()),
        text: said(text),
        note: said(note),
        by,
        time: ctx.env().time,
        settled: None,
    };
    REPORTS.put(ctx, &newest_first(number), &row);
    NEW_REPORTS.put(ctx, &(NEW_REPORTS.get(ctx)?.unwrap_or(0) + 1));
    tell(ctx, by, &row)
}

fn readable(
    ctx: &QueryCtx,
    by: AccountNumber,
    resource: &Resource,
    seq: u64,
) -> Result<MsgRow, Error> {
    let root_key = resource.key();
    let access = crate::opened::access(ctx, &root_key)?;
    match access.is_none_or(|access| access.readers.admit(by)) {
        true => message(ctx, &root_key, seq),
        false => Err(unauthorized(format!(
            "{root_key} is kept to its readers: one of them reports what is said there"
        ))),
    }
}

pub(crate) fn settle(ctx: &ExecCtx, number: u64) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    if !ctx.operates_the_network(by)? {
        return Err(unauthorized(format!(
            "an account that operates the network settles what is reported to it, and identity's Operators lists them: each has the reports, and what settles one, on the screen duck://<network>/@ducktape-industries/conversations/reports. {}",
            ctx.env().ask_to_sign("one of them", "this op")
        )));
    }
    let mut row = REPORTS
        .get(ctx, &newest_first(number))?
        .ok_or_else(|| not_found(format!("there is no report {number}")))?;
    if row.settled.is_some() {
        return Ok(());
    }
    let time = ctx.env().time;
    row.settled = Some(Settled { by, time });
    REPORTS.put(ctx, &newest_first(number), &row);
    let new = NEW_REPORTS.get(ctx)?.unwrap_or(0);
    NEW_REPORTS.put(ctx, &new.saturating_sub(1));
    tell(ctx, by, &row)
}

fn tell(ctx: &ExecCtx, actor: AccountNumber, row: &ReportRow) -> Result<(), Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let (revision, told) = match row.settled {
        Some(_) => (2, Vec::new()),
        None => (1, operators(ctx)?),
    };
    let relations = told.into_iter().map(|recipient| Noted {
        recipient,
        reason: Reason::Report,
        detail: Vec::new(),
        strength: Some(Strength::Alert),
    });
    let report = Report {
        object: Object::new(REPORT, row.number.to_string())?,
        revision,
        actor: Actor::Account(actor),
        relations: relations.collect(),
        transfers: Vec::new(),
    };
    let op = crate::attributed::worded_here(report)?;
    ctx.emit(&seat, &op, Wanted::Wanted);
    Ok(())
}

fn operators(ctx: &QueryCtx) -> Result<Vec<AccountNumber>, Error> {
    use identity_contract::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut operators = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let asked = Query::Operators { page };
        let found = match ctx.query::<Query, Reply>(&identity, &asked)? {
            Reply::Operators(found) => found,
            other => return Err(::program::unexpected_reply(&identity, "Operators", &other)),
        };
        operators.extend(found.items);
        let Some(next) = found.next else {
            return Ok(operators);
        };
        after = Some(next);
    }
}

pub(crate) fn reports(
    ctx: &QueryCtx,
    reader: &Reader,
    page: &PageRequest,
) -> Result<PageResponse<ReportRow>, Error> {
    read_by_an_operator(ctx, reader)?;
    Ok(REPORTS.range(ctx, page)?.map(|(_, report)| report))
}

pub(crate) fn new_reports(ctx: &QueryCtx, reader: &Reader) -> Result<u64, Error> {
    read_by_an_operator(ctx, reader)?;
    Ok(NEW_REPORTS.get(ctx)?.unwrap_or(0))
}

fn read_by_an_operator(ctx: &QueryCtx, reader: &Reader) -> Result<(), Error> {
    match reader.operates(ctx)? {
        true => Ok(()),
        false => Err(unauthorized(
            "reports answer an account that operates the network, and identity's Operators lists them: they read and settle them on the screen duck://<network>/@ducktape-industries/conversations/reports, so give one of them that link",
        )),
    }
}

pub(crate) fn numbered(ctx: &QueryCtx, id: &str) -> Result<Option<ReportRow>, Error> {
    match id.parse::<u64>() {
        Ok(number) => Ok(REPORTS.get(ctx, &newest_first(number))?),
        Err(_) => Ok(None),
    }
}

pub(crate) fn label(ctx: &QueryCtx, id: &str) -> Result<Option<Label>, Error> {
    let Some(ReportRow { number, .. }) = numbered(ctx, id)? else {
        return Ok(None);
    };
    let at = Address::of(Resource::new(&ctx.env().program, REPORT, id));
    Ok(Some(Label {
        title: format!("Report {number}"),
        path: crate::link::path(&at, None),
    }))
}
