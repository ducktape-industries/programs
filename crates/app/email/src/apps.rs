//! What a person lets each app mail from an address: words they approved with their own key, and how many
//! letters a day. An app asks for it itself, or somebody does for it through approvals.
use std::collections::BTreeSet;

use ::program::{
    AccountNumber, Ctx, Error, ExecCtx, Origin, ProgramId, QueryCtx, invalid, not_found,
    unauthorized, wrong_state,
};
use abi::open::Open;
use approvals_trait::{Target, ToSign};
use email_trait::{Allowed, Asking, DAY_IS_FULL, NOT_APPROVED};
use ownership_role::{accounts_of, recorded_owner};

use crate::closing::is_closed;
use crate::later::PAGE;
use crate::mailboxes::{by_an_owner, decided_by_the_sender, mailbox_at, now};
use crate::names::has_its_own_readers;
use crate::state::{
    APPROVED, APPS, AppRow, ApprovedRow, NEXT_APPROVAL, PROGRAMS, PUT, PutRow, TOGETHER, Today,
    TogetherRow,
};
use crate::{
    App, Approved, MailboxId, Op, PageRequest, PageResponse, TOGETHER_A_DAY, Together, WORDINGS,
    Wording, address, address_key, ending,
};

/// An address by its mailbox, as an app names the two.
pub(crate) struct Sends {
    pub(crate) address: String,
    pub(crate) mailbox: MailboxId,
}

/// The program that asks by a trait.
pub(crate) fn asking(ctx: &ExecCtx) -> Result<ProgramId, Error> {
    match &ctx.env().origin {
        Origin::Program(program) => Ok(program.clone()),
        Origin::Signed(_) | Origin::Root => Err(unauthorized(
            "only a program has letters of its own sent: a person writes one with Send",
        )),
    }
}

/// An address that is open for itself, which is what a letter goes from.
pub(crate) fn sends_from(ctx: &QueryCtx, written: &str) -> Result<Sends, Error> {
    let none = || not_found(format!("{written:?} is no address that is open here"));
    let address = address(written).ok_or_else(none)?;
    let mailbox = mailbox_at(ctx, &address)?.ok_or_else(none)?;
    if is_closed(ctx, mailbox)? {
        return Err(none());
    }
    has_its_own_readers(ctx, mailbox)?;
    match ending(&address) == Some(address.as_str()) {
        true => Err(invalid(format!(
            "{address} takes the mail of every address that ends so and is none a letter goes from: open one for this"
        ))),
        false => Ok(Sends { address, mailbox }),
    }
}

fn of_app(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    program: &str,
) -> Result<(MailboxId, ProgramId), Error> {
    Ok((mailbox, PROGRAMS.stored(ctx, program)?))
}

fn of_words(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    program: &str,
    name: &str,
) -> Result<(MailboxId, ProgramId, String), Error> {
    let (mailbox, program) = of_app(ctx, mailbox, program)?;
    Ok((mailbox, program, name.to_owned()))
}

/// Whether an app has room for words of this name, beside those that stand and those that wait for an
/// answer: so a yes to what was put to a person is never one too many.
fn has_room_for(ctx: &QueryCtx, from: &Sends, program: &str, name: &str) -> Result<(), Error> {
    let app = of_app(ctx, from.mailbox, program)?;
    let stand = APPROVED.scan(ctx, APPROVED.prefix_of(&app))?.into_iter();
    let wait = PUT.scan(ctx, PUT.prefix_of(&app))?.into_iter();
    let names = stand.map(|((_, _, name), _)| name);
    let names: BTreeSet<String> = names.chain(wait.map(|((_, _, name), _)| name)).collect();
    match names.contains(name) | (names.len() < WORDINGS) {
        true => Ok(()),
        false => Err(wrong_state(format!(
            "{program} has {WORDINGS} words for {} that are approved or wait for an answer, as many as one app takes: stop some first (StopApp)",
            from.address
        ))),
    }
}

/// The words that stand approved for an app under a name.
pub(crate) fn approved(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    program: &str,
    name: &str,
) -> Result<Option<ApprovedRow>, Error> {
    APPROVED.get(ctx, &of_words(ctx, mailbox, program, name)?)
}

pub(crate) fn not_approved(program: &str, name: &str, address: &str) -> Error {
    Error::new(
        NOT_APPROVED,
        format!(
            "nobody lets {program} send words called {name:?} from {address}: a person who decides about the address approves them first (AskToAllow of the trait `email`, or AllowApp through approvals)"
        ),
    )
}

fn today(ctx: &QueryCtx) -> u64 {
    const DAY: u64 = 24 * 60 * 60 * 1000;
    ctx.env().time / DAY
}

fn together_row(ctx: &QueryCtx) -> Result<TogetherRow, Error> {
    Ok(TOGETHER.get(ctx)?.unwrap_or(TogetherRow {
        a_day: TOGETHER_A_DAY,
        sent: Today::default(),
    }))
}

pub(crate) fn together(ctx: &QueryCtx) -> Result<Together, Error> {
    let row = together_row(ctx)?;
    Ok(Together {
        a_day: row.a_day,
        sent_today: row.sent.on(today(ctx)),
    })
}

/// Counts one letter more of an app today, or refuses it.
pub(crate) fn count_one(ctx: &ExecCtx, from: &Sends, program: &str) -> Result<(), Error> {
    let at = of_app(ctx, from.mailbox, program)?;
    let today = today(ctx);
    let (mut app, mut all) = (
        APPS.get(ctx, &at)?
            .ok_or_else(|| not_found(format!("{program} sends nothing from {}", from.address)))?,
        together_row(ctx)?,
    );
    let full = |who: &str, a_day: u32| {
        Error::new(
            DAY_IS_FULL,
            format!(
                "{who} sent {a_day} letters today, as many as may go in a day: the next day (UTC) takes more"
            ),
        )
    };
    if app.sent.on(today) >= app.a_day {
        return Err(full(&format!("{program} from {}", from.address), app.a_day));
    }
    if all.sent.on(today) >= all.a_day {
        return Err(full("the apps of this network together", all.a_day));
    }
    app.sent.one_more(today);
    all.sent.one_more(today);
    APPS.put(ctx, &at, &app);
    TOGETHER.put(ctx, &all);
    Ok(())
}

fn allowable(ctx: &QueryCtx, program: &str, words: &Wording, a_day: u32) -> Result<(), Error> {
    words.check().map_err(invalid)?;
    let together = together_row(ctx)?.a_day;
    let is_within = (1..=together).contains(&a_day);
    if !is_within {
        return Err(invalid(format!(
            "an app sends from 1 to {together} letters a day here, which is what all of them may together (LimitApps)"
        )));
    }
    match identity_role::account_of(ctx, &program.to_owned())? {
        Some(_) => Ok(()),
        None => Err(not_found(format!("no program {program:?} runs here"))),
    }
}

/// The person who signs it themselves, whatever they agreed to ahead: no app sends what no person read.
pub(crate) fn by_a_person(ctx: &ExecCtx, address: &str) -> Result<AccountNumber, Error> {
    let by = ctx.sender_account()?;
    if !messaging_trait::foreign::is_a_person(ctx, by)? {
        return Err(unauthorized(format!(
            "account {by} is no person, and only a person says what an app may mail to people outside. {}",
            ctx.env()
                .ask_to_sign(&format!("a person who decides about {address}"), "this op")
        )));
    }
    identity_role::in_person(ctx)?;
    Ok(by)
}

pub(crate) fn allow(
    ctx: &ExecCtx,
    from: &str,
    program: &str,
    words: Wording,
    a_day: u32,
) -> Result<(), Error> {
    let from = sends_from(ctx, from)?;
    let by = by_a_person(ctx, &from.address)?;
    decided_by_the_sender(ctx, &from.address, from.mailbox)?;
    allowable(ctx, program, &words, a_day)?;
    let (at, app) = (
        of_words(ctx, from.mailbox, program, &words.name)?,
        of_app(ctx, from.mailbox, program)?,
    );
    has_room_for(ctx, &from, program, &words.name)?;
    let before = APPROVED.get(ctx, &at)?;
    let number = match before.filter(|before| before.words == words) {
        Some(before) => before.number,
        None => {
            let next = NEXT_APPROVAL.get(ctx)?.unwrap_or(1);
            NEXT_APPROVAL.put(ctx, &(next + 1));
            next
        }
    };
    let row = ApprovedRow {
        number,
        words,
        by,
        at: now(ctx),
    };
    APPROVED.put(ctx, &at, &row);
    PUT.remove(ctx, &at);
    let sent = APPS.get(ctx, &app)?.map(|app| app.sent);
    let row = AppRow {
        a_day,
        sent: sent.unwrap_or_default(),
    };
    APPS.put(ctx, &app, &row);
    Ok(())
}

pub(crate) fn stop(
    ctx: &ExecCtx,
    from: &str,
    program: &str,
    name: Option<String>,
) -> Result<(), Error> {
    let from = sends_from(ctx, from)?;
    decided_by_the_sender(ctx, &from.address, from.mailbox)?;
    let app = of_app(ctx, from.mailbox, program)?;
    let is_meant = |(_, _, called): &(MailboxId, ProgramId, String)| {
        name.as_ref().is_none_or(|name| name == called)
    };
    let approved = APPROVED.scan(ctx, APPROVED.prefix_of(&app))?;
    let (ends, stays): (Vec<_>, Vec<_>) = approved.into_iter().partition(|(at, _)| is_meant(at));
    let put = PUT.scan(ctx, PUT.prefix_of(&app))?;
    let put: Vec<_> = put.into_iter().filter(|(at, _)| is_meant(at)).collect();
    if ends.is_empty() & put.is_empty() {
        return Err(not_found(format!(
            "{program} may send no such letter from {} (Apps lists what each may)",
            from.address
        )));
    }
    ends.iter().for_each(|(at, _)| APPROVED.remove(ctx, at));
    put.iter().for_each(|(at, _)| PUT.remove(ctx, at));
    if stays.is_empty() {
        APPS.remove(ctx, &app);
    }
    Ok(())
}

pub(crate) fn limit(ctx: &ExecCtx, a_day: u32) -> Result<(), Error> {
    by_an_owner(ctx)?;
    let row = TogetherRow {
        a_day,
        ..together_row(ctx)?
    };
    TOGETHER.put(ctx, &row);
    Ok(())
}

/// The people any one of whom may approve what an app sends from an address.
fn who_decide(ctx: &QueryCtx, address: &str) -> Result<Vec<AccountNumber>, Error> {
    let owner = recorded_owner(ctx, address_key(address))?;
    let owner = owner.ok_or_else(|| {
        wrong_state(format!(
            "ownership has not been told of {address} yet, so nobody decides about it"
        ))
    })?;
    let mut people = Vec::new();
    for account in accounts_of(ctx, &owner)? {
        if messaging_trait::foreign::is_a_person(ctx, account)? {
            people.push(account);
        }
    }
    match people.is_empty() {
        true => Err(wrong_state(format!(
            "no person decides about {address}, so nobody can approve what an app sends from it: hand it to one (## Say who decides about an address)"
        ))),
        false => Ok(people),
    }
}

/// Has an app's words put before whoever decides about the address: the number of the request, or none
/// where the same is approved already. What was put to them once is not put again.
pub(crate) async fn ask(ctx: Ctx, asking: Asking) -> Result<Option<u64>, Error> {
    let program = self::asking(&ctx)?;
    let Asking {
        from,
        words,
        a_day,
        why,
    } = asking;
    let from = sends_from(&ctx, &from)?;
    allowable(&ctx, &program, &words, a_day)?;
    let at = of_words(&ctx, from.mailbox, &program, &words.name)?;
    let app = APPS.get(&ctx, &of_app(&ctx, from.mailbox, &program)?)?;
    let stands = APPROVED.get(&ctx, &at)?.map(|row| row.words);
    let is_approved = (stands.as_ref() == Some(&words)) & app.is_some_and(|app| app.a_day == a_day);
    if is_approved {
        return Ok(None);
    }
    let put = PUT.get(&ctx, &at)?;
    if let Some(put) = put.filter(|put| (put.words == words) & (put.a_day == a_day)) {
        return Ok(Some(put.request));
    }
    has_room_for(&ctx, &from, &program, &words.name)?;
    let env = ctx.env();
    let chain = messaging_trait::this_chain(&ctx);
    let its_page = chain.and_then(|chain| ducklink::mint(&chain.authority(), &program, &[]));
    let op = Op::AllowApp {
        address: from.address.clone(),
        program: program.clone(),
        words: words.clone(),
        a_day,
    };
    let to_sign = ToSign {
        target: Target::Op {
            program: env.program.clone(),
            op: abi::encode(&op),
        },
        why,
        signers: who_decide(&ctx, &from.address)?,
        from: its_page.ok_or_else(|| {
            wrong_state(format!(
                "nothing here says what links to this network begin with, so no request can lead to {program}: whoever decides about {} sends AllowApp themselves",
                from.address
            ))
        })?,
    };
    let request = approvals_trait::ask_to_sign(&ctx, to_sign).await?.get();
    let row = PutRow {
        words,
        a_day,
        request,
    };
    PUT.put(&ctx, &at, &row);
    Ok(Some(request))
}

pub(crate) fn allowed(
    ctx: &QueryCtx,
    program: &str,
    from: &str,
    name: &str,
) -> Result<Option<Allowed>, Error> {
    let Ok(from) = sends_from(ctx, from) else {
        return Ok(None);
    };
    let app = APPS.get(ctx, &of_app(ctx, from.mailbox, program)?)?;
    let approved = approved(ctx, from.mailbox, program, name)?;
    let Some((app, approved)) = app.zip(approved) else {
        return Ok(None);
    };
    let together = together(ctx)?;
    let left = app.a_day.saturating_sub(app.sent.on(today(ctx)));
    Ok(Some(Allowed {
        words: approved.words,
        a_day: app.a_day,
        left_today: left.min(together.a_day.saturating_sub(together.sent_today)),
    }))
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    page: &PageRequest,
) -> Result<PageResponse<Open<App>>, Error> {
    let apps = APPS.range_of(ctx, &mailbox, page)?;
    apps.try_map(|(at, row)| {
        let words = APPROVED.scan(ctx, APPROVED.prefix_of(&at))?.into_iter();
        let words = words.map(|(_, row)| {
            Open::from(Approved {
                words: row.words,
                by: row.by,
                at: row.at,
            })
        });
        Ok(Open::from(App {
            program: PROGRAMS.now(ctx, &at.1)?,
            a_day: row.a_day,
            sent_today: row.sent.on(today(ctx)),
            words: words.collect(),
        }))
    })
}

/// Clears a page of what apps might send from an address that closed: whether there is more.
pub(crate) fn clear(ctx: &ExecCtx, mailbox: MailboxId) -> Result<bool, Error> {
    let approved = APPROVED.scan(ctx, APPROVED.prefix_of(&mailbox).limit(PAGE))?;
    approved.iter().for_each(|(at, _)| APPROVED.remove(ctx, at));
    let put = PUT.scan(ctx, PUT.prefix_of(&mailbox).limit(PAGE))?;
    put.iter().for_each(|(at, _)| PUT.remove(ctx, at));
    let apps = APPS.scan(ctx, APPS.prefix_of(&mailbox).limit(PAGE))?;
    apps.iter().for_each(|(at, _)| APPS.remove(ctx, at));
    let longest = approved.len().max(put.len()).max(apps.len());
    Ok(longest == PAGE as usize)
}
