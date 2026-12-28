//! The room list's rows while they are read, as the SDK's shapes laid out as the rows that replace
//! them, on the desktop and the phone.
use view::design::placeholder::{self, PAGE};
use view::design::{Ladder, Type};
use view::prelude::*;
use view::{Div, Stateful};

use crate::words;

// The room list's rows while the rooms are read, as a channel's row lays out
// (`sidebar.rs` `channel_button`): the lead column, then the name's bar, on the sidebar's ground.
pub(crate) fn sidebar_rooms(theme: &Theme) -> Stateful<Div> {
    let fill = theme.sidebar_raised;
    let body = Type::size(design::text::BODY);
    let shapes = div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .children((0..PAGE).map(move |at| {
            div()
                .opacity(placeholder::faint(at, PAGE))
                .flex()
                .w_full()
                .items_center()
                .gap(design::space::XXS)
                .min_h(design::size::CONTROL)
                .px(design::space::XXS)
                .child(design::lead(placeholder::bar(fill).size(body.size)))
                .child(
                    placeholder::line(body, placeholder::title_at(at), fill)
                        .flex_1()
                        .min_w_0(),
                )
        }));
    placeholder::region("chat-sidebar-loading", words::LOADING_ROOMS, shapes)
}

pub(crate) fn phone_rooms(theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let rooms = design::coming("chat-rooms-loading", words::LOADING_ROOMS, ladder, theme);
    rooms.names(design::Lead::Icon, PAGE).build()
}
