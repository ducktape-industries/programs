//! Finding by name: the field over the pages asks `FindByName` at each letter, and what it answers
//! is a page of its own over the one it was typed on, which clearing the field leaves. Whose text the
//! field holds is that page's (`settle_field`); what both designs draw of it is `found.rs`.
use files_contract::{EntryRow, PageRequest};
use serde::{Deserialize, Serialize};
use view::Paged;
use view::design::{Pages, Stand};
use view::prelude::*;

use crate::queries::sealed_among;
use crate::state::{ROOT, Route, Seen};
use crate::{Files, words};

pub(crate) const FIELD: &str = "files-find";
pub(crate) const FOUND: &str = "files-found";
const FOUND_PAGE: u64 = 50;

/// What is looked for, the page it was typed on, and whether it is looked for beyond that page's folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub typed_on: Box<Route>,
    pub everywhere: bool,
    pub text: String,
}

impl Asked {
    pub(crate) fn folder(&self) -> &str {
        self.typed_on.lists().unwrap_or(ROOT)
    }

    pub(crate) fn under(&self) -> &str {
        match self.everywhere {
            true => ROOT,
            false => self.folder(),
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct Hit {
    pub(crate) entry: EntryRow,
    pub(crate) seen: Seen,
}

pub(crate) type Hits = Paged<Hit, Files>;

#[derive(Default)]
pub(crate) struct Finding {
    pub(crate) field: TextField,
    pub(crate) stand: Stand,
    asked: Option<Asked>,
    hits: Option<Hits>,
}

impl Finding {
    pub(crate) fn hits(&self) -> Option<&Hits> {
        self.hits.as_ref()
    }

    pub(crate) fn hit(&self, path: &str) -> Option<&EntryRow> {
        let hits = self.hits.as_ref()?.rows().iter();
        hits.map(|hit| &hit.entry).find(|entry| entry.path == path)
    }

    pub(crate) fn stands_on(&mut self, path: &str) {
        let hits = self.hits.as_ref().map_or(&[][..], Paged::rows);
        let at = hits.iter().position(|hit| hit.entry.path == path);
        let at = at.unwrap_or_default();
        self.stand = self.stand.goes_to(path.to_owned(), at);
    }

    pub(crate) fn rest(&mut self) {
        if let Some(hits) = &mut self.hits {
            hits.rest();
        }
    }

    pub(crate) fn forget(&mut self) {
        (self.asked, self.hits) = (None, None);
    }
}

pub(crate) fn asked_in(pages: &Pages<Route>) -> Option<&Asked> {
    let beneath = (pages.depth().checked_sub(1)).and_then(|at| pages.iter().nth(at));
    match (pages.top(), beneath) {
        (Route::Found(asked), _) | (Route::File(_), Some(Route::Found(asked))) => Some(asked),
        _ => None,
    }
}

async fn found(
    host: Host,
    asked: Asked,
    mut after: Option<Vec<u8>>,
) -> Result<(Vec<Hit>, Option<Vec<u8>>), Error> {
    loop {
        let query = files_contract::ask::FindByName {
            text: asked.text.clone(),
            under: asked.under().to_owned(),
            page: PageRequest::resume(after, FOUND_PAGE),
        };
        let page = host.query(query).await?;
        let is_shown = !page.items.is_empty() | page.next.is_none();
        if is_shown {
            let sealed = sealed_among(&host, &page.items).await?;
            let hits = page.items.into_iter().map(|entry| {
                let seen = match sealed.contains(&entry.path) {
                    true => Seen::Sealed,
                    false => Seen::InTheOpen,
                };
                Hit { entry, seen }
            });
            return Ok((hits.collect(), page.next));
        }
        after = page.next;
    }
}

impl Files {
    pub(crate) fn finds_from(&self) -> Option<String> {
        if let Some(asked) = asked_in(self.on_screen()) {
            return Some(asked.folder().to_owned());
        }
        let folder = match self.page() {
            Route::Linked(_) => return None,
            page => page.lists(),
        };
        let Some(folder) = folder else {
            return Some(ROOT.to_owned());
        };
        let is_open = (self.folder_at(folder)).is_some_and(|folder| folder.sealed.is_none());
        is_open.then(|| folder.to_owned())
    }

    pub(crate) fn find_changed(&mut self, cx: &mut Context<Self>) {
        let text = self.finding.field.text().trim().to_owned();
        let stood = asked_in(&self.pages)
            .or(asked_in(self.on_screen()))
            .cloned();
        let asked = match (text.is_empty(), stood) {
            (true, _) => None,
            (false, Some(stood)) => Some(Asked { text, ..stood }),
            (false, None) => self.finds_from().map(|_| Asked {
                typed_on: Box::new(self.page().clone()),
                everywhere: false,
                text,
            }),
        };
        self.finds(asked, cx);
    }

    pub(crate) fn find_everywhere(&mut self, everywhere: bool, cx: &mut Context<Self>) {
        let asked = asked_in(&self.pages).cloned();
        let asked = asked.map(|asked| Asked {
            everywhere,
            ..asked
        });
        self.finds(asked, cx);
    }

    pub(crate) fn clear_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding.field.reset("");
        self.finds(None, cx);
        if !cx.touch() {
            window.focus(FIELD);
        }
    }

    fn finds(&mut self, asked: Option<Asked>, cx: &mut Context<Self>) {
        let is_shown_so = asked_in(&self.pages) == asked.as_ref();
        if is_shown_so {
            return;
        }
        let mut pages = match asked_in(&self.pages) {
            Some(_) => self.pages.clone(),
            None => self.on_screen().clone(),
        };
        let stood = asked_in(&pages).is_some();
        let has_a_file_over_it = stood & matches!(pages.top(), Route::File(_));
        if has_a_file_over_it {
            pages.pop();
        }
        let goes_back = asked.is_none();
        match (asked, stood) {
            (Some(asked), true) => pages.replace(Route::Found(asked)),
            (Some(asked), false) => pages.push(Route::Found(asked)),
            (None, true) => {
                pages.pop();
            }
            (None, false) => return,
        }
        let is_another_letter = !goes_back & asked_in(self.on_screen()).is_some();
        if is_another_letter {
            self.visits.replaces();
        }
        self.goes_to(pages, goes_back, cx);
    }

    pub(crate) fn settle_field(&mut self) {
        let asked = asked_in(&self.pages).map_or("", |asked| asked.text.as_str());
        let is_of_the_page = self.finding.field.text().trim() == asked;
        if !is_of_the_page {
            self.finding.field.reset(asked);
        }
    }

    pub(crate) fn has_found(&self) -> bool {
        (self.finding.hits()).is_some_and(|hits| !hits.is_loading())
    }

    pub(crate) fn read_found(&mut self, asked: Asked, all: bool, cx: &mut Context<Self>) {
        let is_held = self.finding.asked.as_ref() == Some(&asked);
        if let (true, Some(hits)) = (is_held, &mut self.finding.hits) {
            let is_file_opened = matches!(self.pages.top(), Route::File(_));
            let stands = is_file_opened & !all;
            if !stands {
                hits.reread(cx);
            }
            return;
        }
        let shows_hits = asked_in(self.on_screen()).is_some();
        let last = self.finding.hits.take().filter(|_| shows_hits);
        self.finding.asked = Some(asked.clone());
        let read =
            move |reading: &view::Reading, after| found(reading.host(), asked.clone(), after);
        let hits = Paged::new(read, |view: &mut Files| view.finding.hits.as_mut(), cx);
        self.finding.hits = Some(hits.after(last).on_moved(Self::was_answered));
    }

    pub(crate) fn draws_hits(&self) -> bool {
        (self.finding.hits()).is_some_and(|hits| !hits.rows().is_empty())
    }

    fn was_answered(&mut self, cx: &mut Context<Self>) {
        let is_gone_to = matches!(self.pages.top(), Route::Found(_));
        if is_gone_to {
            self.arrives(cx);
        }
    }

    pub(crate) fn more_found(&mut self, cx: &mut Context<Self>) {
        if let Some(hits) = &mut self.finding.hits {
            hits.more(cx);
        }
    }

    pub(crate) fn list_walked(&self) -> &'static str {
        match asked_in(self.on_screen()) {
            Some(_) => FOUND,
            None => crate::keys::ENTRIES,
        }
    }

    pub(crate) fn found_said(&self) -> Option<String> {
        let asked = asked_in(self.on_screen())?;
        let hits = self.finding.hits().filter(|hits| !hits.stands_in())?;
        if let Some(refusal) = hits.failed() {
            return Some(design::sentence(refusal));
        }
        if hits.is_loading() {
            return None;
        }
        Some(match hits.rows().len() {
            0 => words::nothing_named(&asked.text),
            count => words::found_by_name(count, hits.goes_on()),
        })
    }
}
