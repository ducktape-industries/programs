//! The files device a company's node places as files (J-997 L2.4 A): each head, holding its placement,
//! it publishes its device entry and KeyPackages until live, then answers each search named to it
//! since the last head with a sealed page of hits from its own index, or Failed with why it can't.
mod hosted;
#[cfg(test)]
mod tests;

use abi::role::halo::{Event, QUERY as ASK, QueryAsk};
use contract::{Answer, Asked, Op, PageRequest, Query, Reply, Sealed};
use error::Error;
use files::Layout;
use files_sealed::asking::{self, Asking, HITS, QUERY};
use files_sealed::{PAGE, Slot, index, opened, readers, state};
use program::kernel::error_from;
use program::{Awaiting, Ctx, Program, QueryCtx, invalid, not_found, unauthorized, wrong_state};

pub use hosted::{Node, secret_name};

pub const RESTARTED: &str = "the halo restarted while this search was answered";

pub struct FilesHalo;

impl Program for FilesHalo {
    const NAME: &'static str = contract::DEVICE;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

pub fn due(searches: Vec<Asked>, since: u64, height: u64) -> Vec<Asked> {
    searches
        .into_iter()
        .filter(|asked| (since < asked.asked) & (asked.asked <= height))
        .collect()
}

pub fn left(searches: Vec<Asked>, loaded: u64) -> Vec<Asked> {
    searches
        .into_iter()
        .filter(|asked| asked.asked <= loaded)
        .collect()
}

async fn pending(node: &Node) -> Result<Vec<Asked>, Error> {
    let mut searches = Vec::new();
    let mut page = PageRequest::first(PAGE.into());
    loop {
        let asked = Query::Pending {
            node: node.key.clone(),
            page,
        };
        let ask = QueryAsk {
            program: contract::PROGRAM.into(),
            query: abi::encode(&asked),
        };
        let answer = node.ctx.call_raw(ASK, abi::encode(&ask)).await?;
        let Reply::Pending(found) = abi::decode(&answer).map_err(error_from)? else {
            return Err(wrong_state(
                "files-search answered Pending with another reply",
            ));
        };
        searches.extend(found.items);
        match found.next {
            Some(next) => page = PageRequest::resume(Some(next), PAGE.into()),
            None => return Ok(searches),
        }
    }
}

async fn account(node: &Node) -> Result<u64, Error> {
    let asked = identity::ask::OfKey {
        key: node.key.clone(),
    };
    let found = mls_view::Device::query(node, asked).await?;
    found.ok_or_else(|| {
        not_found(format!(
            "node {} acts as no account: its files device is that account's",
            abi::hex(&node.key)
        ))
    })
}

async fn searched(node: &Node, slot: &Slot<Node>, me: u64, asked: &Asked) -> Result<Sealed, Error> {
    let folder = asked.folder.as_str();
    let sealed = state(node, folder).await?;
    let Some(sealed) = sealed.filter(|sealed| sealed.folder == folder) else {
        return Err(not_found(format!("{folder} is no sealed folder")));
    };
    if sealed.sealed.layout != Layout::Company {
        return Err(invalid(format!(
            "{folder} is no company folder: its readers search it on their own devices"
        )));
    }
    if !readers(node, folder).await?.contains(&asked.asker) {
        return Err(unauthorized(format!(
            "account {} does not read {folder}",
            asked.asker
        )));
    }
    let held = mls_view::ready(node, slot, me).await?;
    let secret = held.agreement.secret;
    let asking: Asking = asking::opened(&secret, QUERY, folder, asked.asker, &asked.query)?;
    let Some(opened) = opened(node, &held, &sealed).await? else {
        return Err(wrong_state(format!(
            "this node holds no leaf of {folder} yet: a reader's device adds it at its next commit"
        )));
    };
    let mut kept = index::load(node, &held, folder).await?;
    if kept.bring_up(node, &opened).await? {
        index::keep(node, &held, folder, &kept).await?;
    }
    let hits = kept.find(&asking.text);
    let found = asking::page(hits, asking.after.as_deref(), asking.limit);
    asking::sealed(&asked.to, HITS, folder, asked.asker, &found)
}

async fn answered(node: &Node, id: u64, answer: Answer) -> Result<(), Error> {
    node.submit_search(&Op::Answer { id, answer }).await
}

pub async fn answer_all<Fs, Fa>(
    due: Vec<Asked>,
    ready: Result<u64, Error>,
    search: impl Fn(u64, Asked) -> Fs,
    send: impl Fn(u64, Answer) -> Fa,
) -> Result<(), Error>
where
    Fs: Future<Output = Result<Sealed, Error>>,
    Fa: Future<Output = Result<(), Error>>,
{
    let mut refused = None;
    for asked in due {
        let id = asked.id;
        let answer = match &ready {
            Ok(me) => match search(*me, asked).await {
                Ok(hits) => Answer::Hits(hits),
                Err(why) => Answer::Failed(why.message),
            },
            Err(why) => Answer::Failed(why.message.clone()),
        };
        if let Err(why) = send(id, answer).await {
            refused.get_or_insert(why);
        }
    }
    match (ready, refused) {
        (Err(why), _) | (Ok(_), Some(why)) => Err(why),
        (Ok(_), None) => Ok(()),
    }
}

async fn failed(node: &Node, searches: Vec<Asked>, why: &str) -> Result<(), Error> {
    let mut refused = None;
    for asked in searches {
        let failed = Answer::Failed(why.to_owned());
        if let Err(why) = answered(node, asked.id, failed).await {
            refused.get_or_insert(why);
        }
    }
    refused.map_or(Ok(()), Err)
}

async fn prepared(node: &Node, slot: &Slot<Node>) -> Result<u64, Error> {
    node.hold().await?;
    let me = account(node).await?;
    if !mls_view::is_live(node, slot, me, &node.key).await? {
        mls_view::publish(node, slot, me, &node.key).await?;
    }
    Ok(me)
}

async fn head(node: &Node, since: u64, height: u64) -> Result<(), Error> {
    let due = due(pending(node).await?, since, height);
    let slot = Slot::<Node>::default();
    let ready = prepared(node, &slot).await;
    let slot = &slot;
    let search = |me, asked: Asked| async move { searched(node, slot, me, &asked).await };
    let send = |id, answer| answered(node, id, answer);
    answer_all(due, ready, search, send).await
}

impl Awaiting for FilesHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let placement = hosted::placement(&ctx).await?;
        let loaded = ctx.env().height;
        let node = Node {
            ctx,
            key: placement.node,
        };
        match event {
            Event::Placed { .. } => {
                failed(&node, left(pending(&node).await?, loaded), RESTARTED).await
            }
            Event::Head { height, since } => head(&node, since, height).await,
            Event::Unfinished { since, height, why } => {
                failed(&node, due(pending(&node).await?, since, height), &why).await
            }
            Event::Lane { .. } => Ok(()),
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(FilesHalo);
