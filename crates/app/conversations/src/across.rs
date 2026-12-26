//! A sealed direct conversation with a person of another network, beside `sealed`'s own group: the
//! copy of the group that network orders, the reusable KeyPackage each side lends the other, and the
//! news of our group told to the resource's program, which carries it.
use ::program::{
    AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx, invalid, kernel, not_found,
    wrong_state,
};
use abi::Refusal;
use abi::open::Open;
use mls_groups::{Ends, Followed, person};
use scheduler_contract::again_next_block;
use store::Map;

use crate::foreign::{crosspond, foreign_of, is_foreign, link_of};
use crate::legacy::Legacy;
use crate::state::RootKey;
use crate::{Across, Block, KeysAsked, LinkId, News, NewsTold, Op, Readers, Resource, Undone};

pub const ASKED: Map<RootKey, KeysAsked> = Map::new("keys-asked/");
pub const WAITING: Map<(ProgramId, AccountNumber, AccountNumber), RootKey> =
    Map::new("keys-waiting/");
pub const REFUSED: Map<RootKey, u64> = Map::new("group-refused/");

const THERE: &str = "there/";

pub(crate) fn there(root_key: &str) -> String {
    format!("{THERE}{root_key}")
}

fn between(peers: &[AccountNumber]) -> Option<(AccountNumber, AccountNumber)> {
    let [one, other] = *peers else {
        return None;
    };
    match (is_foreign(one), is_foreign(other)) {
        (false, true) => Some((one, other)),
        (true, false) => Some((other, one)),
        (true, true) | (false, false) => None,
    }
}

pub(crate) fn ends(
    ctx: &QueryCtx,
    root_key: &str,
) -> Result<Option<(AccountNumber, AccountNumber)>, Error> {
    let access = crate::opened::access(ctx, root_key)?;
    Ok(access.and_then(|access| match access.readers {
        Readers::Peers(peers) => between(&peers),
        Readers::Anyone => None,
    }))
}

fn network_of(ctx: &QueryCtx, link: LinkId) -> Result<String, Error> {
    let row = match crosspond(ctx) {
        Some(crosspond) => link_of(ctx, &crosspond, link)?,
        None => None,
    };
    row.map(|row| row.name)
        .ok_or_else(|| not_found(format!("crosspond holds no link {link}")))
}

fn home_of(ctx: &QueryCtx, theirs: AccountNumber) -> Result<(LinkId, AccountNumber), Error> {
    foreign_of(ctx, theirs)?
        .ok_or_else(|| invalid(format!("account {theirs} is no account of another network")))
}

fn lent(
    ctx: &ExecCtx,
    program: &ProgramId,
    theirs: AccountNumber,
    package: Vec<u8>,
) -> Result<(), Error> {
    let (link, account) = home_of(ctx, theirs)?;
    let credential = mls_groups::credential(network_of(ctx, link)?.as_bytes(), account);
    mls_groups::keep_lent::<Legacy>(ctx, program, theirs, &credential, package)
}

fn told(
    resource: &Resource,
    (ours, theirs): (AccountNumber, AccountNumber),
    news: News,
    undone: Option<Undone>,
) -> NewsTold {
    NewsTold {
        kind: resource.kind.clone(),
        id: resource.id.clone(),
        ours,
        theirs,
        news,
        undone,
    }
}

pub(crate) fn ask_keys(
    ctx: &ExecCtx,
    sender: &Principal,
    resource: &Resource,
) -> Result<(), Error> {
    let root_key = resource.key();
    crate::opened::may_post(ctx, &root_key, sender)?;
    let Some((ours, theirs)) = ends(ctx, &root_key)? else {
        return Err(invalid(format!(
            "{root_key} is no direct conversation with a person of another network: KeyPackages answers what everyone here offers"
        )));
    };
    person::<Legacy>(ctx, ours)?;
    person::<Legacy>(ctx, theirs)?;
    if ASKED.get(ctx, &root_key)? == Some(KeysAsked::Open) {
        return Ok(());
    }
    ASKED.put(ctx, &root_key, &KeysAsked::Open);
    let package = mls_groups::last_resort::<Legacy>(ctx, &resource.program, ours)?;
    let asked = News::Asked { package };
    let told = told(resource, (ours, theirs), asked, Some(Undone::Ask));
    crate::opened::tell_news(ctx, resource, &told)
}

pub(crate) fn take_news(
    ctx: &ExecCtx,
    resource: &Resource,
    (ours, theirs): (AccountNumber, AccountNumber),
    news: News,
) -> Result<(), Error> {
    crate::opened::from_its_program(ctx, resource)?;
    let root_key = resource.key();
    match news {
        News::Asked { package } => {
            person::<Legacy>(ctx, ours)?;
            if let Some(package) = package {
                lent(ctx, &resource.program, theirs, package)?;
            }
            lend(ctx, resource, (ours, theirs))
        }
        News::Lent { package } => {
            match lent(ctx, &resource.program, theirs, package) {
                Ok(()) => ASKED.remove(ctx, &root_key),
                Err(why) => {
                    let why = kernel::refusal_from(why);
                    ASKED.put(ctx, &root_key, &KeysAsked::Refused(why));
                }
            }
            Ok(())
        }
        News::Committed {
            commit,
            welcome,
            signed_by,
        } => {
            crate::opened::may_post(ctx, &root_key, &Principal::Account(theirs))?;
            let program = &resource.program;
            let their_leaf = mls_groups::leaf_of::<Legacy>(ctx, program, theirs, &[])?;
            let ends = Ends {
                ours,
                our_credential: mls_groups::credential(&ctx.env().chain_id, ours),
                theirs,
                their_key: their_leaf.and_then(|leaf| leaf.mls_signature_key),
            };
            let followed = Followed {
                commit,
                welcome,
                signed_by,
            };
            mls_groups::follow(ctx, &there(&root_key), program, &ends, followed)?;
            crate::live::refresh(ctx, &root_key)
        }
    }
}

fn lend(
    ctx: &ExecCtx,
    resource: &Resource,
    (ours, theirs): (AccountNumber, AccountNumber),
) -> Result<(), Error> {
    let program = &resource.program;
    let Some(package) = mls_groups::last_resort::<Legacy>(ctx, program, ours)? else {
        let at = (program.clone(), ours, theirs);
        WAITING.put(ctx, &at, &resource.key());
        return Ok(());
    };
    let told = told(resource, (ours, theirs), News::Lent { package }, None);
    crate::opened::tell_news(ctx, resource, &told)
}

pub(crate) fn published(ctx: &ExecCtx, program: &str, account: AccountNumber) -> Result<(), Error> {
    let waiting = WAITING.prefix_of(&(program.to_owned(), account)).limit(1);
    match WAITING.scan(ctx, waiting)?.is_empty() {
        true => Ok(()),
        false => {
            let program = program.to_owned();
            again_next_block(ctx, &Op::AnswerAsks { program, account })
        }
    }
}

pub(crate) fn answer_asks(
    ctx: &ExecCtx,
    program: &str,
    account: AccountNumber,
) -> Result<(), Error> {
    let program = program.to_owned();
    let offered = mls_groups::last_resort::<Legacy>(ctx, &program, account)?.is_some();
    let first = WAITING.prefix_of(&(program.clone(), account)).limit(1);
    let first = WAITING.scan(ctx, first)?.pop().filter(|_| offered);
    let Some((at, root_key)) = first else {
        return Ok(());
    };
    WAITING.remove(ctx, &at);
    if let Some(resource) = Resource::of_key(&root_key) {
        lend(ctx, &resource, (account, at.2))?;
    }
    published(ctx, &program, account)
}

pub(crate) fn committed(
    ctx: &ExecCtx,
    root_key: &str,
    between: (AccountNumber, AccountNumber),
    commit: Vec<u8>,
    welcome: Option<Vec<u8>>,
) -> Result<(), Error> {
    let read = mls_check::commit(&commit)
        .map_err(|refused| invalid(format!("the commit does not read: {refused}")))?;
    let group = mls_groups::group_of(ctx, root_key)?;
    let committer = group.leaves.get(read.committer as usize).cloned().flatten();
    let resource = Resource::of_key(root_key);
    let (Some(committer), Some(resource)) = (committer, resource) else {
        return Err(wrong_state(format!(
            "{root_key}'s commit left its committer no leaf"
        )));
    };
    let news = News::Committed {
        commit,
        welcome,
        signed_by: committer.mls_signature_key,
    };
    let generation = mls_groups::generation(ctx, root_key)?;
    let told = told(&resource, between, news, Some(Undone::Group { generation }));
    crate::opened::tell_news(ctx, &resource, &told)
}

pub(crate) fn news_refused(
    ctx: &ExecCtx,
    resource: &Resource,
    undone: &Undone,
    (why, told): (Refusal, bool),
) -> Result<(), Error> {
    crate::opened::from_its_program(ctx, resource)?;
    let root_key = resource.key();
    match undone {
        Undone::Ask if ASKED.has(ctx, &root_key) => {
            let stands = match told {
                true => KeysAsked::Refused(why),
                false => KeysAsked::Untaken,
            };
            ASKED.put(ctx, &root_key, &stands);
        }
        Undone::Ask => {}
        Undone::Group { generation } => REFUSED.put(ctx, &root_key, generation),
    }
    Ok(())
}

fn refused(ctx: &QueryCtx, root_key: &str) -> Result<bool, Error> {
    let Some(refused) = REFUSED.get(ctx, &root_key.to_owned())? else {
        return Ok(false);
    };
    let stands = mls_groups::group(ctx, root_key)?.is_some();
    Ok(stands && refused == mls_groups::generation(ctx, root_key)?)
}

pub(crate) fn goes_on(ctx: &QueryCtx, root_key: &str) -> Result<(), Error> {
    match refused(ctx, root_key)? {
        true => Err(wrong_state(format!(
            "start {root_key}'s group again (RestartGroup): the other network refused a commit of this one, so nobody there opens what is posted to it"
        ))),
        false => Ok(()),
    }
}

pub(crate) fn across(ctx: &QueryCtx, root_key: &str) -> Result<Option<Open<Across>>, Error> {
    let Some((ours, theirs)) = ends(ctx, root_key)? else {
        return Ok(None);
    };
    let (link, account) = home_of(ctx, theirs)?;
    let first = crate::opened::group_named(ctx, root_key)?;
    let across = Across {
        ours,
        theirs,
        link,
        account,
        network: network_of(ctx, link)?,
        next_group: mls_groups::next_group_id(ctx, root_key, first)?,
        asked: ASKED.get(ctx, &root_key.to_owned())?,
        refused: refused(ctx, root_key)?,
    };
    Ok(Some(across.into()))
}

pub(crate) fn group_there(
    ctx: &QueryCtx,
    root_key: &str,
    generation: Option<u64>,
) -> Result<Option<mls_groups::Group>, Error> {
    match generation {
        Some(at) => mls_groups::group_at(ctx, &there(root_key), at),
        None => mls_groups::group(ctx, &there(root_key)),
    }
}

pub(crate) fn post(
    ctx: &ExecCtx,
    author: &Principal,
    root_key: String,
    message_id: String,
    message: &Vec<u8>,
    thread: Option<u64>,
) -> Result<(), Error> {
    crate::opened::may_post(ctx, &root_key, author)?;
    let kept_at = there(&root_key);
    let copy = mls_groups::group_of(ctx, &kept_at)?;
    crate::sealed::at_its_epoch(&kept_at, &copy, message)?;
    let blocks = vec![Block::paragraph(crate::SEALED)];
    crate::ops::store(
        ctx,
        author,
        root_key.clone(),
        message_id.clone(),
        blocks,
        thread,
    )?;
    crate::sealed::keep_body(ctx, root_key, message_id, message)
}
