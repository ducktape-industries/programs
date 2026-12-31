//! A call at what a view shows: who talks there now, as the program that keeps the calls says it, and the
//! window that joins them or starts a call (README).

#[macro_use(as_is, say)]
extern crate view as _;

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::rc::Rc;

use abi::AccountNumber;
use abi::open::Open;
use calls_trait::Held;
use calls_trait::ask::At;
use view::methods::{LinkPlace, LinkVisit, Visit};
use view::prelude::*;
use view::{Reread, Seat, Task};

pub use calls_trait::Address;

#[cfg(test)]
mod tests;
pub mod ui;

/// What a view keeps of the calls at the places it shows.
#[derive(Default)]
pub struct Calls {
    program: Seat,
    asked: Option<Asked>,
    held: Reread<BTreeMap<Address, Held>>,
    opening: Option<Task<()>>,
}

/// Which program was asked about which places, and by whom.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    program: String,
    reader: Option<AccountNumber>,
    places: Rc<[Address]>,
}

/// The call on at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct On<'a> {
    pub joined: &'a [AccountNumber],
    pub has_reader: bool,
}

/// A view that shows the calls at what it shows: where it keeps them, who reads it and on which network.
pub trait Shows: View {
    fn calls(&mut self) -> &mut Calls;
    /// None for somebody with no account, who can be in no call.
    fn reader(&self) -> Option<AccountNumber>;
    fn chain(&self) -> &str;
}

impl Calls {
    /// Whether a program keeps the calls of this network.
    pub fn are_kept(&self) -> bool {
        self.program.program().is_some()
    }

    pub fn is_opening(&self) -> bool {
        self.opening.is_some()
    }

    /// The call on at `at`, none where nobody talks there.
    pub fn on(&self, at: &Address) -> Option<On<'_>> {
        let joined = self.held(at)?.joined.as_slice();
        let reader = self.reader();
        (!joined.is_empty()).then(|| On {
            joined,
            has_reader: reader.is_some_and(|reader| joined.contains(&reader)),
        })
    }

    /// Whether the reader can come into a call at `at`, the one on there or one she starts.
    pub fn is_offered(&self, at: &Address) -> bool {
        self.reader().is_some() & self.held(at).is_some()
    }

    fn reader(&self) -> Option<AccountNumber> {
        self.asked.as_ref()?.reader
    }

    fn held(&self, at: &Address) -> Option<&Held> {
        self.held.ready()?.get(at)
    }
}

/// Has `view` follow the calls at `places`. A view calls it as it settles, so these are the places on its
/// screen.
pub fn settle<V: Shows>(view: &mut V, places: impl Into<Rc<[Address]>>, cx: &mut Context<V>) {
    cx.follow_seat(
        view,
        calls_trait::NAME,
        |view| &mut view.calls().program,
        |_, _| {},
    );
    let places = places.into();
    let reader = view.reader();
    let calls = view.calls();
    let program = calls.program.program().map(str::to_owned);
    let asked = program.filter(|_| !places.is_empty()).map(|program| Asked {
        program,
        reader,
        places: places.clone(),
    });
    if calls.asked == asked {
        return;
    }
    let asks_as_before = calls.asked.as_ref().zip(asked.as_ref());
    let asks_as_before = asks_as_before.is_some_and(|(before, now)| {
        (&before.program, before.reader) == (&now.program, now.reader)
    });
    if !asks_as_before {
        calls.held = Reread::default();
    }
    calls.asked = asked;
    if calls.asked.is_none() {
        return;
    }
    let ask = At {
        places: places.to_vec(),
    };
    cx.stand(
        view,
        |view| &mut view.calls().held,
        ask,
        move |held| by_place(&places, held),
        |view, cx| {
            if let Some(refused) = view.calls().held.unread() {
                cx.log_refused("the calls at what is shown", refused);
            }
        },
    );
}

fn by_place(places: &[Address], held: Vec<Option<Open<Held>>>) -> BTreeMap<Address, Held> {
    let held = places.iter().zip(held);
    held.filter_map(|(at, held)| Some((at.clone(), held?.read()?)))
        .collect()
}

/// Opens the call at `at` in a window of its own, whose screen joins the one on there or starts one.
pub fn open<V: Shows>(view: &mut V, at: Address, cx: &mut Context<V>) {
    let nothing = async { Ok::<(), Infallible>(()) };
    open_after(view, at, nothing, |_, never| match never {}, cx);
}

/// The same once `first` is done, for a place that has to be made before a call is held there; what
/// `first` refuses, `refused` tells, and no window opens.
pub fn open_after<V: Shows, R: 'static>(
    view: &mut V,
    at: Address,
    first: impl Future<Output = Result<(), R>> + 'static,
    refused: impl FnOnce(&mut V, R) + 'static,
    cx: &mut Context<V>,
) {
    let chain = view.chain().to_owned();
    let calls = view.calls();
    let Some(program) = calls.program.program().map(str::to_owned) else {
        return;
    };
    if calls.is_opening() {
        return;
    }
    let host = cx.host().clone();
    let opened = async move {
        if let Err(why) = first.await {
            return Ok(Some(why));
        }
        let link = way_in(&host, &chain, &program, at).await?;
        let window = Visit::to(link, LinkPlace::Window);
        host.ask::<LinkVisit>(window).await.map(|()| None)
    };
    let opening = cx.land(opened, |view, opened, cx| {
        view.calls().opening = None;
        match opened {
            Ok(None) => {}
            Ok(Some(why)) => refused(view, why),
            Err(refusal) => cx.log_refused("the call's window", &refusal),
        }
        cx.notify();
    });
    view.calls().opening = Some(opening);
    cx.notify();
}

/// The link that opens the call at `at`, or starts one there, on the screen of the `program` that keeps
/// the calls.
async fn way_in(host: &Host, chain: &str, program: &str, at: Address) -> Result<String, Error> {
    let held = host.query(At { places: vec![at] }).await?;
    let held = held.iter().flatten().find_map(Open::read);
    let held = held.ok_or_else(|| Error::new("not_found", as_is!("no call can be held here")))?;
    let way: Vec<&str> = held.path.iter().map(String::as_str).collect();
    let link = ducklink::mint(chain, program, &way);
    link.ok_or_else(|| Error::new("not_found", as_is!("no link leads there")))
}

view::sentences!();
