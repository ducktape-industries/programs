//! Looking for an event by the words of its title, whenever it takes place: the program finds them,
//! and a press goes to the days it stands on.
use calendar_contract::{EventId, PageRequest, Shown, Time, ask};
use view::Paged;
use view::prelude::*;

use crate::held::Open;
use crate::offers::Over;
use crate::{Calendar, Route};

/// What is typed into to find an event.
pub(crate) const LOOKS: &str = "calendar-look-for-event";
const FOUND_AT_ONCE: u64 = 20;

/// What the reader typed, and the events it found.
#[derive(Default)]
pub(crate) struct Finding {
    pub(crate) typed: TextField,
    pub(crate) found: Option<Paged<Shown, Calendar>>,
}

impl Calendar {
    fn finding(&mut self) -> Option<&mut Finding> {
        match &mut self.over {
            Some(Over::Find(finding)) => Some(finding),
            _ => None,
        }
    }

    /// What is being written stays where it is.
    pub(crate) fn begins_to_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.is_some() {
            return;
        }
        if self.finding().is_none() {
            self.closes_over(cx);
            self.over = Some(Over::Find(Box::default()));
        }
        window.focus(LOOKS);
        cx.notify();
    }

    /// Finds what is called by the words that stand in the field now.
    pub(crate) fn finds_events(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let zone = self.zone();
        let Some((finding, zone)) = self.finding().zip(zone) else {
            return;
        };
        let text = finding.typed.text().trim().to_owned();
        if text.is_empty() {
            finding.found = None;
            return;
        }
        let found = Paged::new(
            move |reading, after| {
                let found = reading.host().query(ask::Find {
                    text: text.clone(),
                    zone: zone.to_owned(),
                    page: PageRequest::resume(after, FOUND_AT_ONCE),
                });
                async move {
                    let found = found.await?;
                    let read = found.items.iter().filter_map(|shown| shown.read());
                    Ok((read.collect(), found.next))
                }
            },
            |view: &mut Calendar| view.finding()?.found.as_mut(),
            cx,
        );
        finding.found = Some(found.after(finding.found.take()));
    }

    /// Goes to a time that was found, and to the days it is on.
    pub(crate) fn goes_to(&mut self, (event, time): (EventId, Time), cx: &mut Context<Self>) {
        self.open = Open::default();
        self.go(Route::at(event, time), cx);
    }

    pub(crate) fn finds_more(&mut self, cx: &mut Context<Self>) {
        if let Some(found) = self.finding().and_then(|finding| finding.found.as_mut()) {
            found.more(cx);
        }
    }
}
