//! What each op checks and writes: an object's relations replaced at a later revision, the
//! difference recorded as changes, and each change handed to the program its recipient's
//! script calls, when that recipient is an active program account and the program registered.
use programs_contract::renames::ReadRenames as _;
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx, Range, Reply, invalid, stale, unexpected_reply};

use identity_contract::{Kind as Account, Moderation as _, Profile, Standing};
use notifications_contract::tables::{ENDS, NOTICES, RECEIVED, RECEIVED_ON};
use programs_contract::renames::Renames;

use crate::reader::Reader;
use crate::state::{
    CHANGES, FOLLOWS, LIVE, LIVE_NOTICES, LIVE_WALK, NOTICE_WALK, NOTICES_SINCE, OBJECTS, OF,
    ObjectKey, READ_AT, READ_LAST, READS, REGISTERED, SEQ, TO, Walk, newest_first,
};
use crate::{
    AccountNumber, Actor, Change, KeptRead, Kind, Notice, PageRequest, PageResponse, ProgramId,
    Reason, Relation, Relations, Report, Rows, SealedRead, Source, Strength, Transfer,
};

type Held = BTreeMap<(AccountNumber, Reason), Vec<u8>>;

fn object_key(source: &Source) -> ObjectKey {
    (
        source.program.clone(),
        source.object.kind().to_owned(),
        source.object.id().to_owned(),
    )
}

fn placed(ctx: &QueryCtx, asked: &ObjectKey) -> Result<ObjectKey, Error> {
    let mut at = asked.clone();
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(at.0.clone()) {
            return Ok(asked.clone());
        }
        if OBJECTS.has(ctx, &at) {
            return Ok(at);
        }
        match FOLLOWS.get(ctx, &at.0)? {
            Some(from) => at.0 = from,
            None => return Ok(asked.clone()),
        }
    }
}

fn move_object(ctx: &ExecCtx, at: &ObjectKey, to: &ObjectKey) -> Result<(), Error> {
    OBJECTS.remove(ctx, at);
    for (_, _, _, seq) in OF.scan(ctx, OF.prefix_of(at))? {
        OF.remove(ctx, &(at.0.clone(), at.1.clone(), at.2.clone(), seq));
        OF.insert(ctx, &(to.0.clone(), to.1.clone(), to.2.clone(), seq));
    }
    Ok(())
}

fn added_at(
    ctx: &QueryCtx,
    key: &ObjectKey,
) -> Result<BTreeMap<(AccountNumber, Reason), u64>, Error> {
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

fn well_formed(report: &Report) -> Result<(), Error> {
    report.object.well_named()?;
    let actor_named = match &report.actor {
        Actor::Account(number) => *number != 0,
        Actor::Key(key) => !key.is_empty(),
        Actor::Program(program) => !program.is_empty(),
        Actor::System => true,
    };
    if !actor_named {
        return Err(invalid(
            "an actor is a live account, a key, a program, the system or a foreign user",
        ));
    }
    let mut seen = BTreeSet::new();
    for relation in &report.relations {
        if relation.recipient == 0 {
            return Err(invalid("a recipient is a live account"));
        }
        let unnamed = matches!(&relation.reason, Reason::Defined(name) if name.is_empty());
        if unnamed {
            return Err(invalid("a defined reason has a name"));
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

fn kinds(
    before: &Held,
    after: &Held,
    transfers: &[Transfer],
) -> Result<BTreeMap<(AccountNumber, Reason), Kind>, Error> {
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

pub(crate) fn report(ctx: &ExecCtx, reports: Vec<Report>) -> Result<(), Error> {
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

fn handed_to(
    ctx: &QueryCtx,
    recipient: AccountNumber,
) -> Result<Option<(ProgramId, Vec<u8>)>, Error> {
    let Some(profile) = profile(ctx, recipient)? else {
        return Ok(None);
    };
    let Some(calls) = scripted(&profile) else {
        return Ok(None);
    };
    Ok(REGISTERED
        .get(ctx, calls)?
        .map(|deliver| (calls.clone(), deliver)))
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

fn begins(kind: &Kind) -> bool {
    matches!(kind, Kind::Added | Kind::TransferredIn { .. })
}

fn blocking(
    ctx: &QueryCtx,
    actor: &Actor,
    kinds: &BTreeMap<(AccountNumber, Reason), Kind>,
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

fn report_one(ctx: &ExecCtx, program: &ProgramId, report: Report) -> Result<(), Error> {
    well_formed(&report)?;
    let mut strengths = BTreeMap::new();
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
    if at != key {
        move_object(ctx, &at, &key)?;
    }
    let reported = previous
        .as_ref()
        .is_some_and(|previous| report.revision <= previous.revision);
    if reported {
        return Err(stale(format!(
            "{program}/{}/{} was already reported at revision {}: read the latest revision before reporting a newer one",
            source.object.kind(),
            source.object.id(),
            report.revision
        )));
    }
    let before = previous
        .map(|previous| held(&previous.relations))
        .unwrap_or_default();
    let after = held(&relations);
    let kinds = kinds(&before, &after, &report.transfers)?;
    let blocking = blocking(ctx, &report.actor, &kinds)?;
    let lets_go = kinds
        .values()
        .any(|kind| matches!(kind, Kind::Withdrawn | Kind::TransferredOut { .. }));
    let added = match lets_go {
        true => added_at(ctx, &key)?,
        false => BTreeMap::new(),
    };
    relations.sort_by(|a, b| (a.recipient, &a.reason).cmp(&(b.recipient, &b.reason)));
    let row = Relations {
        source: source.clone(),
        revision: report.revision,
        relations,
    };
    OBJECTS.put(ctx, &key, &row);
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
            revision: report.revision,
            recipient,
            reason,
            kind,
            detail,
            actor: report.actor.clone(),
            cause: ctx.env().cause.clone(),
            height: ctx.env().height,
        };
        CHANGES.put(ctx, &seq, &change);
        TO.insert(ctx, &(change.recipient, seq));
        let blocked = begins(&change.kind) && blocking.contains(&change.recipient);
        let strength = match blocked {
            true => None,
            false => strengths.get(&(change.recipient, change.reason.clone())),
        };
        match change.kind {
            Kind::Added | Kind::TransferredIn { .. } => {
                LIVE.insert(ctx, &(change.recipient, newest_first(seq)));
                if let Some(strength) = strength {
                    NOTICES.put(ctx, &(change.recipient, seq), strength);
                    LIVE_NOTICES.insert(ctx, &(change.recipient, newest_first(seq)));
                }
            }
            Kind::Withdrawn | Kind::TransferredOut { .. } => {
                let held = added.get(&(change.recipient, change.reason.clone()));
                if let Some(&since) = held {
                    LIVE.remove(ctx, &(change.recipient, newest_first(since)));
                    let ended = strength_ended(ctx, change.recipient, since, notices_since)?;
                    if let Some(strength) = ended {
                        NOTICES.put(ctx, &(change.recipient, seq), &strength);
                        LIVE_NOTICES.remove(ctx, &(change.recipient, newest_first(since)));
                        ENDS.put(ctx, &seq, &since);
                    }
                }
            }
        }
        OF.insert(ctx, &(key.0.clone(), key.1.clone(), key.2.clone(), seq));
        let hand = match blocked {
            true => None,
            false => handed_to(ctx, change.recipient)?,
        };
        if let Some((calls, deliver)) = hand {
            ctx.emit_raw(calls, Change::payload(&deliver, &change), Reply::Wanted);
        }
    }
    SEQ.put(ctx, &seq);
    Ok(())
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("an index walk reads at least one object"));
    }
    let after = match LIVE_WALK.get(ctx)? {
        Some(Walk::Done) => {
            return Ok(true);
        }
        Some(Walk::After(after)) => Some(after),
        None => None,
    };
    let batch = OBJECTS.batch(ctx, after.as_deref(), limit)?;
    for (key, row) in &batch.rows {
        let added = added_at(ctx, key)?;
        for relation in &row.relations {
            let held = added.get(&(relation.recipient, relation.reason.clone()));
            if let Some(&since) = held {
                LIVE.insert(ctx, &(relation.recipient, newest_first(since)));
            }
        }
    }
    let walk = match batch.next {
        Some(next) => Walk::After(next),
        None => Walk::Done,
    };
    let done = matches!(walk, Walk::Done);
    LIVE_WALK.put(ctx, &walk);
    Ok(done)
}

pub(crate) fn index(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let answered = index_page(ctx, limit)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}

pub(crate) fn index_notices_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("a notices walk reads at least one change"));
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
                if made_by_another {
                    NOTICES.put(ctx, &at, &Strength::Quiet);
                    let standing = (change.recipient, newest_first(*seq));
                    if LIVE.has(ctx, &standing) {
                        LIVE_NOTICES.insert(ctx, &standing);
                    }
                }
            }
            Kind::Withdrawn | Kind::TransferredOut { .. } => {
                NOTICES.put(ctx, &at, &Strength::Quiet);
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

pub(crate) fn index_notices(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let answered = index_notices_page(ctx, limit)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}

pub(crate) fn register(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    REGISTERED.put(ctx, &program, &deliver);
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    FOLLOWS.put(ctx, &to.to_owned(), &from.to_owned());
    crate::words::renamed(ctx, from, to)?;
    crate::panels::renamed(ctx, from, to)?;
    let only = Some(REGISTERED.key(&from.to_owned()));
    let range = within(REGISTERED.prefix_of(&()), only.clone(), only);
    registered_renamed(ctx, &Renames::of(from, to), range)
}

pub(crate) fn migrate(ctx: &ExecCtx, height: u64, rows: Rows) -> Result<(), Error> {
    let renamed = ctx.renames(height)?;
    match rows {
        Rows::Objects { first, last } => {
            let at = |at: ObjectKey| OBJECTS.key(&at);
            let range = within(OBJECTS.prefix_of(&()), first.map(at), last.map(at));
            objects_renamed(ctx, &renamed, range)
        }
        Rows::Of { first, last } => {
            let at = |at: (ProgramId, String, String, u64)| OF.key(&at);
            let range = within(OF.prefix_of(&()), first.map(at), last.map(at));
            of_renamed(ctx, &renamed, range)
        }
        Rows::Registered { first, last } => {
            let at = |at: ProgramId| REGISTERED.key(&at);
            let range = within(REGISTERED.prefix_of(&()), first.map(at), last.map(at));
            registered_renamed(ctx, &renamed, range)
        }
    }
}

fn within(mut range: Range, first: Option<Vec<u8>>, last: Option<Vec<u8>>) -> Range {
    if let Some(first) = first {
        range.start = first;
    }
    if let Some(last) = last {
        range.end = Some([last, vec![0]].concat());
    }
    range
}

fn objects_renamed(ctx: &ExecCtx, renamed: &Renames, range: Range) -> Result<(), Error> {
    for ((program, kind, id), row) in OBJECTS.scan(ctx, range)? {
        let Some(to) = renamed.moved(&program).cloned() else {
            continue;
        };
        OBJECTS.remove(ctx, &(program, kind.clone(), id.clone()));
        let at = (to.clone(), kind, id);
        if OBJECTS.has(ctx, &at) {
            continue;
        }
        let source = Source {
            program: to,
            ..row.source
        };
        OBJECTS.put(ctx, &at, &Relations { source, ..row });
    }
    Ok(())
}

fn of_renamed(ctx: &ExecCtx, renamed: &Renames, range: Range) -> Result<(), Error> {
    for (program, kind, id, seq) in OF.scan(ctx, range)? {
        let Some(to) = renamed.moved(&program).cloned() else {
            continue;
        };
        OF.remove(ctx, &(program, kind.clone(), id.clone(), seq));
        OF.insert(ctx, &(to, kind, id, seq));
    }
    Ok(())
}

fn registered_renamed(ctx: &ExecCtx, renamed: &Renames, range: Range) -> Result<(), Error> {
    for (program, deliver) in REGISTERED.scan(ctx, range)? {
        let Some(to) = renamed.moved(&program) else {
            continue;
        };
        REGISTERED.remove(ctx, &program);
        if !REGISTERED.has(ctx, to) {
            REGISTERED.put(ctx, to, &deliver);
        }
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

pub(crate) fn live_to(
    ctx: &QueryCtx,
    recipient: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Change>, Error> {
    Reader::asking(ctx)?.reads(recipient)?;
    LIVE.range_of(ctx, &recipient, page)?
        .try_map(|(_, since)| change(ctx, newest_first(since)))
}

pub(crate) fn changes_to(
    ctx: &QueryCtx,
    recipient: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Change>, Error> {
    Reader::asking(ctx)?.reads(recipient)?;
    TO.range_of(ctx, &recipient, page)?
        .try_map(|(_, seq)| change(ctx, seq))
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

pub(crate) fn changes_to_after(
    ctx: &QueryCtx,
    recipient: AccountNumber,
    after: u64,
    page: &PageRequest,
) -> Result<PageResponse<Change>, Error> {
    let resumed = from(page, TO.key(&recipient), TO.key(&(recipient, after)));
    changes_to(ctx, recipient, &resumed)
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

fn notice_of(ctx: &QueryCtx, seq: u64, strength: Strength) -> Result<Notice, Error> {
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
    Reader::asking(ctx)?.reads(recipient)?;
    let start = NOTICES.key(&(recipient, after));
    let resumed = from(page, NOTICES.key(&recipient), start);
    NOTICES
        .range_of(ctx, &recipient, &resumed)?
        .try_map(|((_, seq), strength)| notice_of(ctx, seq, strength))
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
    Reader::asking(ctx)?.reads_change(ctx, &change)?;
    Ok(Some(Notice { change, strength }))
}

pub(crate) fn received(ctx: &ExecCtx, through: u64) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let newest = SEQ.get(ctx)?.unwrap_or(0);
    let past_the_newest = through > newest;
    if past_the_newest {
        return Err(invalid(format!(
            "change {through} is past the newest change, {newest}"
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
        return Err(invalid("each place is named once"));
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
