//! The program: init opens the door's lane, an upgrade begins its walks over older rows, sends the letters
//! it cut off on their way again and books what later runs owe, then one match over every op and every
//! query.
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx};
use abi::open::Open;
use abi::role::halo::Capability;
use halo_role::Class;

use crate::state::PROGRAMS;
use crate::upgrade::{ASKS, MOVES};
use crate::{BODY, LANE, Op, PROGRAM, Query, Reply};
use crate::{
    apps, asked, closing, discussed, keys, later, letters, mailboxes, mails, names, notices,
};

pub struct Email;

fn open_lanes(ctx: &ExecCtx) -> Result<(), Error> {
    halo_role::open_lane(ctx, LANE, Class::Client)
}

impl Program for Email {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Email: ahead_trait, confirming_trait, email_trait, notifier_trait, resource_trait
    ));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const OWNS: &'static [::program::owns::Owns] =
        &[email_contract::ADDRESSES.owned(sentence::in_each!(crate::sentences::email_addresses))];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            egress_trait::NAME,
            ::program::abi::role::SCHEDULER,
            encryption_role::ROLE,
            messaging_trait::NAME,
            notifications_trait::NAME,
            approvals_trait::NAME,
        ],
        halo: Some(Halo {
            grants: &[Capability::Lane, Capability::Submit],
            targets: &["blobs"],
            optional: &[Capability::Upload],
        }),
    };
    // It kept the keys of its mailboxes itself, and encryption keeps none without mls.
    const SPLIT_OFF: &'static [&'static str] =
        &["ducktape-industries/encryption", "ducktape-industries/mls"];
    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Email",
        says: "Receives mail for this workspace's addresses and passes on what they send.",
        works_for: WorksFor::Unasked,
    });
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] = &moves::names::<{ MOVES.len() }>(MOVES);

    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, MOVES);
        ctx.blob_unread(BODY);
        open_lanes(ctx)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, MOVES, upgrade.from)?;
        moves::land(ctx, ASKS, &Op::CarryOn, |ctx| {
            moves::carry_on(ctx, MOVES, &Op::CarryOn)
        })?;
        ctx.blob_unread(BODY);
        letters::cut_off(ctx)?;
        asked::cut_off(ctx)?;
        later::go_on(ctx)?;
        open_lanes(ctx)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        PROGRAMS.follow(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Carriers { page } => Reply::Carriers(mailboxes::carriers(ctx, &page)?),
            Query::Mailboxes { reader, page } => {
                Reply::Mailboxes(mailboxes::listed(ctx, reader, &page)?)
            }
            Query::Mailbox { mailbox } => Reply::Mailbox(mailboxes::shown(ctx, mailbox)?),
            Query::AtAddress { address } => Reply::Mailbox(mailboxes::at(ctx, &address)?),
            Query::Threads {
                mailbox,
                archived,
                reader,
                page,
            } => Reply::Threads(mails::threads(ctx, mailbox, archived, reader, &page)?),
            Query::Thread { thread, reader } => Reply::Thread(mails::shown(ctx, thread, reader)?),
            Query::Mails { thread, page } => Reply::Mails(mails::of_thread(ctx, thread, &page)?),
            Query::Mail { mail } => Reply::Mail(mails::mail(ctx, mail)?.map(Into::into)),
            Query::Wanted { signed } => Reply::Wanted(mails::wanted(ctx, &signed)?),
            Query::Discussable { kind, id } => {
                Reply::Discussable(discussed::access(ctx, &kind, &id)?.map(Into::into))
            }
            Query::MayPost { kind, id, sender } => {
                Reply::MayPost(!discussed::admits(ctx, &kind, &id, vec![sender])?.is_empty())
            }
            Query::Members { kind, id, accounts } => {
                Reply::Members(discussed::members(ctx, &kind, &id, accounts)?)
            }
            Query::Label { kind, id } => Reply::Label(discussed::label(ctx, &kind, &id)?),
            Query::Words { change } => {
                notifier_trait::for_the_seat(ctx)?;
                Reply::Words(notices::words(ctx, &change.0)?)
            }
            Query::Names { mailbox, page } => Reply::Names(names::listed(ctx, mailbox, &page)?),
            Query::Drawn { change } => {
                notifier_trait::for_the_seat(ctx)?;
                Reply::Drawn(notices::drawn(ctx, &change.0)?.map(Open::from))
            }
            Query::AllThreads {
                archived,
                reader,
                page,
            } => Reply::Threads(mails::threads_of_all(ctx, archived, reader, &page)?),
            Query::Unread { reader, mailboxes } => {
                Reply::Unread(notices::unread(ctx, reader, &mailboxes)?)
            }
            Query::Takes { address } => Reply::Mailbox(mailboxes::takes(ctx, &address)?),
            Query::KeptAs { mailbox, id } => Reply::KeptAs(mails::kept_under(ctx, mailbox, id)?),
            Query::Apps { mailbox, page } => Reply::Apps(apps::listed(ctx, mailbox, &page)?),
            Query::Together => Reply::Together(apps::together(ctx)?.into()),
            Query::WrittenFor { mail } => {
                Reply::WrittenFor(asked::written_for(ctx, mail)?.map(Open::from))
            }
            Query::ToWrite { mailbox, id } => {
                Reply::ToWrite(asked::to_write(ctx, (mailbox, id))?.map(Open::from))
            }
        })
    }
}

impl Awaiting for Email {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_role::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Connect { carrier } => mailboxes::connect(&ctx, carrier),
            Op::Open { address, readers } => mailboxes::open(&ctx, &address, readers),
            Op::SetReaders { mailbox, readers } => mailboxes::set_readers(&ctx, mailbox, readers),
            Op::SetKey { .. } => Err(keys::set_key()),
            Op::Said { signed } => mails::said(&ctx, &signed),
            Op::Send {
                mailbox,
                thread,
                sealed,
                to_carrier,
            } => letters::send(&ctx, mailbox, thread, sealed, to_carrier),
            Op::SendAgain { mail, to_carrier } => letters::send_again(&ctx, mail, to_carrier),
            Op::Archive { thread, archived } => mails::archive(&ctx, thread, archived),
            Op::Delete { thread } => mails::delete(&ctx, thread),
            Op::Seen { thread, mail } => mails::seen(&ctx, thread, mail),
            Op::Wake { mail, attempt } => letters::wake(ctx, mail, attempt).await,
            Op::OpenLanes => open_lanes(&ctx),
            Op::CarryOn => moves::after_landing(&ctx, ASKS, &Op::CarryOn, |ctx| {
                moves::carry_on(ctx, MOVES, &Op::CarryOn)?;
                later::carry_on(ctx)
            }),
            Op::Close { mailbox } => closing::close(&ctx, mailbox),
            Op::AllowApp {
                address,
                program,
                words,
                a_day,
            } => apps::allow(&ctx, &address, &program, words, a_day),
            Op::StopApp {
                address,
                program,
                words,
            } => apps::stop(&ctx, &address, &program, words),
            Op::LimitApps { a_day } => apps::limit(&ctx, a_day),
            Op::WakeAsked { mailbox, id } => asked::wake(ctx, (mailbox, id)).await,
        }
    }
}
