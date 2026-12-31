// The rules: who enrolls and leaves, who votes for which validator, what a validators' vote
// enacts, the last validator kept seated, and no more members than the cap: what founding set,
// until the vote moves it.
use std::collections::{BTreeMap, BTreeSet};

use ::program::kernel::error_from;
use ::program::{
    AccountNumber, Ctx, Error, ExecCtx, Principal, ProgramId, QueryCtx, Reply, Scheme, capacity,
    corrupt, decoded, invalid, not_found, unauthorized, wrong_state,
};
use abi::kernel::validators::{
    BLOCK_TIME_MS, LIMITS, Limits, MAX_MEMBERS, PREPARATION_BYTES, PREPARATION_MEMORY,
};
use abi::open::{Later, Open};
use abi::version::Version;
use awaits_role::{AwaitedCall, BringTo, Ending, Ends as _, Unhindered, WorkEnd};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::{agreed_to, by_guard, guarded, had_it_sent, may_count};
use scheduler_role::run_apart;
use store::{Item, Map, PageRequest, PageResponse, Set};
use valset_contract::{VoteCame, counts, may_be_away};

use crate::askers::Came;
use crate::schedule::next_epoch;
use crate::stands::{admissible, can_pass};
use crate::together::{changed, is_covered, not_taken, sends_on, takes_the_place_of};
use crate::voters::{Seat, seat_of, voted_for};
use crate::{
    Ballot, Decision, Genesis, INVITE_NAMESPACE, Invite, Membership, Motion, Op, Outcome, PROGRAM,
    Passed, Pending, QueryPolicy, Role, Runs, Setting, Voted, Waiting, WebUpdate, followed, ready,
    seating, turns,
};

pub(crate) const MEMBERS: Map<Vec<u8>, Membership> = Map::new(validators_role::COMPUTERS);
pub(crate) const CAP: Item<u32> = Item::new("cap");
pub(crate) const SPENDING: Item<Moving<Option<Limits>>> = Item::new("limits");
pub(crate) const BLOCK_TIME: Item<Moving<Option<u64>>> = Item::new("block_time");
pub(crate) const PREPARATION: Item<Moving<Option<u64>>> = Item::new("preparation_memory");
pub(crate) const DOOR: Item<bool> = Item::new("door");
pub(crate) const QUERIES: Item<QueryPolicy> = Item::new("queries");
pub(crate) const SPENT: Set<Vec<u8>> = Set::new("spent/");
pub(crate) const VOTES: Map<Vec<u8>, Vec<Vec<u8>>> = Map::new("votes/");
pub(crate) const SENT: Map<u64, Motion> = Map::new("sent/");
pub(crate) const DECIDED: Map<Vec<u8>, Decision> = Map::new("decided/");
pub(crate) const DROPPED: Set<Vec<u8>> = Set::new("dropped/");
/// The time of the last block that moved a motion.
pub(crate) const MOVED: Map<Vec<u8>, u64> = Map::new("moved/");
pub(crate) const HALOLESS: Set<Vec<u8>> = Set::new("haloless/");
pub(crate) const SPEAKS: Map<Vec<u8>, Vec<String>> = Map::new("speaks/");
pub(crate) const RUNS: Map<Vec<u8>, Open<Runs>> = Map::new("runs/");

/// Whose signatures the blocks before `until` carry, kept as the first seat of that epoch changes.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Stood {
    pub(crate) validators: Vec<Vec<u8>>,
    pub(crate) until: u64,
}

pub(crate) const STOOD: Item<Stood> = Item::new("stood");

/// What a vote moves as an epoch opens, `next` over `now` from the block it begins at.
#[derive(Default, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Moving<T> {
    pub(crate) now: T,
    pub(crate) next: Option<(T, u64)>,
}

impl<T: Copy> Moving<T> {
    fn founded(now: T) -> Moving<T> {
        Moving { now, next: None }
    }

    fn at(self, height: u64) -> Moving<T> {
        match self.next {
            Some((now, from)) if from <= height => Moving::founded(now),
            _ => self,
        }
    }

    fn then(self, value: T, from: u64) -> Moving<T> {
        Moving {
            now: self.now,
            next: Some((value, from)),
        }
    }

    pub(crate) fn stands(&self) -> T {
        self.next.map_or(self.now, |(next, _)| next)
    }
}

type Declarations = Vec<(Vec<u8>, Vec<String>)>;
const KEY_LEN: usize = 32;

pub(crate) fn init(ctx: &ExecCtx, genesis: Genesis) -> Result<(), Error> {
    capped(genesis.member_cap)?;
    CAP.put(ctx, &genesis.member_cap);
    QUERIES.put(ctx, &genesis.queries);
    for member in genesis.validators {
        reached(&member.halo)?.mark(ctx, &member.key);
        let membership = Membership {
            key: member.key,
            address: member.address,
            halo: member.halo,
            role: Role::Validator,
        };
        fits(ctx, &membership.key)?;
        MEMBERS.put(ctx, &membership.key, &membership);
    }
    Ok(())
}

pub(crate) fn found_on(ctx: &ExecCtx, settings: &BTreeMap<String, Vec<u8>>) -> Result<(), Error> {
    if let Some(limits) = settings.get(LIMITS) {
        let now = decoded::<Option<Limits>>(PROGRAM, "Limits", limits)?;
        seats_agree_under(ctx, now)?;
        SPENDING.put(ctx, &Moving::founded(now));
    }
    if let Some(millis) = settings.get(BLOCK_TIME_MS) {
        let now = decoded::<u64>(PROGRAM, "BlockTime", millis)?;
        BLOCK_TIME.put(ctx, &Moving::founded(Some(now)));
    }
    Ok(())
}

pub(crate) fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    let by_a_members_node = matches!(
        op,
        Op::Enroll { .. }
            | Op::Leave
            | Op::Vote(_)
            | Op::VoteSince { .. }
            | Op::Unvote(_)
            | Op::TellAsked { after: None }
            | Op::SetHalo { .. }
            | Op::ClearHalo
            | Op::Declare { .. }
            | Op::WithdrawInvite { .. }
    );
    if !by_a_members_node {
        ctx.signed_by_an_account()?;
    }
    wants_a_guard(ctx, &op)?;
    let signer = ctx
        .env()
        .signer()
        .map_err(|refused| asked_of_the_voters(ctx, &op, refused));
    let moves_votes = matches!(
        op,
        Op::Leave
            | Op::Vote(_)
            | Op::VoteSince { .. }
            | Op::Unvote(_)
            | Op::TellAsked { after: None }
            | Op::TakenOut { .. }
    );
    match op {
        Op::Enroll {
            address,
            halo,
            invite,
        } => enroll(ctx, signer?, address, halo, invite),
        Op::Leave => leave(ctx, signer?),
        Op::TakenOut { key } => taken_out(ctx, key),
        Op::Vote(motion) => vote(ctx, &word(ctx, signer)?, motion),
        Op::VoteSince { motion, since } => vote_since(ctx, &word(ctx, signer)?, motion, since),
        Op::Unvote(motion) => unvote(ctx, signer?, motion),
        Op::SetHalo { halo } => set_halo(ctx, signer?, halo),
        Op::ClearHalo => clear_halo(ctx, signer?),
        Op::Declare { speaks } => declare(ctx, signer?, speaks),
        Op::WithdrawInvite { nonce } => withdraw_invite(ctx, &signer?, &nonce),
        Op::Ask { motion, note } => crate::asked::ask(ctx, motion, note, None),
        Op::AskFrom { motion, note, from } => {
            let from = crate::askers::place_of(ctx, &from)?;
            crate::asked::ask(ctx, motion, note, Some(from))
        }
        Op::Propose { motion, note, from } => {
            let from = from.map(|from| crate::askers::place_of(ctx, &from));
            crate::asked::ask(ctx, motion, note, from.transpose()?)
        }
        Op::Decline(motion) => crate::asked::decline(ctx, &motion),
        Op::TellAsked { after: None } => votes_for_someone(ctx, signer?),
        Op::CarryOn => crate::upgrade::carry_on(ctx),
        Op::Carry { .. }
        | Op::Lapse
        | Op::Tell
        | Op::TellAsked { after: Some(_) }
        | Op::ReplaceAsked { .. }
        | Op::CarryTogether(_)
        | Op::TellPassed { .. }
        | Op::TellAskers { .. }
        | Op::TellEnded { .. }
        | Op::EndedTold { .. }
        | Op::CastEntrusted { .. }
        | Op::CastRefused { .. }
        | Op::Begun
        | Op::EpochOpened => Err(not_its_own()),
    }?;
    if moves_votes {
        crate::notices::tell_apart(ctx);
    }
    Ok(())
}

/// Refuses an op that counts where whoever sends it has a guard and another key of theirs signed it. The vote of a
/// validator's own key is judged by the person it votes for, where it is cast (`not_by_the_nodes_key_alone`).
fn wants_a_guard(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    let is_a_vote = matches!(op, Op::Vote(_) | Op::VoteSince { .. });
    let signer = ctx.env().signer().unwrap_or_default();
    let is_a_nodes_vote = is_a_vote && validators(ctx)?.contains(&signer);
    match counts(op) && !is_a_nodes_vote {
        true => by_guard(ctx),
        false => Ok(()),
    }
}

/// By whose word a vote is cast.
pub(crate) enum Word {
    Signed(Vec<u8>),
    /// Of a person who signed nothing: they agreed ahead to whatever is asked by who had it sent.
    Ahead,
}

fn word(ctx: &ExecCtx, signer: Result<Vec<u8>, Error>) -> Result<Word, Error> {
    let refused = match signer {
        Ok(key) => return Ok(Word::Signed(key)),
        Err(refused) => refused,
    };
    let Some(by) = had_it_sent(ctx)? else {
        return Err(refused);
    };
    match agreed_to(ctx, &[ctx.sender_account()?], by)?.is_empty() {
        true => Err(refused),
        false => Ok(Word::Ahead),
    }
}

const ASK_FOR_IT: &str = "The people who manage the validators' computers vote: ask them all at once by sending valset {\"propose\":{\"motion\":<the motion you sent>,\"note\":\"<what it brings, in plain words>\"}}";

fn asked_of_the_voters(ctx: &QueryCtx, op: &Op, refused: Error) -> Error {
    let ask = match op {
        Op::Vote(_) | Op::VoteSince { .. } => ask_for_the_vote(ctx),
        Op::Unvote(_) => ask_each_voter(ctx),
        _ => return refused,
    };
    unauthorized(format!("{}. {ask}", refused.message))
}

fn ask_for_the_vote(ctx: &QueryCtx) -> String {
    match ctx.env().role(abi::role::APPROVALS) {
        Ok(_) => ASK_FOR_IT.into(),
        Err(_) => ask_each_voter(ctx),
    }
}

fn ask_each_voter(ctx: &QueryCtx) -> String {
    let voted_for = validators(ctx).and_then(|keys| voted_for(ctx, keys));
    let voters = voted_for.unwrap_or_default().into_iter();
    let voters: BTreeSet<AccountNumber> = voters.map(|(_, voter)| voter).collect();
    let voters: Vec<String> = voters.iter().map(u64::to_string).collect();
    let what = "this op";
    let env = ctx.env();
    let ask = match voters.as_slice() {
        [] => env.ask_the_voters(what),
        [only] => env.ask_to_sign(&format!("account {only}"), what),
        several => {
            let each = format!("each of the accounts {}", several.join(", "));
            env.ask_to_sign(&each, what)
        }
    };
    format!("It goes to them as it stands, never as a role's op. {ask}")
}

fn not_its_own() -> Error {
    unauthorized(
        "valset alone sends a passed op on, says whose vote waits and when one can no longer pass",
    )
}

pub(crate) fn memberships(ctx: &QueryCtx) -> Result<Vec<Membership>, Error> {
    Ok(MEMBERS
        .all(ctx)?
        .into_iter()
        .map(|(_, membership)| membership)
        .collect())
}

pub(crate) fn halo_cleared(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    HALOLESS.all(ctx)
}

pub(crate) fn speaking(ctx: &QueryCtx) -> Result<Declarations, Error> {
    SPEAKS.all(ctx)
}

pub(crate) fn speaks(ctx: &QueryCtx, key: &[u8]) -> Result<Vec<String>, Error> {
    Ok(SPEAKS.get(ctx, &key.to_vec())?.unwrap_or_default())
}

pub(crate) fn validators(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    Ok(memberships(ctx)?
        .into_iter()
        .filter(|membership| membership.role == Role::Validator)
        .map(|membership| membership.key)
        .collect())
}

/// Who signs this epoch, where a seat changed in it.
pub(crate) fn stood(ctx: &QueryCtx) -> Result<Option<Stood>, Error> {
    let height = ctx.env().height;
    Ok(STOOD.get(ctx)?.filter(|stood| height < stood.until))
}

pub(crate) fn epoch_validators(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    match stood(ctx)? {
        Some(stood) => Ok(stood.validators),
        None => validators(ctx),
    }
}

fn before_a_seat_changes(ctx: &ExecCtx) -> Result<(), Error> {
    let Some(until) = crate::schedule::next_opening(ctx)? else {
        return Ok(());
    };
    let validators = epoch_validators(ctx)?;
    STOOD.put(ctx, &Stood { validators, until });
    Ok(())
}

fn enroll(
    ctx: &ExecCtx,
    key: Vec<u8>,
    address: Option<String>,
    halo: String,
    invite: Option<Invite>,
) -> Result<(), Error> {
    let reached = reached(&halo)?;
    if let Some(held) = MEMBERS.get(ctx, &key)? {
        let membership = Membership {
            address,
            halo,
            ..held
        };
        MEMBERS.put(ctx, &key, &membership);
        reached.mark(ctx, &key);
        return Ok(());
    }
    fits(ctx, &key)?;
    admitted(ctx, invite)?;
    let membership = Membership {
        key,
        address,
        halo,
        role: Role::Resident,
    };
    MEMBERS.put(ctx, &membership.key, &membership);
    reached.mark(ctx, &membership.key);
    Ok(())
}

enum Reached {
    Directly,
    Introduced,
}

fn reached(halo: &str) -> Result<Reached, Error> {
    if halo.is_empty() {
        return Ok(Reached::Introduced);
    }
    registered(halo)?;
    Ok(Reached::Directly)
}

impl Reached {
    fn mark(self, ctx: &ExecCtx, key: &Vec<u8>) {
        match self {
            Reached::Directly => HALOLESS.remove(ctx, key),
            Reached::Introduced => HALOLESS.insert(ctx, key),
        }
    }
}

fn fits(ctx: &QueryCtx, key: &[u8]) -> Result<(), Error> {
    let key_is_ed25519 = key.len() == KEY_LEN;
    if !key_is_ed25519 {
        return Err(invalid("a member key is a 32-byte ed25519 public key"));
    }
    room(ctx)
}

fn admitted(ctx: &ExecCtx, invite: Option<Invite>) -> Result<(), Error> {
    if door_open(ctx)? {
        return Ok(());
    }
    let Some(invite) = invite else {
        return Err(unauthorized(
            "the door is closed: enrolling takes an invite, which `ducktape invite` prints on a validator's computer",
        ));
    };
    redeem(ctx, &invite)
}

fn redeem(ctx: &ExecCtx, invite: &Invite) -> Result<(), Error> {
    let env = ctx.env();
    let grant = &invite.grant;
    let for_this_network = grant.network == env.chain_id;
    if !for_this_network {
        return Err(invalid(
            "the invite names another network: obtain an invite for this network",
        ));
    }
    let expired = grant.expires <= env.time;
    if expired {
        return Err(invalid("the invite expired: obtain a fresh invite"));
    }
    let signed = ctx.verify(
        Scheme::Ed25519,
        invite.issuer.clone(),
        INVITE_NAMESPACE,
        grant.preimage(),
        invite.signature.clone(),
    )?;
    if !signed {
        return Err(unauthorized("the invite's signature does not verify"));
    }
    let issued_by_validator = holds(ctx, &invite.issuer, Role::Validator)?;
    if !issued_by_validator {
        return Err(unauthorized("the invite's issuer is not a validator"));
    }
    spend(ctx, &invite.issuer, &grant.nonce)
}

fn withdraw_invite(ctx: &ExecCtx, issuer: &[u8], nonce: &[u8; 16]) -> Result<(), Error> {
    if !holds(ctx, issuer, Role::Validator)? {
        return Err(unauthorized(
            "a validator alone signs invites, and so takes one back",
        ));
    }
    spend(ctx, issuer, nonce)
}

fn spend(ctx: &ExecCtx, issuer: &[u8], nonce: &[u8; 16]) -> Result<(), Error> {
    let number = [issuer, nonce.as_slice()].concat();
    if SPENT.has(ctx, &number) {
        return Err(wrong_state(
            "the invite was already redeemed or withdrawn: obtain a new invite or use the enrolled member",
        ));
    }
    SPENT.insert(ctx, &number);
    Ok(())
}

fn registered(halo: &str) -> Result<(), Error> {
    valset_contract::registered_halo(halo).map_err(::program::kernel::error_from)
}

fn set_halo(ctx: &ExecCtx, key: Vec<u8>, halo: String) -> Result<(), Error> {
    registered(&halo)?;
    let held = member(ctx, &key)?;
    MEMBERS.put(ctx, &key, &Membership { halo, ..held });
    HALOLESS.remove(ctx, &key);
    Ok(())
}

fn clear_halo(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    member(ctx, &key)?;
    HALOLESS.insert(ctx, &key);
    Ok(())
}

fn declare(ctx: &ExecCtx, key: Vec<u8>, mut speaks: Vec<String>) -> Result<(), Error> {
    member(ctx, &key)?;
    valset_contract::spoken(&speaks).map_err(::program::kernel::error_from)?;
    speaks.sort();
    speaks.dedup();
    match speaks.is_empty() {
        true => SPEAKS.remove(ctx, &key),
        false => SPEAKS.put(ctx, &key, &speaks),
    }
    Ok(())
}

fn taken_out(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let env = ctx.env();
    let halo = env.role(abi::role::HALO)?;
    let sender = env.sending_program()?;
    if &sender != halo {
        return Err(unauthorized(format!(
            "{halo} alone says a computer is taken out of the network, not {sender}: send it TakeOut"
        )));
    }
    let node = key.clone();
    let to_take_it_out = Motion::Role {
        role: abi::role::HALO.to_owned(),
        op: abi::encode(&halo_role::Op::TakeOut { node }),
    };
    let gone = WorkEnd::withdrawn("the computer it takes out of the network is gone");
    dropped(ctx, &to_take_it_out, gone.clone())?;
    crate::asked::over(ctx, &to_take_it_out, gone)?;
    match MEMBERS.has(ctx, &key) {
        true => leave(ctx, key),
        false => Ok(()),
    }
}

fn leave(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let held = member(ctx, &key)?;
    unseatable(ctx, &held)?;
    ready::to_change_a_seat(ctx, &key, None)?;
    followed::may_leave(ctx, &key)?;
    let seated = validators(ctx)?.len();
    remove(ctx, key)?;
    recount(ctx, seated)
}

fn vote(ctx: &ExecCtx, word: &Word, motion: Motion) -> Result<(), Error> {
    admissible(ctx, &motion)?;
    let voices = own_voices(ctx, &validators(ctx)?, word, ask_for_the_vote)?;
    not_by_the_nodes_key_alone(ctx, word, &motion)?;
    let voices = match word {
        Word::Signed(_) => {
            if matches!(motion, Motion::UpgradeVouched(_)) {
                ready::to_vouch_for_one(&voices)?;
            }
            crate::entrusted::vote_themselves(ctx, &motion, &voices);
            voices
        }
        Word::Ahead => crate::entrusted::vote_ahead(ctx, &motion, voices)?,
    };
    let voter = ctx.env().sender.as_ref().and_then(Principal::account);
    let voted = put_in(ctx, &motion, voter.as_slice(), voices)?;
    let is_enough = matches!(voted, Voted::Enacted);
    let ends_here = is_enough && !goes_on(&motion);
    Unhindered(ctx).ending(match ends_here {
        true => Ending::Now,
        false => Ending::later(&named(ctx, &motion), None),
    })?;
    if is_enough {
        pass(ctx, motion.clone(), voter)?;
    }
    ctx.set_return_data(abi::encode(&voted));
    match (word, voter) {
        (Word::Signed(_), Some(voter)) => crate::entrusted::follow(ctx, &motion, voter),
        _ => Ok(()),
    }
}

/// Puts these validators' votes in for a motion that may be voted for, each by the word of one of `who`,
/// and says what they come to: whoever put them in passes it (`pass`) once they are enough.
pub(crate) fn put_in(
    ctx: &ExecCtx,
    motion: &Motion,
    who: &[AccountNumber],
    voices: Vec<Vec<u8>>,
) -> Result<Voted, Error> {
    let validators = validators(ctx)?;
    leave_others(ctx, motion, &voices)?;
    let record = abi::encode(motion);
    let mut voters = VOTES.get(ctx, &record)?.unwrap_or_default();
    voters.retain(|held| validators.contains(held));
    for voice in voices {
        if !voters.contains(&voice) {
            voters.push(voice);
        }
    }
    crate::asked::voted(ctx, motion, who)?;
    let needed = quorum(validators.len());
    let seated = seating::seats(motion);
    if let Some(key) = seated {
        seating::call(ctx, key)?;
    }
    let is_enough = voters.len() >= needed && seated.is_none();
    let waits_until = match is_enough {
        true => followed::waits_until(ctx, motion)?,
        false => None,
    };
    let passes_now = is_enough && waits_until.is_none();
    if passes_now {
        return Ok(Voted::Enacted);
    }
    if !VOTES.has(ctx, &record) {
        crate::schedule::lapses(ctx, motion)?;
    }
    VOTES.put(ctx, &record, &voters);
    if let Some(until) = waits_until {
        followed::put_off(ctx, motion, until)?;
    }
    moved(ctx, &named(ctx, motion));
    Ok(counted(&voters, needed))
}

/// Enacts a motion whose votes are enough, `by` whoever's word was the last it took.
pub(crate) fn pass(ctx: &ExecCtx, motion: Motion, by: Option<AccountNumber>) -> Result<(), Error> {
    let seated = validators(ctx)?.len();
    VOTES.remove(ctx, &abi::encode(&motion));
    enact(ctx, motion, by)?;
    recount(ctx, seated)
}

/// Whether a motion, once it passed, waits for the answers of the programs its ops go to.
fn goes_on(motion: &Motion) -> bool {
    match motion {
        Motion::Role { .. } => true,
        Motion::Together(parts) => sends_on(parts),
        _ => false,
    }
}

/// A validator stands by its latest word: its votes for what the motion it votes for now takes the
/// place of are taken back. That is no word on those, whose people are asked again where this motion ends
/// without what one of them changes (`entrusted::moved_on`).
fn leave_others(ctx: &ExecCtx, motion: &Motion, voices: &[Vec<u8>]) -> Result<(), Error> {
    for (record, cast) in VOTES.all(ctx)? {
        let other = motion_of(&record)?;
        let (gone, left): (Vec<_>, Vec<_>) =
            cast.into_iter().partition(|voter| voices.contains(voter));
        let leaves = !gone.is_empty() && takes_the_place_of(ctx, motion, &other);
        if !leaves {
            continue;
        }
        keep_votes(ctx, &other, &left)?;
        moved(ctx, &named(ctx, &other));
        crate::entrusted::moves_on(ctx, &other, &gone);
    }
    Ok(())
}

/// Once a passed motion was carried out, every other one all of whose changes it made is over, whoever
/// voted for it or was asked for it. What it left out is still to be decided, so a motion for that goes on,
/// and so does one that somebody asked for or voted for since.
pub(crate) fn others_are_over(
    ctx: &ExecCtx,
    motion: &Motion,
    passed: &Passed,
) -> Result<(), Error> {
    let changed = changed(ctx, passed);
    for (record, _) in VOTES.all(ctx)? {
        let other = motion_of(&record)?;
        let moved = MOVED.get(ctx, &named(ctx, &other))?.unwrap_or_default();
        let is_a_later_word = moved > passed.at;
        let is_over = other != *motion && !is_a_later_word && is_covered(ctx, &other, &changed);
        if is_over {
            let said = "another motion passed that changes all this one does";
            dropped(ctx, &other, WorkEnd::withdrawn(said))?;
        }
    }
    crate::asked::took_the_place(ctx, motion, passed)
}

/// Whether a motion passed and the programs its ops went to have yet to answer.
pub(crate) fn is_on_its_way(ctx: &QueryCtx, motion: &Motion) -> Result<bool, Error> {
    let decision = decision(ctx, motion)?;
    Ok(decision.is_some_and(|passed| passed.outcome.is_on_its_way()))
}

fn moved(ctx: &ExecCtx, work: &Vec<u8>) {
    MOVED.put(ctx, work, &ctx.env().time);
}

fn vote_since(ctx: &ExecCtx, word: &Word, motion: Motion, since: u64) -> Result<(), Error> {
    let passed = decision(ctx, &motion)?;
    let Some(passed) = passed.filter(|passed| passed.height > since) else {
        return vote(ctx, word, motion);
    };
    own_voices(ctx, &validators(ctx)?, word, ask_for_the_vote)?;
    let work = named(ctx, &motion);
    let is_on_its_way = passed.outcome.is_on_its_way();
    let goes_on = is_on_its_way || matches!(ctx.awaited(&work), Ok(true));
    let ending = match goes_on {
        true => Ending::later(&work, None),
        false => Ending::Now,
    };
    Unhindered(ctx).ending(ending)?;
    ctx.set_return_data(abi::encode(&Voted::Enacted));
    Ok(())
}

/// Refuses the vote of a validator's own key once the person it votes for has a guard: the key lies in a
/// file on that computer, so whoever copied it would vote as them. That a node runs a version
/// (`UpgradeVouched`) is its own to say. Where identity answers nothing the key votes as ever, since its
/// votes are what mends identity then.
pub(crate) fn not_by_the_nodes_key_alone(
    ctx: &ExecCtx,
    word: &Word,
    motion: &Motion,
) -> Result<(), Error> {
    let (Word::Signed(key), false) = (word, crate::entrusted::vouches(motion)) else {
        return Ok(());
    };
    if !validators(ctx)?.contains(key) {
        return Ok(());
    }
    let Ok(Some(Seat {
        voter: Some(person),
        ..
    })) = seat_of(ctx, key)
    else {
        return Ok(());
    };
    match may_count(ctx, person, key) {
        Ok(false) => guarded(ctx, person, key),
        Ok(true) | Err(_) => Ok(()),
    }
}

fn votes_for_someone(ctx: &ExecCtx, signer: Vec<u8>) -> Result<(), Error> {
    let word = Word::Signed(signer);
    own_voices(ctx, &validators(ctx)?, &word, ask_for_the_vote).map(drop)
}

fn unvote(ctx: &ExecCtx, signer: Vec<u8>, motion: Motion) -> Result<(), Error> {
    let validators = validators(ctx)?;
    let voices = own_voices(ctx, &validators, &Word::Signed(signer), ask_each_voter)?;
    let record = abi::encode(&motion);
    let cast = VOTES.get(ctx, &record)?.unwrap_or_default();
    if cast.is_empty() {
        still_open(ctx, &motion)?;
    }
    let mut left = cast.clone();
    left.retain(|voter| !voices.contains(voter));
    left.retain(|voter| validators.contains(voter));
    keep_votes(ctx, &motion, &left)?;
    moved(ctx, &named(ctx, &motion));
    crate::entrusted::say_no(ctx, &motion, &voices);
    let who = ctx.env().sender.as_ref().and_then(Principal::account);
    crate::asked::unvoted(ctx, &motion, who.as_slice())?;
    let voted = counted(&left, quorum(validators.len()));
    ctx.set_return_data(abi::encode(&voted));
    Ok(())
}

fn still_open(ctx: &QueryCtx, motion: &Motion) -> Result<(), Error> {
    let was_opened_anew_and_dropped = DROPPED.has(ctx, &named(ctx, motion));
    if was_opened_anew_and_dropped {
        return Ok(());
    }
    match decision(ctx, motion)? {
        Some(Decision { height, .. }) => Err(wrong_state(format!(
            "it was approved at block {height}: no approval of it is left to take back"
        ))),
        None => Ok(()),
    }
}

fn own_voices(
    ctx: &ExecCtx,
    validators: &[Vec<u8>],
    word: &Word,
    ask: fn(&QueryCtx) -> String,
) -> Result<Vec<Vec<u8>>, Error> {
    let sender = ctx.env().sender.as_ref().and_then(Principal::account);
    let signer = match word {
        Word::Signed(key) => key.as_slice(),
        Word::Ahead => &[],
    };
    let voices = voices(ctx, validators, signer, || Ok(sender))?;
    if voices.is_empty() {
        return Err(unauthorized(format!(
            "only a validator's node key votes, or the person whose key it is, or who manages the account it is on: Validators lists the keys, and identity's OfKey the account a key is on. {}",
            ask(ctx)
        )));
    }
    Ok(voices)
}

fn counted(voters: &[Vec<u8>], needed: usize) -> Voted {
    Voted::Counted {
        votes: voters.len() as u64,
        needed: needed as u64,
    }
}

fn keep_votes(ctx: &ExecCtx, motion: &Motion, voters: &Vec<Vec<u8>>) -> Result<(), Error> {
    let gone = WorkEnd::withdrawn("nobody approves it any more");
    match voters.is_empty() {
        true => dropped(ctx, motion, gone),
        false => {
            VOTES.put(ctx, &abi::encode(motion), voters);
            Ok(())
        }
    }
}

/// Lets go of the votes for a motion. One that people are still asked for is over as its ask is
/// (`asked`), and not before.
pub(crate) fn dropped(ctx: &ExecCtx, motion: &Motion, end: WorkEnd) -> Result<(), Error> {
    let record = abi::encode(motion);
    if !VOTES.has(ctx, &record) {
        return Ok(());
    }
    VOTES.remove(ctx, &record);
    seating::let_go(ctx, motion);
    let work = named(ctx, motion);
    let had_passed_before = DECIDED.has(ctx, &work);
    if had_passed_before {
        DROPPED.insert(ctx, &work);
    }
    let why = end.said.clone();
    crate::announced::vote_end(ctx, motion, VoteCame::Dropped { why });
    match crate::asked::is_asked(ctx, &record) {
        true => Ok(()),
        false => Unhindered(ctx).end(&work, end),
    }
}

pub(crate) fn lapse(ctx: &ExecCtx) -> Result<(), Error> {
    lapsed(ctx)?;
    crate::notices::tell_apart(ctx);
    Ok(())
}

fn lapsed(ctx: &ExecCtx) -> Result<(), Error> {
    let schedule = crate::schedule::Schedule::read(ctx)?;
    for (record, _) in VOTES.all(ctx)? {
        let motion = motion_of(&record)?;
        if crate::asked::goes_on(ctx, &motion)? {
            continue;
        }
        if let Err(refusal) = can_pass(ctx, &schedule, &motion) {
            let why = format!("the motion can no longer pass: {}", refusal.message);
            crate::entrusted::over(ctx, &named(ctx, &motion))?;
            dropped(ctx, &motion, WorkEnd::failed(why))?;
        }
    }
    Ok(())
}

fn recount(ctx: &ExecCtx, seated: usize) -> Result<(), Error> {
    let none_lost_its_seat = validators(ctx)?.len() >= seated;
    if none_lost_its_seat {
        return Ok(());
    }
    let mut before = seated;
    loop {
        seating::call_where_votes_suffice_now(ctx, before)?;
        before = validators(ctx)?.len();
        let Some(motion) = passed_by_those_left(ctx)? else {
            return Ok(());
        };
        VOTES.remove(ctx, &abi::encode(&motion));
        enact(ctx, motion, None)?;
    }
}

fn passed_by_those_left(ctx: &ExecCtx) -> Result<Option<Motion>, Error> {
    let validators = validators(ctx)?;
    let needed = quorum(validators.len());
    let mut passed = None;
    for (record, cast) in VOTES.all(ctx)? {
        let mut voters = cast.clone();
        voters.retain(|voter| validators.contains(voter));
        let motion = motion_of(&record)?;
        if voters.len() != cast.len() {
            keep_votes(ctx, &motion, &voters)?;
        }
        let stays_open = passed.is_some()
            || voters.len() < needed
            || seating::seats(&motion).is_some()
            || followed::PUT_OFF.has(ctx, &record);
        if stays_open || admissible(ctx, &motion).is_err() {
            continue;
        }
        match followed::waits_among_others(ctx, &motion)? {
            Some(until) => followed::put_off(ctx, &motion, until)?,
            None => passed = Some(motion),
        }
    }
    Ok(passed)
}

pub(crate) fn motion_of(record: &[u8]) -> Result<Motion, Error> {
    abi::decode(record).map_err(|refusal| corrupt("votes/", record, refusal.sentence))
}

fn sent(ctx: &ExecCtx, role: String, op: Vec<u8>) -> Result<(), Error> {
    ctx.env().role(&role)?;
    let carry = Op::Carry {
        role: role.clone(),
        op: op.clone(),
    };
    let message = ctx.emit(&ctx.env().program, &carry, Reply::Wanted);
    let motion = Motion::Role { role, op };
    decide(ctx, &motion, Outcome::Sent);
    SENT.put(ctx, &message.seq, &motion);
    Ok(())
}

pub(crate) async fn carry(ctx: &Ctx, role: String, op: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().role(&role)?.clone();
    let mut call = ctx.call_raw(program.clone(), op.clone());
    let ticket = call.ticket()?;
    let motion = Motion::Role { role, op };
    let work = named(ctx, &motion);
    let sent = AwaitedCall { program, ticket };
    Unhindered(ctx).hold(sent.clone(), BringTo::Work(abi::encode(&work)))?;
    let answer = call.await;
    if let Err(refusal) = &answer {
        return refused(ctx, motion, refusal);
    }
    let left_out = match &motion {
        Motion::Role { role, op } => not_taken(role, op, &answer),
        _ => Vec::new(),
    };
    became(ctx, &motion, Outcome::Applied, left_out)?;
    let over = crate::passed::over(ctx, &motion)?;
    let goes_on = matches!(ctx.ends_later(ticket), Ok(Some(_)));
    if !goes_on {
        Unhindered(ctx).end(&work, over.work_end())?;
    }
    let came = match (goes_on, over.came_to_nothing()) {
        (true, _) => VoteCame::GoesOn(sent),
        (false, Some(why)) => VoteCame::Refused { why },
        (false, None) => VoteCame::Applied,
    };
    crate::announced::vote_end(ctx, &motion, came);
    Ok(())
}

pub(crate) fn left_out(refusal: &Error) -> Outcome {
    Outcome::Refused {
        code: refusal.code.clone(),
        why: refusal.message.clone(),
    }
}

fn refused(ctx: &ExecCtx, motion: Motion, refusal: &Error) -> Result<(), Error> {
    let why = refusal.message.clone();
    let code = refusal.code.clone();
    let came = VoteCame::Refused { why: why.clone() };
    let outcome = Outcome::Refused { code, why };
    let outcome = match decision(ctx, &motion)?.map(|passed| passed.outcome) {
        Some(Outcome::Each(parts)) => {
            let parts = parts.into_iter().map(|part| match part {
                Outcome::Sent => outcome.clone(),
                answered => answered,
            });
            Outcome::Each(parts.collect())
        }
        _ => outcome,
    };
    became(ctx, &motion, outcome, Vec::new())?;
    let over = crate::passed::over(ctx, &motion)?;
    Unhindered(ctx).end(&named(ctx, &motion), over.work_end())?;
    crate::announced::vote_end(ctx, &motion, came);
    Ok(())
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    message: u64,
    answer: &::program::Outcome,
) -> Result<(), Error> {
    let Some(motion) = SENT.get(ctx, &message)? else {
        return Ok(());
    };
    SENT.remove(ctx, &message);
    crate::asked::carried(ctx, &motion);
    match answer {
        ::program::Outcome::Applied { .. } => Ok(()),
        ::program::Outcome::Rejected(refusal) => refused(ctx, motion, refusal),
    }
}

pub(crate) fn decide(ctx: &ExecCtx, motion: &Motion, outcome: Outcome) {
    let height = ctx.env().height;
    let work = named(ctx, motion);
    moved(ctx, &work);
    DECIDED.put(ctx, &work, &Decision { height, outcome });
    DROPPED.remove(ctx, &work);
}

/// A program the motion's op went to answered. `left_out` are the changes the programs role left out of one
/// it applied.
pub(crate) fn became(
    ctx: &ExecCtx,
    motion: &Motion,
    outcome: Outcome,
    left_out: Vec<ProgramId>,
) -> Result<(), Error> {
    let passed = decision(ctx, motion)?;
    let height = passed.map_or(ctx.env().height, |passed| passed.height);
    let work = named(ctx, motion);
    moved(ctx, &work);
    DECIDED.put(ctx, &work, &Decision { height, outcome });
    crate::passed::answered(ctx, &work, left_out)
}

pub(crate) fn named(ctx: &QueryCtx, motion: &Motion) -> Vec<u8> {
    ctx.sha256(abi::encode(motion)).to_vec()
}

pub(crate) fn decision(ctx: &QueryCtx, motion: &Motion) -> Result<Option<Decision>, Error> {
    DECIDED.get(ctx, &named(ctx, motion))
}

pub(crate) fn voices(
    ctx: &QueryCtx,
    validators: &[Vec<u8>],
    signer: &[u8],
    me: impl FnOnce() -> Result<Option<AccountNumber>, Error>,
) -> Result<Vec<Vec<u8>>, Error> {
    let seated = validators.iter().any(|validator| validator == signer);
    if seated {
        return Ok(vec![signer.to_vec()]);
    }
    let Some(me) = me()? else {
        return Ok(Vec::new());
    };
    let voted_for = voted_for(ctx, validators.to_vec())?.into_iter();
    let mine = voted_for.filter_map(|(validator, voter)| (voter == me).then_some(validator));
    Ok(mine.collect())
}

pub(crate) fn motions(record: &[u8], voters: Vec<Vec<u8>>) -> Option<Pending> {
    ballots(record, voters).filter(|pending| match pending.motion {
        Ballot::Promote { .. }
        | Ballot::Demote { .. }
        | Ballot::Remove { .. }
        | Ballot::Door { .. }
        | Ballot::Role { .. }
        | Ballot::Queries { .. } => true,
        Ballot::ImportProtocol(_) | Ballot::Upgrade(_) | Ballot::Core(_) | Ballot::Web { .. } => {
            false
        }
    })
}

pub(crate) fn ballots(record: &[u8], voters: Vec<Vec<u8>>) -> Option<Pending> {
    let motion = abi::decode(record).ok()?;
    let unknown_to_old_readers = Ballot::Queries {
        policy: QueryPolicy::Closed,
    };
    (motion != unknown_to_old_readers).then_some(Pending { motion, voters })
}

pub(crate) fn waits(
    record: &[u8],
    voters: Vec<Vec<u8>>,
    from: Option<u64>,
) -> Option<Open<Waiting>> {
    Some(Open::of(&Waiting {
        motion: Open::carried(record.to_vec()),
        voters,
        from: Later(from),
    }))
}

/// Of the votes cast for a motion those of validators still seated, and the block it is carried out from
/// where they are enough and it waits for an epoch.
pub(crate) fn still_counted(
    ctx: &QueryCtx,
    validators: &[Vec<u8>],
    record: &Vec<u8>,
    mut cast: Vec<Vec<u8>>,
) -> Result<(Vec<Vec<u8>>, Option<u64>), Error> {
    cast.retain(|voter| validators.contains(voter));
    let from = match cast.len() >= quorum(validators.len()) {
        true => followed::PUT_OFF.get(ctx, record)?,
        false => None,
    };
    Ok((cast, from))
}

pub(crate) fn waiting<T>(
    ctx: &QueryCtx,
    page: &PageRequest,
    told: impl Fn(&[u8], Vec<Vec<u8>>, Option<u64>) -> Option<T>,
) -> Result<(u64, PageResponse<T>), Error> {
    let validators = validators(ctx)?;
    let needed = quorum(validators.len());
    let schedule = crate::schedule::Schedule::read(ctx)?;
    let prefix = VOTES.key(&());
    let listing = page.listing(ctx, prefix.clone())?;
    let scan = listing.scan_ahead(&prefix);
    let mut rows = Vec::new();
    for (record, cast) in VOTES.scan(ctx, scan)? {
        let motion = motion_of(&record)?;
        let (voters, from) = still_counted(ctx, &validators, &record, cast)?;
        let row = match can_pass(ctx, &schedule, &motion) {
            Ok(()) => told(&record, voters, from),
            Err(_) => None,
        };
        rows.push((VOTES.key(&record), row));
    }
    let PageResponse {
        height,
        items,
        next,
    } = listing.reply(rows);
    let page = PageResponse {
        height,
        items: items.into_iter().flatten().collect(),
        next,
    };
    Ok((needed as u64, page))
}

/// Whether a motion fits the network beside its protocol schedule.
pub(crate) fn fits_here(ctx: &QueryCtx, motion: &Motion) -> Result<(), Error> {
    match motion {
        Motion::Promote { key } => promotable(ctx, key),
        Motion::Demote { key } => demotable(ctx, key),
        Motion::Remove { key } => removable(ctx, key),
        Motion::Door { open } => door_moves(ctx, *open),
        Motion::End { ended } => crate::ended::moves(ctx, *ended),
        Motion::Role { role, .. } => ctx.env().role(role).map(drop),
        Motion::Queries { policy } => queries_move(ctx, *policy),
        Motion::ImportProtocol(_) => Ok(()),
        Motion::Upgrade(upgrade) => ready::to_begin(ctx, upgrade.next.version),
        Motion::Begin(begin) => ready::to_begin(ctx, begin.version),
        Motion::UpgradeVouched(_) => ready::to_vouch(ctx),
        Motion::Core(core) => {
            ready::to_replace(ctx, core)?;
            crate::schedule::held(ctx, &core.platforms)
        }
        Motion::CoreUpdate(update) => {
            let update = crate::schedule::asked(update)?;
            let in_force = crate::schedule::in_force(ctx, ctx.env().height)?;
            ready::to_run(update.source.0.as_ref(), in_force)?;
            crate::schedule::held(ctx, &update.platforms)
        }
        Motion::Web { archive } => crate::serving::admits(ctx, archive),
        Motion::WebUpdate(update) => {
            crate::serving::follows(ctx, update)?;
            crate::serving::admits(ctx, &update.archive)
        }
        Motion::Setting(setting) => moves(ctx, setting),
        Motion::Together(parts) => crate::together::fits(ctx, parts),
    }
}

pub(crate) fn scheduled(ctx: &QueryCtx, motion: &Motion) -> Result<(), Error> {
    let env = ctx.env();
    crate::schedule::Schedule::read(ctx)?.permits(&env.chain_id, env.height, motion)
}

fn enact(ctx: &ExecCtx, motion: Motion, by: Option<AccountNumber>) -> Result<(), Error> {
    let work = named(ctx, &motion);
    let passed = motion.clone();
    seating::let_go(ctx, &passed);
    crate::passed::keep(ctx, &passed, by)?;
    put_in_force(ctx, motion)?;
    crate::asked::passed(ctx, &passed)?;
    let decides_itself = matches!(passed, Motion::Role { .. } | Motion::Together(_));
    if decides_itself {
        return Ok(());
    }
    decide(ctx, &passed, Outcome::Applied);
    if let Some(kept) = crate::passed::passed(ctx, &work)? {
        others_are_over(ctx, &passed, &kept)?;
    }
    crate::askers::hear(ctx, &work, &Came::Approved(by))?;
    Unhindered(ctx).end(&work, WorkEnd::done("the motion passed and was enacted"))
}

pub(crate) fn put_in_force(ctx: &ExecCtx, motion: Motion) -> Result<(), Error> {
    match motion {
        Motion::Promote { key } => reseat(ctx, key, Role::Validator),
        Motion::Demote { key } => reseat(ctx, key, Role::Resident),
        Motion::Remove { key } => remove(ctx, key),
        Motion::Door { open } => {
            DOOR.put(ctx, &open);
            Ok(())
        }
        Motion::End { ended } => {
            let work = named(ctx, &Motion::End { ended });
            let by = crate::passed::by(ctx, &work)?;
            crate::ended::says(ctx, ended, by)
        }
        Motion::Role { role, op } => sent(ctx, role, op),
        Motion::ImportProtocol(proposal) => {
            crate::schedule::import(ctx, proposal);
            lapsed(ctx)
        }
        Motion::Upgrade(change) | Motion::UpgradeVouched(change) => {
            crate::schedule::adopt(ctx, change)?;
            lapsed(ctx)
        }
        Motion::Begin(begin) => {
            crate::schedule::begin(ctx, begin)?;
            lapsed(ctx)
        }
        Motion::Queries { policy } => {
            QUERIES.put(ctx, &policy);
            let closes = policy == QueryPolicy::Closed;
            if closes {
                DOOR.put(ctx, &false);
            }
            Ok(())
        }
        Motion::Core(core) => {
            crate::schedule::choose(ctx, core, None)?;
            lapsed(ctx)
        }
        Motion::Web { archive } | Motion::WebUpdate(WebUpdate { archive, .. }) => {
            crate::serving::adopt(ctx, archive)?;
            lapsed(ctx)
        }
        Motion::Together(parts) => crate::together::enact(ctx, parts),
        Motion::Setting(setting) => {
            let from = next_epoch(ctx, read_from(&setting))?;
            match setting {
                Setting::Limits(limits) => SPENDING.put(ctx, &spending(ctx)?.then(limits, from)),
                Setting::MemberCap { members } => CAP.put(ctx, &members),
                Setting::BlockTime { millis } => {
                    BLOCK_TIME.put(ctx, &block_time(ctx)?.then(Some(millis), from));
                }
                Setting::PreparationMemory { bytes } => {
                    PREPARATION.put(ctx, &preparation_memory(ctx)?.then(Some(bytes), from));
                }
            }
            Ok(())
        }
        Motion::CoreUpdate(update) => {
            crate::schedule::update(ctx, &update)?;
            lapsed(ctx)
        }
    }
}

fn promotable(ctx: &QueryCtx, key: &[u8]) -> Result<(), Error> {
    let held = holding(ctx, key, Role::Resident)?;
    seating::fits(ctx, &held.key)
}

fn demotable(ctx: &QueryCtx, key: &[u8]) -> Result<(), Error> {
    let held = holding(ctx, key, Role::Validator)?;
    unseatable(ctx, &held)?;
    ready::to_change_a_seat(ctx, &held.key, Some(Role::Resident))
}

fn removable(ctx: &QueryCtx, key: &[u8]) -> Result<(), Error> {
    let held = member(ctx, key)?;
    unseatable(ctx, &held)?;
    ready::to_change_a_seat(ctx, &held.key, None)
}

fn member(ctx: &QueryCtx, key: &[u8]) -> Result<Membership, Error> {
    MEMBERS
        .get(ctx, &key.to_vec())?
        .ok_or_else(|| not_found("the key is not a member: Members lists the keys that are"))
}

fn holds(ctx: &QueryCtx, key: &[u8], role: Role) -> Result<bool, Error> {
    let held = MEMBERS.get(ctx, &key.to_vec())?;
    Ok(held.is_some_and(|held| held.role == role))
}

fn holding(ctx: &QueryCtx, key: &[u8], role: Role) -> Result<Membership, Error> {
    let held = member(ctx, key)?;
    let holds_it = held.role == role;
    if !holds_it {
        return Err(wrong_state(format!(
            "the member is a {:?}, not a {role:?}",
            held.role
        )));
    }
    Ok(held)
}

fn unseatable(ctx: &QueryCtx, held: &Membership) -> Result<(), Error> {
    let seated = held.role == Role::Validator;
    let last = seated && validators(ctx)?.len() == 1;
    if last {
        return Err(wrong_state(
            "the last validator cannot be unseated: seat another validator before unseating this one",
        ));
    }
    Ok(())
}

fn door_moves(ctx: &QueryCtx, open: bool) -> Result<(), Error> {
    let unchanged = door_open(ctx)? == open;
    if unchanged {
        return Err(wrong_state(format!(
            "the door is already {}",
            door_word(open)
        )));
    }
    let opens_a_closed_network = open && query_policy(ctx)? == QueryPolicy::Closed;
    if opens_a_closed_network {
        return Err(wrong_state(
            "the network answers its own accounts and computers alone, so a computer joins by invite: have it answer anyone first",
        ));
    }
    Ok(())
}

pub(crate) fn runs(ctx: &ExecCtx, told: Open<Runs>) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    member(ctx, &key)?;
    Runs::told(&told).map_err(error_from)?;
    let executes = |told: &Open<Runs>| told.read().map(|told| told.protocol);
    let before = RUNS.get(ctx, &key)?.as_ref().and_then(executes);
    RUNS.put(ctx, &key, &told);
    if before != executes(&told) {
        crate::asked::runs_another(ctx)?;
    }
    if let Some(told) = told.read() {
        turns::told(ctx, &key, &told)?;
    }
    match seating::answered(ctx, &key)? {
        Some(motion) => carry_out_after_a_wait(ctx, motion),
        None => Ok(()),
    }
}

/// Carries out one motion that waited for this block and books the next, since what one sends to halo moves
/// a seat only once halo took it. A computer that is to be seated is asked for its word anew: it may have
/// gone off since.
pub(crate) fn epoch_opened(ctx: &ExecCtx) -> Result<(), Error> {
    let Some(motion) = followed::take_due(ctx)? else {
        return Ok(());
    };
    if seating::has_its_votes(ctx, &motion)? {
        match seating::seats(&motion) {
            Some(key) => seating::call_now(ctx, key),
            None => carry_out_after_a_wait(ctx, motion)?,
        }
    }
    let itself = ctx.env().program.clone();
    run_apart(ctx, itself, abi::encode(&Op::EpochOpened));
    Ok(())
}

/// The motion had its votes before what it waited for came, days ago maybe, so what it was allowed under is
/// judged again, and one that fits no more ends with why.
fn carry_out_after_a_wait(ctx: &ExecCtx, motion: Motion) -> Result<(), Error> {
    match admissible(ctx, &motion) {
        Ok(()) => match followed::waits_until(ctx, &motion)? {
            Some(until) => followed::put_off(ctx, &motion, until)?,
            None => pass(ctx, motion, None)?,
        },
        Err(refusal) => {
            let why = format!(
                "it was approved, and it can't be done now: {}",
                refusal.message
            );
            dropped(ctx, &motion, WorkEnd::failed(why))?;
        }
    }
    crate::notices::tell_apart(ctx);
    Ok(())
}

pub(crate) fn validators_run(ctx: &QueryCtx) -> Result<Vec<Option<Runs>>, Error> {
    validators(ctx)?
        .iter()
        .map(|key| Ok(RUNS.get(ctx, key)?.and_then(|told| told.read())))
        .collect()
}

fn reseat(ctx: &ExecCtx, key: Vec<u8>, role: Role) -> Result<(), Error> {
    let held = member(ctx, &key)?;
    before_a_seat_changes(ctx)?;
    MEMBERS.put(ctx, &key, &Membership { role, ..held });
    match role {
        Role::Validator => Ok(()),
        Role::Resident => turns::unseated(ctx, &key),
    }
}

fn remove(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    for motion in [
        Motion::Promote { key: key.clone() },
        Motion::Demote { key: key.clone() },
        Motion::Remove { key: key.clone() },
    ] {
        let gone = WorkEnd::withdrawn("the member the motion names is gone");
        dropped(ctx, &motion, gone)?;
        seating::let_go(ctx, &motion);
    }
    HALOLESS.remove(ctx, &key);
    SPEAKS.remove(ctx, &key);
    RUNS.remove(ctx, &key);
    before_a_seat_changes(ctx)?;
    MEMBERS.remove(ctx, &key);
    turns::unseated(ctx, &key)
}

fn room(ctx: &QueryCtx) -> Result<(), Error> {
    let cap = member_cap(ctx)?;
    if MEMBERS.all(ctx)?.len() >= cap as usize {
        return Err(capacity(format!(
            "the network is full: it holds at most {cap} members. Take a computer out with halo's TakeOut, or have the validators raise MemberCap"
        )));
    }
    Ok(())
}

pub(crate) fn member_cap(ctx: &QueryCtx) -> Result<u32, Error> {
    CAP.get(ctx)?
        .ok_or_else(|| corrupt("cap", b"", "valset records no member cap"))
}

fn capped(members: u32) -> Result<(), Error> {
    let namable = (1..=MAX_MEMBERS).contains(&members);
    if !namable {
        return Err(invalid(format!(
            "a network's member cap is 1 to {MAX_MEMBERS}, not {members}"
        )));
    }
    Ok(())
}

pub(crate) fn spending(ctx: &QueryCtx) -> Result<Moving<Option<Limits>>, Error> {
    let kept = SPENDING.get(ctx)?.unwrap_or_default();
    Ok(kept.at(ctx.env().height))
}

/// Without a limit on its memory, whether a run gets what it asks for is up to the computer it runs on.
fn seats_agree_under(ctx: &QueryCtx, limits: Option<Limits>) -> Result<(), Error> {
    let seated = validators(ctx)?.len();
    if limits.is_none() && seated > 1 {
        return Err(wrong_state(format!(
            "a network of {seated} validators runs with a memory limit: without one they could come to different results"
        )));
    }
    Ok(())
}

pub(crate) fn block_time(ctx: &QueryCtx) -> Result<Moving<Option<u64>>, Error> {
    let kept = BLOCK_TIME.get(ctx)?.unwrap_or_default();
    Ok(kept.at(ctx.env().height))
}

pub(crate) fn preparation_memory(ctx: &QueryCtx) -> Result<Moving<Option<u64>>, Error> {
    let kept = PREPARATION.get(ctx)?.unwrap_or_default();
    Ok(kept.at(ctx.env().height))
}

pub(crate) fn settings(ctx: &QueryCtx) -> Result<BTreeMap<String, Vec<u8>>, Error> {
    let limits = SPENDING.get(ctx)?;
    let limits = limits.map(|kept| (LIMITS.to_owned(), abi::encode(&kept.stands())));
    let millis = block_time(ctx)?.stands();
    let pace = millis.map(|millis| (BLOCK_TIME_MS.to_owned(), abi::encode(&millis)));
    let bytes = preparation_memory(ctx)?.stands();
    let memory = bytes.map(|bytes| (PREPARATION_MEMORY.to_owned(), abi::encode(&bytes)));
    Ok(limits.into_iter().chain(pace).chain(memory).collect())
}

fn read_from(setting: &Setting) -> Version {
    match setting {
        Setting::Limits(_) => Version::Limits,
        Setting::MemberCap { .. } | Setting::BlockTime { .. } => Version::Growth,
        Setting::PreparationMemory { .. } => Version::Prepared,
    }
}

fn moves(ctx: &QueryCtx, setting: &Setting) -> Result<(), Error> {
    match setting {
        Setting::Limits(limits) => {
            if let Some((name, least)) = limits.and_then(|limits| limits.short()) {
                return Err(invalid(format!(
                    "{name} is under {least}, the least a vote that raises it again runs on"
                )));
            }
            seats_agree_under(ctx, *limits)?;
        }
        Setting::MemberCap { members } => capped(*members)?,
        Setting::BlockTime { millis: 0 } => {
            return Err(invalid("the time between blocks is above zero"));
        }
        Setting::BlockTime { .. } | Setting::PreparationMemory { .. } => {}
    }
    next_epoch(ctx, read_from(setting))?;
    let stands = match setting {
        Setting::Limits(limits) => spending(ctx)?.stands() == *limits,
        Setting::MemberCap { members } => member_cap(ctx)? == *members,
        Setting::BlockTime { millis } => block_time(ctx)?.stands() == Some(*millis),
        Setting::PreparationMemory { bytes } => {
            let stands = preparation_memory(ctx)?.stands();
            stands.unwrap_or(PREPARATION_BYTES) == *bytes
        }
    };
    if stands {
        return Err(wrong_state(format!("{setting:?} already stands")));
    }
    Ok(())
}

pub(crate) fn query_policy(ctx: &QueryCtx) -> Result<QueryPolicy, Error> {
    Ok(QUERIES.get(ctx)?.unwrap_or(QueryPolicy::Signed))
}

fn queries_move(ctx: &QueryCtx, policy: QueryPolicy) -> Result<(), Error> {
    let unchanged = query_policy(ctx)? == policy;
    if unchanged {
        return Err(wrong_state(format!(
            "the network already answers with query policy {policy:?}"
        )));
    }
    match policy {
        QueryPolicy::Closed => crate::schedule::begun(ctx, Version::Closed),
        QueryPolicy::Signed | QueryPolicy::Open => Ok(()),
    }
}

pub(crate) fn door_open(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(DOOR.get(ctx)?.unwrap_or(false))
}

pub(crate) fn quorum(validators: usize) -> usize {
    validators - may_be_away(validators)
}

fn door_word(open: bool) -> &'static str {
    match open {
        true => "open",
        false => "closed",
    }
}
