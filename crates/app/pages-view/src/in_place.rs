//! Which embedded links the page shows itself in place of their card: those whose program offers the
//! reader something to do there (`link_actions`), such as a switch or a request that waits on them. Each is
//! asked once while the page shows it, so what the reader pressed doesn't fold under them.
use std::collections::{BTreeMap, BTreeSet};

use futures::future::join_all;
use link_offers::offers_something;
use view::Task;
use view::methods::NamedChanges;
use view::prelude::*;

use crate::Pages;
use crate::block::Kind;
use crate::blocks::names_a_page;

#[derive(Default)]
pub(crate) struct InPlace {
    reader: Option<u64>,
    /// Whether each link's program offered something; none where its answer could not be read.
    known: BTreeMap<String, Option<bool>>,
    reading: Option<Task<()>>,
    asked_again_on: BTreeMap<String, Task<()>>,
}

impl InPlace {
    pub(crate) fn shows(&self, link: &str) -> bool {
        self.known.get(link) == Some(&Some(true))
    }

    pub(crate) fn shown(&self) -> BTreeSet<String> {
        let known = self.known.iter();
        let shown = known.filter(|(_, offers)| **offers == Some(true));
        shown.map(|(link, _)| link.clone()).collect()
    }

    #[cfg(test)]
    pub(crate) fn stands(&mut self, link: &str) {
        self.known.insert(link.to_owned(), Some(true));
    }
}

fn program_of(link: &str) -> Option<String> {
    ducklink::Link::parse(link).ok().map(|link| link.program)
}

impl Pages {
    /// The links of the embeds the page shows. The app frames no page in a page.
    fn embedded_links(&self) -> BTreeSet<String> {
        let renames = self.renames();
        let rows = self.doc.as_ref().map(|doc| doc.drawn());
        let rows = rows.into_iter().flatten();
        let links = rows.filter_map(|row| match &row.block.kind {
            Kind::Embed { link, .. } => Some(link),
            _ => None,
        });
        let links = links.filter(|link| !names_a_page(link, &renames));
        links.cloned().collect()
    }

    pub(crate) fn settle_in_place(&mut self, cx: &mut Context<Self>) {
        if self.in_place.reader != self.me {
            self.in_place = InPlace {
                reader: self.me,
                ..InPlace::default()
            };
            cx.notify();
        }
        let Some(reader) = self.me.filter(|_| !self.in_a_card) else {
            return;
        };
        let embeds = self.embedded_links();
        let known = &mut self.in_place.known;
        known.retain(|link, _| embeds.contains(link));
        let asked = embeds.into_iter().filter(|link| !known.contains_key(link));
        let asked: Vec<String> = asked.collect();
        if asked.is_empty() | self.in_place.reading.is_some() {
            return;
        }
        let host = cx.host();
        let read = async move {
            let each = asked.into_iter().map(|link| {
                let host = host.clone();
                async move {
                    let offers = offers_something(&host, &link, reader).await;
                    (link, offers.ok())
                }
            });
            join_all(each).await
        };
        self.in_place.reading = Some(cx.hear(read, Self::in_place_landed));
    }

    fn in_place_landed(&mut self, read: Vec<(String, Option<bool>)>, cx: &mut Context<Self>) {
        self.in_place.reading = None;
        self.in_place.known.extend(read);
        self.follow_unread_in_place(cx);
        self.settle_in_place(cx);
        cx.notify();
    }

    /// Asks what could not be read again once its program changes.
    fn follow_unread_in_place(&mut self, cx: &mut Context<Self>) {
        let known = self.in_place.known.iter();
        let unread = known.filter(|(_, offers)| offers.is_none());
        let unread: BTreeSet<String> = unread.filter_map(|(link, _)| program_of(link)).collect();
        (self.in_place.asked_again_on).retain(|program, _| unread.contains(program));
        for program in unread {
            if self.in_place.asked_again_on.contains_key(&program) {
                continue;
            }
            let changed = program.clone();
            let follow = cx.follow::<NamedChanges>(program.clone(), move |view, change, cx| {
                if change.is_err() {
                    return;
                }
                let known = &mut view.in_place.known;
                known.retain(|link, offers| {
                    offers.is_some() || program_of(link).as_ref() != Some(&changed)
                });
                view.settle_in_place(cx);
            });
            self.in_place.asked_again_on.insert(program, follow);
        }
    }
}
