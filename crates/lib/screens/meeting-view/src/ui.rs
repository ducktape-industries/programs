//! What a page that makes invites says where this network names no server: where a device has to be for
//! an invite to lead it here, and what a server that leads one from elsewhere does (README).
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight};

use crate::{Meeting, Meets, reads_way_anew};

/// Where a device has to be, as whoever invites it reads it.
pub fn nearby(network: Option<&str>) -> String {
    match network {
        Some(network) => say!(it_has_to_be_nearby, network),
        None => say!(it_has_to_be_nearby_here).to_owned(),
    }
}

/// Why an invite that does not say where a computer is ([`crate::says_where`]) brings nobody in.
pub fn says_no_where(network: Option<&str>) -> String {
    match network {
        Some(network) => say!(invite_doesnt_say_where, network),
        None => say!(invite_doesnt_say_where_here).to_owned(),
    }
}

fn why(network: Option<&str>) -> String {
    match network {
        Some(network) => say!(invite_needs_a_server, network),
        None => say!(invite_needs_a_server_here).to_owned(),
    }
}

/// What a server that introduces devices does and sees, as whoever names one reads it.
pub fn does(network: Option<&str>) -> String {
    let network = network.unwrap_or(say!(this_network_in_text));
    say!(such_server_tells_new_device, network)
}

fn unread<V: Meets>(
    meeting: &Meeting,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
) -> Option<Div> {
    let why = design::sentence(meeting.way.unread()?);
    let said = match meeting.way.is_tried() {
        true => design::refused_again("meeting", why, ladder, theme),
        false => {
            let again = cx.listener(|view: &mut V, _: &ClickEvent, _, cx| {
                reads_way_anew(view, cx);
            });
            design::refused("meeting", why, ladder, theme, again)
        }
    };
    Some(div().child(said.px_0()))
}

/// How a device comes in from elsewhere, where no server leads one here yet.
pub fn told(network: Option<&str>, ladder: &Ladder, theme: &Theme) -> Div {
    let heading = div()
        .id("meeting/elsewhere")
        .role(Role::Heading)
        .aria_level(3)
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(say!(from_anywhere_else));
    let quiet = |id: &'static str, words: String| {
        div()
            .id(id)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words)
    };
    let told = div().flex().flex_col().gap(design::space::SM);
    told.child(heading)
        .child(quiet("meeting/why", why(network)))
        .child(quiet("meeting/does", does(network)))
}

/// The same with the link to where this network names one, `names`; else why it can't be read.
pub fn elsewhere<V: Meets>(
    meeting: &Meeting,
    (network, names): (Option<&str>, Option<String>),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
) -> Option<Div> {
    if !meeting.names_no_server() {
        return unread(meeting, ladder, theme, cx);
    }
    let opens = names.map(|link| {
        let open = design::open_button("meeting/name", say!(name_server), link, ladder, theme);
        div().flex().child(open.kind(Kind::Outline))
    });
    Some(told(network, ladder, theme).children(opens))
}
