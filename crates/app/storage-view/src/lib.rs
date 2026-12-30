//! Storage: where the network has the contents of its files, adding a place for them on a computer, and the votes that
//! change either (README).

#[macro_use(say)]
extern crate view as _;

mod adding;
mod here;
mod kept;
mod picking;
mod reads;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use abi::role;
use serde::{Deserialize, Serialize};
use setting_view::{Keeps, Setting};
use view::design::Ladder;
use view::methods::ChainHeads;
use view::prelude::*;
use view::{Div, Seat, Visits};

use adding::Draft;
use here::Here;
use kept::Kept;
use picking::Picking;

/// Before a storage's name, the path of its page.
const STORAGE: &str = "storage";

/// What lies over the list, or over the storage that is open. No link leads there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Over {
    /// It changes the storage that is open, and adds one where none is.
    Form,
    TakeOut,
    /// The question before validators delete a file once so many storages have it, or none ever with 0.
    Copies(u32),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Storages {
    /// The name of the storage whose page is shown.
    open: Option<String>,
    #[serde(skip)]
    over: Option<Over>,
    #[serde(skip)]
    visits: Visits,
    #[serde(skip)]
    setting: Setting,
    /// Who runs the network's computers, whose screen stops a program on one.
    #[serde(skip)]
    nodes: Seat,
    #[serde(skip)]
    kept: Reread<Kept>,
    #[serde(skip)]
    here: Reread<Here>,
    /// The blocks what the connected node says is asked again at, while something draws the page.
    #[serde(skip)]
    heads: Option<Task<()>>,
    #[serde(skip)]
    draft: Draft,
    #[serde(skip)]
    picking: Option<Picking>,
    #[serde(skip)]
    search: TextField,
    #[serde(skip)]
    choices: UniformListScrollHandle,
    #[serde(skip)]
    answers: design::Answers,
}

impl View for Storages {
    const NAME: &'static str = crate::sentences::storage.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/hard-drive.svg";
    const GROUP: &'static str = crate::sentences::monitor.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Blob,
        Capability::Link,
        Capability::Clipboard,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow_seat(self, role::HALO, |view| &mut view.nodes, |_, _| {});
        setting_view::attach(cx);
        self.watch_heads(true, cx);
        cx.observe_drawn(|view, is_drawn, cx| {
            view.watch_heads(is_drawn, cx);
            if is_drawn {
                view.reads_here(cx);
            }
        })
        .detach();
        Visits::follow_links(cx, |view| &mut view.visits, place_of, Self::goes);
        self.visits = Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| {
                view.visits.returned();
                let open = std::str::from_utf8(&place).ok().and_then(place_of);
                view.goes(open.flatten(), cx);
            },
        );
    }
}

impl Keeps for Storages {
    fn setting(&self) -> &Setting {
        &self.setting
    }

    fn setting_mut(&mut self) -> &mut Setting {
        &mut self.setting
    }

    fn forget(&mut self) {
        *self = Self {
            open: self.open.take(),
            visits: std::mem::take(&mut self.visits),
            setting: std::mem::take(&mut self.setting),
            nodes: std::mem::take(&mut self.nodes),
            heads: self.heads.take(),
            ..Self::default()
        };
    }

    fn over_content(&self, ladder: &Ladder, theme: &Theme, cx: &Context<Self>) -> Option<Div> {
        (self.visits).led_nowhere(|view| &mut view.visits, ladder, theme, cx)
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.kept,
            |view, reading| reads::kept(reading.host(), view.setting.reader.account),
            Self::read,
            |view, cx| {
                view.fills_an_empty_form();
                view.closes_what_is_done(cx);
                view.reads_here(cx);
            },
        );
    }
}

/// The storage a route opens, or the list; none for a route that names no place here.
fn place_of(route: &str) -> Option<Option<String>> {
    let route = route.trim_start_matches('/');
    match route.split_once('/') {
        Some((STORAGE, name)) => (!name.is_empty()).then(|| Some(name.to_owned())),
        _ => route.is_empty().then_some(None),
    }
}

impl Storages {
    fn where_it_stands(&self) -> view::Stands {
        let path = self.open.as_ref().map(|name| format!("{STORAGE}/{name}"));
        let depth = usize::from(self.open.is_some());
        view::Stands::page(depth, path.unwrap_or_default())
    }

    fn watch_heads(&mut self, is_drawn: bool, cx: &mut Context<Self>) {
        self.heads = is_drawn.then(|| {
            cx.follow::<ChainHeads>((), |view, head, cx| match head {
                Ok(_) => view.reads_here(cx),
                Err(refusal) => cx.log_refused("the chain's heads", &refusal),
            })
        });
    }

    /// Reads what the connected node says, while the network lists a storage.
    pub(crate) fn reads_here(&mut self, cx: &mut Context<Self>) {
        let is_listed = |kept: &Kept| !kept.each.is_empty();
        if !self.kept.ready().is_some_and(is_listed) {
            self.here = Reread::default();
            return;
        }
        let (host, needs_room) = (cx.host().at_heads(), self.needs_room());
        cx.reread_showing(
            self,
            |view| &mut view.here,
            |view| (view.here.ready().cloned(), view.here.failed().cloned()),
            move |_, _| here::read(host, needs_room),
            Self::reads_here,
        );
    }

    /// Asks the connected node again what it refused to say, at the reader's press.
    pub(crate) fn tries_here_again(&mut self, cx: &mut Context<Self>) {
        cx.host().ask_refused_anew();
        self.reads_here(cx);
    }

    /// Whether the page shown says how much room is left, which moves with every block.
    fn needs_room(&self) -> bool {
        let stowage = self.here.ready().map(|here| &here.stowage);
        let stopped = |name: &String| {
            let kept = self.kept.ready()?;
            Some(kept.doing(kept.named(name)?, stowage).is_stopped())
        };
        let is_stopped = self.open.as_ref().and_then(stopped).unwrap_or_default();
        is_stopped | (self.over == Some(Over::Copies(0)))
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.picking = None;
        self.setting.stops();
        self.visits.settle(self.where_it_stands(), cx);
        self.reads_here(cx);
        cx.notify();
    }

    fn goes(&mut self, open: Option<String>, cx: &mut Context<Self>) {
        self.leaves_what_is_over(cx);
        self.open = open;
        self.moved(cx);
    }

    pub(crate) fn opens(&mut self, over: Over, cx: &mut Context<Self>) {
        self.over = Some(over);
        self.moved(cx);
    }

    pub(crate) fn closes(&mut self, cx: &mut Context<Self>) {
        self.leaves_what_is_over(cx);
        self.moved(cx);
    }

    /// The page that asked for a change closes once the network has it.
    fn closes_what_is_done(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = self.kept.ready() else {
            return;
        };
        let is_listed = (self.open.as_ref()).is_some_and(|name| kept.named(name).is_some());
        let is_done = match self.over {
            Some(Over::TakeOut) => !is_listed,
            Some(Over::Copies(copies)) => kept.copies == copies,
            Some(Over::Form) | None => false,
        };
        if is_done {
            self.over = None;
            self.open = self.open.take().filter(|_| is_listed);
            self.visits.replaces();
            self.visits.settle(self.where_it_stands(), cx);
            cx.notify();
        }
    }

    fn leaves_what_is_over(&mut self, cx: &mut Context<Self>) {
        if self.over.take() == Some(Over::Form) {
            self.drops_the_draft(cx);
        }
    }

    /// How many pages lie over the list.
    fn depth(&self) -> usize {
        usize::from(self.open.is_some()) + usize::from(self.over.is_some())
    }

    /// Whether Back closes something of the view's own.
    fn pops(&self) -> bool {
        let is_covered = self.picking.is_some() | self.over.is_some();
        is_covered | (self.open.is_some() & self.visits.pops(1))
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if self.picking.take().is_some() {
            return cx.notify();
        }
        if self.over.is_some() {
            return self.closes(cx);
        }
        match self.visits.pops(1) {
            true => {
                self.visits.replaces();
                self.goes(None, cx);
            }
            false => self.visits.back(cx),
        }
    }

    fn shows_the_list(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.goes(None, cx);
    }
}

export_view!(Storages);

view::sentences!();
