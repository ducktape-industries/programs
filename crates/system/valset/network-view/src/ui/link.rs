//! The link is for copying or sharing on the network page. Whether the network has one is decided in Computers.
use view::methods::Lead;
use view::prelude::*;
use view::{Div, Memo};

use super::list::State;
use super::{On, group, heading, opens, quiet};
use crate::Operations;

const CODE: &str = "network-link-code";
const DESKTOP: u16 = 132;
const PHONE: u16 = 164;
const COPY: &str = "network-link-copy";
const SHARE: &str = "network-link-share";
const TITLE: &str = "network-link-title";
const WORDS: view::Rems = view::design::rem(240.);

/// None under an app that doesn't say what leads here.
pub fn stands(on: On) -> Option<State> {
    let word = match on.view.lead.as_ref()? {
        Lead::Link(_) => say!(by_link),
        Lead::Address(_) => say!(by_address),
        Lead::Nothing => say!(none_yet),
    };
    Some(State::plain(word))
}

fn code(to: &str, side: u16) -> Memo {
    let to = to.to_owned();
    view::memo(CODE, (to.clone(), side), move |_, _| {
        match design::Qr::of(&to) {
            Some(code) => code.drawn(CODE, say!(qr_code_of_the_link), px(f32::from(side))),
            None => div().id(CODE),
        }
    })
}

fn share(on: On, what: &'static str, to: &str, cx: &Context<Operations>) -> Div {
    let value = to.to_owned();
    let press = cx.listener(move |_: &mut Operations, _: &ClickEvent, _, cx| {
        let asked = cx.host().ask::<ShareText>(value.clone());
        cx.land(asked, |view, handed, cx| {
            if handed.is_err() {
                view.answers.refuse(SHARE, cx);
                cx.notify();
            }
        })
        .detach();
    });
    let words = design::AnswerWords {
        done: say!(share).into(),
        refused: say!(could_not_share).into(),
    };
    let share = design::button(SHARE, say!(share), on.ladder, on.theme, press)
        .icon("share-2")
        .named(say!(share_what, what))
        .result(words, on.view.answers.of(SHARE, cx));
    design::beside(group()).child(share)
}

fn led(
    on: On,
    (what, to): (&'static str, &str),
    does: &'static str,
    cx: &Context<Operations>,
) -> Div {
    let On { ladder, theme, .. } = on;
    let value = to.to_owned();
    let press = cx.listener(move |_: &mut Operations, _: &ClickEvent, _, cx| {
        design::copies(value.clone(), value.clone(), |view| &mut view.answers, cx);
    });
    let copy = design::button(COPY, say!(copy), ladder, theme, press)
        .named(say!(copy_what, what))
        .result(say!(copied), on.view.answers.of(to, cx));
    let url = design::mono(to.to_owned()).whitespace_normal();
    if ladder.touch {
        return group()
            .items_center()
            .gap(design::space::LG)
            .child(code(to, PHONE))
            .child(
                group()
                    .child(url.text_center())
                    .child(quiet(does, on).text_center()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .w_full()
                    .gap(design::space::SM)
                    .child(design::beside(group()).child(copy.icon("copy")))
                    .when(on.view.device.share, |row| {
                        row.child(share(on, what, to, cx))
                    }),
            );
    }
    let words = design::room(group(), WORDS)
        .child(heading(TITLE, what, on))
        .child(url)
        .child(quiet(does, on))
        .child(div().flex().child(copy.small()));
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(design::space::LG)
        .child(code(to, DESKTOP))
        .child(words)
}

fn led_by_nothing(on: On, network: &str) -> Div {
    let none = say!(network_has_no_link_yet, network);
    group()
        .child(heading(TITLE, none, on))
        .when(on.view.reader.account.is_some(), |body| {
            body.child(quiet(say!(yours_and_invited_still_get_in), on))
        })
        .children(opens(
            on,
            ("network-give-link", say!(give_it_a_link)),
            abi::role::HALO,
            &[halo_role::link::MEET],
        ))
}

pub fn lead(on: On, cx: &Context<Operations>) -> Option<Div> {
    let network = design::network_called(&on.view.chain);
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

pub fn sections(on: On) -> Vec<Div> {
    let network = design::network_called(&on.view.chain);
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
    vec![decided]
}
