//! What leads any device to this network, as the reader's app says: in the list, and in its pane as a QR code and to copy,
//! with who gets in by it. Nodes keeps whether the network has a link, so the pane leads there to change it.
use view::methods::Lead;
use view::prelude::*;
use view::{Div, Memo};

use super::list::State;
use super::{On, group, heading, opens, quiet};
use crate::Operations;

const CODE: &str = "network-link-code";
const CODE_SIDE: f32 = 148.;
const COPY: &str = "network-link-copy";
const TITLE: &str = "network-link-title";
const WORDS: view::Rems = view::design::rem(240.);

/// None under an app that doesn't say what leads here.
pub fn stands(on: On) -> Option<State> {
    let word = match on.view.lead.as_ref()? {
        Lead::Link(to) | Lead::Address(to) => to.as_str(),
        Lead::Nothing => say!(none_yet),
    };
    Some(State::plain(word))
}

/// The name a person knows this network by.
fn network_name(chain: &str) -> String {
    let known = chain.parse::<ducklink::ChainId>();
    known.map_or_else(|_| chain.to_owned(), |chain| chain.label)
}

fn code(to: &str) -> Memo {
    let to = to.to_owned();
    view::memo(CODE, to.clone(), move |_, _| match design::Qr::of(&to) {
        Some(code) => code.drawn(CODE, say!(qr_code_of_the_link), px(CODE_SIDE)),
        None => div().id(CODE),
    })
}

fn led(
    on: On,
    (what, to): (&'static str, &str),
    does: &'static str,
    cx: &Context<Operations>,
) -> Div {
    // the pane is titled by the link already
    let is_an_address = matches!(on.view.lead, Some(Lead::Address(_)));
    let title = is_an_address.then(|| heading(TITLE, what, on));
    let copied = design::value_to_copy(COPY, what, to, on.ladder, on.theme)
        .mono()
        .copies(&on.view.answers, |view| &mut view.answers, cx);
    let words = design::room(group(), WORDS)
        .children(title)
        .child(copied)
        .child(quiet(does, on));
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(design::space::LG)
        .child(code(to))
        .child(words)
}

fn led_by_nothing(on: On, network: &str) -> Div {
    let none = say!(network_has_no_link_yet, network);
    group()
        .child(heading(TITLE, none, on))
        .child(quiet(say!(yours_and_invited_still_get_in), on))
}

fn leads_here(on: On, network: &str, cx: &Context<Operations>) -> Option<Div> {
    let by_invite = on.network.answers_its_own_alone();
    Some(match on.view.lead.as_ref()? {
        Lead::Link(to) => {
            let does = match by_invite {
                true => say!(type_it_on_any_phone),
                false => say!(type_it_on_any_phone_where_anyone_joins),
            };
            led(on, (say!(network_link), to), does, cx)
        }
        Lead::Address(to) => {
            let does = match by_invite {
                true => say!(open_it_in_any_browser_by_invite),
                false => say!(open_it_in_any_browser_where_anyone_joins),
            };
            led(on, (say!(web_address), to), does, cx)
        }
        Lead::Nothing => led_by_nothing(on, network),
    })
}

pub fn sections(on: On, cx: &Context<Operations>) -> Vec<Div> {
    let network = network_name(&on.view.chain);
    let (decides, turns) = match on.view.lead {
        Some(Lead::Address(_) | Lead::Nothing) => {
            (say!(with_a_link_it_is_found, network), say!(give_it_a_link))
        }
        Some(Lead::Link(_)) | None => (say!(whoever_runs_it_decides, network), say!(change_dots)),
    };
    let there = opens(
        on,
        ("network-to-meeting", turns),
        abi::role::HALO,
        &[halo_role::link::MEET],
    );
    let decided = group().child(quiet(decides, on)).children(there);
    let leads_here = leads_here(on, &network, cx);
    leads_here.into_iter().chain([decided]).collect()
}
