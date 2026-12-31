//! How whoever holds this network's links is asked what another network may copy here. The people among
//! them get a yes or a no of their own, and where nobody of flesh holds links the validators do, whose
//! vote then says yes. An agent is never asked: it reads what other networks write here, and whoever
//! writes well enough could talk a yes out of it.
use ::program::within::{Sealed, filled_by, filler, wanted_of};
use ::program::{AccountNumber, Ctx, Error, ExecCtx, Principal, QueryCtx, Reply as Wanted};
use approvals_trait::{Choice, Number, Settled, Target, ToSign};
use awaits_role::{AwaitedCall, BringTo, CallBrought, CallCame, Ends as _, Unhindered, WorkWent};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_contract::lets::network_at;
use crosspond_trait::Holder;
use identity_role::{Known, Nature, known};
use validators_role::Motion;

use super::PORT;
use crate::NetworkId;

/// Whom a request is before.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Whom {
    People(Vec<AccountNumber>),
    Validators,
}

/// A request that is before them, by its number in approvals.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Card {
    pub(crate) number: Number,
    pub(crate) whom: Whom,
}

pub(super) struct Question {
    /// What this program tells it from its others by.
    pub(super) key: String,
    pub(super) yes: Vec<u8>,
    pub(super) no: Vec<u8>,
    pub(super) why: String,
    pub(super) from: String,
}

fn is_a_person(known: Known) -> bool {
    let nature = known.kind().and_then(|kind| kind.nature());
    nature == Some(Nature::Person) && !known.revoked()
}

fn whom(ctx: &QueryCtx, holder: Holder) -> Result<Whom, Error> {
    let holders = match holder {
        Holder::Vote => Vec::new(),
        Holder::Account(account) => vec![account],
        Holder::Accounts(accounts) => accounts,
    };
    let mut people = Vec::new();
    for account in holders {
        if known(ctx, account)?.is_some_and(is_a_person) {
            people.push(account);
        }
    }
    Ok(match people.is_empty() {
        true => Whom::Validators,
        false => Whom::People(people),
    })
}

/// Puts a question before them. `voted` is an op of this program's own ([`CallBrought::to_op`]), run once
/// a vote on it is over with how it ended, which [`said_no`] reads.
pub(super) async fn ask(
    ctx: &Ctx,
    holder: Holder,
    question: Question,
    voted: BringTo,
) -> Result<Card, Error> {
    let whom = whom(ctx, holder)?;
    let number = match &whom {
        Whom::People(people) => {
            let choice = Choice {
                key: question.key,
                approve: question.yes,
                decline: question.no,
                why: question.why,
                signers: people.clone(),
                from: Some(question.from),
            };
            approvals_trait::ask(ctx, choice).await?
        }
        Whom::Validators => ask_validators(ctx, question, voted).await?,
    };
    Ok(Card { number, whom })
}

async fn ask_validators(ctx: &Ctx, question: Question, voted: BringTo) -> Result<Number, Error> {
    let voters = validators_role::voters(ctx)?;
    let mut signers: Vec<AccountNumber> = voters.iter().filter_map(|voter| voter.votes).collect();
    signers.sort_unstable();
    signers.dedup();
    let to_sign = ToSign {
        target: Target::Vote {
            role: PORT.to_owned(),
            op: question.yes,
        },
        why: question.why,
        signers,
        from: question.from,
    };
    let program = filler::<approvals_trait::Op>(ctx)?;
    let op = approvals_trait::Op::AskToSign(to_sign);
    let mut call = ctx.call_raw(
        program.clone(),
        Sealed::of::<approvals_trait::Op>(&op).bytes(),
    );
    let ticket = call.ticket()?;
    Unhindered(ctx).hold(AwaitedCall { program, ticket }, voted)?;
    abi::decode(&call.await?).map_err(::program::kernel::error_from)
}

/// Whether a vote that is over said no to `yes`. A yes ran that op, which answered the question before
/// its end comes, and a vote that passed and was refused as it ran is no answer.
pub(super) fn said_no(ctx: &ExecCtx, yes: Vec<u8>, brought: CallBrought) -> Result<bool, Error> {
    ctx.sent_by(ctx.env().role(abi::role::AWAITS)?)?;
    let CallCame::End(end) = brought.came else {
        return Ok(false);
    };
    let motion = Motion::Role {
        role: PORT.to_owned(),
        op: yes,
    };
    let passed = ctx
        .ask_role(validators_role::ask::Decision { motion })?
        .is_some();
    Ok(!passed && end.went != WorkWent::Done)
}

/// Whether the vote a question waits on runs this very yes. approvals ends that request itself once it
/// is told of the vote, and taking it back from under it would have it read as withdrawn.
pub(super) fn is_its_vote(ctx: &QueryCtx, card: Option<&Card>) -> bool {
    let of_validators = card.is_some_and(|card| card.whom == Whom::Validators);
    of_validators && ctx.env().authority().is_ok()
}

/// Takes a question off the phones it stands on, saying who answered it. A refusal there undoes nothing
/// here.
pub(super) fn over(ctx: &ExecCtx, key: String, card: &Card, yes: bool) {
    let Some(approvals) = filled_by::<approvals_trait::Op>(ctx) else {
        return;
    };
    let people = match &card.whom {
        Whom::Validators => {
            let n = card.number.get();
            ctx.emit(
                approvals,
                &approvals_contract::Op::Withdraw { n },
                Wanted::Wanted,
            );
            return;
        }
        Whom::People(people) => people,
    };
    let by = ctx.env().sender.as_ref().and_then(Principal::account);
    let settled = match by.filter(|by| people.contains(by)) {
        Some(by) if yes => Settled::Approved { by },
        Some(by) => Settled::Declined { by },
        None => Settled::TakenBack,
    };
    wanted_of(
        ctx,
        approvals,
        &approvals_trait::Op::Settle { key, settled },
    );
}

/// The page of a network on the screen of the program that keeps the links, where whoever is asked
/// reads more than the question holds.
pub(super) fn page_of(ctx: &QueryCtx, network: &NetworkId) -> Option<String> {
    let links = crosspond_trait::seated(ctx)?;
    let path = network_at(&links, network)?;
    ducklink::on_chain(&crosspond_trait::this_chain(ctx)?.authority(), &path)
}

/// One line of another network's words, as what they are: a line break in them would let it write the
/// lines of the question itself.
pub(super) fn quoted(words: &str) -> String {
    let one_line: Vec<&str> = words.split_whitespace().collect();
    one_line.join(" ").replace(['“', '”'], "\"")
}
