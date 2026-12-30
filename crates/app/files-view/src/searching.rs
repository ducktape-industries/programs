//! Searching a sealed folder: a field on an open sealed folder, asked at each submit of the
//! company's node over the lane `files/search` for a company folder and of this device's own index
//! for a shared one, and what either found as rows that open each entry. A part of its own, held
//! while this device sits for a reader.
use files_contract::{Layout, SealedState};
use files_sealed::asking::{
    self, Answer, Asking, Found as Page, HITS, LANE, PURPOSE, QUERY, Request,
};
use view::design::{Further, Ladder};
use view::methods::{CallLane, KeySign, LaneCall, Signing};
use view::prelude::Role as Aria;
use view::prelude::*;
use view::{Div, Stateful};

use crate::sealed::index::Hit;
use crate::sealed::{Protection, Ready};
use crate::sealing::{Device, Stands};
use crate::state::{Route, name_of};
use crate::{Cx, Files, words};

const FIELD: &str = "files/sealed/search";

pub(crate) struct Searching {
    device: Device,
    field: TextField,
    found: Option<Found>,
}

struct Found {
    folder: String,
    asked: String,
    hits: Option<Result<Searched, Error>>,
    out: Option<Task<()>>,
}

/// The hits found so far, and where the company's node goes on from.
struct Searched {
    hits: Vec<Hit>,
    on_node: bool,
    next: Option<Vec<String>>,
    refused: Option<Error>,
}

fn refused(sentence: impl Into<String>) -> Error {
    Error::new("wrong_state", sentence)
}

async fn node_of(host: &Host, sealed: &SealedState) -> Result<Option<(Vec<u8>, [u8; 32])>, Error> {
    for leaf in sealed.group.leaves.iter().flatten() {
        let asked = identity_contract::ask::DeviceEntry {
            key: leaf.device.clone(),
            program: files_contract::PROGRAM.into(),
        };
        let Some(record) = host.query(asked).await? else {
            continue;
        };
        let entry = record.entries.first();
        let live = entry.filter(|entry| entry.mls_signature_key == leaf.mls_signature_key);
        match (record.kind, live) {
            (identity_contract::DeviceKind::Node, Some(entry)) => {
                return Ok(Some((leaf.device.clone(), entry.agreement_key)));
            }
            _ => continue,
        }
    }
    Ok(None)
}

fn unreached(why: Error) -> Error {
    refused(format!(
        "{}: {}",
        say!(your_companys_node_could_not),
        design::sentence(&why)
    ))
}

pub(crate) fn answered(answer: &[u8]) -> Result<asking::Sealed, Error> {
    match borsh::from_slice::<Answer>(answer) {
        Ok(Answer::Hits(sealed)) => Ok(sealed),
        Ok(Answer::Failed(why)) => Err(refused(why)),
        Err(_) => Err(refused(say!(your_companys_node_answered_something))),
    }
}

async fn asked_node(
    host: &Host,
    held: &crate::sealed::Held,
    device: &Device,
    folder: &str,
    (node, agreement): (Vec<u8>, [u8; 32]),
    (text, after): (String, Option<Vec<String>>),
) -> Result<Page, Error> {
    let me = held.account;
    let to = held.kept.agreement.public;
    let asking = Asking {
        text,
        after,
        limit: files_sealed::PAGE,
    };
    let query = asking::sealed(&agreement, QUERY, folder, me, &asking)?;
    let signing = Signing {
        purpose: PURPOSE.into(),
        message: asking::signed(&node, folder, &to, &query)?,
    };
    let signature = host.ask::<KeySign>(signing).await?;
    let asked = Request {
        folder: folder.to_owned(),
        to,
        query,
        key: device.signer.clone(),
        signature,
    };
    let call = LaneCall {
        node: node.clone(),
        lane: LANE.into(),
        meta: Vec::new(),
        body: borsh::to_vec(&asked)
            .map_err(|_| refused(say!(your_companys_node_answered_something)))?,
    };
    let answer = host.ask::<CallLane>(call).await.map_err(unreached)?;
    let sealed = answered(&answer)?;
    asking::opened(&held.kept.agreement.secret, HITS, folder, me, &sealed)
}

async fn search(
    host: Host,
    device: Device,
    folder: String,
    (asked, after): (String, Option<Vec<String>>),
) -> Result<Searched, Error> {
    let sealed = Protection::of(&host, device.me, &folder)
        .await?
        .ok_or_else(|| Error::new("wrong_state", say!(this_folder_is_in_no)))?;
    let ready = sealed.prepare(&host, Some(&device)).await?;
    if let Ready::Group(state, _, held) = &ready
        && state.sealed.layout == Layout::Company
    {
        let node = node_of(&host, state).await?;
        let node = node.ok_or_else(|| refused(say!(no_company_node_reads_this)))?;
        let page = asked_node(&host, held, &device, &folder, node, (asked, after)).await?;
        return Ok(Searched {
            hits: page.hits,
            on_node: true,
            next: page.next,
            refused: None,
        });
    }
    let hits = ready.search(&host, &asked).await?;
    Ok(Searched {
        hits: hits.map_err(|_| refused(say!(waiting_for_reader_to_add)))?,
        on_node: false,
        next: None,
        refused: None,
    })
}

impl Searching {
    pub(crate) fn on(device: Device) -> Self {
        Self {
            device,
            field: TextField::default(),
            found: None,
        }
    }

    fn ask(&mut self, folder: String, cx: &mut Context<Self>) {
        let asked = self.field.text();
        if asked.trim().is_empty() {
            self.found = None;
            cx.notify();
            return;
        }
        self.found = Some(Found {
            folder,
            asked,
            hits: None,
            out: None,
        });
        self.look_for(None, cx);
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.field.reset("");
        self.found = None;
        cx.notify();
    }

    fn more(&mut self, cx: &mut Context<Self>) {
        let Some(found) = &self.found else {
            return;
        };
        let Some(Ok(searched)) = &found.hits else {
            return;
        };
        let after = searched.next.clone();
        let goes_on = found.out.is_none() && after.is_some();
        if goes_on {
            self.look_for(after, cx);
        }
    }

    fn look_for(&mut self, after: Option<Vec<String>>, cx: &mut Context<Self>) {
        let Some(found) = &mut self.found else {
            return;
        };
        let from = (found.asked.clone(), after);
        let work = search(cx.host(), self.device.clone(), found.folder.clone(), from);
        found.out = Some(cx.land(work, Self::searched));
        cx.notify();
    }

    fn searched(&mut self, answer: Result<Searched, Error>, cx: &mut Context<Self>) {
        let Some(found) = &mut self.found else {
            return;
        };
        found.out = None;
        found.hits = Some(match (found.hits.take(), answer) {
            (Some(Ok(mut before)), Ok(more)) => {
                before.hits.extend(more.hits);
                before.next = more.next;
                before.refused = None;
                Ok(before)
            }
            (Some(Ok(before)), Err(refusal)) => Ok(Searched {
                refused: Some(refusal),
                ..before
            }),
            (_, answer) => answer,
        });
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
    let shown = view.searching.as_ref()?;
    let (pressed, folder) = (shown.clone(), seal.folder.clone());
    let submit = cx.listener(move |_: &mut Files, _: &(), _, cx| {
        pressed.update(cx, |searching, cx| searching.ask(folder.clone(), cx));
    });
    let searching = shown.get();
    let input = Input::new(FIELD, &searching.field, say!(search_this_folder))
        .w_full()
        .placeholder(say!(search_this_folder))
        .on_submit(submit);
    let found = searching.found.as_ref();
    let found = found.filter(|found| found.folder == seal.folder);
    let clear = found.map(|_| {
        let pressed = shown.clone();
        let press = cx.listener(move |_: &mut Files, _: &ClickEvent, window, cx| {
            pressed.update(cx, Searching::clear);
            if !cx.touch() {
                window.focus(FIELD);
            }
        });
        let glyph = design::icon("x", ladder.icon);
        design::icon_button(
            "files/sealed/search/clear",
            glyph,
            say!(clear_search),
            ladder,
            theme,
            press,
        )
    });
    let field = div()
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(design::field(input, ladder, theme)),
        )
        .children(clear);
    let found = found.map(|found| found_rows(view, (shown, found), cx, ladder, theme));
    Some(
        div()
            .px(design::space::BLOCK)
            .pt(design::space::SM)
            .flex()
            .flex_col()
            .gap(design::space::XXS)
            .child(field)
            .child(design::quiet(words::search_caption(seal.company), theme))
            .children(found),
    )
}

fn said(id: &'static str, sentence: String, theme: &Theme) -> AnyElement {
    design::quiet(sentence, theme).id(id).into_any_element()
}

pub(crate) fn found_said(view: &Files) -> Option<String> {
    let searching = view.searching.as_ref()?.get();
    let found = searching.found.as_ref()?;
    match found.hits.as_ref()? {
        Err(refusal) => Some(design::sentence(refusal)),
        Ok(searched) => Some(match &searched.refused {
            Some(refusal) => design::sentence(refusal),
            None => counted(found, searched),
        }),
    }
}

fn counted(found: &Found, searched: &Searched) -> String {
    match (searched.hits.len(), searched.on_node) {
        (0, _) => words::nothing_matches(&found.asked),
        (hits, true) => words::found_on(hits, searched.next.is_some()),
        (hits, false) => words::found(hits),
    }
}

fn found_rows(
    view: &Files,
    (searching, found): (&Entity<Searching>, &Found),
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let searched = match &found.hits {
        None => {
            let found = design::coming("files/found/state", say!(searching), ladder, theme);
            let found = found.rows(design::Lead::Nothing, design::placeholder::ROWS);
            return found.build().into_any_element();
        }
        Some(Err(refusal)) => return said("files/found/state", design::sentence(refusal), theme),
        Some(Ok(searched)) if searched.hits.is_empty() => {
            return said("files/found/state", counted(found, searched), theme);
        }
        Some(Ok(searched)) => searched,
    };
    let hits = &searched.hits;
    let rows = (hits.iter().enumerate()).map(|(n, hit)| {
        let path = format!("{}/{}", found.folder, hit.names.join("/"));
        let row = hit_row(&found.folder, (n, &path), hit, cx, ladder, theme);
        crate::ui::carries(row, &path, view)
    });
    let rows: Vec<_> = rows.collect();
    let count = counted(found, searched);
    let goes_on = searched.next.is_some();
    let further = Further::of(goes_on, found.out.is_some(), searched.refused.as_ref());
    let pressed = searching.clone();
    let press = cx.listener(move |_: &mut Files, _: &ClickEvent, _, cx| {
        pressed.update(cx, Searching::more);
    });
    let more = design::show_more(
        further,
        ("files-found-more", say!(files_in_text)),
        ladder,
        theme,
        press,
    );
    div()
        .flex()
        .flex_col()
        .child(said("files/found/state", count, theme))
        .children(rows)
        .children(more)
        .into_any_element()
}

fn hit_row(
    folder: &str,
    (n, path): (usize, &str),
    hit: &Hit,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let route = match hit.dir {
        true => Route::Folder(path.to_owned()),
        false => Route::File(path.to_owned()),
    };
    let open =
        cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.open(route.clone(), cx));
    let name = hit.names.last().cloned().unwrap_or_default();
    let parents = hit.names[..hit.names.len().saturating_sub(1)]
        .iter()
        .map(String::as_str);
    let place = std::iter::once(name_of(folder))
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
    let said = design::heard([name.clone(), caption.clone()]);
    let words = design::row_words(design::row_title(name, ladder, theme))
        .child(design::row_caption(caption, ladder, theme));
    design::row(
        ElementId::Name(format!("files/found/{n}").into()),
        ladder,
        theme,
    )
    .role(Aria::Button)
    .focusable()
    .aria_label(said)
    .child(design::lead(
        design::icon(glyph, ladder.icon_row).text_color(theme.muted),
    ))
    .child(words)
    .on_click(open)
}
