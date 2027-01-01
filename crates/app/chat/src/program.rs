//! The program: the signer resolved to its principal, then every op and every query, each handed
//! to its function in `ops.rs`, `queries.rs`, `linked.rs`, `sealing.rs` or `discussed.rs`.
use ::program::requires::Requires;
use std::collections::BTreeMap;

use ::program::crosspond::Entry;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, invalid};

use crate::delivery::Sent;
use crate::newcomers::NEWCOMERS_ROOM;
use crate::ops::{
    create_channel, open_dm, open_foreign_dm, remove_meta, rename, set_archived, set_membership,
    set_meta,
};
use crate::queries::{channel, channels, names};
use crate::reader::Reader;
use crate::state::MEMBERS;
use crate::{KeyEvent, Op, Query, Reply};

const RECORDED_AS_MADE: &str = "this recorded the owners of rooms from before ownership kept any, and nothing is sent in its place: a room has its owner on record as it is made";

const TOLD_BY_ITS_TRAIT: &str = "conversations told chat of a write by this, and nothing is sent in its place: whoever keeps a room's conversation tells chat by the trait `written`";

pub struct Chat;

impl Program for Chat {
    const NAME: &'static str = crate::PROGRAM;
    // Its tool files name what an older harness leaves a file out for (`unanswered_at`).
    const LANDS_AFTER: &'static [&'static str] = &["ducktape-industries/harness"];
    const FILLS: &'static [&'static str] = &[crate::ROLE];
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(
        ::program::implements!(Chat: confirming_trait, rooms_trait, deeds_trait, subscriber_trait, resource_trait, written_trait),
    );
    const ASKS: ::program::implements::Traits = ::program::asks!(messaging: 2);
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const OWNS: &'static [::program::owns::Owns] =
        &[crate::state::CHANNELS.owned(sentence::in_each!(crate::sentences::chat_channels))];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            ::program::abi::role::OWNERSHIP,
            hierarchy_trait::NAME,
            messaging_trait::NAME,
        ],
        halo: None,
    };
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const TOOL_FILES: ::program::tools::ToolFiles = &crate::tool_answer::FILES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);
    const CROSSPOND: Option<Entry> = Some(protocol::entry!(Chat: messaging_protocol));

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        crate::sealing::register(ctx)?;
        moves::land(ctx, crate::upgrade::ASKS, &Op::CarryOn, |ctx| {
            crate::networks::hear_of_networks(ctx)?;
            hierarchy_trait::told_all(ctx);
            moves::founded(ctx, crate::upgrade::MOVES);
            Ok(())
        })
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        crate::upgrade::upgraded(ctx)
    }

    #[allow(deprecated)]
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
            Op::AdoptOwners { .. } => Err(invalid(RECORDED_AS_MADE)),
            Op::SetPostPolicy {
                channel_id,
                post_policy,
            } => crate::ops::set_post_policy(ctx, &channel_id, post_policy),
            Op::Link { channel_id, peer } => crate::linked::link(ctx, &sender, &channel_id, peer),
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
            Op::CreateForeignDm { counterpart, name } => {
                open_foreign_dm(ctx, &sender, counterpart, name)
            }
            Op::Told(_) | Op::Written(_) => Err(invalid(TOLD_BY_ITS_TRAIT)),
            Op::Handed { .. } => Ok(()),
            Op::DeleteMessage { channel_id, seq } => crate::ops::moderate(ctx, &channel_id, seq),
            Op::OpenPond { link } => crate::linked::open_pond(ctx, link),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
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
            Op::LetDirect { network, may } => crate::networks::let_direct(ctx, network, may),
            Op::Announced(activity) => {
                subscriber_trait::handed(ctx)?;
                crate::hearing::heard(ctx, &activity)
            }
            Op::Hear {
                channel_id,
                address,
                on,
            } => crate::hearing::hear(ctx, &channel_id, &address, on),
            Op::Transferred { event } => {
                let KeyEvent::Transferred { key } = event;
                crate::whose::changed_hands(ctx, &key)
            }
            Op::News(told) => crate::sealing::tell(ctx, told),
            Op::NewsDelivered {
                channel_id,
                undone,
                delivery,
            } => {
                let news = Sent::News(Some(undone));
                crate::delivery::delivered(ctx, channel_id, news, delivery)
            }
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

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::hearing::NAMES.follow(ctx, from, to)
    }

    fn access(ctx: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        crate::gate::needs(ctx, op)
    }

    fn access_by_trait(
        ctx: &QueryCtx,
        called: &::program::implements::Called,
    ) -> Result<Vec<::program::Need>, Error> {
        crate::by_trait::needs(ctx, called)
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

#[allow(deprecated)]
pub(crate) fn answer(ctx: &QueryCtx, reader: &Reader, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                crate::previews::label(ctx, reader, path)
            })?)
        }
        Query::LinksFound(ask) => {
            Reply::LinksFound(::store::found::answer(ctx, ask, |typed, page| {
                crate::finding::links(ctx, reader, typed, &page)
            })?)
        }
        Query::LinkThings(ask) => Reply::LinkThings(::store::things::answer(ctx, ask, |path| {
            crate::things::thing(ctx, reader, path)
        })?),
        Query::LinksListed(ask) => Reply::LinksListed(::store::things::listing(ask, |page| {
            crate::things::listed(ctx, reader, &page)
        })?),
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
            Reply::RoomNames(crate::finding::named(ctx, false, &starts, &page)?.into())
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
                counts.push(crate::ops::seat_count(ctx, id)?);
            }
            Reply::MemberCounts(counts)
        }
        Query::Discussable { kind, id } => {
            Reply::Discussable(crate::sealing::discussable(ctx, &kind, &id)?)
        }
        Query::MayPost { kind, id, sender } => {
            Reply::MayPost(crate::discussed::may_post(ctx, &kind, &id, &sender)?)
        }
        Query::Link { tail } => {
            let linked = crate::discussed::link(&tail);
            Reply::Link(linked.map(|linked| conversations_contract::Linked {
                kind: crate::discussed::ROOM.to_owned(),
                id: linked.id,
                seq: linked.seq,
            }))
        }
        Query::Held { .. } => Reply::Held(conversations_contract::Held {
            rows: Vec::new(),
            through: Vec::new(),
        }),
        Query::Holds { .. } => Reply::Holds(false),
        Query::Label { kind, id } => Reply::Label(crate::discussed::label(ctx, &kind, &id)?),
        Query::Hearing { kind, id } => Reply::Hearing(crate::discussed::hearing(ctx, &kind, &id)?),
        Query::InRoom { kind, id, accounts } => {
            Reply::InRoom(crate::discussed::in_room(ctx, &kind, &id, accounts))
        }
        Query::Nameable { kind, id, accounts } => {
            Reply::Nameable(crate::discussed::nameable(ctx, &kind, &id, accounts)?)
        }
        Query::NewcomersRoom => Reply::NewcomersRoom(NEWCOMERS_ROOM.get(ctx)?),
        Query::WritesDirectly { network } => {
            Reply::WritesDirectly(crate::networks::writes_directly(ctx, network))
        }
        Query::Hears { channel_id, page } => {
            Reply::Hears(crate::hearing::heard_by(ctx, &channel_id, &page)?)
        }
        Query::HeardIn { address, page } => {
            let rooms = crate::hearing::hearing(ctx, &address, &page)?;
            Reply::RoomNames(crate::finding::as_named(ctx, rooms)?.into())
        }
        Query::SealedOnly { kind, id } => {
            Reply::SealedOnly(crate::sealing::sealed_only(ctx, &kind, &id)?)
        }
        Query::SealsAcross { channel_id } => {
            reader.room(ctx, &channel_id)?;
            Reply::SealsAcross(crate::sealing::seals_across(ctx, &channel_id)?)
        }
        Query::Tool(tool) => crate::tool_answer::answer(ctx, reader, tool)?,
        Query::As { .. } => {
            return Err(invalid(
                "an As inside an As is refused: a proxy names one reader",
            ));
        }
    })
}
