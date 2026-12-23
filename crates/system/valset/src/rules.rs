// The rules: who enrolls and leaves, who votes for which validator, what a validators' vote
// enacts, the last validator kept seated, and no more members than the cap the network was
// founded with.

use ::program::{
    AccountNumber, Error, ExecCtx, Principal, QueryCtx, Reply, Scheme, capacity, code, corrupt,
    invalid, not_found, unauthorized, unexpected_reply, wrong_state,
};
use identity_contract::{self as identity, Kind, Standing};
use store::{Item, Map, PageRequest, Set};

use crate::{
    Genesis, INVITE_NAMESPACE, Invite, Membership, Motion, Op, Pending, QueryPolicy, Role, Voted,
};

pub(crate) const MEMBERS: Map<Vec<u8>, Membership> = Map::new("m/");
pub(crate) const CAP: Item<u32> = Item::new("cap");
pub(crate) const DOOR: Item<bool> = Item::new("door");
pub(crate) const QUERIES: Item<QueryPolicy> = Item::new("queries");
pub(crate) const SPENT: Set<Vec<u8>> = Set::new("spent/");
pub(crate) const VOTES: Map<Vec<u8>, Vec<Vec<u8>>> = Map::new("votes/");
pub(crate) const HALOLESS: Set<Vec<u8>> = Set::new("haloless/");
pub(crate) const SPEAKS: Map<Vec<u8>, Vec<String>> = Map::new("speaks/");

type Declarations = Vec<(Vec<u8>, Vec<String>)>;
const KEY_LEN: usize = 32;

pub(crate) fn init(ctx: &ExecCtx, genesis: Genesis) -> Result<(), Error> {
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

pub(crate) fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    let signer = ctx.env().signer()?;
    match op {
        Op::Enroll {
            address,
            halo,
            invite,
        } => enroll(ctx, signer, address, halo, invite),
        Op::Leave => leave(ctx, signer),
        Op::Vote(motion) => vote(ctx, signer, motion),
        Op::SetHalo { halo } => set_halo(ctx, signer, halo),
        Op::ClearHalo => clear_halo(ctx, signer),
        Op::Declare { speaks } => declare(ctx, signer, speaks),
        Op::WithdrawInvite { nonce } => withdraw_invite(ctx, &signer, &nonce),
    }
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
            "the door is closed: enrolling takes an invite",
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

fn leave(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let held = member(ctx, &key)?;
    unseatable(ctx, &held)?;
    remove(ctx, key);
    Ok(())
}

fn vote(ctx: &ExecCtx, signer: Vec<u8>, motion: Motion) -> Result<(), Error> {
    admissible(ctx, &motion)?;
    let validators = validators(ctx)?;
    let sender = ctx.env().sender.as_ref().and_then(Principal::account);
    let voices = voices(ctx, &validators, &signer, || Ok(sender))?;
    if voices.is_empty() {
        return Err(unauthorized(
            "only a validator, or the manager of one, votes",
        ));
    }
    let record = abi::encode(&motion);
    let mut voters = VOTES.get(ctx, &record)?.unwrap_or_default();
    voters.retain(|held| validators.contains(held));
    for voice in voices {
        if !voters.contains(&voice) {
            voters.push(voice);
        }
    }
    let needed = quorum(validators.len());
    let passed = voters.len() >= needed;
    if !passed {
        VOTES.put(ctx, &record, &voters);
        let counted = Voted::Counted {
            votes: voters.len() as u64,
            needed: needed as u64,
        };
        ctx.set_return_data(abi::encode(&counted));
        return Ok(());
    }
    VOTES.remove(ctx, &record);
    enact(ctx, motion)?;
    ctx.set_return_data(abi::encode(&Voted::Enacted));
    Ok(())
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
    let mut voices = Vec::new();
    for validator in validators {
        if active_program_managed_by(ctx, validator, me)? {
            voices.push(validator.clone());
        }
    }
    Ok(voices)
}

fn active_program_managed_by(
    ctx: &QueryCtx,
    key: &[u8],
    manager: AccountNumber,
) -> Result<bool, Error> {
    let Some(account) = account_of(ctx, key)? else {
        return Ok(false);
    };
    let bound = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let profile = match ctx.query(bound, &identity::Query::Profile { number: account })? {
        identity::Reply::Profile(profile) => profile,
        other => return Err(unexpected_reply(bound, "Profile", &other)),
    };
    Ok(profile.is_some_and(|profile| {
        matches!(
            profile.kind,
            Kind::Program { manager: by, standing: Standing::Active, .. } if by == manager
        )
    }))
}

pub(crate) fn account_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let bound = &ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query(bound, &identity::Query::OfKey { key: key.to_vec() }) {
        Ok(identity::Reply::Number(account)) => Ok(account),
        Ok(other) => Err(unexpected_reply(bound, "Account", &other)),
        Err(refusal) if refusal.code == code::UNAUTHORIZED => Ok(None),
        Err(refusal) => Err(refusal),
    }
}

pub(crate) fn ordinary(motion: &Motion) -> bool {
    !matches!(
        motion,
        Motion::ImportProtocol(_) | Motion::Upgrade(_) | Motion::Core(_) | Motion::Web { .. }
    )
}

pub(crate) fn motions(
    ctx: &QueryCtx,
    page: &PageRequest,
    includes: impl Fn(&Motion) -> bool,
) -> Result<crate::Reply, Error> {
    let validators = validators(ctx)?;
    let prefix = VOTES.key(&());
    let listing = page.listing(ctx, prefix.clone())?;
    let scan = listing.scan_ahead(&prefix);
    let mut rows = Vec::new();
    for (record, mut voters) in VOTES.scan(ctx, scan)? {
        let motion: Motion =
            abi::decode(&record).map_err(|refusal| corrupt("votes/", &record, refusal.sentence))?;
        voters.retain(|voter| validators.contains(voter));
        rows.push((VOTES.key(&record), Pending { motion, voters }));
    }
    let mut page = listing.reply(rows);
    page.items.retain(|pending| includes(&pending.motion));
    Ok(crate::Reply::Motions {
        needed: quorum(validators.len()) as u64,
        page,
    })
}

fn admissible(ctx: &QueryCtx, motion: &Motion) -> Result<(), Error> {
    match motion {
        Motion::Promote { key } => promotable(ctx, key),
        Motion::Demote { key } => demotable(ctx, key),
        Motion::Remove { key } => removable(ctx, key),
        Motion::Door { open } => door_moves(ctx, *open),
        Motion::Role { role, .. } => ctx.env().role(role).map(drop),
        Motion::Queries { policy } => queries_move(ctx, *policy),
        Motion::ImportProtocol(_) | Motion::Upgrade(_) => {
            let env = ctx.env();
            crate::schedule::Schedule::read(ctx)?.permits(&env.chain_id, env.height, motion)
        }
        Motion::Core(core) => crate::schedule::Schedule::read(ctx)?.binaries(ctx, core),
        Motion::Web { archive } => crate::serving::admits(ctx, archive),
    }
}

fn enact(ctx: &ExecCtx, motion: Motion) -> Result<(), Error> {
    match motion {
        Motion::Promote { key } => reseat(ctx, key, Role::Validator),
        Motion::Demote { key } => reseat(ctx, key, Role::Resident),
        Motion::Remove { key } => {
            remove(ctx, key);
            Ok(())
        }
        Motion::Door { open } => {
            DOOR.put(ctx, &open);
            Ok(())
        }
        Motion::Role { role, op } => {
            ctx.emit_raw(ctx.env().role(&role)?.clone(), op, Reply::Wanted);
            Ok(())
        }
        Motion::ImportProtocol(proposal) => {
            crate::schedule::import(ctx, proposal);
            Ok(())
        }
        Motion::Upgrade(change) => {
            crate::schedule::adopt(ctx, change);
            Ok(())
        }
        Motion::Queries { policy } => {
            QUERIES.put(ctx, &policy);
            Ok(())
        }
        Motion::Core(core) => crate::schedule::hold(ctx, core),
        Motion::Web { archive } => crate::serving::adopt(ctx, archive),
    }
}

fn promotable(ctx: &QueryCtx, key: &[u8]) -> Result<(), Error> {
    holding(ctx, key, Role::Resident).map(drop)
}

fn demotable(ctx: &QueryCtx, key: &[u8]) -> Result<(), Error> {
    let held = holding(ctx, key, Role::Validator)?;
    unseatable(ctx, &held)
}

fn removable(ctx: &QueryCtx, key: &[u8]) -> Result<(), Error> {
    let held = member(ctx, key)?;
    unseatable(ctx, &held)
}

fn member(ctx: &QueryCtx, key: &[u8]) -> Result<Membership, Error> {
    MEMBERS
        .get(ctx, &key.to_vec())?
        .ok_or_else(|| not_found("the key is not a member"))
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
    Ok(())
}

fn reseat(ctx: &ExecCtx, key: Vec<u8>, role: Role) -> Result<(), Error> {
    let held = member(ctx, &key)?;
    MEMBERS.put(ctx, &key, &Membership { role, ..held });
    Ok(())
}

fn remove(ctx: &ExecCtx, key: Vec<u8>) {
    for motion in [
        Motion::Promote { key: key.clone() },
        Motion::Demote { key: key.clone() },
        Motion::Remove { key: key.clone() },
    ] {
        VOTES.remove(ctx, &abi::encode(&motion));
    }
    HALOLESS.remove(ctx, &key);
    SPEAKS.remove(ctx, &key);
    MEMBERS.remove(ctx, &key);
}

fn room(ctx: &QueryCtx) -> Result<(), Error> {
    let cap = CAP
        .get(ctx)?
        .ok_or_else(|| corrupt("cap", b"", "valset records no member cap"))?;
    if MEMBERS.all(ctx)?.len() >= cap as usize {
        return Err(capacity(format!(
            "the network is full: it holds at most {cap} members"
        )));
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
    Ok(())
}

fn door_open(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(DOOR.get(ctx)?.unwrap_or(false))
}

fn quorum(validators: usize) -> usize {
    validators - (validators - 1) / 3
}

fn door_word(open: bool) -> &'static str {
    match open {
        true => "open",
        false => "closed",
    }
}
