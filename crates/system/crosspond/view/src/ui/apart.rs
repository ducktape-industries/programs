//! A network this one is not connected with: how far connecting has come and what the reader can do about
//! it, one that is let in and has not come or ended the connection, one that is kept out, one an open vote
//! would connect, and one nobody here knows.
use crosspond_contract::connect::answers;
use crosspond_contract::{Connection, NetworkId, Stage};
use view::design::Kind;
use view::prelude::*;

use super::{Look, Pane, connection, heading, named, of, opens, problems, quiet, section, verb};
use super::{verbs, votes, votes_of, whole_id};
use crate::press::{Change, Of, Seen};
use crate::{Links, Over};

pub(super) fn pane(look: Look, network: &Connection, cx: &mut Context<Links>) -> Pane {
    let name = named(network);
    let home = look.home();
    let try_again = (say!(try_again), Change::TryAgain(of(network)));
    let take_back = (say!(take_it_back), Change::TakeBack(of(network)));
    let remove = (say!(remove), Change::Remove(of(network)));
    let stage = network.connecting.as_ref();
    let stage = stage.map(|connecting| &connecting.stage);
    let (title, says, presses) = match stage {
        Some(Stage::Finding) => (
            say!(looking_for_name, name),
            vec![match look.known.address.is_some() {
                true => say!(a_computer_calls_them, network = home),
                false => say!(nothing_carries_yet, network = home),
            }],
            vec![take_back],
        ),
        Some(Stage::Asking { .. }) => {
            let (title, says) = match network.stuck.as_deref() {
                None => (
                    say!(asked_name, name),
                    vec![say!(its_owner_has_the_request).to_owned()],
                ),
                Some(answers::IS_SHUT) => (
                    say!(name_takes_no_requests, name),
                    vec![say!(give_them_your_link, network = home)],
                ),
                Some(why) => (
                    say!(name_wasnt_asked_yet, name),
                    vec![why.to_owned(), say!(it_is_tried_again_by_itself).to_owned()],
                ),
            };
            (title, says, vec![take_back])
        }
        Some(Stage::Declined) => (
            say!(name_said_no, name),
            vec![say!(it_takes_no_more_requests, network = home)],
            vec![remove],
        ),
        Some(Stage::Unreached { why }) => (
            say!(couldnt_reach_name, name),
            vec![why.clone(), say!(its_computers_may_have_moved, name)],
            vec![try_again, remove],
        ),
        None => (
            match network.theirs.is_some() {
                true => say!(name_disconnected, name),
                false => say!(let_in_and_not_connected).to_owned(),
            },
            vec![say!(let_in_as_soon_as_it_connects).to_owned()],
            vec![remove],
        ),
    };
    let leads = matches!(stage, Some(Stage::Unreached { .. }));
    let presses = presses
        .into_iter()
        .enumerate()
        .map(|(at, (label, change))| {
            let press = verb(look, label, change, cx);
            let kind = if leads & (at == 0) {
                Kind::Primary
            } else {
                Kind::Outline
            };
            press.kind(kind).into_any_element()
        });
    let mut presses: Vec<AnyElement> = presses.collect();
    let is_let_in = stage.is_none();
    if is_let_in {
        let connect = ("crosspond-connect-it", say!(connect_more));
        let connect = opens(look, connect, Over::Connect, look.view.decides(), cx);
        presses.insert(0, connect.into_any_element());
    }
    let comes = look.comes_of_each().filter(|_| !is_let_in);
    let first = section(look)
        .child(heading("crosspond-apart-title", title, look))
        .children(says.into_iter().map(|says| quiet(says, look)))
        .child(verbs(presses))
        .children(comes.map(|words| quiet(words, look)))
        .children(problems(look));
    let parts = match stage {
        Some(Stage::Finding | Stage::Asking { .. }) => Change::TakeBack,
        _ => Change::Remove,
    };
    let mut blocks = vec![first.into_any_element()];
    blocks.extend(votes_of(look, network, parts));
    if is_let_in {
        let apart = Connection {
            theirs: None,
            ..network.clone()
        };
        blocks.push(connection::apps(look, &apart, cx).into_any_element());
    }
    blocks.push(id_of(look, network.network, &name, cx));
    Pane {
        title: name,
        has_a_mark: true,
        stands: Some((say!(not_connected).to_owned(), None)),
        blocks,
    }
}

fn id_of(look: Look, network: NetworkId, name: &str, cx: &mut Context<Links>) -> AnyElement {
    let title = say!(names_whole_id, name);
    section(look)
        .child(heading("crosspond-id-title", title, look))
        .child(whole_id(look, "crosspond-id", network, cx))
        .into_any_element()
}

pub(super) fn kept_out(look: Look, name: &str, cx: &mut Context<Links>) -> Pane {
    let network = look.view.read_of.unwrap_or_default();
    let of = Of {
        network,
        name: name.to_owned(),
    };
    let seen = Seen {
        of: &of,
        link: None,
        asks: None,
        wish: None,
        parts: Change::LetAskAgain,
    };
    let votes = votes(look, Some(seen));
    let ask_again = verb(look, say!(let_it_ask_again), Change::LetAskAgain(of), cx);
    let block = section(look)
        .child(heading(
            "crosspond-apart-title",
            say!(you_keep_name_out, name),
            look,
        ))
        .child(quiet(say!(it_cant_connect_or_ask), look))
        .child(verbs([ask_again.into_any_element()]))
        .children(look.comes_of_each().map(|words| quiet(words, look)))
        .children(problems(look));
    Pane {
        title: name.to_owned(),
        has_a_mark: true,
        stands: Some((say!(kept_out).to_owned(), None)),
        blocks: [block.into_any_element()]
            .into_iter()
            .chain(votes)
            .collect(),
    }
}

/// One this network would ask to connect once an open vote for that passes.
fn put_up(look: Look, of: &Of, cx: &mut Context<Links>) -> Pane {
    let seen = Seen {
        of,
        link: None,
        asks: None,
        wish: None,
        parts: Change::Remove,
    };
    let title = say!(waits_for_approval_here);
    let first = section(look)
        .child(heading("crosspond-apart-title", title, look))
        .child(quiet(
            say!(name_is_asked_once_approved, name = of.name),
            look,
        ))
        .children(problems(look));
    let mut blocks = vec![first.into_any_element()];
    blocks.extend(votes(look, Some(seen)));
    blocks.push(id_of(look, of.network, &of.name, cx));
    Pane {
        title: of.name.clone(),
        has_a_mark: true,
        stands: Some((say!(not_connected).to_owned(), None)),
        blocks,
    }
}

pub(super) fn nothing(look: Look, cx: &mut Context<Links>) -> Pane {
    let network = look.view.read_of.unwrap_or_default();
    let mut votes = look.view.put_up().into_iter();
    if let Some(of) = votes.find(|of| of.network == network) {
        return put_up(look, &of, cx);
    }
    let block = section(look)
        .child(heading(
            "crosspond-apart-title",
            say!(nothing_with_it),
            look,
        ))
        .child(quiet(say!(it_isnt_connected_and_hasnt_asked), look));
    Pane {
        title: crate::words::short(&network),
        has_a_mark: false,
        stands: None,
        blocks: vec![block.into_any_element()],
    }
}
