//! The program: the signer resolved to its principal, then every op and
//! every query, each handed to its function in `ops.rs` or `queries.rs`.

use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, invalid};

use crate::listen::{
    choose_for_many, chosen, chosen_by, followed, listen, listened, notices_cut, set_notices,
    watch, watched,
};
use crate::ops::{
    create_channel, delete, edit, open_dm, open_foreign_dm, post, react, remove_meta, rename,
    set_archived, set_membership, set_meta,
};
use crate::queries::{
    around, attention, by_id, channel, channels, names, quotes, reactors, roots, seen_by, tagged,
    text_search, thread,
};
use crate::reader::Reader;
use crate::state::{MEMBERS, SEAT_COUNTS};
use crate::{Op, Query, Reply};

pub struct Chat;

impl Program for Chat {
    const NAME: &'static str = crate::PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const FLUSHES: &'static [&'static str] = &[
        "Post",
        "PostMessage",
        "PostAlsoInChannel",
        "EditMessage",
        "DeleteMessage",
        "AddReaction",
        "RemoveReaction",
        "Listen",
        "SetNotices",
    ];

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let sender = ctx.sender()?;
        crate::linked::admitted(ctx, &sender, &op)?;
        crate::sealed::admitted(ctx, &op)?;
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
            Op::PostMessage {
                channel_id,
                message_id,
                blocks,
                thread,
            } => post(ctx, &sender, channel_id, message_id, blocks, thread),
            Op::EditMessage {
                channel_id,
                seq,
                blocks,
                base_rev,
            } => edit(ctx, &sender, &channel_id, seq, blocks, base_rev),
            Op::DeleteMessage { channel_id, seq } => delete(ctx, &sender, &channel_id, seq),
            Op::AddReaction {
                channel_id,
                seq,
                emoji,
            } => {
                let emoji = crate::custom_emoji::reaction(ctx, &emoji)?;
                react(ctx, &sender, &channel_id, seq, &emoji, true)
            }
            Op::RemoveReaction {
                channel_id,
                seq,
                emoji,
            } => {
                let emoji = crate::custom_emoji::taken(ctx, &sender, &channel_id, seq, emoji)?;
                react(ctx, &sender, &channel_id, seq, &emoji, false)
            }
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
            Op::Listen {
                channel_id,
                listening,
            } => listen(ctx, ctx.sender_account()?, &channel_id, listening),
            Op::SetNotices {
                channel_id,
                notices,
            } => set_notices(ctx, ctx.sender_account()?, &channel_id, notices),
            Op::AdoptOwners { kind, after, limit } => {
                crate::adopt::adopt_owners(ctx, &kind, after, limit)
            }
            Op::Watch {
                channel_id,
                watching,
            } => watch(ctx, &channel_id, watching),
            Op::Post {
                channel_id,
                message_id,
                text,
                thread,
            } => {
                let blocks = crate::parse_message(&text);
                post(ctx, &sender, channel_id, message_id, blocks, thread)
            }
            Op::ChooseForMany {
                accounts,
                channel_id,
                listening,
                notices,
            } => choose_for_many(ctx, &accounts, &channel_id, listening, notices),
            Op::Notify {
                channel_id,
                message_id,
                thread,
                notice,
            } => crate::ops::notify(ctx, &sender, channel_id, message_id, thread, notice),
            Op::Take { channel_id, thread } => {
                crate::leases::take(ctx, &sender, &channel_id, thread)
            }
            Op::Release { channel_id, thread } => {
                crate::leases::release(ctx, &sender, &channel_id, thread)
            }
            Op::WatchPlaces { deliver } => crate::leases::watch_places(ctx, deliver),
            Op::Break { channel_id, thread } => {
                crate::leases::break_place(ctx, &channel_id, thread)
            }
            Op::SetPostPolicy {
                channel_id,
                post_policy,
            } => crate::ops::set_post_policy(ctx, &channel_id, post_policy),
            Op::NotifyWith {
                channel_id,
                message_id,
                thread,
                notice,
                by,
                text,
            } => {
                let blocks = crate::ops::noticed(ctx, notice, text)?;
                crate::ops::notify_with(ctx, &sender, channel_id, message_id, thread, blocks, by)
            }
            Op::Link { channel_id, peer } => crate::linked::link(ctx, &channel_id, peer),
            Op::FromPeer { channel_id, write } => {
                crate::linked::from_peer(ctx, &sender, channel_id, write)
            }
            Op::Delivered {
                channel_id,
                message_id,
                delivery,
            } => crate::linked::delivered(ctx, channel_id, message_id, delivery),
            Op::Pond { greeting, link } => crate::linked::pond(ctx, &sender, greeting, link),
            Op::PublishKeyPackages {
                key_packages,
                last_resort,
            } => crate::sealed::publish_key_packages(
                ctx,
                key_packages,
                last_resort,
                crate::sealed::PEOPLE,
            ),
            Op::SealGroup { channel_id } => crate::sealed::seal_group(ctx, &sender, &channel_id),
            Op::Commit {
                channel_id,
                commit,
                welcome,
            } => crate::sealed::commit(ctx, &sender, &channel_id, commit, welcome),
            Op::Sweep { limit } => crate::sealed::sweep(ctx, limit),
            Op::Rejoin { channel_id } => crate::sealed::rejoin(ctx, &channel_id),
            Op::PostMls {
                channel_id,
                message_id,
                thread,
                message,
            } => crate::sealed::post_mls(
                ctx, &sender, channel_id, message_id, thread, message, false,
            ),
            Op::PostMlsAlsoInChannel {
                channel_id,
                message_id,
                thread,
                message,
            } => {
                let thread = Some(thread);
                crate::sealed::post_mls(ctx, &sender, channel_id, message_id, thread, message, true)
            }
            Op::PostAlsoInChannel {
                channel_id,
                message_id,
                blocks,
                thread,
            } => {
                let thread = Some(thread);
                crate::ops::post_placed(ctx, &sender, channel_id, message_id, blocks, thread, true)
            }
            Op::PrepareLive { channel_id } => crate::live::prepare(ctx, &channel_id),
            Op::IndexText { after, limit } => crate::index::index_text(ctx, after, limit),
            Op::AddEmoji { name, image } => crate::custom_emoji::add(ctx, &sender, name, image),
            Op::RemoveEmoji { name } => crate::custom_emoji::remove(ctx, name),
            Op::Migrate {
                height,
                first,
                last,
            } => crate::leases::migrate(ctx, height, first, last),
            Op::FillPostedIn { after, limit } => crate::order::fill_posted_in(ctx, after, limit),
            Op::FoldReactions { after, limit } => {
                crate::custom_emoji::fold_reactions(ctx, after, limit)
            }
            Op::CountReplies { after, limit } => crate::ops::count_replies(ctx, after, limit),
            Op::FillAnswered { after, limit } => crate::answers::fill_answered(ctx, after, limit),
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
            Op::UnjoinUninvolved {
                since,
                until,
                limit,
            } => crate::unjoined::unjoin_uninvolved(ctx, since, until, limit),
            Op::UnjoinRevoked {
                since,
                until,
                limit,
            } => crate::unjoined::unjoin_revoked(ctx, since, until, limit),
            Op::SetRoomNames { patterns } => crate::room_names::set(ctx, patterns),
            Op::SaveMessage {
                channel_id,
                seq,
                saved,
            } => crate::saved::save(ctx, ctx.sender_account()?, channel_id, seq, saved),
            Op::DismissAsk { channel_id, seq } => {
                crate::open_asks::dismiss(ctx, ctx.sender_account()?, channel_id, seq)
            }
            Op::CloseAsk { channel_id, seq } => {
                crate::open_asks::close_for_everyone_asked(ctx, channel_id, seq)
            }
            Op::CreateForeignDm { counterpart, name } => {
                open_foreign_dm(ctx, &sender, counterpart, name)
            }
        }
    }

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<Op, Query>()
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn access(ctx: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        crate::gate::needs(ctx, op)
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<::program::Resource, Error> {
        crate::gate::resource(ctx, key)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::leases::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::As { reader, query } => {
                let asked = abi::decode::<Query>(&query)
                    .map_err(|_| invalid("As carries the borsh bytes of one chat query"))?;
                answer(ctx, &Reader::naming(ctx, reader), asked)
            }
            query => answer(ctx, &Reader::of(ctx), query),
        }
    }
}

fn answer(ctx: &QueryCtx, reader: &Reader, query: Query) -> Result<Reply, Error> {
    let (reply, viewer) = match query {
        Query::LinkPreviews { paths, page } => (
            Reply::LinkPreviews(crate::previews::read(ctx, reader, paths, &page)?),
            vec![],
        ),
        Query::LinkPreview { path, lines } => (
            Reply::LinkPreview(crate::previews::preview(ctx, reader, &path, lines)?),
            vec![],
        ),
        Query::Channels { page } => (Reply::Channels(channels(ctx, &page)?), vec![]),
        Query::Emojis { page } => (
            Reply::Emojis(crate::custom_emoji::page(ctx, &page)?),
            vec![],
        ),
        Query::Channel { channel_id } => (Reply::Channel(channel(ctx, &channel_id)?), vec![]),
        Query::MessageById { message_id } => {
            let row = by_id(ctx, &message_id)?;
            if let Some(row) = &row {
                reader.room(ctx, &row.channel_id)?;
            }
            (Reply::Message(row), vec![])
        }
        Query::ThreadAttention { channel_id, author } => {
            reader.room(ctx, &channel_id)?;
            let attended = attention(ctx, &channel_id, author)?;
            (Reply::Attention(attended), vec![])
        }
        Query::Roots {
            channel_id,
            viewer,
            page,
        } => {
            reader.room(ctx, &channel_id)?;
            (Reply::Roots(roots(ctx, channel_id, &page)?), viewer)
        }
        Query::MessagesAround {
            channel_id,
            seq,
            viewer,
            page,
        } => {
            reader.room(ctx, &channel_id)?;
            let rows = around(ctx, channel_id, seq, &page)?;
            (Reply::Messages(rows), viewer)
        }
        Query::Thread {
            channel_id,
            root_seq,
            viewer,
            page,
        } => {
            reader.room(ctx, &channel_id)?;
            (thread(ctx, channel_id, root_seq, &page)?, viewer)
        }
        Query::Members { channel_id, page } => {
            reader.room(ctx, &channel_id)?;
            let members = MEMBERS.range_of(ctx, &channel_id, &page)?;
            (Reply::Members(members.map(|(_, member)| member)), vec![])
        }
        Query::TagSearch {
            tag,
            viewer,
            channel_id,
            page,
        } => {
            if let Some(channel_id) = &channel_id {
                reader.room(ctx, channel_id)?;
            }
            let hits = tagged(ctx, reader, &tag, channel_id, &page)?;
            (Reply::TagHits(hits), viewer)
        }
        Query::Accounts { page } => (Reply::Accounts(crate::origin::accounts(ctx, page)?), vec![]),
        Query::Reactors { channel_id, seqs } => {
            reader.room(ctx, &channel_id)?;
            (Reply::Reactors(reactors(ctx, channel_id, &seqs)?), vec![])
        }
        Query::Clients { channel_id, seqs } => {
            reader.room(ctx, &channel_id)?;
            let clients = crate::queries::clients(ctx, &channel_id, &seqs)?;
            (Reply::Clients(clients), vec![])
        }
        Query::InTimeline { channel_id, seqs } => {
            reader.room(ctx, &channel_id)?;
            let shown = crate::queries::in_timeline(ctx, &channel_id, &seqs);
            (Reply::InTimeline(shown), vec![])
        }
        Query::Attached { path, snapshot } => (
            Reply::Attached(crate::attached::held(ctx, path, snapshot)?),
            vec![],
        ),
        Query::Listening { account, page } => {
            (Reply::Listening(listened(ctx, account, &page)?), vec![])
        }
        Query::Notices { account, page } => {
            (Reply::Notices(notices_cut(ctx, account, &page)?), vec![])
        }
        Query::Followed {
            channel_id,
            account,
            roots,
        } => (
            Reply::Followed(followed(ctx, channel_id, account, &roots)?),
            vec![],
        ),
        Query::Watching { account, page } => {
            (Reply::Watching(watched(ctx, account, &page)?), vec![])
        }
        Query::Chosen {
            account,
            channel_id,
        } => (chosen(ctx, account, &channel_id)?, vec![]),
        Query::Names { ids } => (Reply::Names(names(ctx, &ids)?), vec![]),
        Query::PostedIn { account, page } => (
            Reply::PostedIn(crate::order::posted_in(ctx, account, &page)?),
            vec![],
        ),
        Query::ChosenBy {
            channel_id,
            accounts,
        } => (chosen_by(ctx, &channel_id, &accounts)?, vec![]),
        Query::Unread { account, rooms } => (
            Reply::Unread(crate::notice::unread(ctx, account, &rooms)?),
            vec![],
        ),
        Query::TextSearch {
            text,
            viewer,
            channel_id,
            page,
        } => {
            if let Some(channel_id) = &channel_id {
                reader.room(ctx, channel_id)?;
            }
            let hits = text_search(ctx, reader, &text, channel_id, &page)?;
            (Reply::TextHits(hits), viewer)
        }
        Query::Busy {
            channel_id,
            thread,
            for_account,
        } => {
            let me = crate::Principal::Account(for_account);
            let holder = crate::leases::busy(ctx, &channel_id, thread, &me)?;
            (Reply::Busy(holder), vec![])
        }
        Query::Holders {
            channel_id,
            thread,
            page,
        } => {
            let holders = crate::leases::holders(ctx, &channel_id, thread, &page)?;
            (Reply::Holders(holders), vec![])
        }
        Query::Seated {
            principal,
            channel_ids,
        } => {
            let seated = channel_ids
                .into_iter()
                .filter(|id| MEMBERS.has(ctx, &(id.clone(), principal.clone())))
                .collect();
            (Reply::Seated(seated), vec![])
        }
        Query::Repliers { channel_id, roots } => {
            reader.room(ctx, &channel_id)?;
            let replied = crate::queries::repliers(ctx, &channel_id, roots)?;
            (Reply::Repliers(replied), vec![])
        }
        Query::Peer { channel_id } => (Reply::Peer(crate::linked::peer(ctx, &channel_id)?), vec![]),
        Query::Deliveries {
            channel_id,
            message_ids,
        } => {
            reader.room(ctx, &channel_id)?;
            let told = crate::linked::deliveries(ctx, &channel_id, message_ids)?;
            (Reply::Deliveries(told), vec![])
        }
        Query::Sealing { channel_ids } => (
            Reply::Sealing(crate::sealed::sealing(ctx, &channel_ids)?),
            vec![],
        ),
        Query::Wraps {
            channel_id,
            devices,
        } => {
            reader.room(ctx, &channel_id)?;
            let wraps = crate::sealed::wraps(ctx, &channel_id, &devices)?;
            (Reply::Wraps(wraps), vec![])
        }
        Query::Sealed { channel_id, seqs } => {
            reader.room(ctx, &channel_id)?;
            let sealed = crate::sealed::sealed(ctx, &channel_id, &seqs)?;
            (Reply::Sealed(sealed), vec![])
        }
        Query::Group { channel_id } => {
            reader.room(ctx, &channel_id)?;
            (
                Reply::Group(crate::sealed::group(ctx, &channel_id)?),
                vec![],
            )
        }
        Query::Commits {
            channel_id,
            from,
            limit,
        } => {
            reader.room(ctx, &channel_id)?;
            let commits = crate::sealed::commits(ctx, &channel_id, from, limit)?;
            (Reply::Commits(commits), vec![])
        }
        Query::Welcome { channel_id, epoch } => {
            reader.room(ctx, &channel_id)?;
            let welcome = crate::sealed::welcome(ctx, &channel_id, epoch)?;
            (Reply::Welcome(welcome), vec![])
        }
        Query::KeyPackages { devices } => (
            Reply::KeyPackages(crate::sealed::key_packages(
                ctx,
                &devices,
                crate::sealed::PEOPLE,
            )?),
            vec![],
        ),
        Query::MlsSealed {
            channel_id,
            after,
            limit,
        } => {
            reader.room(ctx, &channel_id)?;
            let sealed = crate::sealed::mls_sealed(ctx, &channel_id, after, limit)?;
            (Reply::MlsSealed(sealed), vec![])
        }
        Query::Swept => {
            let (swept, head) = crate::sealed::swept_to(ctx)?;
            (Reply::Swept { swept, head }, vec![])
        }
        Query::Quotes { sources, page } => {
            (Reply::Quoted(quotes(ctx, reader, sources, &page)?), vec![])
        }
        Query::ReadCounts { account, rooms } => {
            let mut readable = Vec::new();
            for (room, position) in rooms {
                if reader.may_read(ctx, &room)? {
                    readable.push((room, position));
                }
            }
            (
                Reply::ReadCounts(crate::read::counts(ctx, account, &readable)?),
                vec![],
            )
        }
        Query::Unreads {
            account,
            rooms,
            rows,
            page,
        } => {
            let mut readable = Vec::new();
            for (room, position) in rooms {
                if reader.may_read(ctx, &room)? {
                    readable.push((room, position));
                }
            }
            let places = crate::read::places(ctx, account, &readable, rows, &page, false)?;
            (Reply::Unreads(places), vec![])
        }
        Query::ForMe {
            account,
            rooms,
            rows,
            page,
        } => {
            let mut readable = Vec::new();
            for (room, position) in rooms {
                if reader.may_read(ctx, &room)? {
                    readable.push((room, position));
                }
            }
            let places = crate::read::places(ctx, account, &readable, rows, &page, true)?;
            (Reply::ForMe(places), vec![])
        }
        Query::Concerned {
            channel_id,
            after,
            page,
        } => (
            Reply::Concerned(crate::concerned::concerned(ctx, channel_id, after, &page)?),
            vec![],
        ),
        Query::Asks {
            account,
            rows,
            page,
        } => {
            let places = crate::open_asks::places(ctx, reader, account, rows, &page)?;
            (Reply::Asks(places), vec![])
        }
        Query::Saved { account, page } => (
            Reply::Saved(crate::saved::saved(ctx, reader, account, &page)?),
            vec![],
        ),
        Query::SavedIn {
            account,
            channel_id,
            page,
        } => {
            let seqs = crate::saved::saved_in(ctx, reader, account, channel_id, &page)?;
            (Reply::SavedIn(seqs), vec![])
        }
        Query::MemberCounts { channel_ids } => {
            let mut counts = Vec::new();
            for id in &channel_ids {
                counts.push(SEAT_COUNTS.get(ctx, id)?.unwrap_or(0));
            }
            (Reply::MemberCounts(counts), vec![])
        }
        Query::Answered { account, page } => (
            Reply::Answered(crate::answers::answered(ctx, reader, account, &page)?),
            vec![],
        ),
        Query::As { .. } => {
            return Err(invalid(
                "an As inside an As is refused: a proxy names one reader",
            ));
        }
    };
    seen_by(ctx, reader, reply, viewer)
}

#[cfg(feature = "program")]
::program::export!(Chat);
