//! The program: every op and query handed to its rule, and the profile protocol's entry, through
//! which a linked network's profile tells its logo and is answered with this one's.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx};

use profile_protocol::Entry;
use protocol::Peer;

use crate::linked;
use crate::rules::{clear, entries, named, set};
use crate::{GroupId, Kind, Op, PROGRAM, Query, Reply, carried, kinds, words};

pub struct Profile;

impl profile_protocol::Profile for Profile {
    fn entry(ctx: &ExecCtx, peer: &Peer, theirs: Entry) -> Result<Entry, Error> {
        linked::told(ctx, peer, theirs)
    }
}

pub(crate) fn owners(ctx: &QueryCtx) -> Result<Option<GroupId>, Error> {
    ownership_role::network_owners_or(ctx, &crate::state::OWNERS)
}

pub(crate) fn taken() -> Vec<(String, Kind)> {
    let taken = kinds().into_iter();
    taken.map(|(name, kind)| (name.to_owned(), kind)).collect()
}

impl Program for Profile {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Profile: profile_trait));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const OWNS: &'static [::program::owns::Owns] =
        &[crate::state::SAY.owned(sentence::in_each!(crate::sentences::language_packs))];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[::program::abi::role::OWNERSHIP, ::program::abi::role::BLOBS],
        halo: None,
    };
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    const CROSSPOND: Option<::program::crosspond::Entry> = Some(protocol::Entry {
        every_link: &[protocol::EveryLink {
            role: linked::PORT,
            told: linked::told_of_links,
        }],
        ..protocol::entry!(Profile: profile_protocol)
    });

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Set { name, value } => set(ctx, name, value),
            Op::Clear { name } => clear(ctx, name),
            Op::Exchange { after } => {
                let unconfirmed = linked::exchange(ctx, after)?;
                ctx.set_return_data(abi::encode(&unconfirmed));
                Ok(())
            }
            Op::Answered {
                link,
                revision,
                delivery,
            } => linked::answered(ctx, link, revision, delivery),
            Op::Carried {
                link,
                revision,
                carried,
            } => linked::carried(ctx, link, revision, carried),
            Op::Linked { link } => linked::linked(ctx, link),
            Op::Say { language, lines } => words::say(ctx, language, lines),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Entries { names } => Reply::Entries(entries(ctx, names)?),
            Query::Names { page } => Reply::Names(named(ctx, &page)?),
            Query::LinkedLogos { links } => Reply::LinkedLogos(linked::logos(ctx, links)?),
            Query::Spoken { languages, own, of } => {
                Reply::Spoken(words::spoken(ctx, &languages, &own, of)?)
            }
            Query::Said { language, of, page } => {
                Reply::Said(words::said(ctx, language, of, &page)?)
            }
            Query::Worded { page } => Reply::Worded(words::worded(ctx, &page)?),
            Query::Languages { of, name } => Reply::Languages(words::languages(ctx, of, name)?),
            Query::Sentences {
                program,
                of,
                language,
                page,
            } => Reply::Sentences(carried::sentences(ctx, program, of, language, &page)?),
            Query::Owners => Reply::Owners(owners(ctx)?),
            Query::Kinds => Reply::Kinds(taken()),
        })
    }
}
