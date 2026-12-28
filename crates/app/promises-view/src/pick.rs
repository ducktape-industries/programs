//! The agents who may be asked, and the list open over them, found by the text typed.
use harness_contract::AskableAgent;
use promises_contract::{PageRequest, PageResponse};
use view::prelude::*;

use crate::{PAGE, Promises};

pub(crate) const PICKER: &str = "promises-ask-another";

/// Those a text finds, with the text.
pub(crate) type Found = (String, Vec<AskableAgent>);

#[derive(Default)]
pub(crate) struct Picking {
    pub(crate) over: Option<Bounds<Pixels>>,
    pub(crate) active: usize,
    pub(crate) search: TextField,
    pub(crate) scroll: UniformListScrollHandle,
    /// The text entered: the first it finds is picked once that is known.
    entered: Option<String>,
}

impl Picking {
    fn typed(&self) -> String {
        self.search.text().trim().to_owned()
    }
}

impl Promises {
    pub(crate) fn may_ask_an_agent(&self) -> bool {
        self.quickchat.runs() && self.account.is_some()
    }

    pub(crate) fn toggle_picker(&mut self, cx: &mut Context<Self>) {
        self.picking = match self.picking.take() {
            Some(_) => None,
            None => Some(Picking::default()),
        };
        cx.notify();
    }

    pub(crate) fn place_picker(
        &mut self,
        over: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unplaced = self.picking.as_mut().filter(|open| open.over.is_none());
        if let Some(open) = unplaced {
            open.over = Some(over);
            window.focus(design::picker_search(PICKER));
            cx.notify();
        }
    }

    pub(crate) fn move_in_picker(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.picking {
            open.active = index;
        }
        cx.notify();
    }

    pub(crate) fn close_picker(&mut self, cx: &mut Context<Self>) {
        self.picking = None;
        cx.notify();
    }

    /// Reads who may be asked while a sentence is written, and whom the text typed finds.
    pub(crate) fn look_for_agents(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let asks = self.route.asks() && self.may_ask_an_agent();
        let Some(account) = self.account.filter(|_| asks) else {
            return;
        };
        let page = PageRequest::resume(None, PAGE);
        let offered = harness_contract::ask::Askable {
            account,
            page: page.clone(),
        };
        cx.stand(
            self,
            |view| &mut view.offered,
            offered,
            |agents| agents.items,
            |_, _| {},
        );
        let typed = self.picking.as_ref().map(Picking::typed);
        let Some(typed) = typed.filter(|typed| !typed.is_empty()) else {
            return;
        };
        let of = typed.clone();
        let named = harness_contract::ask::AskableNamed {
            account,
            starts: typed.clone(),
            page,
        };
        let found = move |agents: PageResponse<AskableAgent>| (of.clone(), agents.items);
        cx.stand(self, |view| &mut view.found, named, found, |_, _| {});
        let is_answered = self.is_answered();
        let entered = self.picking.as_mut().and_then(|open| {
            let is_another = open.entered.as_ref() != Some(&typed);
            open.entered.take_if(|_| is_answered | is_another)
        });
        if entered == Some(typed) {
            self.enter(cx);
        }
    }

    pub(crate) fn look_for_agents_again(&mut self, cx: &mut Context<Self>) {
        (self.offered, self.found) = (Reread::default(), Reread::default());
        cx.notify();
    }

    fn typed_to_find(&self) -> String {
        let typed = self.picking.as_ref().map(Picking::typed);
        typed.unwrap_or_default()
    }

    /// Whether the agents offered are those the text typed finds.
    pub(crate) fn is_answered(&self) -> bool {
        let typed = self.typed_to_find();
        match typed.is_empty() {
            true => self.offered.ready().is_some(),
            false => self.found.ready().is_some_and(|(text, _)| *text == typed),
        }
    }

    pub(crate) fn unfound(&self) -> Option<&Error> {
        match self.typed_to_find().is_empty() {
            true => self.offered.failed(),
            false => self.found.failed(),
        }
    }

    pub(crate) fn agents_offered(&self) -> &[AskableAgent] {
        let offered = match self.typed_to_find().is_empty() {
            true => self.offered.ready(),
            false => self.found.ready().map(|(_, agents)| agents),
        };
        offered.map_or(&[], Vec::as_slice)
    }

    pub(crate) fn enter(&mut self, cx: &mut Context<Self>) {
        let is_answered = self.is_answered();
        let Some(open) = &mut self.picking else {
            return;
        };
        if !is_answered {
            open.entered = Some(open.typed());
            return cx.notify();
        }
        let active = open.active;
        let offered = self.agents_offered();
        let at = active.min(offered.len().saturating_sub(1));
        if let Some(agent) = offered.get(at).map(|agent| agent.agent) {
            self.ask_agent(agent, cx);
        }
    }
}
