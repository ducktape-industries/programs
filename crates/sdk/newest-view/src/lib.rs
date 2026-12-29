//! The newest thing each account did, in words: a page of the subscriptions role's `Newest`, each
//! worded by the program whose thing it is, so what the reader may not read is no line.

#[macro_use(say)]
extern crate view as _;

#[cfg(feature = "testing")]
pub mod testing;

use abi::open::{Later, Open};
use conversations_contract::{Address, MsgRow, POSTED_KIND, Posted};
use futures::StreamExt as _;
use futures::future::{join, ready};
use futures::stream::{self, Stream};
use identity_contract::Kind;
use store::standings::{Stage, Standing};
use subscriptions_contract::{Newest, PageRequest, Went};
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

/// What an account did, as it happened: [`What::words`] says it to whoever reads it now.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Posted(String),
    Acted { kind: String, title: String },
    Stands { stage: Stage, title: String },
    Named(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Did {
    pub n: u64,
    pub at: Option<u64>,
    pub who: u64,
    pub what: What,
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
    let (link, what, place) = match is_a_post {
        true => said(host, at, &newest, lines).await?,
        false => {
            let what = done(host, &at, newest.kind).await?;
            (link, what, Place::Program(at.program))
        }
    };
    let Later(at) = newest.time;
    Some(Did {
        n: newest.n,
        at,
        who: newest.by,
        what,
        place,
        link,
    })
}

async fn said(
    host: &Host,
    mut link: ducklink::Link,
    newest: &Newest,
    lines: u64,
) -> Option<(String, What, Place)> {
    let posted = conversations_contract::frame::decode::<Posted>(&newest.event)?;
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    let (at, _) = conversations_contract::link::of(&tail)?;
    let opened = in_a_thread_all_its_own(host, &posted).await;
    let seq = opened.unwrap_or(posted.seq);
    link.tail = conversations_contract::link::path(&read_at(&at, posted.thread), Some(seq));
    let program = at.resource.program.clone();
    let place = host.query(conversations_contract::ask::Label {
        resource: at.resource,
    });
    let (place, words) = join(place, view::preview::words(host, &link, lines)).await;
    let (title, words) = (place.ok().flatten()?.title, words?);
    let title = view::preview::with_links_named(host, &link.chain, &title).await;
    let place = match is_the_same(&title, &words) {
        true => Place::Program(program),
        false => Place::Named(title),
    };
    Some((link.to_string(), What::Posted(words), place))
}

/// Where a post is read. A room shows a thread on its own, so a link into one names the thread, and the
/// room need not find the message first. Anywhere else a reply is read in its whole conversation, which a
/// link that names the thread would leave out.
fn read_at(at: &Address, thread: Option<u64>) -> Address {
    let is_a_room = chat_contract::room_of(&at.resource.key()).is_some();
    match is_a_room {
        true => Address::in_thread(at.resource.clone(), thread),
        false => at.clone(),
    }
}

/// Whether a place is called what was said there, as one is that takes its first message for its
/// title: beside those words the title tells nothing. A message's words are marked and joined another
/// way than a title is, so the letters alone are compared.
fn is_the_same(title: &str, words: &str) -> bool {
    let letters = |text: &str| -> String { text.chars().filter(|c| c.is_alphanumeric()).collect() };
    letters(title) == letters(words)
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

async fn done(host: &Host, at: &ducklink::Link, kind: String) -> Option<What> {
    let title = of_link::<Named>(host, at).await?;
    let stands = match is_told_by_how_it_stands(&kind) {
        true => of_link::<Stands>(host, at).await,
        false => None,
    };
    Some(match stands {
        Some(Standing { stage, .. }) => What::Stands { stage, title },
        None if is_a_verb(&kind) => {
            let title = short_of_its_state(&title, &kind).to_owned();
            What::Acted { kind, title }
        }
        None => What::Named(title),
    })
}

fn is_told_by_how_it_stands(kind: &str) -> bool {
    Went::of(kind).map_or(!is_a_verb(kind), Went::is_over)
}

fn is_a_verb(kind: &str) -> bool {
    kind.ends_with("ed") | Went::of(kind).is_some()
}

fn short_of_its_state<'a>(title: &'a str, kind: &str) -> &'a str {
    match title.rsplit_once(" · ") {
        Some((name, state)) if kind.starts_with(state) => name,
        _ => title,
    }
}

impl What {
    pub fn words(&self) -> String {
        match self {
            What::Posted(words) if words.is_empty() => say!(posted).to_owned(),
            What::Posted(words) => words.clone(),
            What::Acted { kind, title } => acted(kind, title),
            What::Stands { stage, title } => format!("{}: {title}", word(stage)),
            What::Named(title) => title.clone(),
        }
    }
}

const ACTS: [(&str, Words); 27] = [
    ("adopted", crate::sentences::adopted),
    ("agreed", crate::sentences::agreed_to),
    ("asked", crate::sentences::asked_for),
    ("changed", crate::sentences::changed),
    ("checked", crate::sentences::checked),
    ("closed", crate::sentences::closed),
    ("dispatched", crate::sentences::dispatched),
    ("edited", crate::sentences::edited),
    ("ended", crate::sentences::ended),
    ("errored", crate::sentences::could_not_finish),
    ("failed", crate::sentences::failed),
    ("merge_asked", crate::sentences::asked_to_merge),
    ("merged", crate::sentences::merged),
    ("moved", crate::sentences::moved),
    ("opened", crate::sentences::opened),
    ("passed", crate::sentences::passed),
    ("proposed", crate::sentences::proposed),
    ("pushed", crate::sentences::pushed),
    ("resumed", crate::sentences::resumed),
    ("reviewed", crate::sentences::reviewed),
    ("revoked", crate::sentences::revoked),
    ("scheduled", crate::sentences::scheduled),
    ("started", crate::sentences::started),
    ("superseded", crate::sentences::superseded),
    ("suspended", crate::sentences::suspended),
    ("user-created", crate::sentences::user_created),
    ("withdrawn", crate::sentences::took_back),
];

fn acted(kind: &str, title: &str) -> String {
    match ACTS.iter().find(|(said, _)| *said == kind) {
        Some((_, act)) => say!(act_title, act, title),
        None => format!("{} {title}", capitalised(kind)),
    }
}

fn capitalised(kind: &str) -> String {
    let mut letters = kind.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn word(stage: &Stage) -> &str {
    match stage {
        Stage::Unstarted { word } | Stage::Over { word, .. } => word,
        Stage::UnderWay => say!(under_way),
        Stage::Waiting { .. } => say!(waiting),
    }
}

view::sentences!();
