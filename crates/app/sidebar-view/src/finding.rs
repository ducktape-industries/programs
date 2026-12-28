//! What is found on a network by the text a person typed. Each program whose interface has
//! `links_found` is asked for it, all at once, and what they answer is one list: what is called
//! that, the best fit first and each program's first before any one's second, then what says it.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use futures::future::join_all;
use store::found::{self, FoundBy, FoundLink};
use view::methods::{SlotFound, SlotFoundRow};
use view::prelude::*;
use view::schema::{self, Part, Unanswered};
use view::stamped::Stamped;
use words::Fit;

const ROWS: usize = 20;

/// What holds a finder: the sidebar a person looks in, or its notifier, which looks for the app's
/// search. `moved` is told that other programs answer now, or that something else is found.
pub(crate) trait Finds: Sized + 'static {
    fn finder(&mut self) -> &mut Finder;
    fn moved(&mut self, cx: &mut Context<Self>);
}

/// What is looked for, by whom and on which network.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sought {
    pub(crate) chain: String,
    pub(crate) account: Option<u64>,
    pub(crate) text: String,
}

/// The programs that answer, each with how it is asked; short where one that may answer was not read.
#[derive(Clone, Default, PartialEq)]
struct Finders {
    programs: BTreeMap<String, Part>,
    is_short: bool,
}

/// What one program found, short where there may be more that it did not say. It is asked on while its
/// pages bring too few, since one may bring none and still not be the last.
#[derive(Default)]
struct Said {
    links: Vec<FoundLink>,
    is_short: bool,
}

/// Looks for one text at a time: another one lets go of what is out for the last, whose rows stand
/// until something is found for the new one or all have answered.
#[derive(Default)]
pub(crate) struct Finder {
    finders: Stamped<Option<Finders>>,
    sought: Sought,
    said: BTreeMap<String, Said>,
    found: SlotFound,
    asks: Vec<Task<()>>,
    following: Option<Task<()>>,
}

impl Finder {
    pub(crate) fn stamp(&self) -> u64 {
        self.finders.stamp()
    }

    pub(crate) fn asks(&self, program: &str) -> bool {
        let finders = self.finders.as_ref();
        finders.is_some_and(|finders| finders.programs.contains_key(program))
    }

    pub(crate) fn found(&self) -> &SlotFound {
        &self.found
    }

    pub(crate) fn is_looking(&self) -> bool {
        self.found.searching | (self.found.text != self.sought.text)
    }

    pub(crate) fn learn<V: Finds>(&mut self, cx: &mut Context<V>) {
        if self.following.is_some() {
            return;
        }
        let following = cx.keep(
            |_: &mut V, reading| finders(reading.host()),
            |view: &mut V, read, cx| {
                let held = &mut view.finder().finders;
                let before = held.take();
                **held = Some(read.unwrap_or_else(|_| Finders {
                    is_short: true,
                    ..before.unwrap_or_default()
                }));
                view.moved(cx);
                ask(view, cx);
            },
        );
        self.following = Some(following);
    }

    fn found_now(&self) -> SlotFound {
        let Sought { chain, text, .. } = &self.sought;
        if text.is_empty() {
            return SlotFound::default();
        }
        let finders = self.finders.as_ref();
        SlotFound {
            ask: None,
            text: text.clone(),
            rows: rows(chain, text, &self.said),
            searching: finders.is_none_or(|finders| self.said.len() < finders.programs.len()),
            missed: finders.is_some_and(|finders| finders.is_short)
                | self.said.values().any(|said| said.is_short),
        }
    }

    pub(crate) fn whole(
        &self,
        host: Host,
        text: String,
    ) -> Option<impl Future<Output = SlotFound> + use<>> {
        let chain = self.sought.chain.clone();
        let finders = self.finders.as_ref().filter(|_| !chain.is_empty());
        let Finders { programs, is_short } = finders?.clone();
        Some(async move {
            let asks = programs.into_iter().map(|(program, part)| {
                let answer = answer(host.clone(), program.clone(), part, text.clone());
                async move { (program, answer.await) }
            });
            let said: BTreeMap<String, Said> = join_all(asks).await.into_iter().collect();
            SlotFound {
                ask: None,
                rows: rows(&chain, &text, &said),
                text,
                searching: false,
                missed: is_short | said.values().any(|said| said.is_short),
            }
        })
    }
}

fn rows(chain: &str, text: &str, said: &BTreeMap<String, Said>) -> Vec<SlotFoundRow> {
    let typed = words::fold(text);
    let mut rows = Vec::new();
    for (answered, said) in said {
        for (place, link) in said.links.iter().enumerate() {
            let Some(address) = ducklink::on_chain(chain, &link.address) else {
                continue;
            };
            let by_name = link.by == FoundBy::Name;
            let named = ducklink::program_of(&link.address).filter(|_| by_name);
            let stands = by_name.then(|| (Reverse(Fit::of(&typed, &link.name, "")), place));
            let row = SlotFoundRow {
                title: link.name.clone(),
                meta: link.beside.clone(),
                link: address,
                program: named.unwrap_or_else(|| answered.clone()),
                by_name,
            };
            rows.push(((!by_name, stands), row));
        }
    }
    rows.sort_by_key(|(stands, _)| *stands);
    let mut links = BTreeSet::new();
    (rows.into_iter().map(|(_, row)| row))
        .filter(|row| links.insert(row.link.clone()))
        .collect()
}

pub(crate) fn look_for<V: Finds>(view: &mut V, sought: Sought, cx: &mut Context<V>) {
    if view.finder().sought != sought {
        view.finder().sought = sought;
        ask(view, cx);
    }
}

fn ask<V: Finds>(view: &mut V, cx: &mut Context<V>) {
    let finder = view.finder();
    finder.said.clear();
    let text = &finder.sought.text;
    let finders = finder.finders.as_ref().filter(|_| !text.is_empty());
    let programs = finders.into_iter().flat_map(|finders| &finders.programs);
    let asks = programs.map(|(program, part)| {
        let answer = answer(cx.host(), program.clone(), part.clone(), text.clone());
        let program = program.clone();
        cx.hear(answer, move |view: &mut V, said, cx| {
            view.finder().said.insert(program, said);
            settle(view, cx);
        })
    });
    let asks = asks.collect();
    finder.asks = asks;
    settle(view, cx);
}

fn settle<V: Finds>(view: &mut V, cx: &mut Context<V>) {
    let finder = view.finder();
    let found = finder.found_now();
    let is_to_stand = !found.rows.is_empty() | !found.searching;
    if is_to_stand & (finder.found != found) {
        finder.found = found;
        view.moved(cx);
    }
}

async fn finders(host: Host) -> Result<Finders, Error> {
    let (_, running, _) = host.query(programs_contract::ask::Roster).await?;
    let read = running.into_iter().map(|entry| {
        let host = host.clone();
        async move {
            let part = schema::part_in(&host, &entry.program, entry.code, found::QUERY).await;
            (entry.program, part)
        }
    });
    let mut finders = Finders::default();
    for (program, part) in join_all(read).await {
        match part {
            Ok(Some(part)) => {
                finders.programs.insert(program, part);
            }
            Ok(None) => {}
            Err(_) => finders.is_short = true,
        }
    }
    Ok(finders)
}

async fn answer(host: Host, program: String, part: Part, text: String) -> Said {
    let mut said = Said::default();
    let mut after = None;
    loop {
        let query = found::query(&text, after.as_ref(), ROWS as u64);
        let page = match schema::ask(&host, &program, &part, &query).await {
            Ok(reply) => found::page(&reply),
            Err(Unanswered::Unfit(_)) => return said,
            Err(unanswered) => {
                let refused = Error::from(unanswered);
                host.log(format!("Sidebar: finding in {program} refused: {refused}"));
                None
            }
        };
        let Some(page) = page else {
            said.is_short = true;
            return said;
        };
        said.is_short |= page.is_short;
        said.links.extend(page.links);
        after = page.next;
        let goes_on = after.is_some() & (said.links.len() < ROWS);
        if !goes_on {
            said.links.truncate(ROWS);
            return said;
        }
    }
}
