//! Who else is writing now, where they are: an edge in the colour of their name, and the name itself in
//! the corner that what stands there leaves free.
use view::design;
use view::prelude::*;
use view::{Div, relative};

use super::fresh::NAME_W;
use crate::Tables;

/// The name whose colour they have, whatever stands for one that is not read yet.
fn goes_by(view: &Tables, account: u64) -> String {
    let name = view.accounts.faces().name(account).map(str::to_owned);
    name.unwrap_or_else(|| view.named(account))
}

/// To be put in a `relative` element.
pub(super) fn edge(view: &Tables, writing: &[u64]) -> Option<Div> {
    let first = writing.first()?;
    Some(design::name_edge(&goes_by(view, *first)))
}

/// Their name along the top of the element `of` names, to be put to one side of it.
pub(super) fn name(view: &Tables, writing: &[u64], of: &str) -> Option<Div> {
    let (first, others) = writing.split_first()?;
    let name = view.named(*first);
    let shown = match others.len() {
        0 => name,
        others => format!("{name} +{others}"),
    };
    let id = ElementId::Name(format!("{of}-writer").into());
    let tag = design::name_tag(id, &goes_by(view, *first), shown).motion(design::appears());
    let end = div().absolute().top_0().max_w(relative(NAME_W));
    Some(end.overflow_hidden().child(tag))
}

/// What is read out of an element, and who is writing there.
pub(super) fn aloud(view: &Tables, writing: &[u64], said: String) -> String {
    let writing = writing.iter().map(|account| {
        let name = view.named(*account);
        say!(name_is_writing_here, name)
    });
    std::iter::once(said)
        .chain(writing)
        .collect::<Vec<_>>()
        .join(". ")
}
