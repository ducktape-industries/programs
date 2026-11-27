//! A link to a canvas file draws as a card: its first frame's picture and name, as the canvas view
//! last kept them in files (`canvas_files`), read again whenever files moves; a press opens it.
use std::collections::{BTreeMap, BTreeSet};

use canvas_files::Previews;
use files::{BlobId, Node};
use view::FontWeight;
use view::prelude::*;

use crate::attach::Picture;
use crate::ui::attachment::{FILE_W, PICTURE_H};
use crate::{Chat, Pane, words};

const READING: &str = "Reading the canvas…";
const UNSEEN: &str = "Open the canvas to see it.";

#[derive(Default)]
pub(crate) struct CanvasCards {
    read: BTreeMap<String, Read>,
    wanted: BTreeSet<String>,
    asking: bool,
    stale: bool,
    moved: Option<view::Task<()>>,
}

#[derive(Clone, PartialEq)]
pub(crate) enum Read {
    Asking,
    Shown {
        index: Option<BlobId>,
        frame: Option<(String, Option<Picture>)>,
    },
    Failed,
}

impl Chat {
    pub(crate) fn canvases_seen(&self, blocks: &[conversations::Block]) -> Vec<Option<Read>> {
        let chain = &self.session.chain_id;
        conversations::every_block(blocks)
            .flat_map(|block| crate::markup::canvases(block, chain))
            .filter_map(|url| crate::markup::canvas_path(&url))
            .map(|path| self.canvas_cards.read.get(&path).cloned())
            .collect()
    }

    pub(crate) fn settle_canvas_cards(&mut self, cx: &mut Context<Self>) {
        let chain = self.session.chain_id.clone();
        let sealed = self.room.as_ref().is_some_and(|room| self.sealed(&room.id));
        let wanted: BTreeSet<String> = [Pane::Timeline, Pane::Thread]
            .into_iter()
            .filter(|_| !sealed)
            .flat_map(|pane| self.shown(pane))
            .flat_map(|row| conversations::every_block(&row.blocks))
            .flat_map(|block| crate::markup::canvases(block, &chain))
            .filter_map(|url| crate::markup::canvas_path(&url))
            .collect();
        self.canvas_cards
            .read
            .retain(|path, _| wanted.contains(path));
        let nothing_wanted = wanted.is_empty();
        self.canvas_cards.wanted = wanted;
        if nothing_wanted {
            self.canvas_cards.moved = None;
            return;
        }
        if self.canvas_cards.moved.is_none() {
            let follow = cx.follow::<Changes<files::Files>>((), |chat, change, cx| match change {
                Ok(_) => {
                    chat.canvas_cards.stale = true;
                    chat.read_canvas_cards(cx);
                }
                Err(refusal) => cx.log_refused(words::FILES_MOVED, &refusal),
            });
            self.canvas_cards.moved = Some(follow);
        }
        self.read_canvas_cards(cx);
    }

    fn read_canvas_cards(&mut self, cx: &mut Context<Self>) {
        if self.canvas_cards.asking {
            return;
        }
        let stale = std::mem::take(&mut self.canvas_cards.stale);
        let cards = &self.canvas_cards;
        let asked: Vec<(String, Option<BlobId>)> = (cards.wanted.iter())
            .filter_map(|path| match cards.read.get(path) {
                None => Some((path.clone(), None)),
                Some(Read::Shown { index, .. }) if stale => Some((path.clone(), *index)),
                Some(Read::Failed) if stale => Some((path.clone(), None)),
                Some(_) => None,
            })
            .collect();
        if asked.is_empty() {
            return;
        }
        for (path, _) in &asked {
            (self.canvas_cards.read)
                .entry(path.clone())
                .or_insert(Read::Asking);
        }
        self.canvas_cards.asking = true;
        let host = cx.host();
        cx.land(
            async move { Ok(read_cards(host, asked).await) },
            |chat, answered, cx| {
                let cards = &mut chat.canvas_cards;
                cards.asking = false;
                let mut cards_moved = false;
                for (path, read) in answered.unwrap_or_default() {
                    let Some(read) = read.filter(|_| cards.wanted.contains(&path)) else {
                        continue;
                    };
                    if cards.read.get(&path) != Some(&read) {
                        cards.read.insert(path, read);
                        cards_moved = true;
                    }
                }
                chat.read_canvas_cards(cx);
                if cards_moved {
                    cx.notify();
                }
            },
        )
        .detach();
    }
}

async fn read_cards(
    host: Host,
    asked: Vec<(String, Option<BlobId>)>,
) -> Vec<(String, Option<Read>)> {
    let mut read = Vec::new();
    for (path, known) in asked {
        let card = read_card(&host, &path, known).await;
        read.push((path, card.unwrap_or(Some(Read::Failed))));
    }
    read
}

async fn read_card(host: &Host, path: &str, known: Option<BlobId>) -> Result<Option<Read>, Error> {
    let Some(room) = canvas_files::room_at(path) else {
        return Ok(Some(Read::Failed));
    };
    let at = canvas_files::index_of(&room);
    let (snapshot, index) = stat(host, &at).await?;
    let Some((object, size)) = index else {
        return Ok(Some(Read::Shown {
            index: None,
            frame: None,
        }));
    };
    if known == Some(object) {
        return Ok(None);
    }
    let read = files::ask::Read {
        path: at,
        at: snapshot,
        offset: 0,
        len: size,
    };
    let bytes = host.query(read).await?.bytes;
    let previews: Previews = serde_json::from_slice(&bytes).unwrap_or_default();
    let Some(first) = previews.frames.into_iter().next() else {
        return Ok(Some(Read::Shown {
            index: Some(object),
            frame: None,
        }));
    };
    let picture = match &first.picture {
        Some(at) => match stat(host, at).await?.1 {
            Some((file, _)) => {
                let object: files::FileObj = abi::decode(&crate::attach::blob(host, &file).await?)
                    .map_err(|refusal| view::host::malformed(refusal.sentence))?;
                crate::attach::picture(host, &object.chunks).await?
            }
            None => None,
        },
        None => None,
    };
    Ok(Some(Read::Shown {
        index: Some(object),
        frame: Some((first.name, picture)),
    }))
}

async fn stat(host: &Host, path: &str) -> Result<(Option<BlobId>, Option<(BlobId, u64)>), Error> {
    let stat = files::ask::Stat {
        path: path.to_owned(),
        at: None,
    };
    let (snapshot, entry) = host.query(stat).await?;
    let file = entry.and_then(|entry| match entry.node {
        Node::File { file, size, .. } => Some((file, size)),
        _ => None,
    });
    Ok((snapshot, file))
}

pub(crate) fn card(
    chat: &Chat,
    key: &str,
    url: &str,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> AnyElement {
    let path = crate::markup::canvas_path(url).unwrap_or_default();
    let name = path.rsplit('/').next().unwrap_or_default().to_owned();
    let read = chat.canvas_cards.read.get(&path);
    let (said, picture) = match read {
        Some(Read::Shown {
            frame: Some((frame, picture)),
            ..
        }) => (format!("{name} · {frame}"), picture.as_ref()),
        _ => (name.clone(), None),
    };
    let body = match picture {
        Some(picture) => {
            let room = (f32::from(FILE_W), f32::from(PICTURE_H));
            crate::ui::attachment::drawn(picture, room, name.clone(), *theme).into_any_element()
        }
        None => {
            let unread = matches!(read, None | Some(Read::Asking));
            let note = if unread { READING } else { UNSEEN };
            div().text_color(theme.muted).child(note).into_any_element()
        }
    };
    let opened = url.to_owned();
    let opens = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_link(opened.clone(), cx));
    div()
        .id(key.to_owned())
        .role(view::Role::Link)
        .aria_label(format!("Open the canvas {name}"))
        .focusable()
        .consumes_keys(["enter", "space"])
        .cursor_pointer()
        .w_full()
        .flex()
        .flex_col()
        .gap_1()
        .border_l_2()
        .border_color(theme.border_strong)
        .pl_2()
        .child(div().font_weight(FontWeight::MEDIUM).child(said))
        .child(body)
        .on_click(opens)
        .consumes_click()
        .into_any_element()
}
