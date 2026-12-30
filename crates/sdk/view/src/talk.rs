//! What was said somewhere, read from whichever programs keep it: the conversation a link of any
//! program's names, the message a seq names there, and what a person reads for the thing it is about.
use messaging_trait::{Address, Message, PageRequest, link};
use resource_trait::{Described, Label, Resource, What};

use crate::host::{Error, Host};
use crate::renamed::Names;

/// The conversation a link of this network names, with the seq of the message where it names one: at
/// the thread that message opens or is said in. None for a link that names nothing said at.
pub async fn named(
    host: &Host,
    chain: &str,
    link: &str,
) -> Result<Option<(Address, Option<u64>)>, Error> {
    let here = chain.parse::<ducklink::ChainId>().ok();
    let link = ducklink::Link::parse(link).ok();
    let Some(link) = link.filter(|link| Some(&link.chain) == here.as_ref()) else {
        return Ok(None);
    };
    let seat = host.seat(messaging_trait::NAME).await?;
    let is_its_own = Names::default().same(host, &link.program, &seat).await?;
    let named = tail_of(host, &link.program, link.tail).await?;
    match named {
        Some((at, seq @ Some(_))) if !is_its_own => {
            tail_of(host, &seat, link::path(&at, seq)).await
        }
        named => Ok(named),
    }
}

async fn tail_of(
    host: &Host,
    program: &str,
    tail: Vec<String>,
) -> Result<Option<(Address, Option<u64>)>, Error> {
    let what = What::Link { tail };
    let described = described(host, program, what).await?;
    Ok(described.map(|named| (named.at, named.seq)))
}

/// What `program` says of something of its own; none where nothing there is discussed.
pub async fn described(host: &Host, program: &str, what: What) -> Result<Option<Described>, Error> {
    let asked = resource_trait::ask::Describe { what };
    match host.query_of(program, asked).await {
        Err(refusal) if refusal.code == error::code::UNSUPPORTED => Ok(None),
        described => described,
    }
}

/// What a person reads for the resource an address names, or the part of it.
pub async fn label(host: &Host, at: &Address) -> Result<Option<Label>, Error> {
    let Resource { program, kind, id } = at.resource.clone();
    let what = What::Object {
        kind,
        id,
        part: at.timeline().to_vec(),
    };
    let described = described(host, &program, what).await?;
    Ok(described.and_then(|described| described.label))
}

/// The message `seq` of a place, in whichever thread of it that stands.
pub async fn message(host: &Host, at: Address, seq: u64) -> Result<Option<Message>, Error> {
    let asked = messaging_trait::ask::Messages {
        at,
        around: Some(seq),
        reader: None,
        page: PageRequest::first(1),
    };
    let around = host.query(asked).await?.items;
    Ok(around.into_iter().find(|said| said.seq == seq))
}

/// The link that opens a conversation, or a message of it, where `program` keeps what is said.
pub fn link_to(chain: &str, program: &str, at: &Address, seq: Option<u64>) -> Option<String> {
    let path = link::path(at, seq);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::mint(chain, program, &path)
}
