//! The search over the list: what is typed is asked of the task program, which finds a task by its
//! number and by the words of its title and NOW, and the list gives its place to what it finds.
use std::rc::Rc;

use view::prelude::*;
use view::wire::TextChange;
use view::{Paged, TextField};

use crate::Row;
use crate::list::{List, Listing};
use crate::read::found_page;

pub(crate) const FIELD: &str = "tasks-find-field";

#[derive(Default)]
pub(crate) struct Finding {
    pub(crate) typed: TextField,
    asked: String,
    pub(crate) found: Option<Listing>,
    pub(crate) before: Vec<Rc<Row>>,
}

impl Finding {
    pub(crate) fn shows_the_last_found(&self) -> bool {
        let is_read = (self.found.iter())
            .any(|found| !found.pages.is_loading() || !found.pages.rows().is_empty());
        !is_read && !self.before.is_empty()
    }
}

impl List {
    pub(crate) fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = match self.finding {
            Some(_) => None,
            None => Some(Finding::default()),
        };
        if self.finding.is_some() {
            window.focus(FIELD);
        }
        cx.notify();
    }

    pub(crate) fn find_typed(&mut self, _: &TextChange, _: &mut Window, cx: &mut Context<Self>) {
        let Some(finding) = &mut self.finding else {
            return;
        };
        let text = finding.typed.text().trim().to_owned();
        if text == finding.asked {
            return;
        }
        let reader = self.around.account;
        finding.asked = text.clone();
        let shown = !finding.shows_the_last_found();
        if let Some(found) = finding.found.take().filter(|_| shown) {
            finding.before = found.pages.rows().to_vec();
        }
        if text.is_empty() {
            finding.before.clear();
        } else {
            let pages = Paged::new(
                move |reading, after| found_page(reading.host(), text.clone(), reader, after),
                |list: &mut List| {
                    let found = list.finding.as_mut()?.found.as_mut()?;
                    Some(&mut found.pages)
                },
                cx,
            );
            if let Some(finding) = &mut self.finding {
                finding.found = Some(Listing::new(pages));
            }
        }
        cx.notify();
    }
}
