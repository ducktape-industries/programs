//! The execute path: who acts, which op, what it needs of the access program, and the
//! repository ops (create, configure, push, stage, receive, protect, delete a branch). Change ops live
//! in `changes`.

use crate::PROGRAM;
use ::program::{AccountNumber, BlobId, Error, HashKind, Need, Party, Resource};
use ::program::{
    ExecCtx, QueryCtx, already_exists, capacity, decoded, invalid, not_found, stale, unauthorized,
    wrong_state,
};
use identity_role::RequireAccount as _;
use std::collections::{BTreeMap, BTreeSet};

use gitcore::server::{Policy, RefUpdate, Taken};
use gitcore::wire::receive::{RefCommand, parse_request};
use gitcore::{Error as GitError, Hash, Limits, Oid, server};

use crate::changes::check_branch;
use crate::objects::{ObjectWriter, object_not_held};
use crate::spine::{Reads, Shortened};
use crate::stages::Upload;
use crate::state::{
    ARCHIVED, MERGED_SOURCES, PROTECTED, REFS, REPOS_DEFAULTING_TO_OWNER, delete_ref,
    first_ref_under, holds_ref, load_bounds, load_change, load_ref, load_repo, open_changes_using,
    parse_oid, protected, ref_key, repo_exists, repo_hash, save_bounds, save_repo, set_ref,
    storage,
};
use crate::{
    Bounds, Op, PACK_KIND, PackFrom, Principal, Received, RefDecided, RefMove, Repo, Settings,
    change_key, repo_key, settings_key, valid_repo_name,
};

pub(crate) fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
    let bounds: Bounds = decoded(PROGRAM, "Bounds", params)?;
    let usable = bounds.page_size > 0
        && bounds.log_walk > 0
        && bounds.tree_walk > 0
        && bounds.blob_bytes > 0
        && bounds.record_bytes > 0
        && bounds.diff_bytes >= bounds.blob_bytes;
    if !usable {
        return Err(invalid(
            "bounds need a positive page size and positive read/record budgets; diff_bytes >= blob_bytes",
        ));
    }
    save_bounds(ctx, &bounds);
    crate::listing::index_repos(ctx, 1).map(drop)
}

pub(crate) fn touch(ctx: &ExecCtx, name: &str, height: u64) -> Result<(), Error> {
    let mut repo = load_repo(ctx, name)?;
    repo.last_activity = height;
    save_repo(ctx, name, &repo)?;
    crate::state::wrote(ctx)
}

pub(crate) fn begun(
    ctx: &ExecCtx,
    actor: &Principal,
    name: &str,
    hash: HashKind,
) -> Result<Repo, Error> {
    if !valid_repo_name(name) {
        return Err(invalid(format!(
            "{name:?} is not a repository name. {}",
            crate::REPO_NAME_RULE
        )));
    }
    if let Some(account) = crate::space_of(name) {
        ctx.require_account(account)?;
        in_its_space(ctx, actor, account)?;
    }
    if repo_exists(ctx, name) {
        return Err(already_exists(format!(
            "a repository named {name} exists: choose a new name or open the existing repository"
        )));
    }
    Ok(Repo {
        hash,
        owner: actor.clone(),
        settings: Settings::default(),
        refs_count: 0,
        last_activity: 0,
    })
}

pub(crate) fn create(
    ctx: &ExecCtx,
    actor: &Principal,
    name: &str,
    hash: HashKind,
) -> Result<(), Error> {
    let repo = begun(ctx, actor, name, hash)?;
    let custody = crate::state::Custody {
        owner: actor.clone(),
        rev: 0,
    };
    crate::state::CUSTODY.put(ctx, &name.to_owned(), &custody);
    let settings = crate::state::SettingsCustody {
        owner: actor.clone(),
        rev: 0,
    };
    crate::state::SETTINGS_CUSTODY.put(ctx, &name.to_owned(), &settings);
    REPOS_DEFAULTING_TO_OWNER.insert(ctx, &name.to_owned());
    crate::listing::created(ctx, name, actor)?;
    crate::finding::repository_named(ctx, name);
    save_repo(ctx, name, &repo)
}

fn in_its_space(ctx: &QueryCtx, actor: &Principal, account: AccountNumber) -> Result<(), Error> {
    let the_kernel_asked_access = ctx.env().roles.get(abi::role::ACCESS).is_some();
    let its_own = *actor == Principal::Account(account);
    match its_own || the_kernel_asked_access || ctx.env().kernel().is_ok() {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "~{account}/ is account {account}'s space, where it alone creates a repository: name this one in your own space, or in none"
        ))),
    }
}

pub(crate) fn configure(ctx: &ExecCtx, name: &str, settings: Settings) -> Result<(), Error> {
    let mut repo = load_repo(ctx, name)?;
    let head_is_a_ref = server::valid_ref_name(&settings.head);
    if !head_is_a_ref {
        return Err(invalid(format!(
            "head names a branch whole, like refs/heads/main, not {:?}",
            String::from_utf8_lossy(&settings.head)
        )));
    }
    crate::roots::opens_on(ctx, name, &repo, &settings.head)?;
    repo.settings = settings;
    save_repo(ctx, name, &repo)
}

pub(crate) struct SettingsFields {
    pub head: Option<Vec<u8>>,
    pub allow_force: Option<bool>,
    pub allow_delete: Option<bool>,
}

pub(crate) fn edit_settings(
    ctx: &ExecCtx,
    name: &str,
    fields: SettingsFields,
) -> Result<(), Error> {
    let repo = load_repo(ctx, name)?;
    let mut settings = repo.settings.clone();
    if let Some(head) = fields.head {
        let has_refs = repo.refs_count > 0;
        if has_refs && load_ref(ctx, name, &head, repo_hash(&repo))?.is_none() {
            let shown = String::from_utf8_lossy(&head);
            return Err(not_found(format!(
                "{name} has no ref {shown} to open on: name one it has"
            )));
        }
        settings.head = head;
    }
    settings.allow_force = fields.allow_force.unwrap_or(settings.allow_force);
    settings.allow_delete = fields.allow_delete.unwrap_or(settings.allow_delete);
    configure(ctx, name, settings)
}

pub(crate) fn archive(ctx: &ExecCtx, name: &str, archived: bool) -> Result<(), Error> {
    let repo = load_repo(ctx, name)?;
    let key = name.to_owned();
    match archived {
        true => ARCHIVED.insert(ctx, &key),
        false => ARCHIVED.remove(ctx, &key),
    }
    save_repo(ctx, name, &repo)
}

pub(crate) fn writable(ctx: &QueryCtx, op: &Op) -> Result<(), Error> {
    let exempt = matches!(op, Op::Archive { .. } | Op::Create { .. });
    match op.repo() {
        Some(name) if !exempt => unarchived(ctx, name),
        _ => Ok(()),
    }
}

pub(crate) fn unarchived(ctx: &QueryCtx, name: &str) -> Result<(), Error> {
    match crate::state::archived(ctx, name) {
        true => Err(wrong_state(format!(
            "{name} is archived: un-archive it (Archive with archived: false) to write to it"
        ))),
        false => Ok(()),
    }
}

pub(crate) fn changes_settings(op: &Op) -> bool {
    matches!(
        op,
        Op::RequireReview { .. }
            | Op::RequireStatus { .. }
            | Op::SetMergeDepth { .. }
            | Op::Configure { .. }
            | Op::SettingsEdit { .. }
            | Op::Protect { .. }
            | Op::Archive { .. }
            | Op::LivesAt { .. }
    )
}

#[allow(deprecated)]
pub(crate) fn governed<'o>(ctx: &QueryCtx, op: &'o Op) -> Option<&'o str> {
    match op {
        Op::RequireReview { repo, .. }
        | Op::RequireStatus { repo, .. }
        | Op::SetMergeDepth { repo, .. }
        | Op::Configure { repo, .. }
        | Op::SettingsEdit { repo, .. }
        | Op::Protect { repo, .. }
        | Op::Push { repo, .. }
        | Op::Receive { repo, .. }
        | Op::Merge { repo, .. }
        | Op::Stage { repo, .. }
        | Op::SquashMerge { repo, .. }
        | Op::DeleteBranch { repo, .. }
        | Op::Rebase { repo, .. }
        | Op::Archive { repo, .. }
        | Op::MergeAsk { repo, .. }
        | Op::Dispatch { repo, .. }
        | Op::LivesAt { repo, .. } => Some(repo),
        Op::Retarget { repo, .. } | Op::Prune { repo, .. } => {
            let continuing = identity_role::by_itself(ctx).is_ok_and(|itself| itself);
            (!continuing).then_some(repo.as_str())
        }
        Op::ChangeClose { repo, n } | Op::MergeLeave { repo, n } => {
            let sender = ctx.env().sender.clone();
            let authored = load_change(ctx, repo, *n)
                .is_ok_and(|change| sender.as_ref() == Some(&change.author));
            (!authored).then_some(repo.as_str())
        }
        Op::Create { .. }
        | Op::ChangeOpen { .. }
        | Op::ChangeEdit { .. }
        | Op::ChangeAmend { .. }
        | Op::ChangeRepoint { .. }
        | Op::ChangeRetarget { .. }
        | Op::ReviewSubmit { .. }
        | Op::DropWatch
        | Op::Status { .. }
        | Op::AdoptOwners { .. }
        | Op::Transferred { .. }
        | Op::Unstage { .. }
        | Op::CarryOn
        | Op::MergeStage { .. }
        | Op::MergeStageRefused { .. }
        | Op::TellApproval { .. }
        | Op::LetChecksGo { .. }
        | Op::SetFileLimit { .. }
        | Op::Tool(_) => None,
    }
}

#[allow(deprecated)]
pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    let needs = match op {
        Op::Tool(tool) => return crate::tool::needs(ctx, tool),
        Op::RequireReview { repo, .. }
        | Op::RequireStatus { repo, .. }
        | Op::SetMergeDepth { repo, .. }
        | Op::Configure { repo, .. }
        | Op::SettingsEdit { repo, .. }
        | Op::Protect { repo, .. }
        | Op::Archive { repo, .. }
        | Op::LivesAt { repo, .. } => {
            vec![Need::write(settings_key(repo))]
        }
        Op::Push { repo, .. }
        | Op::Receive { repo, .. }
        | Op::Merge { repo, .. }
        | Op::Stage { repo, .. }
        | Op::SquashMerge { repo, .. }
        | Op::DeleteBranch { repo, .. }
        | Op::MergeAsk { repo, .. }
        | Op::Dispatch { repo, .. } => {
            vec![Need::write(repo_key(repo))]
        }
        Op::Retarget { repo, .. } | Op::Prune { repo, .. } => {
            match identity_role::by_itself(ctx)? {
                true => Vec::new(),
                false => vec![Need::write(repo_key(repo))],
            }
        }
        Op::ChangeClose { repo, n } | Op::MergeLeave { repo, n } => {
            let sender = ctx.env().sender.clone();
            let authored = load_change(ctx, repo, *n)
                .is_ok_and(|change| sender.as_ref() == Some(&change.author));
            match authored {
                true => Vec::new(),
                false => vec![Need::write(repo_key(repo))],
            }
        }
        Op::ChangeEdit { repo, n, .. }
        | Op::ChangeAmend { repo, n, .. }
        | Op::ChangeRepoint { repo, n, .. }
        | Op::ChangeRetarget { repo, n, .. } => match load_change(ctx, repo, *n) {
            Ok(_) => vec![Need::write(change_key(repo, *n))],
            Err(_) => Vec::new(),
        },
        Op::Rebase { repo, n, .. } => {
            let mut needs = vec![Need::write(repo_key(repo))];
            if load_change(ctx, repo, *n).is_ok() {
                needs.insert(0, Need::write(change_key(repo, *n)));
            }
            needs
        }
        Op::Create { repo, .. } => match crate::space_of(repo) {
            Some(account) => vec![Need::write(crate::space_key(account))],
            None => Vec::new(),
        },
        Op::ChangeOpen { .. }
        | Op::ReviewSubmit { .. }
        | Op::DropWatch
        | Op::Status { .. }
        | Op::AdoptOwners { .. }
        | Op::MergeStage { .. }
        | Op::MergeStageRefused { .. }
        | Op::TellApproval { .. }
        | Op::LetChecksGo { .. }
        | Op::SetFileLimit { .. }
        | Op::Transferred { .. }
        | Op::Unstage { .. }
        | Op::CarryOn => Vec::new(),
    };
    Ok(needs)
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    match crate::key_of(key) {
        Some(crate::AccessKey::Change { repo, n }) => change_resource(ctx, &repo, n),
        Some(crate::AccessKey::Space(account)) => space_resource(ctx, account),
        Some(crate::AccessKey::Repo(name)) => repo_resource(ctx, &name, false),
        Some(crate::AccessKey::Settings(name)) => repo_resource(ctx, &name, true),
        None => Ok(Resource::default()),
    }
}

fn space_resource(ctx: &QueryCtx, account: AccountNumber) -> Result<Resource, Error> {
    match ctx.holds_account(account)? {
        true => Ok(Resource {
            owner: Some(Party::Account(account)),
            default: Some(::program::Ownership::Owner),
        }),
        false => Ok(Resource::default()),
    }
}

fn repo_resource(ctx: &QueryCtx, name: &str, is_settings_key: bool) -> Result<Resource, Error> {
    if !repo_exists(ctx, name) {
        return Ok(Resource::default());
    }
    let owner = load_repo(ctx, name)?.owner.account().map(Party::Account);
    let defaults_to_owner = REPOS_DEFAULTING_TO_OWNER.has(ctx, &name.to_owned());
    let default = match (defaults_to_owner, is_settings_key) {
        (true, _) => Some(::program::Ownership::Owner),
        (false, true) => None,
        (false, false) => Some(::program::Ownership::Anyone),
    };
    Ok(Resource { owner, default })
}

pub(crate) fn push(
    ctx: &ExecCtx,
    actor: &Principal,
    name: &str,
    request: &[u8],
    pack: Option<BlobId>,
) -> Result<Vec<u8>, Error> {
    let mut repo = load_repo(ctx, name)?;
    let pack = match pack {
        Some(id) => held_pack(ctx, id)?,
        None => Vec::new(),
    };
    let bounds = load_bounds(ctx)?;
    let hash = repo_hash(&repo);
    let requested = requested_refs(request, hash);
    let refs = named_refs(ctx, name, &requested, hash)?;
    let policy = Policy {
        allow_force: repo.settings.allow_force,
        allow_delete: repo.settings.allow_delete,
        refs_only_merges_move: crate::line::moved_only_by_merges(ctx, name, &repo, &requested)?,
    };
    let mut objects = ObjectWriter::new(ctx, hash);
    let outcome = server::push(
        &mut objects,
        &refs,
        request,
        &pack,
        hash,
        &limits_of(&bounds),
        &policy,
        cap(bounds.push_walk),
    )
    .map_err(refusal_of)?;
    let upload = Upload {
        by: actor,
        repo: name,
    };
    if outcome.unpack_error.is_none() {
        objects.flush(Some(&upload), false)?;
    }
    for (reference, update) in &outcome.moves {
        let was_there = refs.contains_key(reference);
        if let Some(why) = move_ref(ctx, &upload, &mut repo, reference, update, was_there)? {
            return Err(wrong_state(why));
        }
    }
    save_repo(ctx, name, &repo)?;
    Ok(outcome.report)
}

pub(crate) fn nested_with(
    ctx: &QueryCtx,
    name: &str,
    reference: &[u8],
) -> Result<Option<String>, Error> {
    let slashes = reference
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'/');
    let over = slashes
        .map(|(at, _)| &reference[..at])
        .find(|folder| holds_ref(ctx, name, folder));
    let held = match over {
        Some(over) => Some(over.to_vec()),
        None => first_ref_under(ctx, name, &[reference, b"/"].concat())?,
    };
    Ok(held.map(|held| {
        let held = String::from_utf8_lossy(&held);
        format!(
            "{name} has {held}, and git keeps no ref whose name lies under another's, so nobody could clone both: give this one another name, or delete {held} first"
        )
    }))
}

fn move_ref(
    ctx: &ExecCtx,
    upload: &Upload,
    repo: &mut Repo,
    reference: &[u8],
    update: &RefUpdate,
    was_there: bool,
) -> Result<Option<String>, Error> {
    let name = upload.repo;
    match update {
        RefUpdate::Set(target) => {
            if !was_there {
                let refused = nested_with(ctx, name, reference)?;
                if refused.is_some() {
                    return Ok(refused);
                }
                repo.refs_count += 1;
            }
            set_ref(ctx, name, reference, target)?;
            upload.takes_a_ref(ctx, target)?;
        }
        RefUpdate::Delete => {
            repo.refs_count -= 1;
            delete_ref(ctx, name, reference)?;
        }
    }
    Ok(None)
}

struct Decided<'r> {
    reference: &'r RefMove,
    was_there: bool,
    decision: server::Decision,
}

pub(crate) fn receive(
    ctx: &ExecCtx,
    actor: &Principal,
    name: &str,
    pack: Option<PackFrom>,
    shallow: &[String],
    refs: &[RefMove],
) -> Result<Received, Error> {
    let mut repo = load_repo(ctx, name)?;
    let bounds = load_bounds(ctx)?;
    let hash = repo_hash(&repo);
    let mut objects = ObjectWriter::receiving(ctx, hash);
    let taken = match pack {
        Some(PackFrom { pack: id, from }) => {
            let shallow = shallow.iter().map(|oid| parse_oid(hash, oid));
            let shallow = shallow.collect::<Result<BTreeSet<Oid>, Error>>()?;
            let pack = held_pack(ctx, id)?;
            objects.read_a_pack(id, &pack).map_err(refusal_of)?;
            let limits = limits_of(&bounds);
            server::take_pack(&mut objects, &pack, cap(from), &shallow, hash, &limits)
                .map_err(refusal_of)?
        }
        None => Taken::default(),
    };
    let decided = match taken.next {
        Some(_) => Vec::new(),
        None => first_refs_decided(ctx, name, &repo, &objects, refs, cap(bounds.push_walk))?,
    };
    let goes_on = taken.next.is_some() || decided.len() < refs.len();
    let waits_for_a_ref = goes_on || refs.is_empty();
    let upload = Upload {
        by: actor,
        repo: name,
    };
    objects.flush(Some(&upload), waits_for_a_ref)?;
    let mut told = Vec::with_capacity(decided.len());
    for Decided {
        reference,
        was_there,
        decision,
    } in decided
    {
        let refused = match decision {
            Ok(update) => move_ref(ctx, &upload, &mut repo, &reference.name, &update, was_there)?,
            Err(refusal) => Some(String::from_utf8_lossy(refusal.as_bytes()).into_owned()),
        };
        told.push(RefDecided {
            name: reference.name.clone(),
            refused,
        });
    }
    save_repo(ctx, name, &repo)?;
    Ok(Received {
        refs: told,
        next: taken.next.map(|next| next as u64),
    })
}

fn first_refs_decided<'r>(
    ctx: &ExecCtx,
    name: &str,
    repo: &Repo,
    objects: &ObjectWriter<'_>,
    refs: &'r [RefMove],
    walk: usize,
) -> Result<Vec<Decided<'r>>, Error> {
    let hash = repo_hash(repo);
    let mut named = BTreeSet::new();
    let mut decided = Vec::new();
    for reference in refs {
        let id = |oid: &Option<String>| match oid {
            Some(oid) => parse_oid(hash, oid),
            None => Ok(hash.zero()),
        };
        let command = RefCommand {
            old: id(&reference.old)?,
            new: id(&reference.new)?,
            name: reference.name.clone(),
        };
        if objects.move_a_ref().is_err() {
            break;
        }
        let current = load_ref(ctx, name, &reference.name, hash)?;
        let only_this = std::slice::from_ref(&reference.name);
        let policy = Policy {
            allow_force: repo.settings.allow_force,
            allow_delete: repo.settings.allow_delete,
            refs_only_merges_move: crate::line::moved_only_by_merges(ctx, name, repo, only_this)?,
        };
        let first = named.insert(&reference.name);
        let decision = match first {
            true => server::decide(objects, current.as_ref(), &command, &policy, walk),
            false => Ok(Err(server::Refusal::Duplicate)),
        };
        let decision = match decision {
            Err(GitError::CapReached) => break,
            other => other.map_err(refusal_of)?,
        };
        objects.got_on();
        decided.push(Decided {
            reference,
            was_there: current.is_some(),
            decision,
        });
    }
    Ok(decided)
}

fn requested_refs(request: &[u8], hash: Hash) -> Vec<Vec<u8>> {
    match parse_request(request, hash) {
        Ok(parsed) => parsed
            .commands
            .into_iter()
            .map(|command| command.name)
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn named_refs(
    ctx: &QueryCtx,
    name: &str,
    requested: &[Vec<u8>],
    hash: Hash,
) -> Result<BTreeMap<Vec<u8>, Oid>, Error> {
    let mut refs = BTreeMap::new();
    for reference in requested {
        if let Some(target) = load_ref(ctx, name, reference, hash)? {
            refs.insert(reference.clone(), target);
        }
    }
    Ok(refs)
}

pub(crate) fn delete_branch(
    ctx: &ExecCtx,
    name: &str,
    branch: &[u8],
    expected: &str,
) -> Result<(), Error> {
    let mut repo = load_repo(ctx, name)?;
    check_branch(branch)?;
    let hash = repo_hash(&repo);
    let expected = parse_oid(hash, expected)?;
    let shown = String::from_utf8_lossy(branch);
    match load_ref(ctx, name, branch, hash)? {
        None => {
            return Err(not_found(format!(
                "{name} has no branch {shown}: the query RefNames with prefix refs/heads/ lists them, each by its full name"
            )));
        }
        Some(at) if at != expected => {
            return Err(stale(format!(
                "{shown} is at {}, not at the commit you named: read what is new there, then send it with that commit as expected",
                at.to_hex()
            )));
        }
        Some(_) => {}
    }
    if protected(ctx, name, &repo, branch) {
        return Err(wrong_state(format!(
            "{shown} is protected, as the repository's head always is: Protect with protected false lets go of any other branch"
        )));
    }
    if let Some(n) = open_changes_using(ctx, name, branch, 1)?.first() {
        return Err(wrong_state(format!(
            "open change #{n} has {shown} as its source or target: close, merge or retarget it before deleting the branch"
        )));
    }
    repo.refs_count -= 1;
    delete_ref(ctx, name, branch)?;
    save_repo(ctx, name, &repo)
}

pub(crate) fn prune(
    ctx: &ExecCtx,
    name: &str,
    prefix: &[u8],
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let mut repo = load_repo(ctx, name)?;
    if !prefix.starts_with(b"refs/") {
        return Err(invalid(
            "a prune's prefix starts a ref name, like refs/heads/ or refs/tags/",
        ));
    }
    let limit = crate::state::bounded(ctx, limit)?;
    crate::state::index_merged_sources_once(ctx, name)?;
    let bounds = load_bounds(ctx)?;
    let head = load_ref(ctx, name, &repo.settings.head, repo_hash(&repo))?;
    let reading = crate::reads::reading(ctx, name, &bounds, bounds.push_walk)?;
    let mut range = REFS.prefix_of(&name.to_owned());
    if let Some(after) = &after {
        range = range.after(after);
    }
    let rows = REFS.scan(ctx, range.limit(limit))?;
    let full = rows.len() as u64 == limit;
    let mut next = rows.last().filter(|_| full).map(|(key, _)| REFS.key(key));
    let mut walked = false;
    let mut previous = after.clone();
    for (key, target) in &rows {
        let reference = &key.1;
        let candidate = reference.starts_with(prefix)
            && !protected(ctx, name, &repo, reference)
            && open_changes_using(ctx, name, reference, 1)?.is_empty();
        let landed = match candidate {
            true => landing(ctx, &reading, name, reference, target, head.as_ref()),
            false => Landing::Kept,
        };
        if matches!(landed, Landing::Unread) && walked {
            next = previous;
            break;
        }
        walked |= matches!(landed, Landing::Reached | Landing::Apart | Landing::Unread);
        if matches!(landed, Landing::Merged | Landing::Reached) {
            delete_ref(ctx, name, reference)?;
            repo.refs_count -= 1;
        }
        previous = Some(REFS.key(key));
    }
    save_repo(ctx, name, &repo)?;
    if let Some(after) = &next {
        let again = Op::Prune {
            repo: name.to_owned(),
            prefix: prefix.to_vec(),
            after: Some(after.clone()),
            limit,
        };
        scheduler_role::again_next_block(ctx, &again)?;
    }
    Ok(next)
}

pub(crate) fn protect(
    ctx: &ExecCtx,
    name: &str,
    branch: &[u8],
    protected: bool,
) -> Result<(), Error> {
    let repo = load_repo(ctx, name)?;
    check_branch(branch)?;
    let key = ref_key(name, branch);
    match protected {
        true => PROTECTED.insert(ctx, &key),
        false if repo.settings.head == branch => {
            return Err(wrong_state(
                "the repository's head is always protected: set a different head before removing its protection",
            ));
        }
        false => PROTECTED.remove(ctx, &key),
    }
    Ok(())
}

pub(crate) fn stage(
    ctx: &ExecCtx,
    actor: &Principal,
    name: &str,
    pack: BlobId,
) -> Result<(), Error> {
    let repo = load_repo(ctx, name)?;
    let pack = held_pack(ctx, pack)?;
    let bounds = load_bounds(ctx)?;
    let hash = repo_hash(&repo);
    let mut objects = ObjectWriter::new(ctx, hash);
    server::admit_pack(&mut objects, &pack, hash, &limits_of(&bounds)).map_err(refusal_of)?;
    let upload = Upload {
        by: actor,
        repo: name,
    };
    objects.flush(Some(&upload), true)
}

fn held_pack(ctx: &ExecCtx, id: BlobId) -> Result<Vec<u8>, Error> {
    let Some(blob) = ctx.blob_get(id) else {
        return Err(not_found(format!(
            "pack {id:?} is not held: put it as a {PACK_KIND:?} blob and wait for a quorum of validators to hold it"
        )));
    };
    if blob.kind != PACK_KIND {
        return Err(invalid(format!(
            "pack {id:?} is a {:?} blob, not {PACK_KIND:?}: upload the pack using the expected blob kind",
            blob.kind
        )));
    }
    Ok(blob.body)
}

pub(crate) fn require_named(principal: &Principal) -> Result<AccountNumber, Error> {
    principal
        .account()
        .ok_or_else(|| invalid("only an account is named here"))
}

enum Landing {
    Kept,
    Merged,
    Reached,
    Apart,
    Unread,
}

fn landing(
    ctx: &QueryCtx,
    reading: &crate::reads::Reading<'_>,
    name: &str,
    reference: &[u8],
    target: &[u8],
    head: Option<&Oid>,
) -> Landing {
    let Ok(target) = Oid::from_bytes(reading.hash, target) else {
        return Landing::Kept;
    };
    let merged = (name.to_owned(), reference.to_vec(), target.to_hex());
    if MERGED_SOURCES.has(ctx, &merged) {
        return Landing::Merged;
    }
    let Some(head) = head else {
        return Landing::Kept;
    };
    let commit = match reading.commit_id(target) {
        Ok(commit) => commit,
        Err(error) if error.code == ::program::code::CAPACITY => return Landing::Unread,
        Err(_) => return Landing::Apart,
    };
    let (store, walk) = (reading.store.clone(), cap(reading.bounds.log_walk));
    let base = Shortened::between(store, Reads::AsGit, &[commit], &[*head], walk)
        .and_then(|history| gitcore::walk::merge_base(&history, &commit, head, walk));
    match base {
        Ok(Some(base)) if base == commit => Landing::Reached,
        Err(GitError::CapReached) => Landing::Unread,
        _ => Landing::Apart,
    }
}

pub fn limits_of(bounds: &Bounds) -> Limits {
    Limits {
        max_objects: cap(bounds.max_objects),
        max_delta_depth: cap(bounds.max_delta_depth),
        max_object_size: cap(bounds.max_object_size),
    }
}

pub fn cap(bound: u64) -> usize {
    usize::try_from(bound).unwrap_or(usize::MAX)
}

pub(crate) fn reach(bounds: &Bounds) -> gitcore::merge::Reach {
    gitcore::merge::Reach {
        walk: cap(bounds.log_walk),
        lines: cap(bounds.merge_cost),
    }
}

pub fn refusal_of(error: GitError) -> Error {
    match error {
        GitError::Storage => storage("the blob ctx refused a write"),
        GitError::CapReached | GitError::ObjectTooLarge => capacity(
            "this reads or moves more than forge does at once (the query Bounds): ask for a smaller part, such as one path or a shorter page, or do it with git in a clone and push the result",
        ),
        GitError::MissingObject(id) | GitError::MissingBase(id) => object_not_held(id),
        other => invalid(other.to_string()),
    }
}

fn change_resource(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Resource, Error> {
    let Ok(change) = load_change(ctx, repo, n) else {
        return Ok(Resource::default());
    };
    let owner = match change.author {
        Principal::Account(number) => Some(Party::Account(number)),
        Principal::Root => None,
    };
    Ok(Resource {
        owner,
        default: Some(::program::Ownership::Owner),
    })
}
