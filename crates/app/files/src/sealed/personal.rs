//! Each personal epoch starts at one account departure count. A departure closes it to
//! writes and key delivery. The founder and grants record custody by registration.
use ::program::{
    Error, ExecCtx, Party, QueryCtx, invalid, not_found, unauthorized, unexpected_reply,
    wrong_state,
};
use abi::open::Open;
use awaits_contract::{Ending, Ends as _, WorkEnd};
use identity_contract::{Query, Reply};

use crate::commit::ReadBy;
use crate::delivery::{
    Admission, FolderKey, Grant, Holder, Personal, REKEY, Recipient, Request, Rotation, State,
};
use crate::paths::join;
use crate::state::{
    CHAIN, ESTABLISHED, FOLDER_UPDATES, GRANTS, PERSONAL, PERSONAL_BEFORE, PERSONAL_OF,
    PROGRAM_PERSONAL_OF, REQUESTS,
};
use crate::{PageRequest, PageResponse, PageRows};

fn identity(ctx: &QueryCtx, asked: Query) -> Result<Reply, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    ctx.query::<Query, Reply>(&identity, &asked)
}

fn generation(ctx: &QueryCtx, signer: &[u8]) -> Result<u64, Error> {
    match identity(ctx, Query::Generation { key: signer.into() })? {
        Reply::Generation(generation) => Ok(generation),
        other => Err(unexpected_reply(
            ctx.env().role(abi::role::IDENTITY)?,
            "Generation",
            &other,
        )),
    }
}

fn departed(ctx: &QueryCtx, account: u64) -> Result<u64, Error> {
    match identity(ctx, Query::Departed { account })? {
        Reply::Departed(count) => Ok(count),
        other => Err(unexpected_reply(
            ctx.env().role(abi::role::IDENTITY)?,
            "Departed",
            &other,
        )),
    }
}

pub(super) fn admitted(ctx: &ExecCtx, account: u64) -> Result<Admission, Error> {
    if ctx.sender_account()? != account {
        return Err(unauthorized("this folder belongs to a different account"));
    }
    let signer = ctx.env().signer()?;
    let owner = identity(
        ctx,
        Query::OfKey {
            key: signer.clone(),
        },
    )?;
    if owner != Reply::Number(Some(account)) {
        return Err(unauthorized(
            "this signing key does not act for the folder's account",
        ));
    }
    let generation = generation(ctx, &signer)?;
    Ok(Admission { signer, generation })
}

fn acts(ctx: &QueryCtx, account: u64, device: &Admission) -> Result<bool, Error> {
    let asked = Query::OfKey {
        key: device.signer.clone(),
    };
    let owner = match identity(ctx, asked) {
        Err(refused) if refused.code == ::program::code::UNAUTHORIZED => return Ok(false),
        answered => answered?,
    };
    Ok(owner == Reply::Number(Some(account))
        && generation(ctx, &device.signer)? == device.generation)
}

pub(crate) fn holders(
    ctx: &QueryCtx,
    path: &str,
    page: &PageRequest,
) -> Result<PageRows<Open<Holder>>, Error> {
    let path = super::folder_of(path)?;
    let state = folder(ctx, &path)?;
    let (founder, _) = established(ctx, &path)?;
    let given = GRANTS.range_of(ctx, &(path, state.epoch), page)?;
    let founder = page.after.is_none().then_some(founder);
    let given = given.map(|(_, grant)| grant.request.device);
    let mut items = Vec::with_capacity(given.items.len() + 1);
    for device in founder.into_iter().chain(given.items) {
        let acts = acts(ctx, state.account, &device)?;
        items.push(Holder { device, acts }.into());
    }
    Ok(PageRows {
        items,
        next: given.next,
    })
}

pub(super) fn owned<'a>(ctx: &ExecCtx, state: &'a Personal) -> Result<&'a Personal, Error> {
    admitted(ctx, state.account)?;
    Ok(state)
}

pub(super) fn forget(ctx: &ExecCtx, path: &str, state: &Personal) -> Result<(), Error> {
    let folder = path.to_owned();
    if let Some(of) = Of::naming(ctx, state.account, &folder)? {
        of.release(ctx);
    }
    let before = PERSONAL_BEFORE.prefix_of(&state.account);
    for (row, ()) in PERSONAL_BEFORE.scan(ctx, before)? {
        if row.2 == folder {
            PERSONAL_BEFORE.remove(ctx, &row);
        }
    }
    for (asked, _) in REQUESTS.scan(ctx, REQUESTS.prefix_of(&folder))? {
        ctx.end(&asked, WorkEnd::withdrawn("the folder is gone"))?;
        REQUESTS.remove(ctx, &asked);
    }
    for (given, _) in GRANTS.scan(ctx, GRANTS.prefix_of(&folder))? {
        GRANTS.remove(ctx, &given);
    }
    for (update, ()) in FOLDER_UPDATES.scan(ctx, FOLDER_UPDATES.prefix_of(&folder))? {
        FOLDER_UPDATES.remove(ctx, &update);
    }
    ESTABLISHED.remove(ctx, &folder);
    PERSONAL.remove(ctx, &folder);
    Ok(())
}

pub(crate) fn folder(ctx: &QueryCtx, path: &str) -> Result<Personal, Error> {
    PERSONAL
        .get(ctx, &path.to_owned())?
        .ok_or_else(|| not_found("no personal folder here"))
}

fn established(ctx: &QueryCtx, path: &str) -> Result<(Admission, u64), Error> {
    ESTABLISHED
        .get(ctx, &path.to_owned())?
        .ok_or_else(|| wrong_state("no key has been established for this folder"))
}

fn holder(
    ctx: &ExecCtx,
    path: &str,
    state: &Personal,
    founder: &Admission,
) -> Result<Admission, Error> {
    let device = admitted(ctx, state.account)?;
    if &device == founder {
        return Ok(device);
    }
    let id = (path.to_owned(), state.epoch, device.signer.clone());
    let grant = GRANTS.get(ctx, &id)?;
    if grant.is_none_or(|grant| grant.request.device != device) {
        return Err(unauthorized(
            "this registration has not received the folder key",
        ));
    }
    Ok(device)
}

fn check(ctx: &QueryCtx, path: &str, state: &Personal, epoch: u64) -> Result<Admission, Error> {
    if state.epoch != epoch {
        return Err(wrong_state("the folder key has changed"));
    }
    let (founder, count) = established(ctx, path)?;
    if departed(ctx, state.account)? != count {
        return Err(wrong_state(
            "a device left: replace the folder key before writing or sharing",
        ));
    }
    Ok(founder)
}

pub(crate) fn writer(ctx: &ExecCtx, path: &str, state: &Personal, epoch: u64) -> Result<(), Error> {
    let founder = check(ctx, path, state, epoch)?;
    holder(ctx, path, state, &founder)?;
    Ok(())
}

fn establish(ctx: &ExecCtx, path: String, state: Personal, device: Admission) -> Result<(), Error> {
    let count = departed(ctx, state.account)?;
    ESTABLISHED.put(ctx, &path, &(device, count));
    PERSONAL.put(ctx, &path, &state);
    Ok(())
}

fn verified(ctx: &QueryCtx, key: &[u8], statement: Vec<u8>, proof: Vec<u8>) -> Result<(), Error> {
    if !ctx.verify(abi::Scheme::MlDsa65, key, REKEY, statement, proof)? {
        return Err(unauthorized("the folder key proof does not verify"));
    }
    Ok(())
}

struct Of {
    account: u64,
    program: String,
}

impl Of {
    fn naming(ctx: &QueryCtx, account: u64, folder: &str) -> Result<Option<Self>, Error> {
        if PERSONAL_OF.get(ctx, &account)?.as_deref() == Some(folder) {
            let program = crate::OWN_FOLDER.into();
            return Ok(Some(Self { account, program }));
        }
        let kept = PROGRAM_PERSONAL_OF.scan(ctx, PROGRAM_PERSONAL_OF.prefix_of(&account))?;
        let named = kept.into_iter().find(|(_, kept)| kept == folder);
        Ok(named.map(|((account, program), _)| Self { account, program }))
    }

    fn release(&self, ctx: &ExecCtx) {
        match self.program.as_str() {
            crate::OWN_FOLDER => PERSONAL_OF.remove(ctx, &self.account),
            _ => PROGRAM_PERSONAL_OF.remove(ctx, &(self.account, self.program.clone())),
        }
    }

    fn path(&self, ctx: &QueryCtx) -> Result<Option<String>, Error> {
        match self.program.as_str() {
            crate::OWN_FOLDER => PERSONAL_OF.get(ctx, &self.account),
            _ => PROGRAM_PERSONAL_OF.get(ctx, &(self.account, self.program.clone())),
        }
    }

    fn keep(&self, ctx: &ExecCtx, path: String) {
        match self.program.as_str() {
            crate::OWN_FOLDER => PERSONAL_OF.put(ctx, &self.account, &path),
            _ => PROGRAM_PERSONAL_OF.put(ctx, &(self.account, self.program.clone()), &path),
        }
    }
}

pub(crate) fn of(ctx: &QueryCtx, account: u64, program: String) -> Result<Option<State>, Error> {
    let of = Of { account, program };
    of.path(ctx)?
        .map(|path| {
            let personal = folder(ctx, &path)?;
            state(ctx, path, personal)
        })
        .transpose()
}

pub(crate) fn create(
    ctx: &ExecCtx,
    path: String,
    program: String,
    key: FolderKey,
) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    if program.is_empty() {
        return Err(invalid("name the program this folder keeps settings for"));
    }
    let of = Of { account, program };
    if of.path(ctx)?.is_some() {
        return Err(wrong_state(
            "this account already has a personal folder for this program",
        ));
    }
    super::make(ctx, &path, ReadBy::PersonalFolderItself)?;
    let segments = super::empty_guarded(ctx, &path)?;
    let path = join(&segments);
    if crate::gate::resource(ctx, &path)?.owner != Some(Party::Account(account)) {
        return Err(unauthorized(
            "a personal folder belongs to the account that owns its path",
        ));
    }
    let device = admitted(ctx, account)?;
    let statement = key.statement(&ctx.env().chain_id, &path, account, &device);
    verified(ctx, &key.verifier, statement, key.proof)?;
    let state = Personal {
        account,
        epoch: 0,
        verifier: key.verifier,
    };
    of.keep(ctx, path.clone());
    establish(ctx, path, state, device)?;
    crate::guards::touch(ctx, &segments)
}

pub(crate) fn beside(
    ctx: &ExecCtx,
    path: String,
    key: Vec<u8>,
    to: String,
    first: FolderKey,
) -> Result<(), Error> {
    let path = super::folder_of(&path)?;
    let state = folder(ctx, &path)?;
    super::names(&path, &owned(ctx, &state)?.verifier, &key)?;
    let Some(of) = Of::naming(ctx, state.account, &path)? else {
        return Err(wrong_state(format!(
            "another folder was started in place of {path} already"
        )));
    };
    of.release(ctx);
    PERSONAL_BEFORE.put(ctx, &(state.account, of.program.clone(), path), &());
    create(ctx, to, of.program, first)
}

pub(crate) fn before(
    ctx: &QueryCtx,
    account: u64,
    program: String,
    page: &PageRequest,
) -> Result<PageRows<Open<State>>, Error> {
    let rows = PERSONAL_BEFORE.range_of(ctx, &(account, program), page)?;
    let mut items = Vec::with_capacity(rows.items.len());
    for ((_, _, path), ()) in rows.items {
        let personal = folder(ctx, &path)?;
        items.push(state(ctx, path, personal)?.into());
    }
    Ok(PageRows {
        items,
        next: rows.next,
    })
}

pub(crate) fn request(
    ctx: &ExecCtx,
    path: String,
    epoch: u64,
    recipient: Recipient,
) -> Result<(), Error> {
    let path = super::folder_of(&path)?;
    let state = folder(ctx, &path)?;
    let device = admitted(ctx, state.account)?;
    if epoch != state.epoch {
        return Err(wrong_state("request the current folder key"));
    }
    let kem = recipient
        .kem()
        .ok_or_else(|| invalid("unknown receiving key format"))?;
    if recipient.public_key.len() != kem.key_length() {
        return Err(invalid("wrong receiving key length"));
    }
    let id = (path.clone(), epoch, device.signer.clone());
    let pending = Request {
        account: state.account,
        folder: path,
        epoch,
        device,
        recipient,
    };
    if REQUESTS.has(ctx, &id) {
        ctx.end(&id, WorkEnd::withdrawn("the device asked again"))?;
    }
    REQUESTS.put(ctx, &id, &pending);
    ctx.ending(Ending::later(&id, None))
}

pub(crate) fn deliver(
    ctx: &ExecCtx,
    path: String,
    epoch: u64,
    answers: Vec<Grant>,
) -> Result<(), Error> {
    let path = super::folder_of(&path)?;
    let state = folder(ctx, &path)?;
    writer(ctx, &path, &state, epoch)?;
    if answers.is_empty() {
        return Err(invalid("no pending requests answered"));
    }
    for grant in answers {
        let asked = &grant.request;
        let device = &asked.device;
        let id = (path.clone(), epoch, device.signer.clone());
        if REQUESTS.get(ctx, &id)?.as_ref() != Some(asked) {
            return Err(wrong_state("folder key request is no longer pending"));
        }
        let kem = asked
            .recipient
            .kem()
            .ok_or_else(|| invalid("unknown receiving key format"))?;
        if grant.envelope.encapsulation.len() != kem.ciphertext_length() {
            return Err(invalid("wrong encapsulation length"));
        }
        if grant.envelope.wrapped.is_empty() {
            return Err(invalid("no wrapped folder key"));
        }
        REQUESTS.remove(ctx, &id);
        ctx.end(&id, WorkEnd::done("a holder delivered the folder's key"))?;
        GRANTS.put(ctx, &id, &grant);
    }
    Ok(())
}

pub(crate) fn rotate(ctx: &ExecCtx, path: String, change: Rotation) -> Result<(), Error> {
    let path = super::folder_of(&path)?;
    let mut state = folder(ctx, &path)?;
    let device = admitted(ctx, state.account)?;
    if change.chain.is_empty() {
        return Err(invalid("rotation must carry the preceding folder key"));
    }
    if change.verifier == state.verifier {
        return Err(invalid("the new folder key must differ from the old one"));
    }
    let statement = change.statement(&ctx.env().chain_id, &path, &state, &device);
    verified(ctx, &state.verifier, statement.clone(), change.proof)?;
    verified(ctx, &change.verifier, statement, change.next_proof)?;
    for (asked, _) in REQUESTS.scan(ctx, REQUESTS.prefix_of(&(path.clone(), state.epoch)))? {
        ctx.end(&asked, WorkEnd::withdrawn("the folder has another key now"))?;
    }
    state.epoch += 1;
    state.verifier = change.verifier;
    CHAIN.put(ctx, &(path.clone(), state.epoch), &change.chain);
    establish(ctx, path, state, device)
}

pub(crate) fn state(ctx: &QueryCtx, folder: String, personal: Personal) -> Result<State, Error> {
    let (_, count) = established(ctx, &folder)?;
    let rotation_needed = departed(ctx, personal.account)? != count;
    Ok(State {
        folder,
        personal,
        rotation_needed,
    })
}

pub(crate) fn pending(
    ctx: &QueryCtx,
    path: String,
    epoch: u64,
    page: PageRequest,
) -> Result<PageResponse<Request>, Error> {
    let path = super::folder_of(&path)?;
    let state = folder(ctx, &path)?;
    check(ctx, &path, &state, epoch)?;
    let rows = REQUESTS.range_of(ctx, &(path, epoch), &page)?;
    Ok(rows.map(|(_, request)| request))
}
