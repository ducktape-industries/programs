//! The web pages messages link. As a message is sent the host reads each page it links
//! (`link.page`), and once the network holds the message what the page says of itself is shown
//! under it (`ShowWebPage`), so no message waits for a site. The pages under the messages on screen
//! are read from the network (`WebPages`). A sealed room has none: what it links is its own.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::{Op, PagePicture, Resource, WEB_PICTURE, WebPage, web_links};
use futures::channel::oneshot;
use futures::future::{LocalBoxFuture, join_all};
use view::Host;
use view::methods::{self, BlobBody, LinkPage, NewBlob, PutBlobs, Submit};
use view::prelude::*;

use crate::Conversation;
use crate::composer::{Send, Target, Waiting};

#[derive(Default)]
pub(crate) struct WebPages {
    shown: Reread<Shown>,
    going: BTreeMap<String, Going>,
}

#[derive(PartialEq)]
struct Shown {
    room: String,
    pages: BTreeMap<(u64, String), WebPage>,
}

/// A linked page the host is reading.
pub(crate) struct Reading {
    address: String,
    page: LocalBoxFuture<'static, Option<methods::LinkedPage>>,
}

/// A message on its way to the network, whose links' pages wait to be shown under it.
enum Going {
    Unnamed(Resource, Vec<Reading>),
    Named {
        landed: oneshot::Sender<u64>,
        _row: view::Standing,
    },
}

impl Conversation {
    pub(crate) fn settle_web_pages(&mut self, linking: BTreeSet<u64>, cx: &mut Context<Self>) {
        let room = self.room_id();
        if linking.is_empty() {
            self.web_pages.shown = Reread::default();
            return;
        }
        let asked = conversations_contract::ask::WebPages {
            resource: crate::place::resource(&room),
            seqs: linking.into_iter().collect(),
        };
        cx.stand(
            self,
            |chat| &mut chat.web_pages.shown,
            asked,
            move |pages| Shown {
                room: room.clone(),
                pages: (pages.into_iter())
                    .filter_map(|page| page.read())
                    .map(|linked| ((linked.seq, linked.address), linked.page))
                    .collect(),
            },
            |chat, cx| {
                if let Some(refusal) = chat.web_pages.shown.refused() {
                    cx.log_refused("the pages messages link", refusal);
                }
            },
        );
    }

    pub(crate) fn web_page(&self, seq: u64, link: &str) -> Option<&WebPage> {
        let shown = self.web_pages.shown.ready()?;
        let at = (seq, link.to_owned());
        shown
            .pages
            .get(&at)
            .filter(|_| shown.room == self.room_id())
    }

    pub(crate) fn read_pages_of(&mut self, post: &Waiting, cx: &mut Context<Self>) {
        let channel = post.target.channel();
        let pages = self.read_pages(channel, crate::composer::web_links(&post.send.body), cx);
        if pages.is_empty() {
            return;
        }
        let going = Going::Unnamed(crate::place::resource(channel), pages);
        self.web_pages.going.insert(post.row.clone(), going);
    }

    pub(crate) fn follow_pages_of(
        &mut self,
        post: &str,
        message_id: String,
        cx: &mut Context<Self>,
    ) {
        let going = self.web_pages.going.remove(post);
        let Some(Going::Unnamed(resource, pages)) = going else {
            return;
        };
        let (landed, at) = oneshot::channel();
        let its_row = post.to_owned();
        let asked = conversations_contract::ask::MessageById { message_id };
        let row = cx.watch(asked, move |chat, answer, _| {
            let Ok(Some(row)) = answer else {
                return;
            };
            if let Some(Going::Named { landed, .. }) = chat.web_pages.going.remove(&its_row) {
                let _ = landed.send(row.seq);
            }
        });
        let going = Going::Named { landed, _row: row };
        self.web_pages.going.insert(post.to_owned(), going);
        let host = cx.host();
        cx.spawn(async move |_, _| {
            if let Ok(seq) = at.await {
                show(host, resource, seq, pages).await;
            }
        })
        .detach();
    }

    pub(crate) fn pages_added(
        &self,
        target: &Target,
        send: &Send,
        cx: &mut Context<Self>,
    ) -> Vec<Reading> {
        let before = crate::composer::web_links(send.over.as_deref().unwrap_or_default());
        let mut links = crate::composer::web_links(&send.body);
        links.retain(|link| !before.contains(link));
        self.read_pages(target.channel(), links, cx)
    }

    fn read_pages(
        &self,
        channel: &str,
        links: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Vec<Reading> {
        let may_read = self.host_reads_pages && self.unsealed(channel);
        let links = links.into_iter().filter(|_| may_read);
        let host = cx.host();
        links
            .map(|link| {
                let page = host.ask::<LinkPage>(link.clone());
                Reading {
                    address: link,
                    page: Box::pin(async move { page.await.ok().flatten() }),
                }
            })
            .collect()
    }
}

impl WebPages {
    pub(crate) fn is_discarded(&mut self, post: &str) {
        self.going.remove(post);
    }
}

pub(crate) async fn show(host: Host, resource: Resource, seq: u64, pages: Vec<Reading>) {
    let host = &host.unfelt();
    let shown = pages.into_iter().map(|Reading { address, page }| {
        let resource = resource.clone();
        async move {
            let Some(page) = page.await else {
                return;
            };
            let op = Op::ShowWebPage {
                resource,
                seq,
                address,
                page: Some(held(host, page).await.into()),
            };
            let shown = host.ask::<Submit<conversations_contract::Contract>>(op);
            if let Some(why) = design::failure(&shown.await) {
                host.log(format!("the page message {seq} links is not shown: {why}"));
            }
        }
    });
    join_all(shown).await;
}

async fn held(host: &Host, page: methods::LinkedPage) -> WebPage {
    let picture = match page.picture {
        Some(picture) => put(host, picture).await,
        None => None,
    };
    WebPage {
        title: page.title,
        description: page.description,
        picture,
    }
}

async fn put(host: &Host, picture: methods::PagePicture) -> Option<PagePicture> {
    let (width, height) = (picture.width, picture.height);
    let blob = NewBlob {
        kind: WEB_PICTURE.into(),
        body: BlobBody::Bytes(picture.jpeg),
    };
    let held = host.put(PutBlobs { blobs: vec![blob] }).await;
    let digest = held.ok()?.first().copied()?;
    Some(PagePicture {
        blob: conversations_contract::BlobId::Sha256(digest),
        width,
        height,
    })
}

pub(crate) fn links_a_page(row: &conversations_contract::MsgRow) -> bool {
    let is_held = row.seq != 0;
    is_held && !web_links(&row.blocks).is_empty()
}

pub(crate) fn web_host(link: &str) -> &str {
    let address = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"));
    let Some(address) = address else {
        return link;
    };
    let mut parts = address
        .trim_start_matches(['/', '\\'])
        .split(['/', '\\', '?', '#']);
    let authority = parts.next().unwrap_or_default();
    authority.rsplit('@').next().unwrap_or_default()
}
