//! The program: the signer resolved to its principal, then every op and every query, each handed
//! to its function in `ops.rs`, `queries.rs`, `linked.rs` or `discussed.rs`.
use ::program::requires::Requires;
use std::collections::BTreeMap;

use ::program::crosspond::Entry;
use ::program::{
    AccountNumber, Error, ExecCtx, MessageId, Need, Outcome, Program, QueryCtx, invalid,
};
use messaging_protocol::Messaging;
use protocol::{Envelope, Protocol};

use crate::delivery::Sent;
use crate::newcomers::NEWCOMERS_ROOM;
use crate::ops::{
    create_channel, open_dm, open_foreign_dm, remove_meta, rename, set_archived, set_membership,
    set_meta,
};
use crate::queries::{channel, channels, names};
use crate::reader::Reader;
use crate::state::{MEMBERS, SEAT_COUNTS};
use crate::{Op, Query, Reply};

pub struct Chat;

fn recorded() -> ::program::crosspond::Records {
    vec![protocol::recorded::<Messaging>()]
}

impl Program for Chat {
    const NAME: &'static str = crate::PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[conversations_contract::PROGRAM],
        roles: &[::program::abi::role::OWNERSHIP, hierarchy_contract::ROLE],
        halo: None,
    };
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);
    const CROSSPOND: Option<Entry> = Some(Entry {
        speaks: &[(
            <Messaging as Protocol>::ROLE,
            <Messaging as Protocol>::VERSIONS,
        )],
        records: recorded,
        run: delivered,
        needs: judged,
    });

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        crate::discussed::register(ctx)?;
        crate::opened::noted_from_the_start(ctx);
        moves::land(ctx, crate::upgrade::ASKS, &Op::CarryOn, |ctx| {
            crate::workspace::registers_all(ctx);
            moves::founded(ctx, crate::upgrade::MOVES);
            Ok(())
        })
    }

    fn upgraded(ctx: &ExecCtx, from: ::program::BlobId) -> Result<(), Error> {
        moves::upgraded(ctx, crate::upgrade::MOVES, from);
        crate::upgrade::upgraded(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let sender = ctx.sender()?;
        crate::linked::admitted(ctx, &sender, &op)?;
        match op {
            Op::CreateChannel {
                channel_id,
                name,
                post_policy,
            } => {
                let meta = BTreeMap::new();
                create_channel(ctx, &sender, channel_id, name, post_policy, meta)
            }
            Op::CreateDmChannel { counterpart, name } => open_dm(ctx, &sender, counterpart, name),
            Op::RenameChannel { channel_id, name } => rename(ctx, &channel_id, name),
            Op::SetChannelArchived {
                channel_id,
                archived,
            } => set_archived(ctx, &channel_id, archived),
            Op::SetMembership {
                channel_id,
                principal,
                member,
            } => set_membership(ctx, &sender, &channel_id, principal, member),
            Op::CreateChannelWithMeta {
                channel_id,
                name,
                post_policy,
                meta,
            } => create_channel(ctx, &sender, channel_id, name, post_policy, meta),
            Op::SetChannelMeta {
                channel_id,
                key,
                value,
            } => set_meta(ctx, &channel_id, key, value),
            Op::RemoveChannelMeta { channel_id, key } => remove_meta(ctx, &channel_id, &key),
            Op::SetChannelMetaOver {
                channel_id,
                key,
                value,
                over,
            } => crate::ops::set_meta_over(ctx, &channel_id, key, value, over),
            Op::AdoptOwners { kind, after, limit } => {
                crate::adopt::adopt_owners(ctx, &kind, after, limit)
            }
            Op::SetPostPolicy {
                channel_id,
                post_policy,
            } => crate::ops::set_post_policy(ctx, &channel_id, post_policy),
            Op::Link { channel_id, peer } => crate::linked::link(ctx, &sender, &channel_id, peer),
            Op::FromPeer { channel_id, write } => {
                let speaker = crate::linked::Speaker::OneAccount;
                crate::linked::from_peer(ctx, &sender, speaker, channel_id, write, Vec::new())
            }
            Op::Delivered {
                channel_id,
                message_id,
                delivery,
            } => crate::delivery::delivered(ctx, channel_id, Sent::Post(message_id), delivery),
            Op::SeatsDelivered {
                channel_id,
                account,
                after,
                delivery,
            } => {
                let page = Sent::SeatsPage { account, after };
                crate::delivery::delivered(ctx, channel_id, page, delivery)
            }
            Op::WriteDelivered {
                channel_id,
                write,
                delivery,
            } => crate::delivery::delivered(ctx, channel_id, Sent::Write(write), delivery),
            Op::Pond { greeting, link } => crate::linked::pond(ctx, &sender, greeting, link),
            Op::Join { channel_id, joined } => {
                crate::ops::join(ctx, sender.clone(), &channel_id, joined)
            }
            Op::CreateChannelInviting {
                channel_id,
                name,
                post_policy,
                meta,
                invited,
            } => crate::ops::create_channel_inviting(
                ctx,
                &sender,
                channel_id,
                name,
                post_policy,
                meta,
                invited,
            ),
            Op::JoinEveryone { limit } => crate::joined::join_everyone(ctx, limit),
            Op::UnjoinRevoked {
                since,
                until,
                limit,
            } => crate::unjoined::unjoin_revoked(ctx, since, until, limit),
            Op::CreateForeignDm { counterpart, name } => {
                open_foreign_dm(ctx, &sender, counterpart, name)
            }
            Op::Told(told) => crate::discussed::written(ctx, told.into()),
            Op::Written(written) => crate::discussed::written(ctx, written),
            Op::Discuss => crate::discussed::discuss(ctx),
            Op::Handed { through } => crate::held::handed(ctx, through),
            Op::DeleteMessage { channel_id, seq } => crate::ops::moderate(ctx, &channel_id, seq),
            Op::OpenPond { link } => crate::linked::open_pond(ctx, link),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::RegisterExisting { list } => crate::workspace::register_existing(ctx, list),
            Op::NoteOpened { limit } => crate::opened::note_existing(ctx, limit),
            Op::Fetched {
                link,
                request: _,
                blob,
                state,
            } => crate::arriving::fetched(ctx, link, blob, state),
            Op::WithdrawOffers { channel_id, after } => {
                crate::linked::withdraw_offers(ctx, &channel_id, after)
            }
            Op::SetNewcomersRoom { channel_id } => crate::newcomers::set(ctx, channel_id),
            Op::Announced(activity) => crate::newcomers::announced(ctx, activity),
        }
    }

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<Op, Query>()
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        crate::arriving::replied(ctx, id, outcome)
    }

    fn access(ctx: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        crate::gate::needs(ctx, op)
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<::program::Resource, Error> {
        crate::gate::resource(ctx, key)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::As { reader, query } => {
                let asked = abi::decode::<Query>(&query)
                    .map_err(|_| invalid("As carries the borsh bytes of one chat query"))?;
                answer(ctx, &Reader::naming(ctx, reader)?, asked)
            }
            query => answer(ctx, &Reader::of(ctx), query),
        }
    }
}

fn delivered(ctx: &ExecCtx, from: AccountNumber, bytes: &[u8]) -> Result<(), Error> {
    match spoken(bytes) {
        Some((via, envelope)) => protocol::take::<Chat, Messaging>(ctx, from, via, envelope),
        None => Chat::execute(ctx, decoded(bytes)?),
    }
}

fn judged(ctx: &QueryCtx, from: AccountNumber, bytes: &[u8]) -> Result<Vec<Need>, Error> {
    match spoken(bytes) {
        Some((via, envelope)) => protocol::judge::<Chat, Messaging>(ctx, from, via, envelope),
        None => crate::gate::needs(ctx, &decoded(bytes)?),
    }
}

fn spoken(bytes: &[u8]) -> Option<(Option<String>, Envelope)> {
    (protocol::opened(bytes).ok()).filter(|(_, envelope)| protocol::speaks::<Messaging>(envelope))
}

fn decoded(bytes: &[u8]) -> Result<Op, Error> {
    abi::decode(bytes).map_err(::program::kernel::error_from)
}

fn answer(ctx: &QueryCtx, reader: &Reader, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                crate::previews::label(ctx, reader, path)
            })?)
        }
        Query::LinkPreview { path, lines } => {
            Reply::LinkPreview(crate::previews::preview(ctx, reader, &path, lines)?)
        }
        Query::Channels { page } => Reply::Channels(channels(ctx, &page)?),
        Query::Rooms {
            reader,
            page,
            heads,
        } => Reply::Rooms(crate::opened::rooms(ctx, reader.as_ref(), &page, heads)?),
        Query::RoomsOf { reader, ids } => {
            Reply::RoomsOf(crate::opened::rooms_of(ctx, reader.as_ref(), ids)?)
        }
        Query::Channel { channel_id } => Reply::Channel(channel(ctx, &channel_id)?),
        Query::Members { channel_id, page } => {
            reader.room(ctx, &channel_id)?;
            let members = MEMBERS.range_of(ctx, &channel_id, &page)?;
            Reply::Members(members.map(|(_, member)| member))
        }
        Query::Member {
            channel_id,
            principal,
        } => {
            reader.room(ctx, &channel_id)?;
            Reply::Member(MEMBERS.get(ctx, &(channel_id, principal))?)
        }
        Query::Accounts { page } => Reply::Accounts(crate::origin::accounts(ctx, page)?),
        Query::Names { ids } => Reply::Names(names(ctx, &ids)?),
        Query::Seated {
            principal,
            channel_ids,
        } => Reply::Seated(
            channel_ids
                .into_iter()
                .filter(|id| MEMBERS.has(ctx, &(id.clone(), principal.clone())))
                .collect(),
        ),
        Query::Peer { channel_id } => Reply::Peer(crate::linked::peer(ctx, &channel_id)?),
        Query::Deliveries {
            channel_id,
            message_ids,
        } => {
            reader.room(ctx, &channel_id)?;
            Reply::Deliveries(crate::delivery::deliveries(ctx, &channel_id, message_ids)?)
        }
        Query::DeliveredOver {
            channel_id,
            message_ids,
        } => {
            reader.room(ctx, &channel_id)?;
            let over = crate::delivery::delivered_over(ctx, &channel_id, message_ids)?;
            Reply::DeliveredOver(over)
        }
        Query::Untaken { channel_id, page } => {
            reader.room(ctx, &channel_id)?;
            Reply::Untaken(crate::delivery::untaken(ctx, &channel_id, &page)?)
        }
        Query::RoomsNamed { starts, page } => {
            Reply::RoomNames(crate::finding::named(ctx, &starts, &page)?.into())
        }
        Query::Directs { reader, page } => {
            let directs = crate::shown::directs(ctx, &reader, &page)?;
            Reply::RoomNames(crate::finding::as_named(ctx, directs)?.into())
        }
        Query::RoomsUnder { starts, page } => {
            Reply::RoomNames(crate::finding::under(ctx, &starts, &page)?.into())
        }
        Query::MemberCounts { channel_ids } => {
            let mut counts = Vec::new();
            for id in &channel_ids {
                counts.push(SEAT_COUNTS.get(ctx, id)?.unwrap_or(0));
            }
            Reply::MemberCounts(counts)
        }
        Query::Discussable { kind, id } => {
            Reply::Discussable(crate::discussed::discussable(ctx, &kind, &id)?)
        }
        Query::MayPost { kind, id, sender } => {
            Reply::MayPost(crate::discussed::may_post(ctx, &kind, &id, &sender)?)
        }
        Query::Link { tail } => Reply::Link(crate::discussed::link(&tail)),
        Query::Held { limit } => Reply::Held(crate::held::held(ctx, limit)?),
        Query::Holds { message_id } => Reply::Holds(crate::held::holds(ctx, &message_id)?),
        Query::Label { kind, id } => Reply::Label(crate::discussed::label(ctx, &kind, &id)?),
        Query::Hearing { kind, id } => Reply::Hearing(crate::discussed::hearing(ctx, &kind, &id)?),
        Query::InRoom { kind, id, accounts } => {
            Reply::InRoom(crate::discussed::in_room(ctx, &kind, &id, accounts))
        }
        Query::Nameable { kind, id, accounts } => {
            Reply::Nameable(crate::discussed::nameable(ctx, &kind, &id, accounts)?)
        }
        Query::NewcomersRoom => Reply::NewcomersRoom(NEWCOMERS_ROOM.get(ctx)?),
        Query::As { .. } => {
            return Err(invalid(
                "an As inside an As is refused: a proxy names one reader",
            ));
        }
    })
}
