//! Which repositories another network may copy. Whoever holds this network's links picks them for each
//! network by its id, and until then it copies none but the branches picked for every network, each as it
//! stands and without the history from before the copy began. One that asks for a repository it may not copy is
//! answered as if this forge had none of that name, and the holders of links are asked, once a network:
//! after a no nothing more it asks for reaches them until they pick for it again. All of it goes as the
//! role shuts to the network, and the packs made for it, so a role that opens again starts with nothing.
use ::program::{Cause, Ctx, Error, ExecCtx, QueryCtx, code, not_found, wrong_state};
use awaits_role::CallBrought;
use crosspond_contract::lets::{by_whoever_holds_links, network_at};
use crosspond_trait::{LinkId, OpenedBy};
use forge_sync_protocol::PAGE;
use protocol::Peer;
use scheduler_role::again_next_block;
use subscriptions_trait::{Hears, subscribe};

use super::holders::{self, Question, quoted};
use super::{PORT, exhausted, network_of, pack, refs_named, repo_of, role};
use crate::state::{LIVE, NEWEST, NEXT_WISH, OpenWish, PUBLISHED, SHARES, WISHES, Wished};
use crate::{NetworkId, Op, PageRequest, PageResponse, Published, Shared, Sharing, Wish};

const BRANCHES: &str = "refs/heads/";

/// What a network may copy of one repository.
pub(super) enum Reach {
    Whole,
    /// This branch as it stands, by its ref's name.
    Branch(String),
}

fn shared_with(ctx: &QueryCtx, network: &NetworkId) -> Result<Shared, Error> {
    let said = SHARES.get(ctx, network)?;
    Ok(said.unwrap_or(Shared::These(Vec::new())))
}

fn has(shared: &Shared, repo: &str) -> bool {
    match shared {
        Shared::All => true,
        Shared::These(names) => names.iter().any(|name| name == repo),
    }
}

fn reach(ctx: &QueryCtx, network: &NetworkId, repo: &str) -> Result<Option<Reach>, Error> {
    if has(&shared_with(ctx, network)?, repo) {
        return Ok(Some(Reach::Whole));
    }
    let branch = PUBLISHED.get(ctx, &repo.to_owned())?;
    Ok(branch.map(Reach::Branch))
}

/// What a network hears of a repository it may not copy, whether there is one of that name or not.
fn not_shared(repo: &str) -> Error {
    not_found(format!(
        "{repo} is not shared with your network. Whoever decides that there is asked about it, if there is such a repository: once it is shared, get it again"
    ))
}

pub(super) fn may_copy(ctx: &QueryCtx, peer: &Peer, repo: &str) -> Result<Reach, Error> {
    let network = network_of(ctx, peer.link)?;
    reach(ctx, &network, repo)?.ok_or_else(|| not_shared(repo))
}

pub(super) fn may_copy_whole(ctx: &QueryCtx, peer: &Peer, repo: &str) -> Result<(), Error> {
    match may_copy(ctx, peer, repo)? {
        Reach::Whole => Ok(()),
        Reach::Branch(_) => Err(Error::new(
            code::UNSUPPORTED,
            format!(
                "{repo} is shared with every network as it stands, without its history: the op Copy takes it so. Whoever decides there can share the whole of it with yours"
            ),
        )),
    }
}

pub(super) fn may_copy_branch(
    ctx: &QueryCtx,
    peer: &Peer,
    repo: &str,
    branch: &str,
) -> Result<(), Error> {
    match may_copy(ctx, peer, repo)? {
        Reach::Branch(shared) if shared != branch => Err(not_shared(repo)),
        Reach::Whole | Reach::Branch(_) => Ok(()),
    }
}

/// Refuses a pack asked by the ids of objects, of which a forge keeps those of every repository
/// together, unless the network may copy them all.
pub(super) fn may_copy_by_id(ctx: &QueryCtx, peer: &Peer, repo: &str) -> Result<(), Error> {
    may_copy_whole(ctx, peer, repo)?;
    let network = network_of(ctx, peer.link)?;
    match shared_with(ctx, &network)? {
        Shared::All => Ok(()),
        Shared::These(_) => Err(Error::new(
            code::UNSUPPORTED,
            format!(
                "this network shares {repo} with yours, but not every repository, so a pack is asked by the names of refs, which the forge-sync of your network can't say yet: bring it to its newest version"
            ),
        )),
    }
}

/// What the network may copy of it. Where that is nothing, and this forge has it, the wish is kept, and
/// what is asked is refused by a word of its own: a run that is refused keeps nothing.
pub(super) fn may_copy_or_wishes(
    ctx: &ExecCtx,
    peer: &Peer,
    repo: &str,
) -> Result<Option<Reach>, Error> {
    let refused = match may_copy(ctx, peer, repo) {
        Ok(reach) => return Ok(Some(reach)),
        Err(refused) => refused,
    };
    let network = network_of(ctx, peer.link)?;
    let is_new = !WISHES.has(ctx, &network) && is_here(ctx, repo)?;
    let Cause::Message(packet) = ctx.env().cause.clone() else {
        return Err(refused);
    };
    if !is_new {
        return Err(refused);
    }
    wishes(ctx, peer.link, network, repo)?;
    crosspond_trait::answer_later(ctx, packet.seq)?;
    let refusal = ::program::kernel::refusal_from(refused);
    crosspond_trait::answer_now(ctx, packet.seq, Err(refusal))?;
    Ok(None)
}

fn is_here(ctx: &QueryCtx, repo: &str) -> Result<bool, Error> {
    match repo_of(ctx, repo) {
        Ok(_) => Ok(true),
        Err(error) if error.code == code::NOT_FOUND => Ok(false),
        Err(error) => Err(error),
    }
}

/// Only a network somebody here named has its wish put before them. One the door let in would else ring
/// their phones as it likes: its wish stands on its page.
fn wishes(ctx: &ExecCtx, link: LinkId, network: NetworkId, repo: &str) -> Result<(), Error> {
    let asked = NEXT_WISH.get(ctx)?.unwrap_or(1);
    let next = asked.checked_add(1).ok_or_else(|| exhausted("wish"))?;
    NEXT_WISH.put(ctx, &next);
    let wish = OpenWish {
        asked,
        repo: repo.to_owned(),
        since: ctx.env().time,
        card: None,
    };
    WISHES.put(ctx, &network, &Wished::Open(wish));
    hears_its_role(ctx, &network)?;
    match crosspond_trait::opened_by(ctx, link, PORT)? {
        Some(OpenedBy::Name) => again_next_block(ctx, &Op::AskOwners { network, asked }),
        _ => Ok(()),
    }
}

/// Hears where crosspond announces that the role shuts to a network.
pub(crate) fn hears_its_role(ctx: &ExecCtx, network: &NetworkId) -> Result<(), Error> {
    let crosspond = role(ctx, crosspond_trait::NAME)?;
    let Some(address) = network_at(&crosspond, network) else {
        return Ok(());
    };
    subscribe(ctx, address, Hears::All).map(drop)
}

fn by_the_links_holder(ctx: &QueryCtx) -> Result<(), Error> {
    let holder = crosspond_trait::here(ctx)?.holder;
    let does = "says which repositories another workspace may copy";
    by_whoever_holds_links(ctx, &holder, PORT, does)
}

fn open_wish(ctx: &QueryCtx, network: &NetworkId) -> Result<Option<OpenWish>, Error> {
    Ok(match WISHES.get(ctx, network)? {
        Some(Wished::Open(wish)) => Some(wish),
        Some(Wished::Declined) | None => None,
    })
}

/// The wish of this number, while it waits.
fn wish(ctx: &QueryCtx, network: &NetworkId, asked: u64) -> Result<Option<OpenWish>, Error> {
    Ok(open_wish(ctx, network)?.filter(|wish| wish.asked == asked))
}

fn answers_an_open_one(ctx: &QueryCtx, network: &NetworkId, asked: u64) -> Result<(), Error> {
    match wish(ctx, network, asked)? {
        Some(_) => Ok(()),
        None => Err(wrong_state(format!(
            "wish {asked} was answered or is gone already: Sharing says what that network may copy and what it asks for"
        ))),
    }
}

/// Takes what waits of a network off the phones it stands on.
fn over(ctx: &ExecCtx, wish: &OpenWish, yes: bool) {
    if let Some(card) = &wish.card {
        holders::over(ctx, key(wish.asked), card, yes);
    }
}

pub(crate) fn share(
    ctx: &ExecCtx,
    network: NetworkId,
    repos: Shared,
    asked: Option<u64>,
) -> Result<(), Error> {
    by_the_links_holder(ctx)?;
    if let Some(asked) = asked {
        answers_an_open_one(ctx, &network, asked)?;
    }
    let repos = match repos {
        Shared::All => Shared::All,
        Shared::These(mut names) => {
            for name in &names {
                repo_of(ctx, name)?;
            }
            names.sort();
            names.dedup();
            Shared::These(names)
        }
    };
    if let Some(wish) = open_wish(ctx, &network)? {
        let is_this_yes = asked == Some(wish.asked);
        if !(is_this_yes && holders::is_its_vote(ctx, wish.card.as_ref())) {
            over(ctx, &wish, has(&repos, &wish.repo));
        }
    }
    WISHES.remove(ctx, &network);
    SHARES.put(ctx, &network, &repos);
    hears_its_role(ctx, &network)?;
    let_go_of_the_rest(ctx, network)
}

pub(crate) fn decline(ctx: &ExecCtx, network: NetworkId, asked: u64) -> Result<(), Error> {
    by_the_links_holder(ctx)?;
    answers_an_open_one(ctx, &network, asked)?;
    turned_down(ctx, network)
}

fn turned_down(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    if let Some(wish) = open_wish(ctx, &network)? {
        over(ctx, &wish, false);
    }
    WISHES.put(ctx, &network, &Wished::Declined);
    Ok(())
}

/// The role shut to the network.
pub(crate) fn forgotten(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    if let Some(wish) = open_wish(ctx, &network)? {
        over(ctx, &wish, false);
    }
    WISHES.remove(ctx, &network);
    SHARES.remove(ctx, &network);
    let_go_of_the_rest(ctx, network)
}

fn let_go_of_the_rest(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    for link in crosspond_trait::links_to(ctx, network)? {
        unshared(ctx, link, None)?;
    }
    Ok(())
}

/// Lets every network the role is open to copy one branch of a repository, or none.
pub(crate) fn publish(ctx: &ExecCtx, repo: String, branch: Option<String>) -> Result<(), Error> {
    by_the_links_holder(ctx)?;
    match branch {
        None => PUBLISHED.remove(ctx, &repo),
        Some(branch) => {
            let name = format!("{BRANCHES}{branch}");
            let stands = refs_named(ctx, repo.clone(), std::slice::from_ref(&name))?;
            if stands.is_empty() {
                return Err(not_found(format!("{repo} has no branch {branch}")));
            }
            PUBLISHED.put(ctx, &repo, &name);
        }
    }
    unpublished(ctx, None)
}

pub(crate) fn published(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Published>, Error> {
    let page = PUBLISHED.range(ctx, page)?;
    Ok(page.map(|(repo, name)| Published {
        repo,
        branch: name.strip_prefix(BRANCHES).unwrap_or(&name).to_owned(),
    }))
}

/// One page of every link's live packs.
pub(crate) fn unpublished(ctx: &ExecCtx, after: Option<(LinkId, String)>) -> Result<(), Error> {
    let page = LIVE.prefix_of(&()).limit(u64::from(PAGE));
    let page = match after {
        Some(last) => page.after(LIVE.key(&last)),
        None => page,
    };
    let live = LIVE.scan(ctx, page)?;
    let is_full = live.len() == PAGE as usize;
    let last = live.last().map(|(last, _)| last.clone());
    for ((link, repo), n) in live {
        gone_unless_it_may(ctx, link, &repo, n)?;
    }
    match last.filter(|_| is_full) {
        Some(last) => again_next_block(ctx, &Op::Unpublished { after: Some(last) }),
        None => Ok(()),
    }
}

fn gone_unless_it_may(ctx: &ExecCtx, link: LinkId, repo: &str, n: u64) -> Result<(), Error> {
    let network = network_of(ctx, link)?;
    let is_role_open = crosspond_trait::opened_by(ctx, link, PORT)?.is_some();
    let may = match reach(ctx, &network, repo)?.filter(|_| is_role_open) {
        Some(Reach::Whole) => true,
        Some(Reach::Branch(branch)) => {
            let newest = NEWEST.get(ctx, &n)?;
            newest.is_some_and(|newest| newest.branch == branch)
        }
        None => false,
    };
    match may {
        true => Ok(()),
        false => pack::taken_back(ctx, n, &not_shared(repo).message),
    }
}

/// One page of a link's live packs: those its network may copy no longer go.
pub(crate) fn unshared(ctx: &ExecCtx, link: LinkId, after: Option<String>) -> Result<(), Error> {
    let page = LIVE.prefix_of(&link).limit(u64::from(PAGE));
    let page = match after {
        Some(repo) => page.after(LIVE.key(&(link, repo))),
        None => page,
    };
    let live = LIVE.scan(ctx, page)?;
    let last = live.last().map(|((_, repo), _)| repo.clone());
    let is_full = live.len() == PAGE as usize;
    for ((_, repo), n) in live {
        gone_unless_it_may(ctx, link, &repo, n)?;
    }
    match last.filter(|_| is_full) {
        Some(after) => {
            let after = Some(after);
            again_next_block(ctx, &Op::Unshared { link, after })
        }
        None => Ok(()),
    }
}

fn key(asked: u64) -> String {
    format!("repository-{asked}")
}

/// The yes to a wish: what the network may copy already, and the one it asks for.
fn yes(ctx: &QueryCtx, network: NetworkId, wish: &OpenWish) -> Result<Vec<u8>, Error> {
    let repos = match shared_with(ctx, &network)? {
        Shared::All => Shared::All,
        Shared::These(mut names) => {
            names.push(wish.repo.clone());
            Shared::These(names)
        }
    };
    let asked = Some(wish.asked);
    Ok(abi::encode(&Op::Share {
        network,
        repos,
        asked,
    }))
}

/// Puts a wish before whoever holds this network's links.
pub(crate) async fn ask_owners(ctx: &Ctx, network: NetworkId, asked: u64) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let unasked = wish(ctx, &network, asked)?.filter(|wish| wish.card.is_none());
    let Some(unasked) = unasked else {
        return Ok(());
    };
    let from = holders::page_of(ctx, &network).ok_or_else(|| {
        wrong_state("nothing here keeps links, or this network's name is no chain label")
    })?;
    let question = Question {
        key: key(asked),
        yes: yes(ctx, network, &unasked)?,
        no: abi::encode(&Op::Decline { network, asked }),
        why: why(ctx, network, &unasked.repo)?,
        from,
    };
    let voted = CallBrought::to_op(|brought| Op::Voted {
        network,
        asked,
        brought,
    });
    let holder = crosspond_trait::here(ctx)?.holder;
    let card = holders::ask(ctx, holder, question, voted).await?;
    if let Some(open) = wish(ctx, &network, asked)? {
        let card = Some(card);
        let open = Wished::Open(OpenWish { card, ..open });
        WISHES.put(ctx, &network, &open);
    }
    Ok(())
}

pub(crate) fn voted(
    ctx: &ExecCtx,
    network: NetworkId,
    asked: u64,
    brought: CallBrought,
) -> Result<(), Error> {
    let Some(wish) = wish(ctx, &network, asked)? else {
        return Ok(());
    };
    let yes = yes(ctx, network, &wish)?;
    match holders::said_no(ctx, yes, brought)? {
        true => turned_down(ctx, network),
        false => Ok(()),
    }
}

fn why(ctx: &QueryCtx, network: NetworkId, repo: &str) -> Result<String, Error> {
    let newest = crosspond_trait::links_to(ctx, network)?.pop();
    let called = match newest {
        Some(link) => crosspond_trait::called(ctx, link)?,
        None => None,
    };
    let name = called.unwrap_or_else(|| crate::first_digits(&network));
    let name = quoted(&name);
    Ok(format!(
        "Let {name} copy the repository {repo}\nYou are connected with it, and it asks for a copy of its own. A yes lets it copy {repo}, with its history and everything pushed to it later. What it copied it keeps, even if you stop sharing. After a no it copies no more than it may already."
    ))
}

pub(crate) fn sharing(ctx: &QueryCtx, network: &NetworkId) -> Result<Sharing, Error> {
    let declined = WISHES.get(ctx, network)? == Some(Wished::Declined);
    let wish = open_wish(ctx, network)?.map(|wish| Wish {
        asked: wish.asked,
        repo: wish.repo,
        since: wish.since,
        approval: wish.card.map(|card| card.number.get()),
    });
    Ok(Sharing {
        repos: shared_with(ctx, network)?,
        wish,
        declined,
    })
}
