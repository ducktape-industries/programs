//! What each op does to the list, and who may send it: an account itself, whoever manages it, or the
//! validators' vote, which stops and ends anybody.
use abi::open::Open;
use abi::{AccountNumber, BlobId, ProgramId, Scheme, role};
use identity_role::{
    Admission, Answering, CONSENT_NAMESPACE, Category, Change, Consent, Crossing, HANDED_OVER_KIND,
    HandedOver, KEY_CAME_KIND, KEY_GONE_KIND, Key, KeyCame, KeyGone, LinkId, Ownership, Party,
    Shown, Standing, StandingMoved, Status, USER_CREATED_KIND, UserCreated,
};
use program::{
    Error, ExecCtx, Origin, QueryCtx, already_exists, code, invalid, not_found, unauthorized,
    wrong_state,
};
use subscriptions_trait::Announced;

use crate::roll::{Accounts, Entry, Held, Is, Stop};

fn is_the_vote(ctx: &QueryCtx) -> bool {
    ctx.env().authority().is_ok()
}

fn sender(ctx: &QueryCtx) -> Option<AccountNumber> {
    ctx.env().sender.as_ref()?.account()
}

fn is_itself_or_its_manager(ctx: &QueryCtx, entry: &Entry) -> bool {
    let sender = sender(ctx);
    sender.is_some_and(|by| by == entry.number || entry.manager() == Some(by))
}

fn by_its_own(ctx: &QueryCtx, entry: &Entry) -> Result<(), Error> {
    let is_theirs = is_itself_or_its_manager(ctx, entry) || is_the_vote(ctx);
    match is_theirs {
        true => still_there(entry),
        false => Err(not_theirs(entry)),
    }
}

fn by_its_manager(ctx: &QueryCtx, entry: &Entry) -> Result<(), Error> {
    let Some(manager) = entry.manager() else {
        return Err(wrong_state(format!(
            "account {} is no agent, so nobody manages it",
            entry.number
        )));
    };
    let is_theirs = sender(ctx) == Some(manager) || is_the_vote(ctx);
    match is_theirs {
        true => still_there(entry),
        false => Err(not_theirs(entry)),
    }
}

fn not_theirs(entry: &Entry) -> Error {
    let signer = entry.manager().unwrap_or(entry.number);
    unauthorized(format!(
        "account {} is changed by account {signer}: ask it to sign this, through approvals",
        entry.number
    ))
}

fn still_there(entry: &Entry) -> Result<(), Error> {
    match entry.has_ended() {
        true => Err(wrong_state(format!(
            "account {} has ended for good: make another",
            entry.number
        ))),
        false => Ok(()),
    }
}

/// The account of the program at a role, which sends this as itself.
fn by_the_program_at(ctx: &QueryCtx, accounts: &Accounts, role: &str) -> Result<u64, Error> {
    let env = ctx.env();
    let by = match (&env.origin, env.role(role)) {
        (Origin::Program(program), Ok(fills)) if program == fills => accounts.program(program),
        _ => None,
    };
    let by = by
        .map(|entry| entry.number)
        .filter(|by| sender(ctx) == Some(*by));
    by.ok_or_else(|| {
        unauthorized(format!(
            "only the program at the role {role}, as itself, sends this"
        ))
    })
}

fn named(name: &str) -> Result<String, Error> {
    let name = name.trim();
    match name.is_empty() {
        true => Err(invalid("an account has a name: give it one")),
        false => Ok(name.to_owned()),
    }
}

fn is_a_word(ctx: &QueryCtx, accounts: &Accounts, party: &Party) -> Result<(), Error> {
    let is_there = match party {
        Party::Account(number) => accounts.get(*number).is_some(),
        Party::Program(program) => accounts.program(&ctx.runs_as(program)?).is_some(),
    };
    match is_there {
        true => Ok(()),
        false => Err(not_found(format!(
            "there is no {party:?} here: Find lists the accounts"
        ))),
    }
}

fn announce(ctx: &ExecCtx, number: AccountNumber, kind: &str, text: String, event: Vec<u8>) {
    let address = ducklink::path(&ctx.env().program, &[&number.to_string()]);
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: kind.to_owned(),
        by: sender(ctx),
        text,
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    };
    subscriptions_trait::announce(ctx, announced, None);
}

/// Announces how an account stands, where that is not how it stood.
fn stands(ctx: &ExecCtx, accounts: &Accounts, number: AccountNumber, stood: Standing) {
    let now = accounts.standing(number);
    if now != stood {
        let text = format!("account {number} is {}", now.kind());
        let account = number;
        let moved = abi::encode(&StandingMoved { account, now });
        announce(ctx, number, now.kind(), text, moved);
    }
}

/// The keys that go are kept with the height, and each is announced.
fn leaves(ctx: &ExecCtx, entry: &mut Entry, goes: impl Fn(&Held) -> bool) {
    let account = entry.number;
    for _ in 0..entry.leaves(ctx.env().height, goes) {
        let text = format!("a key of {} is gone", entry.card.name);
        let gone = abi::encode(&KeyGone { account });
        announce(ctx, account, KEY_GONE_KIND, text, gone);
    }
}

fn is_free(accounts: &Accounts, key: &[u8]) -> Result<(), Error> {
    if key.is_empty() {
        return Err(invalid("a key has bytes"));
    }
    match accounts.signing(key) {
        Some(entry) => Err(already_exists(format!(
            "this key is on account {}: RemoveKey takes it off that one first",
            entry.number
        ))),
        None => Ok(()),
    }
}

/// A key that comes to sign for an account reads for none from then on.
fn comes(
    ctx: &ExecCtx,
    accounts: &mut Accounts,
    number: AccountNumber,
    key: Key,
) -> Result<(), Error> {
    is_free(accounts, &key.key)?;
    for entry in &mut accounts.0 {
        leaves(ctx, entry, |held| held.key.key == key.key);
    }
    let held = Held {
        key,
        only_reads: false,
        until: None,
    };
    accounts.change(number)?.keys.push(held);
    Ok(())
}

pub(crate) fn create(ctx: &ExecCtx, name: String, scheme: Scheme) -> Result<(), Error> {
    if ctx.answers_its_own_alone()? {
        return Err(unauthorized(
            "this network lets nobody make an account of their own: somebody on it adds the key to theirs, or the validators' vote opens the network",
        ));
    }
    let mut accounts = Accounts::read(ctx)?;
    let name = named(&name)?;
    let text = format!("{name} came");
    let account = accounts.add(ctx, name, Is::Person).number;
    let key = Key {
        scheme,
        key: ctx.env().signer()?,
        label: None,
        added_at: ctx.env().time,
    };
    comes(ctx, &mut accounts, account, key)?;
    accounts.write(ctx);
    ctx.set_return_data(abi::encode(&account));
    let made = abi::encode(&UserCreated { account });
    announce(ctx, account, USER_CREATED_KIND, text, made);
    Ok(())
}

/// Whoever makes one for somebody else hands it to them once it is as they say.
pub(crate) fn make_agent(
    ctx: &ExecCtx,
    name: String,
    manager: Option<AccountNumber>,
    changes: Vec<Change>,
) -> Result<(), Error> {
    let mut accounts = Accounts::read(ctx)?;
    let agent = Is::Agent {
        manager: ctx.sender_account()?,
        is_taken_on: true,
        category: Category::Agent,
        script: None,
    };
    let number = accounts.add(ctx, named(&name)?, agent).number;
    changed(ctx, &mut accounts, number, changes)?;
    if let Some(manager) = manager {
        handed_to(ctx, &mut accounts, number, manager)?;
    }
    accounts.write(ctx);
    ctx.set_return_data(abi::encode(&number));
    Ok(())
}

/// A key on the account consents to one that signs this; whoever manages an agent sends it for one that
/// consents to itself.
pub(crate) fn add_key(
    ctx: &ExecCtx,
    scheme: Scheme,
    label: Option<String>,
    consent: Consent,
) -> Result<(), Error> {
    let env = ctx.env();
    let mut accounts = Accounts::read(ctx)?;
    let entry = accounts.entry(consent.account)?;
    still_there(entry)?;
    let on_it = entry.signs().find(|held| held.key == consent.key);
    let (key, consents_by) = match (on_it, &entry.is) {
        (Some(held), _) => (env.signer()?, held.scheme),
        (None, Is::Agent { .. }) => {
            by_its_manager(ctx, entry)?;
            (consent.key.clone(), scheme)
        }
        (None, Is::Person | Is::Program(_) | Is::Linked { .. }) => {
            return Err(unauthorized(
                "the consenting key is not on this account: sign the consent with one that is",
            ));
        }
    };
    if entry.signs().any(|held| held.key == key) {
        return Ok(());
    }
    if env.time > consent.expires_at {
        return Err(unauthorized("the consent has expired: ask for a new one"));
    }
    let admission = Admission {
        network: env.chain_id.clone(),
        scheme,
        key: key.clone(),
        generation: joined(&accounts, &key),
        account: consent.account,
        expires_at: consent.expires_at,
    };
    let (signed, proof) = (admission.preimage(), consent.proof);
    if !ctx.verify(consents_by, consent.key, CONSENT_NAMESPACE, signed, proof)? {
        return Err(unauthorized(
            "the consent does not verify: sign one for this key, this account and the key's Generation now",
        ));
    }
    let key = Key {
        scheme,
        key,
        label,
        added_at: env.time,
    };
    let account = consent.account;
    comes(ctx, &mut accounts, account, key)?;
    let text = format!("a key came to {}", accounts.entry(account)?.card.name);
    accounts.write(ctx);
    let came = abi::encode(&KeyCame { account });
    announce(ctx, account, KEY_CAME_KIND, text, came);
    Ok(())
}

pub(crate) fn joined(accounts: &Accounts, key: &[u8]) -> u64 {
    let on_each = accounts.0.iter().map(|entry| entry.joined(key).count());
    on_each.sum::<usize>() as u64
}

pub(crate) fn remove_key(ctx: &ExecCtx, number: AccountNumber, key: &[u8]) -> Result<(), Error> {
    let mut accounts = Accounts::read(ctx)?;
    let entry = accounts.entry(number)?;
    by_its_own(ctx, entry)?;
    let had = entry.keys.iter().any(|held| held.key.key == key);
    if !had {
        return Err(not_found(format!(
            "account {number} never had this key: Get lists its keys"
        )));
    }
    let signs = entry.signs().any(|held| held.key == key);
    let is_its_last = signs && entry.signs().count() == 1;
    let keeps_one = is_its_last && entry.manager().is_none();
    if keeps_one {
        return Err(wrong_state(
            "an account keeps its last key: add another before this one goes",
        ));
    }
    leaves(ctx, accounts.change(number)?, |held| held.key.key == key);
    accounts.write(ctx);
    Ok(())
}

pub(crate) fn add_reader_key(
    ctx: &ExecCtx,
    number: AccountNumber,
    scheme: Scheme,
    key: Vec<u8>,
    label: Option<String>,
) -> Result<(), Error> {
    let mut accounts = Accounts::read(ctx)?;
    by_its_own(ctx, accounts.entry(number)?)?;
    is_free(&accounts, &key)?;
    if accounts.reading(&key).is_some() {
        return Err(already_exists("this key reads as an account already"));
    }
    let added_at = ctx.env().time;
    let key = Key {
        scheme,
        key,
        label,
        added_at,
    };
    accounts.change(number)?.keys.push(Held {
        key,
        only_reads: true,
        until: None,
    });
    accounts.write(ctx);
    Ok(())
}

/// All of it in one go: what is refused leaves the account as it was.
pub(crate) fn set_account(
    ctx: &ExecCtx,
    number: AccountNumber,
    changes: Vec<Change>,
) -> Result<(), Error> {
    let mut accounts = Accounts::read(ctx)?;
    changed(ctx, &mut accounts, number, changes)?;
    accounts.write(ctx);
    Ok(())
}

fn changed(
    ctx: &ExecCtx,
    accounts: &mut Accounts,
    number: AccountNumber,
    changes: Vec<Change>,
) -> Result<(), Error> {
    by_its_own(ctx, accounts.entry(number)?)?;
    let updated_at = ctx.env().time;
    for change in changes {
        if let Change::Answers(whom) = change {
            answers(ctx, accounts, number, whom)?;
            continue;
        }
        let entry = accounts.change(number)?;
        match change {
            Change::Name(name) => {
                entry.card.name = named(&name)?;
                entry.card.updated_at = updated_at;
            }
            Change::Bio(bio) => {
                entry.card.bio = bio;
                entry.card.updated_at = updated_at;
            }
            Change::Avatar(picture) => {
                holds(ctx, format!("face/{number}"), picture)?;
                entry.card.avatar = picture;
                entry.card.updated_at = updated_at;
            }
            Change::Status(text) => {
                let set_by = ctx.env().actor();
                entry.status = text.map(|text| Status { text, set_by });
            }
            Change::Look { look, picture } => {
                holds(ctx, format!("look/{number}/{look:?}"), picture)?;
                entry.looks.retain(|shown| shown.look != look);
                let shown = picture.map(|picture| Shown { look, picture });
                entry.looks.extend(shown);
            }
            Change::Script(now) => {
                let Is::Agent { script, .. } = &mut entry.is else {
                    return Err(no_agent(number, "only one is run by a program"));
                };
                *script = now;
            }
            Change::Answers(_) => {}
        }
    }
    Ok(())
}

fn no_agent(number: AccountNumber, why: &str) -> Error {
    wrong_state(format!(
        "account {number} is no agent, and {why}: MakeAgent makes one"
    ))
}

fn answers(
    ctx: &ExecCtx,
    accounts: &mut Accounts,
    number: AccountNumber,
    whom: Answering,
) -> Result<(), Error> {
    let entry = accounts.entry(number)?;
    let Some(manager) = entry.manager() else {
        return Err(no_agent(number, "only one says whom it answers"));
    };
    let now = match (whom, &entry.answers) {
        (Answering::Whole(now), _) => now,
        (Answering::One { .. }, Ownership::Anyone) => Ownership::Anyone,
        (Answering::One { party, answered }, before) => with_or_without(before, party, answered),
        (Answering::NarrowedTo(party), before) => with_or_without(before, party, true),
    };
    let now = now.settled(Some(&Party::Account(manager)));
    let listed = now.listed().iter();
    let added = listed.filter(|party| !entry.answers.listed().contains(party));
    for party in added {
        is_a_word(ctx, accounts, party)?;
    }
    accounts.change(number)?.answers = now;
    Ok(())
}

fn with_or_without(answers: &Ownership, party: Party, answered: bool) -> Ownership {
    let others = answers.listed().iter().filter(|held| **held != party);
    let mut listed: Vec<Party> = others.cloned().collect();
    listed.extend(answered.then_some(party));
    Ownership::Listed(listed)
}

fn holds(ctx: &ExecCtx, line: String, picture: Option<BlobId>) -> Result<(), Error> {
    match picture {
        Some(picture) => ctx.blob_hold_on(picture, line),
        None => {
            ctx.blob_release_lines(line);
            Ok(())
        }
    }
}

/// Which stops the sender puts on an account and lifts: its own and its manager's is a pause, that of
/// whoever runs the network a bar.
fn stops_of(ctx: &QueryCtx, entry: &Entry) -> Result<Vec<Stop>, Error> {
    let has_none = matches!(entry.is, Is::Program(_) | Is::Linked { .. });
    if has_none {
        return Err(wrong_state(format!(
            "account {} is a program's or of another network, which this one doesn't stop",
            entry.number
        )));
    }
    still_there(entry)?;
    let pauses = entry.manager().is_some() && is_itself_or_its_manager(ctx, entry);
    let operates = match sender(ctx) {
        Some(sender) => ownership_role::operates(ctx, sender)?,
        None => false,
    };
    let bars = operates || is_the_vote(ctx);
    let stops = [(pauses, Stop::Paused), (bars, Stop::Barred)];
    let stops = stops.into_iter().filter(|(may, _)| *may);
    let stops: Vec<Stop> = stops.map(|(_, stop)| stop).collect();
    match stops.is_empty() {
        true => Err(not_theirs(entry)),
        false => Ok(stops),
    }
}

pub(crate) fn pause(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    let mut accounts = Accounts::read(ctx)?;
    let stood = accounts.standing(number);
    let stops = stops_of(ctx, accounts.entry(number)?)?;
    let height = ctx.env().height;
    let entry = accounts.change(number)?;
    if let Some(stop) = stops.first() {
        entry.stops.entry(*stop).or_insert(height);
    }
    accounts.write(ctx);
    stands(ctx, &accounts, number, stood);
    Ok(())
}

pub(crate) fn resume(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    let mut accounts = Accounts::read(ctx)?;
    let stood = accounts.standing(number);
    let lifts = stops_of(ctx, accounts.entry(number)?)?;
    let entry = accounts.change(number)?;
    let before = entry.stops.len();
    entry.stops.retain(|stop, _| !lifts.contains(stop));
    let lifted_none = before == entry.stops.len();
    let is_stopped_by_another = lifted_none && before > 0;
    if is_stopped_by_another {
        return Err(unauthorized(format!(
            "account {number} was stopped by the network: an operator of it or the validators' vote lets it act again"
        )));
    }
    accounts.write(ctx);
    stands(ctx, &accounts, number, stood);
    Ok(())
}

pub(crate) fn revoke(ctx: &ExecCtx, numbers: Vec<AccountNumber>) -> Result<(), Error> {
    let mut accounts = Accounts::read(ctx)?;
    let mut ended = Vec::new();
    for number in numbers {
        let entry = accounts.entry(number)?;
        if entry.has_ended() {
            continue;
        }
        if matches!(entry.is, Is::Program(_) | Is::Linked { .. }) {
            return Err(wrong_state(format!(
                "account {number} is a program's or of another network, which this one doesn't end"
            )));
        }
        by_its_own(ctx, entry)?;
        ended.push((number, accounts.standing(number)));
        let entry = accounts.change(number)?;
        leaves(ctx, entry, |_| true);
        entry.stops.insert(Stop::Ended, ctx.env().height);
        entry.looks.clear();
        entry.status = None;
        entry.card.avatar = None;
        entry.card.bio = None;
        ctx.blob_release_lines(format!("face/{number}"));
        ctx.blob_release_lines(format!("look/{number}/"));
    }
    accounts.write(ctx);
    for (number, stood) in ended {
        stands(ctx, &accounts, number, stood);
    }
    Ok(())
}

/// The agent is another's from now on, and acts for them where they made it themselves.
fn handed_to(
    ctx: &ExecCtx,
    accounts: &mut Accounts,
    number: AccountNumber,
    next: AccountNumber,
) -> Result<(), Error> {
    let entry = accounts.entry(number)?;
    if entry.manager() == Some(next) {
        return Ok(());
    }
    accounts.entry(next)?;
    if !accounts.acts(next) {
        return Err(wrong_state(format!(
            "account {next} doesn't act, so it takes nobody on: name one that does"
        )));
    }
    let entry = accounts.change(number)?;
    if let Is::Agent {
        manager,
        is_taken_on,
        ..
    } = &mut entry.is
    {
        *is_taken_on = false;
        *manager = next;
    }
    entry.answers = entry.answers.clone().settled(Some(&Party::Account(next)));
    let handed = HandedOver {
        account: number,
        manager: next,
    };
    let text = format!("account {next} manages account {number} now");
    announce(ctx, number, HANDED_OVER_KIND, text, abi::encode(&handed));
    Ok(())
}

pub(crate) fn block(ctx: &ExecCtx, whom: AccountNumber, blocked: bool) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    if by == whom {
        return Err(invalid("an account does not block itself"));
    }
    let mut accounts = Accounts::read(ctx)?;
    accounts.entry(whom)?;
    let entry = accounts.change(by)?;
    entry.blocks.retain(|held| *held != whom);
    entry.blocks.extend(blocked.then_some(whom));
    accounts.write(ctx);
    Ok(())
}

pub(crate) fn crossed(
    ctx: &ExecCtx,
    link: LinkId,
    account: AccountNumber,
    card: Open<Crossing>,
    pictured: bool,
) -> Result<(), Error> {
    let mut accounts = Accounts::read(ctx)?;
    by_the_program_at(ctx, &accounts, role::CROSSPOND)?;
    let Some(said) = card.read() else {
        return Err(Error::new(
            code::UNSUPPORTED,
            "this program was built before what the other network tells of an account: bring it up to date",
        ));
    };
    let kept = accounts.linked(link, account).map(|entry| entry.number);
    let is = Is::Linked {
        link,
        account,
        card,
    };
    let number = match kept {
        Some(number) => number,
        None => accounts.add(ctx, said.name.clone(), is.clone()).number,
    };
    let entry = accounts.change(number)?;
    let told_before = match &entry.is {
        Is::Linked { card, .. } => card.read().map(|card| card.updated_at),
        _ => None,
    };
    let is_older = told_before > Some(said.updated_at);
    if !is_older {
        let picture = said.avatar.filter(|_| pictured);
        holds(ctx, format!("face/{number}"), picture)?;
        entry.is = is;
        entry.card.name = said.name;
        entry.card.avatar = picture;
        entry.card.updated_at = ctx.env().time;
    }
    accounts.write(ctx);
    ctx.set_return_data(abi::encode(&number));
    Ok(())
}

pub(crate) fn told(ctx: &ExecCtx, told: abi::kernel::identity::Ask) -> Result<(), Error> {
    use abi::kernel::identity::Ask;
    ctx.env().kernel()?;
    let mut accounts = Accounts::read(ctx)?;
    match told {
        Ask::RegisterProgram { program } => {
            if accounts.program(&program).is_none() {
                accounts.add(ctx, program.clone(), Is::Program(program));
            }
        }
        Ask::RenameProgram { from, to } => {
            let number = match (accounts.program(&from), accounts.program(&to)) {
                (Some(entry), None) => entry.number,
                (None, Some(_)) => return Ok(()),
                (None, None) => return Err(not_found(format!("{from} has no account"))),
                (Some(_), Some(_)) => {
                    return Err(already_exists(format!("{to} has an account already")));
                }
            };
            let entry = accounts.change(number)?;
            entry.is = Is::Program(to.clone());
            if entry.card.name == from {
                entry.card.name = to;
            }
        }
        other => return Err(program::kernel_unasked(&abi::kernel::Ask::Identity(other))),
    }
    accounts.write(ctx);
    Ok(())
}

/// Whatever names a program by the id it ran under names it by the one it runs under now.
pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let follow = |id: &mut ProgramId| {
        if id == from {
            *id = to.to_owned();
        }
    };
    let mut accounts = Accounts::read(ctx)?;
    for entry in &mut accounts.0 {
        if let Is::Agent {
            script: Some(script),
            ..
        } = &mut entry.is
        {
            follow(&mut script.calls);
        }
        if let Ownership::Listed(parties) = &mut entry.answers {
            for party in parties {
                if let Party::Program(program) = party {
                    follow(program);
                }
            }
        }
    }
    accounts.write(ctx);
    Ok(())
}
