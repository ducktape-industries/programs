//! The program: the signer resolved to its principal, then every op and every query, each
//! handed to its function; an address is turned into its resource's root key here and nowhere else.
use ::program::requires::Requires;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, invalid};
use abi::open::Open;

use crate::index::Within;
use crate::listen::{
    choose_for_many, chosen, chosen_by, followed, following, listen, listened, notices_cut,
    set_notices, watch, watched,
};
use crate::ops::{delete, edit, edit_over, post, react};
use crate::queries::{
    around, by_id, quotes, reactors, replies_between, replies_from, roots, roots_between, seen_by,
    tagged, text_search, thread,
};
use crate::reader::Reader;
use crate::{Address, Op, Query, Reply, Resource};

pub struct Conversations;

fn key(resource: &Resource) -> Result<String, Error> {
    resource.check()?;
    Ok(resource.key())
}

fn place(at: &Address) -> Result<(String, Option<u64>), Error> {
    at.check()?;
    let message_inside_the_timeline = at
        .timeline()
        .iter()
        .any(|part| part.kind == crate::address::MESSAGE);
    if message_inside_the_timeline {
        return Err(invalid(
            "an address sits at its resource or a part of it, or at one message's thread there",
        ));
    }
    let thread = match at.anchor.last() {
        Some(part) if part.kind == crate::address::MESSAGE => Some(
            part.id
                .parse::<u64>()
                .map_err(|_| invalid(format!("a message part's id is a seq, not {}", part.id)))?,
        ),
        _ => None,
    };
    Ok((at.root_key(), thread))
}

impl Program for Conversations {
    const NAME: &'static str = crate::PROGRAM;
    // A sign-in offered beside a waiting reply opens the provider's form in Agents.
    const LANDS_AFTER: &'static [&'static str] = &["ducktape-industries/harness"];
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Conversations: ahead_trait, messaging_trait, deeds_trait, notifier_trait, resource_trait, sealed_answers_trait, sealed_posts_trait
    ));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const OWNS: &'static [::program::owns::Owns] = &[
        crate::state::MESSAGE_IDS.owned(sentence::in_each!(crate::sentences::chat_messages)),
        crate::state::EMOJIS.owned(sentence::in_each!(crate::sentences::emoji)),
    ];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            files_trait::NAME,
            notifications_trait::NAME,
            ::program::abi::role::OWNERSHIP,
            ::program::abi::role::SCHEDULER,
        ],
        halo: None,
    };
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);
    const FLUSHES: &'static [&'static str] = &[
        "Post",
        "PostText",
        "PostMls",
        "PostAccountMls",
        "PostMlsFiles",
        "PostSealed",
        "Notify",
        "Edit",
        "EditOver",
        "Delete",
        "React",
        "Listen",
        "SetNotices",
        "Relay",
        "Report",
        "WriteDown",
    ];

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        crate::upgrade::holds_whole_histories(ctx)?;
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    #[allow(deprecated)]
    fn execute(ctx: &ExecCtx, mut op: Op) -> Result<(), Error> {
        let sender = ctx.sender()?;
        if let ::program::Principal::Account(number) = &sender
            && crate::is_foreign(*number)
        {
            return Err(::program::unauthorized(
                "a user of another network writes here only in the Relay its resource's program sends",
            ));
        }
        crate::names::op_in(ctx, &mut op)?;
        crate::sealed::admitted(ctx, &sender, &op)?;
        crate::in_person::said(ctx, &op)?;
        match op {
            Op::Post {
                at,
                message_id,
                blocks,
                in_timeline,
            } => {
                let (root_key, thread) = place(&at)?;
                crate::ops::post_placed(
                    ctx,
                    &sender,
                    root_key,
                    message_id,
                    blocks,
                    thread,
                    in_timeline,
                )
            }
            Op::PostText {
                at,
                message_id,
                text,
            } => {
                let (root_key, thread) = place(&at)?;
                post(
                    ctx,
                    &sender,
                    root_key,
                    message_id,
                    crate::parse_message(&text),
                    thread,
                )
            }
            Op::Notify {
                at,
                message_id,
                notice,
                by,
                text,
            } => {
                let (root_key, thread) = place(&at)?;
                let blocks = crate::ops::noticed(ctx, notice, text)?;
                crate::ops::notify_with(ctx, &sender, root_key, message_id, thread, blocks, by)
            }
            Op::Edit {
                resource,
                seq,
                blocks,
                base_rev,
            } => edit(ctx, &sender, &key(&resource)?, seq, blocks, base_rev),
            Op::EditOver {
                resource,
                seq,
                blocks,
                over,
            } => edit_over(ctx, &sender, &key(&resource)?, seq, blocks, &over),
            Op::Delete { resource, seq } => delete(ctx, &sender, &key(&resource)?, seq),
            Op::Report {
                resource,
                seq,
                note,
            } => crate::reports::report(ctx, resource, seq, note),
            Op::SettleReport { number } => crate::reports::settle(ctx, number),
            Op::KeepDrafts { drafts } => crate::drafts::keep(ctx, drafts),
            Op::React {
                resource,
                seq,
                emoji,
                on,
            } => {
                let root_key = key(&resource)?;
                let emoji = match on {
                    true => crate::custom_emoji::reaction(ctx, &emoji)?,
                    false => crate::custom_emoji::taken(ctx, &sender, &root_key, seq, emoji)?,
                };
                react(ctx, &sender, &root_key, seq, &emoji, on)
            }
            Op::AddEmoji { name, image } => crate::custom_emoji::add(ctx, &sender, name, image),
            Op::RemoveEmoji { name } => crate::custom_emoji::remove(ctx, name),
            Op::Save {
                resource,
                seq,
                saved,
            } => crate::saved::save(ctx, ctx.sender_account()?, key(&resource)?, seq, saved),
            Op::Listen {
                resource,
                listening,
            } => listen(ctx, ctx.sender_account()?, &key(&resource)?, listening),
            Op::SetNotices { resource, notices } => {
                set_notices(ctx, ctx.sender_account()?, &key(&resource)?, notices)
            }
            Op::Watch { resource, watching } => watch(ctx, &key(&resource)?, watching),
            Op::ChooseForMany {
                accounts,
                resource,
                listening,
                notices,
            } => choose_for_many(ctx, &accounts, &key(&resource)?, listening, notices),
            Op::Follow {
                resource,
                account,
                following,
            } => crate::opened::follow(ctx, &sender, &resource, account, following),
            Op::Take { resource, thread } => {
                crate::leases::take(ctx, &sender, &key(&resource)?, thread)
            }
            Op::Release { resource, thread } => {
                let held = crate::leases::release(ctx, &sender, &key(&resource)?, thread)?;
                ctx.set_return_data(abi::encode(&held));
                Ok(())
            }
            Op::Break { resource, thread } => {
                crate::leases::break_place(ctx, &sender, &key(&resource)?, thread)
            }
            Op::DropWatches => crate::watchers::drop_kept(ctx),
            Op::PublishKeyPackages {
                program,
                key_packages,
                last_resort,
            } => crate::sealed::publish_key_packages::<crate::legacy::Legacy>(
                ctx,
                &program,
                key_packages,
                last_resort,
                crate::sealed::PEOPLE,
            ),
            Op::SealGroup { resource } => crate::sealed::seal_group(ctx, &sender, &key(&resource)?),
            Op::RestartGroup {
                resource,
                generation,
            } => crate::sealed::restart_group(ctx, &sender, &key(&resource)?, generation),
            Op::Commit {
                resource,
                commit,
                welcome,
            } => crate::sealed::commit(ctx, &sender, &key(&resource)?, commit, welcome),
            Op::Archive {
                resource,
                epoch,
                generation,
                devices_epoch,
                sealed,
            } => {
                let root_key = key(&resource)?;
                let room = crate::sealed::generation(ctx, &root_key)?;
                crate::sealed::archive(
                    ctx,
                    &resource.program,
                    (&root_key, room),
                    epoch,
                    generation,
                    devices_epoch,
                    sealed,
                )
            }
            Op::ArchiveAt {
                resource,
                room,
                epoch,
                generation,
                devices_epoch,
                sealed,
            } => crate::sealed::archive(
                ctx,
                &resource.program,
                (&key(&resource)?, room),
                epoch,
                generation,
                devices_epoch,
                sealed,
            ),
            Op::ArchiveThere {
                resource,
                room,
                epoch,
                generation,
                devices_epoch,
                sealed,
            } => crate::sealed::archive(
                ctx,
                &resource.program,
                (&crate::across::there(&key(&resource)?), room),
                epoch,
                generation,
                devices_epoch,
                sealed,
            ),
            Op::AskKeys { resource } => {
                resource.check()?;
                crate::across::ask_keys(ctx, &sender, &resource)
            }
            Op::TakeNews {
                resource,
                ours,
                theirs,
                news,
            } => {
                resource.check()?;
                crate::across::take_news(ctx, &resource, (ours, theirs), news)
            }
            Op::NewsRefused {
                resource,
                undone,
                why,
                told,
            } => {
                resource.check()?;
                crate::across::news_refused(ctx, &resource, &undone, (why, told))
            }
            Op::AnswerAsks { program, account } => {
                crate::across::answer_asks(ctx, &program, account)
            }
            Op::PublishAccountKeyPackages {
                program,
                key_packages,
                last_resort,
                upload,
            } => crate::sealed::publish_account_key_packages(
                ctx,
                &program,
                key_packages,
                last_resort,
                upload,
            ),
            Op::PostMls {
                at,
                message_id,
                message,
                in_timeline,
            } => crate::sealed::post_mls(
                ctx,
                &sender,
                place(&at)?,
                message_id,
                message,
                in_timeline,
                None,
            ),
            Op::PostAccountMls {
                at,
                message_id,
                message,
                in_timeline,
                generation_id,
            } => crate::sealed::post_mls(
                ctx,
                &sender,
                place(&at)?,
                message_id,
                message,
                in_timeline,
                Some(generation_id),
            ),
            Op::PostMlsFiles {
                at,
                message_id,
                message,
                in_timeline,
                generation_id,
                files,
            } => {
                let place = place(&at)?;
                crate::sealed_files::may_attach(ctx, &place.0, &files)?;
                let named = (place.0.clone(), message_id.clone());
                crate::sealed::post_mls(
                    ctx,
                    &sender,
                    place,
                    message_id,
                    message,
                    in_timeline,
                    generation_id,
                )?;
                crate::sealed_files::attach(ctx, &sender, named, files)
            }
            Op::KeepFile { kept_as, chunks } => crate::sealed_files::keep(ctx, &kept_as, &chunks),
            Op::DropFile { kept_as, chunks } => {
                crate::sealed_files::drop_kept(ctx, &kept_as, &chunks)
            }
            Op::PostSealed {
                at,
                message_id,
                words,
                files,
                in_timeline,
            } => {
                let post = crate::agent_words::Post {
                    message_id,
                    words,
                    files,
                    in_timeline,
                };
                crate::agent_words::post(ctx, &sender, place(&at)?, post)
            }
            Op::Rejoin { resource } => crate::sealed::rejoin(ctx, &key(&resource)?),
            Op::PrepareLive { resource } => crate::live::prepare(ctx, &key(&resource)?),
            Op::Register { .. }
            | Op::RegisterHearing { .. }
            | Op::RegisterMembers { .. }
            | Op::RegisterNaming { .. }
            | Op::RegisterWritten { .. }
            | Op::RegisterPartLabel { .. }
            | Op::RegisterPlaceOf { .. }
            | Op::RegisterLinkPlace { .. }
            | Op::RegisterLinking { .. }
            | Op::RegisterSealing { .. }
            | Op::Switch { .. } => crate::asked::register(ctx, op),
            Op::Retell { kind, id } => crate::opened::retell(ctx, kind, id),
            Op::Move { program, .. } => Err(crate::asked::hands_none_over(&program)),
            Op::Relay {
                resource,
                author,
                write,
            } => {
                crate::opened::from_its_program(ctx, &resource)?;
                crate::ops::relay(ctx, &author, key(&resource)?, write)
            }
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Transcribed { message_id, .. } => crate::voices::transcribed(ctx, &message_id),
            Op::WriteDown { resource, seq } => {
                let place = crate::state::place_of(ctx, &key(&resource)?, seq)?;
                crate::voices::write_down(ctx, &place, seq)
            }
            Op::ShowWebPage {
                resource,
                seq,
                address,
                page,
            } => crate::web_pages::show(ctx, &sender, &key(&resource)?, seq, address, page),
        }
    }

    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<Op, Query>()
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        crate::refused::answered(ctx, id, outcome)
    }

    fn access(ctx: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        let mut op = op.clone();
        crate::names::op_in(ctx, &mut op)?;
        crate::gate::needs(ctx, &op)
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

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::names::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let (reader, asked) = match query {
            Query::As { reader, query } => {
                let asked = abi::decode::<Query>(&query).map_err(|_| {
                    invalid("As carries the borsh bytes of one conversations query")
                })?;
                (Reader::naming(ctx, reader)?, asked)
            }
            query => (Reader::of(ctx), query),
        };
        answer_named_as_now(ctx, &reader, asked)
    }
}

fn answer_named_as_now(ctx: &QueryCtx, reader: &Reader, mut asked: Query) -> Result<Reply, Error> {
    crate::names::query_in(ctx, &mut asked)?;
    let mut reply = answer(ctx, reader, asked)?;
    crate::names::reply_out(ctx, &mut reply)?;
    Ok(reply)
}

pub(crate) fn answer(ctx: &QueryCtx, reader: &Reader, query: Query) -> Result<Reply, Error> {
    let (reply, viewer) = match query {
        Query::MessageById { message_id } => {
            let row = by_id(ctx, &message_id)?;
            if let Some(row) = &row {
                reader.room(ctx, &row.root_key)?;
            }
            let row = crate::blocked::shown_by_id(ctx, reader, row)?;
            (Reply::Message(row), vec![])
        }
        Query::Refused { message_id } => {
            let refused = match by_id(ctx, &message_id)? {
                Some(row) => {
                    reader.room(ctx, &row.root_key)?;
                    crate::refused::of(ctx, &message_id)?
                }
                None => Vec::new(),
            };
            (Reply::Refused(refused), vec![])
        }
        Query::Roots { at, viewer, page } => {
            let (root_key, anchor) = place(&at)?;
            reader.room(ctx, &root_key)?;
            match anchor {
                None => (Reply::Roots(roots(ctx, reader, root_key, &page)?), viewer),
                Some(root_seq) => (thread(ctx, reader, root_key, root_seq, &page)?, viewer),
            }
        }
        Query::RootsBetween {
            at,
            viewer,
            from,
            before,
            limit,
        } => {
            let (root_key, anchor) = place(&at)?;
            reader.room(ctx, &root_key)?;
            if anchor.is_some() {
                return Err(invalid(
                    "RootsBetween reads a timeline; Thread reads the replies under a message",
                ));
            }
            let rows = roots_between(ctx, reader, root_key, (from, before), limit)?;
            (Reply::Roots(rows), viewer)
        }
        Query::MessagesAround {
            resource,
            seq,
            viewer,
            page,
        } => {
            let (root_key, _) = place(&crate::Address::of(resource))?;
            reader.room(ctx, &root_key)?;
            let rows = around(ctx, reader, root_key, seq, &page)?;
            (Reply::Messages(rows), viewer)
        }
        Query::MessagesAroundAt {
            at,
            seq,
            viewer,
            page,
        } => {
            let (root_key, _) = place(&at)?;
            reader.room(ctx, &root_key)?;
            let rows = around(ctx, reader, root_key, seq, &page)?;
            (Reply::Messages(rows), viewer)
        }
        Query::Thread {
            resource,
            root_seq,
            viewer,
            page,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let thread = thread(ctx, reader, root_key, root_seq, &page)?;
            (thread, viewer)
        }
        Query::RepliesBetween {
            resource,
            root_seq,
            viewer,
            from,
            before,
            page,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let thread = replies_between(ctx, reader, root_key, root_seq, (from, before), &page)?;
            (thread, viewer)
        }
        Query::RepliesFrom {
            resource,
            root_seq,
            viewer,
            from,
            page,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let thread = replies_from(ctx, reader, (root_key, root_seq), from, &page)?;
            (thread, viewer)
        }
        Query::TagSearch {
            tag,
            viewer,
            resource,
            page,
        } => {
            let root_key = resource.as_ref().map(key).transpose()?;
            if let Some(root_key) = &root_key {
                reader.room(ctx, root_key)?;
            }
            (
                Reply::TagHits(tagged(ctx, reader, &tag, Within::of(root_key), &page)?),
                viewer,
            )
        }
        Query::TextSearch {
            text,
            viewer,
            resource,
            page,
        } => {
            let root_key = resource.as_ref().map(key).transpose()?;
            if let Some(root_key) = &root_key {
                reader.room(ctx, root_key)?;
            }
            let hits = text_search(ctx, reader, &text, Within::of(root_key), &page)?;
            (Reply::TextHits(hits), viewer)
        }
        Query::TextSearchAmong {
            text,
            program,
            kind,
            page,
        } => {
            let among = Within::Under(Resource::new(&program, &kind, "").key());
            let hits = text_search(ctx, reader, &text, among, &page)?;
            (Reply::TextHits(hits), vec![])
        }
        Query::Reactors { resource, seqs } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (Reply::Reactors(reactors(ctx, root_key, &seqs)?), vec![])
        }
        Query::SomeReactors {
            resource,
            seqs,
            each,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let some = crate::queries::some_reactors(ctx, &root_key, &seqs, each)?;
            (Reply::SomeReactors(some), vec![])
        }
        Query::ReactorsOf {
            resource,
            seq,
            emoji,
            page,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let chose = crate::queries::reactors_of(ctx, &root_key, (seq, emoji), &page)?;
            (Reply::ReactorsOf(chose.into()), vec![])
        }
        Query::Writers { at, page } => {
            let (root_key, _) = place(&at)?;
            reader.room(ctx, &root_key)?;
            let writers = crate::writers::at(ctx, &root_key, &page)?;
            (Reply::Writers(writers.into()), vec![])
        }
        Query::Listening { account, page } => {
            (Reply::Listening(listened(ctx, account, &page)?), vec![])
        }
        Query::Followed {
            resource,
            account,
            roots,
        } => (
            Reply::Followed(followed(ctx, key(&resource)?, account, &roots)?),
            vec![],
        ),
        Query::Notices { account, page } => {
            (Reply::Notices(notices_cut(ctx, account, &page)?), vec![])
        }
        Query::Watching { account, page } => {
            (Reply::Watching(watched(ctx, account, &page)?), vec![])
        }
        Query::Following { account, page } => {
            (Reply::Following(following(ctx, account, &page)?), vec![])
        }
        Query::Chosen { account, resource } => (chosen(ctx, account, &key(&resource)?)?, vec![]),
        Query::ChosenBy { resource, accounts } => {
            (chosen_by(ctx, &key(&resource)?, &accounts)?, vec![])
        }
        Query::HasPosted { account, resource } => (
            Reply::HasPosted(crate::order::has_posted(ctx, account, key(&resource)?)),
            vec![],
        ),
        Query::PostedIn { account, page } => (
            Reply::PostedIn(crate::order::posted_in(ctx, account, &page)?),
            vec![],
        ),
        Query::Reached { message_id, page } => (
            Reply::Reached(crate::attributed::reached_by(ctx, &message_id, &page)?),
            vec![],
        ),
        Query::Busy {
            resource,
            thread,
            for_account,
        } => {
            let me = crate::Principal::Account(for_account);
            let holder = crate::leases::busy(ctx, &key(&resource)?, thread, &me)?;
            (Reply::Busy(holder), vec![])
        }
        Query::Holders {
            resource,
            thread,
            page,
        } => (
            Reply::Holders(crate::leases::holders(
                ctx,
                &key(&resource)?,
                thread,
                &page,
            )?),
            vec![],
        ),
        Query::Clients { resource, seqs } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::Clients(crate::queries::clients(ctx, &root_key, &seqs)?),
                vec![],
            )
        }
        Query::Repliers { resource, roots } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::Repliers(crate::repliers::of(ctx, reader, &root_key, roots)?),
                vec![],
            )
        }
        Query::InTimelineAt { at, seqs } => {
            let (root_key, _) = place(&at)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::InTimeline(crate::queries::in_timeline(ctx, &root_key, &seqs)),
                vec![],
            )
        }
        Query::Quotes { sources, page } => {
            let mut keyed = Vec::new();
            for (resource, seq) in sources {
                keyed.push((key(&resource)?, seq));
            }
            let quoted = quotes(ctx, reader, keyed, &page)?;
            let items = quoted
                .items
                .into_iter()
                .filter_map(|((root_key, seq), row)| {
                    Resource::of_key(&root_key).map(|resource| ((resource, seq), row))
                })
                .collect();
            let quoted = crate::PageResponse {
                height: quoted.height,
                items,
                next: quoted.next,
            };
            (Reply::Quoted(quoted), vec![])
        }
        Query::Saved { account, page } => (
            Reply::Saved(crate::saved::saved(ctx, reader, account, &page)?),
            vec![],
        ),
        Query::SavedIn {
            account,
            resource,
            page,
        } => (
            Reply::SavedIn(crate::saved::saved_in(
                ctx,
                reader,
                account,
                key(&resource)?,
                &page,
            )?),
            vec![],
        ),
        Query::Attached { path, snapshot } => (
            Reply::Attached(crate::attached::held(ctx, path, snapshot)?),
            vec![],
        ),
        Query::AttachedIn { resource, page } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let files = crate::attached::in_resource(ctx, reader, root_key, &page)?;
            (Reply::AttachedIn(files.into()), vec![])
        }
        Query::Voices { resource, seqs } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let voices = crate::voices::of(ctx, reader, &root_key, &seqs)?;
            (Reply::Voices(voices), vec![])
        }
        Query::WebPages { resource, seqs } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let pages = crate::web_pages::of(ctx, reader, &root_key, &seqs)?;
            (Reply::WebPages(pages), vec![])
        }
        Query::Emojis { page } => (
            Reply::Emojis(crate::custom_emoji::page(ctx, &page)?),
            vec![],
        ),
        Query::LinkPreviews(ask) => (
            Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                crate::previews::label(ctx, reader, path)
            })?),
            vec![],
        ),
        Query::LinksFound(ask) => (
            Reply::LinksFound(::store::found::answer(ctx, ask, |typed, page| {
                crate::finding::links(ctx, reader, typed, &page)
            })?),
            vec![],
        ),
        Query::LinkEnds(ask) => (
            Reply::LinkEnds(::store::ends::answer(ctx, ask, |path| {
                crate::watchers::end(ctx, path)
            })?),
            vec![],
        ),
        Query::LinkPreview { path, lines } => (
            Reply::LinkPreview(crate::previews::preview(ctx, reader, &path, lines)?),
            vec![],
        ),
        Query::Access { resource } => (
            Reply::Access(crate::opened::access(ctx, &key(&resource)?)?),
            vec![],
        ),
        Query::Sealing { resources } => {
            let mut keys = Vec::new();
            for resource in &resources {
                keys.push(key(resource)?);
            }
            (Reply::Sealing(crate::sealed::sealing(ctx, &keys)?), vec![])
        }
        Query::SealedOnly { resource } => {
            let with_an_agent = crate::agent_words::is_encrypted(ctx, &key(&resource)?);
            let sealed_only = with_an_agent || crate::opened::sealed_only(ctx, &resource)?;
            (Reply::SealedOnly(sealed_only), vec![])
        }
        Query::Label { resource } => {
            let label = crate::opened::label(ctx, &resource)?;
            let label = crate::opened::shown(ctx, reader, &resource, label)?;
            (Reply::Label(label), vec![])
        }
        Query::Words { change } => {
            notifier_trait::for_the_seat(ctx)?;
            let words = crate::worded::words(ctx, &change.0)?;
            (Reply::Words(words.map(Box::new)), vec![])
        }
        Query::Drawn { change } => {
            notifier_trait::for_the_seat(ctx)?;
            let drawn = crate::worded::drawn(ctx, &change.0)?;
            (Reply::Drawn(drawn.map(Open::from)), vec![])
        }
        Query::Hearing { resource } => (
            Reply::Hearing(crate::hearing::stated(ctx, &key(&resource)?)?),
            vec![],
        ),
        Query::Hears { resource, accounts } => (
            Reply::Hears(crate::hearing::hears_each(
                ctx,
                &key(&resource)?,
                &accounts,
            )?),
            vec![],
        ),
        Query::Members { resource, accounts } => (
            Reply::Members(crate::asked::members(ctx, &key(&resource)?, accounts)?),
            vec![],
        ),
        Query::Nameable { resource, accounts } => (
            Reply::Nameable(crate::asked::nameable(ctx, &key(&resource)?, accounts)?),
            vec![],
        ),
        Query::Hearers { resource, page } => (
            Reply::Hearers(crate::hearing::hearers(ctx, &key(&resource)?, &page)?),
            vec![],
        ),
        Query::PlaceLabel { at } => {
            let label = crate::opened::place_label(ctx, &at)?;
            let label = crate::opened::shown(ctx, reader, &at.resource, label)?;
            (Reply::Label(label), vec![])
        }
        Query::PlaceOf { object } => {
            let place = crate::opened::place_shown(ctx, reader, &object)?;
            (Reply::Place(place), vec![])
        }
        Query::Linked { link } => {
            let named = crate::opened::named(ctx, &link)?;
            let named = named.map(|(at, seq)| (at.resource, seq));
            (Reply::Linked(named), vec![])
        }
        Query::LinkedAt { link } => (
            Reply::LinkedAt(crate::opened::discussed_at(ctx, &link)?),
            vec![],
        ),
        Query::Switches { program } => (
            Reply::Switches(crate::asked::switches(ctx, &program)?),
            vec![],
        ),
        Query::Parts { resource, page } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let heads = crate::carried::read(ctx, &root_key, |ctx| {
                crate::queries::parts(ctx, &root_key, &page)
            })?;
            (Reply::Parts(heads), vec![])
        }
        Query::PartHeads {
            resource,
            parts,
            page,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let heads = crate::carried::read(ctx, &root_key, |ctx| {
                crate::queries::part_heads(ctx, &root_key, &parts, &page)
            })?;
            (Reply::Parts(heads), vec![])
        }
        Query::Heads { resources } => {
            let mut heads = Vec::new();
            for resource in resources {
                if let Some(head) = crate::carried::head(ctx, &key(&resource)?)? {
                    heads.push((resource, head));
                }
            }
            (Reply::Heads(heads), vec![])
        }
        Query::SpokenAt { resources } => {
            let mut spoken = Vec::new();
            for resource in resources {
                let root_key = key(&resource)?;
                let Some(head) = crate::carried::head(ctx, &root_key)? else {
                    continue;
                };
                if let Some(row) = crate::state::stored(ctx, &(root_key, head))? {
                    spoken.push((resource, row.time));
                }
            }
            (Reply::SpokenAt(spoken), vec![])
        }
        Query::Newest { resources } => {
            let me = reader.account(ctx)?;
            let mut newest = Vec::new();
            for resource in resources {
                let root_key = key(&resource)?;
                let Some(head) = crate::carried::head(ctx, &root_key)? else {
                    continue;
                };
                let written = crate::state::stored(ctx, &(root_key, head))?;
                let mine = written.is_some_and(|row| me.as_ref() == Some(&row.author));
                newest.push((resource, head, mine));
            }
            (Reply::Newest(newest), vec![])
        }
        Query::Unread { places } => {
            let me = reader.account(ctx)?.and_then(|me| me.account());
            let mut blocker = crate::blocked::Blocker::of(ctx, reader)?;
            let mut unread = Vec::new();
            for (at, position) in places {
                let (root_key, _) = place(&at)?;
                let readable = reader.may_read(ctx, &root_key)?;
                let lit = match (me, readable) {
                    (Some(me), true) => {
                        let blocker = blocker.as_mut();
                        crate::carried::read(ctx, &root_key, |ctx| {
                            crate::involved::unread(ctx, me, blocker, &root_key, &position)
                        })?
                    }
                    _ => false,
                };
                unread.push(lit);
            }
            (Reply::Unread(unread), vec![])
        }
        Query::Renamed { page } => (
            Reply::Renamed(crate::state::NAMES.names().range(ctx, &page)?),
            vec![],
        ),
        Query::KeptAs { program } => (Reply::KeptAs(crate::names::stored(ctx, &program)?), vec![]),
        Query::Wraps { resource, devices } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::Wraps(crate::sealed::wraps(ctx, &root_key, &devices)?),
                vec![],
            )
        }
        Query::Sealed { resource, seqs } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::Sealed(crate::sealed::sealed(ctx, &root_key, &seqs)?),
                vec![],
            )
        }
        Query::Group { resource } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (Reply::Group(crate::sealed::group(ctx, &root_key)?), vec![])
        }
        Query::Commits {
            resource,
            from,
            limit,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let at = crate::sealed::generation(ctx, &root_key)?;
            (
                Reply::Commits(crate::sealed::commits(ctx, &root_key, at, from, limit)?),
                vec![],
            )
        }
        Query::GroupAt {
            resource,
            generation,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::Group(crate::sealed::group_of(ctx, &root_key, generation)?),
                vec![],
            )
        }
        Query::CommitsAt {
            resource,
            generation,
            from,
            limit,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let commits = crate::sealed::commits(ctx, &root_key, generation, from, limit)?;
            (Reply::Commits(commits), vec![])
        }
        Query::WelcomeAt {
            resource,
            generation,
            epoch,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::Welcome(crate::sealed::welcome(ctx, &root_key, generation, epoch)?),
                vec![],
            )
        }
        Query::ArchivedAt {
            resource,
            room,
            account,
            from,
            limit,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::Archived(crate::sealed::archived(
                    ctx, &root_key, room, account, from, limit,
                )?),
                vec![],
            )
        }
        Query::Across { resource } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::Across(crate::across::across(ctx, &root_key)?),
                vec![],
            )
        }
        Query::GroupThere {
            resource,
            generation,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let group = crate::across::group_there(ctx, &root_key, generation)?;
            (Reply::Group(group), vec![])
        }
        Query::CommitsThere {
            resource,
            generation,
            from,
            limit,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let there = crate::across::there(&root_key);
            let commits = crate::sealed::commits(ctx, &there, generation, from, limit)?;
            (Reply::Commits(commits), vec![])
        }
        Query::WelcomeThere {
            resource,
            generation,
            epoch,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let there = crate::across::there(&root_key);
            let welcome = crate::sealed::welcome(ctx, &there, generation, epoch)?;
            (Reply::Welcome(welcome), vec![])
        }
        Query::ArchivedThere {
            resource,
            room,
            account,
            from,
            limit,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let there = crate::across::there(&root_key);
            let archived = crate::sealed::archived(ctx, &there, room, account, from, limit)?;
            (Reply::Archived(archived), vec![])
        }
        Query::Restarts {
            resource,
            from,
            limit,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            (
                Reply::Restarts(crate::sealed::restarts(ctx, &root_key, from, limit)?),
                vec![],
            )
        }
        Query::Welcome { resource, epoch } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let at = crate::sealed::generation(ctx, &root_key)?;
            (
                Reply::Welcome(crate::sealed::welcome(ctx, &root_key, at, epoch)?),
                vec![],
            )
        }
        Query::OldSeats {
            program,
            after,
            limit,
        } => {
            let (seats, next) = match reader.account(ctx)? {
                Some(::program::Principal::Account(me)) => {
                    crate::seats::old(ctx, &program, me, after, limit)?
                }
                _ => (Vec::new(), None),
            };
            (Reply::OldSeats { seats, next }, vec![])
        }
        Query::ThreadLinks { at, page } => {
            let (root_key, root) = place(&at)?;
            let root = root.ok_or_else(|| {
                ::program::invalid("ThreadLinks reads a thread: name its first message in at")
            })?;
            reader.room(ctx, &root_key)?;
            let links = crate::thread_links::in_thread(ctx, &root_key, root, &page)?;
            (Reply::ThreadLinks(links), vec![])
        }
        Query::Speakers { at, page } => {
            let (root_key, thread) = place(&at)?;
            reader.room(ctx, &root_key)?;
            let thread = crate::state::rooted(ctx, &root_key, thread)?;
            let speakers = crate::carried::read(ctx, &root_key, |ctx| {
                crate::spoken::speakers(ctx, (&root_key, thread), &page)
            })?;
            (Reply::Speakers(speakers.into()), vec![])
        }
        Query::Started {
            at,
            after,
            before,
            limit,
        } => {
            let (root_key, thread) = place(&at)?;
            reader.room(ctx, &root_key)?;
            if thread.is_some() {
                return Err(invalid(
                    "Started reads a place's top level or a part's; Speakers reads a thread",
                ));
            }
            let started = crate::carried::read(ctx, &root_key, |ctx| {
                crate::started::between(ctx, &root_key, (after, before), limit)
            })?;
            (Reply::Started(started), vec![])
        }
        Query::Linking { at, between, page } => {
            let (root_key, root) = place(&at)?;
            if root.is_some() {
                return Err(::program::invalid(
                    "Linking reads a timeline: name a thread by the message it opened on, in between",
                ));
            }
            reader.room(ctx, &root_key)?;
            let linking = crate::linking::at(ctx, at, &between, &page)?;
            (Reply::Linking(linking), vec![])
        }
        Query::DeviceGroup { program, account } => (
            Reply::DeviceGroup(crate::legacy::device_group(ctx, &program, account)?),
            vec![],
        ),
        Query::DeviceCommits {
            program,
            account,
            generation,
            from,
            limit,
        } => {
            let devices = crate::legacy::devices_key(&program, account, generation);
            (
                Reply::Commits(crate::sealed::commits(ctx, &devices, 0, from, limit)?),
                vec![],
            )
        }
        Query::DeviceWelcome {
            program,
            account,
            generation,
            epoch,
        } => {
            let devices = crate::legacy::devices_key(&program, account, generation);
            (
                Reply::Welcome(crate::sealed::welcome(ctx, &devices, 0, epoch)?),
                vec![],
            )
        }
        Query::ArchiveChain {
            program,
            account,
            generation,
            from,
            limit,
        } => {
            let devices = crate::legacy::devices_key(&program, account, generation);
            (
                Reply::ArchiveChain(crate::legacy::archive_chain(ctx, devices, from, limit)?),
                vec![],
            )
        }
        Query::Archived {
            resource,
            account,
            from,
            limit,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let at = crate::sealed::generation(ctx, &root_key)?;
            (
                Reply::Archived(crate::sealed::archived(
                    ctx, &root_key, at, account, from, limit,
                )?),
                vec![],
            )
        }
        Query::AccountKey { program, account } => (
            Reply::AccountKey(crate::legacy::account_key(ctx, &program, account)?),
            vec![],
        ),
        Query::AccountUploads {
            program,
            account,
            from,
            limit,
        } => (
            Reply::AccountUploads(crate::legacy::account_uploads(
                ctx, &program, account, from, limit,
            )?),
            vec![],
        ),
        Query::AccountPool { program, account } => (
            Reply::AccountPool(crate::sealed::account_pool(ctx, &program, account)?),
            vec![],
        ),
        Query::LastResort { program, account } => (
            Reply::LastResort(crate::sealed::last_resort(ctx, &program, account)?),
            vec![],
        ),
        Query::LeafKeys { program, accounts } => (
            Reply::LeafKeys(crate::sealed::leaf_keys(ctx, &program, &accounts)?),
            vec![],
        ),
        Query::PoolUploads {
            program,
            account,
            from,
            limit,
        } => (
            Reply::PoolUploads(crate::sealed::pool_uploads(
                ctx, &program, account, from, limit,
            )?),
            vec![],
        ),
        Query::KeyPackages { program, devices } => (
            Reply::KeyPackages(crate::sealed::key_packages::<crate::legacy::Legacy>(
                ctx,
                &program,
                &devices,
                crate::sealed::PEOPLE,
            )?),
            vec![],
        ),
        Query::MlsSealed {
            resource,
            after,
            limit,
        } => {
            let root_key = key(&resource)?;
            let read = |ctx: &QueryCtx| crate::sealed::mls_sealed(ctx, &root_key, after, limit);
            let carried_by_its_program = ctx.sent_by_program(&resource.program)?;
            let rows = match carried_by_its_program {
                true => read(ctx)?,
                false => {
                    reader.room(ctx, &root_key)?;
                    crate::carried::read(ctx, &root_key, read)?
                }
            };
            (Reply::MlsSealed(rows), vec![])
        }
        Query::EncryptedWords {
            resource,
            after,
            limit,
        } => {
            let root_key = key(&resource)?;
            reader.room(ctx, &root_key)?;
            let said = crate::agent_words::since(ctx, &root_key, after, limit)?;
            (
                Reply::EncryptedWords(said.map(abi::open::Open::from)),
                vec![],
            )
        }
        Query::Reports { page } => (
            Reply::Reports(crate::reports::reports(ctx, reader, &page)?),
            vec![],
        ),
        Query::KeptDrafts { account, places } => (
            Reply::KeptDrafts(crate::drafts::kept(ctx, reader, account, places)?),
            vec![],
        ),
        Query::NewReports => (
            Reply::NewReports(crate::reports::new_reports(ctx, reader)?),
            vec![],
        ),
        Query::Reread { read, held } => {
            let now = answer_named_as_now(ctx, reader, read.into())?;
            return Ok(crate::reread::against(now, &held));
        }
        Query::Tool(tool) => return crate::tool_answer::answer(ctx, reader, tool),
        Query::As { .. } => {
            return Err(invalid(
                "an As inside an As is refused: a proxy names one reader",
            ));
        }
    };
    seen_by(ctx, reader, reply, viewer)
}
