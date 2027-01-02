//! The program: every op and every query, each handed to its rule.

use ::program::schema::Anyone;
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, wrong_state,
};
use abi::open::Open;
use abi::{carrier, kernel};

use crate::acting::act_as;
use crate::announced::telling_who_stops;
use crate::devices::{device, devices_of, publish, retire};
use crate::rules::{
    ACCOUNTS, FOUNDER, MANAGED, NAMES, OF_FOREIGN, OF_PROGRAM, STATUSES, account, add_guard,
    add_key, add_reader_key, answers, as_now, create_uninvited, foreign, foreign_named, generation,
    hears, make_agent, narrowed, needs, of_key, profiles, read_for, reader_keys, reads_as,
    register_program, removal_agreements, remove_key, rename_program, resolve, resource,
    resource_account, resume, revoke_many, runs, set_account, set_computer, set_manager, shown,
    suspend, told, unanswered,
};
use crate::{
    AccountNumber, Answering, Change, Computer, Doing, Ground, Known, Op, Opening, PageResponse,
    Query, Refusal, Reply, WholeOp,
};

pub struct Identity;

impl Program for Identity {
    const NAME: &'static str = crate::PROGRAM;
    const FILLS: &'static [&'static str] = &[::program::abi::role::IDENTITY];
    const LANDS_AFTER: &'static [&'static str] = &["halo", "programs"];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn anyone() -> Anyone {
        Anyone {
            queries: &[
                "OfKey",
                "Generation",
                "ReadsAs",
                "Invite",
                "NodeInvite",
                "Asking",
                "AskingAnswers",
                "Opens",
            ],
            rows: Vec::new(),
        }
    }

    const ASKS: ::program::implements::Traits = ::program::asks!();
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Identity: ahead_trait, confirming_trait, deeds_trait, followed_trait
    ));

    // `programs` calls identity, so whatever identity is held to comes along with the first change that puts a
    // newer `programs` on, and one from before role names had a namespace refuses the profile for its
    // `crosspond/profile` (crates/founding/tests/updating.rs).
    const ASKS_WHERE_KNOWN: &'static [&'static str] = &[profile_trait::NAME];

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        crate::rules::init(ctx, params)?;
        crate::stand_ins::lend_those_brought(ctx, None)?;
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let joins = matches!(
            op,
            Op::Create { .. }
                | Op::CreateInvited { .. }
                | Op::AddKey { .. }
                | Op::AddKeyInvited { .. }
                | Op::AskToJoin { .. }
                | Op::StopAsking { .. }
        );
        if !joins {
            ctx.signed_by_an_account()?;
            crate::guards::wanted(ctx, &op)?;
        }
        match op {
            Op::Create { name, scheme } => create_uninvited(ctx, name, scheme),
            Op::MakeAgent {
                name,
                manager,
                changes,
            } => make_agent(ctx, name, manager, changes),
            Op::CreateAgent { name } => make_agent(ctx, name, None, Vec::new()),
            Op::AddKey {
                scheme,
                label,
                consent,
            } => add_key(ctx, scheme, label, consent),
            Op::RemoveKey { account, key } => remove_key(ctx, account, &key),
            Op::AddGuard {
                scheme,
                label,
                consent,
                beside,
            } => add_guard(ctx, scheme, label, consent, beside),
            Op::SetGuards { keys, guards } => crate::guards::set(ctx, keys, guards),
            Op::SetAccount { account, changes } => set_account(ctx, account, changes),
            Op::SetName { account, name } => set_account(ctx, account, vec![Change::Name(name)]),
            Op::SetProfile {
                account,
                avatar,
                bio,
            } => {
                let changes = vec![Change::Avatar(avatar), Change::Bio(bio)];
                set_account(ctx, account, changes)
            }
            Op::SetAvatar { account, avatar } => {
                set_account(ctx, account, vec![Change::Avatar(avatar)])
            }
            Op::SetBio { account, bio } => set_account(ctx, account, vec![Change::Bio(bio)]),
            Op::SetLook {
                account,
                look,
                picture,
            } => set_account(ctx, account, vec![Change::Look { look, picture }]),
            Op::Pause { account, paused } => pause(ctx, account, paused),
            Op::Suspend { account } => pause(ctx, account, true),
            Op::Resume { account } => pause(ctx, account, false),
            Op::Revoke { account } => revoke_all(ctx, vec![account]),
            Op::SetOwnership { account, ownership } => {
                let answers = Answering::Whole(ownership);
                set_account(ctx, account, vec![Change::Answers(answers)])
            }
            Op::AnswerParty {
                account,
                party,
                answered,
            } => {
                let answers = Answering::One { party, answered };
                set_account(ctx, account, vec![Change::Answers(answers)])
            }
            Op::NarrowTo { account, party } => {
                let answers = Answering::NarrowedTo(party);
                set_account(ctx, account, vec![Change::Answers(answers)])
            }
            Op::SetScript { account, script } => {
                set_account(ctx, account, vec![Change::Script(script)])
            }
            Op::SetManager { account, manager } => set_manager(ctx, account, manager),
            Op::SetStatus { account, text } => {
                set_account(ctx, account, vec![Change::Status(text)])
            }
            Op::RevokeMany { accounts } => revoke_all(ctx, accounts),
            Op::AddReaderKey {
                account,
                scheme,
                key,
                label,
            } => add_reader_key(ctx, account, scheme, key, label),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Foreign {
                link,
                account,
                name,
            } => foreign(ctx, link, account, name),
            Op::PublishDeviceEntry {
                kind,
                program,
                agreement_key,
                mls_signature_key,
                signature,
            } => publish(
                ctx,
                kind,
                program,
                agreement_key,
                mls_signature_key,
                signature,
            ),
            Op::RetireDeviceEntry { program } => retire(ctx, program),
            Op::ForeignCard {
                link,
                account,
                card,
            } => {
                let pictured = card.avatar.is_some();
                let card = crate::Crossing::from(card).into();
                crate::rules::crossed(ctx, link, account, card, pictured)
            }
            Op::Crossed {
                link,
                account,
                card,
                pictured,
            } => crate::rules::crossed(ctx, link, account, card, pictured),
            Op::Recrossed {
                link,
                account,
                card,
                pictured,
            } => crate::rules::recrossed(ctx, link, account, card, pictured),
            Op::FoundDeviceGroup {
                program,
                generation,
                chain,
            } => crate::groups::found(ctx, program, generation, chain),
            Op::CommitDeviceGroup {
                program,
                commit,
                welcome,
                chain,
            } => crate::groups::commit(ctx, program, commit, welcome, chain),
            Op::PublishDeviceKeyPackages {
                program,
                key_packages,
                last_resort,
            } => crate::groups::publish_key_packages(ctx, program, key_packages, last_resort),
            Op::SetAccountMlsKey {
                program,
                generation,
                epoch,
                mls_signature_key,
                sealed,
            } => crate::groups::set_account_key(
                ctx,
                program,
                generation,
                epoch,
                mls_signature_key,
                sealed,
            ),
            Op::ShareSecret {
                program,
                name,
                generation,
                epoch,
                sealed,
            } => crate::groups::share_secret(ctx, program, name, generation, epoch, sealed),
            Op::Invite { key } => crate::invites::invite(ctx, key),
            Op::InviteFor { key, minutes } => crate::invites::invite_for(ctx, key, minutes),
            Op::InviteNode { key, owner } => crate::invites::invite_node(ctx, key, owner),
            Op::WithdrawInvite { key } => crate::invites::withdraw(ctx, key),
            Op::SetEphemeralKey { key, opens } => crate::ephemeral::set(ctx, key, opens),
            Op::AddEphemeralKey {
                key,
                place,
                rights,
                until,
                proof,
            } => {
                let opens = Opening {
                    place,
                    rights,
                    until,
                    proof,
                };
                crate::ephemeral::set(ctx, key, Some(opens))
            }
            Op::RemoveEphemeralKey { key } => crate::ephemeral::set(ctx, key, None),
            Op::CreateInvited {
                name,
                scheme,
                invite,
                proof,
            } => crate::invites::create_invited(ctx, name, scheme, invite, proof),
            Op::AddKeyInvited {
                scheme,
                label,
                consent,
                invite,
                proof,
            } => crate::invites::add_key_invited(ctx, scheme, label, consent, invite, proof),
            Op::SetComputer { key, to } => {
                let managed = set_computer(ctx, key, to)?;
                ctx.set_return_data(abi::encode(&managed));
                Ok(())
            }
            Op::NodeAccount { key, active } => {
                let to = match active {
                    true => Computer::Acts,
                    false => Computer::Stopped,
                };
                let managed = set_computer(ctx, key, to)?;
                ctx.set_return_data(abi::encode(&managed));
                Ok(())
            }
            Op::NodeInvited {
                key,
                name,
                invite,
                proof,
            } => {
                let to = Computer::Invited {
                    name,
                    invite,
                    proof,
                };
                set_computer(ctx, key, to).map(drop)
            }
            Op::ResourceAccount { kind, id, name } => resource_account(ctx, kind, id, name),
            Op::PublishRecoveryKey {
                scheme,
                sealing_key,
            } => crate::recovery::publish(ctx, scheme, sealing_key),
            Op::SealToRecoveryKey {
                key,
                program,
                generation,
                epoch,
                sealed,
            } => crate::recovery::seal(ctx, key, program, generation, epoch, sealed),
            Op::AskToJoin { scheme, hello } => crate::asking::ask(ctx, scheme, hello),
            Op::StopAsking { request } => crate::asking::stop(ctx, request),
            Op::AnswerAsking {
                request,
                hello,
                sealed,
            } => crate::asking::answer(ctx, request, hello, sealed),
            Op::Block { account, blocked } => crate::blocks::block(ctx, account, blocked),
            Op::SetStandIns { faces } => crate::stand_ins::set(ctx, faces),
            Op::Entrust {
                to,
                managed_by,
                ops,
            } => crate::entrusted::entrust(ctx, to, managed_by, ops),
            Op::TakeBack { to, ops } => crate::entrusted::take_back(ctx, to, ops),
            Op::GiveBack { account, ops } => crate::entrusted::give_back(ctx, account, ops),
            Op::UseEntrusted { account, by, op } => {
                let on = crate::acting::do_its_own(ctx, account, by, op)?;
                ctx.set_return_data(abi::encode(&on.is_some()));
                Ok(())
            }
            Op::AgreeAhead { others } => crate::agreed::agree_ahead(ctx, others),
            Op::AgreeAheadTo { by } => crate::agreed::agree_ahead_to(ctx, by),
            Op::AskMeAgain => crate::agreed::ask_me_again(ctx),
            Op::ActAs { .. } | Op::ActFor { .. } | Op::DoAgreed { .. } => Err(wrong_state(
                "an op sent as a person waits for the answer of the program it goes to",
            )),
        }
    }

    fn access(ctx: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        match crate::operators::may_send(ctx, op)? {
            true => Ok(Vec::new()),
            false => Ok(needs(op)),
        }
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<::program::Resource, Error> {
        resource(ctx, key)
    }

    fn reply(_: &ExecCtx, _: &MessageId, _told: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        NAMES.follow(ctx, from, to)
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Identity(kernel::identity::Ask::RegisterProgram { program }) => {
                register_program(ctx, program)
            }
            kernel::Ask::Identity(kernel::identity::Ask::RenameProgram { from, to }) => {
                rename_program(ctx, from, to)
            }
            other => Err(::program::kernel_unasked(&other)),
        }
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        let account = match read {
            kernel::Read::Identity(kernel::identity::Read::Account(key)) => of_key(ctx, &key)?,
            kernel::Read::Identity(kernel::identity::Read::OfProgram(program)) => {
                OF_PROGRAM.get(ctx, &program)?
            }
            kernel::Read::Identity(kernel::identity::Read::Runs { program, account }) => {
                match crate::entrusted::sends_as(ctx, &program, account)? {
                    true => Some(account),
                    false => runs(ctx, &program, account)?,
                }
            }
            other => return Err(::program::kernel_unasked(&other)),
        };
        Ok(abi::encode(&kernel::identity::Reply::Account(account)))
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        use carrier::identity::{Answer, Read};
        if let carrier::Read::Identity(Read::Invite(key)) = read {
            let made = crate::invites::maker(ctx, &key)?;
            return Ok(carrier::Answer::Identity(Answer::Invited(made)));
        }
        let account = match read {
            carrier::Read::Identity(Read::Account(key)) => of_key(ctx, &key)?,
            carrier::Read::Identity(Read::ReadsAs(key)) => reads_as(ctx, &key)?,
            carrier::Read::Identity(Read::OfProgram(program)) => OF_PROGRAM.get(ctx, &program)?,
            carrier::Read::Identity(Read::OfForeign { link, account }) => {
                OF_FOREIGN.get(ctx, &(link, account))?
            }
            other => return Err(::program::carrier_unasked(&other)),
        };
        Ok(carrier::Answer::Identity(Answer::Account(account)))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::OfKey { key } => Reply::Number(of_key(ctx, &key)?),
            Query::OfProgram { program } => Reply::Number(OF_PROGRAM.get(ctx, &program)?),
            Query::Profile { number } => {
                Reply::Profile(shown(ctx, number)?.map(|account| account.profile()))
            }
            Query::Profiles { after, limit } => profiles(ctx, after, limit)?,
            Query::Runs { program, account } => Reply::Number(runs(ctx, &program, account)?),
            Query::Get { number } => Reply::Account(shown(ctx, number)?),
            Query::Generation { key } => Reply::Generation(generation(ctx, &key)?),
            Query::Resolve { references } => Reply::Resolved(
                references
                    .iter()
                    .map(|reference| resolve(ctx, reference))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Query::List { page } => {
                let held = ACCOUNTS.range(ctx, &page)?;
                Reply::Accounts(held.try_map(|(_, account)| told(ctx, as_now(ctx, account)?))?)
            }
            Query::Managed { by, page } => Reply::Accounts(
                MANAGED
                    .range_of(ctx, &by, &page)?
                    .try_map(|(_, number)| told(ctx, account(ctx, number)?))?,
            ),
            Query::Answers { account } => Reply::Answers(answers(ctx, account)?),
            Query::Hears { account, from } => Reply::Hears(hears(ctx, account, from)?),
            Query::Narrowed { page } => Reply::Narrowed(narrowed(ctx, &page)?),
            Query::Status { account } => Reply::Status(STATUSES.get(ctx, &account)?),
            Query::Statuses { page } => {
                let stated = |(account, status)| Open::of(&crate::Stated { account, status });
                Reply::Statuses(STATUSES.range(ctx, &page)?.map(stated))
            }
            Query::RemovalAgreements { account } => {
                Reply::RemovalAgreements(removal_agreements(ctx, account)?)
            }
            Query::ReadsAs { key } => Reply::Number(reads_as(ctx, &key)?),
            Query::ReaderKeys { account, page } => {
                Reply::ReaderKeys(reader_keys(ctx, account, &page)?)
            }
            Query::OfForeign { link, account } => {
                Reply::Number(OF_FOREIGN.get(ctx, &(link, account))?)
            }
            Query::ForeignNamed {
                link,
                name,
                after,
                limit,
            } => foreign_named(ctx, link, name, after, limit)?,
            Query::Device { key } => Reply::Device(device(ctx, &key)?),
            Query::Devices { account, page } => Reply::Devices(devices_of(ctx, account, &page)?),
            Query::Founder => Reply::Number(FOUNDER.get(ctx)?),
            Query::FirstAccountOf { key } => {
                Reply::Number(crate::rules::first_account_of(ctx, &key)?)
            }
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    account_label(ctx, path)
                })?)
            }
            Query::LinksFound(ask) => {
                Reply::LinksFound(::store::found::answer(ctx, ask, |typed, page| {
                    crate::finding::links(ctx, typed, page)
                })?)
            }
            Query::Crossing { number } => Reply::Crossing(crate::rules::crossing(ctx, number)?),
            Query::Being { number } => Reply::Being(crate::rules::being(ctx, number)?),
            Query::HomeCard { number } => Reply::HomeCard(crate::rules::home_card(ctx, number)?),
            Query::DeviceGroup { program, account } => {
                Reply::DeviceGroup(crate::groups::device_group(ctx, &program, account)?)
            }
            Query::AccountLeaves {
                program,
                accounts,
                device,
            } => Reply::AccountLeaves(crate::groups::account_leaves(
                ctx, &program, &accounts, &device,
            )?),
            Query::DeviceGroupCommits {
                program,
                account,
                generation,
                from,
                limit,
            } => Reply::Sealed(crate::groups::commits(
                ctx, &program, account, generation, from, limit,
            )?),
            Query::DeviceGroupWelcome {
                program,
                account,
                generation,
                epoch,
            } => Reply::Welcome(crate::groups::welcome(
                ctx, &program, account, generation, epoch,
            )?),
            Query::DeviceKeyPackages { program, devices } => {
                Reply::KeyPackages(crate::groups::key_packages(ctx, &program, &devices)?)
            }
            Query::DeviceGroupChain {
                program,
                account,
                generation,
                from,
                limit,
            } => Reply::Sealed(crate::groups::chain(
                ctx, &program, account, generation, from, limit,
            )?),
            Query::SharedSecret {
                program,
                account,
                name,
            } => Reply::SharedSecret(crate::groups::shared_secret(ctx, &program, account, name)?),
            Query::SharedSecrets {
                program,
                account,
                names,
            } => {
                let secret = |name| crate::groups::shared_secret(ctx, &program, account, name);
                let secrets: Result<_, Error> = names.into_iter().map(secret).collect();
                Reply::SharedSecrets(secrets?)
            }
            Query::Departed { account } => {
                Reply::Departed(crate::groups::departed_of(ctx, account)?)
            }
            Query::Faces { accounts } => Reply::Faces(crate::finding::faces(ctx, &accounts)?),
            Query::Named {
                starts,
                programs,
                page,
            } => found(crate::finding::found(ctx, &starts, programs, page)?),
            Query::RunBy { program, page } => {
                let run = crate::finding::run_by(ctx, &program, &page)?;
                found(crate::finding::told(ctx, run)?)
            }
            Query::Among { sort, page } => {
                let among = crate::finding::among(ctx, sort, &page)?;
                found(crate::finding::told(ctx, among)?)
            }
            Query::Count { sort } => Reply::Count(crate::finding::count(ctx, sort)?),
            Query::StandIns { page } => Reply::StandIns(crate::stand_ins::listed(ctx, &page)?),
            Query::Departures { accounts } => {
                Reply::Departures(crate::groups::departures(ctx, &accounts)?)
            }
            Query::Invite { key } => Reply::Number(crate::invites::maker(ctx, &key)?),
            Query::Invites { maker, page } => {
                Reply::Invites(crate::invites::unused(ctx, maker, &page)?.map(|invite| invite.key))
            }
            Query::UnusedInvites { maker, page } => {
                let unused = crate::invites::unused(ctx, maker, &page)?;
                Reply::UnusedInvites(unused.map(|invite| Open::of(&invite)).into())
            }
            Query::UnusedInvite { key } => {
                let unused = crate::invites::nobody_used(ctx, key)?;
                Reply::UnusedInvite(unused.map(|invite| Open::of(&invite)))
            }
            Query::DeviceEntry { key, program } => {
                Reply::Device(crate::devices::entry_of(ctx, &key, &program)?)
            }
            Query::DeviceEntries {
                account,
                program,
                page,
            } => Reply::Devices(crate::devices::entries_of(ctx, account, &program, &page)?),
            Query::RecoveryKeys { account, page } => {
                Reply::RecoveryKeys(crate::recovery::keys(ctx, account, &page)?)
            }
            Query::RecoveryKeysToSeal {
                program,
                account,
                page,
            } => Reply::RecoveryKeys(crate::recovery::to_seal(ctx, program, account, &page)?),
            Query::RecoverySeals { key, page } => {
                Reply::RecoverySeals(crate::recovery::seals(ctx, key, &page)?)
            }
            Query::Asking { place } => Reply::Asking(crate::asking::at(ctx, place)?),
            Query::AskingAnswers {
                request,
                from,
                limit,
            } => Reply::AskingAnswers(crate::asking::answers(ctx, request, from, limit)?),
            Query::Acts { account, key } => Reply::Acts(crate::devices::acting(ctx, account, key)?),
            Query::Blocks { pairs } => Reply::Blocks(crate::blocks::hold(ctx, &pairs)),
            Query::Blocked { by, page } => Reply::Blocked(crate::blocks::made_by(ctx, by, &page)?),
            Query::Operates { account } => {
                Reply::Operates(crate::operators::operates(ctx, account)?)
            }
            Query::Operators { page } => Reply::Operators(crate::operators::operators(ctx, page)?),
            Query::Standings { accounts } => Reply::Standings(
                accounts
                    .into_iter()
                    .map(|number| crate::rules::standing(ctx, number))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Query::OfResource { program, kind, id } => {
                Reply::Number(crate::rules::of_resource(ctx, &program, kind, id)?)
            }
            Query::BoundTo { account } => Reply::BoundTo(crate::rules::bound_to(ctx, account)?),
            Query::ActsFor { account, any_of } => {
                Reply::ActsFor(crate::rules::acts_for(ctx, account, &any_of)?)
            }
            Query::NodeInvite { key } => Reply::NodeInvite(
                crate::invites::node_invite(ctx, &key)?.map(|made| Open::of(&made)),
            ),
            Query::LastLeft { program, keys } => {
                Reply::LastLeft(crate::groups::last_left(ctx, &program, keys)?)
            }
            Query::Entrusted { account, page } => {
                Reply::Entrusted(crate::entrusted::entrusted(ctx, account, &page)?)
            }
            Query::EntrustedTo { to, page } => {
                Reply::Entrusted(crate::entrusted::entrusted_to(ctx, to, &page)?)
            }
            Query::MayActFor { by, op, accounts } => {
                Reply::MayActFor(crate::entrusted::may_act_for(ctx, by, &op, accounts)?)
            }
            Query::DoneFor { account, page } => {
                Reply::DoneFor(crate::entrusted::done_for(ctx, account, &page)?)
            }
            Query::SentBy { ticket } => {
                let done = crate::entrusted::carried_by(ctx, ticket)?;
                Reply::Number(done.map(|done| done.by))
            }
            Query::HadSent { ops } => Reply::Sent(crate::entrusted::had_sent(ctx, ops)?),
            Query::AgreedAhead { account } => {
                Reply::AgreedAhead(crate::agreed::agreed_ahead(ctx, account)?)
            }
            Query::AgreedTo { by, accounts } => {
                Reply::MayActFor(crate::agreed::agreed_to(ctx, by, accounts)?)
            }
            Query::ToName { under } => {
                let agents = crate::rules::agents_under(ctx, &under)?;
                Reply::MayActFor(agents.into_iter().collect())
            }
            Query::EphemeralKey { key } => Reply::EphemeralKey(crate::ephemeral::key(ctx, key)?),
            Query::Opens { key } => Reply::Opens(crate::ephemeral::opens(ctx, key)?),
            Query::EphemeralKeys { place, page } => {
                Reply::EphemeralKeys(crate::ephemeral::keys(ctx, place, &page)?.into())
            }
            Query::ShownOutside { place } => {
                Reply::ShownOutside(crate::ephemeral::shown_outside(ctx, place)?)
            }
            Query::KeysGone { accounts } => {
                Reply::KeysGone(crate::devices::keys_gone(ctx, &accounts)?)
            }
            Query::Guards { account, page } => {
                Reply::Guards(crate::guards::of(ctx, account, &page)?)
            }
            Query::MayCount { account, key } => {
                Reply::MayCount(crate::guards::may_count(ctx, account, &key)?)
            }
            Query::Who { are } => Reply::Known(crate::finding::who(ctx, &are)?),
            Query::Find { which, page } => Reply::Listed(crate::finding::find(ctx, which, page)?),
            Query::ActsAs { among, on } => Reply::MayActFor(match on {
                Ground::Under(by) => crate::rules::acts_as(ctx, by, among)?,
                Ground::Entrusted { by, op } => crate::entrusted::may_act_for(ctx, by, &op, among)?,
                Ground::Agreed(by) => crate::agreed::agreed_to(ctx, by, among)?,
                Ground::Key { key, since } => crate::devices::acted_since(ctx, &key, since, among)?,
            }),
            Query::ReadFor { asker } => Reply::ReadFor(Open::of(&read_for(ctx, asker)?)),
            Query::DoneBy { ops } => Reply::Sent(crate::entrusted::done_by(ctx, ops)?),
            Query::Refuses { pairs, why } => Reply::Refuses(match why {
                Refusal::Blocked => crate::blocks::hold(ctx, &pairs),
                Refusal::Unanswered => unanswered(ctx, &pairs)?,
            }),
        })
    }
}

impl Awaiting for Identity {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::ActAs { account, by, what } => {
                ctx.signed_by_an_account()?;
                let acted = act_as(&ctx, account, by, what).await?;
                ctx.set_return_data(abi::encode(&acted));
                Ok(())
            }
            Op::ActFor {
                account,
                program,
                op,
            } => {
                ctx.signed_by_an_account()?;
                let what = Doing::Ops(vec![WholeOp { program, op }]);
                let acted = act_as(&ctx, account, None, what).await?;
                let answer = acted.answers.into_iter().next().unwrap_or_default();
                ctx.set_return_data(abi::encode(&answer));
                Ok(())
            }
            Op::DoAgreed { account, by, ops } => {
                ctx.signed_by_an_account()?;
                act_as(&ctx, account, Some(by), Doing::Ops(ops))
                    .await
                    .map(drop)
            }
            op => <Identity as Program>::execute(&ctx, op),
        }
    }
}

fn pause(ctx: &ExecCtx, account: AccountNumber, paused: bool) -> Result<(), Error> {
    telling_who_stops(ctx, vec![account], || match paused {
        true => suspend(ctx, account),
        false => resume(ctx, account),
    })
}

fn revoke_all(ctx: &ExecCtx, accounts: Vec<AccountNumber>) -> Result<(), Error> {
    telling_who_stops(ctx, accounts.clone(), || revoke_many(ctx, accounts))
}

fn found(accounts: PageResponse<Known>) -> Reply {
    Reply::Found(accounts.filter_map(crate::finding::face).into())
}

fn account_label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let [number] = path else {
        return Ok(None);
    };
    let Ok(number) = number.parse::<u64>() else {
        return Ok(None);
    };
    let account = ACCOUNTS.get(ctx, &number)?;
    let called = account.map(|account| crate::finding::called(ctx, &account));
    called.transpose()
}
