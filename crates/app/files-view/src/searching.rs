//! Searching a sealed folder (J-997 L2.4 B): a field on an open sealed folder, its index on this
//! device brought up and asked at each submit, and what it found as rows that open each entry.
use view::design::Ladder;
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
    pub(crate) hits: Option<Result<Vec<Hit>, String>>,
}

async fn search(
    host: Host,
    device: Option<Device>,
    folder: String,
    asked: String,
) -> Result<Vec<Hit>, Error> {
    let device = device.ok_or_else(|| Error::new("wrong_state", words::SEALED_SET_UP))?;
    let sealed = crate::sealed::state(&host, &folder)
        .await?
        .ok_or_else(|| Error::new("wrong_state", words::SEALED_GONE))?;
    let held = crate::sealed::ready(&host, &device.slot, device.me).await?;
    let writing = crate::sealing::opened(&host, &held, &device, &sealed)
        .await?
        .map_err(|_| Error::new("wrong_state", words::SEALED_WAITING))?;
    let mut index = index::load(&host, &held, &sealed.folder).await?;
    if index.bring_up(&host, &writing).await? {
        index::keep(&host, &held, &sealed.folder, &index)?;
    }
    Ok(index.find(&asked))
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
        answer: Result<Vec<Hit>, Error>,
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
            .child(design::quiet(words::SEARCH_SEALED_CAPTION, theme))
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
    let hits = match &found.hits {
        None => return said("files/found/state", words::SEARCHING.to_owned(), theme),
        Some(Err(refusal)) => return said("files/found/state", refusal.clone(), theme),
        Some(Ok(hits)) if hits.is_empty() => {
            return said(
                "files/found/state",
                words::nothing_matches(&found.asked),
                theme,
            );
        }
        Some(Ok(hits)) => hits,
    };
    let rows = (hits.iter().enumerate()).map(|(n, hit)| hit_row(found, n, hit, cx, ladder, theme));
    div()
        .flex()
        .flex_col()
        .child(said("files/found/state", words::found(hits.len()), theme))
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
