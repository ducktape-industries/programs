//! Searching a sealed folder (J-997 L2.4): a field on an open sealed folder, asked at each submit of
//! the company's node for a company folder and of this device's own index for a shared one, and
//! what either found as rows that open each entry.
use files::{Layout, SealedState};
use files_sealed::asking::{self, Asking, Found as Page, HITS, QUERY};
use files_search::{Answer, FilesSearch, Search};
use futures::StreamExt as _;
use view::design::Ladder;
use view::methods::{ChainHeads, ChainTx, Changes, Outcome, Submit, Submitted, TxAsk, TxRef};
use view::prelude::Role as Aria;
use view::prelude::*;
use view::{Div, Stateful};

use crate::sealed::index::{self, Hit};
use crate::sealing::{Device, Stands};
use crate::state::{Route, name_of};
use crate::{Cx, Files, words};

#[derive(Default)]
pub(crate) struct Searching {
    pub(crate) field: TextField,
    pub(crate) found: Option<Found>,
}

pub(crate) struct Found {
    pub(crate) folder: String,
    pub(crate) asked: String,
    pub(crate) hits: Option<Result<Searched, String>>,
}

pub(crate) struct Searched {
    hits: Vec<Hit>,
    on_node: bool,
}

fn refused(sentence: impl Into<String>) -> Error {
    Error::new("wrong_state", sentence)
}

async fn node_of(host: &Host, sealed: &SealedState) -> Result<Option<(Vec<u8>, [u8; 32])>, Error> {
    for leaf in sealed.group.leaves.iter().flatten() {
        let asked = identity::ask::Device {
            key: leaf.device.clone(),
        };
        let Some(record) = host.query(asked).await? else {
            continue;
        };
        let entry = (record.entries.iter()).find(|entry| entry.program == files::PROGRAM);
        let live = entry.filter(|entry| entry.mls_signature_key == leaf.mls_signature_key);
        match (record.kind, live) {
            (identity::DeviceKind::Node, Some(entry)) => {
                return Ok(Some((leaf.device.clone(), entry.agreement_key)));
            }
            _ => continue,
        }
    }
    Ok(None)
}

#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    Wait,
    Pending,
    Answered(Answer),
    Lapsed,
    Expired,
    Unsent,
}

pub(crate) fn step(read: Option<Option<Search>>, past: bool, seen: bool, expired: bool) -> Step {
    match read {
        None if past => Step::Unsent,
        None => Step::Wait,
        Some(Some(Search::Answered { answer, .. })) => Step::Answered(answer),
        Some(Some(Search::Pending(_))) => Step::Pending,
        Some(None) if seen => Step::Lapsed,
        Some(None) if expired => Step::Expired,
        Some(None) => Step::Wait,
    }
}

async fn landed(
    host: &Host,
    frame: [u8; 32],
    wait: Option<u64>,
) -> Result<Option<(u64, u64)>, Error> {
    let asked = TxAsk {
        tx: TxRef::Hash(frame),
        most: 0,
    };
    let Some(located) = host.ask::<ChainTx>(asked).await? else {
        return Ok(None);
    };
    let expires = files_search::expires(located.height, wait)
        .map_err(|_| refused("files-search's wait runs past the chain's last height"))?;
    match located.tx.receipt.map(|receipt| receipt.outcome) {
        Some(Outcome::Applied { output }) => borsh::from_slice(&output)
            .map(|id| Some((id, expires)))
            .map_err(|_| refused("files-search answered a search with no id")),
        Some(Outcome::Rejected(refusal)) => Err(refusal),
        None => Ok(None),
    }
}

async fn asked_node(
    host: &Host,
    held: &crate::sealed::Held,
    folder: &str,
    (node, agreement): (Vec<u8>, [u8; 32]),
    text: String,
) -> Result<Vec<Hit>, Error> {
    let me = held.account;
    let mut hits = Vec::new();
    let mut after = None;
    let wait = None;
    loop {
        let asking = Asking {
            text: text.clone(),
            after,
            limit: files_sealed::PAGE,
        };
        let op = files_search::Op::Search {
            folder: folder.to_owned(),
            node: node.clone(),
            to: held.agreement.public,
            query: asking::sealed(&agreement, QUERY, folder, me, &asking)?,
            wait,
        };
        let moved = host.subscribe::<Changes<FilesSearch>>(());
        let heads = host.subscribe::<ChainHeads>(());
        let moved = moved.map(|heard| heard.map(|_| None));
        let heads = heads.map(|heard| heard.map(|head| Some(head.height)));
        let mut heard = futures::stream::select(moved, heads);
        let (frame, until) = match host.ask::<Submit<FilesSearch>>(op).await? {
            Submitted::Applied { frame, until, .. } | Submitted::InDoubt { frame, until } => {
                (frame, until)
            }
            Submitted::Refused { refusal, .. } => return Err(refusal),
        };
        let (mut landing, mut past, mut seen, mut head) = (None, false, false, 0);
        let page: Page = loop {
            if landing.is_none() {
                landing = landed(host, frame, wait).await?;
            }
            let read = match landing {
                Some((id, _)) => Some(host.query(files_search::ask::Search { id }).await?),
                None => None,
            };
            let expired = landing.is_some_and(|(_, expires)| head > expires);
            match step(read, past, seen, expired) {
                Step::Answered(Answer::Hits(sealed)) => {
                    break asking::opened(&held.agreement.secret, HITS, folder, me, &sealed)?;
                }
                Step::Answered(Answer::Failed(why)) => return Err(refused(why)),
                Step::Pending => seen = true,
                Step::Lapsed => return Err(refused(words::NODE_SILENT)),
                Step::Expired => return Err(refused(words::ANSWER_EXPIRED)),
                Step::Unsent => return Err(refused(words::SEARCH_UNSENT)),
                Step::Wait => {}
            }
            match heard.next().await {
                Some(Ok(Some(height))) => {
                    head = head.max(height);
                    past |= height > until;
                }
                Some(Ok(None)) => {}
                Some(Err(why)) => return Err(why),
                None => return Err(refused(words::NODE_UNHEARD)),
            }
        };
        hits.extend(page.hits);
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(hits),
        }
    }
}

async fn search(
    host: Host,
    device: Option<Device>,
    folder: String,
    asked: String,
) -> Result<Searched, Error> {
    let device = device.ok_or_else(|| Error::new("wrong_state", words::SEALED_SET_UP))?;
    let sealed = crate::sealed::state(&host, &folder)
        .await?
        .ok_or_else(|| Error::new("wrong_state", words::SEALED_GONE))?;
    let held = crate::sealed::ready(&host, &device.slot, device.me).await?;
    if sealed.sealed.layout == Layout::Company {
        let node = node_of(&host, &sealed).await?;
        let node = node.ok_or_else(|| refused(words::NO_NODE))?;
        let hits = asked_node(&host, &held, &sealed.folder, node, asked).await?;
        return Ok(Searched {
            hits,
            on_node: true,
        });
    }
    let writing = crate::sealing::opened(&host, &held, &device, &sealed)
        .await?
        .map_err(|_| Error::new("wrong_state", words::SEALED_WAITING))?;
    let mut index = index::load(&host, &held, &sealed.folder).await?;
    if index.bring_up(&host, &*writing).await? {
        index::keep(&host, &held, &sealed.folder, &index).await?;
    }
    Ok(Searched {
        hits: index.find(&asked),
        on_node: false,
    })
}

impl Files {
    pub(crate) fn search_sealed(&mut self, folder: String, cx: &mut Context<Self>) {
        let asked = self.searching.field.text();
        if asked.trim().is_empty() {
            self.searching.found = None;
            cx.notify();
            return;
        }
        self.searching.found = Some(Found {
            folder: folder.clone(),
            asked: asked.clone(),
            hits: None,
        });
        let work = search(cx.host(), self.device(), folder.clone(), asked.clone());
        cx.land(work, move |view, answer, cx| {
            view.searched((folder, asked), answer, cx)
        })
        .detach();
        cx.notify();
    }

    fn searched(
        &mut self,
        (folder, asked): (String, String),
        answer: Result<Searched, Error>,
        cx: &mut Context<Self>,
    ) {
        let found = (self.searching.found.as_mut())
            .filter(|found| found.folder == folder && found.asked == asked);
        let Some(found) = found else {
            return;
        };
        found.hits = Some(answer.map_err(|refusal| design::sentence(&refusal)));
        cx.notify();
    }
}

pub(crate) fn field(
    view: &Files,
    path: &str,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Div> {
    let seal = view.folder_at(path)?.sealed.as_ref()?;
    if seal.stands != Stands::Open {
        return None;
    }
    let folder = seal.folder.clone();
    let submit =
        cx.listener(move |view: &mut Files, _: &(), _, cx| view.search_sealed(folder.clone(), cx));
    let input = Input::new(
        "files/sealed/search",
        &view.searching.field,
        words::SEARCH_SEALED,
    )
    .w_full()
    .on_submit(submit);
    let found = (view.searching.found.as_ref())
        .filter(|found| found.folder == seal.folder)
        .map(|found| found_rows(found, cx, ladder, theme));
    Some(
        div()
            .px_5()
            .pt_2()
            .flex()
            .flex_col()
            .gap_1()
            .child(design::field(input, ladder, theme))
            .child(design::quiet(words::search_caption(seal.company), theme))
            .children(found),
    )
}

fn said(id: &'static str, sentence: String, theme: &Theme) -> AnyElement {
    design::quiet(sentence, theme)
        .id(id)
        .role(Aria::Status)
        .aria_live(view::accesskit::Live::Polite)
        .into_any_element()
}

fn found_rows(found: &Found, cx: Cx, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let searched = match &found.hits {
        None => return said("files/found/state", words::SEARCHING.to_owned(), theme),
        Some(Err(refusal)) => return said("files/found/state", refusal.clone(), theme),
        Some(Ok(searched)) if searched.hits.is_empty() => {
            return said(
                "files/found/state",
                words::nothing_matches(&found.asked),
                theme,
            );
        }
        Some(Ok(searched)) => searched,
    };
    let hits = &searched.hits;
    let rows = (hits.iter().enumerate()).map(|(n, hit)| hit_row(found, n, hit, cx, ladder, theme));
    let count = words::found_on(hits.len(), searched.on_node);
    div()
        .flex()
        .flex_col()
        .child(said("files/found/state", count, theme))
        .children(rows)
        .into_any_element()
}

fn hit_row(
    found: &Found,
    n: usize,
    hit: &Hit,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let path = format!("{}/{}", found.folder, hit.names.join("/"));
    let route = match hit.dir {
        true => Route::Folder(path),
        false => Route::File(path),
    };
    let open =
        cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.open(route.clone(), cx));
    let name = hit.names.last().cloned().unwrap_or_default();
    let parents = hit.names[..hit.names.len().saturating_sub(1)]
        .iter()
        .map(String::as_str);
    let place = std::iter::once(name_of(&found.folder))
        .chain(parents)
        .collect::<Vec<_>>()
        .join(" / ");
    let caption = match &hit.said {
        Some(said) => format!("{place} · {said}"),
        None => place,
    };
    let glyph = match (hit.dir, hit.text) {
        (true, _) => "folder",
        (false, true) => "file-text",
        (false, false) => "file",
    };
    let words = design::row_words(design::row_title(name.clone(), ladder, theme))
        .child(design::row_caption(caption, ladder, theme));
    design::row(
        ElementId::Name(format!("files/found/{n}").into()),
        ladder,
        theme,
    )
    .cursor_pointer()
    .role(Aria::Button)
    .focusable()
    .aria_label(name)
    .child(design::lead(
        design::icon(glyph, ladder.icon_row).text_color(theme.muted),
    ))
    .child(words)
    .on_click(open)
}
