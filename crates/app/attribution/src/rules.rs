//! What each op checks and writes: an object's relations replaced at a later revision, the
//! difference recorded as changes, and each change handed to the program its recipient's
//! script calls, when that recipient is an active program account and the program registered.
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx, Reply, invalid, stale, unexpected_reply};

use identity_contract::{Kind as Account, Moderation as _, Profile, Standing};
use notifications_trait::{HEARD_KIND, heard_at, hears_at};
use subscriptions_trait::Announced;

use notifications_contract::tables::{ENDS, NOTICES, RECEIVED, RECEIVED_ON};

use crate::alerts::{Strengths, raise};
use crate::reader::Reader;
use crate::state::{
    ADDED, CHANGES, FOLLOWS, LIVE_NOTICES, NOTICE_WALK, NOTICES_SINCE, NOTIFIERS, OBJECTS, OF,
    ObjectKey, READ_AT, READ_LAST, READS, REGISTERED, SEQ, TIMES, UNTAKEN, Walk, newest_first,
};
use crate::{
    AccountNumber, Actor, Change, KeptRead, Kind, Noted, Notice, Object, PageRequest, PageResponse,
    ProgramId, Reason, Relation, Relations, Report, SealedRead, Source, Strength, Transfer,
};

/// What a program says of one object of its own: at the revision it gives, or, by the trait, at the
/// one after the last.
pub(crate) struct Reported {
    object: Object,
    revision: Option<u64>,
    actor: Actor,
    relations: Vec<Noted>,
    transfers: Vec<Transfer>,
}

impl From<Report> for Reported {
    fn from(report: Report) -> Reported {
        Reported {
            object: report.object,
            revision: Some(report.revision),
            actor: report.actor,
            relations: report.relations,
            transfers: report.transfers,
        }
    }
}

impl From<notifications_trait::Report> for Reported {
    fn from(report: notifications_trait::Report) -> Reported {
        Reported {
            object: report.object,
            revision: None,
            actor: report.actor,
            relations: report.relations,
            transfers: Vec::new(),
        }
    }
}

type Held = BTreeMap<(AccountNumber, Reason), Vec<u8>>;
pub(crate) type Kinds = BTreeMap<(AccountNumber, Reason), Kind>;

fn object_key(source: &Source) -> ObjectKey {
    (
        source.program.clone(),
        source.object.kind().to_owned(),
        source.object.id().to_owned(),
    )
}

pub(crate) fn names_newest_first(
    ctx: &QueryCtx,
    program: &ProgramId,
) -> Result<Vec<ProgramId>, Error> {
    let mut names = Vec::new();
    let mut next = Some(program.clone());
    while let Some(name) = next.filter(|name| !names.contains(name)) {
        next = FOLLOWS.get(ctx, &name)?;
        names.push(name);
    }
    Ok(names)
}

fn placed(ctx: &QueryCtx, asked: &ObjectKey) -> Result<ObjectKey, Error> {
    let (program, kind, id) = asked;
    let kept = (names_newest_first(ctx, program)?.into_iter())
        .map(|name| (name, kind.clone(), id.clone()))
        .find(|at| OBJECTS.has(ctx, at));
    Ok(kept.unwrap_or_else(|| asked.clone()))
}

type Added = BTreeMap<(AccountNumber, Reason), u64>;

fn added_at(ctx: &QueryCtx, key: &ObjectKey) -> Result<Added, Error> {
    if let Some(kept) = ADDED.get(ctx, key)? {
        let added = kept.into_iter();
        return Ok(added.map(|(to, why, seq)| ((to, why), seq)).collect());
    }
    let mut added = BTreeMap::new();
    for (_, _, _, seq) in OF.scan(ctx, OF.prefix_of(key))? {
        let change = change(ctx, seq)?;
        let holds = matches!(change.kind, Kind::Added | Kind::TransferredIn { .. });
        if holds {
            added.insert((change.recipient, change.reason), seq);
        }
    }
    Ok(added)
}

fn keep_added(ctx: &ExecCtx, key: &ObjectKey, added: Added) {
    let kept = added.into_iter().map(|((to, why), seq)| (to, why, seq));
    ADDED.put(ctx, key, &kept.collect());
}

pub(crate) fn unnamed(reason: &Reason) -> bool {
    matches!(reason, Reason::Defined(name) if name.is_empty())
}

fn well_formed(report: &Reported) -> Result<(), Error> {
    report.object.well_named()?;
    let actor_named = match &report.actor {
        Actor::Account(number) => *number != 0,
        Actor::Key(key) => !key.is_empty(),
        Actor::Program(program) => !program.is_empty(),
        Actor::System => true,
    };
    if !actor_named {
        return Err(invalid(
            "name who acted: an account other than 0, a key, a program or the system",
        ));
    }
    let mut seen = BTreeSet::new();
    for relation in &report.relations {
        if relation.recipient == 0 {
            return Err(invalid(
                "account 0 is nobody: give each relation the number of the account it concerns",
            ));
        }
        if unnamed(&relation.reason) {
            return Err(invalid(
                "a defined reason needs a name, like thread in {\"defined\": \"thread\"}",
            ));
        }
        let distinct = seen.insert((relation.recipient, relation.reason.clone()));
        if !distinct {
            return Err(invalid(format!(
                "account {} relates twice for {:?}: list each account once for each reason",
                relation.recipient, relation.reason
            )));
        }
    }
    Ok(())
}

fn held(relations: &[Relation]) -> Held {
    relations
        .iter()
        .map(|relation| {
            (
                (relation.recipient, relation.reason.clone()),
                relation.detail.clone(),
            )
        })
        .collect()
}

fn kinds(before: &Held, after: &Held, transfers: &[Transfer]) -> Result<Kinds, Error> {
    let mut kinds = BTreeMap::new();
    for key in after.keys().filter(|key| !before.contains_key(*key)) {
        kinds.insert(key.clone(), Kind::Added);
    }
    for key in before.keys().filter(|key| !after.contains_key(*key)) {
        kinds.insert(key.clone(), Kind::Withdrawn);
    }
    for Transfer { reason, from, to } in transfers {
        let withdrawn = kinds.get(&(*from, reason.clone())) == Some(&Kind::Withdrawn);
        let added = kinds.get(&(*to, reason.clone())) == Some(&Kind::Added);
        let matches_the_diff = withdrawn && added;
        if !matches_the_diff {
            return Err(invalid(format!(
                "the transfer of {reason:?} from {from} to {to} matches no withdrawal and addition"
            )));
        }
        kinds.insert((*from, reason.clone()), Kind::TransferredOut { to: *to });
        kinds.insert((*to, reason.clone()), Kind::TransferredIn { from: *from });
    }
    Ok(kinds)
}

pub(crate) fn report(ctx: &ExecCtx, reports: Vec<Reported>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    for report in reports {
        report_one(ctx, &program, report)?;
    }
    Ok(())
}

fn profile(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Profile>, Error> {
    use identity_contract::{Query, Reply};
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(identity, &Query::Profile { number })? {
        Reply::Profile(profile) => Ok(profile),
        other => Err(unexpected_reply(identity, "Profile", &other)),
    }
}

fn scripted(profile: &Profile) -> Option<&ProgramId> {
    let Account::Program {
        standing: Standing::Active,
        script: Some(script),
        ..
    } = &profile.kind
    else {
        return None;
    };
    Some(&script.calls)
}

/// How the program that acts for an account comes to hear what concerns it: as an activity, or, where
/// it registered before it heard those, as the op it named.
enum Hand {
    Announced(String),
    To(ProgramId, Vec<u8>),
}

fn handed_to(ctx: &ExecCtx, recipient: AccountNumber) -> Result<Option<Hand>, Error> {
    let Some(profile) = profile(ctx, recipient)? else {
        return Ok(None);
    };
    let Some(calls) = scripted(&profile) else {
        return Ok(None);
    };
    if let Some(deliver) = still_registered(ctx, calls)? {
        return Ok(Some(Hand::To(calls.clone(), deliver)));
    }
    Ok(heard_at(&ctx.env().program, recipient).map(Hand::Announced))
}

/// The op `program` is handed changes by, until it hears them by its subscription: its registration
/// goes then, and what it could not take before is announced to it. A subscriptions that can't say who
/// hears, as one from before its trait while a round of updates lands, has nobody who does.
pub(crate) fn still_registered(
    ctx: &ExecCtx,
    program: &ProgramId,
) -> Result<Option<Vec<u8>>, Error> {
    let Some(deliver) = REGISTERED.get(ctx, program)? else {
        return Ok(None);
    };
    let hears_by_the_trait = match hears_at(&ctx.env().program) {
        Some(at) => subscriptions_trait::is_heard(ctx, at, Some(program.clone())).unwrap_or(false),
        None => false,
    };
    if !hears_by_the_trait {
        return Ok(Some(deliver));
    }
    REGISTERED.remove(ctx, program);
    for untaken in UNTAKEN.scan(ctx, UNTAKEN.prefix_of(program))? {
        UNTAKEN.remove(ctx, &untaken);
        let change = change(ctx, untaken.1)?;
        let at = heard_at(&ctx.env().program, change.recipient);
        if let Some(at) = at.filter(|_| still_so(ctx, &change)) {
            announce(ctx, at, &change);
        }
    }
    Ok(None)
}

/// Whether the change is the last that was said of its recipient and its reason.
fn still_so(ctx: &QueryCtx, change: &Change) -> bool {
    let at = placed(ctx, &object_key(&change.source));
    let added = at.and_then(|at| added_at(ctx, &at));
    let since = added.map(|added| {
        added
            .get(&(change.recipient, change.reason.clone()))
            .copied()
    });
    match since {
        Ok(Some(since)) => since == change.seq,
        Ok(None) => !begins(&change.kind),
        Err(_) => false,
    }
}

fn announce(ctx: &ExecCtx, at: String, change: &Change) {
    let announced = Announced {
        addresses: vec![at],
        kind: HEARD_KIND.to_owned(),
        by: None,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(change),
    };
    subscriptions_trait::announce(ctx, announced, Some(vec![change.recipient]));
}

fn notices_since(ctx: &ExecCtx, next: u64) -> Result<u64, Error> {
    if let Some(since) = NOTICES_SINCE.get(ctx)? {
        return Ok(since);
    }
    NOTICES_SINCE.put(ctx, &next);
    Ok(next)
}

fn strength_ended(
    ctx: &QueryCtx,
    recipient: AccountNumber,
    since: u64,
    notices_since: u64,
) -> Result<Option<Strength>, Error> {
    let recorded_before_notices = since < notices_since;
    Ok(match NOTICES.get(ctx, &(recipient, since))? {
        Some(strength) => Some(strength),
        None if recorded_before_notices => Some(Strength::Quiet),
        None => None,
    })
}

pub(crate) fn begins(kind: &Kind) -> bool {
    matches!(kind, Kind::Added | Kind::TransferredIn { .. })
}

fn blocking(
    ctx: &QueryCtx,
    actor: &Actor,
    kinds: &Kinds,
) -> Result<BTreeSet<AccountNumber>, Error> {
    let Actor::Account(actor) = actor else {
        return Ok(BTreeSet::new());
    };
    let told = kinds
        .iter()
        .filter(|(_, kind)| begins(kind))
        .map(|((recipient, _), _)| *recipient);
    ctx.those_who_block(*actor, told)
}

fn report_one(ctx: &ExecCtx, program: &ProgramId, report: Reported) -> Result<(), Error> {
    well_formed(&report)?;
    let mut strengths = Strengths::new();
    let mut relations = Vec::new();
    for noted in report.relations {
        let made_by_its_recipient = report.actor == Actor::Account(noted.recipient);
        if let Some(strength) = noted.strength.filter(|_| !made_by_its_recipient) {
            strengths.insert((noted.recipient, noted.reason.clone()), strength);
        }
        relations.push(Relation {
            recipient: noted.recipient,
            reason: noted.reason,
            detail: noted.detail,
        });
    }
    let source = Source {
        program: program.clone(),
        object: report.object.clone(),
    };
    let key = object_key(&source);
    let at = placed(ctx, &key)?;
    let previous = OBJECTS.get(ctx, &at)?;
    let last = previous.as_ref().map(|previous| previous.revision);
    let revision = match report.revision {
        Some(revision) => revision,
        None => last.unwrap_or(0) + 1,
    };
    let reported = last.is_some_and(|last| revision <= last);
    if reported {
        return Err(stale(format!(
            "{program}/{}/{} was already reported at revision {} or later: give a revision above the last one",
            source.object.kind(),
            source.object.id(),
            revision
        )));
    }
    let before = previous
        .map(|previous| held(&previous.relations))
        .unwrap_or_default();
    let after = held(&relations);
    let says_nothing_new = report.revision.is_none() && before == after;
    if says_nothing_new {
        return Ok(());
    }
    let kinds = kinds(&before, &after, &report.transfers)?;
    raise(ctx, program, &kinds, &mut strengths)?;
    let changed = !kinds.is_empty();
    let held_before = !before.is_empty();
    let mut added = match changed & held_before {
        true => added_at(ctx, &at)?,
        false => Added::new(),
    };
    let blocking = blocking(ctx, &report.actor, &kinds)?;
    relations.sort_by(|a, b| (a.recipient, &a.reason).cmp(&(b.recipient, &b.reason)));
    let row = Relations {
        source: source.clone(),
        revision,
        relations,
    };
    OBJECTS.put(ctx, &at, &row);
    let mut seq = SEQ.get(ctx)?.unwrap_or(0);
    let notices_since = notices_since(ctx, seq + 1)?;
    for ((recipient, reason), kind) in kinds {
        seq += 1;
        let detail = after
            .get(&(recipient, reason.clone()))
            .cloned()
            .unwrap_or_default();
        let change = Change {
            seq,
            source: source.clone(),
            revision,
            recipient,
            reason,
            kind,
            detail,
            actor: report.actor.clone(),
            cause: ctx.env().cause.clone(),
            height: ctx.env().height,
        };
        CHANGES.put(ctx, &seq, &change);
        let blocked = begins(&change.kind) && blocking.contains(&change.recipient);
        let strength = match blocked {
            true => None,
            false => strengths.get(&(change.recipient, change.reason.clone())),
        };
        match change.kind {
            Kind::Added | Kind::TransferredIn { .. } => {
                added.insert((change.recipient, change.reason.clone()), seq);
                if let Some(strength) = strength {
                    NOTICES.put(ctx, &(change.recipient, seq), strength);
                    LIVE_NOTICES.insert(ctx, &(change.recipient, newest_first(seq)));
                }
            }
            Kind::Withdrawn | Kind::TransferredOut { .. } => {
                let held = added.remove(&(change.recipient, change.reason.clone()));
                if let Some(since) = held {
                    let ended = strength_ended(ctx, change.recipient, since, notices_since)?;
                    if let Some(strength) = ended {
                        NOTICES.put(ctx, &(change.recipient, seq), &strength);
                        LIVE_NOTICES.remove(ctx, &(change.recipient, newest_first(since)));
                        ENDS.put(ctx, &seq, &since);
                    }
                }
            }
        }
        OF.insert(ctx, &(at.0.clone(), at.1.clone(), at.2.clone(), seq));
        let hand = match blocked {
            true => None,
            false => handed_to(ctx, change.recipient)?,
        };
        match hand {
            Some(Hand::Announced(at)) => announce(ctx, at, &change),
            Some(Hand::To(calls, deliver)) => {
                let is_work = change.reason == Reason::Assignment;
                if is_work && NOTIFIERS.has(ctx, program) {
                    UNTAKEN.insert(ctx, &(calls.clone(), seq));
                }
                let handed = [deliver, abi::encode(&change)].concat();
                ctx.emit_raw(calls, handed, Reply::Wanted);
            }
            None => {}
        }
    }
    if changed {
        keep_added(ctx, &at, added);
        TIMES.put(ctx, &ctx.env().height, &ctx.env().time);
    }
    SEQ.put(ctx, &seq);
    Ok(())
}

pub(crate) fn index_notices_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid(
            "a page of 0 reads nothing: give a limit of 1 or more",
        ));
    }
    let after = match NOTICE_WALK.get(ctx)? {
        Some(Walk::Done) => {
            return Ok(true);
        }
        Some(Walk::After(after)) => Some(after),
        None => None,
    };
    let next_seq = SEQ.get(ctx)?.unwrap_or(0) + 1;
    let notices_since = notices_since(ctx, next_seq)?;
    let batch = CHANGES.batch(ctx, after.as_deref(), limit)?;
    let mut standing: BTreeMap<ObjectKey, BTreeSet<u64>> = BTreeMap::new();
    let mut reached_the_notices = false;
    for (seq, change) in &batch.rows {
        if *seq >= notices_since {
            reached_the_notices = true;
            break;
        }
        let at = (change.recipient, *seq);
        match change.kind {
            Kind::Added | Kind::TransferredIn { .. } => {
                let made_by_another = change.actor != Actor::Account(change.recipient);
                let told_already = NOTICES.has(ctx, &at);
                if made_by_another && !told_already {
                    NOTICES.put(ctx, &at, &Strength::Quiet);
                }
                if made_by_another || told_already {
                    let object = placed(ctx, &object_key(&change.source))?;
                    let held = match standing.entry(object) {
                        Entry::Occupied(held) => held.into_mut(),
                        Entry::Vacant(unread) => {
                            let added = added_at(ctx, unread.key())?;
                            unread.insert(added.into_values().collect())
                        }
                    };
                    if held.contains(seq) {
                        LIVE_NOTICES.insert(ctx, &(change.recipient, newest_first(*seq)));
                    }
                }
            }
            Kind::Withdrawn | Kind::TransferredOut { .. } => {
                if !NOTICES.has(ctx, &at) {
                    NOTICES.put(ctx, &at, &Strength::Quiet);
                }
            }
        }
    }
    let walk = match batch.next {
        Some(next) if !reached_the_notices => Walk::After(next),
        _ => Walk::Done,
    };
    let done = matches!(walk, Walk::Done);
    NOTICE_WALK.put(ctx, &walk);
    Ok(done)
}

pub(crate) fn register(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    REGISTERED.put(ctx, &program, &deliver);
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let (from, to) = (from.to_owned(), to.to_owned());
    FOLLOWS.put(ctx, &to, &from);
    crate::words::renamed(ctx, &from, &to)?;
    crate::panels::renamed(ctx, &from, &to)?;
    if NOTIFIERS.has(ctx, &from) {
        NOTIFIERS.remove(ctx, &from);
        NOTIFIERS.insert(ctx, &to);
    }
    if let Some(deliver) = REGISTERED.get(ctx, &from)? {
        REGISTERED.remove(ctx, &from);
        if !REGISTERED.has(ctx, &to) {
            REGISTERED.put(ctx, &to, &deliver);
        }
    }
    for (_, seq) in UNTAKEN.scan(ctx, UNTAKEN.prefix_of(&from))? {
        UNTAKEN.remove(ctx, &(from.clone(), seq));
        UNTAKEN.insert(ctx, &(to.clone(), seq));
    }
    Ok(())
}

pub(crate) fn relations(ctx: &QueryCtx, source: &Source) -> Result<Option<Relations>, Error> {
    let asked = object_key(source);
    let Some(mut row) = OBJECTS.get(ctx, &placed(ctx, &asked)?)? else {
        return Ok(None);
    };
    let reader = Reader::asking(ctx)?;
    if !reader.holds(ctx, &source.program)? {
        row.relations.retain(|held| reader.is(held.recipient));
        if row.relations.is_empty() {
            return Ok(None);
        }
    }
    Ok(Some(Relations {
        source: source.clone(),
        ..row
    }))
}

pub(crate) fn changes(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Change>, Error> {
    let changes = CHANGES.range(ctx, page)?.map(|(_, change)| change);
    seen(ctx, changes)
}

fn seen(ctx: &QueryCtx, mut page: PageResponse<Change>) -> Result<PageResponse<Change>, Error> {
    let reader = Reader::asking(ctx)?;
    let mut items = Vec::new();
    for change in page.items {
        if reader.sees(ctx, &change)? {
            items.push(change);
        }
    }
    page.items = items;
    Ok(page)
}

fn change(ctx: &QueryCtx, seq: u64) -> Result<Change, Error> {
    CHANGES
        .get(ctx, &seq)?
        .ok_or_else(|| ::program::corrupt("change/", &seq.to_be_bytes(), "indexed but missing"))
}

pub(crate) fn change_at(ctx: &QueryCtx, seq: u64) -> Result<Option<Change>, Error> {
    let change = CHANGES.get(ctx, &seq)?;
    if let Some(change) = &change {
        Reader::asking(ctx)?.reads_change(ctx, change)?;
    }
    Ok(change)
}

fn from(page: &PageRequest, scope: Vec<u8>, after: Vec<u8>) -> PageRequest {
    match &page.after {
        Some(_) => page.clone(),
        None => PageRequest {
            after: Some(::abi::encode(&::store::Cursor {
                pin: 0,
                scope,
                after,
            })),
            limit: page.limit,
        },
    }
}

pub(crate) fn changes_of(
    ctx: &QueryCtx,
    source: &Source,
    page: &PageRequest,
) -> Result<PageResponse<Change>, Error> {
    let changes = OF
        .range_of(ctx, &placed(ctx, &object_key(source))?, page)?
        .try_map(|(_, _, _, seq)| change(ctx, seq))?;
    seen(ctx, changes)
}

pub(crate) fn registered(ctx: &QueryCtx) -> Result<Vec<ProgramId>, Error> {
    Ok(REGISTERED
        .all(ctx)?
        .into_iter()
        .map(|(program, _)| program)
        .collect())
}

pub(crate) fn notice_of(ctx: &QueryCtx, seq: u64, strength: Strength) -> Result<Notice, Error> {
    Ok(Notice {
        change: change(ctx, seq)?,
        strength,
    })
}

pub(crate) fn notices(
    ctx: &QueryCtx,
    recipient: AccountNumber,
    after: u64,
    page: &PageRequest,
) -> Result<PageResponse<Notice>, Error> {
    strengths_after(ctx, recipient, after, page)?
        .try_map(|((_, seq), strength)| notice_of(ctx, seq, strength))
}

type StrengthsPage = PageResponse<((AccountNumber, u64), Strength)>;

/// The numbers of an account's notices after `after`, each with its strength, to who may read them.
pub(crate) fn strengths_after(
    ctx: &QueryCtx,
    recipient: AccountNumber,
    after: u64,
    page: &PageRequest,
) -> Result<StrengthsPage, Error> {
    Reader::asking(ctx)?.reads(recipient)?;
    let start = NOTICES.key(&(recipient, after));
    let resumed = from(page, NOTICES.key(&recipient), start);
    NOTICES.range_of(ctx, &recipient, &resumed)
}

pub(crate) fn live_notices(
    ctx: &QueryCtx,
    recipient: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Notice>, Error> {
    Reader::asking(ctx)?.reads(recipient)?;
    LIVE_NOTICES
        .range_of(ctx, &recipient, page)?
        .try_map(|(_, since)| {
            let seq = newest_first(since);
            let strength = NOTICES.get(ctx, &(recipient, seq))?.ok_or_else(|| {
                ::program::corrupt("notice/", &seq.to_be_bytes(), "standing but missing")
            })?;
            notice_of(ctx, seq, strength)
        })
}

pub(crate) fn head(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(SEQ.get(ctx)?.unwrap_or(0))
}

pub(crate) fn notice(ctx: &QueryCtx, seq: u64) -> Result<Option<Notice>, Error> {
    let Some(change) = CHANGES.get(ctx, &seq)? else {
        return Ok(None);
    };
    let Some(strength) = NOTICES.get(ctx, &(change.recipient, seq))? else {
        return Ok(None);
    };
    Reader::asking(ctx)?.reads_notice(ctx, &change)?;
    Ok(Some(Notice { change, strength }))
}

pub(crate) fn received(ctx: &ExecCtx, through: u64) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let newest = SEQ.get(ctx)?.unwrap_or(0);
    let past_the_newest = through > newest;
    if past_the_newest {
        return Err(invalid(format!(
            "change {through} is past the newest change, {newest}: give the number of the last notice this device showed"
        )));
    }
    let held = RECEIVED.get(ctx, &account)?.unwrap_or(0);
    if through <= held {
        return Ok(());
    }
    RECEIVED.put(ctx, &account, &through);
    match ctx.env().signer() {
        Ok(device) => RECEIVED_ON.put(ctx, &account, &device),
        Err(_) => RECEIVED_ON.remove(ctx, &account),
    }
    Ok(())
}

pub(crate) fn received_by(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<u64>, Error> {
    Reader::asking(ctx)?.reads(account)?;
    RECEIVED.get(ctx, &account)
}

pub(crate) fn read(ctx: &ExecCtx, after: u64, reads: Vec<SealedRead>) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let named: BTreeSet<&[u8; 32]> = reads.iter().map(|read| &read.place).collect();
    if named.len() < reads.len() {
        return Err(invalid("a place stands twice in reads: name each once"));
    }
    let mut replaced = Vec::new();
    for read in &reads {
        let Some(kept) = READS.get(ctx, &(account, read.place))? else {
            continue;
        };
        if kept.at > after {
            return Err(stale(format!(
                "read {} is newer than {after}, the last this device had taken in: take it in first",
                kept.at
            )));
        }
        replaced.push(kept.at);
    }
    for at in replaced {
        READ_AT.remove(ctx, &(account, at));
    }
    let mut last = READ_LAST.get(ctx, &account)?.unwrap_or(0);
    for read in reads {
        last += 1;
        let place = read.place;
        READ_AT.put(ctx, &(account, last), &place);
        READS.put(ctx, &(account, place), &KeptRead { at: last, read });
    }
    READ_LAST.put(ctx, &account, &last);
    Ok(())
}

pub(crate) fn reads(
    ctx: &QueryCtx,
    account: AccountNumber,
    after: u64,
    page: &PageRequest,
) -> Result<PageResponse<KeptRead>, Error> {
    Reader::asking(ctx)?.reads(account)?;
    let start = READ_AT.key(&(account, after));
    let resumed = from(page, READ_AT.key(&account), start);
    READ_AT
        .range_of(ctx, &account, &resumed)?
        .try_map(|(_, place)| {
            READS
                .get(ctx, &(account, place))?
                .ok_or_else(|| ::program::corrupt("read/", &place, "numbered but missing"))
        })
}

pub(crate) fn standing(
    ctx: &QueryCtx,
    recipient: AccountNumber,
    seqs: Vec<u64>,
) -> Result<Vec<u64>, Error> {
    Reader::asking(ctx)?.reads(recipient)?;
    let stands = |seq: &u64| LIVE_NOTICES.has(ctx, &(recipient, newest_first(*seq)));
    Ok(seqs.into_iter().filter(stands).collect())
}
