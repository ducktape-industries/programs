//! The newest thing each account did, in words: a page of the subscriptions role's `Newest`, each
//! worded by the program whose thing it is, so what the reader may not read is no line.
#[cfg(feature = "testing")]
pub mod testing;

use abi::open::{Later, Open};
use conversations_contract::{MsgRow, POSTED_KIND, Posted};
use futures::StreamExt as _;
use futures::future::{join, ready};
use futures::stream::{self, Stream};
use identity_contract::Kind;
use store::standings::Stage;
use subscriptions_contract::{Newest, PageRequest};
use view::block_clock::BlockClock;
use view::design;
use view::host::Page;
use view::labels::{Named, Stands, of_link};
use view::motion::{Enter, Motion, Pose};
use view::prelude::*;
use view::{Div, Stateful};

const DOT: f32 = 6.;

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Named(String),
    Program(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Did {
    pub n: u64,
    pub at: Option<u64>,
    pub who: u64,
    pub words: String,
    pub place: Place,
    pub link: String,
}

pub fn beat(newest: u64, came: bool, theme: &Theme) -> Stateful<Div> {
    let big = Enter {
        pose: Pose {
            scale: Some(1.6),
            ..Default::default()
        },
        timing: design::TAP,
        ..Default::default()
    };
    div()
        .id(ElementId::Name(format!("now-beat-{newest}").into()))
        .flex_none()
        .size(px(DOT))
        .rounded_full()
        .bg(theme.success)
        .motion(Motion {
            enter: came.then_some(big),
            ..Default::default()
        })
}

pub async fn page(
    host: &Host,
    after: Option<Vec<u8>>,
    limit: Option<u64>,
) -> Result<Page<Newest>, Error> {
    let page = PageRequest { after, limit };
    let heard = host
        .query(subscriptions_contract::ask::Newest { page })
        .await?;
    let mut kept: Vec<Newest> = heard.items.iter().filter_map(Open::read).collect();
    let says_no_time = |newest: &Newest| matches!(newest.time, Later(None));
    if kept.iter().any(says_no_time)
        && let Ok(clock) = BlockClock::read(host).await
    {
        for newest in &mut kept {
            let Later(time) = &mut newest.time;
            time.get_or_insert(clock.came(newest.height));
        }
    }
    Ok((kept, heard.next))
}

pub fn worded<'a>(
    host: &'a Host,
    chain: &'a str,
    newest: impl IntoIterator<Item = Newest> + 'a,
    at_once: usize,
    lines: u64,
) -> impl Stream<Item = Did> + 'a {
    stream::iter(newest)
        .map(move |newest| did(host, chain, newest, lines))
        .buffered(at_once)
        .filter_map(ready)
}

async fn did(host: &Host, chain: &str, newest: Newest, lines: u64) -> Option<Did> {
    let number = newest.by;
    let asked = host.query(identity_contract::ask::Profile { number }).await;
    let who = asked.ok().flatten()?;
    let is_a_program = matches!(who.kind, Kind::System(_));
    if is_a_program {
        return None;
    }
    let link = ducklink::on_chain(chain, &newest.address)?;
    let at = ducklink::Link::parse(&link).ok()?;
    let is_a_post = (at.program == conversations_contract::PROGRAM) & (newest.kind == POSTED_KIND);
    let (link, words, place) = match is_a_post {
        true => said(host, at, &newest, lines).await?,
        false => {
            let words = done(host, &at, &newest.kind).await?;
            (link, words, Place::Program(at.program))
        }
    };
    let Later(at) = newest.time;
    Some(Did {
        n: newest.n,
        at,
        who: newest.by,
        words,
        place,
        link,
    })
}

async fn said(
    host: &Host,
    mut link: ducklink::Link,
    newest: &Newest,
    lines: u64,
) -> Option<(String, String, Place)> {
    let posted = conversations_contract::frame::decode::<Posted>(&newest.event)?;
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    let (at, _) = conversations_contract::link::of(&tail)?;
    let opened = in_a_thread_all_its_own(host, &posted).await;
    link.tail = conversations_contract::link::path(&at, Some(opened.unwrap_or(posted.seq)));
    let place = host.query(conversations_contract::ask::Label {
        resource: at.resource,
    });
    let (place, words) = join(place, view::preview::words(host, &link, lines)).await;
    let words = Some(words?).filter(|words| !words.is_empty());
    let words = words.or_else(|| verb(&newest.kind)).unwrap_or_default();
    let place = Place::Named(place.ok().flatten()?.title);
    Some((link.to_string(), words, place))
}

async fn in_a_thread_all_its_own(host: &Host, posted: &Posted) -> Option<u64> {
    let root_seq = posted.thread?;
    let resource = &posted.resource;
    let its_own = |message: &MsgRow| message.author == posted.author;
    let thread = host.query(conversations_contract::ask::Thread {
        resource: resource.clone(),
        root_seq,
        viewer: Vec::new(),
        page: conversations_contract::PageRequest::first(1),
    });
    let repliers = host.query(conversations_contract::ask::Repliers {
        resource: resource.clone(),
        roots: vec![root_seq],
    });
    let (thread, repliers) = join(thread, repliers).await;
    let (root, _) = thread.ok()?;
    let opened_it = root.as_ref().is_some_and(its_own);
    let repliers = repliers.ok()?;
    let nobody_else_answered = repliers.iter().flat_map(|(_, rows)| rows).all(its_own);
    (opened_it & nobody_else_answered).then_some(root_seq)
}

async fn done(host: &Host, at: &ducklink::Link, kind: &str) -> Option<String> {
    let title = of_link::<Named>(host, at).await?;
    if let Some(verb) = verb(kind) {
        return Some(format!("{verb} {}", short_of_its_state(&title, kind)));
    }
    let stands = of_link::<Stands>(host, at).await;
    Some(match stands {
        Some(standing) => format!("{}: {title}", word(standing.stage)),
        None => title,
    })
}

fn verb(kind: &str) -> Option<String> {
    let mut letters = kind.chars();
    let first = letters.next()?;
    let says_what_was_done = kind.ends_with("ed");
    says_what_was_done.then(|| first.to_uppercase().chain(letters).collect())
}

fn short_of_its_state<'a>(title: &'a str, kind: &str) -> &'a str {
    match title.rsplit_once(" · ") {
        Some((name, state)) if kind.starts_with(state) => name,
        _ => title,
    }
}

fn word(stage: Stage) -> String {
    match stage {
        Stage::Unstarted { word } | Stage::Over { word, .. } => word,
        Stage::UnderWay => "Under way".to_owned(),
        Stage::Waiting { .. } => "Waiting".to_owned(),
    }
}
