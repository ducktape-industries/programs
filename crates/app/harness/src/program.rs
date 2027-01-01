//! The program: every op and query handed to its function. An attribution may start a thread's
//! loop, which awaits the model and each tool call. At its init harness subscribes to what concerns
//! each account a program acts for, and to every post.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use notifications_trait::heard_below;
use subscriptions_trait::{Hears, Place};

use crate::agents::{attributed, card, close, setup};
use crate::bookings::{Due, book, run_booked, unbook};
use crate::conversations::{fork_thread, new_thread, open_thread};
use crate::sight::Sight;
use crate::streams::streamed;
use crate::{Op, PROGRAM, Query, Reply, bookings, queries, resume, tallies, tools};

pub struct Harness;

pub(crate) fn registrations(ctx: &ExecCtx) -> Result<(), Error> {
    if subscriptions_trait::seated(ctx).is_none() {
        return Ok(());
    }
    let concerned = Place::at_role::<notifications_trait::Op>(heard_below());
    subscriptions_trait::subscribe(ctx, concerned, Hears::All)?;
    notifications_trait::introduce(ctx);
    crate::posted::watch_posts(ctx)
}

impl Program for Harness {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const OWNS: &'static [::program::owns::Owns] = &[crate::state::CONVERSATIONS
        .owned(sentence::in_each!(crate::sentences::agents_conversations))];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            notifications_trait::NAME,
            ::program::abi::role::SCHEDULER,
            egress_trait::NAME,
            harness_provider_trait::NAME,
            files_trait::NAME,
            ::program::abi::role::OWNERSHIP,
            subscriptions_trait::NAME,
            messaging_trait::NAME,
        ],
        halo: None,
    };
    // The newer code of each takes an op an agent wrote by `SentOn`, and workspace's fills the role
    // that harness asks for a tool on a computer.
    const LANDS_AFTER: &'static [&'static str] = &[
        "ducktape-industries/compute",
        "ducktape-industries/egress",
        "ducktape-industries/model",
        "ducktape-industries/rank",
        "ducktape-industries/workspace",
    ];
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Harness: agents_trait,
        subscriber_trait,
        notifier_trait,
        figures_trait,
        asker_trait,
        resource_trait,
        dated_trait,
        sealed_talk_trait
    ));
    const ASKS: ::program::implements::Traits = ::program::asks!(files: 2, messaging: 2, rooms: 3);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        crate::cut_off::founded(ctx);
        moves::land(ctx, crate::upgrade::ASKS, &Op::CarryOn, |ctx| {
            registrations(ctx)?;
            moves::founded(ctx, crate::upgrade::MOVES);
            Ok(())
        })
    }

    fn access(ctx: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        crate::gate::needs(ctx, &crate::place_names::op(ctx, op.clone())?)
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<::program::Resource, Error> {
        crate::gate::resource(ctx, key)
    }

    fn answer(ctx: &QueryCtx, query: Query) -> Result<Vec<u8>, Error> {
        Harness::answer_to(ctx, &Sight::of(ctx), query)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Harness::reply_to(ctx, &Sight::of(ctx), query)
    }

    fn reply(ctx: &ExecCtx, message: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        crate::own_runs::ended(ctx, message, outcome)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::place_names::renamed(ctx, from, to)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        crate::upgrade::upgraded(ctx)
    }
}

impl Harness {
    pub(crate) fn answer_to(ctx: &QueryCtx, sight: &Sight, query: Query) -> Result<Vec<u8>, Error> {
        match query {
            Query::Tool { thread, call } => crate::reading::answer(ctx, thread, &call),
            Query::Replied {
                thread,
                call,
                reply,
            } => crate::reading::replied(ctx, thread, &call, reply),
            Query::Look {
                thread,
                seq,
                index,
                wire: _,
            } => crate::pictures::looked(ctx, thread, seq, index),
            Query::CommandReads { read } => {
                Ok(abi::encode(&crate::carried::command_reads(ctx, read)?))
            }
            Query::Searched {
                thread,
                call,
                program,
                part,
            } => crate::reading::searched(ctx, thread, &call, &program, part),
            Query::LookUp {
                thread,
                call,
                input,
                step,
            } => Ok(abi::encode(&crate::talks::found(
                ctx, thread, &call, &input, step,
            )?)),
            query => Ok(abi::encode(&Self::reply_to(ctx, sight, query)?)),
        }
    }

    fn reply_to(ctx: &QueryCtx, sight: &Sight, query: Query) -> Result<Reply, Error> {
        if let Query::Usage { from, .. }
        | Query::UsageHours { from, .. }
        | Query::UsageStretches { from, .. }
        | Query::UsageThreadHours { from, .. }
        | Query::UsageStats { from, .. }
        | Query::UsageCalls { from, .. }
        | Query::UsageByAgent { from, .. }
        | Query::UsageNames { from, .. } = &query
        {
            crate::usage::begun(ctx, *from)?;
        }
        match query {
            Query::UsageEgress {
                conversation,
                call,
                page,
            } => Ok(Reply::UsageEgress(crate::usage::egress::read(
                ctx,
                conversation,
                call,
                &page,
            )?)),
            Query::Usage {
                agent,
                from,
                to,
                page,
            } => Ok(Reply::Usage(crate::usage::read(
                ctx, agent, from, to, &page,
            )?)),
            Query::Meter { hour, agent, page } => {
                Ok(Reply::Meter(crate::meter::read(ctx, hour, agent, &page)?))
            }
            Query::UsageHours { from, to, page } => Ok(Reply::UsageHours(
                crate::usage::hours::by_model(ctx, from, to, &page)?,
            )),
            Query::UsageStretches {
                from,
                to,
                step,
                page,
            } => Ok(Reply::UsageStretches(crate::usage::hours::by_stretch(
                ctx, from, to, step, &page,
            )?)),
            Query::UsageThreadHours {
                agent,
                from,
                to,
                page,
            } => Ok(Reply::UsageThreadHours(crate::usage::hours::by_thread(
                ctx, agent, from, to, &page,
            )?)),
            Query::UsageStats {
                agent,
                from,
                to,
                facets,
                step,
                spreads,
                page,
            } => Ok(Reply::UsageStats(
                crate::usage::stats::read(ctx, agent, from, to, facets, step, &page)?
                    .kept(spreads.unwrap_or(false)),
            )),
            Query::UsageCalls {
                agent,
                from,
                to,
                facet,
                page,
            } => Ok(Reply::UsageCalls(crate::usage::stats::calls(
                ctx, agent, from, to, facet, &page,
            )?)),
            Query::Context { thread, largest } => Ok(Reply::Context(crate::context_shares::read(
                ctx, thread, largest,
            )?)),
            Query::ThreadPlaces {
                conversations,
                page,
            } => Ok(Reply::ThreadPlaces(crate::channels::places(
                ctx,
                conversations,
                &page,
            )?)),
            Query::OpenedAt {
                conversations,
                page,
            } => {
                let places = crate::channels::places(ctx, conversations, &page)?;
                Ok(Reply::OpenedAt(places.into()))
            }
            Query::Gateway { name } => Ok(Reply::Gateway(crate::gateways::gateway(ctx, &name)?)),
            Query::Gateways { page } => Ok(Reply::Gateways(crate::gateways::gateways(ctx, &page)?)),
            Query::SealedAnswer { thread } => Ok(Reply::SealedAnswer(
                crate::gateways::sealed_answer(ctx, thread)?,
            )),
            Query::UsageByAgent { from, to, page } => Ok(Reply::UsageByAgent(
                crate::usage::stats::by_agent(ctx, from, to, &page)?.kept(),
            )),
            Query::AllFinalErrors { page } => {
                Ok(Reply::FinalErrors(crate::failures::every(ctx, &page)?))
            }
            Query::Extensions => Ok(Reply::Extensions(crate::extensions::extensions(ctx)?)),
            Query::Owners => Ok(Reply::Owners(::ownership_role::network_owners_or(
                ctx,
                &crate::state::OWNERS,
            )?)),
            Query::Inherited { thread } => Ok(Reply::Inherited(
                crate::state::INHERITED_THROUGH
                    .get(ctx, &thread)?
                    .unwrap_or(0),
            )),
            Query::PostDetails { messages, page } => Ok(Reply::PostDetails(
                crate::post_facts::read(ctx, sight, messages, &page)?,
            )),
            Query::ModelChange { thread } => {
                Ok(Reply::ModelChange(crate::model_change::read(ctx, thread)?))
            }
            Query::PostedWork {
                channel,
                thread,
                page,
            } => Ok(Reply::PostedWork(crate::public_activity::posted_work(
                ctx, sight, &channel, thread, &page,
            )?)),
            Query::TurnsNow { conversations } => Ok(Reply::TurnsNow(
                crate::public_activity::turns_now(ctx, sight, &conversations)?,
            )),
            Query::AtWork { page } => {
                Ok(Reply::AtWork(crate::sessions::at_work(ctx, sight, &page)?))
            }
            Query::LinkGlances(ask) => Ok(Reply::LinkGlances(::store::glance::answer(
                ctx,
                ask,
                |path| crate::sessions::glance(ctx, path),
            )?)),
            Query::Gists { thread, from, page } => Ok(Reply::Gists(crate::gists::from(
                ctx, sight, thread, from, &page,
            )?)),
            Query::GistsBetween { stretches, page } => Ok(Reply::GistsBetween(
                crate::gists::between(ctx, sight, &stretches, &page)?,
            )),
            Query::Moments {
                thread,
                kinds,
                page,
            } => {
                let told = crate::moments::moments(ctx, sight, thread, &kinds, &page)?;
                Ok(Reply::Moments(told))
            }
            Query::CallEnd { thread, call } => {
                Ok(Reply::CallEnd(queries::call_end(ctx, sight, thread, call)?))
            }
            Query::StepsAt { thread, times } => {
                let steps = || crate::moments::steps_at_each(ctx, thread, &times);
                let steps = crate::moments::when_noted(ctx, thread, steps)?;
                Ok(Reply::StepsAt(steps))
            }
            Query::Drafts { held } => Ok(Reply::Drafts(crate::public_activity::drafts(
                ctx, sight, held,
            )?)),
            Query::Marks { at, page } => Ok(Reply::Marks(crate::public_activity::marks(
                ctx, &at, &page,
            )?)),
            Query::MarksInParts { resource, page } => Ok(Reply::Marks(
                crate::public_activity::marks_in_parts(ctx, &resource, &page)?,
            )),
            Query::PartialSince {
                thread,
                after,
                page,
            } => Ok(Reply::PartialSince(crate::replies::since(
                ctx, sight, thread, after, &page,
            )?)),
            Query::Carried { thread, call, page } => Ok(Reply::Carried(
                crate::carried::carried_by(ctx, sight, thread, call, &page)?,
            )),
            Query::Owed { agent, page } => {
                Ok(Reply::Owed(crate::owed::owed_by(ctx, agent, &page)?))
            }
            Query::Agent { agent } => Ok(Reply::Agent(setup(ctx, agent)?)),
            Query::Settings { agent } => {
                Ok(Reply::Settings(crate::agents::settings_of(ctx, agent)?))
            }
            Query::WaitsOnProvider { conversations } => Ok(Reply::WaitsOnProvider(
                crate::provider_waits::waits(ctx, &conversations)?,
            )),
            Query::AskedWith {
                thread,
                seq,
                offset,
            } => {
                let asked = crate::asked_with::of(ctx, thread, seq, offset)?;
                Ok(Reply::AskedWith(asked.as_ref().map(abi::open::Open::of)))
            }
            Query::WorkOf {
                conversations,
                page,
            } => Ok(Reply::WorkOf(crate::sessions::work_of(
                ctx,
                sight,
                conversations,
                &page,
            )?)),
            Query::KeptAtWork { agent } => {
                let kept = crate::at_work::kept(ctx, agent)?;
                Ok(Reply::KeptAtWork(kept.as_ref().map(abi::open::Open::of)))
            }
            Query::Thread { thread } => Ok(Reply::Thread(queries::thread(ctx, thread)?)),
            Query::Threads { agent, page } => {
                Ok(Reply::Threads(queries::threads(ctx, agent, &page)?))
            }
            Query::Frames { thread, page } => {
                Ok(Reply::Frames(queries::frames(ctx, sight, thread, &page)?))
            }
            Query::Held { thread } => Ok(Reply::Held(queries::held(ctx, sight, thread)?)),
            Query::Calls { thread, page } => {
                Ok(Reply::Calls(queries::calls(ctx, sight, thread, &page)?))
            }
            Query::Tools => {
                let rooms = crate::place_names::keeps_rooms(ctx)?;
                Ok(Reply::Tools(tools::infos(&rooms)))
            }
            Query::ThreadAt { agent, place } => {
                let place = crate::place_names::place_key(ctx, &place)?;
                Ok(Reply::Thread(queries::thread_at(ctx, agent, place)?))
            }
            Query::Withheld { thread } => Ok(Reply::Withheld(queries::withheld(ctx, thread)?)),
            Query::HeldInputs { thread, page } => Ok(Reply::HeldInputs(queries::held_inputs(
                ctx, sight, thread, &page,
            )?)),
            Query::WithheldFrames { thread, page } => Ok(Reply::WithheldFrames(
                queries::withheld_frames(ctx, thread, &page)?,
            )),
            Query::WokenBy { thread, page } => {
                Ok(Reply::WokenBy(crate::wakes::woken_by(ctx, thread, &page)?))
            }
            Query::Holds { thread, page } => Ok(Reply::Holds(crate::holds::holds(
                ctx, sight, thread, &page,
            )?)),
            Query::Partial { thread } => Ok(Reply::Partial(queries::partial(ctx, sight, thread)?)),
            Query::Topic { thread } => Ok(Reply::Topic(sight.topic(thread)?)),
            Query::Bound { agent, page } => Ok(Reply::Threads(queries::bound(ctx, agent, &page)?)),
            Query::Tally { thread } => Ok(Reply::Tally(tallies::tally(ctx, thread)?)),
            Query::FramesFrom { thread, from, page } => Ok(Reply::Frames(queries::frames_from(
                ctx, sight, thread, from, &page,
            )?)),
            Query::Call { thread, call } => {
                Ok(Reply::Call(queries::call(ctx, sight, thread, call)?))
            }
            Query::Bookings { agent, page } => Ok(Reply::Bookings(bookings::bookings(
                ctx, sight, agent, &page,
            )?)),
            Query::BookedFor { entry } => Ok(Reply::BookedFor(bookings::booked_for(ctx, entry)?)),
            Query::Booking { entry } => Ok(Reply::Booking(bookings::booking(ctx, sight, entry)?)),
            Query::UnderWay { thread, page } => Ok(Reply::UnderWay(crate::under_way::under_way(
                ctx, thread, &page,
            )?)),
            Query::UnderWayOf { agent } => Ok(Reply::UnderWayOf(crate::under_way::under_way_of(
                ctx, agent,
            )?)),
            Query::LinkPreviews(ask) => Ok(Reply::LinkPreviews(crate::labels::link_previews(
                ctx, sight, ask,
            )?)),
            Query::Card { agent } => Ok(Reply::Agent(card(ctx, agent)?)),
            Query::Wakes { thread } => Ok(Reply::Wakes(crate::wakes::wakes(ctx, thread)?)),
            Query::AgentTools { agent } => Ok(Reply::AgentTools(tools::of_agent(ctx, agent)?)),
            Query::ToolKinds { agent } => Ok(Reply::ToolKinds(tools::kinds_of(ctx, agent)?)),
            Query::ReplyForming { thread } => {
                Ok(Reply::ReplyForming(crate::replies::forming(ctx, thread)?))
            }
            Query::PostFates { posts } => {
                Ok(Reply::PostFates(crate::post_fates::fates(ctx, posts)?))
            }
            Query::UsageTotals { page } => Ok(Reply::UsageTotals(crate::usage::totals::totals(
                ctx, &page,
            )?)),
            Query::UsagePaces { page } => {
                Ok(Reply::UsagePaces(crate::usage::totals::paces(ctx, &page)?))
            }
            Query::ToolTotals { page } => {
                Ok(Reply::ToolTotals(crate::usage::totals::tools(ctx, &page)?))
            }
            Query::LiveFeeds { conversations } => Ok(Reply::LiveFeeds(crate::heard_live::feeds(
                ctx,
                sight,
                conversations,
            )?)),
            Query::Cards { page } => Ok(Reply::Cards(crate::cards::cards(ctx, sight, &page)?)),
            Query::Agents { page } => Ok(Reply::Agents(crate::cards::agents(ctx, &page)?)),
            Query::Askable { account, page } => Ok(Reply::Askable(crate::askable::askable(
                ctx, account, &page,
            )?)),
            Query::AgentCard { agent } => {
                Ok(Reply::AgentCard(crate::cards::one(ctx, sight, agent)?))
            }
            Query::AskableNamed {
                account,
                starts,
                page,
            } => Ok(Reply::Askable(crate::askable::askable_named(
                ctx, account, &starts, &page,
            )?)),
            Query::AskableOf { account, agents } => Ok(Reply::Askable(crate::askable::askable_of(
                ctx, account, &agents,
            )?)),
            Query::Setups { page } => Ok(Reply::Setups(crate::cards::setups(ctx, &page)?)),
            Query::AgentNow { agent } => Ok(Reply::AgentNow(crate::cards::now(ctx, sight, agent)?)),
            Query::BoundPlaces { conversation, page } => Ok(Reply::BoundPlaces(
                queries::bound_places(ctx, conversation, &page)?,
            )),
            Query::Route { thread } => Ok(Reply::Route(crate::routes::route(ctx, thread)?)),
            Query::Routes { page } => Ok(Reply::Routes(crate::routes::routes(ctx, &page)?)),
            Query::Answerers { thread, page } => Ok(Reply::Answerers(crate::routes::answerers(
                ctx, thread, &page,
            )?)),
            Query::ProviderModels { provider, page } => Ok(Reply::ProviderModels(
                crate::models::listed(ctx, &provider, &page)?,
            )),
            Query::AccountsOf { provider } => Ok(Reply::AccountsOf(
                crate::model_program::accounts_of(ctx, &provider)?,
            )),
            Query::Serving { of } => {
                let serving = crate::cards::serving(ctx, of)?;
                Ok(Reply::Serving(serving.as_ref().map(abi::open::Open::of)))
            }
            Query::Prices { page } => Ok(Reply::Prices(crate::prices::prices(ctx, &page)?)),
            Query::FinalErrors { agent, page } => Ok(Reply::FinalErrors(
                crate::failures::of_agent(ctx, agent, &page)?,
            )),
            Query::FinalError { thread } => {
                Ok(Reply::FinalError(crate::failures::of_thread(ctx, thread)?))
            }
            Query::Conversations { agent, page } => Ok(Reply::Conversations(
                queries::conversations(ctx, sight, agent, &page)?,
            )),
            Query::ThreadCard { thread } => {
                Ok(Reply::Agent(crate::kept::thread_card(ctx, thread)?))
            }
            Query::ConversationModels { agent, page } => Ok(Reply::ConversationModels(
                crate::kept::models(ctx, agent, &page)?,
            )),
            Query::LastTurn { thread } => Ok(Reply::LastTurn(queries::last_turn(ctx, thread)?)),
            Query::Sessions {
                agent,
                status,
                page,
            } => Ok(Reply::Sessions(crate::sessions::sessions(
                ctx,
                sight,
                agent,
                status.unwrap_or(crate::SessionStatus::Live),
                &page,
            )?)),
            Query::BoundHere { at, page } => Ok(Reply::BoundHere(crate::channels::bound_here(
                ctx, at, &page,
            )?)),
            Query::StandingOf {
                conversations,
                page,
            } => Ok(Reply::BoundHere(crate::channels::standing_of(
                ctx,
                conversations,
                &page,
            )?)),
            Query::StandingAt { links, page } => Ok(Reply::StandingAt(
                crate::channels::standing_at(ctx, links, &page)?,
            )),
            Query::LinksOf {
                conversations,
                page,
            } => Ok(Reply::LinksOf(crate::channels::links_of(
                ctx,
                conversations,
                &page,
            )?)),
            Query::ClaimKey { agent } => Ok(Reply::ClaimKey(crate::owned_key(agent))),
            Query::MayStart { agent, account } => Ok(Reply::MayStart(crate::gate::may_start(
                ctx, account, agent,
            )?)),
            Query::SessionRows { of, page } => Ok(Reply::SessionRows(crate::sessions::rows(
                ctx, sight, of, &page,
            )?)),
            Query::UsageSums {
                sums,
                spreads,
                page,
            } => Ok(Reply::UsageStats(
                crate::usage::stats::asked(ctx, &sums, &page)?.kept(spreads.unwrap_or(false)),
            )),
            Query::Conversing { agent } => {
                Ok(Reply::Conversing(crate::sessions::conversing(ctx, agent)?))
            }
            Query::ConversationsOpened { agent } => Ok(Reply::ConversationsOpened(
                crate::sessions::opened_by(ctx, agent)?,
            )),
            Query::SessionNumbers {
                agent,
                status,
                page,
            } => {
                let numbers = crate::sessions::numbers(ctx, agent, status, &page)?;
                Ok(Reply::SessionNumbers(numbers.into()))
            }
            Query::UsageNames {
                agent,
                from,
                to,
                facets,
                after,
                limit,
            } => Ok(Reply::UsageNames(crate::usage::stats::names(
                ctx,
                agent,
                (from, to),
                facets,
                after.as_ref(),
                limit,
            )?)),
            Query::Tool { .. }
            | Query::Replied { .. }
            | Query::Look { .. }
            | Query::CommandReads { .. }
            | Query::Searched { .. }
            | Query::LookUp { .. } => Err(Error::new(
                ::program::code::UNSUPPORTED,
                "harness answers Tool, Replied, Look, CommandReads, Searched and LookUp with bytes of their own, not with a Reply",
            )),
        }
    }
}

impl Awaiting for Harness {
    #[allow(deprecated)]
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        if crate::own_runs::has_begun(&ctx, &op) {
            return Ok(());
        }
        let op = crate::place_names::op(&ctx, op)?;
        crate::unbooked::book(&ctx).await?;
        crate::copies::before(&ctx, &op).await?;
        match op {
            #[allow(deprecated)]
            Op::ChangeModel {
                thread,
                expected,
                destination,
                compact,
            } => crate::model_change::request(&ctx, thread, expected, destination, compact),
            Op::FollowSize { thread } => crate::sizes::left_to_size(&ctx, thread),
            Op::Close { thread } => close(&ctx, thread).await,
            Op::CloseBound { resource } => crate::agents::close_bound(&ctx, resource).await,
            Op::CloseQuiet {
                agent,
                before,
                limit,
            } => crate::quiet::close_quiet(&ctx, agent, before, limit).await,
            Op::CarryOn => crate::upgrade::carry_on(&ctx),
            Op::EndReadCustody { from, to } => crate::read_custody::end(&ctx, from, to).await,
            Op::Give { .. } | Op::TakeBack { .. } | Op::Covers { .. } => Ok(()),
            Op::Attributed(change) => attributed(&ctx, change),
            Op::Streamed { thread, event } => streamed(&ctx, thread, event).await,
            Op::StreamedBatch { thread, events } => {
                crate::streams::batch(&ctx, thread, events).await
            }
            Op::NewThread { agent } => new_thread(&ctx, agent),
            Op::ForkThread { agent } => fork_thread(&ctx, agent),
            Op::OpenThread { agent, place } => open_thread(&ctx, agent, place),
            Op::SpeakFor {
                agent,
                at,
                id,
                text,
            } => crate::spoken::speak_for(&ctx, agent, at, &id, text),
            Op::OpenWork {
                thread,
                place,
                handoff,
            } => crate::conversations::open_work(&ctx, thread, place, handoff),
            Op::Hand { from, to, text } => crate::conversations::hand(&ctx, from, to, text),
            Op::Carried {
                thread,
                call,
                carried,
            } => crate::carried::carried(&ctx, thread, call, carried).await,
            Op::Announced(activity) => {
                subscriber_trait::handed(&ctx)?;
                crate::posted::announced(&ctx, activity)
            }
            Op::Tell {
                resource,
                agent,
                by,
                text,
            } => crate::conversations::told(&ctx, resource, agent, by, text),
            Op::Answered { at, seq } => {
                let agent = ctx.sender_account()?;
                crate::owed::marked(&ctx, agent, &at, seq)
            }
            Op::LeaveUnsaid { owed } => {
                let agent = ctx.sender_account()?;
                crate::owed::left_unsaid(&ctx, agent, owed)
            }
            Op::Rested { thread } => crate::resting::rested(&ctx, thread),
            Op::Book {
                height,
                target,
                payload,
                thread,
            } => book(&ctx, Due::At(height), target, payload, thread).await,
            Op::BookAt {
                time,
                target,
                payload,
                thread,
            } => book(&ctx, Due::For(time), target, payload, thread).await,
            Op::NoteToSelf { text } => crate::bookings::noted(&ctx, &text),
            Op::ClearNotes { resource } => crate::talks::clear_notes(&ctx, resource),
            Op::Unbook { entry } => unbook(&ctx, entry).await,
            Op::RunBooked => run_booked(&ctx).await,
            Op::Resume { thread } => resume::resume(ctx, thread).await,
            Op::Retry { thread } => resume::retry(ctx, thread).await,
            Op::Report { manager } => resume::report(ctx, manager).await,
            Op::Watch { watch } => crate::watches::watch(ctx, watch).await,
            Op::Heard { watch, event } => crate::watches::heard(&ctx, watch, event).await,
            Op::ClaimConversations { agent } => crate::conversations::claim(&ctx, agent),
            Op::ListModels { provider } => crate::models::list(&ctx, provider).await,
            Op::SetPrice {
                provider,
                model,
                from,
                price,
                source,
            } => crate::prices::set(&ctx, provider, model, from, price, source),
            Op::LetGo { of } => crate::let_go::let_go(&ctx, of).await,
            Op::Renew { thread } => crate::agents::renew(&ctx, thread).await,
            Op::PickUp { since } => crate::cut_off::pick_up(&ctx, since).await,
            Op::LetGoClosed => crate::leaving::let_go_closed(&ctx).await,
            Op::HearKept { height, place } => {
                crate::unheard::hear_kept(&ctx, (height, place)).await
            }
            Op::HearOnceRead { height, place } => {
                crate::unheard::hear_once_read(&ctx, (height, place)).await
            }
            Op::Brought {
                waiter,
                agent,
                brought,
            } => crate::under_way::brought(&ctx, waiter, agent, brought).await,
            Op::Unran { run, refused } => crate::own_runs::refused(&ctx, run, refused).await,
            Op::Own { run } => crate::own_runs::run(&ctx, run).await,
            Op::Broke { began, why } => crate::own_runs::broke(&ctx, began, why).await,
            Op::RunCall { thread, call, made } => {
                crate::calls::run_booked_call(&ctx, thread, call, made).await
            }
            Op::Bind { thread, place } => crate::conversations::bind(&ctx, thread, place),
            Op::BindFor {
                account,
                thread,
                place,
            } => crate::conversations::bind_for(&ctx, account, thread, place),
            Op::OpenExternal {
                agent,
                place,
                topic,
            } => crate::external::open_external(&ctx, agent, place, topic),
            Op::Record {
                thread,
                from,
                bodies,
                forming,
            } => crate::external::record(&ctx, thread, from, bodies, forming),
            Op::SetContext { root } => crate::network_context::set(&ctx, root),
            Op::SetGateway {
                name,
                service,
                key,
                model,
            } => crate::gateways::set(&ctx, name, service, key, model),
            Op::Ask {
                thread,
                gateway,
                sealed,
            } => crate::gateways::ask(&ctx, thread, gateway, sealed).await,
            Op::SetExtensions { extensions } => crate::extensions::set(&ctx, extensions),
            Op::ChangeExtensions { add, remove } => crate::extensions::change(&ctx, add, remove),
            Op::Revise {
                path,
                source,
                reason,
                model_of,
            } => crate::prompts::revise(&ctx, path, source, reason, model_of).await,
        }
    }
}
