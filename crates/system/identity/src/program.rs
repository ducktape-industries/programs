//! The program: every op and every query, each handed to its rule.

use ::program::schema::Anyone;
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, wrong_state,
};
use abi::open::Open;
use abi::{carrier, kernel};

use crate::announced::telling_who_stops;
use crate::devices::{device, devices_of, publish, retire};
use crate::rules::{
    ACCOUNTS, FOUNDER, MANAGED, NAMES, OF_FOREIGN, OF_PROGRAM, STATUSES, account, add_guard,
    add_key, add_reader_key, answer_party, answers, as_now, create_agent, create_uninvited,
    foreign, foreign_named, generation, hears, narrow_to, narrowed, needs, of_key, profiles,
    reader_keys, reads_as, register_program, removal_agreements, remove_key, rename_program,
    resolve, resource, resource_account, resume, revoke, revoke_many, runs, set_avatar, set_bio,
    set_look, set_manager, set_name, set_ownership, set_profile, set_script, set_status, shown,
    suspend, told,
};
use crate::{Op, Query, Reply};

pub struct Identity;

impl Program for Identity {
    const NAME: &'static str = crate::PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Identity: ahead_trait, confirming_trait));
    const FILLS: &'static [&'static str] = &[::program::abi::role::IDENTITY];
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

    // `programs` calls identity, so whatever identity is held to comes along with the first change that puts a
    // newer `programs` on, and one from before role names had a namespace refuses the profile for its
    // `crosspond/profile` (crates/sdk/founding/tests/updating.rs).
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
            Op::CreateAgent { name } => create_agent(ctx, name),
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
            Op::SetName { account, name } => set_name(ctx, account, name),
            Op::SetProfile {
                account,
                avatar,
                bio,
            } => set_profile(ctx, account, avatar, bio),
            Op::SetAvatar { account, avatar } => set_avatar(ctx, account, avatar),
            Op::SetBio { account, bio } => set_bio(ctx, account, bio),
            Op::SetLook {
                account,
                look,
                picture,
            } => set_look(ctx, account, look, picture),
            Op::Suspend { account } => {
                telling_who_stops(ctx, vec![account], || suspend(ctx, account))
            }
            Op::Resume { account } => {
                telling_who_stops(ctx, vec![account], || resume(ctx, account))
            }
            Op::Revoke { account } => {
                telling_who_stops(ctx, vec![account], || revoke(ctx, account))
            }
            Op::SetOwnership { account, ownership } => set_ownership(ctx, account, ownership),
            Op::AnswerParty {
                account,
                party,
                answered,
            } => answer_party(ctx, account, party, answered),
            Op::NarrowTo { account, party } => narrow_to(ctx, account, party),
            Op::SetScript { account, script } => set_script(ctx, account, script),
            Op::SetManager { account, manager } => set_manager(ctx, account, manager),
            Op::SetStatus { account, text } => set_status(ctx, account, text),
            Op::RevokeMany { accounts } => {
                telling_who_stops(ctx, accounts.clone(), || revoke_many(ctx, accounts))
            }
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
            Op::InviteNode { key, owner } => crate::invites::invite_node(ctx, key, owner),
            Op::WithdrawInvite { key } => crate::invites::withdraw(ctx, key),
            Op::AddEphemeralKey {
                key,
                place,
                rights,
                until,
                proof,
            } => crate::ephemeral::add(ctx, key, place, rights, until, proof),
            Op::RemoveEphemeralKey { key } => crate::ephemeral::remove(ctx, key),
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
            Op::NodeAccount { key, active } => crate::rules::node_account(ctx, key, active),
            Op::NodeInvited {
                key,
                name,
                invite,
                proof,
            } => crate::rules::node_invited(ctx, key, name, invite, proof),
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
                crate::entrusted::use_entrusted(ctx, account, by, op)
            }
            Op::AgreeAhead { others } => crate::agreed::agree_ahead(ctx, others),
            Op::AgreeAheadTo { by } => crate::agreed::agree_ahead_to(ctx, by),
            Op::AskMeAgain => crate::agreed::ask_me_again(ctx),
            Op::ActFor { .. } | Op::DoAgreed { .. } => Err(wrong_state(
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
            Query::Departed { account } => {
                Reply::Departed(crate::groups::departed_of(ctx, account)?)
            }
            Query::Faces { accounts } => Reply::Faces(crate::finding::faces(ctx, &accounts)?),
            Query::Named {
                starts,
                programs,
                page,
            } => Reply::Found(crate::finding::named(ctx, &starts, programs, page)?.into()),
            Query::RunBy { program, page } => {
                Reply::Found(crate::finding::run_by(ctx, &program, &page)?.into())
            }
            Query::Among { sort, page } => {
                Reply::Found(crate::finding::among(ctx, sort, &page)?.into())
            }
            Query::Count { sort } => Reply::Count(crate::finding::count(ctx, sort)?),
            Query::StandIns { page } => Reply::StandIns(crate::stand_ins::listed(ctx, &page)?),
            Query::Departures { accounts } => {
                Reply::Departures(crate::groups::departures(ctx, &accounts)?)
            }
            Query::Invite { key } => Reply::Number(crate::invites::maker(ctx, &key)?),
            Query::Invites { maker, page } => {
                Reply::Invites(crate::invites::made_by(ctx, maker, &page)?)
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
            Query::SentBy { ticket } => Reply::Number(crate::entrusted::had_it_sent(ctx, ticket)?),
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
        })
    }
}

impl Awaiting for Identity {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::ActFor {
                account,
                program,
                op,
            } => {
                ctx.signed_by_an_account()?;
                crate::guards::by_one(&ctx)?;
                crate::entrusted::act_for(&ctx, account, program, op).await
            }
            Op::DoAgreed { account, by, ops } => {
                ctx.signed_by_an_account()?;
                crate::agreed::do_agreed(&ctx, account, by, ops).await
            }
            op => <Identity as Program>::execute(&ctx, op),
        }
    }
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
