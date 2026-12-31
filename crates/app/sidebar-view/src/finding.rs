//! What is found on a network by the text a person typed. Each program whose interface has
//! `links_found` is asked for it, all at once, and what they answer is one list: what is called
//! that, the best fit first and each program's first before any one's second, then what says it, and
//! last what is put away and holds it somewhere in its name. What is put away and has a name that
//! begins so is what the person is typing, so it stands with what is called that.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use futures::future::join_all;
use store::found::{self, FoundBy, FoundLink};
use view::methods::{SlotFound, SlotFoundRow};
use view::prelude::*;
use view::schema::{self, Part, Unanswered};
use view::stamped::Stamped;
use words::Fit;

use crate::answering::{Answering, answering};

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

/// What one program found, short where there may be more that it did not say. It is asked on while its
/// pages bring too few, since one may bring none and still not be the last. `is_earlier` is what it found
/// for the text before that fits this one as well: it has yet to answer.
#[derive(Default)]
struct Said {
    links: Vec<FoundLink>,
    is_short: bool,
    is_earlier: bool,
}

/// Looks for one text at a time: another one lets go of what is out for the last. What each program found
/// for that and still fits stands for the new one until that program answers; where nothing does, all of it
/// stands until something is found or all have answered.
#[derive(Default)]
pub(crate) struct Finder {
    finders: Stamped<Option<Answering>>,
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
            |_: &mut V, reading| answering(reading.host(), found::QUERY),
            |view: &mut V, read, cx| {
                let held = &mut view.finder().finders;
                let before = held.take();
                **held = Some(read.unwrap_or_else(|_| Answering {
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
        let is_out = |program: &String| self.said.get(program).is_none_or(|said| said.is_earlier);
        SlotFound {
            ask: None,
            text: text.clone(),
            rows: rows(chain, text, &self.said),
            searching: finders.is_none_or(|finders| finders.programs.keys().any(is_out)),
            missed: finders.is_some_and(|finders| finders.is_short)
                | self.said.values().any(|said| said.is_short),
        }
    }

    fn keep_what_fits(&mut self) {
        let typed = words::fold(&self.sought.text);
        let finders = self.finders.as_ref().filter(|_| !typed.is_empty());
        let is_asked = |program: &String| {
            finders.is_some_and(|finders| finders.programs.contains_key(program))
        };
        let still_fits = |link: &FoundLink| Fit::of(&typed, &link.name, "") >= Some(Fit::Word);
        self.said.retain(|program, said| {
            said.links.retain(still_fits);
            said.is_short = false;
            said.is_earlier = true;
            is_asked(program) & !said.links.is_empty()
        });
    }

    pub(crate) fn whole(
        &self,
        host: Host,
        text: String,
    ) -> Option<impl Future<Output = SlotFound> + use<>> {
        let chain = self.sought.chain.clone();
        let finders = self.finders.as_ref().filter(|_| !chain.is_empty());
        let Answering { programs, is_short } = finders?.clone();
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

/// Which part of the list a link found stands in, in the order they are shown.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stands {
    Called,
    Says,
    PutAway,
}

fn rows(chain: &str, text: &str, said: &BTreeMap<String, Said>) -> Vec<SlotFoundRow> {
    let typed = words::fold(text);
    let mut rows = Vec::new();
    for (answered, said) in said {
        for (place, link) in said.links.iter().enumerate() {
            let Some(address) = ducklink::on_chain(chain, &link.address) else {
                continue;
            };
            let fit = Fit::of(&typed, &link.name, "");
            let is_put_away = link.by == FoundBy::NamePutAway;
            let part = match link.by {
                FoundBy::NamePutAway if fit < Some(Fit::Start) => Stands::PutAway,
                FoundBy::Name | FoundBy::NamePutAway => Stands::Called,
                FoundBy::Words | FoundBy::Other(_) => Stands::Says,
            };
            let named = ducklink::program_of(&link.address).filter(|_| part != Stands::Says);
            let by_name = part == Stands::Called;
            let fits = by_name.then_some((Reverse(fit), is_put_away, place));
            let row = SlotFoundRow {
                title: link.name.clone(),
                meta: link.beside.clone(),
                link: address,
                program: named.unwrap_or_else(|| answered.clone()),
                by_name,
            };
            rows.push(((part, fits), row));
        }
    }
    rows.sort_by_key(|(stands, _)| *stands);
    let mut links = BTreeSet::new();
    (rows.into_iter().map(|(_, row)| row))
        .filter(|row| links.insert(row.link.clone()))
        .collect()
}

pub(crate) fn look_for<V: Finds>(view: &mut V, sought: Sought, cx: &mut Context<V>) {
    let finder = view.finder();
    if finder.sought == sought {
        return;
    }
    let was = &finder.sought;
    if (&was.chain, was.account) != (&sought.chain, sought.account) {
        finder.said.clear();
        finder.found = SlotFound::default();
    }
    finder.sought = sought;
    ask(view, cx);
}

fn ask<V: Finds>(view: &mut V, cx: &mut Context<V>) {
    let finder = view.finder();
    finder.keep_what_fits();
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
